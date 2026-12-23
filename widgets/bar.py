#!/usr/bin/python3
"""Top status bar for the Drift canvas: live zoom, camera, window count, scene, clock, settings."""
import fcntl
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

LIB = '/usr/lib/libgtk4-layer-shell.so'
if Path(LIB).is_file() and 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', ''):
    _env = dict(os.environ)
    _env['LD_PRELOAD'] = LIB + (':' + _env['LD_PRELOAD'] if _env.get('LD_PRELOAD') else '')
    os.execve(sys.executable, [sys.executable] + sys.argv, _env)
if 'LD_PRELOAD' in os.environ:
    rest = ':'.join(p for p in os.environ['LD_PRELOAD'].split(':') if p != LIB)
    if rest:
        os.environ['LD_PRELOAD'] = rest
    else:
        del os.environ['LD_PRELOAD']

lock_path = Path(os.environ['XDG_RUNTIME_DIR']) / ('drift-bar-' + Path(os.environ['WAYLAND_DISPLAY']).name + '.pid')
lock = lock_path.open('a+')
try:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except BlockingIOError:
    sys.exit(0)
lock.truncate(0)
lock.write(str(os.getpid()))
lock.flush()

import gi  # noqa: E402
gi.require_version('Gtk4LayerShell', '1.0')
from gi.repository import Gtk4LayerShell as LS  # noqa: E402
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk, GLib  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
signal.signal(signal.SIGCHLD, signal.SIG_IGN)
loop = GLib.MainLoop()
signal.signal(signal.SIGTERM, lambda *_: loop.quit())
GLib.set_prgname('dcanvas.bar')
Gtk.init()

SCENES = {'vermilion': 'eye', 'dragon': 'dragon', 'singularity': 'singularity', 'storm': 'storm', 'koi': 'koi'}


def sock():
    return str(Path(os.environ['XDG_RUNTIME_DIR']) / 'driftwm' / ('ipc-' + os.environ['WAYLAND_DISPLAY'] + '.sock'))


def state():
    try:
        out = subprocess.run([str(ROOT / 'driftwm'), 'msg', '--json', 'state'],
                             env=dict(os.environ, DRIFTWM_SOCKET=sock()),
                             capture_output=True, text=True, timeout=3)
        return json.loads(out.stdout)['Ok']['State'] if out.returncode == 0 else None
    except Exception:
        return None


css = Gtk.CssProvider()
css.load_from_string("""
window { background: transparent; }
.bar { background: rgba(16,22,36,0.88); border:1px solid #2f3d55; border-radius:14px;
       padding:6px 12px; }
.brand { color:#86e0d1; font-weight:750; letter-spacing:2.2px; font-size:10px; }
.status { color:#dfe8ff; font-family:'Noto Sans Mono',monospace; font-size:12px; }
.clock { color:#9ff0e2; font-family:'Noto Sans Mono',monospace; font-size:12px; font-weight:600; }
button { background:#1c2739; color:#dfe8ff; border:0; border-radius:9px;
         min-width:30px; min-height:26px; padding:2px 8px; font-size:13px; }
button:hover { background:#2b3b55; }
""")
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                          Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

win = Gtk.Window(title='Drift Bar', decorated=False, resizable=False)
win.connect('close-request', lambda *_: sys.exit(0))
if not LS.is_supported():
    sys.exit('Drift bar needs gtk4-layer-shell')
LS.init_for_window(win)
LS.set_namespace(win, 'dcanvas-bar')
LS.set_layer(win, LS.Layer.TOP)
LS.set_exclusive_zone(win, -1)
LS.set_anchor(win, LS.Edge.TOP, True)
LS.set_margin(win, LS.Edge.TOP, 12)
LS.set_keyboard_mode(win, LS.KeyboardMode.NONE)

bar = Gtk.Box(spacing=12, css_classes=['bar'])
bar.set_halign(Gtk.Align.CENTER)
win.set_child(bar)

brand = Gtk.Label(label='DRIFT', css_classes=['brand'])
status = Gtk.Label(label='…', css_classes=['status'])
clock = Gtk.Label(label='', css_classes=['clock'])
gear = Gtk.Button(label='⚙')
gear.set_tooltip_text('Settings')
gear.connect('clicked', lambda *_: subprocess.Popen(
    [str(ROOT / 'driftw'), 'toggle', 'settings'], start_new_session=True,
    env=dict(os.environ), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))

bar.append(brand)
bar.append(status)
bar.append(clock)
bar.append(gear)


def refresh():
    st = state()
    if st:
        zoom = st.get('zoom', 1.0)
        cam = st.get('camera', [0, 0])
        n = len(st.get('windows', []))
        layers = st.get('layers', [])
        scene = next((label for ns, label in SCENES.items() if 'drift-' + ns in layers), '')
        scene = ' · ' + scene if scene else ''
        status.set_text(f'{zoom*100:.0f}%  ·  ({cam[0]:.0f}, {cam[1]:.0f})  ·  {n} apps{scene}')
    clock.set_text(time.strftime('%H:%M'))
    return True


GLib.timeout_add_seconds(1, refresh)
refresh()
win.present()
loop.run()
