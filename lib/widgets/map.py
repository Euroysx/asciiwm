#!/usr/bin/python3
"""Canvas minimap: a layer-shell overlay with every window and the viewport.

Click a window to focus it, click empty space to jump there, right-click to fit,
scroll to zoom. It is a wlr-layer-shell surface, so it floats above the canvas
without becoming a window in the inventory.
"""
import atexit
import math
import os
import signal
import sys
from pathlib import Path

LIB = 'libgtk4-layer-shell.so.0'
if ('libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', '')):
    env = dict(os.environ)
    env['LD_PRELOAD'] = LIB + (':' + env['LD_PRELOAD'] if env.get('LD_PRELOAD') else '')
    os.execve(sys.executable, [sys.executable] + sys.argv, env)

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import awmlib as dl  # noqa: E402

import gi  # noqa: E402

gi.require_version('Gtk', '4.0')
try:
    gi.require_version('Gtk4LayerShell', '1.0')
    from gi.repository import Gtk4LayerShell as LS  # noqa: E402
except (ValueError, ImportError):
    sys.exit('awm-map: gtk4-layer-shell is not installed')

from gi.repository import Gtk, Gdk, GLib  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
import chars  # noqa: E402
import lang  # noqa: E402
from kit import rounded_rect, cairo_rgba, TEAL  # noqa: E402

W, H = 340, 236
MARGIN = 18
HEAD = '#86e0d1'
BORDER = '#35435a'
TEXT = '#edf2ff'
DIM = '#8fa0bb'


def short(app: str, n: int = 11) -> str:
    app = (app or '?').replace('awm-', '')
    return app if len(app) <= n else app[:n - 1] + '…'


class Map:
    def __init__(self):
        if os.environ.get('XDG_CURRENT_DESKTOP') != 'asciiwm':
            sys.exit('awm-map: start this inside AsciiWm')
        self.st = dl.state() or {}
        self.hover = None
        self.loop = None
        self.transform = (1, 0, 0)
        self.map_rect = (12, 38, W - 24, H - 38 - 26)
        self.hits = []
        self.close_rect = (W - 32, 8, 24, 22)

        GLib.set_prgname('awm-map')
        Gtk.init()
        lang.follow(mirror=False)

        self.win = Gtk.Window(title='AsciiWm · Map', decorated=False)
        self.win.set_default_size(W, H)
        self.win.set_resizable(False)
        display = self.win.get_display() or Gdk.Display.get_default()
        css = Gtk.CssProvider()
        css.load_from_string('window { background: transparent; }')
        if display is not None:
            Gtk.StyleContext.add_provider_for_display(display, css,
                                                      Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
        LS.init_for_window(self.win)
        LS.set_namespace(self.win, 'awm-map')
        LS.set_layer(self.win, LS.Layer.OVERLAY)
        for edge in (LS.Edge.BOTTOM, LS.Edge.RIGHT):
            LS.set_anchor(self.win, edge, True)
        self.room = None
        self.place()
        LS.set_exclusive_zone(self.win, -1)
        try:
            LS.set_keyboard_mode(self.win, LS.KeyboardMode.NONE)
        except Exception:
            pass

        self.area = Gtk.DrawingArea()
        self.area.set_content_width(W)
        self.area.set_content_height(H)
        self.area.set_draw_func(self.draw)
        self.skin = None
        lib = chars.painter() if dl.cards_ascii() else None
        if lib:
            import bar_skin
            self.skin = bar_skin.Skin(lib, None, self.layout_items, 1/40)
            self.skin.colours(*chars.COLOURS)
            self.skin.switch(True)
            stack = Gtk.Overlay(child=self.skin)
            stack.add_overlay(self.area)
            stack.set_measure_overlay(self.area, True)
            self.win.set_child(stack)
        else:
            self.win.set_child(chars.framed(self.area) if dl.cards_ascii() else self.area)

        click = Gtk.GestureClick()
        click.set_button(1)
        click.connect('pressed', self.clicked)
        self.area.add_controller(click)
        right = Gtk.GestureClick()
        right.set_button(3)
        right.connect('pressed', self.right_click)
        self.area.add_controller(right)
        motion = Gtk.EventControllerMotion()
        motion.connect('motion', self.motion)
        motion.connect('leave', lambda *_: self.set_hover(None))
        self.area.add_controller(motion)
        scroll = Gtk.EventControllerScroll()
        scroll.set_flags(Gtk.EventControllerScrollFlags.VERTICAL)
        scroll.connect('scroll', self.scroll)
        self.area.add_controller(scroll)

        self.win.connect('close-request', self.on_close)
        try:
            dl.write_pid('map', os.getpid())
            atexit.register(lambda: dl.clear_pid('map'))
        except OSError:
            pass
        signal.signal(signal.SIGTERM, lambda *_: GLib.idle_add(self.win.close))
        signal.signal(signal.SIGINT, lambda *_: GLib.idle_add(self.win.close))

    def place(self):
        """In the corner, clear of a status bar at the bottom or right."""
        room = dl.bar_room(self.st)
        if room != self.room:
            self.room = room
            LS.set_margin(self.win, LS.Edge.BOTTOM, max(MARGIN, room[3]))
            LS.set_margin(self.win, LS.Edge.RIGHT, max(MARGIN, room[2]))

    def on_close(self, *_):
        dl.clear_pid('map')
        GLib.idle_add(self._quit)
        return False

    def _quit(self):
        if self.loop:
            self.loop.quit()
        return False

    # ------------------------------------------------------------ geometry
    def world(self):
        st = self.st
        ws = [w for w in st.get('windows', []) if w.get('position') and w.get('size')]
        cx, cy = dl.camera(st)
        vw, vh = dl.viewport(st)
        z = dl.zoom(st)
        hw, hh = vw / (2 * z), vh / (2 * z)
        xs = [cx - hw, cx + hw]
        ys = [cy - hh, cy + hh]
        for w in ws:
            x, y = w['position']
            cw, ch = w['size']
            xs += [x - cw / 2, x + cw / 2]
            ys += [y - ch / 2, y + ch / 2]
        x0, x1 = min(xs) - 40, max(xs) + 40
        y0, y1 = min(ys) - 40, max(ys) + 40
        return (x0, y0, x1, y1), ws

    # ------------------------------------------------------------ characters
    def places(self):
        """Every window and the view, in this map's pixels."""
        st = self.st or {}
        world, ws = self.world()
        t = self.transform = dl.map_transform(self.map_rect, world, pad=7)
        self.hits = []
        for win in ws:
            (x, y), (ww, wh) = win['position'], win['size']
            sx, sy = dl.world_to_map(x - ww / 2, y + wh / 2, t)
            self.hits.append((win, sx, sy, max(4, ww * t[0]), max(4, wh * t[0])))
        (cx, cy), (vw, vh), z = dl.camera(st), dl.viewport(st), dl.zoom(st)
        vx, vy = dl.world_to_map(cx - vw / (2 * z), cy + vh / (2 * z), t)
        return self.hits, (vx, vy, vw / z * t[0], vh / z * t[0])

    def layout_items(self, area):
        import bar_skin as skin
        Item, rgb = skin.Item, skin.rgb
        accent, text, dim = (rgb(c) for c in chars.COLOURS[:3])
        wins, view = self.places()
        found = [Item(skin.PANEL, 0, 0, 0, area.get_width(), area.get_height()),
                 *([Item(skin.WORD, 0, 14, 4, 80, 32, 0, text, b'MAP')] if lang.now == 'en' else []),
                 Item(skin.QUIET, 0, *self.map_rect, .3), Item(skin.QUIET, 0, 100, 8, W - 112, 22, .1),
                 Item(skin.QUIET, 0, 12, H - 22, W - 24, 14, .1), Item(skin.BUTTON, skin.FLAT, *self.close_rect)]
        for win, *box in wins:
            here = win.get('is_focused')
            found.append(Item(skin.BOX, 1 if here else 0, *box, 0,
                              accent if here else text if self.hover == win.get('id') else dim))
        return found + [Item(skin.FRAME, 0, *view)]

    def words(self, cr, w, h):
        """The skin draws the map; the names go on top."""
        st = self.st or {}
        cr.select_font_face(chars.FACE, 0, 1)

        def say(text, x, y, colour, size=9, right=False, back=False):
            cr.set_font_size(size)
            wide = lang.advance(cr, text)
            x -= wide if right else 0
            if back:
                cr.set_source_rgba(*cairo_rgba('#0a101a', .82))
                cr.rectangle(x - 2, y - size + 1, wide + 4, size + 2)
                cr.fill()
            cr.set_source_rgba(*cairo_rgba(colour, 1))
            cr.move_to(x, y)
            lang.show_text(cr, text)
        wins = self.hits
        if lang.now != 'en':  # the skin has no letters for it
            say(lang.t('MAP'), 16, 25, HEAD, 15)
        say(lang.t(f'{dl.zoom(st) * 100:.0f}%  {len(wins)} open'), w - 46, 23, DIM, right=True)
        say('[x]', w - 14, 23, DIM, 11, right=True)
        if not wins:
            say(lang.t('empty canvas'), w/2 - 34, h/2, DIM)
        for win, x, y, wide, high in wins:
            room = int((wide - 8) / 5)
            if room > 3 and high > 14:
                say(short(win.get('app_id') or '?', room), x + 5, y + 12, HEAD if win.get('is_focused') else TEXT, 8, back=True)
        hint = lang.t('click fly there  right-click all  scroll zoom')
        over = next((q for q, *_ in wins if q.get('id') == self.hover), None) if self.hover is not None else None
        if over:
            hint = ' '.join((over.get('title') or over.get('app_id') or '').split())
        cr.set_font_size(9)
        while hint and lang.advance(cr, hint) > w - 30:
            hint = hint[:-1]
        say(hint, 14, h - 11, DIM)

    # ------------------------------------------------------------ drawing
    def draw(self, area, cr, w, h):
        if self.skin:
            self.words(cr, w, h)
            return
        cr.set_source_rgba(*cairo_rgba('#0d131d', 0.0))
        cr.paint()
        rounded_rect(cr, 0.5, 0.5, w - 1, h - 1, 16)
        cr.set_source_rgba(*cairo_rgba('#141b2a', 0.95))
        cr.fill_preserve()
        cr.set_source_rgba(*cairo_rgba(BORDER, 1))
        cr.set_line_width(1)
        cr.stroke()

        cr.select_font_face('sans', 0, 1)
        cr.set_font_size(8.5)
        cr.set_source_rgba(*cairo_rgba(HEAD, 0.95))
        cr.move_to(16, 22)
        lang.show_text(cr, lang.t('AWM   /   MAP'))

        st = self.st or {}
        zoom = dl.zoom(st) * 100
        n = len(st.get('windows', []))
        cr.set_font_size(9.5)
        cr.set_source_rgba(*cairo_rgba(DIM, 1))
        txt = lang.t(f'{zoom:.0f}%   {n} win')
        cr.move_to(w - 42 - lang.advance(cr, txt), 22)
        lang.show_text(cr, txt)

        # close
        cr.set_font_size(13)
        cx, cy, cw, ch = self.close_rect
        cr.set_source_rgba(*cairo_rgba('#93a2bd', 0.95))
        ext = cr.text_extents('×')
        cr.move_to(cx + cw / 2 - ext.width / 2 - ext.x_bearing,
                   cy + ch / 2 + ext.height / 2 - 2)
        cr.show_text('×')

        # map background
        mx, my, mw, mh = self.map_rect
        rounded_rect(cr, mx, my, mw, mh, 10)
        cr.set_source_rgba(*cairo_rgba('#0a101a', 0.80))
        cr.fill_preserve()
        cr.set_source_rgba(*cairo_rgba('#223047', 1))
        cr.set_line_width(1)
        cr.stroke()

        world, ws = self.world()
        t = dl.map_transform((mx, my, mw, mh), world, pad=7)
        self.transform = t
        self.hits = []

        # faint origin cross
        ox, oy = dl.world_to_map(0, 0, t)
        if mx <= ox <= mx + mw and my <= oy <= my + mh:
            cr.set_source_rgba(*cairo_rgba('#3b4d68', 0.55))
            cr.set_line_width(1)
            cr.move_to(ox - 4, oy); cr.line_to(ox + 4, oy)
            cr.move_to(ox, oy - 4); cr.line_to(ox, oy + 4)
            cr.stroke()

        if not ws:
            cr.set_font_size(10)
            cr.set_source_rgba(*cairo_rgba(DIM, 0.9))
            msg = lang.t('empty canvas')
            cr.move_to(mx + mw / 2 - lang.advance(cr, msg) / 2, my + mh / 2)
            lang.show_text(cr, msg)

        for win in ws:
            x, y = win['position']
            ww, wh = win['size']
            sx, sy = dl.world_to_map(x - ww / 2, y + wh / 2, t)
            sw, sh = ww * t[0], wh * t[0]
            focused = win.get('is_focused')
            hover = self.hover == win.get('id')
            self.hits.append((win, sx, sy, max(2, sw), max(2, sh)))
            rounded_rect(cr, sx, sy, max(2, sw), max(2, sh), 2.5)
            if focused:
                cr.set_source_rgba(*cairo_rgba('#86e0d1', 0.82))
            elif hover:
                cr.set_source_rgba(*cairo_rgba('#4d6d92', 0.95))
            else:
                cr.set_source_rgba(*cairo_rgba('#2e405b', 0.95))
            cr.fill_preserve()
            cr.set_source_rgba(*cairo_rgba('#86e0d1' if focused else '#4a5f80', 1))
            cr.set_line_width(1)
            cr.stroke()
            if sw > 42 and sh > 14:
                cr.set_font_size(8)
                cr.set_source_rgba(*cairo_rgba('#0c1926' if focused else '#b6c3db', 1))
                cr.move_to(sx + 3, sy + min(sh - 4, 11))
                lang.show_text(cr, short(win.get('app_id') or '?', max(4, int(sw / 5.6))))

        # viewport rectangle
        cxw, cyw = dl.camera(st)
        vw, vh = dl.viewport(st)
        z = dl.zoom(st)
        vx, vy = dl.world_to_map(cxw - vw / (2 * z), cyw + vh / (2 * z), t)
        vw2, vh2 = (vw / z) * t[0], (vh / z) * t[0]
        cr.set_dash([4, 3], 0)
        cr.set_line_width(1)
        cr.set_source_rgba(*cairo_rgba('#edf2ff', 0.65))
        cr.rectangle(vx, vy, vw2, vh2)
        cr.stroke()
        cr.set_dash([], 0)

        # footer
        cr.set_font_size(8.5)
        cr.set_source_rgba(*cairo_rgba(DIM, 1))
        hint = lang.t('click: focus/jump   right: fit   scroll: zoom')
        if self.hover is not None:
            win = next((q for q in ws if q.get('id') == self.hover), None)
            if win:
                hint = (win.get('title') or win.get('app_id') or '')[:52]
        cr.move_to(14, h - 10)
        lang.show_text(cr, hint)

    # ------------------------------------------------------------ input
    def to_world(self, x, y):
        return dl.map_to_world(x, y, self.transform)

    def window_at(self, x, y):
        mx, my, mw, mh = self.map_rect
        if not (mx <= x <= mx + mw and my <= y <= my + mh):
            return None
        for win, sx, sy, sw, sh in reversed(self.hits):
            if sx <= x <= sx + sw and sy <= y <= sy + sh:
                return win
        return None

    def set_hover(self, wid):
        if wid != self.hover:
            self.hover = wid
            self.show()

    def show(self):
        if self.skin:
            self.skin.refresh()
        self.area.queue_draw()

    def motion(self, _c, x, y):
        if self.skin:
            self.skin.pointer.at = x, y
            self.skin.wake()
        win = self.window_at(x, y)
        self.set_hover(win.get('id') if win else None)

    def clicked(self, _g, _n, x, y):
        if (self.close_rect[0] <= x <= self.close_rect[0] + self.close_rect[2]
                and self.close_rect[1] <= y <= self.close_rect[1] + self.close_rect[3]):
            self.win.close()
            return
        win = self.window_at(x, y)
        if win:
            dl.canvas_msg('focus', '--id', str(win['id']))
            return
        mx, my, mw, mh = self.map_rect
        if mx <= x <= mx + mw and my <= y <= my + mh:
            wx, wy = self.to_world(x, y)
            dl.canvas_msg('camera', str(int(wx)), str(int(wy)))

    def right_click(self, _g, _n, x, y):
        mx, my, mw, mh = self.map_rect
        if mx <= x <= mx + mw and my <= y <= my + mh:
            dl.canvas_msg('action', 'zoom-to-fit')

    def scroll(self, _c, _dx, dy):
        z = dl.zoom(self.st)
        target = z * (1.2 if dy < 0 else 1 / 1.2)
        target = max(0.03, min(4.0, target))
        dl.canvas_msg('zoom', f'{target:.4f}')

    def reload(self):
        st = dl.state()
        if st:
            self.st = st
            self.show()
        return True

    def run(self):
        self.loop = None
        self.win.present()
        GLib.timeout_add(500, self.reload)
        self.loop = GLib.MainLoop()
        self.loop.run()


def main():
    m = Map()
    m.run()


if __name__ == '__main__':
    main()