"""Networks, VPNs, DNS and Bluetooth: what is read, what is refused, and that no password shows on a command line."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import desktop_data
import net_data as nd

try:
    import bt_data as bt
except (ImportError, ValueError):
    bt = None

HOME = dict(uuid='u1', type=nd.WIFI, active=True, auto=True, device='wlan0', name='Home')


class Calls:
    """Stands in for run(), cmd() and settings()."""
    def __init__(self, case, **settings):
        self.made, self.fed, self.settings = [], [], {k.replace('__', '.').replace('_', '-'): v for k, v in settings.items()}
        for name, act in (('run', self.run), ('cmd', self.cmd), ('settings', self.read)):
            patch = mock.patch.object(nd, name, act)
            patch.start()
            case.addCleanup(patch.stop)

    def run(self, *args, feed=None, timeout=0):
        self.made.append(args)
        self.fed.append(feed)
        return True, ''

    def cmd(self, *args, **_):
        self.made.append(args)
        return ''

    def read(self, _uuid, *keys, secret=False):
        return {k: self.settings.get(k, '') for k in keys}

    def changed(self):
        return {k: v for a in self.made if a[1:3] == ('connection', 'modify') for k, v in zip(a[5::2], a[6::2])}


class Names(unittest.TestCase):
    def setUp(self):
        for name, value in (('ask', lambda s, *_: 9.0), ('private', lambda s, n: True), ('resolved', lambda: True)):
            patch = mock.patch.object(nd, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_a_choice_sets_both_kinds_of_address(self):
        calls = Calls(self, ipv4__method='auto', ipv6__method='auto')
        self.assertIsNone(nd.set_dns(HOME, 'quad9'))
        got = calls.changed()
        self.assertEqual((got['ipv4.dns'], got['ipv6.dns']), ('9.9.9.9 149.112.112.112', '2620:fe::fe 2620:fe::9'))
        self.assertEqual((got['ipv4.ignore-auto-dns'], got['connection.dns-over-tls']), ('yes', 'default'))
        self.assertIn(('nmcli', 'device', 'reapply', 'wlan0'), calls.made)

    def test_encrypted_servers_carry_the_name_of_their_certificate(self):
        calls = Calls(self, ipv4__method='auto', ipv6__method='disabled')
        self.assertIsNone(nd.set_dns(HOME, 'cloudflare', secure=True))
        got = calls.changed()
        self.assertEqual(got['ipv4.dns'], '1.1.1.1#one.one.one.one 1.0.0.1#one.one.one.one')
        self.assertEqual(got['connection.dns-over-tls'], 'yes')
        self.assertNotIn('ipv6.dns', got)

    def test_a_silent_server_changes_nothing(self):
        calls = Calls(self)
        with mock.patch.object(nd, 'ask', return_value=None):
            self.assertIn('Nothing was changed', nd.set_dns(HOME, 'own', ['10.9.9.9']))
        with mock.patch.object(nd, 'private', return_value=False):
            self.assertIn('Nothing was changed', nd.set_dns(HOME, 'google', secure=True))
        self.assertEqual(calls.made, [])

    def test_automatic_keeps_names_working_with_a_fixed_address(self):
        calls = Calls(self, ipv4__method='manual', ipv4__gateway='192.168.1.1', ipv6__method='auto')
        self.assertIsNone(nd.set_dns(HOME, 'auto'))
        self.assertEqual(calls.changed()['ipv4.dns'], '192.168.1.1')

    def test_typed_addresses(self):
        self.assertEqual(nd.addresses(' 1.1.1.1, 2606:4700:4700::1111 '), ['1.1.1.1', '2606:4700:4700::1111'])
        for wrong in ('', 'one.one', '1.1.1', '1.1.1.1; rm -rf x', '1.1.1.1 ' * 5):
            self.assertIsNone(nd.addresses(wrong), wrong)

    def test_a_tunnel_that_answers_every_name(self):
        def links(what):
            return {'dns': {'wlan0': ['192.168.1.1'], 'tailscale0': ['100.100.100.100'], 'tun0': []},
                    'domain': {'wlan0': ['~.'], 'tun0': ['~.'], 'tailscale0': ['x.ts.net', '~.']}}[what]
        with mock.patch.object(nd, 'links', links):
            self.assertEqual(nd.taker('wlan0'), 'tailscale0')

    def test_questions_are_real_dns(self):
        self.assertEqual(nd.question('a.bc', 7).hex(), '0007' '0100' '0001' '0000' '0000' '0000' '0161' '026263' '00' '0001' '0001')


class Networks(unittest.TestCase):
    def test_fixed_addresses(self):
        calls = Calls(self)
        for address, gateway in (('192.168.1.5', '192.168.1.1'), ('x/24', 'y'), ('192.168.1.5/24', '192.168.2.1'), ('10.0.0.1/8', '10.0.0.1')):
            self.assertIsNotNone(nd.manual(HOME, address, gateway))
        self.assertEqual(calls.made, [])
        self.assertIsNone(nd.manual(HOME, '192.168.1.5/24', '192.168.1.1'))
        self.assertEqual(calls.changed()['ipv4.dns'], '192.168.1.1')

    def test_the_connection_below_a_tunnel(self):
        cable = dict(HOME, uuid='u2', type=nd.CABLE, device='eth0')
        with mock.patch.object(nd, 'cmd', return_value='default via 10.0.0.1 dev eth0 metric 100\ndefault via 10.0.0.1 dev wlan0 metric 600'):
            self.assertEqual(nd.main([dict(HOME, type='wireguard', device='wg0'), HOME, cable]), cable)
        self.assertIsNone(nd.main([dict(HOME, active=False)]))

    def test_saved_networks_go_by_their_own_name(self):
        rows = [dict(HOME, name='Home 1'), dict(HOME, uuid='u2', active=False), dict(HOME, uuid='u3', name='spot', active=False)]
        with mock.patch.object(nd, 'profiles', return_value=rows), \
                mock.patch.object(nd, 'cmd', return_value='Home\ninfrastructure\n\nHome\ninfrastructure\n\nMine\nap'):
            self.assertEqual({k: p['uuid'] for k, p in nd.saved().items()}, {'Home': 'u1'})
        with mock.patch.object(nd, 'profiles', return_value=rows), mock.patch.object(nd, 'cmd', return_value=None):
            self.assertEqual(set(nd.saved()), {'Home 1', 'Home', 'spot'})

    def test_codes_for_phones(self):
        self.assertEqual(nd.invite('a;b', 'c:"d\\'), r'WIFI:T:WPA;S:a\;b;P:c\:\"d\\;;')
        self.assertEqual(nd.invite('Free', ''), 'WIFI:T:nopass;S:Free;;')
        self.assertIn('H:true;', nd.invite('x', 'y', True))

    def test_passwords_stay_off_the_command_line(self):
        calls = Calls(self)
        nd.vpn('u1', True, 'top secret')
        nd.vpn_account('u1', 'bob', 'top, secret')
        nd.hidden_join('Cave', 'top secret')
        with mock.patch.object(nd, 'ap_device', return_value='wlan0'), mock.patch.object(nd.shutil, 'which', return_value='/x'), \
                mock.patch.object(nd, 'hotspot', return_value=dict(uuid='u9', on=False, name='', password='')):
            self.assertIsNone(nd.hotspot_start('Spot', 'top secret'))
        self.assertNotIn('secret', ' '.join(' '.join(a) for a in calls.made))
        self.assertIn('vpn.secrets.password:top secret\n', calls.fed)
        self.assertTrue(any(r'password=top\, secret' in (f or '') for f in calls.fed))
        self.assertFalse(nd.edit('u1', 'x', 'a\nremove'))

    def test_hotspot_rules(self):
        calls = Calls(self)
        for name, password in (('', 'long enough'), ('x' * 33, 'long enough'), ('Spot', 'short'), ('Spot', 'пароль пароль')):
            self.assertIsNotNone(nd.hotspot_start(name, password))
        self.assertEqual(calls.made, [])
        self.assertRegex(nd.new_password(), r'^[a-z2-9]{10}$')

    def test_a_firewall_in_front_of_the_hotspot(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            self.assertFalse(nd.walled('wlan0', folder))
            (folder/'ufw.conf').write_text('ENABLED=yes\n')
            (folder/'user.rules').write_text('### tuple ### allow udp 67 0.0.0.0/0 any 0.0.0.0/0 in_wlan0 comment=41\n')
            self.assertEqual([nd.walled(d, folder) for d in ('wlan0', 'wlan01', 'wlan1')], [False, True, True])
            (folder/'ufw.conf').write_text('ENABLED=no\n')
            self.assertFalse(nd.walled('wlan1', folder))
        calls = Calls(self)
        self.assertFalse(nd.let_in('wlan0; reboot'))
        self.assertEqual(calls.made, [])

    def test_vpn_files(self):
        calls = Calls(self)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(nd, 'profiles', side_effect=[[], [dict(HOME, uuid='new')]]):
            path = Path(tmp)/'Büro & Heim (2).conf'
            path.write_text('[Interface]\nPrivateKey = x\n')
            self.assertEqual(nd.vpn_add(path), ('Büro & Heim (2)', None))
            (Path(tmp)/'photo.ovpn').write_bytes(b'\xff\xd8\x00')
            (Path(tmp)/'note.conf').write_text('hello')
            for name in ('photo.ovpn', 'note.conf', 'missing.conf'):
                self.assertIsNone(nd.vpn_add(Path(tmp)/name)[0])
        file = next(a for a in calls.made if a[2] == 'import')[-1]
        self.assertRegex(Path(file).name, r'^[a-z0-9]{1,15}\.conf$')
        self.assertEqual(calls.changed(), {'connection.autoconnect': 'no', 'connection.id': 'Büro & Heim (2)'})
        self.assertIn(('nmcli', 'connection', 'down', 'uuid', 'new'), calls.made)

    def test_proxies(self):
        calls = Calls(self)
        for wrong in ('', 'host', 'host:0', 'host:70000', 'a b:80', 'ftp://x:1'):
            self.assertIsNotNone(nd.set_proxy('manual', wrong), wrong)
        self.assertIsNotNone(nd.set_proxy('auto', 'proxy.pac'))
        self.assertEqual(calls.made, [])
        self.assertIsNone(nd.set_proxy('manual', 'http://proxy.example:3128'))
        self.assertIn(('gsettings', 'set', nd.PROXY + '.https', 'host', 'proxy.example'), calls.made)

    def test_airplane_mode_brings_back_only_what_was_on(self):
        done = []
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(os.environ, XDG_RUNTIME_DIR=tmp), \
                mock.patch.multiple(desktop_data, wifi=lambda: {'on': True}, bluetooth=lambda: {'on': False},
                                    wifi_power=lambda on: done.append(('wifi', on)) or True, bt_power=lambda on: done.append(('bt', on)) or True), \
                mock.patch.object(nd, 'run', return_value=(True, '')):
            self.assertTrue(nd.fly(True))
            self.assertTrue(nd.flight_file().exists())
            self.assertTrue(nd.fly(False))
        self.assertEqual(done, [('wifi', True)])


@unittest.skipUnless(bt, 'needs GLib')
class Bluetooth(unittest.TestCase):
    def test_the_card_in_use_and_its_devices(self):
        found = {'/a/hci0': {bt.ADAPTER: {'Powered': False}}, '/a/hci1': {bt.ADAPTER: {'Powered': True}},
                 '/a/hci1/dev': {bt.DEVICE: {'Address': 'AA:BB:CC:DD:EE:01', 'Alias': 'Buds'}, 'org.bluez.Battery1': {'Percentage': 40}}}
        self.assertEqual(bt.adapter(found)[0], '/a/hci1')
        self.assertEqual(bt.device('AA:BB:CC:DD:EE:01', found)[1]['Battery'], 40)
        self.assertEqual((bt.adapter({}), bt.device('x', {})), ((None, {}), (None, {})))

    def test_sound_modes(self):
        cards = '''[{"name": "bluez_card.AA_BB_CC_DD_EE_01", "active_profile": "b", "profiles": {"off": {}, "a": {"description": "A"},
                  "b": {"description": "B", "available": true}, "c": {"available": false}}}]'''
        with mock.patch.object(bt, 'cmd', return_value=cards):
            self.assertEqual(bt.modes('AA:BB:CC:DD:EE:01'), [('a', 'A', False), ('b', 'B', True)])
            self.assertEqual(bt.modes('AA:BB:CC:DD:EE:02'), [])
        with mock.patch.object(bt, 'cmd', return_value=None):
            self.assertEqual(bt.modes('AA:BB:CC:DD:EE:01'), [])

    def test_only_real_files_to_real_addresses(self):
        self.assertIsNotNone(bt.send('AA:BB:CC:DD:EE:01', '/no/such/file'))
        self.assertIsNotNone(bt.send('--help', __file__))


if __name__ == '__main__':
    unittest.main()
