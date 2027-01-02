#!/usr/bin/python3
import time

from kit import Card, GLib, Gtk, Poll, dl, empty, label, row
import gpu_wake
from desktop_data import Graphics, sensors

card = Card('thermal', 'AWM   /   HARDWARE', 'Thermals & power', dl.WIDGET_SIZES['thermal'], close_escape=True)


def line(name, where=None):
    box = row()
    text = label(name, 'tiny')
    text.set_hexpand(True)
    value = label('—', 'title', 1)
    box.append(text)
    box.append(value)
    (where or card.body).append(box)
    return value


cpu, ssd = line('CPU PACKAGE'), line('SSD · HOTTEST')
card.body.append(Gtk.Separator())
boards = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
card.body.append(boards)
if gpu_wake.devices() or gpu_wake.enabled():
    box = row()
    title = label(gpu_wake.TITLE)
    title.set_hexpand(True)
    box.append(title)
    wake = Gtk.Switch(valign=Gtk.Align.CENTER)
    box.append(wake)
    card.body.append(box)
    note = label(gpu_wake.TIP, 'small', wrap=True)
    card.body.append(note)

    def sync_wake():
        with wake.handler_block(handler):
            dl.show_switch(wake, gpu_wake.enabled())
        note.set_text(gpu_wake.message())
        return True

    def toggle_wake(w, _):
        gpu_wake.toggle(w.get_active())
        GLib.timeout_add(950, lambda: not poll.tick())

    handler = wake.connect('notify::active', toggle_wake)
    sync_wake()
    GLib.timeout_add_seconds(1, sync_wake)
card.body.append(Gtk.Separator())
battery = line('BATTERY')
health = label('', 'small')
card.body.append(health)


def bar(part):
    b = Gtk.ProgressBar()
    b.set_fraction(max(0, min(1, part)))
    boards.append(b)


def draw_boards(cards):
    empty(boards)
    if not cards:
        boards.append(label('NO GRAPHICS CARD FOUND', 'tiny'))
    for c in cards:
        value = line(c['name'].upper(), boards)
        if c['asleep']:
            value.set_text('Asleep')
            continue
        value.set_text('   '.join(filter(None, ('—' if c['busy'] is None else f"{c['busy']*100:.0f}%",
                                                c['heat'] and f"{c['heat']:.0f} °C", c['watts'] and f"{c['watts']:.0f} W"))))
        bar(c['busy'] or 0)
        if c['vram']:
            used, total = c['vram']
            line('VIDEO MEMORY', boards).set_text(f'{used/1024:.1f} / {total/1024:.1f} GiB')
            bar(used/total)


def draw(data, _):
    stats, cards = data
    for lab, key in [(cpu, 'CPU'), (ssd, 'SSD')]:
        lab.set_text(f'{stats[key]:.0f} °C' if key in stats else '—')
    draw_boards(cards)
    bat = stats.get('battery')
    battery.set_text(f'{bat[0]}% · {bat[1]}' if bat else '—')
    health.set_text(f"Full capacity: {stats['health']}% of design" if 'health' in stats else '')


graphics = Graphics()


def measure():
    if graphics.scanned is None:
        graphics.look(time.monotonic(), patient=gpu_wake.status() == 'idle')
        time.sleep(.7)
    return sensors(), graphics.look(time.monotonic(), patient=gpu_wake.status() == 'idle')


poll = Poll(4, measure, draw)
card.present(GLib.MainLoop())
