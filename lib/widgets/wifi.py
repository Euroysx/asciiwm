#!/usr/bin/python3
"""Networks nearby and their options, VPNs, DNS and the rest of the connection."""
import cairo

from kit import Card, GLib, Gtk, clipped, dl, empty, label, row
from gadgets import copy
import lang
import net_data as nd
from desktop_data import address, known_networks, wifi, wifi_join, wifi_leave, wifi_power
from net_pages import DnsPage, MorePage, VpnPage
from pages import Pages, even, field, light, pick, set_switch, swap, title, toggle

card = Card('wifi', 'AWM   /   CONNECTIVITY', 'Network', dl.WIDGET_SIZES['wifi'])
pages = Pages(card)
net, known, saved, wires, wanted, chosen, shown = None, set(), {}, [], None, None, None


def read():
    names = nd.saved()
    return wifi(), known_networks() | set(names), names, nd.cables(), address()


def work(job, text):
    pages.work(job, text)


def cancel():
    global wanted
    wanted = None
    secret.set_text('')
    ask.set_visible(False)


def pick_network(n):
    global wanted
    if n['active']:
        options(saved.get(n['ssid']))
    elif n['enterprise'] and n['ssid'] not in known:
        pages.say('This one needs a company login. Add it in your network settings first.')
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
        pages.say('Wi-Fi passwords have 8 to 63 characters')
        return

    def job():
        why = wifi_join(ssid, password)
        if why == 'password':
            return 'Wrong password' if password else f'{ssid} needs its password again'
        return why or f'Connected to {ssid}'
    if password:
        cancel()
    work(job, f'Connecting to {ssid}…')


def leave():
    if pages.sure('leave', 'Click Disconnect again to go offline'):
        work(lambda: 'Disconnected' if wifi_leave() else 'Could not disconnect', 'Disconnecting…')


def flip(on):
    if not on and any(n['active'] for n in net['networks']) and not pages.sure('radio', 'Switch it off again to go offline'):
        GLib.idle_add(lambda: power.set_active(True) and False)
        return
    work(lambda: None if wifi_power(on) else 'Could not change Wi-Fi', 'Switching Wi-Fi…')


def wire(c):
    if c['active'] and c['uuid']:
        options(next((p for p in nd.profiles() if p['uuid'] == c['uuid']), None))
    else:
        work(lambda: None if nd.cable(c['device'], True) else 'Could not connect', 'Connecting…')


def render():
    empty(items)
    for c in wires:
        pick(items, 'Cable', 'connected' if c['active'] else 'not connected', lambda c=c: wire(c), lang.own(c['name'] or c['device']), c['active'])
    for n in (net or {}).get('networks', [])[:30]:
        inner = row(10)
        level = Gtk.LevelBar(min_value=0, max_value=100, value=n['signal'], valign=Gtk.Align.CENTER)
        level.set_size_request(38, 5)
        inner.append(level)
        inner.append(clipped(lang.own(n['ssid'])))
        inner.append(label('connected' if n['active'] else 'saved' if n['ssid'] in known else
                           'password' if n['secure'] else 'open', 'small', 1))
        b = Gtk.Button(child=inner, css_classes=['primary'] if n['active'] else [], hexpand=True,
                       tooltip_text=f'{n["ssid"]} · signal {n["signal"]}%' + ('' if n['active'] else ' · click to connect'))
        b.connect('clicked', lambda _, n=n: pick_network(n))
        whole = row(6)
        whole.append(b)
        if n['ssid'] in saved:
            swap(whole, '…', lambda n=n: options(saved.get(n['ssid']))).set_tooltip_text('Options')
        items.append(whole)
    if net and net['on']:
        pick(items, 'Hidden network…', '', lambda: pages.go('hidden', 'Hidden network'))


def draw(data, done):
    global net, known, saved, wires, shown
    net, known, saved, wires, where = data
    bar.set_sensitive(bool(net and net['on']))
    power.set_sensitive(net is not None)
    if net is None:
        state.set_text('No Wi-Fi adapter, or NetworkManager is not running')
    else:
        set_switch(power, net['on'])
        active = next((n for n in net['networks'] if n['active']), None)
        actions[1].set_sensitive(bool(active))
        state.set_text(lang.own(f'{active["ssid"]} · {active["signal"]}%') if active else 'Not connected' if net['on'] else 'Wi-Fi is off')
        pages.note(f'{len(net["networks"])} networks' + (f' · {where[0]} on {where[1]}' if where else ' · offline'))
    if data[:4] != shown and (done or not hover.contains_pointer() or not items.get_first_child()):
        shown = data[:4]
        render()


head, items = pages.page('wifi', 'Wi-Fi', read, draw)
top = row(8)
state = clipped('Looking for networks…', 'small')
top.append(state)
power = Gtk.Switch(valign=Gtk.Align.CENTER, tooltip_text='Wi-Fi on or off')
power.known = None
power.connect('state-set', lambda _, on: power.known is not None and on != power.known and flip(on) or False)
top.append(power)
head.append(top)
bar, actions = even(('Search again', lambda: work(lambda: wifi(rescan=True) and None, 'Searching…')),
                       ('Disconnect', leave))
head.append(bar)
ask = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
prompt = clipped('', 'small')
ask.append(prompt)
reply = row(6)
secret = field(reply, 'Password', lambda: join(wanted, secret.get_text()), secret=True)
swap(reply, 'Connect', lambda: join(wanted, secret.get_text()), ['primary'])
swap(reply, 'Cancel', cancel, ['ghost'])
ask.append(reply)
head.append(ask)
hover = Gtk.EventControllerMotion()
pages.all['wifi']['panel'].add_controller(hover)


KEYS = ('connection.autoconnect', 'connection.metered', 'ipv4.method', 'ipv4.addresses', 'ipv4.gateway')
fixed = False


def options(p):
    global chosen, fixed
    if not p:
        pages.say('This network is not saved here')
        return
    chosen, fixed = p, None
    pages.go('network', lang.own(p['ssid'] if p.get('ssid') else p['name']))


def read_options():
    mac = ('802-11-wireless' if chosen['type'] == nd.WIFI else '802-3-ethernet') + '.cloned-mac-address'
    got = nd.settings(chosen['uuid'], *KEYS, mac)
    return chosen, got, got[mac]


def draw_options(data, _done):
    global fixed
    p, got, mac = data
    if p is not chosen:
        return
    air = p['type'] == nd.WIFI
    set_switch(auto, got[KEYS[0]] == 'yes')
    set_switch(meter, got[KEYS[1]] in ('yes', '1'))
    set_switch(private, mac not in ('', 'preserve', 'permanent'))
    share_button.set_visible(air)
    manual = got['ipv4.method'] == 'manual'
    if fixed is None:
        fixed = manual
        spot.set_text(got['ipv4.addresses'].split(',')[0].strip())
        gate.set_text(got['ipv4.gateway'])
        put_address(manual)


def put_address(manual):
    light(address_buttons[0], not manual)
    light(address_buttons[1], manual)
    form.set_visible(manual)


def change(key, on, words):
    values = {'autoconnect': {'connection__autoconnect': 'yes' if on else 'no'},
              'metered': {'connection__metered': 'yes' if on else 'unknown'},
              'mac': {chosen['type'] + '__cloned-mac-address': 'stable' if on else ''}}[key]
    work(lambda p=chosen: words if nd.modify(p['uuid'], **values) else 'Could not change this network', 'Saving…')


def by_itself():
    put_address(False)
    work(lambda p=chosen: nd.automatic(p), 'Saving…')


def keep_address():
    work(lambda p=chosen: nd.manual(p, spot.get_text().strip(), gate.get_text().strip()) or 'The new address is in use', 'Saving…')


def drop():
    if pages.sure('forget', 'Click Forget again. You need the password to come back.'):
        pages.work(lambda p=chosen: None if nd.forget(p['uuid']) else 'Could not forget this network', 'Forgetting…',
                   lambda said: said or pages.go('wifi'))


_, body = pages.page('network', None, read_options, draw_options, 'wifi')
auto = toggle(body, 'Connect by itself', 'Join this network whenever it is near', lambda on: change('autoconnect', on, None))
private = toggle(body, 'Private address', 'Shows this network a made-up hardware address. Some networks only let known devices in',
                 lambda on: change('mac', on, 'Used the next time you connect'))
meter = toggle(body, 'Save data', 'Tells apps and updates that this connection costs money', lambda on: change('metered', on, None))
title(body, 'ADDRESS')
choices, address_buttons = even(('Automatic', by_itself), ('Fixed', lambda: put_address(True)))
body.append(choices)
form = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
spot = field(form, 'Address, like 192.168.1.50/24', keep_address)
gate = field(form, 'Gateway, like 192.168.1.1', keep_address)
swap(form, 'Save', keep_address, ['primary'])
body.append(form)
title(body, 'THIS NETWORK')
lower, (share_button, _forget) = even(('Share', lambda: show_code(lambda p=chosen: nd.share(p), 'network')), ('Forget', drop))
body.append(lower)


code = None


def paint(_area, cr, w, h):
    if not code:
        return
    size = max(1, min(w, h) // (len(code) + 8))
    whole = size * len(code)
    x, y = (w - whole) // 2, (h - whole) // 2
    cr.set_antialias(cairo.ANTIALIAS_NONE)
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(x - 4*size, y - 4*size, whole + 8*size, whole + 8*size)
    cr.fill()
    cr.set_source_rgb(0, 0, 0)
    for j, bits in enumerate(code):
        for i, bit in enumerate(bits):
            if bit:
                cr.rectangle(x + i*size, y + j*size, size, size)
    cr.fill()


def show_code(find, parent):
    """find() gives the name, the password and whether it is hidden."""
    global code
    got = {}

    def job():
        found = find()
        if not found:
            return 'This network cannot be shared'
        got.update(name=found[0], password=found[1], code=nd.code(nd.invite(*found)))
        return None

    def ready(said):
        global code
        if said:
            return
        code = got['code']
        square.set_visible(bool(code))
        missing.set_visible(not code)
        square.queue_draw()
        words.text = got['password']
        words.set_text(lang.own(got['password']) if got['password'] else 'No password')
        pages.all['share']['parent'] = parent
        pages.go('share', lang.own(got['name']))
    pages.work(job, 'Reading the password…', ready)


def copy_password():
    if words.text:
        work(lambda: 'Password copied' if copy(('text/plain;charset=utf-8', words.text.encode())) else 'Could not copy', '')


_, paper = pages.page('share', None, parent='network')
square = Gtk.DrawingArea(content_width=250, content_height=250)
square.set_draw_func(paint)
paper.append(square)
missing = label('Install qrencode to show a code for phones', 'small', wrap=True)
paper.append(missing)
paper.append(label('Point the camera of a phone at the code to join', 'small', wrap=True))
bottom, words = row(8), clipped('', 'mono')
words.text = ''
bottom.append(words)
swap(bottom, 'Copy', copy_password)
paper.append(bottom)


def join_hidden():
    name, password = hidden_name.get_text().strip(), hidden_secret.get_text()
    if not name or password and not 8 <= len(password) <= 63:
        pages.say('Wi-Fi passwords have 8 to 63 characters' if name else 'Type the name of the network')
        return
    pages.work(lambda: nd.hidden_join(name, password), f'Connecting to {name}…', lambda said: said or (hidden_secret.set_text(''), pages.go('wifi')))


_, cave = pages.page('hidden', None, parent='wifi')
hidden_name = field(cave, 'Name of the network')
hidden_secret = field(cave, 'Password, empty for an open network', join_hidden, secret=True)
swap(cave, 'Connect', join_hidden, ['primary'])

DnsPage(pages, VpnPage(pages))
MorePage(pages, show_code)
card.win.connect('close-request', lambda *_: cancel())
pages.run('wifi')
