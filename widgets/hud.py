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
from gi.repository import Gtk, Gdk, GLib

ROOT = Path(__file__).resolve().parent.parent
signal.signal(signal.SIGCHLD, signal.SIG_IGN)
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
GLib.set_prgname('castlewm.hud')
Gtk.init()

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
""")
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                          Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

win = Gtk.Window(title='Castle HUD', decorated=False, resizable=False)
win.connect('close-request', lambda *_: sys.exit(0))
card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=['card'])
win.set_child(card)

clock = Gtk.Label(label='--:--', xalign=0, css_classes=['time'])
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
        out = subprocess.run([str(ROOT / 'infinitycastlewm'), 'msg', '--json', 'state'],
                             capture_output=True, text=True, timeout=2, env=env)
        s = json.loads(out.stdout)['Ok']['State']
        return s.get('zoom', 1.0), len(s.get('windows', []))
    except Exception:
        return None, None


def tick():
    now = time.localtime()
    clock.set_text(time.strftime('%H:%M', now))
    date.set_text(time.strftime('%a %d %b', now).upper())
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