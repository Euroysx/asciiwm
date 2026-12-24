#!/usr/bin/python3
import time

from kit import Card, GLib, Gtk, Poll, dl, empty, label, row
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
    if graphics.scanned is None:  # most cards are measured from one look to the next
        graphics.look(time.monotonic(), patient=False)
        time.sleep(.7)
    return sensors(), graphics.look(time.monotonic(), patient=False)


poll = Poll(4, measure, draw)
card.present(GLib.MainLoop())
