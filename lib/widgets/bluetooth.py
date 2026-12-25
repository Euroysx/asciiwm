#!/usr/bin/python3
"""Paired devices with their battery, plus pairing for devices that need no code."""
from kit import Card, GLib, Gtk, Poll, buttons, clipped, dl, empty, label, row, scrolling
import lang
from desktop_data import bluetooth, bt_connect, bt_pair, bt_power, bt_scan

card = Card('bluetooth', 'AWM   /   CONNECTIVITY', 'Bluetooth', dl.WIDGET_SIZES['bluetooth'], close_escape=True)
now, nearby, shown = None, [], None

head = row(8)
state = clipped('Checking…', 'small')
head.append(state)
power = Gtk.Switch(valign=Gtk.Align.CENTER, tooltip_text='Bluetooth on or off')
head.append(power)
card.body.append(head)
bar, actions = buttons(('Find new devices', lambda: scan()))
card.body.append(bar)
items = scrolling(card)
status = clipped('', 'small')
card.body.append(status)


def work(job, text):
    status.set_text(text)
    card.body.set_sensitive(False)
    poll.tick(lambda: (job(),))


def scan():
    def job():
        global nearby
        nearby = bt_scan()
        return f'{len(nearby)} new device' + 's'*(len(nearby) != 1) + ' found' if nearby else \
            'Nothing new. Put the device in pairing mode and try again.'
    work(job, 'Searching for 8 seconds…')


def link(d):
    on = not d['connected']
    work(lambda: f'{d["name"]} ' + ('connected' if on else 'disconnected') if bt_connect(d['mac'], on) else
         f'{d["name"]} did not answer', ('Connecting to ' if on else 'Disconnecting ') + d['name'] + '…')


def pair(d):
    def job():
        if not bt_pair(d['mac']):
            return f'{d["name"]} could not be paired. If it shows a code, pair it in your system settings.'
        nearby[:] = [n for n in nearby if n['mac'] != d['mac']]
        return f'{d["name"]} is paired'
    work(job, f'Pairing with {d["name"]}…')


def flip(_, on):
    if now and on != now['on']:
        work(lambda: '' if bt_power(on) else 'Could not change Bluetooth', 'Switching Bluetooth…')
    return False


def entry(d, note, verb, action, lit=False):
    line = row(8)
    text = clipped(lang.own(d['name']))
    text.set_tooltip_text(lang.own(d['name']))
    line.append(text)
    if note:
        line.append(label(note, 'small', 1))
    b = Gtk.Button(label=verb, css_classes=['primary'] if lit else [])
    b.connect('clicked', lambda _: action(d))
    line.append(b)
    items.append(line)


def render():
    empty(items)
    if not now or not now['on']:
        return
    for d in now['devices']:
        entry(d, f'{d["battery"]}%' if d['battery'] is not None else '', 'Disconnect' if d['connected'] else 'Connect',
              link, d['connected'])
    if nearby:
        items.append(label('Nearby', 'small'))
    for d in nearby[:12]:
        entry(d, '', 'Pair', pair)
    if not now['devices'] and not nearby:
        items.append(label('No devices yet. Put one in pairing mode, then search.', 'dim', wrap=True))


def draw(data, done):
    global now, shown
    now = data
    card.body.set_sensitive(True)
    if done:
        status.set_text(done[0])
    if now is None:
        state.set_text('No Bluetooth adapter found')
        power.set_sensitive(False)
        actions[0].set_sensitive(False)
        return
    dl.show_switch(power, now['on'])
    actions[0].set_sensitive(now['on'])
    n = sum(d['connected'] for d in now['devices'])
    state.set_text(f'{n} connected · {len(now["devices"])} paired' if now['on'] else 'Bluetooth is off')
    if (now, nearby) != shown:
        shown = now, list(nearby)
        render()


power.connect('state-set', flip)
poll = Poll(5, bluetooth, draw)
card.present(GLib.MainLoop())
