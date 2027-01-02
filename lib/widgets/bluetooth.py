#!/usr/bin/python3
"""Paired devices with their battery and options, pairing with or without a code, and this PC as others see it."""
from pathlib import Path
import re

from kit import Card, GLib, Gtk, clipped, dl, empty, label, row
import bt_charge
import bt_data as bt
import lang
from desktop_data import bluetooth, bt_connect, bt_pair, bt_power, bt_scan
from pages import Pages, choose_file, even, field, pick, set_switch, swap, title, toggle

card = Card('bluetooth', 'AWM   /   CONNECTIVITY', 'Bluetooth', dl.WIDGET_SIZES['bluetooth'])
pages = Pages(card)
now, nearby, shown, chosen, heard = None, [], None, None, None
WHY = {'code': 'The code did not match', 'cancelled': 'Pairing was cancelled', 'silent': 'It did not answer. Put it in pairing mode and try again.',
       'failed': 'Pairing did not work. Put it in pairing mode and try again.'}


def work(job, text):
    pages.work(job, text)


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
    ready = agent.start()

    def job():
        why = bt.pair(d['mac']) if ready else 'unknown'
        if why == 'unknown':
            why = None if bt_pair(d['mac']) else 'failed'
        if why:
            return WHY[why]
        nearby[:] = [n for n in nearby if n['mac'] != d['mac']]
        return f'{d["name"]} is paired'
    pages.work(job, f'Pairing with {d["name"]}…', lambda _: hide())


def flip(on):
    work(lambda: None if bt_power(on) else 'Could not change Bluetooth', 'Switching Bluetooth…')


def entry(d, note, verb, action, lit=False, more=False):
    line = row(8)
    text = clipped(lang.own(d['name']))
    text.set_tooltip_text(lang.own(d['name']))
    line.append(text)
    if note:
        line.append(label(note, 'small', 1))
    swap(line, verb, lambda: action(d), ['primary'] if lit else [])
    if more:
        swap(line, '…', lambda: options(d)).set_tooltip_text('Options')
    items.append(line)


def render():
    empty(items)
    if not now or not now['on']:
        return
    for d in now['devices']:
        entry(d, f'{d["battery"]}%' if d['battery'] is not None else '', 'Disconnect' if d['connected'] else 'Connect',
              link, d['connected'], True)
    if nearby:
        items.append(label('Nearby', 'small'))
    for d in nearby[:12]:
        entry(d, '', 'Pair', pair)
    if not now['devices'] and not nearby:
        items.append(label('No devices yet. Put one in pairing mode, then search.', 'dim', wrap=True))


def draw(data, _done):
    global now, shown
    now = data
    power.set_sensitive(now is not None)
    actions[0].set_sensitive(bool(now and now['on']))
    if now is None:
        state.set_text('No Bluetooth adapter found')
        return
    set_switch(power, now['on'])
    n = sum(d['connected'] for d in now['devices'])
    state.set_text(f'{n} connected · {len(now["devices"])} paired' if now['on'] else 'Bluetooth is off')
    pages.note('')
    if (now, nearby) != shown:
        shown = now, list(nearby)
        render()


question = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
words = label('', '', wrap=True)
question.append(words)
digits = label('', 'mid', .5)
question.append(digits)
reply = row(6)
typed = field(reply, 'Code', lambda: agree())
yes = swap(reply, 'Yes', lambda: agree(), ['primary'])
no = swap(reply, 'No', lambda: heard and heard(None))
question.append(reply)
card.body.insert_child_after(question, pages.bar)


def asked(kind, name, code, answer):
    global heard
    heard = answer
    words.set_text({'type': f'Type this code on {name}, then Enter', 'enter': f'Type the code that {name} shows. Often it is 0000',
                    'same': f'Does {name} show the same code?', 'allow': f'Let {name} connect to this PC?'}[kind])
    digits.set_text(code)
    digits.set_visible(bool(code))
    typed.set_text('')
    typed.set_visible(kind == 'enter')
    reply.set_visible(kind != 'type')
    yes.set_label('OK' if kind == 'enter' else 'Yes')
    question.set_visible(True)
    if kind == 'enter':
        typed.grab_focus()


def agree():
    if heard:
        heard(typed.get_text() if typed.get_visible() else True)


def hide():
    global heard
    heard = None
    question.set_visible(False)


agent = bt.Agent(asked, hide)
head, items = pages.page('devices', 'Devices', bluetooth, draw)
top = row(8)
state = clipped('Checking…', 'small')
top.append(state)
power = Gtk.Switch(valign=Gtk.Align.CENTER, tooltip_text='Bluetooth on or off')
power.known = None
power.connect('state-set', lambda _, on: power.known is not None and on != power.known and flip(on) or False)
top.append(power)
head.append(top)
bar, actions = even(('Find new devices', scan))
head.append(bar)


def options(d):
    global chosen
    chosen = d
    called.touched = False
    pages.go('device', lang.own(d['name']))


def read_device():
    d = chosen
    about = bt.device(d['mac'])[1]
    return d, about, bt.modes(d['mac']), bt_charge.reading(d['mac'], about, about.get('Battery'))


def codec(name):
    kind = 'Music' if name[0].startswith('a2dp') else 'Calls, with its microphone' if name[0].startswith('head') else name[1]
    m = re.search(r'codec ([\w-]+)', name[1])
    return kind, m[1] if m else ''


def draw_device(data, _done):
    d, about, modes, (switch, battery, _) = data
    if d is not chosen:
        return
    set_switch(trusted, about.get('Trusted', False))
    set_switch(blocked, about.get('Blocked', False))
    for w in (trusted.row, blocked.row, naming):
        w.set_sensitive(bool(about))
    charge.row.set_visible(switch is not None)
    set_switch(charge, bool(switch))
    files.set_visible(bool(about) and bt.takes_files(about))
    if not called.touched:
        called.touched = True
        called.set_text(about.get('Alias', d['name']))
    if modes != sounds.modes:
        sounds.modes = modes
        empty(sounds)
        if modes:
            title(sounds, 'SOUND')
        for mode in modes:
            kind, name = codec(mode)
            pick(sounds, kind, lang.own(name), lambda mode=mode: listen(mode[0]), lang.own(mode[1]), mode[2])
    pages.note(lang.own(d['mac'] + (f' · {battery}%' if battery is not None and switch is not False else '')))


def listen(mode):
    work(lambda d=chosen: None if bt.sound(d['mac'], mode) else 'The device cannot do that now', 'Switching…')


def block(on):
    if on and not pages.sure('block', 'Switch it on again to block this device'):
        GLib.idle_add(lambda: blocked.set_active(False) and False)
        return
    work(lambda d=chosen: None if bt.block(d['mac'], on) else 'Could not change this device', 'Saving…')


def call_it():
    name = called.get_text().strip()
    called.touched = False
    work(lambda d=chosen: 'Saved' if bt.rename(d['mac'], name) else 'Could not change this device', 'Saving…')


def send_file():
    def got(path):
        name = Path(path).name

        def progress(part):
            GLib.idle_add(lambda: pages.say(f'Sending {name}… {part*100:.0f}%', 60) and False)
        work(lambda d=chosen: bt.send(d['mac'], path, progress) or f'{name} arrived', f'Sending {name}. Accept it on the other device.')
    choose_file(card, got)


def drop():
    if pages.sure('remove', 'Click Remove again. You have to pair it again to use it.'):
        pages.work(lambda d=chosen: None if bt.remove(d['mac']) else 'Could not change this device', 'Removing…',
                   lambda said: said or pages.go('devices'))


_, body = pages.page('device', None, read_device, draw_device, 'devices')
trusted = toggle(body, 'Connect by itself', 'It may connect whenever it is switched on nearby',
                 lambda on: work(lambda d=chosen: None if bt.trust(d['mac'], on) else 'Could not change this device', 'Saving…'))
charge = toggle(body, 'Show battery level', 'Its charge, on the bar and in this card',
                lambda on: work(lambda d=chosen: bt_charge.choose(d['mac'], on), 'Saving…'))
charge.row.set_visible(False)
sounds = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
sounds.modes = None
body.append(sounds)
title(body, 'NAME')
naming = row(6)
called = field(naming, 'Empty brings back its own name', call_it)
swap(naming, 'Save', call_it)
body.append(naming)
files = swap(body, 'Send a file…', send_file)
blocked = toggle(body, 'Block this device', 'It cannot connect to this PC any more', block)
swap(body, 'Remove', drop)


def read_pc():
    return bt.adapter()


def draw_pc(data, _done):
    path, about = data
    for w in (visible.row, own_name.get_parent()):
        w.set_sensitive(bool(path) and bool(about.get('Powered')))
    set_switch(visible, about.get('Discoverable', False))
    if not own_name.touched and path:
        own_name.touched = True
        own_name.set_text(about.get('Alias', ''))
    pages.note(lang.own(about.get('Address', '')) if path else 'No Bluetooth adapter found')


def show_pc(on):
    if on and not agent.start(True):
        pages.say('Could not change Bluetooth')
    work(lambda: ('Others can find this PC for 3 minutes. Keep this card open.' if on else None) if bt.visible(on) else 'Could not change Bluetooth',
         'Switching Bluetooth…')


def name_pc():
    name = own_name.get_text().strip()
    if not name:
        pages.say('Type a name first')
        return
    own_name.touched = False
    work(lambda: 'Saved' if bt.call_me(name) else 'Could not change Bluetooth', 'Saving…')


_, body = pages.page('pc', 'This PC', read_pc, draw_pc)
visible = toggle(body, 'Visible to other devices', 'Phones and other PCs can find this PC and ask to pair', show_pc)
title(body, 'NAME OTHERS SEE')
line = row(6)
own_name = field(line, 'Name of this PC', name_pc)
own_name.touched = False
swap(line, 'Save', name_pc)
body.append(line)


def leave(*_):
    agent.stop()
    if visible.known:
        bt.visible(False)
    return False


card.win.connect('close-request', leave)
pages.run('devices')
