#!/usr/bin/python3
"""Drift status bar: live zoom, camera, a radar minimap, scene, scratchpads, clock.

Every segment is clickable. The minimap is a live radar of the infinite canvas:
window dots around the camera, with the current viewport drawn as a frame.
"""
import fcntl
import json
import math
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
sys.path.insert(0, str(ROOT))
import driftlib as dl  # noqa: E402

signal.signal(signal.SIGCHLD, signal.SIG_IGN)
loop = GLib.MainLoop()
signal.signal(signal.SIGTERM, lambda *_: loop.quit())
GLib.set_prgname('dcanvas.bar')
Gtk.init()

# Scene namespaces -> (display name, colour). `eye` renders as layer drift-vermilion.
SCENES = {'vermilion': ('eye', '#ff6b5e'), 'dragon': ('dragon', '#7bd88f'),
          'singularity': ('singularity', '#b48cff'), 'storm': ('storm', '#6ba8ff'),
          'koi': ('koi', '#ffb86b')}
TEAL = '#86e0d1'
MUTED = '#8b9ab5'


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


css = Gtk.CssProvider()
css.load_from_string("""
window { background: transparent; }
.bar { background: rgba(13,18,30,0.92); border:1px solid #2c3a52; border-radius:16px;
       padding:5px 8px; }
.brand { color:#86e0d1; font-weight:800; letter-spacing:2.4px; font-size:10px; }
.sep { background:#26344c; min-width:1px; min-height:18px; margin:0 2px; }
button.seg { background:transparent; color:#dfe8ff; border:0; border-radius:10px;
             min-height:26px; padding:2px 9px; font-size:12px; font-weight:600; }
button.seg:hover { background:#1e2b40; }
button.seg:active { background:#16202f; }
.mono { font-family:'Noto Sans Mono',monospace; font-size:11px; color:#c6d4ea; }
.dim { color:#8b9ab5; }
.clock { font-family:'Noto Sans Mono',monospace; font-size:12px; font-weight:700; color:#9ff0e2; }
button.gear { background:transparent; color:#8b9ab5; border:0; border-radius:10px;
              min-width:28px; min-height:26px; font-size:14px; }
button.gear:hover { background:#1e2b40; color:#ffffff; }
.dot { font-size:11px; }
""")
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                          Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

win = Gtk.Window(title='Drift Bar', decorated=False, resizable=False)
win.connect('close-request', lambda *_: loop.quit())
if not LS.is_supported():
    sys.exit('Drift bar needs gtk4-layer-shell')
LS.init_for_window(win)
LS.set_namespace(win, 'dcanvas-bar')
LS.set_layer(win, LS.Layer.TOP)
LS.set_exclusive_zone(win, -1)
LS.set_anchor(win, LS.Edge.TOP, True)
LS.set_margin(win, LS.Edge.TOP, 10)
LS.set_keyboard_mode(win, LS.KeyboardMode.NONE)

bar = Gtk.Box(spacing=2, css_classes=['bar'])
bar.set_halign(Gtk.Align.CENTER)
win.set_child(bar)


def sep():
    bar.append(Gtk.Box(css_classes=['sep']))


def seg(child, tip, cmd=None):
    b = Gtk.Button(child=child, css_classes=['seg'])
    if tip:
        b.set_tooltip_text(tip)
    if cmd:
        b.connect('clicked', lambda *_, c=cmd: run(*c))
    bar.append(b)
    return b


# --- brand
brand = Gtk.Label(label='DRIFT', css_classes=['brand'])
bar.append(brand)
sep()

# --- zoom: a mini bar + percentage (click to reset to 100%)
zoom_area = Gtk.DrawingArea()
zoom_area.set_size_request(44, 8)
zoom_label = Gtk.Label(label='100%', css_classes=['mono'])
zoom_box = Gtk.Box(spacing=6)
zoom_box.append(zoom_area)
zoom_box.append(zoom_label)
seg(zoom_box, 'Zoom — click to reset to 100%', [str(ROOT / 'driftwm'), 'msg', 'action', 'home-toggle'])
sep()

# --- camera readout (click to copy)
cam_label = Gtk.Label(label='(0, 0)', css_classes=['mono'])
seg(cam_label, 'Camera position — click to copy', [str(ROOT / 'drift'), 'pointer'])
sep()

# --- radar minimap (click to open the full map)
map_area = Gtk.DrawingArea()
map_area.set_size_request(120, 22)
seg(map_area, 'Radar — windows around you; click for the full map', [str(ROOT / 'driftw'), 'toggle', 'map'])
sep()

# --- taskbar (running apps; click to focus, overflow opens Mission Control)
taskbar = Gtk.Box(spacing=2)
taskbar_buttons = []
taskbar_targets = [None] * 4
for _i in range(4):
    _lbl = Gtk.Label(label='', css_classes=['mono'])
    _b = Gtk.Button(child=_lbl, css_classes=['seg'])
    _b.set_visible(False)
    _b.connect('clicked', lambda _w, idx=_i: _focus_task(idx))
    taskbar.append(_b)
    taskbar_buttons.append((_b, _lbl))
seg(taskbar, 'Running apps — click to focus; overflow opens Mission Control')


def _focus_task(idx):
    wid = taskbar_targets[idx]
    if wid is not None:
        run(str(ROOT / 'driftwm'), 'msg', 'focus', '--id', str(wid))
    else:
        run(str(ROOT / 'driftw'), 'toggle', 'mission')
sep()

# --- scene (coloured dot + name; click to cycle background)
scene_dot = Gtk.Label(label='●', css_classes=['dot'])
scene_name = Gtk.Label(label='—', css_classes=['mono'])
scene_box = Gtk.Box(spacing=5)
scene_box.append(scene_dot)
scene_box.append(scene_name)
seg(scene_box, 'Background — click to cycle', [str(ROOT / 'drift'), 'bg', 'cycle'])
sep()

# --- scratchpad dots (T C F N; click to toggle)
scratch_box = Gtk.Box(spacing=4)
scratch_dots = {}
for name in dl.SCRATCHPADS:
    d = Gtk.Label(label='○', css_classes=['dot'])
    d.set_tooltip_text(f'Scratchpad · {name} — click to summon or hide')
    ev = Gtk.GestureClick()
    ev.connect('pressed', lambda _g, _n, _x, _y, n=name: run(str(ROOT / 'drift'), 'scratchpad', n))
    d.add_controller(ev)
    scratch_dots[name] = d
    scratch_box.append(d)
seg(scratch_box, 'Scratchpads · terminal calc files notes')
sep()

# --- clock (time + date stacked; click to toggle the HUD)
clock_label = Gtk.Label(label='--:--', css_classes=['clock'])
date_label = Gtk.Label(label='', css_classes=['dim'])
clock_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
clock_box.append(clock_label)
clock_box.append(date_label)
seg(clock_box, 'Time — click to toggle the clock HUD', [str(ROOT / 'drift'), 'widgets', 'toggle', 'hud'])

# --- settings gear
gear = Gtk.Button(label='⚙', css_classes=['gear'])
gear.set_tooltip_text('Settings')
gear.connect('clicked', lambda *_: run(str(ROOT / 'driftw'), 'toggle', 'settings'))
bar.append(gear)

# live data for the two drawing areas
_latest = {}


def draw_zoom(area, cr, w, h, _data):
    cr.set_source_rgba(0.16, 0.22, 0.34, 1)
    cr.rounded_rectangle(0, 0, w, h, h / 2)
    cr.fill()
    zoom = _latest.get('zoom', 1.0)
    frac = max(0.0, min(1.0, (zoom - 0.03) / (1.0 - 0.03)))
    if frac > 0:
        cr.set_source_rgba(0.53, 0.88, 0.82, 0.95)
        cr.rounded_rectangle(0, 0, max(h, w * frac), h, h / 2)
        cr.fill()
    return True


def draw_map(area, cr, w, h, _data):
    cr.set_source_rgba(0.07, 0.10, 0.16, 1)
    cr.rounded_rectangle(0, 0, w, h, 5)
    cr.fill()
    st = _latest.get('state')
    if not st:
        return True
    cam = st.get('camera', [0, 0])
    zoom = st.get('zoom', 1.0)
    out = next((o for o in st.get('outputs', []) if o.get('active')), {}) or {}
    vw, vh = out.get('size', [1920, 1080])
    span_x = (vw / zoom) * 1.6
    span_y = (vh / zoom) * 1.6
    cx, cy = cam

    def to_screen(x, y):
        return (x - cx) / span_x * w + w / 2, (y - cy) / span_y * h + h / 2

    # window dots (focused window brighter)
    for win in st.get('windows', []):
        if win.get('is_widget') or win.get('suspended'):
            continue
        sx, sy = to_screen(*win.get('position', [0, 0]))
        if 0 <= sx <= w and 0 <= sy <= h:
            if win.get('is_focused'):
                cr.set_source_rgba(0.53, 0.88, 0.82, 1.0)
                cr.arc(sx, sy, 3.0, 0, 2 * math.pi)
            else:
                cr.set_source_rgba(0.53, 0.88, 0.82, 0.55)
                cr.arc(sx, sy, 2.2, 0, 2 * math.pi)
            cr.fill()
    # viewport frame
    vw_px = (vw / zoom) / span_x * w
    vh_px = (vh / zoom) / span_y * h
    cr.set_source_rgba(0.53, 0.88, 0.82, 0.45)
    cr.set_line_width(1)
    cr.rectangle(w / 2 - vw_px / 2, h / 2 - vh_px / 2, vw_px, vh_px)
    cr.stroke()
    return True


zoom_area.set_draw_func(draw_zoom, None)
map_area.set_draw_func(draw_map, None)


def refresh():
    st = state()
    _latest['state'] = st
    if st:
        zoom = st.get('zoom', 1.0)
        cam = st.get('camera', [0, 0])
        _latest['zoom'] = zoom
        zoom_label.set_text(f'{zoom*100:.0f}%')
        cam_label.set_text(f'({cam[0]:.0f}, {cam[1]:.0f})')
        wins = [w for w in st.get('windows', []) if not w.get('is_widget') and not w.get('suspended')]
        for i in range(4):
            b, lbl = taskbar_buttons[i]
            if i < len(wins):
                w = wins[i]
                name = (w.get('app_id') or '?').split('.')[-1][:10]
                if w.get('is_focused'):
                    lbl.set_markup(f'<span color="{TEAL}">{name}</span>')
                else:
                    lbl.set_text(name)
                taskbar_targets[i] = w['id']
                b.set_visible(True)
            else:
                b.set_visible(False)
                taskbar_targets[i] = None
        if len(wins) > 4:
            b, lbl = taskbar_buttons[3]
            lbl.set_text(f'+{len(wins) - 3}')
            taskbar_targets[3] = None
            b.set_visible(True)
        layers = st.get('layers', [])
        scene = next(((name, col) for ns, (name, col) in SCENES.items() if 'drift-' + ns in layers), None)
        if scene:
            scene_dot.set_markup(f'<span color="{scene[1]}">●</span>')
            scene_name.set_text(scene[0])
        else:
            scene_dot.set_markup(f'<span color="{MUTED}">●</span>')
            scene_name.set_text('still')
        for name, spec in dl.SCRATCHPADS.items():
            w = next((q for q in st.get('windows', [])
                      if (q.get('app_id') or '').lower() in tuple(a.lower() for a in spec['apps'])), None)
            d = scratch_dots[name]
            if w and w.get('suspended'):
                d.set_markup(f'<span color="{MUTED}">○</span>')
            elif w:
                d.set_markup(f'<span color="{TEAL}">●</span>')
            else:
                d.set_markup(f'<span color="#3a4a66">○</span>')
    clock_label.set_text(time.strftime('%H:%M'))
    date_label.set_text(time.strftime('%a %d %b'))
    zoom_area.queue_draw()
    map_area.queue_draw()
    return True


GLib.timeout_add_seconds(1, refresh)
refresh()
win.present()
loop.run()
