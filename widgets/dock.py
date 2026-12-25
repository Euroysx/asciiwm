#!/usr/bin/python3
"""The dock: islands like those of the bar, at the bottom centre. Only the dock itself takes input.

Surfaces, colours and characters are the bar's own (bar_skin.py), and so is the switch in Settings between
characters and the plain look. The accent follows the running background.
"""
import fcntl
import os
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

LIB = 'libgtk4-layer-shell.so.0'
if 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', ''):
    # gtk4-layer-shell refuses to initialise when it is dlopen-ed after
    # libwayland-client, which is what a plain python import does: re-exec with
    # it preloaded (the same trick the minimap uses).
    _env = dict(os.environ)
    _env['LD_PRELOAD'] = LIB + (':' + _env['LD_PRELOAD'] if _env.get('LD_PRELOAD') else '')
    os.execve(sys.executable, [sys.executable] + sys.argv, _env)

# Only the dock needs layer-shell. Do not preload it in apps launched here.
if 'LD_PRELOAD' in os.environ:
    rest = ':'.join(p for p in os.environ['LD_PRELOAD'].split(':') if p != LIB)
    if rest:
        os.environ['LD_PRELOAD'] = rest
    else:
        del os.environ['LD_PRELOAD']
lock_path = Path(os.environ['XDG_RUNTIME_DIR']) / ('awm-dock-' + Path(os.environ['WAYLAND_DISPLAY']).name + '.pid')
lock = lock_path.open('a+')
try:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except BlockingIOError:
    sys.exit(0)
lock.truncate(0)
lock.write(str(os.getpid()))
lock.flush()

import gi

# Gtk4LayerShell must be loaded *before* libgtk-4 pulls in libwayland-client,
# or gtk4-layer-shell refuses to initialise ("linked after libwayland").
gi.require_version('Gtk4LayerShell', '1.0')
from gi.repository import Gtk4LayerShell as LS  # noqa: E402

gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk, Gio, GLib  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
LAUNCH, AWM, AWMW = (str(ROOT / n) for n in ('launch', 'awm', 'awmw'))
SOCK = Path(os.environ['XDG_RUNTIME_DIR']) / 'asciiwm' / f"ipc-{Path(os.environ['WAYLAND_DISPLAY']).name}.sock"
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
GLib.set_prgname('asciiwm.dock')
CHILD_ENV = dict(os.environ)
os.environ.setdefault('GSK_RENDERER', 'cairo')
sys.path[:0] = [str(ROOT), str(ROOT / 'widgets')]
import awmlib as dl  # noqa: E402
import bar_skin as skin  # noqa: E402
import lang  # noqa: E402

MARGIN = 8  # from the edge of the screen, as the bar
SCENES = dict(dl.BACKDROPS.values())
# Symbol, the word where the symbol font is missing, what it is, and what `launch` or the dock makes of it.
APPS = (('terminal', 'TERMINAL', 'Terminal', 'alt+return'), ('folder', 'FILES', 'Files', 'alt+e'),
        ('public', 'BROWSER', 'Browser', 'alt+b'), ('code', 'CODE', 'Code editor', 'alt+v'),
        ('description', 'EDITOR', 'Text editor', 'alt+m'))
TOOLS = (('screenshot_region', 'SNIP', 'Screenshot · drag an area, right-click for the whole view', 'snip'),
         ('widgets', 'WIDGETS', 'All widgets · open or hide one', 'widgets'),
         ('apps', 'LAUNCH', 'Apps · click again to close', 'alt+d'))


class Dock:
    def __init__(self):
        self.accent, self.colors, self.menus = dl.STILL_ACCENT, dl.shell_palette(), {}
        win = self.win = Gtk.Window(title='AsciiWm Dock', decorated=False, resizable=False)
        win.connect('close-request', lambda *_: sys.exit(0))
        LS.init_for_window(win)
        LS.set_namespace(win, 'asciiwm-dock')
        LS.set_layer(win, LS.Layer.TOP)
        LS.set_exclusive_zone(win, -1)  # float over the canvas, reserve no space
        LS.set_anchor(win, LS.Edge.BOTTOM, True)  # one edge only: that centres it, also after a resize
        LS.set_keyboard_mode(win, LS.KeyboardMode.NONE)
        self.symbols = 'Material Symbols Rounded' in {f.get_name() for f in win.get_pango_context().list_families()}
        self.style = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_display(win.get_display(), self.style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

        row = Gtk.Box(spacing=8)
        self.islands = (self.island(APPS), self.island(TOOLS), self.island((('close', '[x]', 'Hide the dock', 'close'),)))
        for island in self.islands:
            row.append(island)
        lib = skin.load(ROOT / 'bar-strip.so')
        self.skin = skin.Skin(lib, SOCK, lambda area: skin.island_items(self.islands, area)) if lib else None
        if self.skin:
            self.skin.origin = self.corner
            stack = Gtk.Overlay(child=self.skin)
            stack.add_overlay(row)
            stack.set_measure_overlay(row, True)
            press = Gtk.GestureClick(button=0, propagation_phase=Gtk.PropagationPhase.CAPTURE)
            press.connect('pressed', lambda _g, _n, x, y: self.ascii and self.skin.ping(x, y))
            stack.add_controller(press)
        win.set_child(stack if self.skin else row)
        self.prefs_changed()
        self.prefs = Gio.File.new_for_path(str(dl.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.prefs.connect('changed', self.prefs_changed)
        self.look(skin.ask(SOCK, 'State'), self.colors)
        threading.Thread(target=self.follow, daemon=True).start()
        win.present()

    def island(self, parts):
        box = Gtk.Box(css_classes=['island'], valign=Gtk.Align.CENTER)
        for glyph, word, tip, token in parts:
            text = Gtk.Label(label=glyph if self.symbols else word, css_classes=['glyph' if self.symbols else 'word'])
            b = Gtk.Button(child=text, css_classes=['tool'], valign=Gtk.Align.CENTER, tooltip_text=tip)
            b.connect('clicked', lambda _b, t=token: self.press(t))
            if token == 'snip':
                whole = Gtk.GestureClick(button=3, propagation_phase=Gtk.PropagationPhase.CAPTURE)
                whole.connect('released', lambda *_: self.start(AWM, 'shot', '--copy'))
                b.add_controller(whole)
            box.append(b)
        return box

    # ------------------------------------------------------------ actions
    @staticmethod
    def start(*command):
        """In a group of its own, without what this process needed for itself."""
        try:
            proc = subprocess.Popen(command, start_new_session=True, env=dict(CHILD_ENV, ASCIIWM_SOCKET=str(SOCK)),
                                    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except OSError:
            return None
        threading.Thread(target=proc.wait, daemon=True).start()
        return proc

    def press(self, token):
        if token == 'close':
            sys.exit(0)
        elif token == 'snip':  # from the compositor, as with its key: clipboard programs outlive the dock
            self.start(str(ROOT / 'asciiwm'), 'msg', 'action', 'exec', AWM, 'snip')
        elif token in ('widgets', 'alt+d'):
            old = self.menus.pop(token, None)
            if old and old.poll() is None:
                try:
                    os.killpg(old.pid, signal.SIGTERM)
                except OSError:
                    pass
            else:
                self.menus[token] = self.start(*((AWMW, 'pick') if token == 'widgets' else (LAUNCH, token)))
        else:
            self.start(LAUNCH, token)

    # ------------------------------------------------------------ looks
    def corner(self):
        """Where the dock starts on the screen."""
        surface = self.win.get_surface()
        monitor = surface and self.win.get_display().get_monitor_at_surface(surface)
        at = monitor and monitor.get_geometry()
        wide, high = (at.width, at.height) if at else (1920, 1080)
        return (wide - self.skin.get_width()) / 2, high - self.skin.get_height() - self.margin

    def prefs_changed(self, *_):
        """Over a bar that is at the bottom too, and with the look chosen for it."""
        self.margin = max(MARGIN, dl.bar_room()[3] if dl.bar_side() == 'bottom' else 0)
        LS.set_margin(self.win, LS.Edge.BOTTOM, self.margin)
        self.ascii = bool(self.skin) and dl.bar_ascii()
        if self.skin:
            self.skin.switch(self.ascii)
        self.restyle()

    def restyle(self):
        c = self.colors
        self.style.load_from_string(skin.css(c, self.accent) + (skin.ascii_css(c, self.accent) if self.ascii else ''))
        if self.skin:
            self.skin.colours(self.accent, c['text'], c['dim'], c['line'], c['bg'], c['raised'])
            self.skin.touch()

    def follow(self):
        """The background and the shell's colours can change at any time."""
        while SOCK.is_socket():
            time.sleep(1)
            GLib.idle_add(self.look, skin.ask(SOCK, 'State'), dl.shell_palette())

    def look(self, st, colors):
        accent = next((SCENES[n] for n in st.get('layers', []) if n in SCENES), dl.STILL_ACCENT) if st else self.accent
        if (accent, colors) != (self.accent, self.colors):
            self.accent, self.colors = accent, colors
            self.restyle()
        return False


if __name__ == '__main__':
    Gtk.init()
    if not LS.is_supported():
        sys.exit('AsciiWm dock needs gtk4-layer-shell')
    lang.follow(mirror=False)
    dock = Dock()
    GLib.MainLoop().run()
