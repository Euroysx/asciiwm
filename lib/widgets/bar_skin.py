"""The bar, every card, sheet and menu drawn from characters that follow the pointer.

lib/eye/strip.c does the drawing. This side tells it where the islands, gauges and controls
are, feeds it the pointer, and stops asking for frames as soon as everything has settled.
"""
import base64
import ctypes as ct
from functools import lru_cache
import io
import json
from pathlib import Path
import socket
import threading
import time

import cairo
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import GLib, Gtk  # noqa: E402

import awmlib as dl  # noqa: E402
import tint  # noqa: E402

ISLAND, QUIET, BUTTON, GAUGE, BOX, FRAME, CLOCK, PANEL, SLIDER, SWITCH, WORD, RULE, CHECK, RING, DATE, LYRICS = range(16)
LIT, FLAT, OFF, PICTURE, HELD = 1, 2, 4, 8, 16  # flags of a panel's BUTTON
WARN = '#ff838b'
FRAME_TIME = 1 / 62
REST, MOVING = .034, .012


class Item(ct.Structure):
    _fields_ = [('kind', ct.c_int32), ('flags', ct.c_int32), ('x', ct.c_float), ('y', ct.c_float), ('w', ct.c_float),
                ('h', ct.c_float), ('value', ct.c_float), ('colour', ct.c_uint32), ('text', ct.c_char * 8)]


def rgb(text):
    return int(dl.shade('#' + text.lstrip('#')[:6])[1:], 16)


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


STROKES = {
    'apps': '3,3 4,3 4,4 3,4 3,3;8,3 9,3 9,4 8,4 8,3;13,3 14,3 14,4 13,4 13,3;3,8 4,8 4,9 3,9 3,8;8,8 9,8 9,9 8,9 8,8;13,8 14,8 14,9 13,9 13,8;3,13 4,13 4,14 3,14 3,13;8,13 9,13 9,14 8,14 8,13;13,13 14,13 14,14 13,14 13,13',
    'widgets': '2,2 7,2 7,7 2,7 2,2;9,5 12,2 15,5 12,8 9,5;2,10 7,10 7,15 2,15 2,10;10,10 15,10 15,15 10,15 10,10',
    'screenshot_region': '2,6 2,2 6,2;11,2 15,2 15,6;2,11 2,15 6,15;11,15 15,15 15,11;6,8 11,8;8.5,5.5 8.5,10.5',
    'videocam': '2,4 11,4 11,13 2,13 2,4;11,7 15,4 15,13 11,10',
    'content_paste': '6,3 3,3 3,15 14,15 14,3 11,3;6,2 11,2 11,5 6,5 6,2;6,8 11,8;6,11 10,11',
    'document_scanner': '2,5 2,2 5,2;12,2 15,2 15,5;2,12 2,15 5,15;12,15 15,15 15,12;5,6 12,6;8.5,6 8.5,12',
    'colorize': '2,15 3,11 12,2 15,5 6,14 2,15;8,4 13,9;5,10 8,10',
    'edit_note': '2,3 11,3;2,7 8,7;2,11 5,11;7,15 8,12 14,6 16,8 10,14 7,15',
    'calculate': '3,2 14,2 14,15 3,15 3,2;5,5 12,5;6,9 7,9;10,9 11,9;6,12 7,12;10,12 11,12',
    'fullscreen': '1,6 1,1 6,1;11,1 16,1 16,6;1,11 1,16 6,16;11,16 16,16 16,11',
    'filter_center_focus': '2,6 2,2 6,2;11,2 15,2 15,6;2,11 2,15 6,15;11,15 15,15 15,11;@8.5,8.5,2.5',
    'wifi': '1,6 4,4 8.5,3 13,4 16,6;4,9 6,7.5 8.5,7 11,7.5 13,9;7,12 8.5,11.5 10,12;8.5,14 8.5,14.5',
    'wifi_find': '1,6 4,4 8.5,3 13,4 16,6;4,9 6,7.5 8,7;7,12 8,12;@12,11,2;14,13 16,15',
    'wifi_off': '1,6 3,5;7,3 11,3 16,6;4,9 7,8;11,8 13,9;7,12 9,12;2,2 15,15',
    'lan': '3,2 14,2 14,11 11,11 11,14 6,14 6,11 3,11 3,2;6,5 6,7;9,5 9,7;12,5 12,7',
    'bluetooth': '4,4 13,12 8,16 8,1 13,5 4,13',
    'bluetooth_connected': '4,4 13,12 8,16 8,1 13,5 4,13;2,8 2,9;15,8 15,9',
    'bluetooth_disabled': '2,2 15,15;8,5 8,1 13,5 11,7;4,13 8,9 8,16 11,13',
    'coffee': '2,5 12,5 12,10 10,13 4,13 2,10 2,5;12,6 15,6 15,9 12,10;2,15.5 13,15.5;5,1 5,2;9,1 9,2',
    'update': '2,7 3,4 6,2 11,2 14,5 15,9 13,13 10,15 5,14 3,12;1,4 2,8 6,7;8,5 8,9 11,10',
    'check': '2,9 6,13 15,4',
    'music_note': '7,12 7,4 14,2 14,10;@4.5,12,2.5;@11.5,10,2.5',
    'play_arrow': '5,2 15,8.5 5,15 5,2',
    'pause': '5,3 5,14;6,3 6,14;11,3 11,14;12,3 12,14',
    'memory': '4,4 13,4 13,13 4,13 4,4;7,7 10,7 10,10 7,10 7,7;6,2 6,4;11,2 11,4;6,13 6,15;11,13 11,15;2,6 4,6;2,11 4,11;13,6 15,6;13,11 15,11',
    'memory_alt': '1,5 16,5 16,12 1,12 1,5;4,8 4,9;8,8 8,9;12,8 12,9;4,12 4,14;8,12 8,14;12,12 12,14',
    'developer_board': '2,4 15,4 15,13 2,13 2,4;@7,8.5,2.5;12,7 12,10;4,15 10,15',
    'volume_up': '2,6 5,6 9,3 9,14 5,11 2,11 2,6;11,6 12,8.5 11,11;14,4 16,8.5 14,13',
    'volume_down': '2,6 5,6 9,3 9,14 5,11 2,11 2,6;12,6 13,8.5 12,11',
    'volume_off': '2,6 5,6 9,3 9,14 5,11 2,11 2,6;12,7 15,10;12,10 15,7',
    'mic': '6,4 7,2 10,2 11,4 11,8 10,10 7,10 6,8 6,4;3,8 4,11 7,13 10,13 13,11 14,8;8.5,13 8.5,16',
    'mic_off': '2,2 15,15;7,3 8,2 10,2 11,4 11,7;3,8 4,11 7,13 10,13;8.5,13 8.5,16',
    'brightness_6': '@8.5,8.5,4;8.5,1 8.5,2;8.5,15 8.5,16;1,8.5 2,8.5;15,8.5 16,8.5;3,3 4,4;13,13 14,14;3,14 4,13;13,4 14,3',
    'battery_full': '2,5 13,5 13,12 2,12 2,5;15,7 15,10;5,8.5 10,8.5',
    'bolt': '10,1 3,10 8,10 7,16 14,7 9,7 10,1',
    'wallpaper': '2,3 15,3 15,14 2,14 2,3;2,12 6,8 9,11 12,9 15,12;@11,6,1',
    'power_settings_new': '8.5,1 8.5,8;4,4 2,7 2,11 5,14 8.5,15 12,14 15,11 15,7 13,4',
    'tune': '2,5 6,5;10,5 15,5;@8,5,2;2,12 9,12;13,12 15,12;@11,12,2',
    'bedtime': '10,2 6,2 3,5 2,9 4,13 8,15 12,14 15,10 11,11 8,8 8,5 10,2',
    'cloud': '3,13 1,11 1,9 3,7 5,7 6,5 9,4 12,5 13,8 15,8 16,11 14,13 3,13',
    'partly_cloudy_day': '@5,6,4;3,13 3,10 6,9 9,6 12,7 13,9 16,10 15,13 3,13',
    'partly_cloudy_night': '7,2 3,3 1,7 4,10;7,2 6,5 8,7;3,13 3,10 6,9 9,6 12,7 13,9 16,10 15,13 3,13',
    'foggy': '2,4 10,4;6,7 15,7;2,10 11,10;5,13 15,13',
    'rainy': '3,9 1,7 2,5 5,5 8,2 12,3 13,5 16,6 15,9 3,9;5,12 4,14;9,12 8,14;13,12 12,14',
    'weather_snowy': '8.5,1 8.5,16;2,5 15,12;2,12 15,5;6,2 8.5,4 11,2;6,15 8.5,13 11,15',
    'thunderstorm': '3,9 1,7 2,5 5,5 8,2 12,3 13,5 16,6 15,9 12,9;9,7 6,12 10,12 8,16',
    'terminal': '1,3 16,3 16,14 1,14 1,3;4,6 7,8.5 4,11;9,11 12,11',
    'folder': '1,3 7,3 9,5 16,5 16,14 1,14 1,3;1,7 16,7',
    'public': '@8.5,8.5,7;8.5,1.5 6,5 6,12 8.5,15.5 11,12 11,5 8.5,1.5;2,8.5 15,8.5',
    'code': '5,5 1,9 5,13;12,5 16,9 12,13;10,2 7,15',
    'description': '3,2 10,2 14,6 14,15 3,15 3,2;10,2 10,6 14,6;6,9 11,9;6,12 10,12',
    'close': '3,3 14,14;3,14 14,3',
    'notifications': '3,12 4,10 4,7 6,4 8.5,3 11,4 13,7 13,10 14,12 3,12;7,14.5 10,14.5;8.5,1 8.5,3',
    'notifications_off': '2,2 15,15;3,12 4,10 4,7;7,3.5 8.5,3 11,4 13,7 13,9;3,12 11,12;7,14.5 10,14.5',
    'fiber_manual_record': '@8.5,8.5,6;@8.5,8.5,2',
    'videocam': '2,4 11,4 11,13 2,13 2,4;11,8 15,5 15,12 11,9',
    'usb': '5,1 12,1 12,6 5,6 5,1;3,6 14,6 14,16 3,16 3,6;7,3.5 7.5,3.5;9.5,3.5 10,3.5',
    'check_circle': '@8.5,8.5,6.5;5,8.5 7.5,11 12,6',
    'visibility': '1,8.5 4,5 8.5,3.5 13,5 16,8.5 13,12 8.5,13.5 4,12 1,8.5;@8.5,8.5,2.3',
    'gpp_good': '8.5,1 15,3.5 15,8 13,12 8.5,16 4,12 2,8 2,3.5 8.5,1;5.5,8 7.5,10 11.5,6',
    'gpp_maybe': '8.5,1 15,3.5 15,8 13,12 8.5,16 4,12 2,8 2,3.5 8.5,1;8.5,5 8.5,8;8.5,11 8.5,11.2',
    'gpp_bad': '8.5,1 15,3.5 15,8 13,12 8.5,16 4,12 2,8 2,3.5 8.5,1;6.5,6 10.5,10;10.5,6 6.5,10',
    'spark': '8.5,1 8.5,16;1,8.5 16,8.5;3,3 14,14;14,3 3,14',
    'timer': '@8.5,9.5,6;6.5,1 10.5,1;8.5,6 8.5,9.5 11,11',
    'local_cafe': '2,5 12,5 12,10 10,13 4,13 2,10 2,5;12,6 15,6 15,9 12,10;2,15.5 13,15.5',
    'chat': '2,2 15,2 15,11 8,11 4,15 4,11 2,11 2,2;5,5 12,5;5,8 10,8',
}
STROKES['clear_day'] = STROKES['light_mode'] = STROKES['brightness_6']
STROKES['dark_mode'] = STROKES['bedtime']


def draw_symbol(cr, name, width, height):
    cr.save()
    size = min(width, height)
    cr.translate((width - size) / 2, (height - size) / 2)
    cr.scale(size / 17, size / 17)
    cr.set_line_width(1.6)
    cr.set_line_cap(cairo.LINE_CAP_ROUND)
    cr.set_line_join(cairo.LINE_JOIN_ROUND)
    for stroke in STROKES[name].split(';'):
        cr.new_sub_path()
        if stroke.startswith('@'):
            cr.arc(*map(float, stroke[1:].split(',')), 0, 6.283185307179586)
        else:
            for point in stroke.split():
                cr.line_to(*map(float, point.split(',')))
    cr.stroke()
    cr.restore()


class Symbol(Gtk.DrawingArea):
    def __init__(self, name, size):
        super().__init__(content_width=size, content_height=size, css_classes=['glyph'],
                         halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.name = name
        self.set_draw_func(self.paint)

    def set_text(self, name):
        if name != self.name:
            self.name = name
            self.queue_draw()

    def paint(self, area, cr, width, height):
        ink = self.get_style_context().get_color()
        cr.set_source_rgba(ink.red, ink.green, ink.blue, ink.alpha)
        draw_symbol(cr, self.name, width, height)


def symbol(font, name, size=16):
    if font:
        return Gtk.Label(label=name, css_classes=['glyph'], halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
    return Symbol(name, size)


def css(p, accent):
    return f"""
window {{ background: transparent; }}
popover contents {{ background: {p['bg']}; color: {p['text']}; border: 1px solid {p['line']}; }}
popover.drop, popover.drop > contents {{ background: transparent; border: 0; border-radius: 0; box-shadow: none; padding: 0; margin: 0; }}
.island {{ background: alpha({p['bg']}, .90); border: 1px solid alpha({p['line']}, .75);
          border-radius: 21px; padding: 3px 6px; min-height: 34px; }}
.island label {{ color: {p['text']}; font-family: 'Google Sans Flex','Inter','Noto Sans',sans-serif; }}
.island .sub {{ color: {p['dim']}; font-size: 10px; }}
.island .main {{ font-size: 12px; font-weight: 600; }}
.island .main.below {{ font-size: 10px; font-weight: 700; margin-top: -2px; }}
.island .clock {{ font-size: 15px; font-weight: 700; font-feature-settings: 'tnum'; }}
.island .glyph {{ font-family: 'Material Symbols Rounded'; font-size: 14px; }}
.island .word {{ font-size: 7px; font-weight: 800; }}
.island .num {{ font-size: 9px; font-weight: 700; font-feature-settings: 'tnum'; }}
.island button {{ background: transparent; border: 0; box-shadow: none; outline: none;
                 border-radius: 16px; padding: 0 5px; min-height: 32px; min-width: 22px;
                 transition: background 120ms cubic-bezier(.2,.75,.25,1); }}
.island button:hover {{ background: alpha({p['text']}, .10); }}
.island button:active {{ background: alpha({p['text']}, .18); }}
.island button.lit {{ background: alpha({accent}, .26); }}
.island button.hot {{ background: alpha({WARN}, .30); }}
.island button.hot label {{ color: {WARN}; }}
.island button.tool {{ padding: 0 4px; }}
.island button.tool .glyph {{ font-size: 18px; }}
.island drawingarea.glyph {{ color: {p['text']}; }}
.island button .glyph {{ transition: transform 110ms ease-out, color 110ms ease-out; }}
.island button:hover .glyph {{ transform: scale(1.18); color: {accent}; }}
.island button.app.focused {{ background: alpha({accent}, .22); }}
.dash {{ background: {p['dim']}; border-radius: 2px; min-height: 3px; min-width: 4px;
        transition: min-width 170ms cubic-bezier(.2,.82,.29,1), background 120ms ease-out; }}
.focused .dash {{ background: {accent}; min-width: 16px; }}
.asleep image {{ opacity: .38; }}
.asleep .dash {{ background: alpha({p['dim']}, .35); }}
.swatch {{ background: {accent}; border-radius: 99px; min-width: 12px; min-height: 12px; }}
"""


@lru_cache(maxsize=16)
def tooltip_frame(accent, shown):
    import chars
    w, h = chars.CW * 3, chars.CH * 3
    frame = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    chars.draw_frame(None, cairo.Context(frame), w, h, accent)
    data = io.BytesIO()
    frame.write_to_png(data)
    return base64.b64encode(data.getvalue()).decode('ascii')


def tooltip_css(accent, text, ground):
    return f"""
tooltip.background {{ background: {ground}; border-radius: 0; box-shadow: none; padding: 0 4px;
                      border: solid transparent; border-width: 12px 7px;
                      border-image: url("data:image/png;base64,{tooltip_frame(accent, dl.shade(accent))}") 12 7 repeat; }}
tooltip.background label {{ color: {text}; font: bold 11px 'DejaVu Sans Mono', monospace; text-shadow: none; }}
"""


def ascii_css(p, accent):
    """On top of css(): the characters behind the words replace every surface."""
    return tooltip_css(accent, p['text'], p['bg']) + f"""
.island {{ background: transparent; border-color: transparent; }}
.island label {{ font-family: 'JetBrains Mono','DejaVu Sans Mono',monospace; }}
.island .main {{ font-size: 11px; font-weight: 700; }}
.island .word {{ font-size: 9px; font-weight: 700; }}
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
        self.moving = 0
        self.origin = lambda: (0, 0)
        self.pointer = Pointer(sock, self.wake) if sock else Near()
        self.set_draw_func(self.draw)
        self.chosen = ()
        tint.skins.add(self)
        tint.watch()
        if sock:
            self.pointer.start()

    def switch(self, on):
        self.set_visible(on)
        (self.pointer.on.set if on else self.pointer.on.clear)()
        if on:
            self.touch()

    def colours(self, *values):
        self.chosen = values
        self.lib.strip_colours((ct.c_uint32 * 6)(*map(rgb, values)))
        self.queue_draw()

    def recolour(self):
        if self.chosen:
            self.colours(*self.chosen)
        self.touch()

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
                self.step(FRAME_TIME)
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
                if b and isinstance(child, (Gtk.Label, Gtk.Image, Symbol)) and b[2] > 0:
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
            words = w.get_layout().get_pixel_size()[0] if w.get_text() else 0
            left = whole[0] + max(0, whole[2] - words) * side(w)
            if words:
                found.append(Item(QUIET, 0, left, b[1], min(words, whole[2]), b[3], .10))
            return
        elif isinstance(w, (Gtk.Entry, Gtk.PasswordEntry)):
            found.append(Item(QUIET, 0, *b, .12))
            found.append(Item(BUTTON, OFF*(not w.get_sensitive()), *b))
            return
        elif getattr(w, 'dots', False):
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
    LOOK = .1

    def __init__(self, lib, root, colours, word=None, sock=None):
        super().__init__(lib, sock, self.layout_items, 1/40)
        self.root, self.word, self.accent, self.ink = root, word, colours[0], colours[1]
        self.looked, self.later = 0, 0
        self.colours(*colours)
        self.connect('realize', lambda *_: self.get_frame_clock().connect('after-paint', self.painted))

    def layout_items(self, area):
        found = [Item(PANEL, 0, 0, 0, area.get_width(), area.get_height())] + items_of(area, self.root, self.accent)
        if self.word and getattr(self.word[0], 'dots', True):
            ok, b = self.word[0].compute_bounds(area)
            if ok:
                found.append(Item(WORD, 0, b.get_x(), b.get_y(), b.get_width(), b.get_height(), 0, rgb(self.ink),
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
        self.frame = 1/28 if w * h > 900000 else 1/40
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
        self.lib, self.ground = lib, tuple(v / 255 for v in rgb(ground).to_bytes(3, 'big'))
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
