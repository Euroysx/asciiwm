"""BlueZ over D-Bus: what bluetoothctl cannot do from a card, such as pairing with a code, names, trust and sending files."""
import json
from pathlib import Path
import time

from gi.repository import Gio, GLib

from desktop_data import MAC, cmd

BLUEZ, OBEX = 'org.bluez', 'org.bluez.obex'
DEVICE, ADAPTER = 'org.bluez.Device1', 'org.bluez.Adapter1'
PUSH = '00001105-0000-1000-8000-00805f9b34fb'
PROPERTIES = 'org.freedesktop.DBus.Properties'
AGENT = '/io/github/euroysx/AsciiWm/agent'
AGENT_XML = '''<node><interface name="org.bluez.Agent1">
<method name="Release"/><method name="Cancel"/>
<method name="RequestPinCode"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
<method name="DisplayPinCode"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="RequestPasskey"><arg type="o" direction="in"/><arg type="u" direction="out"/></method>
<method name="DisplayPasskey"><arg type="o" direction="in"/><arg type="u" direction="in"/><arg type="q" direction="in"/></method>
<method name="RequestConfirmation"><arg type="o" direction="in"/><arg type="u" direction="in"/></method>
<method name="RequestAuthorization"><arg type="o" direction="in"/></method>
<method name="AuthorizeService"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>'''
NO = 'org.bluez.Error.Rejected'


def call(path, face, method, args=None, wait=8, name=BLUEZ, bus=Gio.BusType.SYSTEM):
    """The answer as Python values, or None."""
    try:
        got = Gio.bus_get_sync(bus).call_sync(name, path, face, method, args, None, Gio.DBusCallFlags.NONE, int(wait * 1000), None)
    except GLib.Error:
        return None
    return got.unpack() if got else ()


def objects():
    return (call('/', 'org.freedesktop.DBus.ObjectManager', 'GetManagedObjects', wait=4) or ({},))[0]


def adapter(found=None):
    """(path, properties) of the Bluetooth card in use."""
    all_of = [(path, faces[ADAPTER]) for path, faces in (objects() if found is None else found).items() if ADAPTER in faces]
    return min(all_of, key=lambda a: (not a[1].get('Powered'), a[0]), default=(None, {}))


def device(mac, found=None):
    """(path, everything BlueZ knows) of one device."""
    for path, faces in (objects() if found is None else found).items():
        if faces.get(DEVICE, {}).get('Address') == mac:
            return path, dict(faces[DEVICE], Battery=faces.get('org.bluez.Battery1', {}).get('Percentage'))
    return None, {}


def put(path, face, key, value):
    return bool(path) and call(path, PROPERTIES, 'Set', GLib.Variant('(ssv)', (face, key, value))) is not None


def trust(mac, on):
    return put(device(mac)[0], DEVICE, 'Trusted', GLib.Variant('b', on))


def block(mac, on):
    return put(device(mac)[0], DEVICE, 'Blocked', GLib.Variant('b', on))


def rename(mac, name):
    """An empty name brings back the one the device gave itself."""
    return put(device(mac)[0], DEVICE, 'Alias', GLib.Variant('s', name.strip()[:80]))


def remove(mac):
    found = objects()
    path, about = device(mac, found)
    return bool(path) and call(about['Adapter'], ADAPTER, 'RemoveDevice', GLib.Variant('(o)', (path,))) is not None


def visible(on, seconds=180):
    """Let other devices find this PC, for a few minutes."""
    path, _ = adapter()
    ok = put(path, ADAPTER, 'Pairable', GLib.Variant('b', on))
    if on:
        ok = put(path, ADAPTER, 'DiscoverableTimeout', GLib.Variant('u', seconds)) and ok
    return put(path, ADAPTER, 'Discoverable', GLib.Variant('b', on)) and ok


def call_me(name):
    return put(adapter()[0], ADAPTER, 'Alias', GLib.Variant('s', name.strip()[:80]))


def pair(mac):
    """None when paired, 'unknown' when BlueZ has not seen it, else a reason. Codes go through the Agent."""
    path, _ = device(mac)
    if not path:
        return 'unknown'
    try:
        Gio.bus_get_sync(Gio.BusType.SYSTEM).call_sync(BLUEZ, path, DEVICE, 'Pair', None, None, Gio.DBusCallFlags.NONE, 70000, None)
    except GLib.Error as error:
        why = Gio.DBusError.get_remote_error(error) or ''
        if not why.endswith('AlreadyExists'):
            return next((text for end, text in (('AuthenticationFailed', 'code'), ('AuthenticationRejected', 'code'),
                                                ('AuthenticationCanceled', 'cancelled'), ('AuthenticationTimeout', 'silent'),
                                                ('ConnectionAttemptFailed', 'silent')) if why.endswith(end)), 'failed')
    trust(mac, True)
    call(path, DEVICE, 'Connect', wait=25)
    return None


class Agent:
    """Answers the questions of BlueZ while the card is open. ask(kind, device name, code, answer) shows one;
    answer(value) ends it, answer(None) says no."""

    def __init__(self, ask, hide):
        self.ask, self.hide, self.waiting, self.expects = ask, hide, None, None
        self.number, self.default = 0, False
        self.info = Gio.DBusNodeInfo.new_for_xml(AGENT_XML).interfaces[0]
        try:
            self.bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
        except GLib.Error:
            self.bus = None

    def start(self, default=False):
        """default: also answer devices that come to this PC."""
        if not self.bus:
            return False
        if not self.number:
            self.number = self.bus.register_object(AGENT, self.info, self.asked, None, None)
            if call('/org/bluez', 'org.bluez.AgentManager1', 'RegisterAgent', GLib.Variant('(os)', (AGENT, 'KeyboardDisplay'))) is None:
                self.bus.unregister_object(self.number)
                self.number = 0
                return False
        if default and not self.default:
            self.default = call('/org/bluez', 'org.bluez.AgentManager1', 'RequestDefaultAgent', GLib.Variant('(o)', (AGENT,))) is not None
        return True

    def stop(self):
        self.answer(None)
        if self.number:
            call('/org/bluez', 'org.bluez.AgentManager1', 'UnregisterAgent', GLib.Variant('(o)', (AGENT,)), wait=2)
            self.bus.unregister_object(self.number)
            self.number, self.default = 0, False

    def answer(self, value):
        invocation, kind, self.waiting = self.waiting, self.expects, None
        self.hide()
        if not invocation:
            return
        try:
            if value is None:
                raise ValueError
            reply = GLib.Variant('(u)', (int(value),)) if kind == 'number' else \
                GLib.Variant('(s)', (str(value).strip()[:16],)) if kind == 'text' else None
        except ValueError:
            invocation.return_dbus_error(NO, 'no')
            return
        invocation.return_value(reply)

    def asked(self, _bus, sender, _path, _face, method, args, invocation):
        if method in ('Release', 'Cancel'):
            self.waiting = None
            self.hide()
            if method == 'Release':
                self.bus.unregister_object(self.number)
                self.number, self.default = 0, False
            invocation.return_value(None)
            return
        got = args.unpack()
        about = (call(got[0], PROPERTIES, 'GetAll', GLib.Variant('(s)', (DEVICE,)), wait=3) or ({},))[0]
        name = about.get('Alias') or about.get('Address') or '?'
        if method in ('DisplayPinCode', 'DisplayPasskey'):
            self.ask('type', name, got[1] if method == 'DisplayPinCode' else f'{got[1]:06d}', self.answer)
            invocation.return_value(None)
            return
        if method == 'AuthorizeService' and about.get('Trusted'):
            invocation.return_value(None)
            return
        if self.waiting:
            self.waiting.return_dbus_error(NO, 'busy')
        self.waiting = invocation
        self.expects = {'RequestPinCode': 'text', 'RequestPasskey': 'number'}.get(method)
        kind = 'enter' if self.expects else 'same' if method == 'RequestConfirmation' else 'allow'
        self.ask(kind, name, f'{got[1]:06d}' if kind == 'same' else '', self.answer)


def modes(mac):
    """[(id, name, in use)] of the ways a headset can sound: music quality, or with its microphone."""
    try:
        cards = json.loads(cmd('pactl', '-f', 'json', 'list', 'cards', timeout=4) or '')
    except ValueError:
        return []
    card = next((c for c in cards if c.get('name') == 'bluez_card.' + mac.replace(':', '_')), None)
    if not card:
        return []
    found = [(key, p.get('description', key), key == card.get('active_profile')) for key, p in card.get('profiles', {}).items()
             if key != 'off' and p.get('available', True) not in (False, 'no')]
    return found if len(found) > 1 else []


def sound(mac, mode):
    return cmd('pactl', 'set-card-profile', 'bluez_card.' + mac.replace(':', '_'), mode, timeout=6) is not None


def takes_files(about):
    return PUSH in about.get('UUIDs', ())


def send(mac, path, progress=lambda part: None, patience=60):
    """Hand one file to a phone or PC. None when it arrived, else a sentence. The other side has to accept it."""
    path = Path(path)
    if not MAC.fullmatch(mac) or not path.is_file():
        return 'This file cannot be read'

    def obex(where, face, method, args=None, wait=40):
        return call(where, face, method, args, wait, OBEX, Gio.BusType.SESSION)
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    except GLib.Error:
        return 'The device does not take files now'
    seen, here = {}, GLib.MainContext.new()

    def heard(_bus, _sender, where, _face, _name, args):
        seen.setdefault(where, {}).update(args.unpack()[1])
    here.push_thread_default()
    ear = bus.signal_subscribe(OBEX, PROPERTIES, 'PropertiesChanged', None, None, Gio.DBusSignalFlags.NONE, heard)
    session = obex('/org/bluez/obex', 'org.bluez.obex.Client1', 'CreateSession',
                   GLib.Variant('(sa{sv})', (mac, {'Target': GLib.Variant('s', 'opp')})))
    try:
        if not session:
            return 'The device does not take files now'
        got = obex(session[0], 'org.bluez.obex.ObjectPush1', 'SendFile', GLib.Variant('(s)', (str(path),)))
        if not got:
            return 'The file could not be sent'
        size, last, moved = max(1, path.stat().st_size), -1, time.monotonic()
        while time.monotonic() - moved < patience:
            while here.iteration(False):
                pass
            now = {**got[1], **seen.get(got[0], {})}
            if now.get('Status') in ('complete', 'error'):
                return None if now['Status'] == 'complete' else 'The device said no'
            if now.get('Transferred', 0) != last:
                last, moved = now.get('Transferred', 0), time.monotonic()
                progress(last / size)
            time.sleep(.1)
        return 'The device did not accept the file'
    finally:
        bus.signal_unsubscribe(ear)
        here.pop_thread_default()
        if session:
            obex('/org/bluez/obex', 'org.bluez.obex.Client1', 'RemoveSession', GLib.Variant('(o)', (session[0],)), 5)
