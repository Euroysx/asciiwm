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
        LS.set_margin(self.win, LS.Edge.BOTTOM, MARGIN)
        LS.set_margin(self.win, LS.Edge.RIGHT, MARGIN)
        LS.set_exclusive_zone(self.win, -1)
        try:
            LS.set_keyboard_mode(self.win, LS.KeyboardMode.NONE)
        except Exception:
            pass

        self.area = Gtk.DrawingArea()
        self.area.set_content_width(W)
        self.area.set_content_height(H)
        self.area.set_draw_func(self.draw)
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

    # ------------------------------------------------------------ drawing
    def draw(self, area, cr, w, h):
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
        cr.show_text('AWM   /   MAP')

        st = self.st or {}
        zoom = dl.zoom(st) * 100
        n = len(st.get('windows', []))
        cr.set_font_size(9.5)
        cr.set_source_rgba(*cairo_rgba(DIM, 1))
        txt = f'{zoom:.0f}%   {n} win'
        ext = cr.text_extents(txt)
        cr.move_to(w - 42 - ext.width, 22)
        cr.show_text(txt)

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
            msg = 'empty canvas'
            ext = cr.text_extents(msg)
            cr.move_to(mx + mw / 2 - ext.width / 2, my + mh / 2)
            cr.show_text(msg)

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
                cr.show_text(short(win.get('app_id') or '?', max(4, int(sw / 5.6))))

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
        hint = 'click: focus/jump   right: fit   scroll: zoom'
        if self.hover is not None:
            win = next((q for q in ws if q.get('id') == self.hover), None)
            if win:
                hint = (win.get('title') or win.get('app_id') or '')[:52]
        cr.move_to(14, h - 10)
        cr.show_text(hint)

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
            self.area.queue_draw()

    def motion(self, _c, x, y):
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
            self.area.queue_draw()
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