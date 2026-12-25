"""The bar, every card, sheet and menu drawn from characters that follow the pointer.

lib/eye/strip.c does the drawing. This side tells it where the islands, gauges and controls
are, feeds it the pointer, and stops asking for frames as soon as everything has settled.
"""
import ctypes as ct
import json
from pathlib import Path
import socket
import threading
import time

import cairo
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import GLib, Gtk  # noqa: E402

ISLAND, QUIET, BUTTON, GAUGE, BOX, FRAME, CLOCK, PANEL, SLIDER, SWITCH, WORD, RULE, CHECK, RING, DATE = range(15)
LIT, FLAT, OFF, PICTURE, HELD = 1, 2, 4, 8, 16  # flags of a panel's BUTTON
WARN = '#ff838b'
FRAME_TIME = 1 / 62  # a 144 Hz screen gains nothing from more
REST, MOVING = .034, .012  # seconds between looks at the pointer


class Item(ct.Structure):
    _fields_ = [('kind', ct.c_int32), ('flags', ct.c_int32), ('x', ct.c_float), ('y', ct.c_float), ('w', ct.c_float),
                ('h', ct.c_float), ('value', ct.c_float), ('colour', ct.c_uint32), ('text', ct.c_char * 8)]


def rgb(text):
    return int(text.lstrip('#')[:6], 16)


def load(path):
    """The painter, or None where it was never built: the bar then keeps its plain look."""
    try:
        lib = ct.CDLL(str(path))
        lib.strip_open.argtypes, lib.strip_open.restype = [ct.c_int] * 3, ct.c_bool
        lib.strip_items.argtypes, lib.strip_items.restype = [ct.POINTER(Item), ct.c_int], None
        lib.strip_colours.argtypes, lib.strip_colours.restype = [ct.POINTER(ct.c_uint32)], None
        lib.strip_step.argtypes, lib.strip_step.restype = [ct.c_float] * 3, ct.c_bool
        lib.strip_ping.argtypes, lib.strip_ping.restype = [ct.c_float] * 2, None
        lib.strip_paint.argtypes, lib.strip_paint.restype = [ct.c_void_p], None
        lib.strip_clock_width.argtypes, lib.strip_clock_width.restype = [ct.c_char_p], ct.c_float
        lib.strip_date_width.argtypes, lib.strip_date_width.restype = [ct.c_char_p], ct.c_float
        lib.strip_picture.argtypes = [ct.c_void_p] * 2 + [ct.c_int] * 2 + [ct.c_float] * 3
        lib.strip_picture.restype = None
        lib.strip_word_width.argtypes, lib.strip_word_width.restype = [ct.c_int], ct.c_float
    except (OSError, AttributeError):
        return None
    return lib


def css(p, accent):
    return f"""
window {{ background: transparent; }}
.island {{ background: alpha({p['bg']}, .90); border: 1px solid alpha({p['line']}, .75);
          border-radius: 21px; padding: 3px 6px; min-height: 34px; }}
.island label {{ color: {p['text']}; font-family: 'Google Sans Flex','Inter','Noto Sans',sans-serif; }}
.island .sub {{ color: {p['dim']}; font-size: 10px; }}
.island .main {{ font-size: 12px; font-weight: 600; }}
.island .clock {{ font-size: 15px; font-weight: 700; font-feature-settings: 'tnum'; }}
.island .glyph {{ font-family: 'Material Symbols Rounded'; font-size: 14px; }}
.island .word {{ font-size: 7px; font-weight: 800; }}
.island .num {{ font-size: 9px; font-weight: 700; font-feature-settings: 'tnum'; }}
.island button {{ background: transparent; border: 0; box-shadow: none; outline: none;
                 border-radius: 16px; padding: 0 5px; min-height: 32px; min-width: 22px;
                 transition: background 160ms ease; }}
.island button:hover {{ background: alpha({p['text']}, .10); }}
.island button:active {{ background: alpha({p['text']}, .18); }}
.island button.lit {{ background: alpha({accent}, .26); }}
.island button.hot {{ background: alpha({WARN}, .30); }}
.island button.hot label {{ color: {WARN}; }}
.island button.tool {{ padding: 0 4px; }}
.island button.tool .glyph {{ font-size: 18px; }}
.island button.app.focused {{ background: alpha({accent}, .22); }}
.dash {{ background: {p['dim']}; border-radius: 2px; min-height: 3px; min-width: 4px;
        transition: min-width 220ms cubic-bezier(.2,.9,.3,1.2), background 160ms ease; }}
.focused .dash {{ background: {accent}; min-width: 16px; }}
.asleep image {{ opacity: .38; }}
.asleep .dash {{ background: alpha({p['dim']}, .35); }}
.swatch {{ background: {accent}; border-radius: 99px; min-width: 12px; min-height: 12px; }}
"""


def ascii_css(p, accent):
    """On top of css(): the characters behind the words replace every surface."""
    return f"""
.island {{ background: transparent; border-color: transparent; }}
.island label {{ font-family: 'JetBrains Mono','DejaVu Sans Mono',monospace; }}
.island .main {{ font-size: 11px; font-weight: 700; }}
.island .sub {{ font-size: 9px; }}
.island .num {{ font-size: 8px; }}
.island .glyph {{ font-family: 'Material Symbols Rounded'; }}
.island button {{ border-radius: 4px; }}
.island button:hover {{ background: transparent; }}
.island button:hover label {{ color: mix({accent}, white, .35); }}
.island button.lit, .island button.app.focused {{ background: alpha({accent}, .16); }}
.island button.lit label {{ color: {accent}; }}
"""


def ask(sock, what):
    """One question to the canvas, without starting a program for it. {} when it does not answer."""
    try:
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(3)
            s.connect(str(sock))
            s.sendall(json.dumps(what).encode() + b'\n')
            with s.makefile('rb') as lines:
                return json.loads(lines.readline())['Ok'][what]
    except (OSError, ValueError, KeyError, TypeError):
        return {}


class Pointer(threading.Thread):
    """Where the mouse is on the canvas. Calls moved() on the main loop when it starts to move."""
    def __init__(self, sock, moved):
        super().__init__(daemon=True)
        self.path, self.moved = str(sock), moved
        self.at, self.busy, self.on = None, False, threading.Event()
        self.same = b''

    def run(self):
        while Path(self.path).is_socket():
            try:
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(3)
                    sock.connect(self.path)
                    with sock.makefile('rb') as lines:
                        while True:
                            self.on.wait()
                            sock.sendall(b'"Cursor"\n')
                            line = lines.readline()
                            if not line:
                                break
                            self.look(line)
                            time.sleep(MOVING if self.busy else REST)
            except OSError:
                pass
            time.sleep(1)

    def look(self, line):
        if line == self.same:
            return
        self.same = line
        try:
            got = json.loads(line)['Ok']['Cursor']
            at = float(got['x']), float(got['y'])
        except (ValueError, KeyError, TypeError):
            return
        if at != self.at:
            self.at = at
            if not self.busy:
                self.busy = True
                GLib.idle_add(self.moved)


class Near:
    """Stands in for Pointer where the window itself says where the mouse is on it."""
    def __init__(self):
        self.at, self.busy, self.on = None, False, threading.Event()


class Skin(Gtk.DrawingArea):
    """Lies under the real widgets and paints everything behind the words and symbols."""
    def __init__(self, lib, sock, collect, frame=FRAME_TIME):
        super().__init__(can_target=False)
        self.lib, self.collect, self.frame = lib, collect, frame
        self.stale, self.ticking, self.last = True, False, 0
        self.surface = self.memory = None
        self.items = b''
        self.moving = 0  # until then, controls slide and are looked up again for every picture
        self.origin = lambda: (0, 0)
        self.pointer = Pointer(sock, self.wake) if sock else Near()
        self.set_draw_func(self.draw)
        if sock:
            self.pointer.start()

    def switch(self, on):
        self.set_visible(on)
        (self.pointer.on.set if on else self.pointer.on.clear)()
        if on:
            self.touch()

    def colours(self, *values):
        self.lib.strip_colours((ct.c_uint32 * 6)(*map(rgb, values)))
        self.queue_draw()

    def touch(self, seconds=0):
        """Something changed place or value, and may go on changing for a moment."""
        self.stale = True
        if seconds:
            self.moving = time.monotonic() + seconds
            self.wake()
        self.queue_draw()

    def refresh(self):
        """Something may have changed. Look, and draw again only if it did."""
        if b''.join(map(bytes, self.collect(self))) != self.items:
            self.touch()

    def ping(self, x, y):
        self.lib.strip_ping(x, y)
        self.wake()

    def wake(self):
        if not self.ticking and self.get_visible():
            self.ticking, self.pointer.busy, self.last = True, True, 0
            self.add_tick_callback(self.tick)
        return False

    def tick(self, _w, clock):
        now = clock.get_frame_time() / 1e6
        gap = now - self.last if self.last else self.frame
        if gap < self.frame * .8:
            return True
        self.last = now
        sliding = time.monotonic() < self.moving
        self.stale = self.stale or sliding
        if (self.step(gap) or sliding) and self.get_visible():
            self.queue_draw()
            return True
        self.queue_draw()
        self.ticking = self.pointer.busy = False
        return False

    def step(self, gap):
        x, y = self.pointer.at or (0, 0)
        ox, oy = self.origin()
        return self.lib.strip_step(x - ox, y - oy, gap)

    def draw(self, _a, cr, w, h):
        k = max(1, min(4, self.get_scale_factor()))
        if not self.lib.strip_open(w, h, k):
            return
        fresh = not self.surface or (self.surface.get_width(), self.surface.get_height()) != (w*k, h*k)
        if self.stale or fresh:
            self.stale = False
            found = self.collect(self)
            self.items = b''.join(map(bytes, found))
            self.lib.strip_items((Item * len(found))(*found), len(found))
        if fresh:
            self.surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, w*k, h*k)
            self.memory = ct.c_char.from_buffer(self.surface.get_data())
            if self.pointer.at:
                self.step(FRAME_TIME)  # a new size starts dark: light it before it is seen
        self.surface.flush()
        self.lib.strip_paint(ct.addressof(self.memory))
        self.surface.mark_dirty()
        cr.scale(1/k, 1/k)
        cr.set_source_surface(self.surface, 0, 0)
        cr.paint()


def island_items(islands, area, calm=lambda _w: .20):
    """Rounded islands with their buttons, words and symbols, in the area's coordinates."""
    found = []

    def bounds(w):
        ok, b = w.compute_bounds(area)
        return (b.get_x(), b.get_y(), b.get_width(), b.get_height()) if ok and w.get_mapped() else None

    def walk(w):
        child = w.get_first_child()
        while child:
            if child.get_visible():
                b = bounds(child)
                if b and isinstance(child, Gtk.Button):
                    found.append(Item(BUTTON, FLAT, *b))
                if b and isinstance(child, (Gtk.Label, Gtk.Image)) and b[2] > 0:
                    found.append(Item(QUIET, 0, *b, calm(child)))
                walk(child)
            child = child.get_next_sibling()

    for island in islands:
        b = island.get_visible() and bounds(island)
        if b:
            found.append(Item(ISLAND, 0, *b, 21))
            walk(island)
    return found


def side(label):
    """Where the words of a label begin, from 0 at the left. Right to left turns it around."""
    at = label.get_xalign()
    return 1 - at if label.get_direction() == Gtk.TextDirection.RTL else at


def items_of(area, root, accent):
    """What the painter has to know about the widgets under root, in the area's coordinates."""
    found, ink = [], rgb(accent)

    def walk(w, clip):
        child = w.get_first_child()
        while child:
            ok, b = child.compute_bounds(area) if child.get_mapped() else (False, None)
            if ok:
                # What is scrolled away is cut off at the edge of its list.
                x, y = max(clip[0], b.get_x()), max(clip[1], b.get_y())
                wide = min(clip[2], b.get_x() + b.get_width()) - x
                high = min(clip[3], b.get_y() + b.get_height()) - y
                if wide > 0 and high > 0:
                    whole = b.get_x(), b.get_y(), b.get_width(), b.get_height()
                    show(child, whole, (x, y, wide, high), clip)
            child = child.get_next_sibling()

    def show(w, whole, b, clip):
        centre = clip[1] <= whole[1] + whole[3]/2 <= clip[3]
        if isinstance(w, Gtk.Button):
            has = w.has_css_class
            flags = (LIT*(has('lit') or has('primary')) | OFF*(not w.get_sensitive()) |
                     FLAT*(has('quiet') or has('tab') or has('ghost') or has('close')) |
                     PICTURE*(has('thumb') or has('swatch')))
            found.append(Item(QUIET, 0, *b, 0 if flags & PICTURE else .6))
            found.append(Item(BUTTON, flags, *b))
        elif isinstance(w, Gtk.Label):
            # A label can be wider than its words: only those need a calm background.
            words = w.get_layout().get_pixel_size()[0] if w.get_text() else 0
            left = whole[0] + max(0, whole[2] - words) * side(w)
            if words:
                found.append(Item(QUIET, 0, left, b[1], min(words, whole[2]), b[3], .10))
            return
        elif isinstance(w, (Gtk.Entry, Gtk.PasswordEntry)):
            found.append(Item(QUIET, 0, *b, .12))
            found.append(Item(BUTTON, OFF*(not w.get_sensitive()), *b))
            return
        elif getattr(w, 'dots', False):  # a name the painter draws itself
            return
        elif isinstance(w, (Gtk.TextView, Gtk.DrawingArea, Gtk.Picture)):
            found.append(Item(QUIET, 0, *b, .06 if isinstance(w, Gtk.TextView) else 0))
            ring = getattr(w, 'ring', None)
            if ring:
                part, colour = ring()
                found.append(Item(RING, 0, *whole, part, rgb(colour)))
            return
        elif isinstance(w, Gtk.Scale):
            a, z = w.get_slider_range()[-2:]
            long = max(1, whole[2] - 12)
            found.append(Item(QUIET, 0, *b, .12))
            if centre:
                found.append(Item(SLIDER, 0, whole[0] + 6, whole[1], long, whole[3], ((a + z)/2 - 6) / long, ink))
            return
        elif isinstance(w, (Gtk.ProgressBar, Gtk.LevelBar)):
            full = (w.get_fraction() if isinstance(w, Gtk.ProgressBar) else
                    (w.get_value() - w.get_min_value()) / ((w.get_max_value() - w.get_min_value()) or 1))
            found.append(Item(QUIET, 0, *b, .06))
            if centre:
                found.append(Item(SLIDER, 1, whole[0] + 6, whole[1], max(1, whole[2] - 12), whole[3], full, ink))
            return
        elif isinstance(w, Gtk.Switch):
            knob = w.get_last_child()
            ok, k = knob.compute_bounds(w)
            room = whole[2] - k.get_width() - 6
            at = (k.get_x() - 3) / room if ok and room > 0 else w.get_active()
            found.append(Item(QUIET, 0, *b, 0))
            if centre:
                found.append(Item(SWITCH, OFF*(not w.get_sensitive()), *whole, at, ink))
            return
        elif isinstance(w, Gtk.CheckButton):
            ok, k = w.get_first_child().compute_bounds(area)
            if ok and centre:
                box = k.get_x(), k.get_y(), k.get_width(), k.get_height()
                found.append(Item(QUIET, 0, *box, 0))
                found.append(Item(CHECK, 0, *box, w.get_active(), ink))
        elif isinstance(w, Gtk.Separator):
            if centre:
                found.append(Item(RULE, 0, *whole))
            return
        elif isinstance(w, Gtk.ListBoxRow) and w.is_selected():
            found.append(Item(BUTTON, LIT, *b))
        walk(w, (b[0], b[1], b[0] + b[2], b[1] + b[3]) if isinstance(w, Gtk.ScrolledWindow) else clip)

    walk(root, (0, 0, area.get_width(), area.get_height()))
    return found


class Sheet(Skin):
    """The skin of one card or sheet. It watches its own window: the mouse, and what changes on it."""
    LOOK = .1  # seconds between looks for a change

    def __init__(self, lib, root, colours, word=None, sock=None):
        super().__init__(lib, sock, self.layout_items, 1/40)
        self.root, self.word, self.accent, self.ink = root, word, colours[0], rgb(colours[1])
        self.looked, self.later = 0, 0
        self.colours(*colours)
        self.connect('realize', lambda *_: self.get_frame_clock().connect('after-paint', self.painted))

    def layout_items(self, area):
        found = [Item(PANEL, 0, 0, 0, area.get_width(), area.get_height())] + items_of(area, self.root, self.accent)
        if self.word and getattr(self.word[0], 'dots', True):
            ok, b = self.word[0].compute_bounds(area)
            if ok:
                found.append(Item(WORD, 0, b.get_x(), b.get_y(), b.get_width(), b.get_height(), 0, self.ink,
                                  self.word[1].encode()[:8]))
        return found

    def painted(self, *_):
        """The window was drawn again, so a word or a value may be new. Never looks more often than needed."""
        if self.later:
            return
        wait = self.looked + self.LOOK - time.monotonic()
        if wait > 0:
            self.later = GLib.timeout_add(int(wait * 1000) + 1, self.look)
        else:
            self.look()

    def look(self):
        self.later, self.looked = 0, time.monotonic()
        self.refresh()
        return False

    def draw(self, a, cr, w, h):
        self.frame = 1/28 if w * h > 900000 else 1/40  # a sheet as big as the screen costs more
        super().draw(a, cr, w, h)

    def mouse(self, _c, x, y):
        self.pointer.at = x, y
        self.wake()

    def gone(self, _c):
        if self.pointer.at:
            x, y = self.pointer.at
            self.pointer.at = x, -300 if y < self.get_height()/2 else self.get_height() + 300
            self.wake()


class Picture(Gtk.DrawingArea):
    """A window's picture in characters. Under the mouse it clears, so you can read what is there."""
    REACH = 95

    def __init__(self, lib, ground):
        super().__init__(hexpand=True, vexpand=True)
        self.lib, self.ground = lib, tuple(int(ground.lstrip('#')[i:i+2], 16)/255 for i in (0, 2, 4))
        self.source = self.small = self.drawn = self.near = None
        self.set_draw_func(self.draw)
        move = Gtk.EventControllerMotion()
        move.connect('enter', self.look)
        move.connect('motion', self.look)
        move.connect('leave', lambda *_: self.look())
        self.add_controller(move)

    def put(self, surface):
        self.source, self.small = surface, None
        self.queue_draw()

    def look(self, _c=None, x=None, y=None):
        self.near = None if x is None else (x, y)
        self.queue_draw()

    def draw(self, _a, cr, w, h):
        if not self.source:
            return
        k = max(1, min(4, self.get_scale_factor()))
        iw, ih = self.source.get_width(), self.source.get_height()
        fit = min(w*k / iw, h*k / ih)
        wide, high = max(1, round(iw*fit)), max(1, round(ih*fit))
        if not self.small or (self.small.get_width(), self.small.get_height()) != (wide, high):
            self.small, self.drawn = (cairo.ImageSurface(cairo.FORMAT_ARGB32, wide, high) for _ in range(2))
            c = cairo.Context(self.small)
            c.set_source_rgb(*self.ground)
            c.paint()
            c.scale(wide/iw, high/ih)
            c.set_source_surface(self.source, 0, 0)
            c.get_source().set_filter(cairo.FILTER_GOOD)
            c.paint()
            self.memory = [ct.c_char.from_buffer(s.get_data()) for s in (self.small, self.drawn)]
        self.small.flush()
        self.drawn.flush()
        left, top = (w - wide/k) / 2, (h - high/k) / 2
        x, y = ((self.near[0] - left)*k, (self.near[1] - top)*k) if self.near else (0, 0)
        self.lib.strip_picture(*(ct.addressof(m) for m in self.memory), wide, high, x, y, self.REACH*k if self.near else 0)
        self.drawn.mark_dirty()
        cr.translate(left, top)
        cr.scale(1/k, 1/k)
        cr.set_source_surface(self.drawn, 0, 0)
        cr.paint()
