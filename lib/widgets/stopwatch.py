#!/usr/bin/python3
"""Elapsed time and lap splits. Resume even after closing the card."""
import time
from pathlib import Path
from kit import Card, GLib, Gtk, dl, label, row
from extra_models import Watch, elapsed_text

card = Card('stopwatch', 'CASTLE   /   SPLITS', 'Stopwatch', dl.WIDGET_SIZES['stopwatch'], close_escape=True)
path = dl.castle_state() / 'stopwatch.json'
try:
    boot = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
except OSError:
    boot = None


def now():
    return time.clock_gettime_ns(time.CLOCK_BOOTTIME) // 1_000_000


watch = Watch(dl.read_json(path, {}), boot, now())
face = label('', 'big', .5)
face.add_css_class('mono')
card.body.append(face)
controls = row(6)
controls.set_homogeneous(True)
card.body.append(controls)
start = Gtk.Button(css_classes=['primary'])
lap = Gtk.Button(label='Lap')
reset = Gtk.Button(label='Reset')
for b in (start, lap, reset):
    controls.append(b)
card.body.append(Gtk.Separator())
summary = label('', 'small', .5)
card.body.append(summary)
lines = [label('', 'mono', .5) for i in range(5)]
for line in lines:
    card.body.append(line)
timer = None


def tick():
    face.set_text(elapsed_text(watch.elapsed(now())))
    return True


def display():
    global timer
    running = watch.start is not None
    if running and not timer:
        timer = GLib.timeout_add(50, tick)
    elif not running and timer:
        GLib.source_remove(timer)
        timer = None
    tick()
    start.set_label('Pause' if running else 'Resume' if watch.base else 'Start')
    lap.set_sensitive(running)
    reset.set_sensitive(not running and bool(watch.base or watch.laps))
    n = len(watch.laps)
    summary.set_text(f'{n} laps    ·    Split    /    Total' if n else 'Press Lap to record a split')
    for i, line in enumerate(lines):
        j = n - i - 1
        if j < 0:
            line.set_text('')
        else:
            total = watch.laps[j]
            split = total - (watch.laps[j-1] if j else 0)
            line.set_text(f'{j+1:02d}    {elapsed_text(split)}   {elapsed_text(total)}')


def update(button):
    global watch
    if button == start:
        watch.toggle(now())
    elif button == lap:
        watch.lap(now())
    elif watch.start is None:
        watch = Watch({}, boot, now())
    dl.write_json(path, watch.snapshot())
    display()


for b in (start, lap, reset):
    b.connect('clicked', update)
display()
card.present(GLib.MainLoop())
