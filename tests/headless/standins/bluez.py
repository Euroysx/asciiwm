#!/usr/bin/python3
"""BlueZ for tests, on a private bus: two devices that pair with a code, and a guest who asks to come in."""
import json
import os

from gi.repository import Gio, GLib

DEVICE, ADAPTER, HCI = 'org.bluez.Device1', 'org.bluez.Adapter1', '/org/bluez/hci0'
MANAGER, PROPERTIES = 'org.freedesktop.DBus.ObjectManager', 'org.freedesktop.DBus.Properties'
XML = f'''<node><interface name="{MANAGER}"><method name="GetManagedObjects"><arg type="a{{oa{{sa{{sv}}}}}}" direction="out"/></method></interface>
<interface name="{PROPERTIES}"><method name="Set"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/></method>
<method name="GetAll"><arg type="s" direction="in"/><arg type="a{{sv}}" direction="out"/></method></interface>
<interface name="org.bluez.AgentManager1"><method name="RegisterAgent"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="RequestDefaultAgent"><arg type="o" direction="in"/></method><method name="UnregisterAgent"><arg type="o" direction="in"/></method></interface>
<interface name="{ADAPTER}"><method name="RemoveDevice"><arg type="o" direction="in"/></method></interface>
<interface name="{DEVICE}"><method name="Pair"/><method name="Connect"/></interface></node>'''
fake = os.environ['FAKE']
state = json.load(open(fake + '/bt.json'))
card = {'Alias': 'my-pc', 'Address': 'AA:BB:CC:DD:EE:00', 'Powered': True, 'Discoverable': False, 'Pairable': False, 'DiscoverableTimeout': 180}
agent = {}


def keep():
    with open(fake + '/bt.json.new', 'w') as f:
        json.dump(state, f)
    os.replace(fake + '/bt.json.new', fake + '/bt.json')


def note(text):
    with open(fake + '/log', 'a') as log:
        log.write(text + '\n')


def path(mac):
    return HCI + '/dev_' + mac.replace(':', '_')


def address(where):
    return where.rsplit('dev_', 1)[-1].replace('_', ':')


def var(v):
    kind = 'b' if isinstance(v, bool) else 'u' if isinstance(v, int) else 'as' if isinstance(v, list) else 'o' if v.startswith('/org') else 's'
    return GLib.Variant(kind, v)


def about(mac):
    return {k: var(v) for k, v in dict(state[mac], Address=mac, Adapter=HCI).items() if k not in ('Kind', 'Code')}


def ask(bus, method, values, done):
    def ended(source, result):
        try:
            done(source.call_finish(result).unpack())
        except GLib.Error:
            done(None)
    bus.call(agent['name'], agent['path'], 'org.bluez.Agent1', method, values, None, 0, 60000, None, ended)


def visit(bus):
    ask(bus, 'RequestAuthorization', GLib.Variant('(o)', (path('AA:BB:CC:DD:EE:01'),)),
        lambda said: note('guest turned away' if said is None else 'guest may come in'))
    return False


def pair(bus, where, mac, call):
    kind, code = state[mac]['Kind'], state[mac]['Code']

    def done(said):
        ok = said is not None and (kind == 'RequestConfirmation' or said[0] == code)
        note(f'pair {mac} {ok}')
        if not ok:
            call.return_dbus_error('org.bluez.Error.AuthenticationFailed', 'no')
            return
        state[mac]['Paired'] = True
        keep()
        call.return_value(None)
    ask(bus, kind, GLib.Variant('(ou)', (where, int(code))) if kind == 'RequestConfirmation' else GLib.Variant('(o)', (where,)), done)


def called(bus, sender, where, _face, method, args, call):
    got, mac = args.unpack(), address(where)
    if method == 'GetManagedObjects':
        found = {HCI: {ADAPTER: {k: var(v) for k, v in card.items()}}, **{path(m): {DEVICE: about(m)} for m in state}}
        call.return_value(GLib.Variant('(a{oa{sa{sv}}})', (found,)))
        return
    if method == 'GetAll':
        call.return_value(GLib.Variant('(a{sv})', (about(mac),)))
        return
    if method == 'Pair':
        pair(bus, where, mac, call)
        return
    if method == 'Set':
        (card if got[0] == ADAPTER else state[mac])[got[1]] = got[2]
        note(f'set {got[1]} {got[2]}')
        keep()
    elif method == 'RegisterAgent':
        agent.update(name=sender, path=got[0])
    elif method == 'RequestDefaultAgent':
        GLib.timeout_add(1500, visit, bus)
    elif method == 'RemoveDevice':
        del state[address(got[0])]
        keep()
    call.return_value(None)


def ready(bus, _name):
    faces = {f.name: f for f in Gio.DBusNodeInfo.new_for_xml(XML).interfaces}
    places = [('/', [MANAGER]), ('/org/bluez', ['org.bluez.AgentManager1']), (HCI, [ADAPTER, PROPERTIES])]
    for where, names in places + [(path(m), [DEVICE, PROPERTIES]) for m in state]:
        for name in names:
            bus.register_object(where, faces[name], called, None, None)
    open(fake + '/bluez-ready', 'w').close()


Gio.bus_own_name(Gio.BusType.SYSTEM, 'org.bluez', Gio.BusNameOwnerFlags.NONE, ready, None, None)
GLib.MainLoop().run()
