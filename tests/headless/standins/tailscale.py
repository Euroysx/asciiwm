#!/usr/bin/python3
"""Tailscale for tests: keeps its choices in $FAKE/ts.json."""
import json
import os
import sys

at = os.environ['FAKE'] + '/ts.json'
s, a = json.load(open(at)), sys.argv[1:]
with open(os.environ['FAKE'] + '/log', 'a') as log:
    log.write('tailscale ' + ' '.join(a) + '\n')
NODES = {'n1': ('box', '100.64.0.1', None), 'n2': ('ch-zrh-wg-001', '100.64.0.2', 'Switzerland'), 'n3': ('jp-tyo-wg-001', '100.64.0.3', 'Japan')}
if a[0] == 'status':
    peers = {k: dict(ID=k, HostName=h, DNSName=h + ('.mullvad.ts.net.' if c else '.tail1.ts.net.'), TailscaleIPs=[ip], Online=True,
                     ExitNodeOption=True, **({'Location': dict(Country=c, Priority=100)} if c else {})) for k, (h, ip, c) in NODES.items()}
    used = next((k for k, v in NODES.items() if v[1] == s['exit']), None)
    print(json.dumps(dict(BackendState='Running' if s['on'] else 'Stopped', Peer=peers,
                          ExitNodeStatus=dict(ID=used, Online=True) if used else None)))
elif a[0] == 'get':
    print(f"NAME VALUE\naccept-dns {str(s['dns']).lower()}\nexit-node-allow-lan-access {str(s['lan']).lower()}")
elif not s['allowed'] and '--operator=' not in ' '.join(a):
    print('Access denied: prefs write access denied\nUse sudo tailscale, or set --operator=$USER to not require root.')
    sys.exit(1)
else:
    s['on'] = {'up': True, 'down': False}.get(a[0], s['on'])
    for part in a[1:]:
        k, _, v = part.partition('=')
        if k == '--exit-node':
            s['exit'] = v
        elif k == '--accept-dns':
            s['dns'] = v == 'true'
        elif k == '--exit-node-allow-lan-access':
            s['lan'] = v == 'true'
        elif k == '--operator':
            s['allowed'] = True
    with open(at + '.new', 'w') as f:
        json.dump(s, f)
    os.replace(at + '.new', at)
