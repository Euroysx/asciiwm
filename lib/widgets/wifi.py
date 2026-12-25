#!/usr/bin/python3
"""Nearby networks: join, leave, switch the radio. Passwords go to NetworkManager through a pipe."""
import time

from kit import Card, GLib, Gtk, Poll, buttons, clipped, dl, empty, label, row, scrolling
import lang
from desktop_data import address, known_networks, wifi, wifi_join, wifi_leave, wifi_power

card = Card('wifi', 'AWM   /   CONNECTIVITY', 'Wi-Fi', dl.WIDGET_SIZES['wifi'], close_escape=True)
net, known, wanted, armed, hold = None, set(), None, 0, 0

head = row(8)
state = clipped('Looking for networks…', 'small')
head.append(state)
power = Gtk.Switch(valign=Gtk.Align.CENTER, tooltip_text='Wi-Fi on or off')
head.append(power)
card.body.append(head)
bar, actions = buttons(('Search again', lambda: work(lambda: wifi(rescan=True) and None, 'Searching…')),
                       ('Disconnect', lambda: leave()))
card.body.append(bar)
ask = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
prompt = clipped('', 'small')
secret = Gtk.PasswordEntry(show_peek_icon=True, hexpand=True)
secret.connect('activate', lambda _: join(wanted, secret.get_text()))
line = row(6)
line.append(secret)
for text, act, css in (('Connect', lambda _: join(wanted, secret.get_text()), 'primary'), ('Cancel', lambda _: cancel(), 'ghost')):
    b = Gtk.Button(label=text, css_classes=[css])
    b.connect('clicked', act)
    line.append(b)
ask.append(prompt)
ask.append(line)
card.body.append(ask)
items = scrolling(card)
status = clipped('', 'small')
card.body.append(status)


def say(text):
    """Keep a result on screen for a while instead of the summary."""
    global hold
    hold = time.monotonic() + 8
    status.set_text(text)


def work(job, text):
    """`job` returns None, or a sentence to show."""
    say(text)
    bar.set_sensitive(False)
    poll.tick(lambda: (job(),))


def cancel():
    global wanted
    wanted = None
    secret.set_text('')
    ask.set_visible(False)


def pick(n):
    global wanted
    if n['active']:
        return
    if n['enterprise'] and n['ssid'] not in known:
        say('This one needs a company login. Add it in your network settings first.')
    elif n['secure'] and n['ssid'] not in known:
        wanted = n['ssid']
        prompt.set_text(f'Password for {wanted}')
        secret.set_text('')
        ask.set_visible(True)
        secret.grab_focus()
    else:
        join(n['ssid'])


def join(ssid, password=None):
    if password is not None and not 8 <= len(password) <= 63:
        say('Wi-Fi passwords have 8 to 63 characters')
        return

    def job():
        why = wifi_join(ssid, password)
        if why == 'password':
            return 'Wrong password' if password else f'{ssid} needs its password again'
        return why or f'Connected to {ssid}'
    if password:
        cancel()
    work(job, f'Connecting to {ssid}…')


def confirmed(text):
    global armed
    if time.monotonic() < armed:
        armed = 0
        return True
    armed = time.monotonic() + 4
    say(text)
    return False


def leave():
    if confirmed('Click Disconnect again to go offline'):
        work(lambda: 'Disconnected' if wifi_leave() else 'Could not disconnect', 'Disconnecting…')


def flip(_, on):
    if net is None or on == net['on']:
        return False
    if not on and any(n['active'] for n in net['networks']) and not confirmed('Switch it off again to go offline'):
        GLib.idle_add(lambda: power.set_active(True) and False)
        return True
    work(lambda: None if wifi_power(on) else 'Could not change Wi-Fi', 'Switching Wi-Fi…')
    return False


def render():
    empty(items)
    for n in (net or {}).get('networks', [])[:30]:
        level = Gtk.LevelBar(min_value=0, max_value=100, value=n['signal'], valign=Gtk.Align.CENTER)
        level.set_size_request(38, 5)
        inner = row(10)
        inner.append(level)
        inner.append(clipped(lang.own(n['ssid'])))
        inner.append(label('connected' if n['active'] else 'saved' if n['ssid'] in known else
                           'password' if n['secure'] else 'open', 'small', 1))
        b = Gtk.Button(child=inner, css_classes=['primary'] if n['active'] else [],
                       tooltip_text=f'{n["ssid"]} · signal {n["signal"]}%' + ('' if n['active'] else ' · click to connect'))
        b.connect('clicked', lambda _, n=n: pick(n))
        items.append(b)


def read():
    return wifi(), known_networks(), address()


def draw(data, done):
    global net, known
    changed = data[:2] != (net, known)
    net, known, where = data
    bar.set_sensitive(bool(net and net['on']))
    if done and done[0]:
        say(done[0])
    elif done:
        say('')
    if net is None:
        state.set_text('No Wi-Fi adapter, or NetworkManager is not running')
        power.set_sensitive(False)
        return
    dl.show_switch(power, net['on'])
    active = next((n for n in net['networks'] if n['active']), None)
    actions[1].set_sensitive(bool(active))
    state.set_text(lang.own(f'{active["ssid"]} · {active["signal"]}%') if active else 'Not connected' if net['on'] else 'Wi-Fi is off')
    if time.monotonic() > hold:
        status.set_text(f'{len(net["networks"])} networks' + (f' · {where[0]} on {where[1]}' if where else ' · offline'))
    # Rows stay put under the pointer, so a click never lands on another network.
    if changed and (done or not hover.contains_pointer() or not items.get_first_child()):
        render()


hover = Gtk.EventControllerMotion()
items.get_ancestor(Gtk.ScrolledWindow).add_controller(hover)
power.connect('state-set', flip)
poll = Poll(5, read, draw)
card.present(GLib.MainLoop())
