#!/usr/bin/python3
"""NetworkManager for tests: keeps its connections in $FAKE/nm.json and writes every call to $FAKE/log."""
import json
import os
import sys
import uuid

AIR = '802-11-wireless'
at = os.environ['FAKE'] + '/nm.json'
args = sys.argv[1:]
said = sys.stdin.read() if not sys.stdin.isatty() else ''
s = json.load(open(at))
cons = s['cons']
with open(os.environ['FAKE'] + '/log', 'a') as log:
    log.write('nmcli ' + ' '.join(args) + '\n')
want, words, skip = [], [], False
for i, a in enumerate(args):
    if skip:
        skip = False
    elif a in ('-f', '-g'):
        want, skip = args[i+1].split(','), True
    elif a in ('-e', '--wait'):
        skip = True
    elif a not in ('-t', '-s', '--ask'):
        words.append(a)


def save():
    with open(at + '.new', 'w') as f:
        json.dump(s, f)
    os.replace(at + '.new', at)


def fail(text, code=4):
    print('Error: ' + text)
    sys.exit(code)


def by(key, value):
    return next((c for c in cons if c[key] == value), None)


def ssid(name):
    return next((c for c in cons if c['p'].get(AIR + '.ssid') == name), None)


def up(c):
    for o in cons:
        if o['type'] == c['type'] == AIR:
            o['on'] = False
    c['on'] = True


def table(row):
    print(':'.join(row[k].replace('\\', '\\\\').replace(':', '\\:') for k in want))


def new(name, kind, dev, on, p):
    cons.append(dict(uuid=str(uuid.uuid4()), name=name, type=kind, dev=dev, on=on, p=p))
    return cons[-1]


one, two = (words + ['', ''])[:2]
live = next((c for c in cons if c['on'] and c['type'] == AIR), None)
if one == 'general':
    table({'WIFI-HW': 'enabled', 'WIFI': 'enabled' if s['radio'] else 'disabled'})
elif one == 'radio' and two in ('all', 'wifi'):
    s['radio'] = words[2] == 'on'
elif words[:3] == ['device', 'wifi', 'list']:
    for name, sec, level in s['air']:
        c = ssid(name)
        table({'IN-USE': '*' if c and c['on'] else ' ', 'SIGNAL': str(level), 'SECURITY': sec, 'SSID': name})
elif words[:3] == ['device', 'wifi', 'connect']:
    name, hidden = words[3], words[4:] == ['hidden', 'yes']
    if name not in [a[0] for a in s['air']] and not (hidden and name == 'Cave'):
        fail('No network with SSID found.', 10)
    c = ssid(name)
    if not c and name in ('Cave', 'Neighbour') and said != 'right horse\n':
        fail('Secrets were required, but not provided.')
    up(c or new(name, AIR, 'wlan9', False, {AIR + '.ssid': name, AIR + '.hidden': 'yes' if hidden else 'no',
                                            AIR + '-security.psk': said.strip(), AIR + '-security.key-mgmt': 'wpa-psk'}))
elif one == 'device' and two == 'disconnect':
    for c in cons:
        c['on'] = c['on'] and c['dev'] != words[2]
elif one == 'device' and two == 'show':
    print('yes' if want == ['WIFI-PROPERTIES.AP'] else
          'GENERAL.DEVICE:wlan9\nGENERAL.HWADDR:02:11:22:33:44:55\nCAPABILITIES.SPEED:270 Mb/s\nAP[1].IN-USE:*\nAP[1].BAND:5 GHz\nAP[1].CHAN:36\n'
          'IP4.ADDRESS[1]:192.168.7.20/24\nIP4.GATEWAY:192.168.7.1\nIP4.DNS[1]:192.168.7.1')
elif one == 'device' and not two:
    table({'DEVICE': 'wlan9', 'TYPE': 'wifi', 'STATE': 'connected' if live else 'disconnected',
           'CON-UUID': live['uuid'] if live else '', 'CONNECTION': live['name'] if live else ''})
elif one == 'connection' and two == 'show' and len(words) == 2:
    for c in cons:
        table({'UUID': c['uuid'], 'TYPE': c['type'], 'ACTIVE': 'yes' if c['on'] else 'no', 'DEVICE': c['dev'] if c['on'] else '',
               'AUTOCONNECT': c['p'].get('connection.autoconnect', 'yes'), 'NAME': c['name']})
elif one == 'connection' and two == 'show':
    usual = {'connection.autoconnect': 'yes', 'ipv4.method': 'auto', 'ipv6.method': 'auto', 'connection.metered': 'unknown'}
    print('\n\n'.join('\n'.join('<hidden>' if '-s' not in args and k.endswith('psk') else by('uuid', u)['p'].get(k, usual.get(k, ''))
                                for k in want) for u in words[3::2]))
elif one == 'connection' and two == 'modify':
    c = by('uuid', words[3])
    for k, v in zip(words[4::2], words[5::2]):
        if k == 'connection.id':
            c['name'] = v
        elif k == '+vpn.data':
            c['p']['vpn.data'] = c['p'].get('vpn.data', '').replace('password-flags = 1', 'password-flags = 0')
        else:
            c['p'][k] = '2' if (k, v) == ('connection.dns-over-tls', 'yes') else v.replace(' ', ',') if k.endswith('.dns') else v
elif one == 'connection' and two == 'edit':
    _, k, v = said.splitlines()[0].split(' ', 2)
    by('uuid', words[3])['p'][k] = v
elif one == 'connection' and two == 'add':
    pairs = dict(zip(words[2::2], words[3::2]))
    new(pairs['con-name'], AIR, 'wlan9', False, {AIR + '.ssid': pairs['ssid'], AIR + '.mode': 'ap'})
elif one == 'connection' and two == 'import':
    guard = words[3] == 'wireguard'
    new('imported', 'wireguard' if guard else 'vpn', 'tun7', guard,
        {} if guard else {'vpn.data': 'connection-type = password, password-flags = 1'})
elif one == 'connection' and two == 'delete':
    cons.remove(by('uuid' if words[2] == 'uuid' else 'name', words[3]))
elif one == 'connection' and two == 'down':
    by('uuid', words[3])['on'] = False
elif one == 'connection' and two == 'up':
    c = by('uuid', words[3])
    if c['type'] == 'vpn' and 'password-flags = 1' in c['p']['vpn.data'] and said != 'vpn.secrets.password:open sesame\n':
        fail('Connection activation failed: No valid secrets')
    up(c)
save()
