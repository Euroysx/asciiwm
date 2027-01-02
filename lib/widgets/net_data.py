"""Networks, VPNs and names: NetworkManager, systemd-resolved and Tailscale. Passwords only ever go through a pipe."""
from concurrent.futures import ThreadPoolExecutor
import getpass
import ipaddress
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import ssl
import struct
import subprocess as sp
import tempfile
import time

from desktop_data import cmd, fields

WIFI, CABLE = '802-11-wireless', '802-3-ethernet'
DNS = {
    'cloudflare': ('Cloudflare', 'one.one.one.one', ('1.1.1.1', '1.0.0.1', '2606:4700:4700::1111', '2606:4700:4700::1001')),
    'quad9': ('Quad9', 'dns.quad9.net', ('9.9.9.9', '149.112.112.112', '2620:fe::fe', '2620:fe::9')),
    'google': ('Google', 'dns.google', ('8.8.8.8', '8.8.4.4', '2001:4860:4860::8888', '2001:4860:4860::8844')),
    'adguard': ('AdGuard', 'dns.adguard-dns.com', ('94.140.14.14', '94.140.15.15', '2a10:50c0::ad1:ff', '2a10:50c0::ad2:ff')),
    'family': ('Cloudflare Family', 'family.cloudflare-dns.com',
               ('1.1.1.3', '1.0.0.3', '2606:4700:4700::1113', '2606:4700:4700::1003')),
}
ABOUT = {'cloudflare': 'fast', 'quad9': 'blocks harmful sites', 'google': 'fast', 'adguard': 'blocks ads and trackers',
         'family': 'blocks harmful and adult sites'}


def run(*args, feed=None, timeout=15):
    """(worked, what it said)"""
    try:
        p = sp.run(args, input=feed or '', stdout=sp.PIPE, stderr=sp.STDOUT, text=True, errors='replace', timeout=timeout,
                   env=dict(os.environ, LC_ALL='C.UTF-8'))
    except OSError:
        return False, 'missing'
    except sp.TimeoutExpired:
        return False, 'timeout'
    return not p.returncode, p.stdout.strip()


def modify(uuid, **values):
    pairs = [part for key, value in values.items() for part in (key.replace('__', '.').replace('_', '-'), value)]
    return run('nmcli', 'connection', 'modify', 'uuid', uuid, *pairs)[0]


def settings(uuid, *keys, secret=False):
    text = cmd('nmcli', '-e', 'no', *(['-s'] if secret else []), '-g', ','.join(keys), 'connection', 'show', 'uuid', uuid, timeout=4)
    lines = (text or '').split('\n')
    return dict(zip(keys, lines + [''] * (len(keys) - len(lines))))


def edit(uuid, name, value):
    """Store a password without showing it to other programs."""
    if '\n' in value or '\r' in value:
        return False
    ok, text = run('nmcli', 'connection', 'edit', 'uuid', uuid, feed=f'set {name} {value}\nsave persistent\nquit\n')
    return ok and 'Error' not in text


def profiles():
    text = cmd('nmcli', '-t', '-f', 'UUID,TYPE,ACTIVE,AUTOCONNECT,DEVICE,NAME', 'connection', 'show', timeout=4) or ''
    return [dict(uuid=f[0], type=f[1], active=f[2] == 'yes', auto=f[3] == 'yes', device=f[4], name=f[5])
            for f in map(fields, text.splitlines()) if len(f) == 6]


def saved():
    """{ssid: profile} of the Wi-Fi networks this PC can join by itself. The one in use wins over an older copy."""
    air = [p for p in profiles() if p['type'] == WIFI]
    if not air:
        return {}
    ids = [part for p in air for part in ('uuid', p['uuid'])]
    text = cmd('nmcli', '-e', 'no', '-g', f'{WIFI}.ssid,{WIFI}.mode', 'connection', 'show', *ids, timeout=5) or ''
    blocks = [block.split('\n') for block in text.split('\n\n')]
    if len(blocks) != len(air) or any(len(b) != 2 for b in blocks):
        blocks = [[p['name'], ''] for p in air]
    out = {}
    for p, (ssid, mode) in zip(air, blocks):
        if mode != 'ap' and (ssid not in out or p['active']):
            out[ssid] = {**p, 'ssid': ssid}
    return out


def forget(uuid):
    return run('nmcli', 'connection', 'delete', 'uuid', uuid)[0]


def cables():
    """Network cards with a cable in them."""
    text = cmd('nmcli', '-t', '-f', 'DEVICE,TYPE,STATE,CON-UUID,CONNECTION', 'device', timeout=4) or ''
    return [dict(device=f[0], active=f[2].startswith('connected'), uuid=f[3], name=f[4])
            for f in map(fields, text.splitlines()) if len(f) == 5 and f[1] == 'ethernet' and f[2] not in ('unavailable', 'unmanaged')]


def cable(device, on):
    return run('nmcli', 'device', 'connect' if on else 'disconnect', device, timeout=30)[0]


def main(found=None):
    """The connection that carries everything else: Wi-Fi or a cable, never a tunnel."""
    live = [p for p in (profiles() if found is None else found) if p['active'] and p['type'] in (WIFI, CABLE)]
    routes = re.findall(r'^default .*?dev (\S+)', cmd('ip', 'route', 'show', 'default') or '', re.M)
    return min(live, key=lambda p: routes.index(p['device']) if p['device'] in routes else 99, default=None)


def reapply(p):
    """New settings at once, without going offline."""
    return not p['active'] or run('nmcli', 'device', 'reapply', p['device'], timeout=30)[0]


def details(device):
    text = cmd('nmcli', '-t', '-f', 'GENERAL,CAPABILITIES,AP,IP4,IP6', 'device', 'show', device, timeout=4) or ''
    got, bands = {}, {}
    for line in text.splitlines():
        key, _, value = line.partition(':')
        got.setdefault(key, value)
        m = re.fullmatch(r'AP\[(\d+)\]\.(\S+)', key)
        if m:
            bands.setdefault(m[1], {})[m[2]] = value
    ap = next((a for a in bands.values() if a.get('IN-USE') == '*'), {})
    names = [v for k, v in (line.split(':', 1) for line in text.splitlines() if ':' in line) if re.match(r'IP[46]\.DNS', k)]
    speed = got.get('CAPABILITIES.SPEED', '')
    six = [v.split('/')[0] for v in (got.get(f'IP6.ADDRESS[{i}]', '') for i in range(1, 9)) if v and not v.startswith('fe80')]
    return [(k, v) for k, v in (
        ('Address', got.get('IP4.ADDRESS[1]', '').split('/')[0]), ('IPv6 address', six[0] if six else ''),
        ('Gateway', got.get('IP4.GATEWAY', '')), ('DNS servers', ', '.join(names[:3])),
        ('Hardware address', got.get('GENERAL.HWADDR', '')),
        ('Band', f"{ap['BAND']} · {ap['CHAN']}" if ap.get('BAND') and ap.get('CHAN') else ''),
        ('Link speed', '' if speed == 'unknown' else speed), ('Device', device)) if v and v != '--']


def public():
    """(address, country) as the internet sees this PC."""
    text = cmd('curl', '-fsS', '--max-time', '6', 'https://www.cloudflare.com/cdn-cgi/trace', timeout=8) or ''
    got = dict(line.split('=', 1) for line in text.splitlines() if '=' in line)
    return (got['ip'], got.get('loc', '')) if got.get('ip') else None


def manual(p, address, gateway):
    """A fixed address. A sentence when it cannot be used, else None."""
    try:
        face, gate = ipaddress.IPv4Interface(address), ipaddress.IPv4Address(gateway)
    except ValueError:
        face = gate = None
    if not face or '/' not in address:
        return 'Write the address like 192.168.1.50/24 and the gateway like 192.168.1.1'
    if gate not in face.network or gate == face.ip:
        return 'The gateway has to be in the same network as the address'
    more = {} if settings(p['uuid'], 'ipv4.dns')['ipv4.dns'] else {'ipv4__dns': str(gate)}
    if not modify(p['uuid'], ipv4__method='manual', ipv4__addresses=str(face), ipv4__gateway=str(gate), **more):
        return 'Could not change this network'
    return None if reapply(p) else 'Saved. Connect again to use it.'


def automatic(p):
    old = settings(p['uuid'], 'ipv4.gateway', 'ipv4.dns')
    more = {'ipv4__dns': ''} if old['ipv4.dns'] and old['ipv4.dns'] == old['ipv4.gateway'] else {}
    if not modify(p['uuid'], ipv4__method='auto', ipv4__addresses='', ipv4__gateway='', **more):
        return 'Could not change this network'
    return None if reapply(p) else 'Saved. Connect again to use it.'


def resolved(conf=Path('/etc/resolv.conf')):
    """Does systemd-resolved answer the names here?"""
    try:
        return bool(re.search(r'^nameserver\s+127\.0\.0\.5[34]\b', conf.read_text(), re.M))
    except OSError:
        return False


def links(what):
    text = cmd('resolvectl', '--no-pager', what, timeout=3) or ''
    return {m[1]: m[2].split() for m in re.finditer(r'^Link \d+ \((.+?)\):(.*)$', text, re.M)}


def taker(device):
    """The tunnel that answers every name instead of this connection, or None."""
    if not resolved():
        return None
    servers = links('dns')
    return next((name for name, domains in links('domain').items()
                 if name != device and '~.' in domains and servers.get(name)), None)


def dns(p):
    """{'choice', 'servers', 'secure', 'used', 'taker'} of one connection."""
    got = settings(p['uuid'], 'ipv4.dns', 'ipv6.dns', 'ipv4.ignore-auto-dns', 'connection.dns-over-tls', 'ipv4.gateway')
    servers = [s.split('#')[0] for s in re.split(r'[,\s]+', got['ipv4.dns'] + ',' + got['ipv6.dns']) if s]
    choice = 'auto'
    if servers and servers != [got['ipv4.gateway']]:
        choice = next((key for key, (_, _, known) in DNS.items() if set(servers) <= set(known)), 'own')
    used = links('dns').get(p['device']) if resolved() else re.findall(
        r'^nameserver\s+(\S+)', Path('/etc/resolv.conf').read_text(errors='replace') if Path('/etc/resolv.conf').exists() else '', re.M)
    return dict(choice=choice, servers=servers, secure=got['connection.dns-over-tls'].split(' ')[0] == '2',
                used=[s.split('#')[0] for s in used or []], taker=taker(p['device']))


def addresses(text):
    """The DNS servers somebody typed, or None."""
    try:
        found = [str(ipaddress.ip_address(part)) for part in re.split(r'[,;\s]+', text.strip()) if part]
    except ValueError:
        return None
    return found if 0 < len(found) <= 4 else None


def question(name, number):
    return struct.pack('>6H', number, 0x100, 1, 0, 0, 0) + b''.join(
        bytes([len(part)]) + part.encode() for part in name.split('.')) + b'\0' + struct.pack('>2H', 1, 1)


def ask(server, name='example.com', wait=1.5):
    """Milliseconds until this server answers one name, or None."""
    number = secrets.randbits(16)
    try:
        with socket.socket(socket.AF_INET6 if ':' in server else socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.settimeout(wait)
            s.connect((server, 53))
            start = time.monotonic()
            s.send(question(name, number))
            while time.monotonic() - start < wait:
                got = s.recv(2048)
                if len(got) >= 12 and struct.unpack('>H', got[:2])[0] == number and got[2] & 0x80:
                    return (time.monotonic() - start) * 1000 if got[3] & 15 in (0, 3) else None
    except OSError:
        pass
    return None


def quickest(server):
    times = [t for t in (ask(server, name) for name in ('example.com', 'wikipedia.org', 'archlinux.org')) if t is not None]
    return min(times) if times else None


def speeds(servers):
    """{server: ms or None}, all at the same time."""
    with ThreadPoolExecutor(max_workers=8) as pool:
        return dict(zip(servers, pool.map(quickest, servers)))


def private(server, name, wait=4):
    """Does it answer over an encrypted line, with the right certificate?"""
    try:
        with socket.create_connection((server, 853), wait) as raw, \
                ssl.create_default_context().wrap_socket(raw, server_hostname=name or server):
            return True
    except (OSError, ValueError):
        return False


def dns_targets(p, every):
    return [q for q in profiles() if q['type'] in (WIFI, CABLE)] if every else [p]


def set_dns(p, choice, servers=(), secure=False, every=False):
    """None when it works, else a sentence. A server that does not answer is never chosen."""
    name = ''
    if choice in DNS:
        _, name, servers = DNS[choice]
    if choice != 'auto':
        first = [s for s in servers if ':' not in s] or list(servers)
        if secure and not (resolved() and any(private(s, name) for s in first[:2])):
            return 'No encrypted answer from this server. Nothing was changed.'
        if not secure and not any(ask(s) is not None or ask(s) is not None for s in first[:2]):
            return 'No answer from this server. Nothing was changed.'
    mark = '#' + name if secure and name else ''
    four, six = ([s + mark for s in servers if (':' in s) is v6] for v6 in (False, True))
    if choice == 'auto':
        four = six = []
    kept = True
    for q in dns_targets(p, every):
        old = settings(q['uuid'], 'ipv4.method', 'ipv6.method', 'ipv4.gateway')
        mine = [old['ipv4.gateway']] if choice == 'auto' and old['ipv4.method'] == 'manual' else four
        values = {'connection__dns_over_tls': 'yes' if secure and choice != 'auto' else 'default'} if resolved() else {}
        for part, found in (('ipv4', mine), ('ipv6', six)):
            if old[part + '.method'] not in ('disabled', 'ignore', 'link-local', 'shared'):
                values |= {part + '__dns': ' '.join(found), part + '__ignore_auto_dns': 'no' if choice == 'auto' else 'yes'}
        kept = modify(q['uuid'], **values) and kept
    if not kept:
        return 'Could not change every network' if every else 'Could not change this network'
    if not reapply(p):
        return 'Saved. Connect again to use it.'
    cmd('resolvectl', 'flush-caches', timeout=3)
    return None


def flush():
    return cmd('resolvectl', 'flush-caches', timeout=4) is not None


def vpns(found=None):
    return sorted((p for p in (profiles() if found is None else found) if p['type'] in ('vpn', 'wireguard')),
                  key=lambda p: (not p['active'], p['name'].casefold()))


def login(uuid):
    """(name, does it need a password that is not saved) of a VPN with an account."""
    got = settings(uuid, 'vpn.user-name', 'vpn.data')
    data = dict(part.strip().split(' = ', 1) for part in got['vpn.data'].split(', ') if ' = ' in part)
    name = got['vpn.user-name'] or data.get('username', '')
    return name, data.get('connection-type', '').startswith('password') and data.get('password-flags', '0') != '0'


def vpn(uuid, on, password=None):
    """None when it worked, 'password' when it wants one, else a sentence."""
    if not on:
        return None if run('nmcli', 'connection', 'down', 'uuid', uuid, timeout=20)[0] else 'Could not disconnect'
    extra = ('passwd-file', '/dev/stdin') if password else ()
    ok, text = run('nmcli', '--wait', '45', 'connection', 'up', 'uuid', uuid, *extra, timeout=50,
                   feed=f'vpn.secrets.password:{password}\n' if password else None)
    if ok:
        return None
    if 'ecrets' in text:
        return 'password'
    return 'The VPN did not answer' if 'timeout' in text.lower() or 'timed out' in text else 'The VPN could not connect'


def vpn_account(uuid, name, password=None):
    """Keep the name, and the password too when there is one."""
    ok = modify(uuid, vpn__user_name=name)
    if ok and password:
        ok = run('nmcli', 'connection', 'modify', 'uuid', uuid, '+vpn.data', 'password-flags=0')[0]
        ok = ok and edit(uuid, 'vpn.secrets', 'password=' + re.sub(r'([\\,])', r'\\\1', password))
    return ok


def vpn_add(path):
    """(name, None) of the new VPN, or (None, why not). It never connects by itself."""
    path = Path(path)
    try:
        if path.stat().st_size > 1 << 20:
            raise ValueError
        text = path.read_text()
    except (OSError, ValueError):
        return None, 'This file cannot be read'
    guard = re.search(r'^\s*\[Interface\]', text, re.M | re.I)
    if not guard and not re.search(r'^\s*(remote|client|<connection>)\b', text, re.M):
        return None, 'This is not a WireGuard or OpenVPN file'
    before = {p['uuid'] for p in profiles()}
    title = path.stem.strip() or 'VPN'
    if guard:
        short = re.sub(r'[^a-z0-9]', '', title.lower())[:9] or 'wg'
        with tempfile.TemporaryDirectory(prefix='awm-vpn-') as tmp:
            copy = Path(tmp) / f'{short}{secrets.token_hex(2)}.conf'
            copy.touch(0o600)
            copy.write_text(text)
            ok, said = run('nmcli', 'connection', 'import', 'type', 'wireguard', 'file', str(copy), timeout=20)
    else:
        ok, said = run('nmcli', 'connection', 'import', 'type', 'openvpn', 'file', str(path), timeout=20)
    if not ok:
        return None, 'Install networkmanager-openvpn for this file' if 'plugin' in said.lower() else 'NetworkManager does not accept this file'
    new = next((p['uuid'] for p in profiles() if p['uuid'] not in before), None)
    if new:
        modify(new, connection__autoconnect='no', connection__id=title)
        if guard:
            run('nmcli', 'connection', 'down', 'uuid', new)
    return title, None


def tailscale():
    """What Tailscale does, or None where it is not installed or not running."""
    if not shutil.which('tailscale'):
        return None
    try:
        got = json.loads(cmd('tailscale', 'status', '--json', timeout=4) or '')
    except ValueError:
        return None
    prefs = dict(line.split(None, 1) for line in (cmd('tailscale', 'get', timeout=3) or '').splitlines() if len(line.split(None, 1)) == 2)
    peers = [p for p in (got.get('Peer') or {}).values() if p.get('ExitNodeOption')]
    places, own = {}, []
    for p in peers:
        ip = (p.get('TailscaleIPs') or [''])[0]
        where = p.get('Location') or {}
        if where.get('Country') and '.mullvad.' in p.get('DNSName', ''):
            old = places.get(where['Country'])
            if p.get('Online') and (not old or where.get('Priority', 0) > old['rank']):
                places[where['Country']] = dict(name=where['Country'], ip=ip, rank=where.get('Priority', 0), online=True)
        else:
            own.append(dict(name=p.get('HostName') or p.get('DNSName', '').split('.')[0], ip=ip, online=bool(p.get('Online'))))
    out = got.get('ExitNodeStatus') or {}
    used = next((p for p in (got.get('Peer') or {}).values() if out.get('ID') and p.get('ID') == out['ID']), None)
    where = (used or {}).get('Location') or {}
    exit_name = None
    if used:
        exit_name = where['Country'] if where.get('Country') and '.mullvad.' in used.get('DNSName', '') else used.get('HostName')
    return dict(on=got.get('BackendState') == 'Running', state=got.get('BackendState'), url=got.get('AuthURL') or '',
                exit=exit_name, answers=bool(out.get('Online', True)), names=prefs.get('accept-dns', 'true') == 'true',
                lan=prefs.get('exit-node-allow-lan-access') == 'true', known=bool(prefs),
                nodes=sorted(own, key=lambda n: (not n['online'], n['name'].casefold())) +
                sorted(places.values(), key=lambda n: n['name']))


def tail(*args, timeout=25):
    """None when it worked, 'allow' when this account may not, else a sentence."""
    ok, text = run('tailscale', *args, timeout=timeout)
    if ok:
        return None
    text = text.lower()
    return 'allow' if 'denied' in text or 'operator' in text or 'permission' in text else 'Tailscale could not do that'


def tail_allow():
    """Asks for the administrator's password once; this account can control Tailscale from then on."""
    return run('pkexec', shutil.which('tailscale') or 'tailscale', 'set', '--operator=' + getpass.getuser(), timeout=120)[0]


HOTSPOT = 'AsciiWm hotspot'


def ap_device():
    """The Wi-Fi card, when it can be a hotspot."""
    for line in (cmd('nmcli', '-t', '-f', 'DEVICE,TYPE', 'device', timeout=3) or '').splitlines():
        got = fields(line)
        if got[1:] == ['wifi'] and (cmd('nmcli', '-g', 'WIFI-PROPERTIES.AP', 'device', 'show', got[0], timeout=3) or '') == 'yes':
            return got[0]
    return None


def hotspot(found=None):
    """{'uuid', 'on', 'name', 'password'}; with a name and a password ready before there is one."""
    p = next((p for p in (profiles() if found is None else found) if p['type'] == WIFI and p['name'] == HOTSPOT), None)
    if not p:
        return dict(uuid=None, on=False, name=socket.gethostname()[:28] or 'AsciiWm', password='')
    got = settings(p['uuid'], WIFI + '.ssid', WIFI + '-security.psk', secret=True)
    return dict(uuid=p['uuid'], on=p['active'], name=got[WIFI + '.ssid'], password=got[WIFI + '-security.psk'])


def walled(device, folder=Path('/etc/ufw')):
    """Does the ufw firewall keep hotspot guests from getting an address?"""
    try:
        if not re.search(r'^ENABLED=yes', (folder / 'ufw.conf').read_text(), re.M):
            return False
        return not re.search(rf'^### tuple ### allow udp 67 .* in_{re.escape(device)}\b', (folder / 'user.rules').read_text(), re.M)
    except OSError:
        return False


GUESTS = '10.42.0.0/16'


def let_in(device):
    """Asks for the administrator's password. Opens addresses, names and the way out, only for guests of the hotspot."""
    if not re.fullmatch(r'[\w.-]{1,15}', device):
        return False
    rules = (f'allow in on {device} proto udp to any port 67', f'allow in on {device} from {GUESTS} to any port 53',
             f'route allow in on {device} from {GUESTS}')
    return run('pkexec', 'sh', '-c', ' && '.join(f'ufw {rule} comment "AsciiWm hotspot"' for rule in rules), timeout=120)[0]


def new_password():
    return ''.join(secrets.choice('abcdefghjkmnpqrstuvwxyz23456789') for _ in range(10))


def hotspot_start(name, password):
    """None when it is on the air, else a sentence."""
    if not 1 <= len(name.encode()) <= 32:
        return 'The name can have up to 32 characters'
    if not 8 <= len(password) <= 63 or not password.isascii() or not password.isprintable():
        return 'Wi-Fi passwords have 8 to 63 characters'
    if not shutil.which('dnsmasq', path=os.environ.get('PATH', '') + ':/usr/sbin:/sbin'):
        return 'Install dnsmasq first. The hotspot needs it to hand out addresses.'
    device = ap_device()
    if not device:
        return 'This Wi-Fi card cannot be a hotspot'
    old = hotspot()
    if old['uuid']:
        ok = modify(old['uuid'], **{'802-11-wireless__ssid': name, 'connection__interface-name': device})
        uuid = old['uuid']
    else:
        ok = run('nmcli', 'connection', 'add', 'type', 'wifi', 'ifname', device, 'con-name', HOTSPOT, 'autoconnect', 'no', 'ssid', name,
                 WIFI + '.mode', 'ap', 'ipv4.method', 'shared', 'ipv6.method', 'ignore', 'wifi-sec.key-mgmt', 'wpa-psk',
                 'wifi-sec.proto', 'rsn', 'wifi-sec.pairwise', 'ccmp', 'wifi-sec.group', 'ccmp')[0]
        uuid = hotspot()['uuid']
    if not ok or not uuid or not edit(uuid, WIFI + '-security.psk', password):
        return 'Could not save the hotspot'
    return None if run('nmcli', '--wait', '30', 'connection', 'up', 'uuid', uuid, timeout=35)[0] else 'The hotspot could not start'


def hotspot_stop():
    p = hotspot()
    return bool(p['uuid']) and run('nmcli', 'connection', 'down', 'uuid', p['uuid'], timeout=20)[0]


def invite(name, password, hidden=False):
    """What a phone reads from the code to join."""
    def safe(text):
        return re.sub(r'([\\;,:"])', r'\\\1', text)
    return f'WIFI:T:{"WPA" if password else "nopass"};S:{safe(name)};' + (f'P:{safe(password)};' if password else '') + 'H:true;' * hidden + ';'


def code(text):
    """The rows of a QR code as lists of 0 and 1, or None without qrencode."""
    ok, got = run('qrencode', '-t', 'ASCII', '-m', '0', '-o', '-', feed=text, timeout=5)
    rows = [[int(ch == '#') for ch in line[::2]] for line in got.splitlines()] if ok else []
    wide = max(map(len, rows), default=0)
    return [row + [0] * (wide - len(row)) for row in rows] if wide >= 21 else None


def share(p):
    """(name, password, hidden) of a saved network."""
    got = settings(p['uuid'], WIFI + '.ssid', WIFI + '-security.key-mgmt', WIFI + '-security.psk', WIFI + '.hidden', secret=True)
    if got[WIFI + '-security.key-mgmt'] not in ('', 'none', 'wpa-psk', 'sae'):
        return None
    return got[WIFI + '.ssid'], got[WIFI + '-security.psk'], got[WIFI + '.hidden'] == 'yes'


def hidden_join(ssid, password):
    """A network that does not tell its name. None when connected."""
    before = {p['uuid'] for p in profiles()}
    ok, text = run('nmcli', *(['--ask'] if password else []), 'device', 'wifi', 'connect', ssid, 'hidden', 'yes',
                   feed=password + '\n' if password else None, timeout=45)
    if ok:
        return None
    for p in profiles():
        if p['uuid'] not in before and p['type'] == WIFI:
            forget(p['uuid'])
    return 'No network with that name answers' if 'No network' in text else 'Could not connect. Check the name and the password.'


PROXY = 'org.gnome.system.proxy'


def proxy():
    """{'mode', 'host', 'port', 'url'}, or None where the desktop has no such setting."""
    mode = cmd('gsettings', 'get', PROXY, 'mode', timeout=3)
    if mode is None:
        return None
    def value(part, key):
        return (cmd('gsettings', 'get', PROXY + part, key, timeout=3) or '').strip("'")
    socks = bool(value('.socks', 'host')) and not value('.http', 'host')
    part = '.socks' if socks else '.http'
    return dict(mode=mode.strip("'"), host=('socks5://' if socks else '') + value(part, 'host'), port=value(part, 'port'),
                url=value('', 'autoconfig-url'))


def set_proxy(mode, text=''):
    """None, or a sentence. text: host:port, socks5://host:port, or the address of a setup file."""
    def put(part, key, value):
        return run('gsettings', 'set', PROXY + part, key, value)[0]
    if mode == 'manual':
        m = re.fullmatch(r'(?:(https?|socks5?h?)://)?(\[[0-9a-fA-F:]+\]|[\w.-]+):(\d{1,5})/?', text.strip())
        if not m or not 0 < int(m[3]) < 65536:
            return 'Write the proxy like 192.168.1.10:8080 or socks5://127.0.0.1:1080'
        socks = (m[1] or '').startswith('socks')
        for part, used in (('.http', not socks), ('.https', not socks), ('.socks', socks)):
            put(part, 'host', m[2] if used else '')
            put(part, 'port', m[3] if used else '0')
    elif mode == 'auto':
        if not re.fullmatch(r'(https?|file)://\S+', text.strip()):
            return 'Write the full address of the setup file, with https://'
        put('', 'autoconfig-url', text.strip())
    return None if put('', 'mode', mode) else 'Could not change the proxy'


def flight_file():
    return Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent')) / 'awm' / 'airplane'


def flying():
    return flight_file().exists() and 'enabled' not in fields(cmd('nmcli', '-t', '-f', 'WIFI', 'general', timeout=3) or '')


def fly(on):
    """Wi-Fi, mobile and Bluetooth off together. Coming back, only what was on before is switched on."""
    from desktop_data import bluetooth, bt_power, wifi, wifi_power
    if on:
        was = {'wifi': bool((wifi() or {}).get('on')), 'bluetooth': bool((bluetooth() or {}).get('on'))}
        flight_file().parent.mkdir(parents=True, exist_ok=True)
        flight_file().write_text(json.dumps(was))
        ok = run('nmcli', 'radio', 'all', 'off')[0]
        return (not was['bluetooth'] or bt_power(False)) and ok
    try:
        was = json.loads(flight_file().read_text())
    except (OSError, ValueError):
        was = {'wifi': True}
    flight_file().unlink(missing_ok=True)
    run('nmcli', 'radio', 'wwan', 'on')
    if was.get('bluetooth'):
        bt_power(True)
    return not was.get('wifi') or wifi_power(True)
