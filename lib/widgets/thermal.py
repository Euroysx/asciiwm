#!/usr/bin/python3
from kit import Card, GLib, Gtk, Poll, dl, label, row
from desktop_data import gpu, sensors

card = Card('thermal', 'CASTLE   /   HARDWARE', 'Thermals & power', dl.WIDGET_SIZES['thermal'], close_escape=True)


def line(name):
    box = row()
    text = label(name, 'tiny')
    text.set_hexpand(True)
    value = label('—', 'title', 1)
    box.append(text)
    box.append(value)
    card.body.append(box)
    return value


cpu, ssd = line('CPU PACKAGE'), line('SSD · HOTTEST')
card.body.append(Gtk.Separator())
model = label('NVIDIA', 'tiny')
card.body.append(model)
temp = line('GPU')
load = Gtk.ProgressBar()
card.body.append(load)
vram = line('VRAM')
mem = Gtk.ProgressBar()
card.body.append(mem)
card.body.append(Gtk.Separator())
battery = line('BATTERY')
health = label('', 'small')
card.body.append(health)


def draw(data, _):
    stats, (name, graphics) = data
    for lab, key in [(cpu, 'CPU'), (ssd, 'SSD')]:
        lab.set_text(f'{stats[key]:.0f} °C' if key in stats else '—')
    model.set_text(name.upper())
    if graphics:
        usage, used, total, t, power = graphics
        watts = '' if 'N/A' in power else f'   {power} W'
        temp.set_text(f'{usage:.0f}%   {t:.0f} °C{watts}')
        load.set_fraction(min(1, usage / 100))
        vram.set_text(f'{used/1024:.1f} / {total/1024:.1f} GiB')
        mem.set_fraction(min(1, used/max(1, total)))
    else:
        temp.set_text('Asleep' if name == 'Sleeping' else '—')
        vram.set_text('—')
        mem.set_fraction(0)
        load.set_fraction(0)
    bat = stats.get('battery')
    battery.set_text(f'{bat[0]}% · {bat[1]}' if bat else '—')
    health.set_text(f"Full capacity: {stats['health']}% of design" if 'health' in stats else '')


poll = Poll(4, lambda: (sensors(), gpu()), draw)
card.present(GLib.MainLoop())
