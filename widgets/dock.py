#!/usr/bin/python3
"""Bottom-centred, clickable layer; only the dock itself takes input."""
import fcntl
import os
import signal
import subprocess
import sys
import threading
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
LAUNCH = str(ROOT / 'launch')
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
GLib.set_prgname('asciiwm.dock')
CHILD_ENV = dict(os.environ)
os.environ.setdefault('GSK_RENDERER', 'cairo')
Gtk.init()
sys.path[:0] = [str(ROOT), str(ROOT / 'widgets')]
import awmlib  # noqa: E402
import chars  # noqa: E402
import lang  # noqa: E402
ASCII = awmlib.cards_ascii()

css = Gtk.CssProvider()
css.load_from_string("""
window { background: transparent; }
.bar { background: rgba(16,22,36,0.86); border:1px solid #2f3d55; border-radius:16px;
       padding:8px 10px; }
button { background:#1c2739; color:#dfe8ff; border:0; border-radius:11px;
         min-width:60px; min-height:44px; padding:4px 10px;
         font-family:'Google Sans Flex',sans-serif; font-size:12px; font-weight:600; letter-spacing:.4px; }
button:hover { background:#2b3b55; }
button.accent { background:#1f3b3b; color:#9ff0e2; }
button.quit { background:#31202a; color:#ffb4c0; min-width:44px; }
""" + ("""
.bar { border-color:transparent; border-radius:0; padding:14px 16px; }
button, button.accent, button.quit { background:transparent; border-radius:0; min-width:0; min-height:30px; padding:2px 5px;
    font-family:'JetBrains Mono','DejaVu Sans Mono',monospace; font-weight:700; letter-spacing:0; }
button:hover { background:#dfe8ff; color:#101624; }
button.accent:hover { background:#9ff0e2; color:#101624; }
button.quit:hover { background:#ff8fa3; color:#101624; }
""" if ASCII else ''))
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                          Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

lang.follow(mirror=False)
win = Gtk.Window(title='AsciiWm Dock', decorated=False, resizable=False)
win.connect('close-request', lambda *_: sys.exit(0))

if not LS.is_supported():
    sys.exit('AsciiWm dock needs gtk4-layer-shell')
LS.init_for_window(win)
LS.set_namespace(win, 'asciiwm-dock')
LS.set_layer(win, LS.Layer.TOP)
LS.set_exclusive_zone(win, -1)          # float over the canvas, reserve no space
LS.set_anchor(win, LS.Edge.BOTTOM, True)
# A single vertical anchor centres the surface horizontally, even on resize.


def place(*_):
    """Over a status bar that is at the bottom too."""
    LS.set_margin(win, LS.Edge.BOTTOM, max(16, awmlib.bar_room()[3] + 8 if awmlib.bar_side() == 'bottom' else 0))


place()
prefs = Gio.File.new_for_path(str(awmlib.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
prefs.connect('changed', place)
LS.set_keyboard_mode(win, LS.KeyboardMode.NONE)

bar = Gtk.Box(spacing=8, css_classes=['bar'])
bar.set_halign(Gtk.Align.CENTER)
win.set_child(chars.dressed(bar) if ASCII else bar)

APPS = [
    ('TERMINAL', 'alt+return', ''),
    ('FILES', 'alt+e', ''),
    ('BROWSER', 'alt+b', ''),
    ('CODE', 'alt+v', ''),
    ('EDITOR', 'alt+m', ''),
    ('SNIP', 'snip', 'accent'),
    ('WIDGETS', 'widgets', 'accent'),
    ('LAUNCH', 'alt+d', 'accent'),
]


def run(token):
    # Spawn from the compositor, as with the keyboard binding. The GTK dock
    # has its own D-Bus and signal handling that clipboard providers should not inherit.
    command = ([str(ROOT / 'asciiwm'), 'msg', 'action', 'exec', str(ROOT / 'awm'), 'snip']
               if token == 'snip' else [LAUNCH, token])
    env = dict(CHILD_ENV)
    if token == 'widgets':
        command = [str(ROOT / 'awmw'), 'pick']
    if token == 'snip':
        env['ASCIIWM_SOCKET'] = str(Path(env['XDG_RUNTIME_DIR']) / 'asciiwm' / ('ipc-' + env['WAYLAND_DISPLAY'] + '.sock'))
    proc = subprocess.Popen(command, start_new_session=True, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    threading.Thread(target=proc.wait, daemon=True).start()


for label, token, extra in APPS:
    b = Gtk.Button(label=f'[ {label} ]' if ASCII else label, css_classes=[extra] if extra else [])
    b.connect('clicked', lambda _w, t=token: run(t))
    bar.append(b)

quit_btn = Gtk.Button(label='[x]' if ASCII else '✕', css_classes=['quit'])
quit_btn.connect('clicked', lambda *_: sys.exit(0))
bar.append(quit_btn)

win.present()
GLib.MainLoop().run()