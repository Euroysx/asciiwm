#!/usr/bin/python3
"""Drift settings: backgrounds, motion, sound, what is on screen, scratchpads.

Everything applies at once and shows its real state. Values are written to the
live config.toml after the compositor has checked them, and render_config keeps
them across a re-install. Esc, × or the bar's gear closes the panel.
"""
from concurrent.futures import ThreadPoolExecutor
import fcntl
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading
import tomllib

LIB = '/usr/lib/libgtk4-layer-shell.so'
if Path(LIB).is_file() and 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', ''):
    _env = dict(os.environ)
    _env['LD_PRELOAD'] = LIB + (':' + _env['LD_PRELOAD'] if _env.get('LD_PRELOAD') else '')
    os.execve(sys.executable, [sys.executable] + sys.argv, _env)
_rest = ':'.join(p for p in os.environ.pop('LD_PRELOAD', '').split(':') if p and p != LIB)
if _rest:
    os.environ['LD_PRELOAD'] = _rest

WL = Path(os.environ['WAYLAND_DISPLAY']).name
lock = (Path(os.environ['XDG_RUNTIME_DIR']) / f'drift-settings-{WL}.pid').open('a+')
try:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except BlockingIOError:
    sys.exit(0)
lock.truncate(0)
lock.write(str(os.getpid()))
lock.flush()

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT), str(Path(__file__).resolve().parent)]

CHILD_ENV = dict(os.environ)  # apps started from here do not inherit the lines below
os.environ.setdefault('GTK_A11Y', 'none')
os.environ.setdefault('GSK_RENDERER', 'cairo')

import gi  # noqa: E402
gi.require_version('Gtk4LayerShell', '1.0')
from gi.repository import Gtk4LayerShell as LS  # noqa: E402
gi.require_version('Gtk', '4.0')
gi.require_version('GdkPixbuf', '2.0')
from gi.repository import Gtk, Gdk, GdkPixbuf, GLib  # noqa: E402

import driftlib as dl  # noqa: E402
import desktop_data as dd  # noqa: E402

DRIFT, DRIFTW, DRIFTWM = (str(ROOT / n) for n in ('drift', 'driftw', 'driftwm'))
CONFIG = ROOT / 'config.toml'
SOCK = str(Path(os.environ['XDG_RUNTIME_DIR']) / 'driftwm' / f'ipc-{WL}.sock')
TOP, WIDTH, THUMB = 58, 396, (80, 48)  # TOP clears the status bar, so its gear can close this again

# control -> (table, key, shipped value, lowest, highest, step, caption, hint)
MOTION = {
    'flight': ('navigation', 'camera_speed', 0.42, 0.10, 0.90, 0.01, 'Flight', 'How fast the view flies to a window'),
    'effects': ('effects', 'animation_speed', 0.60, 0.10, 1.00, 0.01, 'Effects', 'How fast windows open, close and fade'),
    'zoom': ('zoom', 'step', 1.3, 1.05, 2.00, 0.05, 'Zoom step', 'How far one zoom step goes'),
}


def css(p, accent):
    return f"""
window {{ background: transparent; }}
.panel {{ background: alpha({p['bg']}, .96); border: 1px solid alpha({p['line']}, .8); border-radius: 21px; }}
.body {{ padding: 12px 16px 16px; }}
.panel label {{ color: {p['text']}; font-family: 'Google Sans Flex','Inter','Noto Sans',sans-serif; font-size: 12px; }}
.panel .title {{ font-size: 17px; font-weight: 700; }}
.panel .section {{ font-size: 12px; font-weight: 700; color: {accent}; }}
.panel .dim {{ color: {p['dim']}; }}
.panel .value {{ color: {p['dim']}; font-feature-settings: 'tnum'; }}
.panel .glyph {{ font-family: 'Material Symbols Rounded'; font-size: 18px; }}
.panel button {{ background: alpha({p['raised']}, .75); border: 0; box-shadow: none; outline: none;
                border-radius: 12px; min-height: 32px; min-width: 0; padding: 0 8px;
                transition: background 140ms ease; }}
.panel button:hover {{ background: alpha({p['text']}, .14); }}
.panel button:active {{ background: alpha({p['text']}, .22); }}
.panel button:focus-visible, .panel switch:focus-visible {{ outline: 2px solid {accent}; outline-offset: 1px; }}
.panel button.quiet {{ background: transparent; min-height: 26px; }}
.panel button.mute {{ padding: 0; }}
.panel button.mute label {{ color: {p['dim']}; }}
.panel button.quiet:hover {{ background: alpha({p['text']}, .10); }}
.panel button.lit {{ background: alpha({accent}, .24); }}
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


def run(*cmd):
    try:
        return subprocess.run([str(c) for c in cmd], env=dict(CHILD_ENV, DRIFTWM_SOCKET=SOCK), timeout=30,
                              stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL).returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def label(text='', cls='', **kw):
    return Gtk.Label(label=text, xalign=kw.pop('xalign', 0), css_classes=cls.split(), **kw)


class Settings:
    def __init__(self):
        GLib.set_prgname('drift-settings')
        Gtk.init()
        if not LS.is_supported():
            sys.exit('Drift settings needs gtk4-layer-shell')
        self.loop = GLib.MainLoop()
        self.jobs = ThreadPoolExecutor(1)  # config writers take turns, never overlap
        self.busy = 0                      # while a change is on its way, do not redraw the old value
        self.waiting = {}                  # slider name -> (timer, change) not applied yet
        self.controls = {}
        self.syncing = False
        self.wake = threading.Event()
        self.accent, self.colors = dl.STILL_ACCENT, dl.shell_palette()

        win = self.win = Gtk.Window(title='Drift Settings', decorated=False, resizable=False)
        self.symbols = 'Material Symbols Rounded' in {
            f.get_name() for f in win.get_pango_context().list_families()}
        LS.init_for_window(win)
        LS.set_namespace(win, 'drift-settings')
        LS.set_layer(win, LS.Layer.OVERLAY)
        LS.set_exclusive_zone(win, -1)
        for edge, margin in ((LS.Edge.TOP, TOP), (LS.Edge.RIGHT, 12)):
            LS.set_anchor(win, edge, True)
            LS.set_margin(win, edge, margin)
        LS.set_keyboard_mode(win, LS.KeyboardMode.ON_DEMAND)
        win.connect('close-request', lambda *_: self.quit())
        self.style = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_display(win.get_display(), self.style,
                                                  Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
        keys = Gtk.EventControllerKey()
        keys.connect('key-pressed', lambda _c, val, *_: val == Gdk.KEY_Escape and self.quit())
        win.add_controller(keys)

        self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7, css_classes=['body'])
        height = dl.viewport(dl.state() or {})[1]
        scroll = Gtk.ScrolledWindow(child=self.body, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                    propagate_natural_height=True, min_content_width=WIDTH,
                                    max_content_height=max(240, int(height - TOP - 14)), css_classes=['panel'])
        scroll.set_overflow(Gtk.Overflow.HIDDEN)
        win.set_child(scroll)
        self.build()
        self.read_config()
        self.restyle()

    # ------------------------------------------------------------ layout
    def section(self, text, *extra):
        row = Gtk.Box(spacing=6, margin_top=5)
        row.append(label(text, 'section'))
        for child in extra:
            row.append(child)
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
        return b

    def even(self, widgets, columns):
        grid = Gtk.Grid(column_spacing=6, row_spacing=6, column_homogeneous=True)
        for i, w in enumerate(widgets):
            w.set_hexpand(True)
            grid.attach(w, i % columns, i // columns, 1, 1)
        self.body.append(grid)

    def slider(self, name, caption, low, high, step, change, tip, side=None):
        """`change(value)` runs shortly after the last movement."""
        row = Gtk.Box(spacing=6, tooltip_text=tip)
        row.append(label(caption, width_chars=10))
        scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, low, high, step)
        scale.set_draw_value(False)
        scale.set_hexpand(True)
        for c in list(scale.observe_controllers()):
            if isinstance(c, Gtk.EventControllerScroll):
                scale.remove_controller(c)  # scrolling the panel must not change a value
        row.append(scale)
        value = side or label('', 'value', xalign=1, width_chars=5)
        row.append(value)
        self.body.append(row)
        self.controls[name] = scale

        def moved(_):
            self.caption(name)
            if self.syncing:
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
        box.append(s)
        self.controls[name] = s
        return box

    def build(self):
        head = Gtk.Box(spacing=8)
        head.append(label('Settings', 'title', hexpand=True))
        head.append(self.button('close', '✕', self.quit, cls='quiet', tip='Close · Esc'))
        self.body.append(head)
        self.even([
            self.button('home', 'Home', lambda: self.start(DRIFTWM, 'msg', 'action', 'home-toggle'), 'home',
                        tip='Back to the middle, and back again'),
            self.button('fit', 'Fit', lambda: self.start(DRIFT, 'fit'), 'fit_screen', tip='Fit the focused window'),
            self.button('mission', 'Windows', lambda: self.start(DRIFTW, 'toggle', 'mission'), 'grid_view',
                        tip='Mission Control'),
            self.button('keys', 'Keys', lambda: self.start(DRIFT, 'sheet'), 'keyboard', tip='Keyboard shortcuts'),
        ], 4)

        self.scene = label('', 'dim')
        self.section('Background', self.scene)
        thumbs = []
        self.pictures = {}
        for name in dl.BACKDROPS:
            path = ROOT / 'backgrounds' / f'{name}.jpg'
            if not path.is_file():
                continue
            pic = Gtk.Picture(content_fit=Gtk.ContentFit.COVER, can_shrink=True, alternative_text=name)
            pic.set_size_request(*THUMB)
            pic.set_overflow(Gtk.Overflow.HIDDEN)
            b = Gtk.Button(child=pic, css_classes=['thumb'], tooltip_text=name.capitalize())
            b.connect('clicked', lambda *_, n=name: self.background(n))
            self.controls['bg-' + name] = b
            self.pictures[path] = pic
            thumbs.append(b)
        self.even(thumbs, 4)

        self.section('Motion', Gtk.Box(hexpand=True),
                     self.button('reset', 'Reset', self.reset, cls='quiet', tip='Back to the shipped speeds'))
        for name, (table, key, _, low, high, step, caption, tip) in MOTION.items():
            self.slider(name, caption, low, high, step,
                        lambda v, t=table, k=key: dl.tune({(t, k): round(v, 2)}), tip)

        mute = self.button('mute', '', self.mute, cls='quiet mute', tip='Mute or unmute')
        mute.get_child().set_width_chars(5)
        mute.get_child().set_xalign(1)
        self.section('Sound and screen')
        self.sound_head = self.body.get_last_child()
        self.volume_row = self.slider('volume', 'Volume', 0, 100, 1, lambda v: dd.level('volume', v),
                                      'Speaker volume', side=mute)
        self.light_row = self.slider('brightness', 'Brightness', 5, 100, 1, lambda v: dd.level('brightness', v),
                                     'Screen brightness')
        for row in (self.sound_head, self.volume_row, self.light_row):
            row.set_visible(False)

        self.section('Desktop')
        part = lambda n: lambda on: run(DRIFT, 'widgets', 'on' if on else 'off', n)  # noqa: E731
        switches = [
            self.switch('bar', 'Status bar', part('bar'), 'Show the status bar · Alt+`'),
            self.switch('dock', 'Dock', part('dock'), 'Show the app dock'),
            self.switch('hud', 'Small clock', part('hud'), 'Show the pinned clock'),
            self.switch('hover', 'Hover focus', lambda on: dl.tune({('', 'focus_follows_mouse'): on}),
                        'Focus the window under the pointer without clicking'),
            self.switch('edge', 'Edge pan', lambda on: run(DRIFT, 'pan', 'on' if on else 'off'),
                        'Move the view when the pointer reaches a screen edge'),
            self.button('widgets', 'More widgets', lambda: self.start(DRIFTW, 'pick'), 'widgets',
                        tip='Open or close any widget'),
        ]
        grid = Gtk.Grid(column_spacing=22, row_spacing=2, column_homogeneous=True)
        for i, w in enumerate(switches):
            w.set_hexpand(True)
            grid.attach(w, i % 2, i // 2, 1, 1)
        self.body.append(grid)

        self.section('Scratchpads', label('lit = in view', 'dim'))
        icons = {'terminal': 'terminal', 'calc': 'calculate', 'files': 'folder', 'notes': 'edit_note'}
        self.even([self.button('pad-' + n, n.capitalize(), lambda n=n: self.start(DRIFT, 'scratchpad', n),
                               icons.get(n, '')) for n in dl.SCRATCHPADS], 4)

    # ------------------------------------------------------------ changes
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

    def background(self, name):
        self.mark(name)
        self.do(lambda: run(DRIFT, 'bg', 'set', name))

    def reset(self):
        self.syncing = True
        for name, spec in MOTION.items():
            self.controls[name].set_value(spec[2])
        self.syncing = False
        for name in MOTION:
            if name in self.waiting:
                GLib.source_remove(self.waiting.pop(name)[0])
        self.do(lambda: dl.tune({spec[:2]: spec[2] for spec in MOTION.values()}))

    def mute(self):
        def flip():
            now = dd.audio(dd.SINK)
            return bool(now) and dd.change('speaker', not now[1])
        self.do(flip)

    def quit(self):
        self.loop.quit()
        return True

    # ------------------------------------------------------------ showing state
    def caption(self, name):
        value = self.controls[name].get_value()
        self.controls[name].value_label.set_text(f'{value:.2f}' if name in MOTION else f'{value:.0f}%')

    def restyle(self):
        self.style.load_from_string(css(self.colors, self.accent))

    def mark(self, name):
        """Light up the chosen background and take its colour."""
        for key, b in self.controls.items():
            if key.startswith('bg-'):
                (b.add_css_class if key == 'bg-' + name else b.remove_css_class)('lit')
        self.scene.set_text(name)
        accent = dl.BACKDROPS.get(name, (None, dl.STILL_ACCENT))[1]
        if accent != self.accent:
            self.accent = accent
            self.restyle()

    def read_config(self):
        try:
            self.stamp = CONFIG.stat().st_mtime_ns
            data = tomllib.loads(CONFIG.read_text())
        except (OSError, ValueError):
            self.stamp = 0
            return
        for name, (table, key, shipped, *_) in MOTION.items():
            value = data.get(table, {}).get(key, shipped)
            if name not in self.waiting and isinstance(value, (int, float)):
                self.controls[name].set_value(value)
                self.caption(name)
        self.controls['hover'].set_active(bool(data.get('focus_follows_mouse', False)))
        edge = data.get('navigation', {}).get('edge_pan', {})
        self.controls['edge'].set_active(bool(edge.get('cursor_pan', False)))
        back = data.get('background', {})
        self.mark(Path(back['path']).stem if back.get('path') else back.get('type', 'default'))

    def show(self, st, audio, light):
        if self.busy:
            return False
        self.syncing = True
        try:
            stamp = CONFIG.stat().st_mtime_ns if CONFIG.exists() else 0
            if stamp != self.stamp:
                self.read_config()
            layers = st.get('layers', [])
            pinned = [w.get('app_id') or '' for w in st.get('pinned', [])]
            for name in ('bar', 'dock', 'hud'):
                self.controls[name].set_active(any(n.endswith('-' + name) for n in layers) or
                                               any(n.endswith('.' + name) for n in pinned))
            for name in dl.SCRATCHPADS:
                status = dl.scratch_status(name, st)
                b = self.controls['pad-' + name]
                (b.add_css_class if status == 'open' else b.remove_css_class)('lit')
                b.set_tooltip_text({'open': 'In view · click to hide', 'hidden': 'Running, hidden · click to show',
                                    'closed': 'Click to open'}[status])
            self.volume_row.set_visible(bool(audio))
            self.light_row.set_visible(light is not None)
            self.sound_head.set_visible(bool(audio) or light is not None)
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
        return False

    def poll(self):
        while True:
            self.wake.clear()
            GLib.idle_add(self.show, dl.state() or {}, dd.audio(dd.SINK), dd.backlight())
            self.wake.wait(1.5)

    def thumbnails(self):
        for path, pic in self.pictures.items():
            try:
                buf = GdkPixbuf.Pixbuf.new_from_file_at_scale(str(path), THUMB[0]*2, -1, True)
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
        for work in (self.poll, self.thumbnails):
            threading.Thread(target=work, daemon=True).start()
        self.loop.run()
        self.win.set_visible(False)
        self.win.get_display().flush()
        for _, job in self.waiting.values():  # a slider moved just before closing still counts
            self.jobs.submit(job)
        self.jobs.shutdown(wait=True)


if __name__ == '__main__':
    dl.write_pid('settings', os.getpid())
    try:
        Settings().run()
    finally:
        if dl.read_pid('settings') == os.getpid():
            dl.clear_pid('settings')
