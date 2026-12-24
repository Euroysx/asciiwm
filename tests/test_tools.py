#!/usr/bin/python3
"""Unit tests for the process, layout, colour, update and watch tools."""
from decimal import Decimal
import io
import json
import os
import pathlib
import re
import sys
import tempfile
import time
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib')]
import awmlib as dl  # noqa: E402
# Before widget_tools: that puts an installed copy first on the path, and this would test it instead.
from widgets import desktop_data as dd  # noqa: E402
from widgets import gadgets  # noqa: E402
from widgets.extra_models import lot_size  # noqa: E402
import widget_tools  # noqa: E402
assert pathlib.Path(dd.__file__).is_relative_to(ROOT), dd.__file__


def win(i, app, title='', at=(0, 0)):
    return {'id': i, 'app_id': app, 'title': title, 'position': list(at), 'size': [100, 100]}


class Layouts(unittest.TestCase):
    def test_two_windows_of_one_app_are_matched_once_each(self):
        live = [win(1, 'foot', 'a'), win(2, 'foot', 'b')]
        got = dl.match_layout([win(0, 'foot', 'b'), win(0, 'foot', 'gone'), win(0, 'foot', 'x')], live)
        self.assertEqual([g and g['id'] for g in got], [2, 1, None])

    def test_windows_programs_and_protected_apps_are_left_alone(self):
        live = [win(1, 'terminal64.exe'), win(2, 'Ledger'), win(3, 'awm-notes')]
        self.assertEqual(dl.match_layout([win(0, w['app_id']) for w in live], live[:1] + live[2:]), [None]*3)
        with mock.patch.dict(os.environ, AWM_PROTECT='ledger'):
            self.assertTrue(dl.hands_off(live[1]))
        self.assertTrue(dl.hands_off(live[0]))
        self.assertFalse(dl.hands_off(win(4, 'firefox')))

    def test_session_records_cards_but_not_overlays_or_apps(self):
        st = {'windows': [win(1, 'awm-todo', at=(3.4, -2)), win(2, 'firefox'), win(3, 'awm-keysheet')],
              'pinned': [win(4, 'asciiwm.hud')], 'layers': ['awm-settings']}
        self.assertEqual(dl.session_widgets(st), {'todo': [3, -2], 'hud': None})


class Stored(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = pathlib.Path(self.tmp.name)
        patch = mock.patch.dict(os.environ, XDG_STATE_HOME=str(self.root/'state'), AWM_ROOT=str(self.root))
        patch.start()
        self.addCleanup(patch.stop)

    def test_damaged_files_fall_back(self):
        for text in ('[]', 'nope', '{"bar_hide": "x"}'):
            dl.prefs_path().write_text(text)
            self.assertEqual(dl.bar_hidden(), set())
        dl.set_pref('bar_hide', ['date', 'unknown'])
        self.assertEqual(dl.bar_hidden(), {'date'})
        (dl.awm_state()/'places.json').write_text('{"a": {"camera": [1]}, "b": {"camera": [1, 2], "zoom": 0.5}}')
        self.assertEqual(list(dl.places()), ['b'])

    def test_backups_skip_duplicates_and_keep_the_newest(self):
        if not (self.root/'config.toml').parent.samefile(dl.root()):
            self.skipTest('root is fixed in this install')
        for i in range(4):
            (self.root/'config.toml').write_text(f'a = {i}\n')
            with mock.patch.object(dl.time, 'strftime', return_value=f'2026010{i}-000000'):
                first = dl.backup_config(keep=3)
                self.assertEqual(dl.backup_config(keep=3), first)
        self.assertEqual([p.read_text() for p in dl.backups()], ['a = 3\n', 'a = 2\n', 'a = 1\n'])


class Tools(unittest.TestCase):
    def test_desktop_and_windows_programs_cannot_be_ended(self):
        for comm, argv in (('main', ['C:\\Program Files\\MT5\\terminal64.exe']), ('metaeditor64.ex', ['x']),
                           ('asciiwm', ['asciiwm']), ('Hyprland', ['Hyprland']), ('wineserver', ['wineserver'])):
            self.assertTrue(gadgets.kept(comm, argv), comm)
        self.assertFalse(gadgets.kept('firefox', ['/usr/bin/firefox']))

    def test_a_reused_pid_is_never_ended(self):
        with mock.patch('signal.pidfd_send_signal') as send:
            self.assertFalse(gadgets.end_process((os.getppid(), 1)))
            self.assertFalse(gadgets.end_process(next(k for k in gadgets.processes() if k[0] == os.getpid())))
        send.assert_not_called()

    def test_busiest_counts_only_time_since_the_last_look(self):
        tick = os.sysconf('SC_CLK_TCK')
        before = {(1, 1): ('a', 500, 10, False)}
        now = {(1, 1): ('a', 500+tick, 10, False), (2, 1): ('new', 9999, 99, False)}
        self.assertEqual([(r[1], r[2]) for r in gadgets.busiest(before, now, 2)], [('a', 50), ('new', 0)])
        self.assertEqual(gadgets.busiest(before, now, 2, 'memory')[0][1], 'new')

    def test_a_program_that_is_not_installed_is_an_answer_not_a_crash(self):
        for module in (dl, widget_tools):
            r = module._run('no-such-program-here')
            self.assertEqual((r.returncode, r.stdout), (127, ''))

    def test_updates(self):
        rows = gadgets.parse_updates('\x1b[1mlinux-cachyos\x1b[0m 1-1 -> 1-2\n:: noise\nnano 8 -> 9\n', 'repo')
        self.assertEqual(rows, [['linux-cachyos', '1-1', '1-2', 'repo'], ['nano', '8', '9', 'repo']])
        hits = [n for n in ('linux-cachyos-headers', 'linux', 'nvidia-utils', 'mesa', 'glibc', 'linuxdoc', 'nano')
                if gadgets.RESTART.match(n)]
        self.assertEqual(hits, ['linux-cachyos-headers', 'linux', 'nvidia-utils', 'mesa', 'glibc'])

    def test_palette_orders_by_area_and_merges_near_colours(self):
        import cairo
        s = cairo.ImageSurface(cairo.FORMAT_RGB24, 100, 100)
        c = cairo.Context(s)
        for rgb, height in (((1, 0, 0), 100), ((.98, 0, 0), 60), ((0, 0, 1), 30)):
            c.set_source_rgb(*rgb)
            c.rectangle(0, 0, 100, height)
            c.fill()
        out = io.BytesIO()
        s.write_to_png(out)
        got = gadgets.palette(out.getvalue())
        self.assertEqual((len(got), got[-1]), (2, '#0000FF'))
        self.assertEqual(gadgets.colour_text('#86E0D1', 'MQL5'), "C'134,224,209'")

    def test_watch_list_is_checked_and_never_a_shell_line(self):
        self.assertEqual(gadgets.watches('[{"name": " A ", "command": ["df"], "every": 1}]'), [('A', ['df'], 5)])
        for bad in ('[{"name": "A", "command": "rm -rf x"}]', '[{"name": "", "command": ["df"]}]',
                    '[{"name": "A", "command": []}]', '{}x'):
            with self.assertRaises((ValueError, KeyError)):
                gadgets.watches(bad)
        gadgets.watches(json.dumps(gadgets.WATCH_SAMPLE))
        self.assertEqual(gadgets.run_watch(['printf', '\x1b[31mhi']), (True, 'hi'))
        self.assertFalse(gadgets.run_watch(['/no/such/program'])[0])


class Connections(unittest.TestCase):
    def test_names_with_colons_and_hidden_networks(self):
        listing = '*:70:WPA2:Home\n :90:WPA2:Home\n :50::Cafe\\: free\n :80:WPA2:\n :40:WPA2 802.1X:Work\nbroken'
        with mock.patch.object(dd, 'cmd', side_effect=['enabled:enabled', listing]):
            got = dd.wifi()
        self.assertEqual([(n['ssid'], n['active'], n['secure']) for n in got['networks']],
                         [('Home', True, True), ('Cafe: free', False, False), ('Work', False, True)])
        self.assertTrue(got['networks'][2]['enterprise'])
        with mock.patch.object(dd, 'cmd', return_value='missing:enabled'):
            self.assertIsNone(dd.wifi())

    def test_password_is_piped_and_a_failed_profile_is_removed(self):
        calls = []
        with mock.patch.object(dd, 'known_networks', side_effect=[set(), {'Net'}]), \
                mock.patch.object(dd, 'cmd', side_effect=lambda *a, **k: calls.append(a)), \
                mock.patch.object(dd.sp, 'run', return_value=mock.Mock(returncode=4, stdout='Secrets were required')) as run:
            self.assertEqual(dd.wifi_join('Net', 'top secret'), 'password')
        self.assertNotIn('top secret', ' '.join(run.call_args.args[0]))
        self.assertEqual(run.call_args.kwargs['input'], 'top secret\n')
        self.assertEqual(calls, [('nmcli', 'connection', 'delete', 'id', 'Net')])

    def test_a_saved_profile_survives_a_failed_join(self):
        with mock.patch.object(dd, 'known_networks', return_value={'Net'}), mock.patch.object(dd, 'cmd') as cmd, \
                mock.patch.object(dd.sp, 'run', return_value=mock.Mock(returncode=4, stdout='timeout')):
            self.assertEqual(dd.wifi_join('Net'), 'Could not connect')
        cmd.assert_not_called()

    def test_bluetooth_rejects_anything_but_an_address(self):
        with mock.patch.object(dd, 'cmd') as cmd:
            self.assertFalse(dd.bt_connect('--help') or dd.bt_pair('x; ls'))
        cmd.assert_not_called()

    def test_rates_stay_short(self):
        self.assertEqual([dd.rate(v) for v in (0, 999, 1000, 1024*999.7, 5*1024**2, 80*1024**2)],
                         ['0B', '999B', '1K', '1.0M', '5.0M', '80M'])
        self.assertTrue(all(len(dd.rate(10**i)) <= 4 for i in range(12)))

    def test_keep_awake_never_trusts_a_reused_pid(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(os.environ, XDG_RUNTIME_DIR=tmp):
            dd.awake_file().parent.mkdir()
            dd.awake_file().write_text(str(os.getpid()))
            self.assertIsNone(dd.awake_pid())
            with mock.patch('os.kill') as kill:
                dd.keep_awake(False)
            kill.assert_not_called()
            self.assertFalse(dd.awake_file().exists())

    def test_weather(self):
        self.assertEqual([dd.sky(c)[0] for c in (0, 3, 61, 95, 1234)],
                         ['Clear', 'Cloudy', 'Rain', 'Thunderstorm', 'Unknown'])
        self.assertEqual((dd.degrees(20), dd.degrees(20, 'F')), ('20°', '68°'))
        for reply in (None, {}, {'current': {}}):
            with mock.patch.object(dd, 'ask_json', return_value=reply):
                self.assertIsNone(dd.forecast({'at': [0, 0]}))


class GraphicsCard(unittest.TestCase):
    def card(self, tmp, **files):
        p = pathlib.Path(tmp)/'0000:01:00.0'
        (p/'power').mkdir(parents=True, exist_ok=True)
        for name, text in files.items():
            (p/name.replace('runtime', 'power/runtime')).write_text(text)
        return pathlib.Path(tmp)

    def test_a_sleeping_or_idle_nvidia_card_is_left_alone(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.card(tmp, vendor='0x10de\n', **{'class': '0x030000\n'}, runtime_status='suspended\n')
            load, asked = [80], []

            def ask():
                asked.append(1)
                return 'RTX 4050', (load[0], 1024, 6141, 60, '30')
            g = dd.Gauge(root, ask)
            self.assertIsNone(g.look(0)[1])
            self.assertFalse(asked)  # asking would wake it
            self.card(tmp, runtime_status='active\n')
            self.assertEqual(g.look(3), ('RTX 4050', .8, (1024, 6141), 60))
            load[0] = 2
            g.look(6)
            for now in (9, 12, 25):
                g.look(now)
            self.assertEqual(len(asked), 2)
            g.look(27)
            self.assertEqual(len(asked), 3)
            self.card(tmp, runtime_status='suspended\n')
            self.assertEqual(g.look(60), ('RTX 4050', None, None, None))
            self.assertEqual(len(asked), 3)

    def test_amd_and_no_gauge(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.card(tmp, vendor='0x8086', **{'class': '0x030000'})
            self.assertIsNone(dd.Gauge(root).look(0))
            self.card(tmp, vendor='0x1002', gpu_busy_percent='45', mem_info_vram_used=str(2**30), mem_info_vram_total=str(2**33))
            self.assertEqual(dd.Gauge(root).look(0), ('Radeon', .45, (1024, 8192), None))


class Risk(unittest.TestCase):
    def size(self, *values):
        return lot_size(*map(Decimal, values))

    def test_risk_is_never_exceeded(self):
        lots, money, small = self.size('2000', '1', '150', '1', '0.01', '0.01')
        self.assertEqual((lots, money, small), (Decimal('0.13'), Decimal('19.50'), False))
        self.assertEqual(self.size('1000', '1', '100', '1', '0.01', '0.01')[0], Decimal('0.10'))

    def test_smallest_lot_is_flagged_when_it_risks_more(self):
        lots, money, small = self.size('100', '1', '500', '1', '0.01', '0.01')
        self.assertEqual((lots, money, small), (Decimal('0.01'), Decimal('5.00'), True))

    def test_zero_and_negative_inputs(self):
        for bad in (('0', '1', '1', '1', '1', '1'), ('1', '1', '-1', '1', '1', '1'), ('1', '101', '1', '1', '1', '1')):
            with self.assertRaises(ValueError):
                self.size(*bad)


class TradingTerminal(unittest.TestCase):
    def test_terminal_is_matched_by_program_and_prefix(self):
        with tempfile.TemporaryDirectory() as tmp:
            proc = pathlib.Path(tmp)
            for pid, argv, prefix in ((1, b'vim\0-p\0terminal64.exe', b'/a'), (2, b'C:\\MT5\\Terminal64.exe\0', b'/live')):
                (proc/str(pid)).mkdir()
                (proc/str(pid)/'cmdline').write_bytes(argv)
                (proc/str(pid)/'environ').write_bytes(b'A=1\0WINEPREFIX=' + prefix + b'\0')
            self.assertTrue(dd.terminal_running(proc=proc))
            self.assertTrue(dd.terminal_running('/live', proc))
            self.assertFalse(dd.terminal_running('/a', proc))

    def test_a_stale_record_file_is_not_a_recording(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(os.environ, XDG_RUNTIME_DIR=tmp):
            self.assertFalse(dd.recording())
            (pathlib.Path(tmp)/'awm').mkdir()
            (pathlib.Path(tmp)/'awm/record.lock').write_text(str(os.getpid()))
            self.assertFalse(dd.recording())

    def test_bar_parts_are_consistent(self):
        source = (ROOT/'widgets/bar.py').read_text()
        order = set(re.findall(r"'(\w+)'", re.search(r'DROP_ORDER = \((.*?)\)', source, re.S)[1]))
        self.assertLessEqual(order | dl.BAR_FEW, set(dl.BAR_PARTS))
        self.assertFalse(order & (dl.BAR_FEW - {'date'}))
        cli = (ROOT/'bin/awm').read_text()
        self.assertEqual(*(re.search(r"^ZEN_MARK = (.+)$", t, re.M)[1] for t in (source, cli)))


class KeySheet(unittest.TestCase):
    def test_columns_are_even_and_lose_nothing(self):
        try:
            import keysheet
        except (ImportError, ValueError):
            self.skipTest('needs GTK 4')
        sections = [('Apps', [(f'a{n}', '') for n in range(8)]), ('Canvas', [(f'c{n}', '') for n in range(41)]),
                    ('Empty', []), ('Windows', [(f'w{n}', '') for n in range(30)]), ('Mouse', [('m', '')])]
        for count in (1, 2, 3):
            columns = keysheet.balance(sections, count)
            self.assertLessEqual(len(columns), count)
            self.assertEqual([r for c in columns for _t, rows in c for r in rows], [r for _t, rows in sections for r in rows])
            long = [sum(len(rows) + 2 for _t, rows in c) for c in columns]
            self.assertLess(max(long) - min(long), 14, long)


if __name__ == '__main__':
    sys.exit(unittest.main())
