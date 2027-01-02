#!/usr/bin/python3
"""The Network and Bluetooth cards, clicked through with stand-ins for NetworkManager, Tailscale and BlueZ.

    tests/headless/connections.py ASCIIWM [PICTURES]
"""
from contextlib import contextmanager
import json
from pathlib import Path
import shutil
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, child, until, verify_peer
from rig import Stage, quiet_config

SMALL = {
    'resolvectl': '''echo "resolvectl $*" >>$FAKE/log
grep -q '"dns": true' $FAKE/ts.json && grep -q '"on": true' $FAKE/ts.json && t=1 || t=
case "$*" in *domain*) echo 'Link 3 (wlan9): home'; [ -z "$t" ] || echo 'Link 4 (tailscale0): ~.';;
*dns*) echo 'Link 3 (wlan9): 192.168.7.1'; [ -z "$t" ] || echo 'Link 4 (tailscale0): 100.100.100.100';; esac''',
    'pkexec': 'echo "pkexec $*" >>$FAKE/log; exec "$@"',
    'ip': '''case "$*" in *default*) echo 'default via 192.168.7.1 dev wlan9 metric 600';;
*) echo '1.1.1.1 via 192.168.7.1 dev wlan9 src 192.168.7.20 uid 1000';; esac''',
    'curl': r"printf 'ip=203.0.113.9\nloc=CH\n'",
    'dnsmasq': ':', 'rfkill': ':', 'nm-connection-editor': ':',
    'gsettings': '''f=$FAKE/set-$2-$3; case $1 in set) printf %s "$4" >$f;;
get) cat $f 2>/dev/null || case $3 in mode) echo "'none'";; port) echo 0;; *) echo "''";; esac;; esac''',
    'pactl': '''case "$*" in *json*) p=$(cat $FAKE/profile 2>/dev/null || echo a2dp-sink)
cat <<E
[{"name": "bluez_card.AA_BB_CC_DD_EE_01", "active_profile": "$p", "profiles": {"off": {"description": "Off"},
"a2dp-sink": {"description": "High Fidelity Playback (A2DP Sink, codec LDAC)", "available": true},
"headset-head-unit": {"description": "Headset Head Unit (HSP/HFP, codec mSBC)", "available": true}}}]
E
;; *) printf %s "$3" >$FAKE/profile;; esac''',
    'bluetoothctl': '''list() { /usr/bin/python3 -c "import json, sys
for mac, d in json.load(open('$FAKE/bt.json')).items():
    if d.get(sys.argv[1], True):
        print('Device', mac, d['Alias'])" "$1"; }
case "$*" in show) echo 'Powered: yes';; 'devices Paired') list Paired;; 'devices Connected') list Connected;; devices) list any;;
info*) echo 'Battery Percentage: 0x46 (70)';; esac''',
}
AIR = '802-11-wireless'


class Hand:
    """Clicks on what it can see of one card."""
    def __init__(self, stage, name, out, outside):
        self.s, self.name, self.out, self.outside = stage, name, out, outside

    def look(self):
        return json.loads(self.out.read_text())

    def spot(self, kind, text, near=None):
        return next((b for b in self.look()[0] if b[0] == kind and b[1].startswith(text) and near in (None, b[2])), None)

    def find(self, kind, text, near=None):
        until(lambda: (self.spot(kind, text, near) or [0]*9)[8], f'{self.name}: {kind} {text}')
        low, high, now, most = self.look()[2]
        b = self.spot(kind, text, near)
        if most > 0 and b[5] >= low - now - 1 and not low + 12 <= b[4] <= high - 12:
            want = max(0, min(most, now + b[4] - (low + high)/2))
            if abs(want - now) > 1:
                Path(str(self.out) + '.scroll').write_text(json.dumps(want))
                until(lambda: abs(self.look()[2][2] - want) < 2, 'scrolled')
        time.sleep(.4)
        return self.spot(kind, text, near)

    def click(self, kind, text, near=None):
        b = self.find(kind, text, near)
        st = self.s.state()
        w = next(w for w in st['windows'] if w['app_id'] == 'awm-' + self.name)
        x = self.s.size[0]/2 + (w['position'][0] - st['camera'][0])*st['zoom'] - w['size'][0]/2 + b[3]
        y = self.s.size[1]/2 - (w['position'][1] - st['camera'][1])*st['zoom'] - w['size'][1]/2 + b[4]
        self.outside('drag', f'click:{round(x)},{round(y * 944 / self.s.size[1])}')

    def push(self, text, near=None):
        self.click('button', text, near)

    def flip(self, text):
        self.click('switch', text)

    def type(self, hint, text):
        self.click('entry', hint)
        self.s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'wtype', '-M', 'ctrl', 'a', '-m', 'ctrl')
        self.s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'wtype', text)
        until(lambda: self.spot('entry', hint)[2] == text, 'typed into ' + hint)

    def says(self, text):
        until(lambda: any(text in t for t in self.look()[1]), f'{self.name} says {text}')

    def lit(self, kind, text):
        return bool((self.spot(kind, text) or [0]*8)[7])


def prepare(s):
    """Stand-ins first on PATH, and a private bus in place of the system's."""
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat-code.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat-code.c', '-lwayland-client', '-o', s.tmp/'drag')
    fake, bus = s.tmp/'fake', s.rt/'system.bus'
    fake.mkdir()
    for name, text in SMALL.items():
        (fake/name).write_text('#!/bin/sh\n' + text + '\n')
    for name in ('nmcli', 'tailscale'):
        shutil.copy(HERE/'standins'/f'{name}.py', fake/name)
    for path in fake.iterdir():
        path.chmod(0o755)
    home = dict(uuid='u-home', name='Home', type=AIR, dev='wlan9', on=True,
                p={AIR + '.ssid': 'Home', AIR + '-security.psk': 'my;secret pass', AIR + '-security.key-mgmt': 'wpa-psk'})
    old = dict(uuid='u-old', name='Old cafe', type=AIR, dev='wlan9', on=False, p={AIR + '.ssid': 'Old cafe'})
    (fake/'nm.json').write_text(json.dumps(dict(radio=True, cons=[home, old],
                                                air=[['Home', 'WPA2', 82], ['Cafe: free', '', 60], ['Neighbour', 'WPA2', 31]])))
    (fake/'ts.json').write_text(json.dumps(dict(on=True, exit='', dns=True, lan=False, allowed=False)))
    files = ['00001105-0000-1000-8000-00805f9b34fb']
    new = dict(Paired=False, Connected=False, Trusted=False, Blocked=False)
    (fake/'bt.json').write_text(json.dumps({
        'AA:BB:CC:DD:EE:01': dict(Alias='Test Buds', Paired=True, Connected=True, Trusted=True, Blocked=False, UUIDs=files),
        'AA:BB:CC:DD:EE:02': dict(new, Alias='New Phone', UUIDs=files, Kind='RequestConfirmation', Code='123456'),
        'AA:BB:CC:DD:EE:03': dict(new, Alias='Old Keyboard', UUIDs=[], Kind='RequestPinCode', Code='0420')}))
    (fake/'log').touch()
    s.env.update(PATH=f'{fake}:' + s.env['PATH'], FAKE=str(fake), DBUS_SYSTEM_BUS_ADDRESS=f'unix:path={bus}',
                 DBUS_SESSION_BUS_ADDRESS=f'unix:path={bus}')
    (s.tmp/'bus.conf').write_text(f'''<busconfig><type>session</type><listen>unix:path={bus}</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>''')
    return fake, bus


def exercise(s, pictures):
    fake, bus = prepare(s)

    def outside(program, *args):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/program, str(sock.fileno()), *args], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=12)

    def nm():
        return json.loads((fake/'nm.json').read_text())

    def con(name):
        return next((c for c in nm()['cons'] if c['name'] == name), None)

    def of(name, key):
        return con(name)['p'].get(key)

    def ts():
        return json.loads((fake/'ts.json').read_text())

    def heard(text):
        return text in (fake/'log').read_text()

    def file(name):
        return (fake/name).read_text() if (fake/name).exists() else ''

    def shot(name):
        time.sleep(.7)
        if pictures:
            s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/f'connections-{name}.png')

    @contextmanager
    def card(name):
        out = s.tmp/f'{name}.json'
        with child(['/usr/bin/python3', '-B', HERE/'standins/card_view.py', s.root/'widgets'/f'{name}.py', out], s.inner(), s.log):
            until(lambda: any(w['app_id'] == 'awm-' + name for w in s.state()['windows']) and out.exists(), name + ' card')
            w = next(w for w in s.state()['windows'] if w['app_id'] == 'awm-' + name)
            s.msg('move', '--id', str(w['id']), '0', '0')
            s.msg('camera', '0', '0')
            s.settle()
            yield Hand(s, name, out, outside)

    def networks(c):
        c.says('3 networks')
        shot('wifi')
        c.push('Home')
        until(lambda: c.lit('switch', 'Connect by itself'), 'options of the network')
        shot('options')
        c.flip('Private address')
        until(lambda: of('Home', AIR + '.cloned-mac-address') == 'stable', 'private address')
        c.flip('Connect by itself')
        until(lambda: of('Home', 'connection.autoconnect') == 'no', 'no longer joins by itself')
        c.push('Fixed')
        c.type('Address', '192.168.7.60/24')
        c.type('Gateway', '192.168.8.1')
        c.push('Save')
        c.says('The gateway has to be in the same network')
        assert not of('Home', 'ipv4.method'), 'a wrong address was saved'
        c.type('Gateway', '192.168.7.1')
        shot('fixed')
        c.push('Save')
        until(lambda: of('Home', 'ipv4.method') == 'manual', 'fixed address')
        assert of('Home', 'ipv4.dns') == '192.168.7.1', 'names need a server'
        c.push('Automatic')
        until(lambda: of('Home', 'ipv4.method') == 'auto', 'automatic address')
        assert of('Home', 'ipv4.dns') == of('Home', 'ipv4.addresses') == ''
        c.push('Share')
        c.says('my;secret pass')
        shot('share')
        c.push('<')
        c.push('Forget')
        time.sleep(.6)
        assert con('Home'), 'one click forgot a network'
        c.push('<')
        c.push('Hidden network')
        c.type('Name of the network', 'Cave')
        c.type('Password', 'wrong horse')
        c.push('Connect')
        c.says('Could not connect')
        assert not con('Cave'), 'a failed network stays behind'
        c.type('Password', 'right horse')
        c.push('Connect')
        until(lambda: con('Cave') and con('Cave')['on'], 'hidden network joined')
        c.push('Home')
        until(lambda: con('Home')['on'], 'back home')
        print('Wi-Fi: options, fixed address, sharing and hidden networks OK')

    def names(c):
        c.push('DNS')
        c.says('Tailscale answers every name')
        c.push('Google')
        c.says('Nothing was changed')
        assert not of('Home', 'ipv4.dns'), 'a silent server was chosen'
        c.push('Quad9')
        until(lambda: of('Home', 'ipv4.dns') == '9.9.9.9,149.112.112.112', 'Quad9')
        until(lambda: c.lit('button', 'Quad9'), 'Quad9 is lit')
        c.flip('Encrypted')
        until(lambda: of('Home', 'connection.dns-over-tls') == '2', 'encrypted')
        assert of('Home', 'ipv4.dns') == '9.9.9.9#dns.quad9.net,149.112.112.112#dns.quad9.net'
        c.push('Test the speed')
        c.says('fastest')
        shot('dns')
        c.type('Your own', 'ten.one')
        c.push('Use', 'Your own, like 10.0.0.1')
        c.says('Write one to four addresses')
        c.flip('Encrypted')
        until(lambda: of('Home', 'connection.dns-over-tls') == 'default', 'not encrypted')
        c.flip('On every saved network')
        c.type('Your own', '10.0.0.7, fd00::7')
        c.push('Use', 'Your own, like 10.0.0.1')
        until(lambda: of('Old cafe', 'ipv4.dns') == '10.0.0.7', 'every network')
        assert of('Home', 'ipv6.dns') == 'fd00::7' and of('Home', 'ipv4.ignore-auto-dns') == 'yes'
        c.push('Use my choice with Tailscale too')
        until(lambda: c.spot('button', 'Allow my account'), 'the way to allow it')
        assert ts()['dns'], 'changed without leave'
        shot('allow')
        c.push('Allow my account')
        until(lambda: ts()['allowed'], 'allowed')
        assert heard('pkexec')
        print('DNS: silent servers refused, encryption, all networks and Tailscale OK')

    def tunnels(c):
        c.push('Way to the internet')
        c.type('Search', 'switz')
        shot('exits')
        c.push('Switzerland')
        until(lambda: ts()['exit'] == '100.64.0.2', 'traffic leaves from Switzerland')
        c.push('VPN')
        c.flip('Names from Tailscale')
        until(lambda: ts()['dns'] is False, 'names from the own server')
        c.push('DNS')
        until(lambda: c.lit('button', 'DNS') and not c.spot('button', 'Use my choice with Tailscale too'), 'nothing in the way')
        c.push('Automatic')
        until(lambda: of('Home', 'ipv4.dns') == '' and ts()['dns'] is True, 'names keep working')
        c.push('VPN')
        (fake/'file').write_text(str(s.tmp/'my home vpn.conf'))
        (s.tmp/'my home vpn.conf').write_text('[Interface]\nPrivateKey = x\n[Peer]\n')
        c.push('Add from a file')
        until(lambda: con('my home vpn'), 'WireGuard file')
        until(lambda: not con('my home vpn')['on'], 'it does not connect by itself')
        assert of('my home vpn', 'connection.autoconnect') == 'no'
        (fake/'file').write_text(str(s.tmp/'work.ovpn'))
        (s.tmp/'work.ovpn').write_text('client\nremote example.com 1194\nauth-user-pass\n')
        c.push('Add from a file')
        until(lambda: con('work'), 'OpenVPN file')
        (fake/'file').write_text(str(s.tmp/'bus.conf'))
        c.push('Add from a file')
        c.says('not a WireGuard or OpenVPN file')
        c.push('my home vpn')
        until(lambda: con('my home vpn')['on'], 'WireGuard on')
        until(lambda: c.lit('button', 'my home vpn'), 'and lit')
        c.push('work')
        c.says('Password for work')
        c.type('Password', 'open sesame')
        shot('vpn')
        c.push('Connect')
        until(lambda: con('work')['on'], 'OpenVPN on')
        c.push('work')
        until(lambda: not con('work')['on'], 'OpenVPN off')
        c.push('…', 'work')
        c.type('User name', 'bob')
        c.type('Password', 'a,b')
        shot('account')
        c.push('Save')
        until(lambda: of('work', 'vpn.secrets') == 'password=a\\,b', 'account kept')
        assert of('work', 'vpn.user-name') == 'bob'
        c.push('Remove this VPN')
        time.sleep(.6)
        assert con('work'), 'one click removed a VPN'
        c.push('Remove this VPN')
        until(lambda: not con('work'), 'VPN removed')
        print('VPN: Tailscale, WireGuard and OpenVPN OK')

    def more(c):
        c.push('More')
        c.says('192.168.7.20')
        shot('more')
        c.push('Show my public address')
        c.says('203.0.113.9')
        c.type('Name of the hotspot', 'My spot')
        c.type('Password', 'long enough')
        c.flip('Share this connection')
        c.says('This stops your own Wi-Fi')
        assert con('Home')['on'], 'went offline without asking'
        c.flip('Share this connection')
        until(lambda: con('AsciiWm hotspot') and con('AsciiWm hotspot')['on'], 'hotspot')
        assert of('AsciiWm hotspot', AIR + '-security.psk') == 'long enough'
        c.push('Code for phones')
        c.says('long enough')
        c.push('<')
        c.flip('Share this connection')
        until(lambda: not con('AsciiWm hotspot')['on'], 'hotspot off')
        mode, socks = 'set-org.gnome.system.proxy-mode', 'set-org.gnome.system.proxy.socks-'
        c.push('Server')
        c.type('192.168.1.10:8080', 'nonsense')
        c.push('Save')
        c.says('Write the proxy like')
        assert not file(mode)
        c.type('192.168.1.10:8080', 'socks5://127.0.0.1:1080')
        shot('proxy')
        c.push('Save')
        until(lambda: file(mode) == 'manual', 'proxy')
        assert (file(socks + 'host'), file(socks + 'port')) == ('127.0.0.1', '1080')
        c.push('None')
        until(lambda: file(mode) == 'none', 'no proxy')
        c.flip('Airplane mode')
        time.sleep(.6)
        assert nm()['radio'], 'one click went offline'
        c.flip('Airplane mode')
        until(lambda: not nm()['radio'], 'airplane mode')
        until(lambda: c.lit('switch', 'Airplane mode'), 'the switch shows it')
        c.flip('Airplane mode')
        until(lambda: nm()['radio'], 'back')
        for secret in ('horse', 'open sesame', 'a,b', 'a\\,b', 'long enough', 'secret pass'):
            assert not heard(secret), 'a password reached a command line'
        print('More: details, hotspot, proxy and airplane mode OK')

    def bluetooth(c):
        c.push('Find new devices')
        c.says('2 new devices found')
        shot('bluetooth')
        c.push('Pair', 'New Phone')
        c.says('123456')
        shot('code')
        c.push('No')
        c.says('The code did not match')
        c.push('Pair', 'New Phone')
        c.says('123456')
        c.push('Yes')
        until(lambda: heard('pair AA:BB:CC:DD:EE:02 True'), 'paired by comparing')
        c.push('Pair', 'Old Keyboard')
        c.type('Code', '0420')
        c.push('OK')
        until(lambda: heard('pair AA:BB:CC:DD:EE:03 True'), 'paired with a code')
        c.push('…', 'Test Buds')
        c.says('LDAC')
        shot('device')
        c.push('Calls')
        until(lambda: file('profile') == 'headset-head-unit', 'microphone mode')
        c.type('Empty brings back', 'My buds')
        c.push('Save')
        until(lambda: heard('set Alias My buds'), 'renamed')
        c.flip('Connect by itself')
        until(lambda: heard('set Trusted False'), 'not by itself')
        c.push('Remove')
        time.sleep(.6)
        assert 'AA:BB:CC:DD:EE:01' in file('bt.json'), 'one click removed a device'
        c.push('This PC')
        c.flip('Visible to other devices')
        until(lambda: heard('set Discoverable True'), 'visible')
        c.says('connect to this PC?')
        shot('guest')
        c.push('Yes')
        until(lambda: heard('guest may come in'), 'answered a guest')
        c.type('Name of this PC', 'Castle')
        c.push('Save')
        until(lambda: heard('set Alias Castle'), 'new name of this PC')
        w = next(w for w in s.state()['windows'] if w['app_id'] == 'awm-bluetooth')
        s.msg('close', '--id', str(w['id']))
        until(lambda: heard('set Discoverable False'), 'hidden again when the card closes')
        print('Bluetooth: codes, options, sound and visibility OK')

    with s.up(), child(['dbus-daemon', '--nofork', '--nopidfile', '--config-file', s.tmp/'bus.conf'], s.env, s.log):
        until(bus.is_socket, 'private bus')
        with child(['/usr/bin/python3', HERE/'standins/bluez.py'], s.env, s.log):
            until((fake/'bluez-ready').exists, 'stand-in for BlueZ')
            with card('wifi') as c:
                for part in (networks, names, tunnels, more):
                    part(c)
            if any(Path('/sys/class/bluetooth').glob('hci*')):
                with card('bluetooth') as c:
                    bluetooth(c)


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        try:
            exercise(s, pictures)
        except Exception:
            log.seek(0)
            print(log.read()[-3500:])
            for name in ('wifi', 'bluetooth'):
                if (Path(tmp)/f'{name}.json').exists():
                    print(name, (Path(tmp)/f'{name}.json').read_text()[-1800:])
            raise
    print('Network and Bluetooth cards OK')


if __name__ == '__main__':
    main()
