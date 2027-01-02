import fcntl
import socket
import struct
import time
from uuid import UUID

import awmlib as dl


JBL = '65786365-6c70-6f69-6e74-2e04ff6d2001'
SERVICE, RX, TX = (UUID('65786365-6c70-6f69-6e74-2e636f6d000' + n).bytes[::-1] for n in '012')
SPEAKERS = ('audio-card', 'audio-speakers')
recent, good = {}, {}


def chosen():
    """Speakers whose percentage the user wants to read. None by default; the ring always shows the charge."""
    got = dl.prefs().get('bt_charge', [])
    return {m for m in got if isinstance(m, str)} if isinstance(got, list) else set()


def choose(mac, on):
    dl.set_pref('bt_charge', sorted(chosen() | {mac} if on else chosen() - {mac}))


def speaker(mac):
    deadline = time.monotonic() + 2.0

    def receive():
        left = deadline - time.monotonic()
        if left <= 0:
            raise TimeoutError
        stream.settimeout(left)
        data = stream.recv(1024)
        if not data or data[0] == 1:
            raise OSError('No ATT reply')
        return data

    with socket.socket(socket.AF_BLUETOOTH, socket.SOCK_SEQPACKET, socket.BTPROTO_L2CAP) as stream:
        stream.settimeout(1.2)
        stream.connect((mac, 31))
        stream.sendall(bytes.fromhex('06 0100 ffff 0028') + SERVICE)
        data = receive()
        if len(data) != 5 or data[0] != 7:
            return None
        first, end = struct.unpack_from('<HH', data, 1)
        start = first
        handles = {}
        for _ in range(6):
            stream.sendall(struct.pack('<BHHH', 8, start, end, 0x2803))
            data = receive()
            if data[:2] != bytes([9, 21]) or len(data) < 23 or (len(data)-2) % 21:
                return None
            for at in range(2, len(data), 21):
                decl, flags, value, uuid = struct.unpack_from('<HBH16s', data, at)
                if not start <= decl < value <= end:
                    return None
                if (uuid == RX and flags & 16) or (uuid == TX and flags & 8):
                    handles[uuid] = value
                start = decl + 1
            if RX in handles and TX in handles:
                break
        else:
            return None
        stream.sendall(struct.pack('<BH', 0x12, handles[TX]) + bytes.fromhex('aa 11 00'))
        token = struct.pack('<BH', 0x1b, handles[RX]) + bytes.fromhex('aa 12 03 00 44')
        for _ in range(32):
            data = receive()
            if len(data) == 9 and data.startswith(token):
                level = data[8] & 127
                if level <= 100:
                    return level, bool(data[8] & 128)
                break
    return None


def ask(mac):
    """speaker(), remembered for a while. It answers one caller at a time, and the bar and the card both ask."""
    until, result = recent.get(mac, (0, None))
    if time.monotonic() >= until:
        try:
            with open(dl.awm_state() / 'bt-charge.lock', 'w') as lock:
                fcntl.flock(lock, fcntl.LOCK_EX)
                result = speaker(mac)
        except (OSError, AttributeError, ValueError, TypeError):
            result = None
        if result:
            good[mac] = time.monotonic(), result
        elif mac in good and time.monotonic() - good[mac][0] < 600:
            result = good[mac][1]
        recent[mac] = time.monotonic() + (45 if result else 90), result
    return result


def reading(mac, props, level):
    """(switch, percent, charging). switch is None for anything but a speaker with a battery, else whether to write the percentage."""
    level = level if isinstance(level, int) and 0 <= level <= 100 else None
    jbl = JBL in props.get('UUIDs', ())
    switch = None
    if props.get('Icon') in SPEAKERS and (level is not None or jbl):
        switch = mac in chosen()
    if level is None and jbl and props.get('Connected') and props.get('Paired'):
        return switch, *(ask(mac) or (None, False))
    return switch, level, False


def apply(devices):
    connected = {d['mac']: d for d in devices if d['connected']}
    for mac in set(recent) - connected.keys():
        recent.pop(mac, None)
        good.pop(mac, None)
    if not connected:
        return
    try:
        from gi.repository import Gio, GLib
    except ImportError:
        return
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
        objects = bus.call_sync('org.bluez', '/', 'org.freedesktop.DBus.ObjectManager', 'GetManagedObjects',
                                None, None, Gio.DBusCallFlags.NO_AUTO_START, 1200, None).unpack()[0]
    except GLib.Error:
        return
    for item in objects.values():
        props = item.get('org.bluez.Device1', {})
        d = connected.get(props.get('Address'))
        if d is None or not props.get('Connected'):
            continue
        level = item.get('org.bluez.Battery1', {}).get('Percentage', d['battery'])
        d['switch'], d['level'], d['charging'] = reading(d['mac'], props, level)
        d['battery'] = None if d['switch'] is False else d['level']


def display(bt, t):
    """(connected, ring from 0 to 1, low, text beside the icon, tooltip). The ring and the text are about the same device."""
    live = [d for d in bt['devices'] if d['connected'] and bt['on']]
    written = min((d['battery'] for d in live if d['battery'] is not None), default=None)
    level = written if written is not None else min((d['level'] for d in live if d.get('level') is not None), default=None)
    unknown = 0 if not live or any(d.get('switch') is not None for d in live) else 1
    rows = []
    for d in live:
        if d.get('switch') is False:
            rows.append(d['name'])
            continue
        value = f"{d['battery']}%" if d['battery'] is not None else t('Unavailable')
        if d.get('charging'):
            value += ' · ' + t('Charging')
        rows.append(f"{d['name']}  ·  {value}")
    return (bool(live), unknown if level is None else level/100, level is not None and level <= 20,
            f'{written}%' if written is not None else '', '\n'.join(rows))
