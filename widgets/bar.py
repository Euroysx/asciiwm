#!/usr/bin/python3
"""AsciiWm status bar: five floating islands over the canvas.

Everything is drawn from characters that follow the pointer (bar_skin.py); Settings can switch that off.

  left    zoom ring and a live radar of the whole canvas (click to fly there)
  tools   apps, widgets, screenshot, record, clipboard, read text, colours, notes, calculator, focus mode
  middle  a running timer, the focused window, then every open window as its own icon
  links   system tray, weather, network speed, Wi-Fi, Bluetooth, keep awake, updates, notifications
  right   media, CPU, memory, GPU, volume, mic, brightness, battery, background, clock, settings, power

That is how it comes. Settings, Bar, Arrange puts any part into any island, in any order.

It hangs from any edge of the screen. At the left or right the same islands stand on top of each other,
without the words that need room. Settings writes the choice; the bar then starts itself again.

State is pushed by `asciiwm msg subscribe`, so the radar moves with the camera
and an idle canvas costs nothing. The accent follows the running background and
the surfaces follow the illogical-impulse palette when that shell is installed.
"""
import fcntl
import itertools
import json
import math
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import threading
import time

LIB = 'libgtk4-layer-shell.so.0'
if 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', ''):
    _env = dict(os.environ)
    _env['LD_PRELOAD'] = LIB + (':' + _env['LD_PRELOAD'] if _env.get('LD_PRELOAD') else '')
    os.execve(sys.executable, [sys.executable] + sys.argv, _env)
_rest = ':'.join(p for p in os.environ.pop('LD_PRELOAD', '').split(':') if p and 'libgtk4-layer-shell' not in p)
if _rest:
    os.environ['LD_PRELOAD'] = _rest

WL = Path(os.environ['WAYLAND_DISPLAY']).name
RUNTIME = Path(os.environ['XDG_RUNTIME_DIR'])
SECONDARY = sys.argv[2] if len(sys.argv) == 3 and sys.argv[1] == '--monitor' else None
if not SECONDARY:
    lock = (RUNTIME / f'awm-bar-{WL}.pid').open('a+')
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        sys.exit(0)
    lock.truncate(0)
    lock.write(str(os.getpid()))
    lock.flush()

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT), str(Path(__file__).resolve().parent)]

CHILD_ENV = dict(os.environ)
os.environ.setdefault('GTK_A11Y', 'none')
os.environ.setdefault('GSK_RENDERER', 'cairo')

import gi  # noqa: E402
gi.require_version('Gtk4LayerShell', '1.0')
from gi.repository import Gtk4LayerShell as LS  # noqa: E402
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk, Gio, GLib, Pango  # noqa: E402

import awmlib as dl  # noqa: E402
import desktop_data as dd  # noqa: E402
import gadgets  # noqa: E402
import bell  # noqa: E402
import island as live  # noqa: E402
import senses  # noqa: E402
from cat import Cat  # noqa: E402
from drives import Drives  # noqa: E402
import bar_date  # noqa: E402
from pulse_view import Pulse  # noqa: E402
import app_icons  # noqa: E402
import tray  # noqa: E402
import bar_skin as skin  # noqa: E402
from bar_skin import WARN, ascii_css, css  # noqa: E402
import lang  # noqa: E402
import way_back  # noqa: E402
import codex_usage
import guard_meter
import bt_charge
import tint  # noqa: E402
from kit import cairo_rgba, rounded_rect

NAME = 'asciiwm.bar'
SOCK = str(RUNTIME / 'asciiwm' / f'ipc-{WL}.sock')
ASCIIWM, AWM, AWMW = (str(ROOT / n) for n in ('asciiwm', 'awm', 'awmw'))

SCENES = {layer: (name, accent) for name, (layer, accent) in dl.BACKDROPS.items()}
STILL = ('still', dl.STILL_ACCENT)
SHELL_COLORS = dl.shell_colors()
Gtk.init()
MONITORS = Gdk.Display.get_default().get_monitors()


def connected():
    return {m.get_connector(): m for m in MONITORS if dl.connector(m.get_connector())}


DISPLAYS = connected()
OUTPUT = SECONDARY or next(iter(DISPLAYS), None)
if SECONDARY and SECONDARY not in DISPLAYS:
    sys.exit(0)
SIDE = dl.bar_side(OUTPUT)
TALL = SIDE in ('left', 'right')
MARGIN = 8
ICONS = 6 if TALL else 9
MOST_ICONS = 40
ZEN_MARK = 'awm-zen.json'
CAN_UPDATE = bool(shutil.which('checkupdates'))
# On a narrow screen the first of these go first. 'wide date' is the date in characters: after it comes the plain one.
DROP_ORDER = ('title', 'speed', 'cat', 'ocr', 'colors', 'calc', 'theme', 'brightness', 'compact media', 'notes', 'zen', 'weather', 'stats',
              'claude', 'gpu', 'guard', 'mic', 'background', 'updates', 'mini media', 'clipboard', 'wide date', 'media', 'date', 'radar', 'record', 'awake', 'bluetooth',
              'picker', 'bell')
WIDE_PARTS = {'zoom', 'radar', 'title', 'apps'}
LAST_RESORT = ('battery', 'volume', 'wifi', 'snip')


def making_room(idle=()):
    """What gives way, step by step: the name of a part, or how many icons are left."""
    early = DROP_ORDER.index('updates')
    return (*idle, *DROP_ORDER[:early], ICONS*2//3, *DROP_ORDER[early:], ICONS//3, *LAST_RESORT, 1, 0)


def tall_css():
    """On top of the others: a bar at the left or right."""
    return """
.island { padding: 6px 3px; min-width: 44px; min-height: 0; }
.island button { padding: 0; min-height: 29px; }
.island button.tool { padding: 0; min-height: 26px; }
.island .main { font-size: 11px; }
"""


WAY = way_back.Way()


def fly():
    """For what opens a window: the view goes to it at 100%, and back when it closes. Off with `awm center --bar off`."""
    if dl.prefs().get('bar_fly', True) is False:
        return {}
    WAY.leave()
    return {'AWM_FLY': '1', 'AWM_NO_CASCADE': ''}


def run(*cmd, **more):
    """Fire and forget, off the main loop; waits so no zombies are left."""
    env = dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK, **more)

    def work():
        try:
            subprocess.run([str(c) for c in cmd], env=env, timeout=30, stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except (OSError, subprocess.SubprocessError):
            pass
    threading.Thread(target=work, daemon=True).start()


def start(*cmd, **more):
    """Like run(), for things that stay open. Returns the process, in a group of its own."""
    try:
        proc = subprocess.Popen([str(c) for c in cmd], env=dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK, **more), start_new_session=True,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except OSError:
        return None
    threading.Thread(target=proc.wait, daemon=True).start()
    return proc


def lit(widget, on, cls='lit'):
    (widget.add_css_class if on else widget.remove_css_class)(cls)


def line(spacing=0, **kw):
    """Things along the bar: beside each other, or below each other where it stands."""
    return Gtk.Box(orientation=Gtk.Orientation.VERTICAL if TALL else Gtk.Orientation.HORIZONTAL, spacing=spacing, **kw)


def label(cls, text='', chars=0):
    lab = Gtk.Label(label=text, xalign=.5 if TALL else 0, css_classes=cls.split())
    if TALL:
        lab.set_justify(Gtk.Justification.CENTER)
    if chars:
        lab.set_ellipsize(Pango.EllipsizeMode.END)
        lab.set_width_chars(chars)
        lab.set_max_width_chars(chars)
    return lab


def button(child, tip, action, cls=''):
    b = Gtk.Button(child=child, css_classes=cls.split(), valign=Gtk.Align.CENTER, tooltip_text=tip)
    b.connect('clicked', lambda *_: action())
    b.connect('query-tooltip', hushed)
    return b


def hushed(b, *_):
    """No hint while a message hangs below the bar: they would cover each other."""
    talking = getattr(b.get_root(), 'talking', None)
    if talking and talking() or getattr(b, 'opened', False):
        b.stop_emission_by_name('query-tooltip')
    return False


def on_press(widget, number, action):
    g = Gtk.GestureClick(button=number, propagation_phase=Gtk.PropagationPhase.CAPTURE)
    g.connect('released', lambda _g, _n, x, y: action(x, y))
    widget.add_controller(g)


def on_scroll(widget, action):
    c = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL |
                                  Gtk.EventControllerScrollFlags.DISCRETE)
    c.connect('scroll', lambda _c, _dx, dy: bool(dy) and (action(dy < 0) or True))
    widget.add_controller(c)


class Pairs(Gtk.Grid):
    """Buttons two by two, without gaps where one is hidden."""
    def __init__(self, buttons):
        super().__init__(column_homogeneous=True)
        self.buttons, self.shown = buttons, []

    def clear(self):
        for b in self.shown:
            self.remove(b)
        self.shown = []

    def arrange(self):
        shown = [b for b in self.buttons if b.get_visible()]
        if shown != self.shown:
            for b in self.shown:
                self.remove(b)
            for n, b in enumerate(shown):
                self.attach(b, n % 2, n // 2, 1, 1)
            self.shown = shown


class Ring(Gtk.Overlay):
    def __init__(self, bar, glyph='', word='', size=28):
        super().__init__(valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER)
        self.bar, self.value, self.warn = bar, 0.0, False
        bar.rings.append(self)
        self.area = Gtk.DrawingArea(content_width=size, content_height=size)
        self.area.set_draw_func(self.draw)
        self.set_child(self.area)
        self.icon = skin.symbol(bar.symbols, glyph or 'check', 15)
        self.add_overlay(self.icon)
        self.text = label('num')
        self.text.set_halign(Gtk.Align.CENTER)
        self.text.set_valign(Gtk.Align.CENTER)
        self.add_overlay(self.text)
        self.symbol(glyph, word)
        self.shape()

    def shape(self):
        """A flower is wider than its circle and needs more room beside it."""
        room = 4 if TALL and self.bar.flowers else 0
        self.set_margin_top(room)
        self.set_margin_bottom(room)
        self.area.queue_draw()

    def symbol(self, glyph, word):
        self.text.set_visible(False)
        self.icon.set_visible(bool(glyph))
        if glyph:
            self.icon.set_text(glyph)

    def number(self, text):
        self.icon.set_visible(False)
        self.text.set_visible(True)
        self.text.set_text(text)

    def update(self, value, warn=False):
        value = max(0.0, min(1.0, value))
        if abs(value - self.value) > .004 or warn != self.warn:
            self.value, self.warn = value, warn
            self.area.queue_draw()
            self.bar.touch()

    def draw(self, _a, cr, w, h):
        if self.bar.ascii:
            return
        around = self.petals if self.bar.flowers else self.circle
        cr.set_line_width(1.8 if self.bar.flowers else 2.6)
        cr.set_line_cap(1)
        cr.set_line_join(1)
        cr.set_source_rgba(*cairo_rgba(self.bar.colors['line'], .7))
        around(cr, w, h, 1)
        if self.value > 0:
            cr.set_source_rgba(*cairo_rgba(WARN if self.warn else self.bar.accent))
            around(cr, w, h, self.value)

    @staticmethod
    def circle(cr, w, h, share):
        cr.arc(w/2, h/2, (min(w, h)/2 - 2) * .9, -math.pi/2, -math.pi/2 + 2*math.pi*share)
        cr.stroke()

    @staticmethod
    def petals(cr, w, h, share):
        """A flower of eight petals, drawn clockwise from the top as far as the share goes."""
        size = (min(w, h) / 2 - 1) * .9
        lobe, half = size * .31, math.pi / 8
        away = size - lobe
        notch = away * math.cos(half) + math.sqrt(lobe**2 - (away * math.sin(half))**2)
        reach = math.atan2(notch * math.sin(half), notch * math.cos(half) - away)
        cr.new_path()
        for n in range(math.ceil(share * 8)):
            at = -math.pi/2 + (2*n + 1) * half
            part = min(1, share * 8 - n)
            cr.arc(w/2 + math.cos(at) * away, h/2 + math.sin(at) * away, lobe, at - reach, at - reach + 2 * reach * part)
        if share >= 1:
            cr.close_path()
        cr.stroke()


class Radar(Gtk.DrawingArea):
    """Every window to scale, plus the frame you are looking through."""
    W, H = (44, 52) if TALL else (150, 32)

    def __init__(self, bar):
        super().__init__(content_width=self.W, content_height=self.H, valign=Gtk.Align.CENTER,
                         tooltip_text='Radar · click to fly there, scroll to zoom, right-click for the map')
        self.bar, self.hits, self.view = bar, [], (1, 0, 0)
        self.set_cursor(Gdk.Cursor.new_from_name('pointer'))
        self.set_draw_func(self.draw)
        on_press(self, 1, self.fly)
        on_press(self, 3, lambda *_: run(AWMW, 'toggle', 'map'))
        on_scroll(self, bar.zoom_step)

    def place(self, w, h):
        """Where everything goes: ([x, y, w, h, window], ...) and the viewport's frame."""
        st, wins = self.bar.st, self.bar.windows
        self.hits = []
        if not st:
            return [], None
        box = dl.view_box(st)
        world = box
        if wins:
            b = dl.bbox(wins)
            world = (min(b[0], box[0]), min(b[1], box[1]), max(b[2], box[2]), max(b[3], box[3]))
        t = self.view = dl.map_transform((0, 0, w, h), world, pad=4)
        boxes = []
        for win in sorted(wins, key=lambda q: bool(q.get('is_focused'))):
            ww, wh = win['size']
            x, y = dl.world_to_map(win['position'][0] - ww/2, win['position'][1] + wh/2, t)
            sw, sh = max(3, ww*t[0]), max(3, wh*t[0])
            self.hits.append((win['id'], x, y, sw, sh))
            boxes.append((x, y, sw, sh, win))
        x, y = dl.world_to_map(box[0], box[3], t)
        return boxes, (x, y, (box[2]-box[0])*t[0], (box[3]-box[1])*t[0])

    def draw(self, _a, cr, w, h):
        c = self.bar.colors
        boxes, frame = self.place(w, h)
        if self.bar.ascii:
            return
        rounded_rect(cr, .5, .5, w-1, h-1, 10)
        cr.set_source_rgba(*cairo_rgba(c['raised'], .55))
        cr.fill_preserve()
        cr.clip()
        if not frame:
            return
        for x, y, sw, sh, win in boxes:
            rounded_rect(cr, x, y, sw, sh, min(2, sw/3, sh/3))
            if win.get('is_focused'):
                cr.set_source_rgba(*cairo_rgba(self.bar.accent, .95))
            else:
                cr.set_source_rgba(*cairo_rgba(c['dim'], .25 if win.get('suspended') else .62))
            cr.fill()
        rounded_rect(cr, *frame, 3)
        cr.set_source_rgba(*cairo_rgba(c['text'], .10))
        cr.fill_preserve()
        cr.set_source_rgba(*cairo_rgba(c['text'], .9))
        cr.set_line_width(1.2)
        cr.stroke()

    def fly(self, x, y):
        for wid, wx, wy, w, h in reversed(self.hits):
            if wx-1 <= x <= wx+w+1 and wy-1 <= y <= wy+h+1:
                self.bar.go(wid)
                return
        cx, cy = dl.map_to_world(x, y, self.view)
        run(ASCIIWM, 'msg', 'camera', str(round(cx)), str(round(cy)))


class App(Gtk.Button):
    """One window: its icon over a dash that stretches when focused."""
    def __init__(self, bar, win):
        super().__init__(css_classes=['app'], valign=Gtk.Align.CENTER)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, valign=Gtk.Align.CENTER)
        app_id = win.get('app_id') or ''
        gicon = bar.icon(app_id)
        if bar.ascii_icons:
            image = app_icons.Icon(self, 20)
            image.original.set_from_gicon(gicon)
            image.refresh(app_id)
        else:
            image = Gtk.Image.new_from_gicon(gicon)
            image.set_pixel_size(20)
        box.append(image)
        box.append(Gtk.Box(css_classes=['dash'], halign=Gtk.Align.CENTER))
        self.set_child(box)
        self.connect('clicked', lambda *_: bar.go(win['id']))

    def update(self, win):
        self.set_css_classes(['app'] + ['focused']*bool(win.get('is_focused')) + ['asleep']*bool(win.get('suspended')))
        title = ' '.join((win.get('title') or win.get('app_id') or 'Window').split())
        self.set_tooltip_text(title[:90] + ' · suspended, click to relaunch' if win.get('suspended') else lang.own(title[:90]))


class Bar:
    def __init__(self):
        self.loop = GLib.MainLoop()
        self.st, self.windows, self.apps = {}, [], {}
        self.queued, self.lock = None, threading.Lock()
        self.icons, self.player, self.cpu = {}, None, None
        self.accent, self.scene = STILL[1], STILL[0]
        self.colors, self.palette_mtime = dl.shell_palette(), self.mtime()
        self.wake, self.link_wake = threading.Event(), threading.Event()
        self.stream = None
        self.stopping = False
        self.hidden, self.half_days, self.clock_size = dl.bar_hidden(), dl.clock_12(), dl.clock_size()
        self.rings, self.cards, self.menus = [], {}, {}
        self.flowers = dl.bar_rings() == 'flower'

        win = self.win = Gtk.Window(title='AsciiWm Bar', decorated=False, resizable=False)
        win.talking = self.talking
        families = {f.get_name() for f in win.get_pango_context().list_families()}
        self.symbols = 'Material Symbols Rounded' in families
        self.theme = Gtk.IconTheme.get_for_display(win.get_display())
        LS.init_for_window(win)
        if OUTPUT:
            LS.set_monitor(win, DISPLAYS[OUTPUT])
        LS.set_namespace(win, NAME.replace('.', '-'))
        LS.set_layer(win, LS.Layer.TOP)
        LS.set_exclusive_zone(win, (dl.BAR_SIDE_ROOM if TALL else dl.BAR_ROOM) - MARGIN)
        edge = getattr(LS.Edge, SIDE.upper())
        LS.set_anchor(win, edge, True)
        LS.set_margin(win, edge, MARGIN)
        LS.set_keyboard_mode(win, LS.KeyboardMode.NONE)
        win.connect('close-request', self.closed)
        self.style = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_display(win.get_display(), self.style,
                                                  Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
        self.wanted, self.fitted, self.drawn_date = {}, None, ()
        self.date_rows, self.date_size = dl.date_rows(), 1
        self.icons_shown, self.wide_date = ICONS, True
        self.monitor = self.monitor_watch = None
        win.connect('realize', self.shown_on)
        self.idle = ()
        row = self.row = line(8)
        lib = skin.load(ROOT / 'bar-strip.so')
        self.ascii = bool(lib) and dl.bar_ascii()
        self.ascii_icons = self.ascii and dl.prefs().get('ascii_icons', True) is not False
        self.skin = bar_date.Skin(lib, SOCK, self.layout_items) if lib else None
        if self.skin:
            self.skin.origin = self.corner
            stack = Gtk.Overlay(child=self.skin)
            stack.add_overlay(row)
            stack.set_measure_overlay(row, True)
            press = Gtk.GestureClick(button=0, propagation_phase=Gtk.PropagationPhase.CAPTURE)
            press.connect('pressed', lambda _g, _n, x, y: self.ascii and self.skin.ping(x, y))
            stack.add_controller(press)
        else:
            stack = Gtk.Overlay(child=row)
        win.set_child(stack)
        self.island, self.drops, self.parked, self.marked = None if TALL else live.Island(self), {}, [], None
        if self.island:
            stack.add_overlay(self.island)
        self.running, self.beat, self.song = None, 0, None
        self.alone, self.eyes_on, self.active, self.ears, self.eyes = True, '', OUTPUT, None, None
        self.restyle()
        self.units = {}
        for build in (self.middle, self.connections, self.toolbox, self.left, self.right):
            self.units.update(build())
        self.islands = tuple(line(css_classes=['island'], valign=Gtk.Align.CENTER) for _ in dl.BAR_HOMES)
        self.pairs, self.places = [], dl.bar_layout()
        self.settle()
        for island in self.islands:
            row.append(island)
        self.parts = {'radar': self.radar, 'title': self.focus_button, 'apps': self.strip, 'media': self.media,
                      'stats': self.stats, 'gpu': self.gpu, 'speed': self.speed, 'volume': self.volume, 'battery': self.battery,
                      'weather': self.weather, 'wifi': self.wifi, 'bluetooth': self.bluetooth, 'awake': self.awake,
                      'updates': self.updates, 'background': self.swatch, 'date': self.date, 'mic': self.mic,
                      'brightness': self.light, 'power': self.power, 'bell': self.bell, 'timer': self.timer, 'privacy': self.privacy, 'usb': self.usb,
                      'claude': self.claude, 'cat': self.cat, 'guard': self.guard, **self.kit}
        self.parts['tray'] = self.tray.box
        self.want(power=True, cat=True, **dict.fromkeys(self.kit, True))
        self.dress()

    def corner(self):
        """Where the bar starts on the screen."""
        (wide, high), w, h = self.screen(), self.skin.get_width(), self.skin.get_height()
        area = DISPLAYS[OUTPUT].get_geometry() if OUTPUT else Gdk.Rectangle()
        return (area.x + {'left': MARGIN, 'right': wide - w - MARGIN}.get(SIDE, (wide - w) / 2),
                area.y + {'top': MARGIN, 'bottom': high - h - MARGIN}.get(SIDE, (high - h) / 2))

    def settle(self):
        for pair in self.pairs:
            pair.clear()
        self.pairs = []
        for island in self.islands:
            while child := island.get_first_child():
                island.remove(child)
        for island, names in zip(self.islands, self.places):
            names = [name for name in names if name in self.units]
            island.set_spacing(4 if WIDE_PARTS.intersection(names) else 2 if set(names).difference(self.kit) else 0)
            for tools, run_of in itertools.groupby(names, key=self.kit.__contains__):
                widgets = [self.units[name] for name in run_of]
                if TALL and tools and len(widgets) > 1:
                    self.pairs.append(Pairs(widgets))
                    widgets = self.pairs[-1:]
                for w in widgets:
                    island.append(w)

    def left(self):
        self.zoom_ring = Ring(self, size=30)
        self.zoom_button = button(self.zoom_ring, 'Zoom · click for everything / back, scroll to zoom',
                                  lambda: run(AWM, 'fit', '--all'))
        on_scroll(self.zoom_button, self.zoom_step)
        self.radar = Radar(self)
        return {'zoom': self.zoom_button, 'radar': self.radar}

    def toolbox(self):
        self.kit = {}
        for name, glyph, word, tip, action in (
                ('launcher', 'apps', 'APPS', 'Apps · click again to close', lambda: self.menu('launcher', ROOT / 'launch', 'alt+d')),
                ('picker', 'widgets', 'ADD', 'All widgets · open or hide one', lambda: self.menu('picker', AWMW, 'pick')),
                ('snip', 'screenshot_region', 'SNIP', 'Screenshot · drag an area, right-click for the whole view',
                 lambda: start(AWM, 'snip')),
                ('record', 'videocam', 'REC', '', self.film),
                ('clipboard', 'content_paste', 'CLIP', 'Clipboard history', None),
                ('ocr', 'document_scanner', 'TEXT', 'Read text from the screen', None),
                ('colors', 'colorize', 'HUE', 'Pick colours from the screen', None),
                ('notes', 'edit_note', 'NOTE', 'Notes', None),
                ('calc', 'calculate', 'CALC', 'Calculator', None),
                ('theme', 'light_mode', 'DAY', '', lambda: self.act(lambda: dl.set_light(not dl.light(True)))),
                ('zen', 'filter_center_focus', 'ZEN', 'Focus mode · dim every other window',
                 lambda: self.act(lambda: subprocess.run([AWM, 'zen'], env=dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK), timeout=15,
                                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)))):
            text = skin.symbol(self.symbols, glyph, 18)
            self.kit[name] = button(text, tip, action or self.card(name), 'tool')
            if action is None:
                self.cards[name] = self.kit[name]
        if shortcut := dl.canvas_fullscreen_key():
            self.kit['fullscreen'] = button(skin.symbol(self.symbols, 'fullscreen', 18),
                                            'Toggle fullscreen for the whole canvas · ' + shortcut,
                                            lambda: run(ASCIIWM, 'msg', 'action', 'toggle-canvas-fullscreen'), 'tool')
        self.backlight = None
        self.day()
        tint.changed(self.day)
        on_press(self.kit['theme'], 3, lambda *_: dl.is_session() and run(AWM, 'night', 'toggle'))
        on_press(self.kit['snip'], 3, lambda *_: run(AWM, 'shot', '--copy'))
        return self.kit

    def day(self):
        """The button shows what a click brings: the sun in the dark, the moon in light mode."""
        self.colors = dl.shell_palette()
        self.kit['theme'].get_child().set_text('dark_mode' if dl.light() else 'light_mode')
        self.theme_hint()

    def theme_hint(self):
        tip = 'Dark mode' if dl.light() else 'Light mode'
        if self.backlight is not None:
            tip += f' · Scroll for brightness ({dd.screen_text(self.backlight)})'
        if dl.is_session():
            tip += ' · right-click for the night light'
        self.kit['theme'].set_tooltip_text(tip)

    @staticmethod
    def card(name):
        return lambda: run(AWMW, 'toggle', name, **fly())

    def menu(self, name, *cmd):
        """A list that closes when its button is clicked again."""
        old = self.menus.pop(name, None)
        if old and old.poll() is None:
            try:
                os.killpg(old.pid, signal.SIGTERM)
            except OSError:
                pass
            return
        self.menus[name] = start(*cmd, **fly())

    def film(self):
        start(AWM, 'record')
        GLib.timeout_add(900, lambda: self.wake.set() or False)

    def middle(self):
        self.app_name, self.app_title = label('sub', chars=20), label('main', chars=20)
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER)
        text.append(self.app_name)
        text.append(self.app_title)
        self.focus_button = button(text, 'Fit the focused window', lambda: run(AWM, 'fit'))
        self.strip = line(2)
        self.more = button(label('main'), 'Every window · Mission Control',
                           lambda: run(AWMW, 'toggle', 'mission'))
        self.icon_row = line(4)
        self.icon_row.append(self.strip)
        self.icon_row.append(self.more)
        self.timer_glyph, self.timer_text = skin.symbol(self.symbols, 'timer'), label('clock')
        timer = line(2 if TALL else 4)
        timer.append(self.timer_glyph)
        timer.append(self.timer_text)
        self.timer = button(timer, '', self.timer_click)
        self.timer.set_visible(False)
        self.privacy_glyph = skin.symbol(self.symbols, 'mic')
        self.privacy = button(self.privacy_glyph, '', self.card('mixer'), 'lit')
        self.privacy.set_visible(False)
        self.spies = {'mic': [], 'camera': []}
        return {'privacy': self.privacy, 'timer': self.timer, 'title': self.focus_button, 'apps': self.icon_row}

    def timer_click(self):
        name = self.running and self.running[0]
        if name == 'record':
            self.film()
        elif name:
            self.card('stopwatch' if name == 'stopwatch' else 'focus')()

    def count(self):
        now = live.timers()
        old, self.running = self.running, now
        if now:
            name, seconds, down = now
            text = live.clock(seconds, down)
            if TALL:
                text = text.replace(':', '\n')
            if not old or old[0] != name:
                glyph, tip = {'record': ('fiber_manual_record', 'Recording · click to stop and save'),
                              'focus': ('timer', 'Focus timer · click for the card'),
                              'break': ('local_cafe', 'Break · click for the card'),
                              'stopwatch': ('timer', 'Stopwatch · click for the card')}[name]
                self.timer_glyph.set_text(glyph)
                self.timer.set_tooltip_text(tip)
                lit(self.timer, name == 'record', 'hot')
            if text != self.timer_text.get_text():
                longer = len(text) != len(self.timer_text.get_text())
                self.timer_text.set_text(text)
                if self.ascii and not TALL:
                    self.timer_text.set_opacity(0)
                    self.timer_text.set_size_request(round(self.skin.lib.strip_clock_width(text.encode())) + 3, 29)
                if longer:
                    self.fit()
                self.touch()
        if bool(now) != self.wanted.get('timer', False):
            self.want(timer=now)
            self.fit()
        if old and old[2] and old[1] < 2 and (not now or now[0] != old[0]):
            self.tell('timer', 'local_cafe' if old[0] == 'focus' else 'timer',
                      lang.t('Time for a break') if old[0] == 'focus' else lang.t('Break is over'), under=self.timer,
                      action=lambda _left: self.card('focus')())
        if now and not self.beat:
            self.beat = GLib.timeout_add(250, self.count)
        elif not now:
            self.beat = 0
        return bool(now)

    def tell(self, kind, *what, under=None, late=False, **more):
        """True when the bar could show it. It hangs below `under`, the part it is about, or else below the bell."""
        shown = bool(self.island and dl.island() and self.in_use() and self.eyes_on is not None)
        if shown:
            part = next((p for p in (under, self.bell, self.cards.get('calendar')) if p is not None and p.get_mapped()), None)
            if part is not None and part.get_width() < 2 and not late:

                GLib.timeout_add(90, lambda: self.tell(kind, *what, under=under, late=True, **more) and False)
                return True
            place = self.drop(part) or self.island
            place.say(kind, *what, **more)
            for other in self.drops.values():
                if other is not place and other.busy() and other.meets(place):
                    other.step_aside()
            self.mark()
        return shown

    def drop(self, part):
        if part is None:
            return None
        if part not in self.drops:
            self.drops[part] = live.Drop(self, part, SIDE == 'bottom')
        return self.drops[part]

    def dropped(self):
        """A message closed: bring back what had to make room for it."""
        for entry in list(self.parked):
            place, now, left = entry
            if place.busy() or any(o.busy() and o.meets(place) for o in self.drops.values() if o is not place):
                continue
            self.parked.remove(entry)
            if place.part.get_mapped():
                place.say(now['kind'], now['glyph'], now['title'], now['detail'], action=now['action'], stay=left)
        self.mark()
        return False

    def spot_of(self, part):
        """Where the middle of a part is on the screen, or None."""
        ok, at = part.compute_bounds(self.win)
        if TALL or not ok or not part.get_mapped():
            return None
        return (self.screen()[0] - self.win.get_width()) / 2 + at.get_x() + at.get_width() / 2

    def mark(self):
        """Tell the notification cards where the bell is, and which messages already hang below the bar."""
        part = next((p for p in (self.bell, self.cards.get('calendar')) if p is not None and p.get_mapped()), None)
        x = part and self.spot_of(part)
        now = dict(pid=os.getpid(), side=SIDE, wide=self.screen()[0], x=None if x is None else round(x),
                   drops=[[round(v) for v in o.span()] for o in self.drops.values() if o.busy()])
        if now != self.marked:
            self.marked = now
            try:
                dl.write_json(RUNTIME / 'awm' / f"bell-{OUTPUT or 'screen'}.json", now)
            except OSError:
                pass
        return False

    def card_under(self, name, part):
        """Open or close a card right below its button."""
        x = self.spot_of(part)
        if x is None:
            return self.card(name)()
        self.hush_hint(part)
        run(AWMW, 'toggle', name, '--under', round(x))

    @staticmethod
    def hush_hint(part):
        """The card now hangs where the hint would be. The hint is back once the mouse has left the button."""
        if not hasattr(part, 'opened'):
            away = Gtk.EventControllerMotion()
            away.connect('leave', lambda *_: setattr(part, 'opened', False))
            part.add_controller(away)
        part.opened = True
        part.trigger_tooltip_query()

    def in_use(self):
        """Is this the bar of the screen in use? With one screen it always is."""
        return self.alone or self.active == OUTPUT

    def insist(self, kind, glyph, title, detail='', **more):
        """What must not get lost: a notification when there is no island, or an app covers it."""
        if not self.tell(kind, glyph, title, detail, **more):
            run('notify-send', '-a', 'AsciiWm', '--', str(title), str(detail))

    def heard(self, name, level, muted):
        glyph = {'speaker': 'volume_off' if muted else 'volume_down' if level < 40 else 'volume_up',
                 'mic': 'mic_off' if muted else 'mic', 'light': 'brightness_6'}[name]
        if name == 'light' and level < 0:
            glyph, level = 'gamma', dd.screen_percent(level)
        self.tell('meter', glyph, level=0 if muted else level/100,
                  under={'speaker': self.volume, 'mic': self.mic, 'light': self.light}[name])
        self.wake.set()

    def sung(self, state):
        song = (state.get('title'), state.get('artist')) if state.get('status') == 'Playing' and state.get('title') else None
        if song and song != self.song:
            if self.song:
                caption = self.pulse if self.pulse.get_mapped() else self.media
                self.tell('song', 'music_note', song[0], song[1] or '', under=caption,
                          action=lambda left: self.card('media')() if left else self.play('next'))
            self.song = song

    def spied(self, **now):
        """Someone started or stopped listening or watching."""
        old, self.spies = self.spies, {**self.spies, **now}
        if old == self.spies:
            return False
        lines, fresh = [], []
        for kind, words in (('camera', 'Camera in use'), ('mic', 'Microphone in use')):
            names = ', '.join(filter(None, self.spies[kind]))
            if self.spies[kind]:
                lines.append(lang.t(words) + (f' · {names}' if names else ''))
            if set(self.spies[kind]) - set(old[kind]):
                fresh.append(('videocam' if kind == 'camera' else 'mic', lang.t(words), names))
        if lines:
            self.privacy_glyph.set_text('videocam' if self.spies['camera'] else 'mic')
            self.privacy.set_tooltip_text(lang.own('\n'.join(lines)))
        self.want(privacy=lines)
        self.fit()
        for what in fresh:
            self.tell('timer', *what, under=self.privacy)
        return False

    def plugged(self, names, fresh):
        self.want(usb=names)
        if names:
            self.usb.set_tooltip_text(lang.own(', '.join(names) + '\n' + lang.t('Click to open · right-click to eject')))
        self.fit()
        for volume in fresh[:1]:
            self.tell('timer', 'usb', names[0], lang.t('Click to open'), under=self.usb,
                      action=lambda left: self.drives.open(volume) if left else self.drives.eject(volume))

    def unplugged(self, name, done):
        self.insist('timer', 'check_circle' if done else 'usb', name,
                    lang.t('Safe to unplug' if done else 'Still in use, try again'), under=None if done else self.usb)

    def rest_eyes(self):
        GLib.idle_add(lambda: self.insist('eyes', 'visibility', lang.t('Rest your eyes'), lang.t('Look far away for 20 seconds'),
                                          action=lambda _left: None) and False)

    def guard_poll(self):
        while True:
            GLib.idle_add(self.guard_show, guard_meter.sample())
            time.sleep(5)

    def guard_show(self, data):
        self.want(guard=data is not None)
        if data is not None:
            glyph, live, warn, tip = guard_meter.describe(data, lang.t)
            self.guard_ring.symbol(glyph, 'OFF' if not live else 'AG!' if warn else 'AG')
            self.guard_ring.update(1 if live else .35, not live)
            if self.guard.get_tooltip_text() != tip:
                self.guard.set_tooltip_text(lang.own(tip))
        self.fit()
        return False

    def claude_poll(self):
        self.plan_poll('Claude', dl.claude_meter, senses.claude_ask, senses.claude_known, self.claude_wake)

    def codex_poll(self):
        self.plan_poll('OpenAI · Codex', dl.codex_meter, codex_usage.ask, codex_usage.known, self.codex_wake)

    def plan_poll(self, name, enabled, ask, known, wake):
        while True:
            wake.clear()
            try:
                on = enabled() and 'claude' not in self.hidden
                if on and not SECONDARY:
                    ask()
                GLib.idle_add(self.plan_show, name, known() if on else None)
            except Exception as exc:
                print(name, 'limits:', type(exc).__name__, file=sys.stderr)
            wake.wait(60)

    def plan_show(self, name, data):
        self.plans[name] = data
        sections, plans = [], {}
        for title, enabled in (('Claude', dl.claude_meter), ('OpenAI · Codex', dl.codex_meter)):
            if not enabled():
                continue
            current = self.plans.get(title) or {}
            rows = current.get('limits') or []
            lines = list(codex_usage.describe(rows, lang.t))
            if current.get('problem') or not rows:
                lines.append(lang.t(codex_usage.message(title, current)))
            sections.append((title, lines))
            plans[title] = rows
        self.want(claude=bool(sections))
        if sections:
            on_bar, used, _ = codex_usage.on_ring(plans, dl.ai_ring())
            self.claude_ring.number('?' if used is None else str(round(used)))
            self.claude_ring.update((used or 0) / 100)
            self.claude.set_tooltip_text(lang.own('\n\n'.join(
                '\n'.join([title + (' · ' + lang.t('on the bar') if title == on_bar and len(sections) > 1 else ''), *lines])
                for title, lines in sections)))
        limits = (data or {}).get('limits') or []
        if limits and sections:
            window, most, _ = max(limits, key=lambda row: row[1])
            step = next((s for s in (100, 90, 75) if most >= s), 0)
            if step > self.plan_steps.get(name, step) and self.in_use():
                self.insist('timer', 'spark', f'{name} · {most:.0f}%', lang.t(window),
                            under=self.claude, action=lambda _left: self.card_under('claude', self.claude))
            self.plan_steps[name] = step
        self.fit()
        return False

    def came(self, key, app, title, body):
        def answer(left):
            if left:
                self.line.ask('Open', key)
        self.tell('notice', 'chat', ' · '.join(filter(None, (app, title))) if body else title or app,
                  body or (app if title else ''), action=answer)

    def rang(self, count, quiet):
        self.want(bell=count is not None)
        if count is not None:
            if count and not quiet:
                self.bell_ring.number(str(min(count, 99)))
            else:
                self.bell_ring.symbol('notifications_off' if quiet else 'notifications', '')
            self.bell_ring.update(1 if count else 0)
            self.bell.set_tooltip_text((f'{count} new notifications' if count else 'No new notifications') +
                                       (' · do not disturb is on' if quiet else '') + ' · right-click for do not disturb')
            self.hush = quiet
        self.fit()

    def connections(self):
        toggle = self.card
        self.sky_glyph = skin.symbol(self.symbols, 'partly_cloudy_day')

        self.sky_text = label('main below')
        self.sky_text.set_halign(Gtk.Align.CENTER)
        sky = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER)
        sky.append(self.sky_glyph)
        sky.append(self.sky_text)
        self.weather = button(sky, '', toggle('weather'))
        self.down, self.up = label('num'), label('num')
        speed = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER)
        for lab in (self.down, self.up):
            lab.set_width_chars(6)
            speed.append(lab)
        self.speed = button(speed, '', toggle('network'))
        self.wifi_ring = Ring(self, 'wifi', 'WIFI')
        self.wifi = button(self.wifi_ring, '', toggle('wifi'))
        self.bt_ring = Ring(self, 'bluetooth', 'BT')
        self.bt_chosen, self.bt_stale = bt_charge.chosen(), False
        bluetooth = line(2)
        self.bt_percent = label('main')
        self.bt_percent.set_visible(False)
        bluetooth.append(self.bt_ring)
        bluetooth.append(self.bt_percent)
        self.bluetooth = button(bluetooth, '', toggle('bluetooth'))
        self.awake_ring = Ring(self, 'coffee', 'WAKE')
        self.awake = button(self.awake_ring, '', lambda: self.act(self.flip_awake))
        self.up_ring = Ring(self)
        self.updates = button(self.up_ring, '', toggle('updates'))
        self.bell_ring, self.hush = Ring(self, 'notifications', 'NEWS'), False
        self.bell = button(self.bell_ring, '', toggle('inbox'))
        on_press(self.bell, 3, lambda *_: self.line.ask('Quiet', not self.hush))
        self.usb = button(skin.symbol(self.symbols, 'usb'), '', lambda: self.drives.open())
        on_press(self.usb, 3, lambda *_: self.drives.eject())
        self.cards.update(inbox=self.bell, weather=self.weather, network=self.speed, wifi=self.wifi, bluetooth=self.bluetooth,
                          updates=self.updates)
        self.tray = tray.Tray(self, line(1), SIDE)
        units = {'tray': self.tray.box, 'weather': self.weather, 'speed': self.speed, 'wifi': self.wifi,
                 'bluetooth': self.bluetooth, 'awake': self.awake, 'updates': self.updates, 'usb': self.usb, 'bell': self.bell}
        for w in units.values():
            w.set_visible(False)
        return units

    @staticmethod
    def canvas_pid():
        try:
            return dl._peer_pid(Path(SOCK))
        except OSError:
            return None

    def touch_media(self, x):
        ok, b = self.pulse.compute_bounds(self.media)
        self.on_words = ok and self.pulse.get_mapped() and x >= b.get_x()

    def flip_awake(self):
        dd.keep_awake(not dd.awake_pid(), self.canvas_pid())

    def right(self):
        self.guard_ring = Ring(self, 'gpp_maybe', 'AG')
        self.guard = button(self.guard_ring, 'AsciiGuard', lambda: guard_meter.launch(lambda *cmd: start(ROOT / 'launch', *cmd, **fly())))
        self.guard.set_visible(False)
        self.media_ring = Ring(self, 'music_note', 'PLAY')
        self.pulse = Pulse(self, TALL, SOCK)
        media = line(6)
        media.append(self.media_ring)
        media.append(self.pulse)
        self.media = button(media, '', lambda: self.card('lyrics')() if self.on_words else self.play('play-pause'))
        self.on_words = False
        touch = Gtk.GestureClick(button=1, propagation_phase=Gtk.PropagationPhase.CAPTURE)
        touch.connect('pressed', lambda _g, _n, x, _y: self.touch_media(x))
        self.media.add_controller(touch)
        on_press(self.media, 3, lambda *_: self.play('next'))
        on_press(self.media, 2, lambda *_: self.card('media')())
        on_scroll(self.media, lambda up: self.act(lambda: dd.change('louder' if up else 'quieter')))
        motion = Gtk.EventControllerMotion()
        motion.connect('enter', lambda *_: self.pulse.hover(True))
        motion.connect('leave', lambda *_: self.pulse.hover(False))
        self.media.add_controller(motion)
        self.media.set_visible(False)

        self.cpu_ring = Ring(self, 'memory', 'CPU')
        self.ram_ring = Ring(self, 'memory_alt', 'RAM')
        stats = self.pair = line(self.pair_gap())
        stats.append(self.cpu_ring)
        stats.append(self.ram_ring)
        self.stats = button(stats, '', lambda: run(AWMW, 'toggle', 'sysmon', **fly()))
        self.plans, self.plan_steps = {}, {}
        self.claude_wake, self.codex_wake = threading.Event(), threading.Event()
        self.claude_ring = Ring(self, 'spark', 'AI')
        self.claude = button(self.claude_ring, '', lambda: self.card_under('claude', self.claude))
        self.claude.set_visible(False)
        self.running_cat = Cat(self, 1.3 if TALL else 1.55)
        self.cat = button(self.running_cat, '', lambda: run(AWMW, 'toggle', 'sysmon', **fly()))
        self.gpu_ring = Ring(self, 'developer_board', 'GPU')
        self.gpu = button(self.gpu_ring, '', self.card('thermal'))
        self.gpu.set_visible(False)
        self.vol_ring = Ring(self, 'volume_up', 'VOL')
        self.volume = button(self.vol_ring, '', self.mute)
        on_scroll(self.volume, lambda up: self.act(lambda: dd.change('louder' if up else 'quieter')))
        on_press(self.volume, 3, lambda *_: self.card_under('volume', self.volume))
        self.volume.set_visible(False)
        self.mic_ring = Ring(self, 'mic', 'MIC')
        self.mic = button(self.mic_ring, '', self.mute_mic)
        on_scroll(self.mic, lambda up: self.act(lambda: dd.change('mic-louder' if up else 'mic-quieter')))
        on_press(self.mic, 3, lambda *_: self.card_under('mic', self.mic))
        self.light_ring = Ring(self, 'brightness_6', 'LUX')
        self.light = button(self.light_ring, '', self.card('quick'))
        self.brightness_lock = threading.Lock()
        for control in (self.light, self.kit['theme']):
            on_scroll(control, self.brightness_step)
        self.bat_ring = Ring(self, 'battery_full', 'BAT')
        self.battery = button(self.bat_ring, '', lambda: run(AWMW, 'toggle', 'thermal', **fly()))
        self.battery.set_visible(False)
        self.swatch = button(skin.symbol(self.symbols, 'wallpaper'),
                             '', self.cycle_scene)
        for w in (self.mic, self.light):
            w.set_visible(False)
        self.power = button(skin.symbol(self.symbols, 'power_settings_new'),
                            'Lock, log out, sleep, restart, shut down', self.card('power'))
        self.time, self.date = label('clock'), label('sub')
        self.date.set_justify(Gtk.Justification.CENTER)
        clock = line(2 if TALL else 7)
        clock.append(self.time)
        clock.append(self.date)
        gear = skin.symbol(self.symbols, 'tune')
        day = button(clock, 'Calendar', self.card('calendar'))
        gear = button(gear, 'Settings', self.card('settings'))
        self.cards.update(sysmon=self.stats, quick=self.light, thermal=self.battery, power=self.power,
                          claude=self.claude, calendar=day, settings=gear)
        return {'media': self.media, 'claude': self.claude, 'guard': self.guard, 'cat': self.cat, 'stats': self.stats, 'gpu': self.gpu, 'volume': self.volume, 'mic': self.mic,
                'brightness': self.light, 'battery': self.battery, 'background': self.swatch, 'clock': day,
                'settings': gear, 'power': self.power}

    def go(self, wid):
        win = next((w for w in self.windows if w['id'] == wid), None)
        if win and win.get('suspended'):
            run(*((AWM, 'center') if fly() else (ASCIIWM, 'msg', 'relaunch')), '--id', wid)
        elif win:
            run(AWM, 'center' if fly() else 'fit', '--id', wid)

    def zoom_step(self, closer):
        run(ASCIIWM, 'msg', 'action', 'zoom-in' if closer else 'zoom-out')

    def act(self, change):
        def work():
            change()
            self.wake.set()
            self.link_wake.set()
        threading.Thread(target=work, daemon=True).start()

    def play(self, action):
        self.act(lambda: dd.playback(self.player, action))

    def talking(self):
        return any(p and p.now for p in (self.island, *self.drops.values()))

    def brightness_step(self, up):
        def step():
            with self.brightness_lock:
                dd.change('brighter' if up else 'dimmer')
        self.act(step)

    def mute_mic(self):
        def flip():
            now = dd.audio(dd.MIC)
            if now:
                dd.change('mic', not now[1])
        self.act(flip)

    def mute(self):
        def flip():
            now = dd.audio(dd.SINK)
            if now:
                dd.change('speaker', not now[1])
        self.act(flip)

    @staticmethod
    def mtime():
        try:
            return SHELL_COLORS.stat().st_mtime
        except OSError:
            return 0

    def restyle(self):
        tint.css(self.style, lambda: css(self.colors, self.accent) +
                 (ascii_css(self.colors, self.accent) if self.ascii else '') +
                 (tall_css() if TALL else ''))
        if self.skin:
            c = self.colors
            self.skin.colours(self.accent, c['text'], c['dim'], c['line'], c['bg'], c['raised'])
            self.skin.touch()
        if hasattr(self, 'time'):
            for area in (self.radar, *(r.area for r in self.rings)):
                area.queue_draw()

    def dress(self):
        """Characters or the plain look, as chosen in Settings."""
        if self.skin:
            self.skin.switch(self.ascii)
        self.time.set_opacity(0 if self.ascii else 1)
        self.tell_time()
        self.restyle()

    def touch(self):
        if self.ascii:
            self.skin.touch()

    def pair_gap(self):
        return 2 if TALL else 10 if self.flowers else 5

    def layout_items(self, area):
        """Everything the character painter has to know, in its own coordinates."""
        Item, c = skin.Item, self.colors

        def bounds(w):
            ok, b = w.compute_bounds(area)
            return (b.get_x(), b.get_y(), b.get_width(), b.get_height()) if ok and w.get_mapped() else None

        found = skin.island_items(self.islands, area, lambda w: .12 if w in (self.time, self.timer_text) or w is self.date and self.drawn_date else .20)
        for ring in self.rings:
            b = bounds(ring.area)
            if b:
                wide = 4 if self.flowers else 0
                found.append(Item(skin.QUIET, 0, b[0]-wide, b[1]-wide, b[2]+2*wide, b[3]+2*wide, .16))
                found.append(Item(skin.GAUGE, int(self.flowers), *b, ring.value, skin.rgb(WARN if ring.warn else self.accent)))
        b = bounds(self.pulse)
        if b:
            if not TALL:
                # Only the caption owns a spectrum, never the transport or the island rim.
                pad = self.pulse.padding(b[2])
                found.append(Item(skin.LYRICS, 0, *b, pad))
                b = (b[0]+pad, b[1], b[2]-2*pad, b[3])
            found.append(Item(skin.QUIET, 0, *b, .06))
        b = self.radar.get_visible() and bounds(self.radar)
        if b:
            found.append(Item(skin.QUIET, 0, *b, .45))
            boxes, frame = self.radar.place(b[2], b[3])
            for x, y, w, h, win in boxes:
                on, asleep = bool(win.get('is_focused')), bool(win.get('suspended'))
                found.append(Item(skin.BOX, on + 2*asleep, b[0]+x, b[1]+y, w, h, 0,
                                  skin.rgb(self.accent if on else c['dim'])))
            if frame:
                found.append(Item(skin.FRAME, 0, b[0]+frame[0], b[1]+frame[1], *frame[2:]))
        b = bounds(self.time)
        if b:
            lines = self.time.get_text().split('\n')
            for n, text in enumerate(lines):
                high = b[3] / len(lines)
                left = b[0] + (max(0, (b[2] - self.skin.lib.strip_clock_width(text.encode()) * self.clock_size) / 2 - 1) if TALL else 0)
                found.append(Item(skin.CLOCK, 0, left, b[1] + n*high, b[2], high, self.clock_size, skin.rgb(c['text']), text.encode()))
        b = self.ascii and not TALL and self.running and bounds(self.timer_text)
        if b:
            found.append(Item(skin.CLOCK, 0, *b, 0, skin.rgb(WARN if self.running[0] == 'record' else self.accent),
                              self.timer_text.get_text().encode()[:8]))
        b = self.drawn_date and bounds(self.date)
        found.extend(area.date_items(self.drawn_date, b, c['text'], self.accent, self.date_size))
        return found

    def icon(self, app_id):
        """The launcher's icon for a window: by desktop id, then WM class, then name."""
        key = app_id.lower()
        if key not in self.icons:
            found, best = None, 9
            for app in Gio.AppInfo.get_all():
                gicon, ident = app.get_icon(), (app.get_id() or '').lower().removesuffix('.desktop')
                if not gicon or not self.theme.has_gicon(gicon):
                    continue
                exe = os.path.basename(app.get_executable() or '').lower()
                line = (app.get_commandline() or '').lower()
                rank = (0 if ident == key else 1 if (app.get_startup_wm_class() or '').lower() == key else
                        2 if ident.rsplit('.', 1)[-1] == key else 3 if exe == key else
                        4 if key == 'terminal64.exe' and 'mt5.lnk' in line else
                        4 if key == 'metaeditor64.exe' and 'metaeditor.lnk' in line else 9)
                if rank < best:
                    found, best = gicon, rank
            self.icons[key] = found or Gio.ThemedIcon.new_from_names([key, 'application-x-executable'])
        return self.icons[key]

    def follow(self):
        """Read pushed snapshots. Only the newest one waiting gets drawn."""
        env = dict(os.environ, ASCIIWM_SOCKET=SOCK)
        while not self.stopping and Path(SOCK).is_socket():
            try:
                self.stream = subprocess.Popen([ASCIIWM, 'msg', '--json', 'subscribe'], env=env, text=True,
                                               stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                               stderr=subprocess.DEVNULL)
                if self.stopping:
                    self.stream.terminate()
                    self.stream.wait()
                    return
                for line in self.stream.stdout:
                    try:
                        st = json.loads(line)['State']
                    except (ValueError, KeyError, TypeError):
                        continue
                    with self.lock:
                        idle, self.queued = self.queued is None, st
                    if idle:
                        GLib.idle_add(self.newest)
                self.stream.wait()
            except OSError:
                pass
            time.sleep(1)
        GLib.idle_add(self.loop.quit)

    def newest(self):
        with self.lock:
            st, self.queued = self.queued, None
        if st:
            self.show(st)
        return False

    def show(self, st):
        if st is not self.st:
            outputs = [o for o in st.get('outputs') or [] if o.get('name')]
            self.alone, self.eyes_on = len(outputs) < 2, dl.eyes_on(st)
            self.active = next((o['name'] for o in outputs if o.get('active')), OUTPUT)
        st = dl.monitor_view(st, OUTPUT)
        self.st = st
        back = WAY.look(st)
        if back and self.in_use():
            self.act(lambda: way_back.go(back, st))
        self.windows = sorted((w for w in st.get('windows', []) if not w.get('is_widget') and w.get('size')
                               and not (w.get('app_id') or '').startswith('awm-')), key=lambda w: w['id'])
        zoom = dl.zoom(st)
        self.zoom_ring.update(math.log(max(zoom, .03)/.03) / math.log(1/.03))
        self.zoom_ring.number(f'{zoom*100:.0f}')
        self.radar.queue_draw()
        layer = dl.BACKDROPS.get(self.local_scene, (None,))[0]
        self.scene, accent = SCENES[layer] if layer and layer in st.get('layers', []) else STILL
        if accent != self.accent:
            self.accent = accent
            self.restyle()
        self.swatch.set_tooltip_text(f'Background · {self.scene} · click for the next one')

        open_now = {w.get('app_id') for w in st.get('windows', []) + st.get('pinned', [])} | set(st.get('layers', []))
        for card, b in self.cards.items():
            lit(b, 'awm-' + card in open_now)
        lit(self.gpu, 'awm-thermal' in open_now)
        self.want(radar=True, title=not TALL, stats=True, apps=True, background=True, date=True)
        focused = next((w for w in self.windows if w.get('is_focused')), None)
        name = (focused.get('app_id') or 'Window') if focused else 'AsciiWm'
        self.app_name.set_text(lang.own(name.removesuffix('.exe').rsplit('.', 1)[-1]))
        self.app_title.set_text(lang.own(' '.join((focused.get('title') or name).split())) if focused else 'Canvas')

        shown = self.windows[:MOST_ICONS]
        if focused and focused not in shown:
            shown[-1] = focused
        ids = [w['id'] for w in shown]
        if ids != list(self.apps):
            for b in self.apps.values():
                self.strip.remove(b)
            self.apps = {w['id']: self.apps.get(w['id']) or App(self, w) for w in shown}
            for b in self.apps.values():
                self.strip.append(b)
        for w in shown:
            self.apps[w['id']].update(w)
        self.show_icons(self.icons_shown)
        self.touch()
        self.fit()

    def want(self, **parts):
        self.wanted.update((name, bool(on)) for name, on in parts.items())

    def show_icons(self, count):
        """The first windows, always with the focused one among them; the rest is a number."""
        self.icons_shown = count
        ids = list(self.apps)[:count]
        focused = next((w['id'] for w in self.windows if w.get('is_focused')), None)
        if ids and focused in self.apps and focused not in ids:
            ids[-1] = focused
        for wid, b in self.apps.items():
            b.set_visible(wid in ids)
        extra = len(self.windows) - len(ids)
        self.more.get_child().set_text(f'+{extra}')
        self.more.set_visible(extra > 0 and 'apps' not in self.hidden)

    def screen(self):
        """Size of the screen the bar hangs on. That need not be the one in use, and the canvas does not
        tell when it changes, so the monitor is asked."""
        if self.monitor and self.monitor.is_valid():
            at = self.monitor.get_geometry()
            if at.width > 0 and at.height > 0:
                return at.width, at.height
        return dl.viewport(self.st)

    def on_monitor(self, _surface, monitor):
        if self.monitor:
            self.monitor.disconnect(self.monitor_watch)
        self.monitor = monitor
        self.monitor_watch = monitor.connect('notify::geometry', lambda *_: self.fit())
        self.fit()

    def shown_on(self, *_):
        self.win.get_surface().connect('enter-monitor', self.on_monitor)

    def fit(self):
        """Show what is wanted, let the least important parts give way until the bar fits its screen,
        then fill what is left over with the best of those."""
        room = self.screen()[1 if TALL else 0] - 2*MARGIN
        wanted = {name for name, on in self.wanted.items() if on and name not in self.hidden}
        key = (room, frozenset(wanted), len(self.windows), self.date.get_text(), self.sky_text.get_text(), self.ascii,
               self.idle)
        self.touch()
        fits = lambda: self.row.measure(self.row.get_orientation(), -1)[1] <= room  # noqa: E731
        if key == self.fitted and fits():
            return
        self.fitted = key
        gone, most = [], min(len(self.apps), MOST_ICONS)
        self.arrange(wanted, gone)
        for step in making_room(self.idle):
            if fits():
                break
            if step not in gone and (step == 'wide date' or step in wanted or
                                     'media' in wanted and step in ('compact media', 'mini media') or isinstance(step, int) and step < most):
                gone.append(step)
                self.arrange(wanted, gone)
        if gone and fits():
            for step in gone[-2::-1]:
                trial = [g for g in gone if g != step]
                self.arrange(wanted, trial)
                if fits():
                    gone = trial
            self.arrange(wanted, gone)
        if 'apps' in wanted and self.icons_shown < most and not any(isinstance(g, int) for g in gone):
            while self.icons_shown < most and fits():
                self.show_icons(self.icons_shown + 1)
            if not fits():
                self.show_icons(self.icons_shown - 1)

    def arrange(self, wanted, gone):
        shown = wanted.difference(gone)
        self.pulse.compact(2 if 'mini media' in gone else int('compact media' in gone))
        self.draw_date(room='wide date' not in gone)
        self.show_icons(min([ICONS, *(g for g in gone if isinstance(g, int))]))
        for name, w in self.parts.items():
            w.set_visible(name in shown)
        self.strip.set_visible('apps' in shown and self.icons_shown > 0 and bool(self.apps))
        self.icon_row.set_visible(self.strip.get_visible() or self.more.get_visible())
        for pair in self.pairs:
            pair.arrange()
        for island, names in zip(self.islands, self.places):
            island.set_visible(any(self.units[name].get_visible() for name in names if name in self.units))

    def refresh_stores(self):
        """Keep weather and the update count current, but only once their card has been used."""
        folder, now = dl.awm_state(), time.time()
        known = dl.read_json(folder / 'weather.json', {}) or {}
        if known.get('place') and 'weather' not in self.hidden and now - known.get('time', 0) > 1800:
            data = dd.forecast(known['place'])
            fresh = dl.read_json(folder / 'weather.json', {}) or {}
            if data and fresh.get('place') == known['place']:
                dl.write_json(folder / 'weather.json', {**fresh, 'data': data, 'time': int(now)})
        known = dl.read_json(folder / 'updates.json', {}) or {}
        if known.get('time') and 'updates' not in self.hidden and now - known['time'] > 6*3600:
            rows = gadgets.updates()
            if rows is not None:
                dl.write_json(folder / 'updates.json', {'time': int(now), 'rows': rows})

    def outside(self):
        """Slow, sometimes offline lookups, away from the three second poll."""
        while True:
            try:
                self.refresh_stores()
            except (OSError, ValueError, KeyError, TypeError, AttributeError):
                pass
            time.sleep(300)

    def link_poll(self):
        from package_notice import PackageNotice
        updates = PackageNotice(ROOT)
        turn, last, wifi, bt, cable = 0, None, None, None, False
        while True:
            if turn % 4 == 0 or self.bt_stale:
                self.bt_stale = False
                if not SECONDARY:
                    updates.poll()
                wifi, bt, cable = dd.wifi(), dd.bluetooth(), dd.wired()
                try:
                    if not SECONDARY:
                        dd.awake_again(self.canvas_pid())
                except OSError:
                    pass
            now, total = time.monotonic(), dd.traffic()
            speed = tuple(max(0, a-b)/(now-last[0]) for a, b in zip(total, last[1])) if last else (0, 0)
            last = now, total
            known = dl.read_json(dl.awm_state() / 'weather.json', {}) or {}
            pending = dl.read_json(dl.awm_state() / 'updates.json', {}) or {}
            waiting = (pending.get('rows') or []) if pending.get('time') else None
            GLib.idle_add(self.link_show, wifi, bt, cable, speed, known, waiting, bool(dd.awake_pid()))
            turn += 1
            self.link_wake.wait(3)
            self.link_wake.clear()

    def link_show(self, wifi, bt, cable, speed, known, waiting, awake):
        active = next((n for n in (wifi or {}).get('networks', []) if n['active']), None)
        self.want(wifi=wifi is not None or cable, bluetooth=bt is not None, speed=speed, weather=True,
                  awake=True, updates=CAN_UPDATE)
        self.mark()
        if active and not cable:
            self.wifi_ring.symbol('wifi', 'WIFI')
            self.wifi_ring.update(active['signal']/100, active['signal'] < 25)
            self.wifi.set_tooltip_text(f'{active["ssid"]} · signal {active["signal"]}%')
        else:
            on = bool(wifi and wifi['on'])
            self.wifi_ring.symbol('lan' if cable else 'wifi_find' if on else 'wifi_off', 'LAN' if cable else 'OFF')
            self.wifi_ring.update(1 if cable else 0)
            self.wifi.set_tooltip_text('Wired network' if cable else 'Wi-Fi · not connected' if on else 'Wi-Fi is off')
        if bt is not None:
            live, charge, _, text, tip = bt_charge.display(bt, lang.t)
            self.bt_ring.symbol('bluetooth_connected' if live else 'bluetooth' if bt['on'] else 'bluetooth_disabled',
                                'BT' if bt['on'] else 'OFF')
            self.bt_ring.update(charge)
            if self.bt_percent.get_text() != text:
                self.bt_percent.set_text(text)
                self.bt_percent.set_visible(bool(text))
                self.fitted = None
            self.bluetooth.set_tooltip_text(lang.own(tip) if tip else
                                            ('Bluetooth · nothing connected' if bt['on'] else 'Bluetooth is off'))
        if speed:
            self.down.set_text('v ' + dd.rate(speed[0]))
            self.up.set_text('^ ' + dd.rate(speed[1]))
            self.speed.set_tooltip_text('Download and upload per second · click for the stability test')
        data = known.get('data')
        if data:
            now = data['now']
            text, glyph = dd.sky(now['code'], now['day'])
            self.sky_glyph.set_text(glyph)
            self.sky_text.set_text(dd.degrees(now['temp'], known.get('unit', 'C')))
            self.weather.set_tooltip_text(f'{text} · {known["place"]["name"]}')
        else:
            self.sky_glyph.set_text('partly_cloudy_day')
            self.sky_text.set_text('…' if known.get('place') else 'city?')
            self.weather.set_tooltip_text('Weather · waiting for the forecast' if known.get('place') else
                                          'Weather · click and type your city')
        self.idle = (() if data else ('weather',)) + (() if waiting else ('updates',))
        self.awake_ring.update(1 if awake else 0)
        self.awake.set_tooltip_text('Staying awake · click to allow sleep again' if awake else
                                    'Keep awake · click to hold off lock, screen-off and sleep')
        if waiting:
            self.up_ring.number(str(len(waiting)) if len(waiting) < 1000 else '1k')
            self.updates.set_tooltip_text(f'{len(waiting)} updates waiting')
        else:
            self.up_ring.symbol('update' if waiting is None else 'check', 'NEW?' if waiting is None else 'OK')
            self.updates.set_tooltip_text('Updates · click to check for the first time' if waiting is None else
                                          'Everything is up to date')
        self.fit()
        return False

    def poll(self):
        light, turn, card = None, 0, dd.Graphics()
        while True:
            if turn % 2 == 0 or self.wake.is_set():
                light = dd.screen_level()
            self.wake.clear()
            GLib.idle_add(lambda seen: self.spied(camera=seen), senses.watchers())
            if self.eyes:
                self.eyes.look()
            GLib.idle_add(self.system, dd.cpu_times(), dd.memory(), dd.battery(), dd.audio(dd.SINK),
                          dd.audio(dd.MIC), light, dd.recording(), (RUNTIME / ZEN_MARK).exists(),
                          None if 'gpu' in self.hidden else card.look(time.monotonic()))
            turn += 1
            self.wake.wait(3)

    def system(self, cpu, ram, battery, audio, mic, light, filming, zen, gpu):
        self.want(mic=mic, brightness=light is not None)
        if self.backlight != light:
            self.backlight = light
            self.theme_hint()
        if mic:
            self.mic_ring.symbol('mic_off' if mic[1] else 'mic', 'OFF' if mic[1] else 'MIC')
            self.mic_ring.update(1 if mic[1] else mic[0]/100)
            self.mic.set_tooltip_text(f'Microphone {mic[0]}% · muted · scroll, click to unmute, right-click for settings' if mic[1] else
                                      f'Microphone {mic[0]}% · scroll, click to mute, right-click for settings')
        if light is not None:
            if light < 0:
                self.light_ring.number('γ')
            else:
                self.light_ring.symbol('brightness_6', 'LUX')
            self.light_ring.update(dd.screen_percent(light)/100)
            self.light.set_tooltip_text(f'Gamma {light + 100}% · scroll to change, click for more' if light < 0 else
                                        f'Brightness {light}% · scroll to change, click for more')
        lit(self.kit['record'], filming, 'hot')
        if not self.beat:
            self.count()
        self.kit['record'].set_tooltip_text('Recording · click to stop and save' if filming else
                                            'Record the canvas · saved in Videos/AsciiWm, no sound')
        lit(self.kit['zen'], zen)
        if self.cpu and cpu and cpu[1] > self.cpu[1]:
            busy = 1 - (cpu[0]-self.cpu[0]) / (cpu[1]-self.cpu[1])
            self.cpu_ring.update(busy, busy > .9)
            self.running_cat.work(busy)
            self.cat.set_tooltip_text(f'CPU {busy*100:.0f}%')
            self.stats.set_tooltip_text(f'CPU {busy*100:.0f}% · memory {(ram or 0)*100:.0f}%')
        self.cpu = cpu
        self.ram_ring.update(ram or 0, (ram or 0) > .9)
        self.want(gpu=gpu)
        if gpu:
            self.gpu_ring.update(max(card['busy'] or 0 for card in gpu), any((card['heat'] or 0) >= 87 for card in gpu))
            self.gpu.set_tooltip_text('\n'.join(map(dd.gpu_text, gpu)))
        self.want(volume=audio)
        if audio:
            level, muted = audio
            self.vol_ring.symbol('volume_off' if muted else 'volume_down' if level < 40 else 'volume_up',
                                 'MUTE' if muted else 'VOL')
            self.vol_ring.update(0 if muted else level/100)
            self.volume.set_tooltip_text(f'Volume {level}%' + (' · muted' if muted else '') + ' · scroll, click to mute, right-click for settings')
        self.want(battery=battery)
        if battery:
            pct, plugged = battery
            self.bat_ring.symbol('bolt' if plugged else 'battery_full', 'BAT')
            self.bat_ring.update(pct/100, pct <= 20 and not plugged)
            self.battery.set_tooltip_text(f'Battery {pct}%' + (' · plugged in' if plugged else ''))
        self.fit()
        if self.mtime() != self.palette_mtime:
            self.colors, self.palette_mtime = dl.shell_palette(), self.mtime()
            self.restyle()
        return False

    def closed(self, *_):
        if SECONDARY:
            self.loop.quit()
        elif connected():
            GLib.idle_add(self.move)
        return True

    def cycle_scene(self):
        if OUTPUT and (len(connected()) > 1 or 'scene' in dl.monitor_profiles().get(OUTPUT, {})):
            run(AWM, 'bg', '--output', OUTPUT, 'cycle')
        else:
            run(AWM, 'bg', 'cycle')

    def read_scene(self, *_):
        if dl.bar_side(OUTPUT) != SIDE:
            self.move()
        self.local_scene = dl.monitor_profiles().get(OUTPUT, {}).get('scene', dl.shared_scene())
        if self.st:
            self.show(self.st)

    def stop_bar(self, name):
        self.bar_monitors.pop(name)
        process = self.bars.pop(name)
        process.stdin.close()
        try:
            process.wait(timeout=1)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()

    def shutdown(self):
        self.stopping = True
        if self.stream and self.stream.poll() is None:
            self.stream.terminate()
        for name in list(self.bars):
            self.stop_bar(name)
        self.pulse.stop()
        for helper in (self.ears, self.eyes):
            if helper:
                helper.stop()

    def refresh_bars(self):
        live = connected()
        if live and (OUTPUT not in live or not DISPLAYS[OUTPUT].is_valid()):
            self.move()
        for name in list(self.bars):
            if name not in live or not self.bar_monitors[name].is_valid() or self.bars[name].poll() is not None:
                self.stop_bar(name)
        for name in live:
            if name != OUTPUT and name not in self.bars:
                self.bar_monitors[name] = live[name]
                self.bars[name] = subprocess.Popen([sys.executable, __file__, '--monitor', name],
                                                   stdin=subprocess.PIPE, env=CHILD_ENV)
        return True

    def move(self):
        """Another edge needs another shape. Same process, so whoever started the bar still knows it."""
        self.shutdown()
        os.execve(sys.executable, [sys.executable] + sys.argv, CHILD_ENV)

    def prefs_changed(self, *_):
        if dl.bar_side(OUTPUT) != SIDE:
            self.move()
        hidden, chosen = dl.bar_hidden(), bool(self.skin) and dl.bar_ascii()
        icons = chosen and dl.prefs().get('ascii_icons', True) is not False
        if chosen != self.ascii or icons != self.ascii_icons:
            # The plain and ASCII controls are built with different labels.
            self.move()
        if (dl.clock_12(), dl.clock_size(), dl.date_rows()) != (self.half_days, self.clock_size, self.date_rows):
            self.half_days, self.clock_size, self.date_rows = dl.clock_12(), dl.clock_size(), dl.date_rows()
            self.tell_time()
            self.fit()
        flowers = dl.bar_rings() == 'flower'
        if flowers != self.flowers:
            self.flowers = flowers
            self.pair.set_spacing(self.pair_gap())
            for ring in self.rings:
                ring.shape()
            self.fitted = None
            self.fit()
            self.touch()
        places = dl.bar_layout()
        if places != self.places:
            self.places, self.fitted = places, None
            self.settle()
            self.show(self.st)
        if bt_charge.chosen() != self.bt_chosen:
            self.bt_chosen, self.bt_stale = bt_charge.chosen(), True
            self.link_wake.set()
        if hidden != self.hidden:
            self.hidden = hidden
            self.show(self.st)
            self.wake.set()
            self.link_wake.set()

        self.pulse.configure()
        if self.eyes:
            self.eyes.follow(0 if SECONDARY else dl.eye_breaks())
        self.claude_wake.set()
        self.codex_wake.set()

    @staticmethod
    def news():
        """For those who took the guide out of the autostart."""
        import news
        now = news.version()
        if news.take(now, claim=False):
            start(ROOT / 'launch', '--welcome')
        return False

    def spoken(self):
        """Another language: other widths, and texts made from parts."""
        self.fitted = None
        self.tell_time()
        self.show(self.st)
        self.wake.set()
        self.link_wake.set()

    def remember(self):
        """After AsciiWm restarts, bring widgets and the Alt+1-4 places back; then keep both on record."""
        try:
            marker = RUNTIME / 'awm' / f'session-{dl._peer_pid(Path(SOCK))}'
        except OSError:
            return
        saved = dl.read_json(dl.session_path(), {})
        saved = saved if isinstance(saved, dict) else {}
        if not marker.exists():
            marker.parent.mkdir(parents=True, exist_ok=True)
            marker.touch()
            if dl.prefs().get('reopen', True):
                self.reopen(saved)
        last = None
        while not self.stopping and Path(SOCK).is_socket():
            marks = ((dl.canvas_json('bookmark') or {}).get('Ok') or {}).get('Bookmarks')
            if marks is not None:
                now = {'widgets': dl.session_widgets(self.st), 'places': marks}
                if now == last and now != saved:
                    dl.write_json(dl.session_path(), now)
                    saved = now
                last = now
            time.sleep(4)

    def reopen(self, saved):
        env = dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK)
        for name, at in (saved.get('places') or {}).items():
            if isinstance(at, list) and len(at) == 2:
                dl.canvas_msg('bookmark', str(name), str(at[0]), str(at[1]))
        for name, at in (saved.get('widgets') or {}).items():
            if name not in dl.WIDGET_NAMES and (name != 'hud' or 'hud' in (dl.prefs().get('shell') or {})):
                continue
            try:
                subprocess.run([AWMW, 'open', name], env=env, timeout=15, stdin=subprocess.DEVNULL,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except (OSError, subprocess.SubprocessError):
                continue
            win = dl.widget_running(name)
            if win and at:
                dl.canvas_msg('move', '--id', str(win['id']), str(at[0]), str(at[1]))

    def tell_time(self):
        now = dl.clock_text()
        if TALL:
            now = now.replace(':', '\n').replace(' ', '\n')
        self.time.set_text(now)
        lines = now.split('\n')
        wide = max(self.skin.lib.strip_clock_width(part.encode()) for part in lines) * self.clock_size if self.ascii else 0
        self.shrink(self.time, wide)
        self.time.set_size_request(round(wide) + 3 if wide else -1, round(29*self.clock_size)*len(lines) if self.ascii and TALL else -1)
        self.date.set_text(lang.strftime('%a\n%d\n%b' if TALL else '%a %d\n%b %Y' if self.date_rows == 2 else '%a %d %b'))
        self.draw_date()
        self.touch()

    def shrink(self, lab, drawn):
        """The text behind drawn characters must not ask for more room than they do."""
        lab.set_attributes(Pango.AttrList.from_string(f'0 -1 scale {self.clock_size}') if drawn and self.clock_size < 1 else None)

    def draw_date(self, room=None):
        """Characters for the date too, unless the bar is short of room or its letters are not among them."""
        room = self.wide_date = self.wide_date if room is None else room
        wide, self.drawn_date = 0, ()
        if self.ascii and room and not TALL:
            wide, self.drawn_date, self.date_size = bar_date.rows(self.skin.lib, self.date.get_text(), lang.now,
                                                                  self.date.get_scale_factor(), self.clock_size)
        self.date.set_opacity(0 if wide else 1)
        self.shrink(self.date, wide)
        self.date.set_size_request(round(wide) + 3 if wide else -1, -1)

    def tick(self):
        self.tell_time()
        self.fit()
        GLib.timeout_add(int((60 - time.time() % 60) * 1000) + 40, self.tick)
        return False

    def run(self):
        try:
            from gi.repository import GLibUnix
            watch = GLibUnix.signal_add
        except (ImportError, AttributeError):
            watch = GLib.unix_signal_add
        watch(GLib.PRIORITY_HIGH, signal.SIGTERM, self.loop.quit)
        self.bars, self.bar_monitors = {}, {}
        if SECONDARY:
            DISPLAYS[OUTPUT].connect('invalidate', lambda *_: self.loop.quit())
            GLib.io_add_watch(0, GLib.PRIORITY_DEFAULT, GLib.IO_HUP, lambda *_: self.loop.quit() or False)
        else:
            GLib.timeout_add_seconds(2, self.refresh_bars)
            self.refresh_bars()
        self.local_scene = dl.monitor_profiles().get(OUTPUT, {}).get('scene', dl.shared_scene())
        self.scene_files = []
        for name in ('monitors.json', 'config.toml'):
            watch_file = Gio.File.new_for_path(str(ROOT / name)).monitor_file(Gio.FileMonitorFlags.NONE, None)
            watch_file.connect('changed', self.read_scene)
            self.scene_files.append(watch_file)
        lang.changed(self.spoken)
        self.show(dl.state() or {})
        self.tick()
        self.win.present()
        self.pulse.start()
        self.ears = live.Ears(self.heard, lambda names: self.spied(mic=names))
        self.ears.start()
        self.eyes = senses.Eyes(self.rest_eyes)
        self.eyes.follow(0 if SECONDARY else dl.eye_breaks())
        self.drives = Drives(self.plugged, self.unplugged, env=CHILD_ENV)
        self.drives.look()
        self.line = bell.Line(self.rang, None if TALL else self.came, OUTPUT or 'screen')
        if not SECONDARY and any((ROOT / f).is_file() for f in ('.config-pending', '.file-icons-pending')):
            start(sys.executable, ROOT / 'widgets/icon_offer.py', 'gui')
        if not SECONDARY:
            GLib.timeout_add_seconds(8, self.news)
            import terminals
            self.terminals = terminals.follow()
            start('/usr/bin/python3', ROOT / 'widgets/apps.py')
        self.prefs_file = Gio.File.new_for_path(str(dl.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.prefs_file.connect('changed', self.prefs_changed)
        tasks = (self.follow, self.poll, self.link_poll, self.claude_poll, self.codex_poll, self.guard_poll)
        for work in tasks if SECONDARY else tasks + (self.remember, self.outside):
            threading.Thread(target=work, daemon=True).start()
        self.loop.run()
        self.shutdown()


if __name__ == '__main__':
    GLib.set_prgname(NAME)
    Gtk.init()
    if not LS.is_supported():
        sys.exit('AsciiWm bar needs gtk4-layer-shell')
    lang.follow(mirror=False)
    Bar().run()
