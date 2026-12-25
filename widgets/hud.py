#!/usr/bin/python3
"""A small pinned status widget for the canvas: time, zoom, windows, load."""
import json
import os
import subprocess
import sys
import time
import signal
from pathlib import Path

import gi

gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk, Gio, GLib

ROOT = Path(__file__).resolve().parent.parent
signal.signal(signal.SIGCHLD, signal.SIG_IGN)
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
GLib.set_prgname('asciiwm.hud')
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
.card { background: rgba(16,22,36,0.86); border:1px solid #2f3d55; border-radius:14px;
        padding:12px 16px; color:#e9eeff; font-family:'Google Sans Flex',sans-serif; }
.time { font-size:34px; font-weight:700; letter-spacing:-1px; }
.date { font-size:12px; color:#93a2bd; letter-spacing:1.4px; }
.rows { margin-top:6px; }
.k { color:#7f8ea8; font-size:12px; }
.v { color:#cfe4ff; font-size:12px; font-weight:600; }
.zoom { color:#95e5d7; }
""" + ("""
.card { border-color:transparent; border-radius:0; padding:18px 20px;
    font-family:'JetBrains Mono','DejaVu Sans Mono',monospace; }
.time { font-size:31px; }
""" if ASCII else ''))
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                          Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

lang.follow()
win = Gtk.Window(title='AsciiWm HUD', decorated=False, resizable=False)
win.connect('close-request', lambda *_: sys.exit(0))
card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=['card'])
card.set_size_request(236, -1)  # full width from the start: it is only kept on the screen as it opens
shown = chars.dressed(card) if ASCII else card
# In its corner, but clear of a status bar at the right or bottom. The window has to have its size
# as it opens, so another place for the bar starts this again.
SIDE, (_, _, right, bottom) = awmlib.bar_side(), awmlib.bar_room()
shown.set_margin_end(right)
shown.set_margin_bottom(bottom)
win.set_child(shown)
prefs = Gio.File.new_for_path(str(awmlib.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
prefs.connect('changed', lambda *_: awmlib.bar_side() != SIDE and os.execv(sys.executable, [sys.executable] + sys.argv))

clock = (chars.Big('00:00', 44, '#e9eeff') if ASCII and chars.painter() else
         Gtk.Label(label='--:--', xalign=0, css_classes=['time']))
date = Gtk.Label(label='', xalign=0, css_classes=['date'])
card.append(clock)
card.append(date)
rows = Gtk.Grid(column_spacing=12, row_spacing=2, margin_top=6)
card.append(rows)


def cell(row, key, cls='v'):
    k = Gtk.Label(label=key, xalign=0, css_classes=['k'])
    v = Gtk.Label(label='–', xalign=0, css_classes=[cls])
    rows.attach(k, 0, row, 1, 1)
    rows.attach(v, 1, row, 1, 1)
    return v


zoom_v = cell(0, 'zoom', 'v zoom')
wins_v = cell(1, 'windows')
load_v = cell(2, 'load')

_last = {'cpu': None, 't': None}


def cpu_percent():
    try:
        with open('/proc/stat') as f:
            parts = [float(x) for x in f.readline().split()[1:]]
        idle, total = parts[3] + parts[4], sum(parts)
        prev = _last['cpu']
        _last['cpu'] = (idle, total)
        if not prev:
            return None
        didle, dtotal = idle - prev[0], total - prev[1]
        return 100.0 * (1 - didle / dtotal) if dtotal else None
    except Exception:
        return None


def mem_percent():
    try:
        info = {}
        with open('/proc/meminfo') as f:
            for line in f:
                k, v = line.split(':', 1)
                info[k] = float(v.split()[0])
        return 100.0 * (1 - info['MemAvailable'] / info['MemTotal'])
    except Exception:
        return None


def canvas_state():
    env = dict(os.environ)
    try:
        out = subprocess.run([str(ROOT / 'asciiwm'), 'msg', '--json', 'state'],
                             capture_output=True, text=True, timeout=2, env=env)
        s = json.loads(out.stdout)['Ok']['State']
        return s.get('zoom', 1.0), len(s.get('windows', []))
    except Exception:
        return None, None


def tick():
    now = time.localtime()
    clock.set_text(awmlib.clock_text(now, half=False))
    date.set_text((lang.strftime('%a %d %b', now).upper() + '  ' + awmlib.clock_half(now)).strip())
    z, n = canvas_state()
    zoom_v.set_text(f'{z * 100:.0f}%' if z else '—')
    wins_v.set_text(str(n) if n is not None else '—')
    cpu, mem = cpu_percent(), mem_percent()
    bits = []
    if cpu is not None:
        bits.append(f'cpu {cpu:.0f}%')
    if mem is not None:
        bits.append(f'ram {mem:.0f}%')
    load_v.set_text('  '.join(bits) or '—')
    return True


tick()
GLib.timeout_add(1000, tick)
win.present()
GLib.MainLoop().run()