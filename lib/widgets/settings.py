#!/usr/bin/python3
"""Settings panel: canvas controls, widgets, and scratchpads. Esc or × closes."""
import fcntl
import json
import os
import signal
import subprocess
import sys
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

lock_path = Path(os.environ['XDG_RUNTIME_DIR']) / ('drift-settings-' + Path(os.environ['WAYLAND_DISPLAY']).name + '.pid')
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
sys.path.insert(0, str(ROOT))
import driftlib as dl  # noqa: E402

signal.signal(signal.SIGCHLD, signal.SIG_IGN)
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
GLib.set_prgname('drift-settings')
Gtk.init()
dl.write_pid('settings', os.getpid())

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


def run(*cmd):
    subprocess.Popen([str(c) for c in cmd], start_new_session=True,
                     env=dict(os.environ, DRIFTWM_SOCKET=sock()),
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


# ---------------------------------------------------------------- animations
import tomllib  # noqa: E402

ANIM_DEFAULTS = {'camera_speed': 0.42, 'animation_speed': 0.60}
ANIM_RANGE = {'camera_speed': (0.10, 0.90), 'animation_speed': (0.10, 1.00)}
ANIM_TABLE = {'camera_speed': 'navigation', 'animation_speed': 'effects'}


def anim_values():
    """The live config's flight and window-effect speeds, or the shipped ones."""
    vals = dict(ANIM_DEFAULTS)
    try:
        data = tomllib.loads((ROOT / 'config.toml').read_text())
    except (OSError, ValueError):
        return vals
    for key, table in ANIM_TABLE.items():
        try:
            vals[key] = float(data.get(table, {}).get(key, vals[key]))
        except (TypeError, ValueError):
            pass
    return vals


def anim_write(vals):
    """Write the speeds into the live config and hot-reload it.

    Atomic replace, then `reload-config`: a half-written config would fail the
    compositor's own check. render_config carries both values across a
    re-install, so a tuned speed is not silently reset by `./install.sh`.
    """
    path = ROOT / 'config.toml'
    try:
        text = path.read_text()
    except OSError:
        return False
    for key, table in ANIM_TABLE.items():
        text = dl.set_config_value(text, table, key, vals[key])
    tmp = path.with_name(path.name + '.tmp')
    tmp.write_text(text)
    tmp.replace(path)
    run(ROOT / 'driftwm', 'msg', 'action', 'reload-config')
    return True


css = Gtk.CssProvider()
css.load_from_string("""
window { background: transparent; }
.panel { background: rgba(16,22,36,0.94); border:1px solid #2f3d55; border-radius:16px;
         padding:14px; }
.title { color:#edf2ff; font-size:16px; font-weight:700; }
.section { color:#86e0d1; font-size:9px; font-weight:750; letter-spacing:1.6px; margin-top:6px; }
button { background:#1c2739; color:#dfe8ff; border:0; border-radius:9px;
         min-height:30px; padding:2px 12px; font-size:12px; font-weight:600; }
button:hover { background:#2b3b55; }
button.primary { background:#1f3b3b; color:#9ff0e2; }
button.quit { background:#31202a; color:#ffb4c0; min-width:30px; }
.state { color:#93a2bd; font-size:11px; font-family:'Noto Sans Mono',monospace; }
""")
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                          Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

win = Gtk.Window(title='Drift Settings', decorated=False, resizable=False)
win.connect('close-request', lambda *_: sys.exit(0))
if not LS.is_supported():
    sys.exit('Drift settings needs gtk4-layer-shell')
LS.init_for_window(win)
LS.set_namespace(win, 'drift-settings')
LS.set_layer(win, LS.Layer.OVERLAY)
LS.set_exclusive_zone(win, -1)
LS.set_anchor(win, LS.Edge.TOP, True)
LS.set_anchor(win, LS.Edge.RIGHT, True)
LS.set_margin(win, LS.Edge.TOP, 12)
LS.set_margin(win, LS.Edge.RIGHT, 12)
LS.set_keyboard_mode(win, LS.KeyboardMode.ON_DEMAND)

panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, css_classes=['panel'])
panel.set_size_request(300, -1)
win.set_child(panel)

head = Gtk.Box(spacing=8)
title = Gtk.Label(label='Drift Settings', xalign=0, css_classes=['title'])
title.set_hexpand(True)
head.append(title)
close = Gtk.Button(label='×', css_classes=['quit'])
close.connect('clicked', lambda *_: sys.exit(0))
head.append(close)
panel.append(head)


def section(text):
    panel.append(Gtk.Label(label=text, xalign=0, css_classes=['section']))


def row(*widgets):
    box = Gtk.Box(spacing=6)
    for w in widgets:
        box.append(w)
    panel.append(box)
    return box


def button(text, cmd, primary=False):
    b = Gtk.Button(label=text, css_classes=['primary'] if primary else [])
    b.connect('clicked', lambda *_, c=cmd: run(*c))
    return b


# Canvas
section('CANVAS')
scene_label = Gtk.Label(label='', xalign=0, css_classes=['state'])
row(button('Home', [str(ROOT / 'driftwm'), 'msg', 'action', 'home-toggle']),
    button('Fit', [str(ROOT / 'drift'), 'fit']),
    button('Edge pan', [str(ROOT / 'drift'), 'pan', 'toggle']))
row(button('Next background', [str(ROOT / 'drift'), 'bg', 'cycle']), scene_label)

# Animations: the two lerp speeds the compositor uses, tuned in place.
section('ANIMATIONS')
anim_state = anim_values()
anim_labels = {}


def set_anim(key, value):
    lo, hi = ANIM_RANGE[key]
    value = round(min(hi, max(lo, value)), 2)
    anim_state[key] = value
    anim_labels[key].set_text('%.2f' % value)
    if not anim_write(anim_state):
        anim_labels[key].set_text('no config')


def reset_anim(*_):
    anim_state.update(ANIM_DEFAULTS)
    for key, value in ANIM_DEFAULTS.items():
        anim_labels[key].set_text('%.2f' % value)
    anim_write(anim_state)


def stepper(label, key, step):
    name = Gtk.Label(label=label, xalign=0)
    name.set_hexpand(True)
    minus = Gtk.Button(label='−')
    plus = Gtk.Button(label='+')
    value = Gtk.Label(label='%.2f' % anim_state[key], css_classes=['state'])
    anim_labels[key] = value
    minus.connect('clicked', lambda *_: set_anim(key, anim_state[key] - step))
    plus.connect('clicked', lambda *_: set_anim(key, anim_state[key] + step))
    row(name, minus, value, plus)


stepper('Flight speed', 'camera_speed', 0.05)
stepper('Window effects', 'animation_speed', 0.05)
reset = Gtk.Button(label='Reset speeds')
reset.connect('clicked', reset_anim)
row(reset, Gtk.Label(label='lower = slower', xalign=0, css_classes=['state']))

# Widgets
section('WIDGETS')
row(button('HUD + dock', [str(ROOT / 'drift'), 'widgets', 'toggle']),
    button('Widget picker', [str(ROOT / 'driftw'), 'pick']))

# Scratchpads
section('SCRATCHPADS')
scratch_buttons = {}
for name in dl.SCRATCHPADS:
    b = button(name.capitalize(), [str(ROOT / 'drift'), 'scratchpad', name])
    scratch_buttons[name] = b
    if len(scratch_buttons) % 2 == 1:
        row(b)
    else:
        panel.get_last_child().append(b)


def refresh():
    st = state()
    if st:
        layers = st.get('layers', [])
        scene = next((label for ns, label in SCENES.items() if 'drift-' + ns in layers), 'still')
        scene_label.set_text(scene)
        apps = {a.lower() for spec in dl.SCRATCHPADS.values() for a in spec['apps']}
        for name, spec in dl.SCRATCHPADS.items():
            w = next((q for q in st.get('windows', [])
                      if (q.get('app_id') or '').lower() in tuple(a.lower() for a in spec['apps'])), None)
            b = scratch_buttons[name]
            if w and w.get('suspended'):
                b.set_label(name.capitalize() + ' · hidden')
            elif w:
                b.set_label(name.capitalize() + ' · open')
            else:
                b.set_label(name.capitalize())
    return True


key = Gtk.EventControllerKey()
key.connect('key-pressed', lambda _c, val, _code, _state: (sys.exit(0) if val == Gdk.KEY_Escape else False))
win.add_controller(key)

GLib.timeout_add_seconds(1, refresh)
refresh()
win.present()
try:
    GLib.MainLoop().run()
finally:
    if dl.read_pid('settings') == os.getpid():
        dl.clear_pid('settings')
