#!/usr/bin/python3
"""Arrange windows (Alt+Shift+A): every layout as a picture of characters before anything moves.

The big picture shows the real windows where they would go. Arrows or the mouse look at a layout; Enter, a click
or its key takes it. Tab gives the main place to the next window and dragging one window onto another swaps them.
U puts everything back where it was before the last time.
"""
import ctypes as ct
import fcntl
import io
import json
import os
from pathlib import Path
import signal
import socket
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import awmlib as dl
import formations
import lang
import overview

KEYS = '123456789bcdefg'
GLIDE = .24


def undo_file():
    return dl.runtime() / 'awm/arranged.json'


def targets(st):
    """(windows to arrange, how many stay where they are). The focused one comes first."""
    apps = [w for w in st.get('windows', []) if dl.is_app(w) and w.get('id') is not None and w.get('position')
            and w.get('size') and not w.get('suspended')]
    free = [w for w in apps if not dl.hands_off(w)]
    return sorted(free, key=lambda w: (not w.get('is_focused'), w['id'])), len(apps) - len(free)


def same(w, kept):
    return all(w.get(k) == kept.get(k) for k in ('id', 'pid', 'app_id'))


class Line:
    """One connection to the canvas for many small requests."""
    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(4)
        self.sock.connect(str(path))
        self.lines = self.sock.makefile('rb')

    def ask(self, *requests):
        self.sock.sendall(b''.join(json.dumps(r).encode() + b'\n' for r in requests))
        return [json.loads(self.lines.readline()) for _ in requests]

    def state(self):
        return self.ask('State')[0]['Ok']['State']


def move(wid, x, y):
    return {'Move': {'window': wid, 'to': [round(x), round(y)]}}


def resize(wid, w, h):
    return {'Resize': {'window': wid, 'to': [round(w), round(h)]}}


def glide(line, starts, ends):
    """All windows travel together, fast at first and softly at the end."""
    began = time.monotonic()
    while (t := (time.monotonic() - began) / GLIDE) < 1:
        k = 1 - (1 - t) ** 3
        line.ask(*(move(wid, x + (ends[wid][0] - x) * k, y + (ends[wid][1] - y) * k) for wid, (x, y) in starts.items()))
        time.sleep(1 / 90)
    line.ask(*(move(wid, *spot) for wid, spot in ends.items()))


def fly(line, zoom, x, y):
    line.ask({'Zoom': round(zoom, 4)}, {'Camera': [x, y]})


def land(line, zoom, x, y):
    """Aim once more if an app that took its new size late pushed the view."""
    for _ in range(3):
        time.sleep(.3)
        st = line.state()
        at = dl.camera(st)
        if abs(at[0] - x) <= 1 and abs(at[1] - y) <= 1 and abs(dl.zoom(st) - zoom) < .003:
            return
        fly(line, zoom, x, y)


def remember(st, wins):
    dl.write_json(undo_file(), {'camera': list(dl.camera(st)), 'zoom': dl.zoom(st), 'windows': [
        {k: w.get(k) for k in ('id', 'pid', 'app_id', 'position', 'size')} for w in wins]})


def kept_windows(st):
    """What U would put back: (what was kept, [(window now, window then)])."""
    kept = dl.read_json(undo_file(), {})
    pairs = [(w, old) for old in kept.get('windows', []) for w in targets(st)[0] if same(w, old)] if isinstance(kept, dict) else []
    return kept, pairs


def put_back(sock):
    line = Line(sock)
    st = line.state()
    kept, pairs = kept_windows(st)
    if not pairs:
        return
    overview.forget()
    line.ask(*(resize(w['id'], *old['size']) for w, old in pairs))
    fly(line, kept['zoom'], *kept['camera'])
    glide(line, {w['id']: w['position'] for w, _ in pairs}, {w['id']: old['position'] for w, old in pairs})
    land(line, kept['zoom'], *kept['camera'])
    undo_file().unlink(missing_ok=True)


def apply(sock, chosen, places):
    line = Line(sock)
    st = line.state()
    now = {w['id']: w for w in targets(st)[0]}
    wins = [now[w['id']] for w in chosen if w['id'] in now and same(now[w['id']], w)]
    if len(wins) != len(places):
        print('The windows changed, nothing was moved', file=sys.stderr)
        return
    remember(st, wins)
    overview.forget()
    view, bar = dl.viewport(st), dl.bar_room(st)
    zoom = dl.zoom(st)
    cx = dl.camera(st)[0] - (bar[2] - bar[0]) / 2 / zoom
    cy = dl.camera(st)[1] - (bar[1] - bar[3]) / 2 / zoom
    main = wins[0]['id']
    line.ask({'Focus': main})
    least = 1.0
    for turn in range(2):
        zoom, aside, spots = formations.plan(places, view, bar, least)
        goal = cx + aside[0], cy + aside[1]
        fly(line, zoom, *goal)
        line.ask(*(resize(w['id'], s[2], s[3]) for w, s in zip(wins, spots)))
        ends = {w['id']: (cx + s[0], cy + s[1]) for w, s in zip(wins, spots)}
        glide(line, {w['id']: w['position'] for w in wins}, ends)
        time.sleep(.3)
        now = {w['id']: w for w in line.state()['windows']}
        wins = [now[w['id']] for w in wins if w['id'] in now]
        if len(wins) != len(spots):
            return
        over = max(max(w['size'][0] / s[2], w['size'][1] / s[3]) for w, s in zip(wins, spots))
        if over <= 1.01:
            break
        least = min(4, over / zoom)
    line.ask(*(move(wid, *spot) for wid, spot in ends.items()))
    land(line, zoom, *goal)
    if not any(w['id'] == main and w.get('is_focused') for w in line.state()['windows']):
        line.ask({'Focus': main})
        land(line, zoom, *goal)
    ids = {w['id'] for w in wins}
    overview.formed([w for w in line.state()['windows'] if w['id'] in ids], (*goal, zoom))


CSS = """
window { background: transparent; }
.panel { background: #101724; border-radius: 22px; border: 1px solid #435167; padding: 18px; color: #ecf3ff; font: 13px Sans; }
.dim { color: #adbed5; font-size: 12px; }
button { background: #1c273a; color: #edf4ff; border-radius: 12px; border: 1px solid #33445d; box-shadow: none; padding: 7px 9px; }
button:hover, button.lit { border-color: #76dfd0; }
button:focus { outline: none; }
.name { font-weight: bold; }
.lit .name { color: #91ebd6; }
"""


def box(cr, x, y, w, h, size, fill=''):
    """A frame of characters, filled with one of them."""
    dx, dy = size * .602, size * 1.05
    cols, lines = max(2, int(w / dx)), max(2, int(h / dy))
    dx, dy = w / cols, h / lines
    cr.set_font_size(size)
    edge = '+' + '-' * (cols - 2) + '+'
    for r in range(lines):
        for c, ch in enumerate(edge if r in (0, lines - 1) else '|' + (fill or ' ') * (cols - 2) + '|'):
            if ch != ' ':
                cr.move_to(x + c*dx, y + (r + .78)*dy)
                cr.show_text(ch)


def spot(place, w, h, gap):
    x, y, wide, high = place
    return x*w + gap/2, y*h + gap/2, max(8, wide*w - gap), max(8, high*h - gap)


def build(Gtk, Gdk, GLib, Pango, cairo, LS):
    import chars
    import jump
    import tint

    def face(cr):
        cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)

    class Mini(Gtk.DrawingArea):
        """One layout, small."""
        def __init__(self, places, high, wide):
            super().__init__(halign=Gtk.Align.CENTER, can_target=False)
            self.places = places
            self.set_size_request(round(wide), round(high))
            self.set_draw_func(self.draw)

        def draw(self, _a, cr, w, h):
            face(cr)
            lit = self.get_parent().get_parent().has_css_class('lit')
            for i, place in enumerate(self.places):
                cr.set_source_rgba(*chars.tone('#86e0d1' if lit or not i else '#93a2bd'), 1 if lit else .8)
                box(cr, *spot(place, w, h, 3), 7.5, '' if i else '#' if lit else ':')

    class Stage(Gtk.DrawingArea):
        """The windows themselves, in characters, at the places they would get. They travel when the layout changes."""
        def __init__(self, lib, wins, wide, high, swap):
            super().__init__(halign=Gtk.Align.CENTER)
            self.lib, self.order, self.swap = lib, list(wins), swap
            self.at = {w['id']: (.5, .5, 0, 0) for w in wins}
            self.start, self.goal, self.began = {}, {}, 0
            self.pictures, self.held, self.over = {}, None, None
            self.set_size_request(wide, high)
            self.set_draw_func(self.draw)
            drag = Gtk.GestureDrag()
            drag.connect('drag-begin', self.grab)
            drag.connect('drag-update', self.carry)
            drag.connect('drag-end', self.drop)
            self.add_controller(drag)

        def show(self, order, places):
            self.order = list(order)
            self.start, self.goal = dict(self.at), {w['id']: p for w, p in zip(order, places)}
            if not self.began:
                self.add_tick_callback(self.tick)
            self.began = time.monotonic()

        def tick(self, *_):
            t = min(1, (time.monotonic() - self.began) / .2)
            k = 1 - (1 - t) ** 3
            self.at = {i: tuple(a + (b - a) * k for a, b in zip(self.start[i], goal)) for i, goal in self.goal.items()}
            self.queue_draw()
            if t < 1:
                return True
            self.began = 0
            return False

        def under(self, x, y):
            for w in self.order:
                a, b, c, d = spot(self.at[w['id']], self.get_width(), self.get_height(), 8)
                if a <= x <= a + c and b <= y <= b + d:
                    return w['id']
            return None

        def grab(self, _g, x, y):
            self.held, self.from_, self.over = self.under(x, y), (x, y), None
            self.queue_draw()

        def carry(self, _g, dx, dy):
            self.over = self.under(self.from_[0] + dx, self.from_[1] + dy)
            self.queue_draw()

        def drop(self, _g, dx, dy):
            held, other = self.held, self.under(self.from_[0] + dx, self.from_[1] + dy)
            self.held = self.over = None
            self.queue_draw()
            if held is not None and other is not None:
                self.swap(held, other if other != held else None)

        def put(self, wid, surface):
            self.pictures[wid] = surface
            self.queue_draw()

        def picture(self, cr, source, x, y, w, h):
            """The window from its top left corner, as wide as its place."""
            k = max(1, min(4, self.get_scale_factor()))
            wide, high = max(1, round(w*k)), max(1, round(h*k))
            small = cairo.ImageSurface(cairo.FORMAT_ARGB32, wide, high)
            c = cairo.Context(small)
            c.set_source_rgb(*chars.tone('#141b2a'))
            c.paint()
            grow = max(wide / source.get_width(), high / source.get_height())
            c.scale(grow, grow)
            c.set_source_surface(source, 0, 0)
            c.get_source().set_filter(cairo.FILTER_BILINEAR)
            c.paint()
            if self.lib:
                small.flush()
                drawn = cairo.ImageSurface(cairo.FORMAT_ARGB32, wide, high)
                memory = [ct.c_char.from_buffer(s.get_data()) for s in (small, drawn)]
                self.lib.strip_picture(*(ct.addressof(m) for m in memory), wide, high, 0, 0, 0)
                drawn.mark_dirty()
                small = drawn
            cr.save()
            cr.translate(x, y)
            cr.scale(1/k, 1/k)
            cr.set_source_surface(small, 0, 0)
            cr.paint_with_alpha(.9)
            cr.restore()

        def draw(self, _a, cr, w, h):
            face(cr)
            for n, win in reversed(list(enumerate(self.order))):
                x, y, wide, high = spot(self.at[win['id']], w, h, 8)
                cr.set_source_rgba(*chars.tone('#141b2a'), .94)
                cr.rectangle(x, y, wide, high)
                cr.fill()
                source = self.pictures.get(win['id'])
                if source and wide > 24 and high > 24:
                    self.picture(cr, source, x + 7, y + 11, wide - 14, high - 22)
                lit = win['id'] in (self.held, self.over) or not n and self.held is None
                cr.set_source_rgba(*chars.tone('#86e0d1' if lit else '#93a2bd'), 1 if lit else .75)
                box(cr, x, y, wide, high, 11)
                self.title(cr, win, n, x, y, wide, lit)

        def title(self, cr, win, n, x, y, wide, lit):
            cr.set_font_size(11)
            one = cr.text_extents('M').x_advance
            text = f'[{"*" if not n else n + 1}] {win.get("app_id") or "?"}'[:max(0, int(wide / one) - 4)]
            if len(text) < 3:
                return
            long = lang.advance(cr, text)
            cr.set_source_rgb(*chars.tone('#141b2a'))
            cr.rectangle(x + one*1.5, y, long + one, 12.5)
            cr.fill()
            cr.set_source_rgb(*chars.tone('#86e0d1' if lit else '#edf2ff'))
            cr.move_to(x + one*2, y + 9.5)
            lang.show_text(cr, lang.own(text))

    class View:
        def __init__(self, st, sock):
            self.sock, self.loop, self.result = sock, GLib.MainLoop(), None
            self.order, self.stay = targets(st)
            view, bar = dl.viewport(st), dl.bar_room(st)
            room = view[0] - bar[0] - bar[2], view[1] - bar[1] - bar[3]
            self.options = formations.options(len(self.order), room[0] / room[1])[:len(KEYS)]
            self.at, self.mouse, self.tiles = 0, None, []
            self.undo = bool(kept_windows(st)[1])
            lang.follow()
            tint.wear()
            fancy = dl.cards_ascii()
            self.lib = lib = chars.painter() if fancy else None
            win = self.win = Gtk.Window(title='Arrange windows', decorated=False, resizable=False)
            LS.init_for_window(win)
            LS.set_namespace(win, 'awm-arrange')
            LS.set_layer(win, LS.Layer.OVERLAY)
            LS.set_exclusive_zone(win, -1)
            LS.set_keyboard_mode(win, LS.KeyboardMode.EXCLUSIVE)
            style = Gtk.CssProvider()
            tint.css(style, CSS + (chars.PANEL if fancy else ''))
            Gtk.StyleContext.add_provider_for_display(win.get_display(), style, 810)

            panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, css_classes=['panel'])
            top, word = Gtk.Box(spacing=10), None
            if lib:
                word = chars.heading('ARRANGE', lib), 'ARRANGE'
                top.append(word[0])
            self.name = Gtk.Label(hexpand=True, xalign=.5, css_classes=['name'])
            top.append(self.name)
            if self.undo:
                back = Gtk.Button(label='[U] Put back' if lib else 'Put back')
                back.connect('clicked', lambda *_: self.finish('back'))
                top.append(back)
            close = Gtk.Button(label='[x]' if lib else 'Esc  ×', css_classes=['close'] if lib else [])
            close.connect('clicked', lambda *_: self.finish())
            top.append(close)
            panel.append(top)

            across = min(6 if view[0] >= 1100 else 4, max(1, len(self.options)))
            self.cols = across if len(self.options) <= across else -(-len(self.options) // -(-len(self.options) // across))
            lines = -(-len(self.options) // self.cols) if self.options else 0
            small = 62 if view[1] < 1000 else 74
            high = min(view[1] - 230 - lines * (small + 50), (view[0] - 120) * room[1] / room[0], 620)
            self.stage = Stage(lib, self.order, round(max(200, high) * room[0] / room[1]), round(max(200, high)), self.swap)
            if self.order:
                panel.append(self.stage)
            grid = Gtk.Grid(column_spacing=8, row_spacing=8, column_homogeneous=True, halign=Gtk.Align.CENTER)
            for i, (name, places) in enumerate(self.options):
                inside = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
                inside.append(Mini(places, small, small * room[0] / room[1]))
                caption = Gtk.Box(spacing=6, halign=Gtk.Align.CENTER)
                caption.append(Gtk.Label(label=f'[{KEYS[i].upper()}]', css_classes=['dim']))
                caption.append(Gtk.Label(label=name, css_classes=['name']))
                inside.append(caption)
                tile = Gtk.Button(child=inside, focusable=False)
                tile.connect('clicked', lambda _b, n=i: self.take(n))
                move = Gtk.EventControllerMotion()
                move.connect('enter', lambda _c, x, y, n=i: self.hover(n, x, y))
                move.connect('motion', lambda _c, x, y, n=i: self.hover(n, x, y))
                tile.add_controller(move)
                self.tiles.append(tile)
                grid.attach(tile, i % self.cols, i // self.cols, 1, 1)
            panel.append(grid)
            self.hint = Gtk.Label(css_classes=['dim'], xalign=.5, ellipsize=Pango.EllipsizeMode.END)
            panel.append(self.hint)
            self.hint.set_text('← → choose   ·   Enter arrange   ·   Tab next main window   ·   Drag to swap   ·   Esc close'
                               if self.order else 'No open windows to arrange. Press Esc to close.')
            if self.stay:
                panel.append(Gtk.Label(css_classes=['dim'], xalign=.5, label=f'{self.stay} protected, not moved'))
            keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
            keys.connect('key-pressed', self.key)
            win.add_controller(keys)
            win.connect('close-request', lambda *_: self.finish())
            if lib:
                stack = chars.dressed(panel, word=word, sock=sock, lib=lib)
                stack.skin.origin = lambda: ((view[0] - stack.get_width()) / 2, (view[1] - stack.get_height()) / 2)
                win.set_child(stack)
            else:
                win.set_child(chars.framed(panel) if fancy else panel)
            if self.options:
                self.choose(0)
            threading.Thread(target=self.load, args=(self.stage.get_size_request()[0],), daemon=True).start()

        def load(self, longest):
            for w in list(self.order):
                data = jump.thumbnail(w, self.sock, longest)
                if data:
                    GLib.idle_add(lambda i=w['id'], s=cairo.ImageSurface.create_from_png(io.BytesIO(data)): self.stage.put(i, s) and False)

        def choose(self, at):
            self.at = at % len(self.options)
            for n, tile in enumerate(self.tiles):
                (tile.add_css_class if n == self.at else tile.remove_css_class)('lit')
                tile.get_child().get_first_child().queue_draw()
            self.name.set_text(self.options[self.at][0])
            self.stage.show(self.order, self.options[self.at][1])

        def hover(self, n, x, y):
            """Only a mouse that moves chooses: it may just happen to rest where the view opens."""
            before, self.mouse = self.mouse, (n, x, y)
            if before and before != self.mouse and n != self.at:
                self.choose(n)

        def swap(self, held, other):
            """A window dropped on another trades places with it. A click sends it to the main place."""
            ids = [w['id'] for w in self.order]
            a, b = ids.index(held), ids.index(other) if other is not None else 0
            self.order[a], self.order[b] = self.order[b], self.order[a]
            self.choose(self.at)

        def take(self, n):
            self.finish((self.order, self.options[n][1]))

        def finish(self, result=None):
            if self.result is None:
                self.result = result
            self.loop.quit()
            return False

        def key(self, _c, val, _code, state):
            step = {Gdk.KEY_Left: -1, Gdk.KEY_Right: 1, Gdk.KEY_Up: -self.cols, Gdk.KEY_Down: self.cols}.get(val)
            letter = chr(Gdk.keyval_to_unicode(val)).lower()
            if val == Gdk.KEY_Escape:
                self.finish()
            elif state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SUPER_MASK):
                if letter == 'a':
                    self.finish()
            elif letter == 'u' and self.undo:
                self.finish('back')
            elif not self.options:
                return True
            elif step:
                if abs(step) == 1 or 0 <= self.at + step < len(self.options):
                    self.choose(self.at + step)
            elif val in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
                turn = -1 if val == Gdk.KEY_ISO_Left_Tab else 1
                self.order = self.order[turn:] + self.order[:turn]
                self.choose(self.at)
            elif val in (Gdk.KEY_Return, Gdk.KEY_KP_Enter, Gdk.KEY_space):
                self.take(self.at)
            elif letter in KEYS and letter.strip() and KEYS.index(letter) < len(self.options):
                self.take(KEYS.index(letter))
            return True

        def run(self):
            try:
                from gi.repository import GLibUnix
                add_signal = GLibUnix.signal_add
            except (ImportError, AttributeError):
                add_signal = GLib.unix_signal_add
            add_signal(GLib.PRIORITY_DEFAULT, signal.SIGTERM, self.finish)
            self.win.present()
            self.loop.run()
            self.win.destroy()
            Gdk.Display.get_default().sync()
            return self.result

    return View


def main():
    layer = 'libgtk4-layer-shell.so.0'
    preload = os.environ.get('LD_PRELOAD', '')
    if 'libgtk4-layer-shell' not in preload:
        os.execve(sys.executable, [sys.executable, *sys.argv], dict(os.environ, LD_PRELOAD=layer + (':' + preload if preload else '')))
    import cairo
    import gi
    gi.require_version('Gtk', '4.0')
    gi.require_version('Gtk4LayerShell', '1.0')
    from gi.repository import Gtk, Gdk, GLib, Pango, Gtk4LayerShell as LS
    sock = dl.ipc_socket()
    if not sock or dl.display_name() != os.environ.get('WAYLAND_DISPLAY'):
        sys.exit('Start this inside AsciiWm')
    with dl.widget_pid_path('arrange').with_suffix('.lock').open('a') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            sys.exit(0)
        dl.write_pid('arrange', os.getpid())
        try:
            GLib.set_prgname('awm-arrange')
            Gtk.init()
            result = build(Gtk, Gdk, GLib, Pango, cairo, LS)(dl.state() or {}, sock).run()
        finally:
            if dl.read_pid('arrange') == os.getpid():
                dl.clear_pid('arrange')
        if result == 'back':
            put_back(sock)
        elif result:
            apply(sock, *result)


if __name__ == '__main__':
    main()
