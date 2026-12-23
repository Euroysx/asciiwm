#!/usr/bin/python3
from kit import Card, GLib, Gtk, Poll, buttons, dl, label, row
from desktop_data import change, controls

card = Card('quick', 'CASTLE   /   DEVICE', 'Quick controls', dl.WIDGET_SIZES['quick'], close_escape=True)


def meter(title):
    head = row()
    name = label(title, 'tiny')
    name.set_hexpand(True)
    text = label('—', 'title', 1)
    head.append(name)
    head.append(text)
    bar = Gtk.ProgressBar()
    card.body.append(head)
    card.body.append(bar)
    return text, bar


mute_targets = {}


def do(key):
    # Send the action shown, even if a hardware mute key changed the device.
    desired = mute_targets.get(key)
    poll.tick(lambda: change(key, desired))


speaker, volume = meter('SPEAKERS')
box, sound = buttons(('−5%', lambda: do('quieter')), ('Mute', lambda: do('speaker')), ('+5%', lambda: do('louder')))
card.body.append(box)
mic = Gtk.Button(label='Microphone')
mic.connect('clicked', lambda _: do('mic'))
card.body.append(mic)
card.body.append(Gtk.Separator())
screen, brightness = meter('DISPLAY')
box, light = buttons(('Dim −5%', lambda: do('dimmer')), ('Brighten +5%', lambda: do('brighter')))
card.body.append(box)
status = label('', 'small', .5)
card.body.append(status)


def draw(data, ok):
    out, source, level = data
    mute_targets['speaker'] = not out[1] if out else None
    mute_targets['mic'] = not source[1] if source else None
    speaker.set_text(('Muted · ' if out[1] else '') + f'{out[0]}%' if out else 'Unavailable')
    volume.set_fraction(min(1, out[0]/100) if out else 0)
    sound[1].set_label('Unmute' if out and out[1] else 'Mute')
    for button in sound:
        button.set_sensitive(out is not None)
    mic.set_label(('Mic muted  ·  Unmute' if source[1] else 'Mic on  ·  Mute') if source else 'Mic unavailable')
    mic.set_sensitive(source is not None)
    screen.set_text(f'{level}%' if level is not None else 'Unavailable')
    brightness.set_fraction(min(1, level/100) if level is not None else 0)
    for button in light:
        button.set_sensitive(level is not None)
    if ok is False:
        status.set_text('Change failed · check device permissions')
    elif ok or not status.get_text():
        status.set_text('System controls · changes affect all apps')


poll = Poll(3, controls, draw)
card.present(GLib.MainLoop())