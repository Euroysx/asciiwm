#!/usr/bin/python3
"""Focus timer: 25/5 pomodoro with a canvas ring and a daily session count."""
import math
import os
import shutil
import subprocess as sp
import sys
import time
from pathlib import Path

import cairo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import ASCII, Card, chars, dl, figure, label, row, cairo_rgba, TEAL, ORANGE, MUTED  # noqa: E402
from gi.repository import GLib, Gtk, Gdk  # noqa: E402

SOUND = '/usr/share/sounds/freedesktop/stereo/complete.oga'
PRESETS = [(25, 5), (50, 10), (15, 3)]


def load_day():
    import json
    p = Path.home() / '.local/state/awm/focus.json'
    try:
        d = json.loads(p.read_text())
    except (OSError, ValueError):
        d = {}
    today = time.strftime('%Y-%m-%d')
    if d.get('date') != today:
        d = {'date': today, 'count': 0, 'minutes': 0}
    return d


def save_day(d):
    import json
    p = Path.home() / '.local/state/awm/focus.json'
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(d))


def beep():
    if shutil.which('paplay') and Path(SOUND).is_file():
        try:
            sp.Popen(['paplay', SOUND], stdout=sp.DEVNULL, stderr=sp.DEVNULL)
            return
        except OSError:
            pass
    if shutil.which('canberra-gtk-play'):
        try:
            sp.Popen(['canberra-gtk-play', '-i', 'complete'],
                     stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        except OSError:
            pass


def main():
    card = Card('focus', 'AWM   /   FOCUS', 'Focus timer', (320, 360), close_escape=True)
    card.win.add_css_class('focus-window')

    overlay = Gtk.Overlay()
    ring = Gtk.DrawingArea()
    ring.set_content_width(196)
    ring.set_content_height(196)
    ring.set_hexpand(True)
    overlay.set_child(ring)
    center = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0,
                     valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER)
    overlay.add_overlay(center)
    time_l = figure('25:00', 50)
    time_l.set_xalign(0.5)
    center.append(time_l)
    mode_l = label('FOCUS', 'tiny')
    mode_l.set_xalign(0.5)
    center.append(mode_l)
    card.body.append(overlay)

    buttons = row(spacing=6)
    buttons.set_halign(Gtk.Align.CENTER)
    card.body.append(buttons)
    start_b = Gtk.Button(label='Start', css_classes=['primary'])
    reset_b = Gtk.Button(label='Reset')
    skip_b = Gtk.Button(label='Skip')
    preset_b = Gtk.Button(label='25 / 5', css_classes=['ghost'])
    for b in (start_b, reset_b, skip_b, preset_b):
        buttons.append(b)

    foot = label('', 'small')
    foot.set_xalign(0.5)
    card.body.append(foot)

    state = {'mode': 'work', 'preset': 0, 'running': False, 'deadline': 0.0,
             'remaining': 25 * 60.0, 'day': load_day()}

    def total_for(mode):
        work, brk = PRESETS[state['preset']]
        return (work if mode == 'work' else brk) * 60.0

    def draw(area, cr, w, h):
        cx, cy = w / 2, h / 2
        r = min(w, h) / 2 - 12
        total = total_for(state['mode'])
        frac = 0.0 if total <= 0 else 1.0 - max(0.0, state['remaining']) / total
        cr.set_line_width(8)
        cr.set_line_cap(cairo.LINE_CAP_ROUND)
        cr.set_source_rgba(*cairo_rgba('#2c384d', 0.85))
        cr.arc(cx, cy, r, 0, 2 * math.pi)
        cr.stroke()
        color = TEAL if state['mode'] == 'work' else ORANGE
        if frac > 0:
            cr.set_source_rgba(*cairo_rgba(color, 1))
            cr.arc(cx, cy, r, -math.pi / 2, -math.pi / 2 + 2 * math.pi * frac)
            cr.stroke()
            ang = -math.pi / 2 + 2 * math.pi * frac
            cr.arc(cx + r * math.cos(ang), cy + r * math.sin(ang), 5, 0, 2 * math.pi)
            cr.fill()

    if ASCII and chars.painter():
        def part():
            total = total_for(state['mode'])
            return 1 - max(0.0, state['remaining']) / total, TEAL if state['mode'] == 'work' else ORANGE
        ring.ring = part
    else:
        ring.set_draw_func(draw)

    def publish():
        now = dict(pid=os.getpid(), mode=state['mode'],
                   ends=time.clock_gettime(time.CLOCK_BOOTTIME) + state['deadline'] - time.monotonic()) if state['running'] else {}
        dl.write_json(dl.runtime() / 'awm/focus.json', now)

    def refresh():
        rem = max(0, int(math.ceil(state['remaining'])))
        time_l.set_text(f'{rem // 60:02d}:{rem % 60:02d}')
        mode_l.set_text('BREAK' if state['mode'] == 'break' else 'FOCUS')
        start_b.set_label('Pause' if state['running'] else 'Start')
        preset_b.set_label(f'{PRESETS[state["preset"]][0]} / {PRESETS[state["preset"]][1]}')
        d = state['day']
        foot.set_text(f'TODAY  {d["count"]} sessions · {d["minutes"]} min')
        ring.queue_draw()

    def switch_mode(next_mode=None):
        state['mode'] = next_mode or ('break' if state['mode'] == 'work' else 'work')
        state['remaining'] = total_for(state['mode'])
        state['running'] = False

    def complete():
        beep()
        if state['mode'] == 'work':
            state['day'] = load_day()
            state['day']['count'] += 1
            state['day']['minutes'] += PRESETS[state['preset']][0]
            save_day(state['day'])
            switch_mode('break')
        else:
            switch_mode('work')
        publish()
        refresh()

    def tick():
        if state['running']:
            state['remaining'] = state['deadline'] - time.monotonic()
            if state['remaining'] <= 0:
                complete()
        refresh()
        return True

    def toggle(*_):
        if state['running']:
            state['remaining'] = max(0.0, state['deadline'] - time.monotonic())
            state['running'] = False
        else:
            if state['remaining'] <= 0:
                state['remaining'] = total_for(state['mode'])
            state['deadline'] = time.monotonic() + state['remaining']
            state['running'] = True
        publish()
        refresh()

    def reset(*_):
        state['running'] = False
        state['remaining'] = total_for(state['mode'])
        publish()
        refresh()

    def skip(*_):
        switch_mode()
        publish()
        refresh()

    def cycle(*_):
        state['preset'] = (state['preset'] + 1) % len(PRESETS)
        state['running'] = False
        state['remaining'] = total_for(state['mode'])
        publish()
        refresh()

    start_b.connect('clicked', toggle)
    reset_b.connect('clicked', reset)
    skip_b.connect('clicked', skip)
    preset_b.connect('clicked', cycle)

    key = Gtk.EventControllerKey()

    def on_key(_c, keyval, _code, _state):
        if keyval == Gdk.KEY_space:
            toggle()
            return True
        if keyval in (Gdk.KEY_r, Gdk.KEY_R):
            reset()
            return True
        return False

    key.connect('key-pressed', on_key)
    card.win.add_controller(key)

    refresh()
    GLib.timeout_add(250, tick)
    loop = GLib.MainLoop()
    card.present(loop)


if __name__ == '__main__':
    main()
