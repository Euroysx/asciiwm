#!/usr/bin/python3
"""AsciiWm settings in six pages: look, mouse, control, widgets, bar and system.

Everything applies at once and shows its real state. Values are written to the
live config.toml after the compositor has checked them, and render_config keeps
them across a re-install. Esc, × or the bar's gear closes the panel.
"""
from concurrent.futures import ThreadPoolExecutor
import difflib
import fcntl
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import threading
import time
import tomllib

LIB = 'libgtk4-layer-shell.so.0'
if 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', ''):
    _env = dict(os.environ)
    _env['LD_PRELOAD'] = LIB + (':' + _env['LD_PRELOAD'] if _env.get('LD_PRELOAD') else '')
    os.execve(sys.executable, [sys.executable] + sys.argv, _env)
_rest = ':'.join(p for p in os.environ.pop('LD_PRELOAD', '').split(':') if p and 'libgtk4-layer-shell' not in p)
if _rest:
    os.environ['LD_PRELOAD'] = _rest

WL = Path(os.environ['WAYLAND_DISPLAY']).name
lock = (Path(os.environ['XDG_RUNTIME_DIR']) / f'awm-settings-{WL}.pid').open('a+')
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
gi.require_version('GdkPixbuf', '2.0')
gi.require_version('Graphene', '1.0')
from gi.repository import Gtk, Gdk, GdkPixbuf, GLib, Graphene, Pango  # noqa: E402

import awmlib as dl  # noqa: E402
import bar_board  # noqa: E402
import keyboard_list  # noqa: E402
import keyboards  # noqa: E402
import bar_skin as skin  # noqa: E402
import chars  # noqa: E402
import desktop_data as dd  # noqa: E402
import lang  # noqa: E402
import tint  # noqa: E402
import pointers, pointer_cycle, gpu_wake, fan_control  # noqa: E402
import file_icons
import widget_tools as wt

SLEEPS = (0, 2, 5, 10, 30)
PC_SLEEPS = (0, 5, 10, 15, 30, 60)
BATTERY_WARNS = (0, 5, 8, 10, 15, 20)
NO_KEYS_LIGHT = 'No light control found here. Try the light key on your keyboard (Fn).'
AWM, AWMW, ASCIIWM = (str(ROOT / n) for n in ('awm', 'awmw', 'asciiwm'))
CONFIG = ROOT / 'config.toml'
REPOSITORY = 'https://github.com/Euroysx/asciiwm'
SOCK = str(Path(os.environ['XDG_RUNTIME_DIR']) / 'asciiwm' / f'ipc-{WL}.sock')
WIDTH, HEIGHT, THUMB = 889, 836, (56, 35)

TITLES = 'The characters in title bars glow where the mouse is, like the status bar'
PAGES = {'look': 'Look', 'mouse': 'Mouse', 'control': 'Control', 'widgets': 'Widgets', 'bar': 'Bar', 'system': 'System'}

TUNES = {
    'flight': ('motion', 'navigation', 'camera_speed', 0.42, 0.10, 0.90, 0.01, 'Flight', 'How fast the view flies to a window'),
    'effects': ('motion', 'effects', 'animation_speed', 0.60, 0.10, 1.00, 0.01, 'Effects', 'How fast windows open, close and fade'),
    'zoom': ('motion', 'zoom', 'step', 1.3, 1.05, 2.00, 0.05, 'Zoom step', 'How far one zoom step goes'),
    'title-bar': ('frame', 'decorations', 'title_bar_height', 30, 20, 44, 1, 'Title bar', 'Height of window title bars'),
    'corners': ('frame', 'decorations', 'corner_radius', 16, 0, 28, 1, 'Corners', 'How round window corners are'),
}
SHAPES = {'default': 'Arrow', 'pointer': 'Links', 'text': 'Text', 'wait': 'Busy', 'grab': 'Grab', 'move': 'Move',
          'crosshair': 'Exact spot', 'not-allowed': 'Not allowed'}
SIZES = {24: 'Small', 32: 'Medium', 48: 'Large', 64: 'Huge'}
POWER = {'power-saver': 'Saver', 'balanced': 'Balanced', 'performance': 'Fast'}
MEANS = {'dark': 'light mode', 'theme': 'light mode', 'wallpaper': 'background', 'transparent': 'see-through', 'transparency': 'see-through',
         'opacity': 'see-through', 'cursor': 'pointer', 'sound': 'volume', 'audio': 'volume', 'blue light': 'night light', 'warm': 'night light',
         'osd': 'island', 'popup': 'island', 'dnd': 'do not disturb', 'notification': 'do not disturb', 'silent': 'do not disturb', 'mute': 'volume',
         'suspend': 'sleep', 'charger': 'battery', 'wifi': 'wi-fi', 'time': 'clock', 'animation': 'motion', 'speed': 'flight', 'round': 'corners',
         'song': 'music', 'screen lock': 'sleep screen', 'password': 'ask for password', 'glass': 'see-through', 'monitor': 'brightness',
         'layout': 'keyboard', 'azerty': 'keyboard', 'qwerty': 'keyboard', 'qwertz': 'keyboard', 'typing': 'keyboard',
         'vpn': 'wi-fi', 'dns': 'wi-fi', 'tailscale': 'wi-fi', 'hotspot': 'wi-fi', 'proxy': 'wi-fi', 'airplane': 'wi-fi', 'network': 'wi-fi',
         'internet': 'wi-fi', 'pair': 'bluetooth', 'headphones': 'bluetooth'}
EYE_BREAKS = (0, 20, 30, 45, 60)
PULSE = {'pulse_mode': {'subtle': 'Subtle', 'full': 'Full motion'},
         'pulse_lyrics': {'off': 'Off', 'local': 'Local', 'online': 'Local + online'},
         'pulse_shape': dl.SPECTRUM_STYLES, 'pulse_bar_style': dl.BAR_LYRIC_STYLES, 'pulse_style': dl.LYRIC_STYLES}


def css(p, accent):
    return f"""
window {{ background: transparent; }}
.panel {{ background: alpha({p['bg']}, .96); border: 1px solid alpha({p['line']}, .8); border-radius: 21px; }}
.body {{ padding: 12px 16px 16px; }}
.panel label {{ color: {p['text']}; font-family: 'Google Sans Flex','Inter','Noto Sans',sans-serif; font-size: 12px; }}
.panel .title {{ font-size: 17px; font-weight: 700; }}
.panel entry {{ background: alpha({p['raised']}, .75); color: {p['text']}; border: 0; box-shadow: none; outline: none;
               border-radius: 12px; min-height: 26px; padding: 0 8px; font-size: 12px; }}
.panel .spot {{ outline: 2px solid {accent}; outline-offset: 2px; border-radius: 8px; }}
.panel button.repository label {{ color: {accent}; }}
.panel .section {{ font-size: 12px; font-weight: 700; color: {accent}; }}
.panel .dim {{ color: {p['dim']}; }}
.panel .shape {{ font-size: 11px; }}
.panel .value {{ color: {p['dim']}; font-feature-settings: 'tnum'; }}
.panel .glyph {{ font-family: 'Material Symbols Rounded'; font-size: 18px; }}
.panel button {{ background: alpha({p['raised']}, .75); border: 0; box-shadow: none; outline: none;
                border-radius: 12px; min-height: 32px; min-width: 0; padding: 0 8px;
                transition: background 140ms ease; }}
.panel button:hover {{ background: alpha({p['text']}, .14); }}
.panel button:active {{ background: alpha({p['text']}, .22); }}
.panel button:focus-visible, .panel switch:focus-visible {{ outline: 2px solid {accent}; outline-offset: 1px; }}
.panel button.quiet {{ background: transparent; min-height: 26px; }}
.panel button.chip {{ min-height: 25px; }}
.panel .place {{ background: alpha({p['line']}, .28); border-radius: 14px; padding: 6px; }}
.panel .place.goal {{ box-shadow: inset 0 0 0 2px {accent}; }}
.panel .place > button label {{ color: {accent}; font-weight: 700; }}
.panel .marker {{ background: {accent}; min-height: 3px; border-radius: 2px; }}
.panel .ghost {{ background: {accent}; color: {p['bg']}; border-radius: 10px; padding: 4px 10px; font-weight: 700; }}
.panel button.mute {{ padding: 0; }}
.panel button.mute label {{ color: {p['dim']}; }}
.panel button.quiet:hover {{ background: alpha({p['text']}, .10); }}
.panel button.lit {{ background: alpha({accent}, .24); }}
.panel button.tab {{ background: transparent; }}
.panel button.tab.lit {{ background: alpha({accent}, .24); }}
.panel button.tab.lit label {{ color: {accent}; }}
.panel button:disabled {{ opacity: .45; }}
.panel button.thumb {{ padding: 2px; border-radius: 12px; background: transparent; min-height: 0;
                      box-shadow: inset 0 0 0 2px transparent; }}
.panel button.thumb:hover {{ box-shadow: inset 0 0 0 2px alpha({p['text']}, .35); }}
.panel button.thumb.lit {{ box-shadow: inset 0 0 0 2px {accent}; background: transparent; }}
.thumb picture {{ border-radius: 9px; background: {p['raised']}; }}
.panel scale {{ padding: 4px 6px; min-height: 22px; }}
.panel scale trough {{ background: {p['line']}; border: 0; border-radius: 9px; min-height: 5px; outline: none; }}
.panel scale highlight {{ background: {accent}; border: 0; margin: 0; min-width: 0; border-radius: 9px; min-height: 5px; }}
.panel scale slider {{ background: {p['text']}; border: 0; box-shadow: none; border-radius: 9px;
                      min-width: 15px; min-height: 15px; margin: -6px; }}
.panel switch {{ background: {p['line']}; border: 0; border-radius: 12px; min-height: 20px; min-width: 36px; }}
.panel switch:checked {{ background: {accent}; }}
.panel switch slider {{ background: {p['text']}; border: 0; box-shadow: none; border-radius: 10px;
                       min-width: 14px; min-height: 14px; margin: 3px; }}
.panel switch:checked slider {{ background: {p['bg']}; }}
"""


def ascii_css(accent):
    """On top of css(): the characters behind the words replace every surface."""
    return chars.PANEL + f"""
.panel {{ background: transparent; }}
.panel label {{ font-family: {chars.MONO}; font-size: 11px; }}
.panel .section {{ font-size: 11px; }}
.panel .shape {{ font-size: 10px; }}
.panel .glyph {{ font-family: 'Material Symbols Rounded'; font-size: 17px; }}
.panel button, .panel button:hover, .panel button:active, .panel button.quiet:hover,
.panel button.lit, .panel button.tab.lit {{ background: transparent; padding: 0 4px; }}
.panel button:hover label, .panel button.lit label {{ color: mix({accent}, white, .35); }}
.panel button.thumb, .panel button.thumb:hover, .panel button.thumb.lit {{ box-shadow: none; padding: 4px; }}
.panel .place, .panel .marker, .panel .ghost {{ border-radius: 0; }}
.panel entry {{ background: transparent; border-radius: 0; font-family: {chars.MONO}; font-size: 11px; }}
.panel .spot {{ outline: none; }}
.panel scale trough, .panel scale highlight, .panel scale slider,
.panel switch, .panel switch:checked, .panel switch slider, .panel switch:checked slider {{ background: transparent; }}
"""


def run(*cmd):
    try:
        return subprocess.run([str(c) for c in cmd], env=dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK), timeout=30,
                              stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL).returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def label(text='', cls='', **kw):
    return Gtk.Label(label=text, xalign=kw.pop('xalign', 0), css_classes=cls.split(), **kw)


def picture(path, size):
    """The first image of a pointer file, or None."""
    got = pointers.read(path, size) if path else []
    if not got:
        return None
    return pointer_texture(got[0])


def pointer_texture(frame):
    w, h, _x, _y, _delay, pixels = frame
    return Gdk.MemoryTexture.new(w, h, Gdk.MemoryFormat.B8G8R8A8_PREMULTIPLIED, GLib.Bytes.new(pixels), w * 4)


class Preview(Gtk.DrawingArea):
    """A small picture in the middle of a box that keeps its height whatever the picture is."""
    def __init__(self, high):
        super().__init__(content_height=high)
        self.shown = None

    def show_picture(self, texture):
        self.shown = texture
        self.queue_draw()
        return False

    def do_snapshot(self, snap):
        if self.shown:
            wide, high = self.get_width(), self.get_height()
            w, h = self.shown.get_width(), self.shown.get_height()
            k = min(1, wide / w, high / h)
            area = Graphene.Rect().init(round((wide - w*k)/2), round((high - h*k)/2), w*k, h*k)
            snap.append_texture(self.shown, area)


class Settings:
    def __init__(self):
        GLib.set_prgname('awm-settings')
        Gtk.init()
        if not LS.is_supported():
            sys.exit('AsciiWm settings needs gtk4-layer-shell')
        lang.follow(watch=False)
        self.loop = GLib.MainLoop()
        self.jobs = ThreadPoolExecutor(1)
        self.busy = 0
        self.waiting = {}
        self.controls = {}
        self.outputs, self.output = [], None
        self.night_times = {}
        self.syncing = False
        self.wake = threading.Event()
        self.accent, self.colors = dl.STILL_ACCENT, dl.shell_palette()

        win = self.win = Gtk.Window(title='AsciiWm Settings', decorated=False, resizable=False)
        self.symbols = 'Material Symbols Rounded' in {
            f.get_name() for f in win.get_pango_context().list_families()}
        LS.init_for_window(win)
        LS.set_namespace(win, 'awm-settings')
        LS.set_layer(win, LS.Layer.OVERLAY)
        LS.set_exclusive_zone(win, -1)
        LS.set_keyboard_mode(win, LS.KeyboardMode.ON_DEMAND)
        win.connect('close-request', lambda *_: self.quit())
        self.style = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_display(win.get_display(), self.style,
                                                  Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
        keys = Gtk.EventControllerKey()
        keys.connect('key-pressed', self.key)
        win.add_controller(keys)
        for button in (1, 3):
            carry = Gtk.GestureDrag(button=button, propagation_phase=Gtk.PropagationPhase.CAPTURE)
            carry.connect('drag-begin', self.carry)
            carry.connect('drag-update', self.drag_title)
            carry.connect('end', lambda *_: win.set_cursor(None))
            win.add_controller(carry)

        self.body = self.outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7, css_classes=['body'])
        self.polls = 0
        self.index, self.building, self.heading, self.spot = [], None, '', None
        self.power = self.keyboard = None
        scroll = Gtk.ScrolledWindow(child=self.body, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                    css_classes=['panel'])
        scroll.set_overflow(Gtk.Overflow.HIDDEN)
        self.scroll = scroll
        self.position = None
        initial = dl.state() or {}
        self.place(initial)
        self.fancy = dl.cards_ascii()
        lib = skin.load(ROOT / 'bar-strip.so')
        self.skin = skin.Skin(lib, SOCK, self.layout_items, 1/40) if lib else None
        if self.skin:
            self.skin.origin = self.corner
            stack = Gtk.Overlay(child=self.skin)
            stack.add_overlay(scroll)
            stack.set_measure_overlay(scroll, True)
            win.set_child(stack)
            press = Gtk.GestureClick(button=0, propagation_phase=Gtk.PropagationPhase.CAPTURE)
            press.connect('pressed', lambda _g, _n, x, y: self.fancy and self.skin.ping(x, y))
            stack.add_controller(press)
            scroll.get_vadjustment().connect('value-changed', lambda _: self.touch())
        else:
            win.set_child(chars.framed(scroll) if self.fancy else scroll)
        self.build()
        self.syncing = True
        self.read_config()
        self.show_rotation()
        self.show_output(initial)
        self.show_music()
        self.syncing = False
        self.dress()

    def place(self, st):
        self.view = dl.viewport(st)
        self.room = dl.bar_room(st)
        left, top, right, bottom = self.room
        width = min(WIDTH, int(self.view[0]) - 2 * max(12, left, right))
        height = min(HEIGHT, int(self.view[1]) - 2 * max(12, top, bottom))
        self.scroll.set_size_request(max(320, width), max(240, height))
        if self.position is not None:
            self.move_to(*self.position)

    def corner(self):
        return self.position or ((int(self.view[0]) - self.win.get_width()) // 2,
                                 (int(self.view[1]) - self.win.get_height()) // 2)

    def move_to(self, x, y):
        left, top, right, bottom = self.room
        x = max(left, min(round(x), int(self.view[0]) - self.win.get_width() - right))
        y = max(top, min(round(y), int(self.view[1]) - self.win.get_height() - bottom))
        if self.position == (x, y):
            return
        if self.position is None:
            LS.set_anchor(self.win, LS.Edge.LEFT, True)
            LS.set_anchor(self.win, LS.Edge.TOP, True)
        self.position = x, y
        LS.set_margin(self.win, LS.Edge.LEFT, x)
        LS.set_margin(self.win, LS.Edge.TOP, y)
        self.touch()

    def grab_title(self, gesture, x, y):
        self.drag_start = self.corner()
        gesture.get_widget().set_cursor_from_name('grabbing')

    def carry(self, gesture, x, y):
        """The key that moves windows moves the panel too, wherever it is held."""
        held = {'Super': Gdk.ModifierType.SUPER_MASK, 'Ctrl': Gdk.ModifierType.CONTROL_MASK}.get(dl.mod_name(), Gdk.ModifierType.ALT_MASK)
        if not gesture.get_current_event_state() & held:
            gesture.set_state(Gtk.EventSequenceState.DENIED)
            return
        gesture.set_state(Gtk.EventSequenceState.CLAIMED)
        self.drag_start = self.corner()
        self.win.set_cursor_from_name('grabbing')

    def drag_title(self, gesture, dx, dy):
        x, y = self.drag_start
        self.move_to(x + dx, y + dy)

    def dress(self):
        """Characters that follow the pointer or the plain look, as chosen on the Look page."""
        if self.skin:
            self.skin.switch(self.fancy)
            self.title.set_visible(not self.fancy)
            self.name.set_visible(self.fancy)
        self.restyle()

    def touch(self, seconds=0):
        if self.skin and self.fancy:
            self.skin.touch(seconds)

    def layout_items(self, area):
        """Everything the character painter has to know, in its own coordinates."""
        Item, high = skin.Item, area.get_height()
        found = [Item(skin.PANEL, 0, 0, 0, area.get_width(), high)] + skin.items_of(area, self.scroll, self.accent)
        ok, b = self.spot.compute_bounds(area) if self.spot and self.spot.get_mapped() else (False, None)
        if ok:
            found.append(Item(skin.BUTTON, skin.LIT | skin.HELD, b.get_x(), b.get_y(), b.get_width(), b.get_height()))
        ok, b = self.name.compute_bounds(area)
        if ok and self.name.dots:
            found.append(Item(skin.QUIET, 0, b.get_x(), b.get_y(), b.get_width(), b.get_height(), .10))
            found.append(Item(skin.WORD, 0, b.get_x(), b.get_y(), b.get_width(), b.get_height(), 0,
                              skin.rgb(self.colors['text']), b'SETTINGS'))
        return found

    def key(self, _c, val, _code, state):
        if val == Gdk.KEY_Escape:
            if self.search.get_text():
                self.search.set_text('')
                return True
            return self.quit()
        letter = Gdk.keyval_to_unicode(val)
        held = state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SUPER_MASK)
        if val in (Gdk.KEY_f, Gdk.KEY_F) and state & Gdk.ModifierType.CONTROL_MASK:
            self.search.grab_focus()
            return True
        if letter > 32 and chr(letter).isalnum() and not held and not self.search.has_focus() and not isinstance(self.win.get_focus(), Gtk.Text):
            self.search.grab_focus()
            self.search.set_text(self.search.get_text() + chr(letter))
            self.search.set_position(-1)
            return True
        return False

    def note(self, text, tip, widget):
        if self.building and text and not isinstance(text, lang.Own):
            self.index.append(dict(text=text, tip=tip or '', at=widget, page=self.building[0], view=self.building[1], section=self.heading))

    @staticmethod
    def rank(query, entry):
        best = 9
        for words in (query, MEANS.get(query, '')):
            if not words:
                continue
            late = 0 if words == query else 2
            for n, field in enumerate(('text', 'section', 'tip')):
                for text in {entry[field].lower(), str(lang.t(entry[field])).lower()}:
                    if text == words:
                        best = min(best, late + n * 1.5)
                    elif text.startswith(words) or ' ' + words in text:
                        best = min(best, late + .5 + n * 1.5)
                    elif len(words) > 2 and words in text:
                        best = min(best, late + 1 + n * 1.5)
        if best == 9 and len(query) > 3 and difflib.get_close_matches(query, entry['text'].lower().split(), 1, .74):
            best = 6
        return best

    def look_up(self, *_):
        query = ' '.join(self.search.get_text().lower().split())
        while child := self.found.get_first_child():
            self.found.remove(child)
        self.hits = []
        if not query:
            self.pages.set_visible_child_name(self.page)
            self.controls['tab-' + self.page].add_css_class('lit')
            self.touch(.2)
            return
        seen = set()
        for score, n in sorted((self.rank(query, entry), n) for n, entry in enumerate(self.index)):
            entry = self.index[n]
            same = entry['text'], entry['page'], entry['section']
            if score < 9 and same not in seen and len(self.hits) < 12:
                seen.add(same)
                self.hits.append(entry)
        for name in PAGES:
            self.controls['tab-' + name].remove_css_class('lit')
        for entry in self.hits:
            row = Gtk.Box(spacing=10)
            row.append(label(entry['text'], hexpand=True, ellipsize=Pango.EllipsizeMode.END))
            place = [PAGES[entry['page']], *([entry['section']] if entry['section'] != entry['text'] else [])]
            row.append(label(' · '.join(map(str, map(lang.t, place))), 'dim', xalign=1, ellipsize=Pango.EllipsizeMode.END))
            b = Gtk.Button(child=row, tooltip_text=entry['tip'] or None)
            b.connect('clicked', lambda *_, e=entry: self.visit(e))
            self.found.append(b)
        if not self.hits:
            self.found.append(label('Nothing here has that name', 'dim'))
        self.pages.set_visible_child_name('found')
        self.scroll.get_vadjustment().set_value(0)
        self.touch(.2)

    def visit(self, entry):
        self.search.set_text('')
        self.turn(entry['page'])
        if entry['view']:
            self.bar_view(entry['view'])
        if entry['at'] in self.thumbs.values() and not entry['at'].get_parent():
            self.show_group('all')
        self.win.set_focus(None)
        GLib.timeout_add(60, self.point_at, entry['at'])

    def point_at(self, widget):
        if isinstance(widget, str):
            widget = self.board.chips.get(widget, self.board)
        ok, b = widget.compute_bounds(self.outer)
        if ok:
            slide = self.scroll.get_vadjustment()
            slide.set_value(b.get_y() + b.get_height()/2 - slide.get_page_size()/2)
        if self.spot:
            self.spot.remove_css_class('spot')
        self.spot = widget
        widget.add_css_class('spot')
        self.touch(.3)

        def leave():
            if self.spot is widget:
                self.spot = None
                self.touch(.2)
            widget.remove_css_class('spot')
            return False
        GLib.timeout_add(2200, leave)
        return False

    def section(self, text, *extra):
        row = Gtk.Box(spacing=6, margin_top=3)
        row.append(label(text, 'section'))
        self.heading = text
        self.note(text, '', row)
        for child in extra:
            row.append(child)
            for entry in self.index:
                if entry['at'] is child:
                    entry['section'] = text
        self.body.append(row)

    def button(self, name, text, action, glyph='', cls='', tip=None):
        if glyph and self.symbols:
            child = Gtk.Box(spacing=6, halign=Gtk.Align.CENTER)
            child.append(label(glyph, 'glyph'))
            child.append(label(text))
        else:
            child = label(text, xalign=.5)
        b = Gtk.Button(child=child, css_classes=cls.split(), tooltip_text=tip)
        b.connect('clicked', lambda *_: action())
        self.controls[name] = b
        self.note(text, tip, b)
        return b

    def even(self, widgets, columns, gap=6, row_gap=4):
        grid = Gtk.Grid(column_spacing=gap, row_spacing=row_gap, column_homogeneous=True)
        for i, w in enumerate(widgets):
            w.set_hexpand(True)
            grid.attach(w, i % columns, i // columns, 1, 1)
        self.body.append(grid)
        return grid

    def slider(self, name, caption, low, high, step, change, tip, side=None):
        """`change(value)` runs shortly after the last movement."""
        row = Gtk.Box(spacing=6, tooltip_text=tip)
        row.append(label(caption, width_chars=10))
        scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, low, high, step)
        scale.set_draw_value(False)
        scale.set_direction(Gtk.TextDirection.LTR)
        scale.set_hexpand(True)
        for c in list(scale.observe_controllers()):
            if isinstance(c, Gtk.EventControllerScroll):
                scale.remove_controller(c)
        row.append(scale)
        value = side or label('', 'value', xalign=1, width_chars=5)
        row.append(value)
        self.body.append(row)
        self.controls[name] = scale
        self.note(caption, tip, row)

        def moved(_):
            self.caption(name)
            self.touch()
            if self.syncing or change is None:
                return
            if name in self.waiting:
                GLib.source_remove(self.waiting[name][0])
            job = lambda v=scale.get_value(): change(v)  # noqa: E731
            self.waiting[name] = GLib.timeout_add(180, self.settle, name), job
        scale.connect('value-changed', moved)
        scale.value_label = value.get_child() if side else value
        return row

    def switch(self, name, caption, action, tip):
        box = Gtk.Box(spacing=8, tooltip_text=tip, height_request=30)
        box.append(label(caption, hexpand=True))
        s = Gtk.Switch(valign=Gtk.Align.CENTER)
        s.connect('notify::active', lambda w, _: self.syncing or self.do(lambda: action(w.get_active())))
        s.connect('notify::state', lambda *_: self.touch(.4))
        s.connect('notify::active', lambda *_: self.touch(.4))
        box.append(s)
        self.controls[name] = s
        self.note(caption, tip, box)
        return box

    def switches(self, items):
        grid = Gtk.Grid(column_spacing=22, row_spacing=2, column_homogeneous=True)
        for i, w in enumerate(items):
            w.set_hexpand(True)
            grid.attach(w, i % 2, i // 2, 1, 1)
        self.body.append(grid)

    def tunes(self, group):
        for name, (owner, table, key, shipped, low, high, step, caption, tip) in TUNES.items():
            if owner == group:
                kind = type(shipped)
                self.slider(name, caption, low, high, step,
                            lambda v, t=table, k=key, kind=kind: dl.tune({(t, k): kind(round(v, 2))}), tip)

    def group(self, text, group):
        self.section(text, Gtk.Box(hexpand=True),
                     self.button('reset-' + group, 'Reset', lambda: self.reset(group), cls='quiet',
                                 tip='Back to the shipped values'))
        self.tunes(group)

    def build(self):
        head = Gtk.Box(spacing=8)
        handle = Gtk.Box(hexpand=True)
        handle.set_cursor_from_name('grab')
        drag = Gtk.GestureDrag(button=1)
        drag.connect('drag-begin', self.grab_title)
        drag.connect('drag-update', self.drag_title)
        drag.connect('drag-end', lambda *_: handle.set_cursor_from_name('grab'))
        handle.add_controller(drag)
        head.append(handle)
        self.title = label('Settings', 'title', hexpand=True)
        handle.append(self.title)
        if self.skin:
            self.name = chars.heading('SETTINGS', self.skin.lib, self.colors['text'])
            self.name.set_hexpand(True)
            handle.append(self.name)
        self.search = Gtk.Entry(placeholder_text='Search', width_chars=14, max_width_chars=14, tooltip_text='Type to find a setting · Ctrl+F')
        self.search.connect('changed', self.look_up)
        self.search.connect('activate', lambda *_: self.hits and self.visit(self.hits[0]))
        self.hits = []
        head.append(self.search)
        repo = self.button('repository', lang.own('GitHub ↗'), self.open_repository,
                           cls='quiet repository', tip=lang.own(REPOSITORY))
        repo.set_cursor_from_name('pointer')
        head.append(repo)
        head.append(self.button('light', self.other_light(), lambda: self.do(lambda: dl.set_light(not dl.light(True))),
                                'light_mode', cls='quiet',
                                tip='Light colours for AsciiWm, your terminals and every app that can follow'))
        tint.changed(self.show_light)
        self.show_light()
        head.append(self.button('language', lang.own(lang.SHORT[lang.now]), lambda: self.turn('system'), 'language', cls='quiet',
                                tip='Language'))
        head.append(self.button('close', '✕', self.quit, cls='quiet', tip='Close · Esc'))
        self.body.append(head)
        self.even([
            self.button('home', 'Home', lambda: self.start(ASCIIWM, 'msg', 'action', 'home-toggle'), 'home',
                        tip='Back to the middle, and back again'),
            self.button('fit', 'Fit', lambda: self.start(AWM, 'fit'), 'fit_screen', tip='Fit the focused window'),
            self.button('mission', 'Windows', lambda: self.start(AWMW, 'toggle', 'mission'), 'grid_view',
                        tip='Mission Control'),
            self.button('arrange-windows', 'Arrange', lambda: self.start(AWMW, 'toggle', 'arrange'), 'dashboard',
                        tip='Arrange windows'),
            self.button('keys', 'Keys', lambda: self.start(AWM, 'sheet'), 'keyboard', tip='Keyboard shortcuts'),
        ], 5)
        self.even([self.button('tab-' + key, text, lambda k=key: self.turn(k), cls='tab')
                   for key, text in PAGES.items()], len(PAGES))
        self.pages = Gtk.Stack(vhomogeneous=False, hhomogeneous=True)
        for key in PAGES:
            self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
            self.building, self.heading = (key, None), ''
            getattr(self, 'page_' + key)()
            self.pages.add_named(self.body, key)
        self.building = None
        self.found = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
        self.pages.add_named(self.found, 'found')
        self.outer.append(self.pages)
        page = dl.prefs().get('page')
        self.turn(page if page in PAGES else 'look', False)

    @staticmethod
    def other_light():
        return 'Dark mode' if dl.light() else 'Light mode'

    def show_light(self):
        """The button names the look a click brings."""
        child = self.controls['light'].get_child()
        if isinstance(child, Gtk.Box):
            child.get_first_child().set_text('dark_mode' if dl.light() else 'light_mode')
            child = child.get_last_child()
        child.set_text(self.other_light())

    def turn(self, key, keep=True):
        self.page = key
        self.pages.set_visible_child_name(key)
        for name in PAGES:
            b = self.controls['tab-' + name]
            (b.add_css_class if name == key else b.remove_css_class)('lit')
        self.scroll.get_vadjustment().set_value(0)
        self.touch(.2)
        if keep:
            self.do(lambda: dl.set_pref('page', key))
        if key == 'system' and not self.health.get_text():
            self.check()

    def show_rotation(self):
        on, seconds, pool = pointer_cycle.settings()
        dl.show_switch(self.controls['auto-pointer'], on)
        self.pointer_interval.set_text(f'{seconds} s' if seconds < 60 else f'{seconds // 60} min')
        self.controls['pointer-less'].set_sensitive(seconds > pointer_cycle.INTERVALS[0])
        self.controls['pointer-more'].set_sensitive(seconds < pointer_cycle.INTERVALS[-1])
        for key in pointer_cycle.POOLS:
            b = self.controls['pool-' + key]
            (b.add_css_class if key == pool else b.remove_css_class)('lit')
        enabled, minutes = dl.rotation_settings()
        dl.show_switch(self.controls['auto-background'], enabled)
        self.rotation_label.set_text(f'{minutes} min')
        self.controls['rotate-less'].set_sensitive(minutes > dl.ROTATION_MINUTES[0])
        self.controls['rotate-more'].set_sensitive(minutes < dl.ROTATION_MINUTES[-1])

    def show_group(self, key, keep=True):
        while child := self.scenes.get_first_child():
            self.scenes.remove(child)
        names, columns, size = self.thumbs, max(10, -(-len(self.thumbs) // 5)), (36, 22)
        if key in dl.SCENE_GROUPS:
            names = dl.SCENE_GROUPS[key][1]
            columns, size = (7, (96, 58)) if len(names) <= 14 else (10, (72, 44))
        for i, name in enumerate(n for n in names if n in self.thumbs):
            tile = self.thumbs[name]
            tile.set_hexpand(True)
            tile.get_child().set_size_request(*size)
            self.scenes.attach(tile, i % columns, i // columns, 1, 1)
        for name in ('all', *dl.SCENE_GROUPS):
            b = self.controls['group-' + name]
            (b.add_css_class if name == key else b.remove_css_class)('lit')
        self.touch(.2)
        if keep:
            self.do(lambda: dl.set_pref('scene_group', key))

    def page_look(self):
        self.scene = label('', 'dim')
        self.section('Background', self.scene, Gtk.Box(hexpand=True),
                     self.switch('animate-background', 'Animate', dl.set_background_animation,
                                 'Turn off animation and mouse tracking on all screens without changing the scene'),
                     self.switch('battery-saver', 'Save on battery', lambda on: dl.set_pref('battery_saver', on),
                                 'Moving backgrounds use less power without the charger'))
        row = Gtk.Box(spacing=6)
        row.append(self.switch('auto-background', 'Auto-change', dl.set_rotation,
                               'Cycle through built-in backgrounds on all screens'))
        row.append(Gtk.Box(hexpand=True))
        row.append(label('Every', 'dim'))
        row.append(self.button('rotate-less', '−', lambda: self.do(lambda: dl.set_rotation(step=-1)),
                               cls='quiet', tip='Shorter interval'))
        self.rotation_label = label('', 'value', xalign=.5, width_chars=6)
        row.append(self.rotation_label)
        row.append(self.button('rotate-more', '+', lambda: self.do(lambda: dl.set_rotation(step=1)),
                               cls='quiet', tip='Longer interval'))
        self.body.append(row)
        self.output_controls('look')
        groups = {'all': 'All', **{key: text for key, (text, _) in dl.SCENE_GROUPS.items()}}
        self.even([self.button('group-' + key, text, lambda k=key: self.show_group(k), cls='tab')
                   for key, text in groups.items()], 6)
        self.thumbs = {}
        self.pictures = {}
        for name in dl.BACKDROPS:
            path = ROOT / 'backgrounds' / f'{name}.jpg'
            if not path.is_file():
                continue
            pic = Gtk.Picture(content_fit=Gtk.ContentFit.COVER, can_shrink=True, alternative_text=name,
                              halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
            pic.set_size_request(*THUMB)
            pic.set_overflow(Gtk.Overflow.HIDDEN)
            b = Gtk.Button(child=pic, css_classes=['thumb'], tooltip_text=lang.own(name.capitalize()))
            b.connect('clicked', lambda *_, n=name: self.background(n))
            self.note(name.capitalize(), '', b)
            self.controls['bg-' + name] = b
            self.pictures[path] = pic
            self.thumbs[name] = b
        self.scenes = Gtk.Grid(row_spacing=2, column_homogeneous=True)
        self.body.append(self.scenes)
        group = dl.prefs().get('scene_group')
        self.show_group(group if group in groups else 'all', False)
        self.section('App windows', Gtk.Box(hexpand=True),
                     self.switch('file-icons', 'ASCII files', lambda on: run(AWM, 'icons', 'on' if on else 'off'),
                                 'File and folder icons for this user. Reopen your file manager if needed.'))
        self.switches([
            self.switch('glass', 'See-through', self.set_glass, 'Show the background through every app'),
            self.switch('blur', 'Blur background', lambda on: dl.tune({('decorations', 'blur'): on}),
                        'Soften what is behind see-through apps, so text stays readable')])
        self.slider('see-through', 'Amount', 0, 70, 1, dl.see_through, 'How much of the background shows through apps')
        self.switches([
            self.switch('apps-ascii', 'ASCII in apps',
                        lambda on: dl.tune({('decorations', 'app_background'): 'ascii' if on else 'plain'}),
                        'Characters on the plain background of every app, never on its text or pictures'),
            self.switch('titles', 'Titles follow mouse', dl.follow_titles, TITLES)])
        self.slider('apps-strength', 'Strength', 10, 100, 1,
                    lambda v: dl.tune({('decorations', 'app_background_strength'): round(v / 100, 2)}),
                    'How clearly the characters in apps show')
        self.group('Window frames', 'frame')
        self.switches([
            self.switch('cards-ascii', 'ASCII cards', lambda on: dl.set_pref('cards_ascii', on),
                        'Characters that follow the pointer here, on signs, and on every card and sheet you open'),
            self.switch('menu-ascii', 'ASCII menus', lambda on: dl.set_pref('menu_ascii', on),
                        dl.keys('Alt+D and every other list, drawn from characters that follow the pointer'))])

    def page_mouse(self):
        self.pointer = None
        self.arrows = {}
        row = Gtk.Box(spacing=6)
        toggle = self.switch('auto-pointer', 'Auto-change', pointer_cycle.configure,
                             'Shuffle built-in mouse pointers at the chosen interval')
        toggle.set_hexpand(False)
        row.append(toggle)
        row.append(Gtk.Separator(orientation=Gtk.Orientation.VERTICAL))
        row.append(label('Every', 'dim'))
        row.append(self.button('pointer-less', '−', lambda: self.do(lambda: pointer_cycle.configure(step=-1)),
                               cls='quiet', tip='Shorter interval'))
        self.pointer_interval = label('', 'value', xalign=.5, width_chars=6)
        row.append(self.pointer_interval)
        row.append(self.button('pointer-more', '+', lambda: self.do(lambda: pointer_cycle.configure(step=1)),
                               cls='quiet', tip='Longer interval'))
        row.append(Gtk.Separator(orientation=Gtk.Orientation.VERTICAL))
        for key, caption in pointer_cycle.POOLS.items():
            choose = self.button('pool-' + key, caption,
                                 lambda k=key: self.do(lambda: pointer_cycle.configure(pool=k)), cls='tab')
            choose.set_size_request(62, -1)
            row.append(choose)
        self.pointer_name = label('', 'dim', xalign=1, hexpand=True, ellipsize=Pango.EllipsizeMode.END, max_width_chars=12)
        row.append(self.pointer_name)
        row.append(self.button('pointer-next', 'Next', lambda: self.do(pointer_cycle.next_pointer),
                               tip='Next random pointer'))
        self.body.append(row)
        found = pointers.themes(ROOT)
        mine = [n for n in found if n.startswith(pointers.PREFIX)]

        def choices(names, columns, high):
            buttons = []
            for name in names:
                pic = Preview(high)
                box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
                box.append(pic)
                text = found.get(name, 'System')
                text = text if name in mine or name == 'none' else lang.own(text)
                box.append(label(text, 'shape', xalign=.5, ellipsize=Pango.EllipsizeMode.END, max_width_chars=12))
                about = pointers.STYLES.get(name.removeprefix(pointers.PREFIX), ('', text))[1]
                b = Gtk.Button(child=box, css_classes=['thumb'], tooltip_text=about)
                b.connect('clicked', lambda *_, n=name: self.set_pointer(theme=n))
                self.controls['ptr-' + name] = b
                self.arrows[name] = pic, high
                buttons.append(b)
            self.even(buttons, columns, 2, row_gap=1)
            return self.body.get_last_child()

        self.live_names = {pointers.PREFIX + key for key in pointers.LIVE}
        self.reels = {}
        self.reel_timer = None
        self.new_names = {pointers.PREFIX + key for key in pointers.NEW_STYLES}
        self.pointer_grids = {}
        self.gallery = False, False
        collections = Gtk.Box(spacing=5, homogeneous=True)
        modes = Gtk.Box(spacing=5, homogeneous=True)
        for key, caption, group, action in (
                ('mouse-classic', 'Classic', collections, lambda: self.pointer_group(new=False)),
                ('mouse-new', 'New', collections, lambda: self.pointer_group(new=True)),
                ('mouse-still', 'Still', modes, lambda: self.pointer_group(live=False)),
                ('mouse-live', 'Live', modes, lambda: self.pointer_group(live=True))):
            tab = self.button(key, caption, action, cls='tab')
            tab.set_size_request(78, -1)
            group.append(tab)
        self.section('Drawn with characters', Gtk.Box(hexpand=True), collections,
                     Gtk.Separator(orientation=Gtk.Orientation.VERTICAL), modes)
        for new, live, columns, height in ((False, False, 8, 23), (False, True, 7, 42),
                                           (True, False, 8, 66), (True, True, 7, 64)):
            names = [n for n in mine if (n in self.live_names) == live and (n in self.new_names) == new]
            if not names:
                continue
            grid = choices(names, columns, height)
            self.pointer_grids[new, live] = grid
            grid.set_visible(False)
            if live:
                grid.connect('map', self.play_pointers)
                grid.connect('unmap', self.stop_pointers)
        self.pointer_group()
        self.section('Size', label('open apps change when reopened', 'dim'))
        self.even([self.button(f'ptr-size-{n}', text, lambda n=n: self.set_pointer(size=n), tip=f'{n} pixels')
                   for n, text in SIZES.items()], 4)
        self.section('Behaviour')
        self.switches([
            self.switch('hover', 'Hover focus', lambda on: dl.tune({('', 'focus_follows_mouse'): on}),
                        'Focus the window under the pointer without clicking'),
            self.switch('edge', 'Edge pan', lambda on: run(AWM, 'pan', 'on' if on else 'off'),
                        'Move the view when the pointer reaches a screen edge')])
        named = label('move over these', 'dim')
        self.section('Try it', named)
        self.trial = {}
        cells = []
        for shape, text in SHAPES.items():
            pic = Preview(40)
            pic.set_cursor_from_name(shape)
            over = Gtk.EventControllerMotion()
            over.connect('enter', lambda *_, t=text: named.set_text(t))
            over.connect('leave', lambda *_: named.set_text('move over these'))
            pic.add_controller(over)
            self.trial[shape] = pic
            cells.append(pic)
        self.even(cells, len(cells))
        self.section('Installed on this computer')
        choices(['none', *(n for n in found if n not in mine)], 4, 28)

    def page_control(self):
        self.group('Motion', 'motion')
        mute = self.button('mute', '', self.mute, cls='quiet mute', tip='Mute or unmute')
        mute.get_child().set_width_chars(5)
        mute.get_child().set_xalign(1)
        self.section('Sound and screen')
        self.sound_head = self.body.get_last_child()
        self.volume_row = self.slider('volume', 'Volume', 0, 100, 1, lambda v: dd.level('volume', v),
                                      'Speaker volume', side=mute)
        self.light_row = self.slider('brightness', 'Brightness', -75 if dl.is_session() else 0, 100, 1, lambda v: dd.level('brightness', v),
                                     'Screen brightness')
        self.keys_row = self.slider('keyboard-light', 'Keyboard', 0, 100, 1, dd.set_keyboard_light,
                                    'How bright the keyboard light is')
        self.keys_note = Gtk.Box(spacing=6)
        self.keys_note.append(label('Keyboard', width_chars=10))
        self.keys_note.append(label(NO_KEYS_LIGHT, 'dim', hexpand=True, wrap=True))
        self.body.append(self.keys_note)
        self.keys_row.set_visible(False)
        self.keys_note.set_visible(False)
        self.section('Night light',
                     self.switch('night', 'Warmer colours', lambda on: dl.set_night(on=on), 'Less blue light in the evening, easier on the eyes'))
        self.night_head = self.body.get_last_child()
        self.night_row = self.slider('night-warmth', 'Warmth', 0, 100, 5, lambda v: dl.set_night(kelvin=round(6000 - 40 * v)),
                                     'From a hint of warmth to candle light')
        times = Gtk.Box(spacing=6)
        times.append(self.button('night-always', 'All day', lambda: self.do(lambda: dl.set_night(always=not dl.night()['always'])),
                                 tip='Warm at every hour, not only in the evening'))
        times.append(Gtk.Box(hexpand=True))
        for key, text in (('from', 'From'), ('until', 'Until')):
            times.append(label(text, 'dim'))
            times.append(self.button(f'night-{key}-less', '−', lambda k=key: self.night_step(k, -30), cls='quiet'))
            self.night_times[key] = label('', 'value', xalign=.5, width_chars=8)
            times.append(self.night_times[key])
            times.append(self.button(f'night-{key}-more', '+', lambda k=key: self.night_step(k, 30), cls='quiet'))
        self.body.append(times)
        self.night_box = times
        for row in (self.night_head, self.night_row, self.night_box):
            row.set_visible(dl.is_session() and os.access(ROOT / 'awm-night', os.X_OK))
        self.section('Power')
        self.power_head = self.body.get_last_child()
        tips = {'power-saver': 'Longest battery life', 'balanced': 'The everyday setting',
                'performance': 'Full speed, more heat and noise'}
        self.even([self.button('power-' + key, text, lambda k=key: self.set_power(k), tip=tips[key])
                   for key, text in POWER.items()], 3)
        self.power_row = self.body.get_last_child()
        self.cpu_power_row()
        self.gpu_row = Gtk.Box(spacing=14)
        self.gpu_row.append(self.switch('gpu-awake', gpu_wake.TITLE, gpu_wake.toggle, gpu_wake.TIP))
        self.gpu_note = label(gpu_wake.TIP, 'dim', hexpand=True, xalign=1, wrap=True)
        self.gpu_row.append(self.gpu_note)
        self.gpu_row.set_visible(bool(gpu_wake.devices()) or gpu_wake.enabled())
        self.body.append(self.gpu_row)
        self.fan_rows()
        for row in (self.sound_head, self.volume_row, self.light_row, self.power_head, self.power_row):
            row.set_visible(False)
        self.section('Connections')
        self.even([self.button('net-wifi', 'Wi-Fi', lambda: self.start(AWMW, 'toggle', 'wifi'), 'wifi',
                               tip='Wi-Fi, VPN, DNS and hotspot'),
                   self.button('net-bluetooth', 'Bluetooth', lambda: self.start(AWMW, 'toggle', 'bluetooth'), 'bluetooth',
                               tip='Headphones, phones and files'),
                   self.button('awake', 'Keep awake', self.awake, 'coffee',
                               tip='Hold off lock, screen-off and sleep until you switch it off')], 3)
        self.switches([self.switch('awake-lid', 'Awake with lid closed', self.awake_lid,
                                   'Keep awake also holds when you close the laptop. '
                                   'It stays unlocked and warm: not for in a bag')])
        self.body.get_last_child().set_visible(dd.has_lid())

        self.section('Sleep screen', self.button('sleep-now', 'Show it', lambda: self.start(AWM, 'sleep'), cls='quiet',
                                                 tip='A scene that follows the mouse. A key or a click ends it'))
        self.even([self.button(f'sleep-{n}', f'{n} min' if n else 'Off', lambda n=n: self.do(lambda: run(AWM, 'sleep', 'after', n or 'off')),
                               tip=f'Comes after {n} minutes without mouse and keys. Your apps run on' if n else 'Never by itself')
                   for n in SLEEPS], len(SLEEPS))
        self.sleep_row = self.body.get_last_child()
        self.sleep_row.set_visible(dl.is_session())
        self.switches([self.switch('sleep-lock', 'Ask for password', lambda on: dl.set_pref('sleep_lock', on),
                                   'Only your password ends the sleep screen')])
        self.section('PC sleep')
        self.pc_head = self.body.get_last_child()
        self.even([self.button(f'pc-sleep-{n}', f'{n} min' if n else 'Off', lambda n=n: self.do(lambda: run(AWM, 'sleep', 'pc', n or 'off')),
                               tip=f'The PC sleeps after {n} minutes without mouse and keys, unless Keep awake is on' if n
                               else 'The PC never sleeps by itself')
                   for n in PC_SLEEPS], len(PC_SLEEPS))
        self.pc_row = self.body.get_last_child()
        self.section('Battery warning')
        self.battery_head = self.body.get_last_child()
        self.even([self.button(f'battery-{n}', f'{n}%' if n else 'Off', lambda n=n: self.do(lambda: run(AWM, 'battery', 'warn', n or 'off')),
                               tip=f'A notification asks for the charger when {n}% is left' if n else 'No battery warning')
                   for n in BATTERY_WARNS], len(BATTERY_WARNS))
        self.battery_row = self.body.get_last_child()
        for row in (self.pc_head, self.pc_row):
            row.set_visible(dl.is_session())
        for row in (self.battery_head, self.battery_row):
            row.set_visible(dl.is_session() and bool(dd.batteries()))

    def page_widgets(self):
        part = lambda n: lambda on: run(AWM, 'widgets', 'on' if on else 'off', n)  # noqa: E731
        self.section('On screen')
        self.switches([self.switch('dock', 'Dock', part('dock'), 'Show the app dock'),
                       self.switch('hud', 'Small clock', part('hud'), 'Show the pinned clock')])
        self.section('Widgets', label('lit = open', 'dim'))
        self.cards = sorted((n for n in dl.WIDGET_NAMES if n not in ('settings', 'jump', 'mission', 'arrange')),
                            key=self.card_order)
        buttons = []
        for name in self.cards:
            b = self.button('card-' + name, self.card_title(name), lambda n=name: self.start(AWMW, 'toggle', n),
                            tip=wt.WIDGET_TITLES[name].partition(' · ')[2].capitalize() or None)
            b.get_child().set_ellipsize(Pango.EllipsizeMode.END)
            buttons.append(b)
        self.cards_grid = self.even(buttons, 3)
        self.section('Scratchpads', label('lit = in view', 'dim'))
        icons = {'terminal': 'terminal', 'calc': 'calculate', 'files': 'folder', 'notes': 'edit_note'}
        self.even([self.button('pad-' + n, n.capitalize(), lambda n=n: self.start(AWM, 'scratchpad', n),
                               icons.get(n, '')) for n in dl.SCRATCHPADS], 4)

    def page_bar(self):
        outer = self.body
        views = Gtk.Stack(vhomogeneous=False)

        def choose(which):
            views.set_visible_child_name(which)
            for key in ('parts', 'arrange', 'music'):
                b = self.controls['bar-' + key]
                (b.add_css_class if which == key else b.remove_css_class)('lit')
            self.scroll.get_vadjustment().set_value(0)
            self.touch(.2)

        self.even([self.button('bar-parts', 'Status bar', lambda: choose('parts'), cls='tab quiet'),
                   self.button('bar-arrange', 'Arrange', lambda: choose('arrange'), cls='tab quiet'),
                   self.button('bar-music', 'Music', lambda: choose('music'), cls='tab quiet')], 3)
        for name, build in (('parts', self.bar_parts), ('arrange', self.bar_arrange), ('music', self.music)):
            self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5 if name == 'parts' else 7)
            self.building = 'bar', name
            build()
            views.add_named(self.body, name)
        self.building = 'bar', None
        self.bar_view = choose
        self.body = outer
        outer.append(views)
        choose('parts')

    def bar_arrange(self):
        def store(places, hidden):
            def change():
                dl.set_bar_layout(places)
                if set(hidden) != dl.bar_hidden():
                    dl.set_pref('bar_hide', hidden)
            self.do(change)
        self.fullscreen = bool(dl.canvas_fullscreen_key())
        self.heading = 'Arrange'
        self.board = bar_board.Board(store, lambda: self.touch(.2), (
            self.button('bar-all', 'Everything', lambda: self.board.only(()), tip='Show every part'),
            self.button('bar-few', 'Essentials', lambda: self.board.only(set(dl.BAR_PARTS) - dl.BAR_FEW),
                        tip='Only the parts you need every day')))
        for name in (name for names in dl.BAR_HOMES for name in names):
            if name in dl.BAR_PARTS and (name != 'fullscreen' or self.fullscreen):
                self.note(dl.BAR_PARTS[name], '', name)
        for name in ('back', 'on', 'switch', 'reset', 'off_head'):
            self.controls['board-' + name.replace('_', '-')] = getattr(self.board, name)
        for n, head in enumerate(self.board.heads):
            self.controls[f'board-place-{n}'] = head
        self.body.append(self.board)
        self.body.append(label('Parts with nothing to show hide themselves. '
                               'If the bar gets too long, the least important go first.', 'dim',
                               wrap=True, max_width_chars=48))

    def bar_parts(self):
        self.switches([
            self.switch('bar', 'Show the bar', lambda on: run(AWM, 'widgets', 'on' if on else 'off', 'bar'),
                        dl.keys('Show the status bar · Alt+`')),
            self.switch('bar-ascii', 'ASCII, follows mouse', lambda on: dl.set_pref('bar_ascii', on),
                        'Draw the bar from characters that follow the pointer')])
        self.switches([
            self.switch('island', 'Living island', lambda on: dl.set_pref('island', on),
                        'Volume, brightness, the next song and short messages open in the middle of the bar for a moment'),
            self.switch('quiet', 'Do not disturb', lambda on: run(AWM, 'quiet', 'on' if on else 'off'),
                        'Only urgent notifications show. The others wait behind the bell')])
        self.controls['quiet'].get_parent().set_visible(dl.is_session())
        self.section('Rings')
        tips = {'flower': 'Eight petals around each tool on the bar', 'circle': 'A circle around each tool on the bar'}
        self.even([self.button('rings-' + key, text, lambda k=key: self.do(lambda: dl.set_pref('bar_rings', k)), tip=tips[key])
                   for key, text in dl.BAR_RINGS.items()], 2)
        self.switches([
            self.switch('claude-meter', 'Claude limits', lambda on: dl.set_pref('claude_meter', on),
                                 'How much of your Claude plan is used. Asks Anthropic every 5 minutes with the login of Claude Code'),
            self.switch('codex-meter', 'OpenAI limits', lambda on: dl.set_pref('codex_meter', on),
                        'Checks Codex usage every 5 minutes with your Hermes login')])
        self.section('AI number on the bar')
        tips = {'auto': 'The fuller one. When its limit is reached, the other one', 'claude': 'Always Claude',
                'openai': 'Always OpenAI'}
        self.even([self.button('ai-ring-' + key, text, lambda k=key: self.do(lambda: dl.set_pref('ai_ring', k)), tip=tips[key])
                   for key, text in dl.AI_RINGS.items()], 3)
        self.section('Eye breaks')
        self.even([self.button(f'eyes-{n}', f'{n} min' if n else 'Off', lambda n=n: self.do(lambda: dl.set_pref('eye_breaks', n)),
                               tip=f'After {n} minutes at the PC, a word to look far away for 20 seconds' if n else 'No eye breaks')
                   for n in EYE_BREAKS], len(EYE_BREAKS))
        self.output_controls('bar')
        self.section('Position', Gtk.Box(hexpand=True),
                     self.switch('ascii-icons', 'ASCII icons', lambda on: dl.set_pref('ascii_icons', on),
                                 'Bar, tray and launcher. Hover to see the original icon.'))
        self.even([self.button('side-' + key, text, lambda k=key: self.set_side(k),
                               tip=f'Put the bar at the {key} of the screen') for key, text in dl.BAR_SIDES.items()], 4)
        self.section('Clock', Gtk.Box(hexpand=True),
                     self.switch('bar-date', 'Date', lambda on: dl.set_pref(
                         'bar_hide', sorted(dl.bar_hidden() - {'date'} if on else dl.bar_hidden() | {'date'})),
                         'Show the date with the clock'))
        self.even([self.button('clock-24', '24 hours · 13:07', lambda: self.clock(False),
                               tip='On the bar, the clock cards, the lock and the sleep screen'),
                   self.button('clock-12', 'AM/PM · 1:07 PM', lambda: self.clock(True),
                               tip='On the bar, the clock cards, the lock and the sleep screen')], 2)

        self.even([self.button(f'clock-size-{n}', text, lambda n=n: self.do(lambda: dl.set_pref('clock_size', n)), tip='Size')
                   for n, text in ((50, 'Small'), (75, 'Medium'), (100, 'Large'))], 3)
        self.even([self.button(f'date-rows-{n}', text, lambda n=n: self.do(lambda: dl.set_pref('date_rows', n)), tip='Date')
                   for n, text in ((1, 'One line'), (2, 'Two lines'))], 2)

    def music(self):
        def choices(name):
            self.even([self.button(name + '-' + key, text, lambda k=key: self.do(lambda: dl.set_pref(name, k)))
                       for key, text in PULSE[name].items()], min(5, len(PULSE[name])))

        self.section(lang.own('Pulse'), Gtk.Box(hexpand=True),
                     self.button('music-words', 'Lyrics window', lambda: self.start(AWMW, 'toggle', 'lyrics')),
                     self.button('music-card', 'Now playing', lambda: self.start(AWMW, 'toggle', 'media')))
        self.body.append(label('The bar reacts to all desktop audio, not the microphone.', 'dim',
                               wrap=True, max_width_chars=48))
        self.body.append(self.switch('pulse_spectrum', 'ASCII spectrum',
                                     lambda on: dl.set_pref('pulse_spectrum', on),
                                     'Use the bar accent for the spectrum. Lyrics and playback stay on when disabled.'))
        choices('pulse_shape')
        choices('pulse_mode')
        self.body.append(self.switch('pulse_reduce', 'Reduce motion', lambda on: dl.set_pref('pulse_reduce', on),
                                     'Skip ripples and lyric fades'))
        self.section('Lyrics')
        choices('pulse_lyrics')
        self.body.append(label('Local uses a matching .lrc file next to the song. '
                               'Online sends artist, title, album and duration to LRCLIB, and artist and title to Deezer. '
                               'If neither has timed lyrics or both are slow, artist and title also go to NetEase, QQ Music and lyrics.ovh.',
                               'dim', wrap=True, max_width_chars=48))
        self.body.append(self.switch('pulse_frames', 'Window titles follow the beat', lambda on: dl.set_pref('pulse_frames', on),
                                     'Title bars of your windows light up with the music'))
        self.section('Bar lyrics style')
        choices('pulse_bar_style')
        self.section('Lyrics window style')
        choices('pulse_style')
        self.section('Lyric timing', Gtk.Box(hexpand=True),
                     self.button('reset-pulse', 'Reset', lambda: self.controls['pulse_offset'].set_value(0), cls='quiet'))
        hint = 'Positive values show lyrics earlier, negative values later.'
        self.slider('pulse_offset', 'Offset', -dl.PULSE_LIMIT, dl.PULSE_LIMIT, 100,
                    lambda v: dl.set_pref('pulse_offset', round(v / 100) * 100), hint)
        self.controls['pulse_offset'].value_label.set_width_chars(11)
        self.body.append(label(hint, 'dim', wrap=True, max_width_chars=48))

    def show_music(self):
        prefs = dl.pulse_prefs()
        for name, choices in PULSE.items():
            for key in choices:
                b = self.controls[name + '-' + key]
                (b.add_css_class if key == prefs[name] else b.remove_css_class)('lit')
        for name in ('pulse_spectrum', 'pulse_reduce', 'pulse_frames'):
            dl.show_switch(self.controls[name], prefs[name])
        for key in PULSE['pulse_mode']:
            self.controls['pulse_mode-' + key].set_sensitive((prefs['pulse_spectrum'] or prefs['pulse_frames']) and not prefs['pulse_reduce'])
        for key in PULSE['pulse_shape']:
            self.controls['pulse_shape-' + key].set_sensitive(prefs['pulse_spectrum'] and not prefs['pulse_reduce'])
        if 'pulse_offset' not in self.waiting:
            self.controls['pulse_offset'].set_value(prefs['pulse_offset'])
            self.caption('pulse_offset')
        for name in ('reset-pulse', 'pulse_offset'):
            self.controls[name].set_sensitive(prefs['pulse_lyrics'] != 'off')

    def clock(self, twelve):
        def change():
            dl.set_pref('clock_12', twelve)
            run(AWM, 'login', 'look')
        self.do(change)

    @staticmethod
    def card_title(name):
        short = {'quick': 'Quick controls', 'ocr': 'Read text', 'pin': 'Pin screenshot', 'radar': 'Window radar',
                 'layouts': 'Places', 'clock': 'Big clock', 'sysmon': 'System'}
        return short.get(name) or wt.WIDGET_TITLES[name].partition(' · ')[0]

    def card_order(self, name):
        return lang.alpha(lang.t(self.card_title(name)))

    def order_cards(self):
        """Order the widget cards by their names in the language now chosen."""
        grid = getattr(self, 'cards_grid', None)
        if grid is None:
            return
        order = sorted(self.cards, key=self.card_order)
        if order == self.cards:
            return
        for name in self.cards:
            grid.remove(self.controls['card-' + name])
        for i, name in enumerate(order):
            grid.attach(self.controls['card-' + name], i % 3, i // 3, 1, 1)
        self.cards = order

    def page_system(self):
        self.section('Language')
        self.even([self.button('lang-' + code, lang.own(name), lambda c=code: self.speak(c)) for code, name in lang.LANGUAGES.items()], 3)
        for code in lang.LANGUAGES:
            self.controls['lang-' + code].get_child().set_attributes(lang.script(code))
        self.mark_language()
        self.body.append(label('Everything AsciiWm says, here and on every card. Your apps keep their own', 'dim', wrap=True,
                               max_width_chars=48))
        self.section('Keyboard', label('lit = in use', 'dim'))
        self.typing = keyboard_list.List(self.do, lambda: self.touch(.2), dl.is_session())
        self.body.append(self.typing)
        self.section('Health', Gtk.Box(hexpand=True),
                     self.button('check', 'Check now', self.check, cls='quiet', tip='Run every check again'))
        self.health = label('', wrap=True, max_width_chars=48)
        self.body.append(self.health)
        self.about = label('', 'dim', wrap=True, max_width_chars=48)
        self.body.append(self.about)
        self.section('Start-up')
        box = self.switch('reopen', 'Bring my widgets back after a restart', lambda on: dl.set_pref('reopen', on),
                          dl.keys('Open widgets and the Alt+1 to Alt+4 places return with AsciiWm'))
        self.body.append(box)
        self.section('Settings backup')
        self.saved = label('', 'dim')
        self.body.append(self.saved)
        self.even([self.button('backup', 'Back up now', self.backup, 'save', tip='Keeps the last ten'),
                   self.button('restore', 'Restore last', self.restore, 'history',
                               tip='Puts the last backup back. Your current settings are kept as a new backup.')], 2)
        self.section('Tools')
        self.even([self.button('updates', 'Updates', lambda: self.start(AWMW, 'open', 'updates'), 'update'),
                   self.button('procs', 'Processes', lambda: self.start(AWMW, 'open', 'procs'), 'memory'),
                   self.button('layouts', 'Places', lambda: self.start(AWMW, 'open', 'layouts'), 'bookmark')], 3)
        self.even([self.button('reload', 'Reload config', lambda: self.start(ASCIIWM, 'msg', 'action', 'reload-config'),
                               'refresh', tip='Read config.toml again'),
                   self.button('captures', 'Screenshots', lambda: self.start(AWM, 'captures'), 'image',
                               tip='Your recent captures')], 2)

    def do(self, action):
        """Run one change off the main loop, in order, then show the result."""
        self.busy += 1

        def done(_):
            GLib.idle_add(self.finished)
        self.jobs.submit(action).add_done_callback(done)

    def finished(self):
        self.busy -= 1
        self.wake.set()
        return False

    def open_repository(self):
        subprocess.Popen([ROOT / 'launch', 'alt+b', REPOSITORY], env=dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK),
                         start_new_session=True)
        self.quit()

    def start(self, *cmd):
        """Actions that may wait for a window: never hold up a setting."""
        def work():
            run(*cmd)
            self.wake.set()
        threading.Thread(target=work, daemon=True).start()

    def settle(self, name):
        _, job = self.waiting.pop(name)
        self.do(job)
        return False

    def speak(self, code):
        """The panel changes at once. The other windows see the choice as soon as it is on record."""
        self.do(lambda: dl.set_pref('language', code))
        self.use_language(code)

    def use_language(self, code):
        self.syncing = True
        lang.use(code)
        self.syncing = False
        self.order_cards()
        self.mark_language()
        self.touch(.2)

    def mark_language(self):
        for code in lang.LANGUAGES:
            b = self.controls['lang-' + code]
            (b.add_css_class if code == lang.now else b.remove_css_class)('lit')
        child = self.controls['language'].get_child()
        (child.get_last_child() if isinstance(child, Gtk.Box) else child).set_text(lang.own(lang.SHORT[lang.now]))

    def output_controls(self, page):
        row = Gtk.Box(spacing=6, visible=False)
        row.append(self.button('output-' + page, 'Shared', self.next_output, cls='quiet'))
        if page == 'look':
            row.append(self.button('output-motion', 'Live', self.next_motion, cls='quiet'))
            row.append(self.button('output-reset', 'Reset', lambda: self.output_command('reset'), cls='quiet'))
        self.body.append(row)

    def next_output(self):
        choices = [None, *self.outputs]
        self.output = choices[(choices.index(self.output) + 1) % len(choices)]
        self.show_output()

    def output_command(self, *args):
        target = self.output
        if target:
            self.do(lambda: run(AWM, 'bg', '--output', target, *args))

    def next_motion(self):
        current = dl.monitor_profiles().get(self.output, {}).get('motion', 'live')
        self.output_command('motion', dl.MOTIONS[(dl.MOTIONS.index(current) + 1) % len(dl.MOTIONS)])

    def set_side(self, side):
        if self.output:
            self.output_command('side', side)
        else:
            self.do(lambda: dl.set_pref('bar_side', side))

    def show_output(self, st=None):
        profiles = dl.monitor_profiles()
        if st is not None and st.get('outputs'):
            outputs = [o for o in st['outputs'] if dl.connector(o.get('name'))]
            names = [o['name'] for o in outputs]
            if names != self.outputs:
                if self.output not in names and names:
                    self.output = next((o['name'] for o in outputs if o.get('active')), names[0])
                self.outputs = names
        visible = len(self.outputs) > 1 or any(o in profiles for o in self.outputs)
        if not visible:
            self.output = None
        for page in ('look', 'bar'):
            button = self.controls['output-' + page]
            button.get_parent().set_visible(visible)
            button.get_child().set_text(self.output or lang.own('Shared'))
        profile = profiles.get(self.output, {})
        motion = self.controls['output-motion']
        animate = dl.background_animation()
        if self.syncing:
            dl.show_switch(self.controls['animate-background'], animate)
            dl.show_switch(self.controls['battery-saver'], bool(dl.battery_saver()))
        motion.set_sensitive(bool(self.output) and animate)
        motion.get_child().set_text(lang.own(dl.scene_motion(profile, animate).capitalize()))
        self.controls['output-reset'].set_sensitive(bool(profile))
        self.mark(profile.get('scene', self.shared_background))
        side = dl.bar_side(self.output)
        for key in dl.BAR_SIDES:
            button = self.controls['side-' + key]
            (button.add_css_class if key == side else button.remove_css_class)('lit')

    def background(self, name):
        self.mark(name)
        if self.output:
            self.output_command('set', name)
        else:
            self.do(lambda: run(AWM, 'bg', 'set', name))

    def set_glass(self, on):
        kept = dl.prefs().get('see_through')
        dl.see_through(0 if not on else kept if isinstance(kept, int) and 0 < kept <= 70 else dl.SEE_THROUGH)

    def pointer_group(self, live=None, new=None):
        new = self.gallery[0] if new is None else new
        live = self.gallery[1] if live is None else live
        if (new, live) not in self.pointer_grids:
            new, live = next((pair for pair in self.pointer_grids if pair[0] == new),
                             next(iter(self.pointer_grids), (False, False)))
        self.gallery = new, live
        for grid in self.pointer_grids.values():
            if grid is not self.pointer_grids.get(self.gallery):
                grid.set_visible(False)
        if self.gallery in self.pointer_grids:
            self.pointer_grids[self.gallery].set_visible(True)
        for key, on, enabled in (('mouse-classic', not new, any(not g[0] for g in self.pointer_grids)),
                                 ('mouse-new', new, any(g[0] for g in self.pointer_grids)),
                                 ('mouse-still', not live, (new, False) in self.pointer_grids),
                                 ('mouse-live', live, (new, True) in self.pointer_grids)):
            b = self.controls[key]
            b.set_sensitive(enabled)
            (b.add_css_class if on else b.remove_css_class)('lit')
        self.touch(.2)

    def play_pointers(self, *_):
        if self.reel_timer is None:
            self.reel_timer = GLib.timeout_add(60, self.advance_pointers)

    def stop_pointers(self, *_):
        if self.reel_timer is not None:
            GLib.source_remove(self.reel_timer)
            self.reel_timer = None

    def advance_pointers(self):
        now = GLib.get_monotonic_time() // 1000
        for pic, (delay, images) in self.reels.items():
            if not pic.get_mapped():
                continue
            image = images[(now // delay) % len(images)]
            if pic.shown is not image:
                pic.show_picture(image)
        return True

    def set_pointer(self, theme=None, size=None):
        """The compositor swaps the pointer as soon as the change is written."""
        change = {('cursor', 'theme'): theme} if theme else {('cursor', 'size'): size}
        self.mark_pointer(theme or self.pointer[0], size or self.pointer[1])
        self.do(lambda: pointer_cycle.set_pointer(change))

    def reset(self, group):
        mine = {name: spec for name, spec in TUNES.items() if spec[0] == group}
        self.syncing = True
        for name, spec in mine.items():
            self.controls[name].set_value(spec[3])
        self.syncing = False
        for name in mine:
            if name in self.waiting:
                GLib.source_remove(self.waiting.pop(name)[0])
        self.do(lambda: dl.tune({spec[1:3]: spec[3] for spec in mine.values()}))

    @staticmethod
    def canvas_pid():
        try:
            return dl._peer_pid(Path(SOCK))
        except OSError:
            return None

    def awake(self):
        self.do(lambda: dd.keep_awake(not dd.awake_pid(), self.canvas_pid()))

    def awake_lid(self, on):
        dd.set_awake_lid(on, self.canvas_pid())

    def night_step(self, key, minutes):
        self.do(lambda: dl.set_night(**{key: (dl.night()[key] + minutes) % 1440}))

    def show_night(self):
        now = dl.night()
        dl.show_switch(self.controls['night'], now['on'])
        if 'night-warmth' not in self.waiting:
            self.controls['night-warmth'].set_value((6000 - now['kelvin']) / 40)
            self.caption('night-warmth')
        (self.controls['night-always'].add_css_class if now['always'] else self.controls['night-always'].remove_css_class)('lit')
        for key, text in self.night_times.items():
            text.set_text(dl.clock_text(time.struct_time((2026, 1, 1, *divmod(now[key], 60), 0, 3, 1, 0))))
            for name in ('less', 'more'):
                self.controls[f'night-{key}-{name}'].set_sensitive(not now['always'])

    def fan_rows(self):
        self.fans = fan_control.fans(fan_control.load('held'))
        self.section('Fans')
        head = self.body.get_last_child()
        self.fan_note = label(fan_control.note(), 'dim', hexpand=True, xalign=1, wrap=True)
        head.append(self.fan_note)
        head.set_visible(bool(self.fans))
        for fan in self.fans:
            name = 'fan-' + fan.key
            row = self.slider(name, fan.name, fan.floor, 100, 1,
                              lambda v, key=fan.key: fan_control.choose(key, v), fan_control.TIP)
            scale = self.controls[name]
            scale.set_round_digits(0)
            before, self.syncing = self.syncing, True
            scale.set_value(50)
            self.syncing = before
            scale.value_label.set_width_chars(16)
            row.append(self.button('auto-' + fan.key, 'Auto', lambda f=fan: self.fan_auto(f), cls='quiet',
                                   tip='The computer sets this fan'))
        if self.fans:
            fan_control.recover()

    def fan_auto(self, fan):
        waiting = self.waiting.pop('fan-' + fan.key, None)
        if waiting:
            GLib.source_remove(waiting[0])
        self.do(lambda: fan_control.choose(fan.key))

    def show_fans(self):
        if not self.fans:
            return
        want = fan_control.wanted()
        for fan in self.fans:
            name = 'fan-' + fan.key
            if fan.key in want and name not in self.waiting:
                self.controls[name].set_value(want[fan.key])
            b = self.controls['auto-' + fan.key]
            manual = fan.key in want or name in self.waiting
            (b.remove_css_class if manual else b.add_css_class)('lit')
            self.caption(name)
        self.fan_note.set_text(fan_control.note())

    def caption_fan(self, name):
        fan = next(f for f in self.fans if name == 'fan-' + f.key)
        rpm = fan.rpm()
        manual = not self.syncing or name in self.waiting or fan.key in fan_control.wanted()
        speed = f'{self.controls[name].get_value():.0f}%' if manual else lang.t('Auto')
        self.controls[name].value_label.set_text(lang.own(speed if rpm is None else f'{speed}  ·  {rpm} rpm'))

    def show_keyboard_light(self):
        light = dd.keyboard_light()
        self.keys_row.set_visible(light is not None)
        self.keys_note.set_visible(light is None and dd.has_lid())
        if light and 'keyboard-light' not in self.waiting:
            self.controls['keyboard-light'].set_value(light[0])
            self.caption('keyboard-light')
        return light is not None or dd.has_lid()

    def cpu_power_row(self):
        self.cpu_limit = None
        self.cap_row = self.slider('cpu-limit', 'CPU power', 20, 100, 1, None,
                                   'Sustained CPU power limit. Reset restores the original wattage.')
        scale = self.controls['cpu-limit']
        scale.set_round_digits(0)
        scale.value_label.set_width_chars(16)
        self.cap_row.append(self.button('cpu-apply', 'Apply', self.apply_cpu_power))
        self.cap_row.append(self.button('cpu-reset', 'Reset', lambda: self.apply_cpu_power(True), cls='quiet'))
        self.cap_row.set_visible(False)
        self.cap_error = label('CPU limit not applied. Check permissions or try again.', 'dim')
        self.cap_error.set_visible(False)
        self.body.append(self.cap_error)

    def show_cpu_power(self, force=False):
        limit = dd.cpu_power()
        self.cap_row.set_visible(limit is not None)
        self.power_head.set_visible(bool(self.power) or limit is not None or self.gpu_row.get_visible())
        if limit == self.cpu_limit and not force:
            return
        self.cpu_limit = limit
        self.cap_error.set_visible(False)
        if limit:
            actual, ceiling, _ = limit
            scale = self.controls['cpu-limit']
            scale.set_range(dd.cpu_floor(ceiling), 100)
            scale.set_value(round(100 * actual / ceiling))
            self.caption('cpu-limit')

    def preview_cpu_power(self, percent):
        if not self.cpu_limit:
            return
        actual, ceiling, _ = self.cpu_limit
        target = dd.cpu_target(ceiling, percent)
        if percent == round(100 * actual / ceiling):
            target = actual
        scale = self.controls['cpu-limit']
        watts = f'{target / 1_000_000:.2f}'.rstrip('0').rstrip('.')
        scale.value_label.set_text(f'{percent}%  ·  {watts} W')
        self.controls['cpu-apply'].set_sensitive(target != actual)
        self.controls['cpu-reset'].set_sensitive(actual != ceiling or target != actual)
        self.cap_error.set_visible(False)
        self.touch(.2)

    def apply_cpu_power(self, reset=False):
        expected = self.cpu_limit
        percent = 100 if reset else round(self.controls['cpu-limit'].get_value())
        self.cap_row.set_sensitive(False)

        def done(ok):
            self.cap_row.set_sensitive(True)
            self.show_cpu_power(force=True)
            self.cap_error.set_visible(not ok)
            self.touch(.3)

        def change():
            GLib.idle_add(done, dd.set_cpu_power(percent, expected))
        self.do(change)

    def set_power(self, name):
        def change():
            dd.set_power(name)
            self.power = dd.power_profiles()
        self.do(change)

    def check(self):
        self.controls['check'].set_sensitive(False)
        self.health.set_text('Checking…')

        def work():
            try:
                p = subprocess.run([AWM, 'doctor'], env=dict(CHILD_ENV, ASCIIWM_SOCKET=SOCK), timeout=40, text=True,
                                   stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
                out, ok = p.stdout, p.returncode == 0
            except (OSError, subprocess.SubprocessError):
                out, ok = '', False
            GLib.idle_add(self.checked, re.sub(r'\x1b\[[\d;]*m', '', out), ok)
        threading.Thread(target=work, daemon=True).start()

    def checked(self, out, ok):
        self.controls['check'].set_sensitive(True)
        bad = [' '.join(m[1].split()) for m in re.finditer(r'(?m)^\[ *(?:fail|FAIL|bad|BAD|x|✗)[^\]]*\] *(.+)$', out)]
        total = re.search(r'(\d+)/(\d+) checks passed', out)
        if not total:
            text = ('AsciiWm is running and its settings are valid' if ok else
                    'Needs a look: ' + (out.strip()[-160:] or 'the check did not run'))
        elif total[1] == total[2]:
            text = f'All {total[2]} checks passed'
        else:
            text = f'{total[1]} of {total[2]} checks passed\n' + '\n'.join('Needs a look: ' + b[:70] for b in bad)
        self.health.set_text(text)
        return False

    def backup(self):
        self.do(dl.backup_config)

    def restore(self):
        def work():
            last = dl.backups()
            if last:
                text = last[0].read_text()
                dl.backup_config()
                keep = dl.awm_state() / 'restore.toml'
                keep.write_text(text)
                try:
                    dl.restore_config(keep)
                finally:
                    keep.unlink(missing_ok=True)
        self.do(work)

    def mute(self):
        def flip():
            now = dd.audio(dd.SINK)
            return bool(now) and dd.change('speaker', not now[1])
        self.do(flip)

    def quit(self):
        self.loop.quit()
        return True

    def caption(self, name):
        value = self.controls[name].get_value()
        if name.startswith('fan-'):
            self.caption_fan(name)
            return
        if name == 'cpu-limit':
            self.preview_cpu_power(round(value))
            return
        if name == 'pulse_offset':
            offset = int(value) if self.syncing else round(value / 100) * 100
            self.controls[name].value_label.set_text(f'{offset:+d} ms' if offset else '0 ms')
            return
        if name == 'brightness':
            self.controls[name].value_label.set_text(dd.screen_text(round(value)))
            return
        self.controls[name].value_label.set_text(f'{value:.0f}%' if name not in TUNES else f'{value:.0f} px' if isinstance(TUNES[name][3], int) else f'{value:.2f}')

    def sheet(self):
        plain = css(self.colors, self.accent)
        if not self.fancy:
            return plain
        return (plain + (ascii_css(self.accent) if self.skin else chars.PANEL) +
                skin.tooltip_css(self.accent, self.colors['text'], self.colors['bg']))

    def restyle(self):
        tint.css(self.style, self.sheet)
        if self.skin:
            c = self.colors
            self.skin.colours(self.accent, c['text'], c['dim'], c['line'], c['bg'], c['raised'])
            self.touch()

    def mark(self, name):
        """Light up the chosen background and take its colour."""
        for key, b in self.controls.items():
            if key.startswith('bg-'):
                (b.add_css_class if key == 'bg-' + name else b.remove_css_class)('lit')
        self.scene.set_text(lang.own(name))
        accent = dl.BACKDROPS.get(name, (None, dl.STILL_ACCENT))[1]
        if accent != self.accent:
            self.accent = accent
            self.restyle()

    def mark_pointer(self, theme, size):
        if (theme, size) == self.pointer:
            return
        style = pointers.STYLES.get(theme.removeprefix(pointers.PREFIX)) if theme.startswith(pointers.PREFIX) else None
        self.pointer_name.set_text(style[0] if style else '')
        if self.pointer is None or (theme != self.pointer[0] and not self.controls['auto-pointer'].get_active()):
            self.pointer_group(live=theme in self.live_names, new=theme in self.new_names)
        self.pointer = theme, size
        nearest = min(SIZES, key=lambda n: abs(n - size))
        for key, b in self.controls.items():
            if key.startswith('ptr-'):
                on = key in ('ptr-' + theme, f'ptr-size-{nearest}')
                (b.add_css_class if on else b.remove_css_class)('lit')
        for shape, pic in self.trial.items():
            pic.show_picture(picture(pointers.find('default' if theme == 'none' else theme, shape, ROOT), 32))

    def read_config(self):
        try:
            self.stamp = CONFIG.stat().st_mtime_ns
            text = CONFIG.read_text()
            data = tomllib.loads(text)
        except (OSError, ValueError):
            self.stamp = 0
            return
        for name, (_, table, key, shipped, *_) in TUNES.items():
            value = data.get(table, {}).get(key, shipped)
            if name not in self.waiting and isinstance(value, (int, float)):
                self.controls[name].set_value(value)
                self.caption(name)
        frame = data.get('decorations', {})
        through = round(100 - 100*float(frame.get('opacity', 1)))
        dl.show_switch(self.controls['glass'], through > 0)
        dl.show_switch(self.controls['blur'], bool(frame.get('blur', False)))
        self.controls['blur'].set_sensitive(through > 0)
        if 'see-through' not in self.waiting:
            self.controls['see-through'].set_value(through)
            self.caption('see-through')
        waits = '\n#next app_background' in text
        drawn = frame.get('app_background') == 'ascii'
        dl.show_switch(self.controls['apps-ascii'], drawn)
        self.controls['apps-ascii'].set_sensitive(not waits)
        self.controls['apps-ascii'].get_parent().set_tooltip_text(
            'Starts working when the canvas is next opened' if waits else
            'Characters on the plain background of every app, never on its text or pictures')
        self.controls['apps-strength'].set_sensitive(drawn)
        waits = '\n#next title_bar_glow' in text
        dl.show_switch(self.controls['titles'], frame.get('title_bar_glow', 'none') != 'none')
        self.controls['titles'].set_sensitive(not waits and frame.get('title_bar_style') == 'ascii')
        self.controls['pulse_frames'].set_sensitive(frame.get('title_bar_style') == 'ascii' and not dl.pulse_prefs()['pulse_reduce'])
        self.controls['titles'].get_parent().set_tooltip_text(
            'Starts working when the canvas is next opened' if waits else TITLES)
        if 'apps-strength' not in self.waiting:
            self.controls['apps-strength'].set_value(100*float(frame.get('app_background_strength', .35)))
            self.caption('apps-strength')
        dl.show_switch(self.controls['hover'], bool(data.get('focus_follows_mouse', False)))
        edge = data.get('navigation', {}).get('edge_pan', {})
        dl.show_switch(self.controls['edge'], bool(edge.get('cursor_pan', False)))
        mouse = data.get('cursor', {})
        self.mark_pointer(str(mouse.get('theme') or 'none'), int(mouse.get('size') or 24))
        back = data.get('background', {})
        self.shared_background = Path(back['path']).stem if back.get('path') else back.get('type', 'default')

    def show(self, st, audio, light):
        if self.busy:
            return False
        if lang.chosen() != lang.now:
            self.use_language(lang.chosen())
        self.syncing = True
        try:
            if self.skin and dl.cards_ascii() != self.fancy:
                self.fancy = not self.fancy
                self.dress()
            stamp = CONFIG.stat().st_mtime_ns if CONFIG.exists() else 0
            if stamp != self.stamp:
                self.read_config()
            self.show_rotation()
            layers = st.get('layers', [])
            pinned = [w.get('app_id') or '' for w in st.get('pinned', [])]
            for name in ('bar', 'dock', 'hud'):
                dl.show_switch(self.controls[name], any(n.endswith('-' + name) for n in layers) or
                                               any(n.endswith('.' + name) for n in pinned))
            for name in dl.SCRATCHPADS:
                status = dl.scratch_status(name, st)
                b = self.controls['pad-' + name]
                (b.add_css_class if status == 'open' else b.remove_css_class)('lit')
                b.set_tooltip_text({'open': 'In view · click to hide', 'hidden': 'Running, hidden · click to show',
                                    'closed': 'Click to open'}[status])
            for name in self.cards:
                b = self.controls['card-' + name]
                (b.add_css_class if wt.is_open(name, st) else b.remove_css_class)('lit')
            b = self.controls['awake']
            (b.add_css_class if dd.awake_pid() else b.remove_css_class)('lit')
            dl.show_switch(self.controls['awake-lid'], dd.awake_lid())
            after = dl.sleep_after()
            for n in SLEEPS:
                b = self.controls[f'sleep-{n}']
                (b.add_css_class if n == after else b.remove_css_class)('lit')
            for name, choices, chosen in (('pc-sleep', PC_SLEEPS, dl.suspend_after()), ('battery', BATTERY_WARNS, dl.battery_warn())):
                for n in choices:
                    b = self.controls[f'{name}-{n}']
                    (b.add_css_class if n == chosen else b.remove_css_class)('lit')
            dl.show_switch(self.controls['sleep-lock'], dl.prefs().get('sleep_lock') is True)
            self.place(st)
            self.show_output(st)
            self.typing.show(self.keyboard, st)
            for key, on in (('clock-12', dl.clock_12()), ('clock-24', not dl.clock_12())):
                (self.controls[key].add_css_class if on else self.controls[key].remove_css_class)('lit')
            for key, on in (*((f'clock-size-{n}', n == round(dl.clock_size() * 100)) for n in (50, 75, 100)),
                            *((f'date-rows-{n}', n == dl.date_rows()) for n in (1, 2))):
                (self.controls[key].add_css_class if on else self.controls[key].remove_css_class)('lit')
            hidden = dl.bar_hidden()
            self.board.show(dl.bar_layout(), hidden, dl.bar_side(self.output) in ('left', 'right'),
                            () if self.fullscreen else ('fullscreen',))
            dl.show_switch(self.controls['bar-date'], 'date' not in hidden)
            dl.show_switch(self.controls['bar-ascii'], dl.bar_ascii())
            dl.show_switch(self.controls['codex-meter'], dl.codex_meter())
            dl.show_switch(self.controls['island'], dl.island())
            for key in dl.BAR_RINGS:
                b = self.controls['rings-' + key]
                (b.add_css_class if key == dl.bar_rings() else b.remove_css_class)('lit')
            for key in dl.AI_RINGS:
                b = self.controls['ai-ring-' + key]
                (b.add_css_class if key == dl.ai_ring() else b.remove_css_class)('lit')
            dl.show_switch(self.controls['quiet'], dl.quiet())
            dl.show_switch(self.controls['claude-meter'], dl.claude_meter())
            for n in EYE_BREAKS:
                b = self.controls[f'eyes-{n}']
                (b.add_css_class if n == dl.eye_breaks() else b.remove_css_class)('lit')
            self.show_night()
            dl.show_switch(self.controls['ascii-icons'], dl.prefs().get('ascii_icons', True) is not False)
            dl.show_switch(self.controls['file-icons'], file_icons.enabled())
            self.show_music()
            dl.show_switch(self.controls['cards-ascii'], dl.cards_ascii())
            dl.show_switch(self.controls['menu-ascii'], dl.menu_ascii())
            dl.show_switch(self.controls['reopen'], dl.prefs().get('reopen', True) is not False)
            last = dl.backups()
            self.controls['restore'].set_sensitive(bool(last))
            self.saved.set_text('Last backup ' + lang.strftime('%d %b %H:%M', time.localtime(last[0].stat().st_mtime))
                                if last else 'No backup yet')
            apps = [w for w in st.get('windows', []) if dl.is_app(w)]
            self.about.set_text(f'{len(apps)} app windows · zoom {dl.zoom(st)*100:.0f}% · running {self.uptime()}')
            self.show_cpu_power()
            self.show_fans()
            dl.show_switch(self.controls['gpu-awake'], gpu_wake.enabled())
            self.gpu_note.set_text(gpu_wake.message())
            self.power_row.set_visible(bool(self.power))
            for key in POWER:
                b = self.controls['power-' + key]
                b.set_sensitive(bool(self.power) and key in self.power[1])
                (b.add_css_class if self.power and self.power[0] == key else b.remove_css_class)('lit')
            self.volume_row.set_visible(bool(audio))
            self.light_row.set_visible(light is not None)
            self.sound_head.set_visible(any((audio, light is not None, self.show_keyboard_light())))
            if audio and 'volume' not in self.waiting:
                self.controls['volume'].set_value(min(100, audio[0]))
                self.caption('volume')
                if audio[1]:
                    self.controls['mute'].get_child().set_text('muted')
            if light is not None and 'brightness' not in self.waiting:
                self.controls['brightness'].set_value(light)
                self.caption('brightness')
        finally:
            self.syncing = False
            if self.skin and self.fancy:
                self.skin.refresh()
        return False

    def uptime(self):
        try:
            start = Path(f'/proc/{dl._peer_pid(Path(SOCK))}').stat().st_mtime
        except OSError:
            return 'for an unknown time'
        minutes = int(time.time() - start) // 60
        return f'{minutes // 1440} d {minutes // 60 % 24} h' if minutes >= 1440 else f'{minutes // 60} h {minutes % 60} min'

    def poll(self):
        while True:
            self.wake.clear()
            if self.polls % 6 == 0:
                self.power = dd.power_profiles()
            self.polls += 1
            self.keyboard = keyboards.read()
            GLib.idle_add(self.show, dl.state() or {}, dd.audio(dd.SINK), dd.screen_level())
            self.wake.wait(1.5)

    def thumbnails(self):
        for name, (pic, high) in self.arrows.items():
            path = pointers.find('default' if name == 'none' else name, 'default', ROOT)
            if name in self.live_names and path:
                frames = pointers.read(path, high * self.pixels)
                if len(frames) > 1 and frames[0][4] > 0:
                    images = [pointer_texture(frame) for frame in frames]
                    GLib.idle_add(self.reels.__setitem__, pic, (frames[0][4], images))
                    continue
            GLib.idle_add(pic.show_picture, picture(path, high * self.pixels))
        for path, pic in self.pictures.items():
            w, h = (n * self.pixels for n in THUMB)
            try:
                buf = GdkPixbuf.Pixbuf.new_from_file(str(path))
                k = max(w / buf.get_width(), h / buf.get_height())
                buf = buf.scale_simple(max(w, round(buf.get_width()*k)), max(h, round(buf.get_height()*k)),
                                       GdkPixbuf.InterpType.BILINEAR)
                buf = buf.new_subpixbuf((buf.get_width()-w)//2, (buf.get_height()-h)//2, w, h)
            except GLib.Error:
                continue
            texture = Gdk.MemoryTexture.new(buf.get_width(), buf.get_height(), Gdk.MemoryFormat.R8G8B8,
                                            buf.read_pixel_bytes(), buf.get_rowstride())
            GLib.idle_add(lambda p=pic, t=texture: p.set_paintable(t) and False)

    def run(self):
        try:
            from gi.repository import GLibUnix
            watch = GLibUnix.signal_add
        except (ImportError, AttributeError):
            watch = GLib.unix_signal_add
        watch(GLib.PRIORITY_HIGH, signal.SIGTERM, self.quit)
        self.win.present()
        self.pixels = self.win.get_scale_factor()
        for work in (self.poll, self.thumbnails):
            threading.Thread(target=work, daemon=True).start()
        self.loop.run()
        self.win.set_visible(False)
        self.win.get_display().flush()
        for _, job in self.waiting.values():
            self.jobs.submit(job)
        self.jobs.shutdown(wait=True)


if __name__ == '__main__':
    dl.write_pid('settings', os.getpid())
    try:
        Settings().run()
    finally:
        if dl.read_pid('settings') == os.getpid():
            dl.clear_pid('settings')
