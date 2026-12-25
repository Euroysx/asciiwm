#!/usr/bin/python3
from kit import Card, GLib, Gtk, Poll, clipped, label, row, dl, scrolling, empty
import lang
from gadgets import adjust, streams

card = Card('mixer', 'AWM   /   AUDIO', 'App mixer', dl.WIDGET_SIZES['mixer'], close_escape=True)
items = scrolling(card)
status = clipped('Looking for audio streams…', 'small')
card.body.append(status)
controls = {}


def change(key, action):
    poll.tick(lambda: adjust(key, action))


def draw(data, ok):
    values = data or {}
    if list(values) != list(controls):
        empty(items)
        controls.clear()
        for key in values:
            line = row(4)
            line.append(clipped(lang.own(f'{key[-1]}  ·  #{key[0]}'), 'small'))
            volume = label('', 'mono')
            line.append(volume)
            items.append(line)
            bar = Gtk.ProgressBar()
            items.append(bar)
            line = row(5)
            line.set_homogeneous(True)
            for text, action in [('−5%', -5), ('Mute', None), ('+5%', 5)]:
                button = Gtk.Button(label=text)
                if action is None:
                    mute = button
                button.connect('clicked', lambda b, k=key, a=action: change(k, a or b.get_label()))
                line.append(button)
            items.append(line)
            items.append(Gtk.Separator())
            controls[key] = volume, bar, mute
    for key, (level, muted) in values.items():
        volume, bar, mute = controls[key]
        volume.set_text(('Muted  ' if muted else '')+f'{level}%')
        bar.set_fraction(min(1, level/100))
        mute.set_label('Unmute' if muted else 'Mute')
    if ok is False:
        status.set_text('Stream changed or control unavailable')
    elif data is None:
        status.set_text('Requires pactl and a running Pulse server')
    else:
        status.set_text('Each stream has its own level' if values else 'Start playback in an app to see it here')


poll = Poll(2, streams, draw)
card.present(GLib.MainLoop())
