#!/usr/bin/python3
"""Unit tests for the process, layout, colour, update and watch tools."""
from decimal import Decimal
import contextlib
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

    def test_fullscreen_follows_bar_visibility(self):
        self.assertIn('fullscreen', dl.BAR_GROUPS['Tools'])
        dl.set_pref('bar_hide', sorted(set(dl.BAR_PARTS) - dl.BAR_FEW))
        self.assertIn('fullscreen', dl.bar_hidden())
        dl.set_pref('bar_hide', [])
        self.assertNotIn('fullscreen', dl.bar_hidden())

    def test_every_part_of_the_bar_has_one_home(self):
        homes = [name for names in dl.BAR_HOMES for name in names]
        self.assertEqual(len(homes), len(set(homes)))
        self.assertEqual(set(homes), (set(dl.BAR_PARTS) | set(dl.BAR_FIXED)) - {'date'})
        self.assertEqual(len(dl.BAR_HOMES), len(dl.BAR_PLACES))
        self.assertEqual(len(dl.BAR_HOMES), len(dl.BAR_FLOORS))

    def test_tools_go_where_they_are_put(self):
        homes = [list(names) for names in dl.BAR_HOMES]
        self.assertEqual(dl.bar_layout(), homes)
        dl.set_bar_layout(dl.bar_moved(dl.bar_layout(), 'notes', 4, 'clock'))
        got = dl.bar_layout()
        self.assertNotIn('notes', got[1])
        self.assertEqual(got[4][got[4].index('notes') + 1], 'clock')
        dl.set_bar_layout(dl.bar_moved(got, 'power', 0))
        self.assertEqual(dl.bar_layout()[0], ['zoom', 'radar', 'power'])
        self.assertEqual(sorted(n for names in dl.bar_layout() for n in names), sorted(n for names in homes for n in names))
        dl.set_bar_layout(homes)
        self.assertIsNone(dl.prefs()['bar_layout'])
        self.assertEqual(homes, dl.bar_layout())

    def test_one_step_crosses_groups_and_skips_what_is_hidden(self):
        places = [['a', 'b'], [], ['c', 'x', 'd'], ['e'], []]
        self.assertEqual(dl.bar_step(places, 'a', 1), [['b', 'a'], [], ['c', 'x', 'd'], ['e'], []])
        self.assertEqual(dl.bar_step(places, 'b', 1), [['a'], ['b'], ['c', 'x', 'd'], ['e'], []])
        self.assertEqual(dl.bar_step(places, 'c', 1, {'x'}), [['a', 'b'], [], ['x', 'd', 'c'], ['e'], []])
        self.assertEqual(dl.bar_step(places, 'd', 1), [['a', 'b'], [], ['c', 'x'], ['d', 'e'], []])
        self.assertEqual(dl.bar_step(places, 'c', -1), [['a', 'b'], ['c'], ['x', 'd'], ['e'], []])
        self.assertEqual(dl.bar_step(places, 'a', -1), places)
        for name in 'abcde':
            for by in (-1, 1):
                self.assertEqual(sorted(n for row in dl.bar_step(places, name, by) for n in row), list('abcdex'))

    def test_a_layout_from_another_version_or_a_damaged_one_loses_nothing(self):
        homes = [list(names) for names in dl.BAR_HOMES]
        for bad in ('x', 3, [], [[]], [1, 2, 3, 4, 5], {'a': 1}):
            self.assertEqual(dl.bar_layout(bad), homes)
        old = [[n for n in names if n not in ('ocr', 'gpu')] for names in homes]
        old[0].append('notes')
        old[1].remove('notes')
        old[3] += ['gone', 'zoom', 7, 'wifi']
        got = dl.bar_layout(old)
        self.assertEqual(got[1][got[1].index('clipboard') + 1], 'ocr')
        self.assertEqual(got[4][got[4].index('stats') + 1], 'gpu')
        self.assertEqual(got[0], ['zoom', 'radar', 'notes'])
        self.assertEqual(sorted(n for names in got for n in names), sorted(n for names in homes for n in names))
        self.assertEqual(dl.bar_layout([[], [], [], [], []])[0], ['zoom', 'radar'])

    def test_damaged_files_fall_back(self):
        for text in ('[]', 'nope', '{"bar_hide": "x"}'):
            dl.prefs_path().write_text(text)
            self.assertEqual(dl.bar_hidden(), set())
        dl.set_pref('bar_hide', ['date', 'unknown'])
        self.assertEqual(dl.bar_hidden(), {'date'})
        self.assertEqual(dl.bar_side(), 'top')
        for side, room in (('left', (70, 0, 0, 0)), ('right', (0, 0, 70, 0)), ('bottom', (0, 0, 0, 58)),
                           ('middle', (0, 58, 0, 0)), ([], (0, 58, 0, 0))):
            dl.set_pref('bar_side', side)
            self.assertEqual(dl.bar_room(), room)
            self.assertEqual(dl.bar_room({'layers': ['asciiwm-bar']}), room)
            self.assertEqual(dl.bar_room({'layers': ['awm-eye']}), (0, 0, 0, 0))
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
    def test_brightness_wheel_limits(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        for name, value in (('runtime', lambda: pathlib.Path(tmp.name)), ('night_gain', lambda: 100)):
            patch = mock.patch.object(dl, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        for key, level, target in (('brighter', 98, '100%'), ('dimmer', 7, '2%'), ('dimmer', 3, '1'), ('brighter', 0, '5%')):
            with mock.patch.object(dd, 'backlight', return_value=level), mock.patch.object(dd, 'cmd') as cmd:
                self.assertTrue(dd.change(key))
                cmd.assert_called_once_with('brightnessctl', '-c', 'backlight', 'set', target)
        with mock.patch.object(dd, 'backlight', return_value=None), mock.patch.object(dd, 'cmd') as cmd:
            self.assertFalse(dd.change('brighter'))
            cmd.assert_not_called()

    def test_gamma_goes_on_where_the_backlight_ends(self):
        screen = dict(light=10, gain=100)

        def cmd(*args):
            screen['light'] = 0 if args[-1] == '1' else int(args[-1].rstrip('%'))
            return ''

        def gain(value):
            screen['gain'] = max(25, min(100, value))
            return True
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(dl, 'runtime', lambda: pathlib.Path(tmp)), \
                mock.patch.object(dl, 'night_gain', lambda: screen['gain']), mock.patch.object(dl, 'start_night', gain), \
                mock.patch.object(dd, 'backlight', lambda: screen['light']), mock.patch.object(dd, 'cmd', cmd):
            steps = []
            for key in ['dimmer'] * 4 + ['brighter'] * 4:
                self.assertTrue(dd.change(key))
                steps.append((screen['light'], screen['gain']))
            self.assertEqual(steps, [(5, 100), (0, 100), (0, 95), (0, 90), (0, 95), (0, 100), (5, 100), (10, 100)])
            for _ in range(30):
                dd.change('dimmer')
            self.assertEqual((screen['light'], screen['gain'], dd.screen_level(), dd.screen_text(-75)), (0, 25, -75, 'γ 25%'))
            dd.level('brightness', 40)
            self.assertEqual((screen['light'], screen['gain']), (40, 100))
            dd.level('brightness', -30)
            self.assertEqual((screen['light'], screen['gain']), (0, 70))

    def test_the_lowest_backlight_step_counts_as_zero(self):
        for raw, want in (('a,backlight,1,10%,10', 0), ('a,backlight,7680,40%,19200', 40), ('', None)):
            with mock.patch.object(dd, 'cmd', return_value=raw):
                self.assertEqual(dd.backlight(), want)

    def test_volume_steps_keep_input_and_output_separate(self):
        with mock.patch.object(dd, 'cmd', return_value='') as cmd:
            for prefix, device in (('', dd.SINK), ('mic-', dd.MIC)):
                for key, step in (('louder', '5%+'), ('quieter', '5%-')):
                    self.assertTrue(dd.change(prefix + key))
                    cmd.assert_called_once_with('wpctl', 'set-volume', '-l', '1.0', device, step)
                    cmd.reset_mock()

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
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(os.environ, XDG_RUNTIME_DIR=tmp, XDG_STATE_HOME=tmp+'/state'):
            dd.awake_file().parent.mkdir()
            dd.awake_file().write_text(str(os.getpid()))
            self.assertIsNone(dd.awake_pid())
            with mock.patch('os.kill') as kill:
                dd.keep_awake(False)
            kill.assert_not_called()
            self.assertFalse(dd.awake_file().exists())

    def test_keep_awake_comes_back_until_it_is_switched_off(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(
                os.environ, XDG_RUNTIME_DIR=tmp, XDG_STATE_HOME=tmp+'/state'), \
                mock.patch.object(dd, 'AWAKE', ('sh', '-c', 'exec sleep 60', '--who=AsciiWm')):
            self.assertFalse(dd.awake_again())
            with mock.patch.object(dd, 'awake_pid', side_effect=lambda: dd.number(dd.awake_file())):
                self.assertTrue(dd.keep_awake(True))
                first = dd.awake_pid()
                self.assertFalse(dd.awake_again())
                os.kill(first, 9)
                os.waitpid(first, 0)
                dd.awake_file().unlink()
                self.assertTrue(dd.awake_again())
                self.assertNotEqual(dd.awake_pid(), first)
                dd.keep_awake(False)
                self.assertFalse(dd.awake_again())

    def test_keep_awake_and_the_lid(self):
        fake = lambda *extra: ('sh', '-c', 'exec sleep 60', *extra, '--who=AsciiWm')  # noqa: E731
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(
                os.environ, XDG_RUNTIME_DIR=tmp, XDG_STATE_HOME=tmp+'/state'), \
                mock.patch.object(dd, 'awake_pid', side_effect=lambda: dd.number(dd.awake_file())), \
                mock.patch.object(dd, 'AWAKE', fake()), mock.patch.object(dd, 'AWAKE_LID', ('false',)):
            self.assertFalse(dd.awake_lid())
            self.assertTrue(dd.set_awake_lid(True))
            self.assertIsNone(dd.awake_pid())
            self.assertTrue(dd.keep_awake(True))
            first = dd.awake_pid()
            self.assertFalse(dd.set_awake_lid(True))
            self.assertFalse(dd.awake_lid())
            self.assertNotEqual(dd.awake_pid(), first)
            self.assertFalse(pathlib.Path(f'/proc/{first}').exists())
            dd.keep_awake(False)
            path = pathlib.Path(tmp)/'devices'
            for text, lid in (('B: SW=1\n', True), ('B: SW=0\n', False), ('B: SW=4\n', False), ('B: SW=1 0\n', False), ('', False)):
                path.write_text(text)
                self.assertEqual(dd.has_lid(path), lid, text)
            self.assertIn(dd.has_lid(), (True, False))

    def test_logging_out_of_the_desktop_around_the_canvas(self):
        import importlib.machinery, importlib.util
        path = str(pathlib.Path(__file__).resolve().parents[1]/'bin/awm')
        loader = importlib.machinery.SourceFileLoader('awm_logout', path)
        awm = importlib.util.module_from_spec(importlib.util.spec_from_loader('awm_logout', loader))
        with mock.patch.dict(os.environ):
            loader.exec_module(awm)
        done = lambda rc, out='': mock.Mock(returncode=rc, stdout=out)  # noqa: E731
        for env, answers, want, rc in (
                (dict(HYPRLAND_INSTANCE_SIGNATURE='x', XDG_SESSION_ID='3'), [done(0, 'ok')], ['hl.dsp.exit()'], 0),
                (dict(HYPRLAND_INSTANCE_SIGNATURE='x'), [done(0, 'Invalid dispatcher'), done(0, 'ok')], ['hl.dsp.exit()', 'exit'], 0),
                (dict(HYPRLAND_INSTANCE_SIGNATURE='gone', XDG_SESSION_ID='3'), [done(4), done(4), done(0)], ['hl.dsp.exit()', 'exit', '3'], 0),
                (dict(SWAYSOCK='s'), [done(0)], ['exit'], 0), (dict(XDG_SESSION_ID='3'), [done(1)], ['3'], 1), ({}, [], [], 1)):
            with mock.patch.dict(os.environ, env, clear=True), mock.patch.object(awm, 'run', side_effect=answers) as run, \
                    contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(awm.host_logout(), rc, env)
                self.assertEqual([c.args[-1] for c in run.call_args_list], want)

    def test_weather(self):
        self.assertEqual([dd.sky(c)[0] for c in (0, 3, 61, 95, 1234)],
                         ['Clear', 'Cloudy', 'Rain', 'Thunderstorm', 'Unknown'])
        self.assertEqual((dd.degrees(20), dd.degrees(20, 'F')), ('20°', '68°'))
        for reply in (None, {}, {'current': {}}):
            with mock.patch.object(dd, 'ask_json', return_value=reply):
                self.assertIsNone(dd.forecast({'at': [0, 0]}))


class GraphicsCards(unittest.TestCase):
    """Made-up computers: each driver's files as the kernel lays them out."""
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        for name in ('drm', 'pci', 'proc', 'drivers', 'devices'):
            (self.root/name).mkdir()
        self.nodes, self.asked, self.answer = 128, [], {}

    def card(self, slot, driver, node=True, **files):
        dev = self.root/'devices'/slot
        (dev/'power').mkdir(parents=True)
        (self.root/'drivers'/driver).mkdir(exist_ok=True)
        (dev/'driver').symlink_to(self.root/'drivers'/driver)
        for name, text in files.items():
            self.put(dev, name.replace('__', '/'), text)
        if 'vendor' in files:
            (self.root/'pci'/slot).symlink_to(dev)
        if node:
            name = f'renderD{self.nodes}'
            self.nodes += 1
            (dev/'drm'/name).mkdir(parents=True)
            (self.root/'drm'/name).mkdir()
            (self.root/'drm'/name/'device').symlink_to(dev)
        return dev

    @staticmethod
    def put(dev, name, text):
        (dev/name).parent.mkdir(parents=True, exist_ok=True)
        (dev/name).write_text(f'{text}\n')

    def program(self, pid, fd, node, text):
        folder = self.root/'proc'/str(pid)
        (folder/'fd').mkdir(parents=True, exist_ok=True)
        (folder/'fdinfo').mkdir(exist_ok=True)
        if not (folder/'fd'/str(fd)).is_symlink():
            (folder/'fd'/str(fd)).symlink_to(f'/dev/dri/{node}')
        (folder/'fdinfo'/str(fd)).write_text('pos:\t0\n' + text)

    def ask(self, slots):
        self.asked.append(slots)
        return {s: self.answer[s] for s in slots if s in self.answer}

    def computer(self):
        return dd.Graphics(self.root/'drm', self.root/'pci', self.root/'proc', self.ask)

    def busy(self, before, after, seconds=2, driver='i915', **files):
        """What a card shows after a program's counters went from one text to the other."""
        self.card('gpu', driver, **files)
        clock = [10**9]
        with mock.patch.object(dd.time, 'monotonic_ns', lambda: clock[0]):
            g = self.computer()
            self.program(10, 3, 'renderD128', before)
            self.assertIsNone(g.look(0)[0]['busy'])
            clock[0] += seconds * 10**9
            self.program(10, 3, 'renderD128', after)
            return g.look(seconds)[0]

    def test_a_sleeping_or_idle_nvidia_card_is_left_alone(self):
        slot = '0000:01:00.0'
        dev = self.card(slot, 'nvidia', vendor='0x10de', device='0x28a1', **{'class': '0x030000'}, power__runtime_status='suspended')
        g = self.computer()
        self.assertTrue(g.look(0)[0]['asleep'])
        self.assertFalse(self.asked)
        self.put(dev, 'power/runtime_status', 'active')
        self.answer[slot] = dict(busy=.8, vram=(1024, 6141), heat=60, watts=30)
        self.assertEqual(g.look(3)[0]['busy'], .8)
        self.answer[slot] = dict(busy=.02, vram=(10, 6141), heat=40, watts=3)
        for now in (6, 9, 12, 25):
            self.assertEqual(g.look(now)[0]['busy'], .02)
        self.assertEqual(len(self.asked), 2)
        g.look(27)
        self.assertEqual(len(self.asked), 3)
        self.put(dev, 'power/runtime_status', 'suspended')
        self.assertEqual((g.look(60)[0]['asleep'], g.look(63)[0]['busy'], len(self.asked)), (True, None, 3))

    def test_only_the_nvidia_card_that_is_awake_is_asked(self):
        for slot, power in (('0000:01:00.0', 'suspended'), ('0000:02:00.0', 'active')):
            self.card(slot, 'nvidia', False, vendor='0x10de', **{'class': '0x030200'}, power__runtime_status=power)
        self.computer().look(0)
        self.assertEqual(self.asked, [['0000:02:00.0']])

    def test_what_nvidia_says(self):
        said = ('00000000:01:00.0, 37, 512, 6141, 61, 24.50\n'
                '00000000:02:00.0, [N/A], 100, 1024, 50, [Not Supported]\n')
        with mock.patch.object(dd, 'cmd', return_value=said):
            got = dd.ask_nvidia(['0000:01:00.0', '0000:02:00.0'])
        self.assertEqual(got['0000:01:00.0'], dict(busy=.37, vram=(512, 6141), heat=61, watts=24.5))
        self.assertEqual(got['0000:02:00.0'], dict(busy=None, vram=(100, 1024), heat=50, watts=None))
        with mock.patch.object(dd, 'cmd', return_value=None):
            self.assertEqual(dd.ask_nvidia(['x']), {})

    def test_amd(self):
        self.card('0000:03:00.0', 'amdgpu', vendor='0x1002', gpu_busy_percent='45', mem_info_vram_used=2**30,
                  mem_info_vram_total=2**33, hwmon__hwmon3__temp1_input='54000', hwmon__hwmon3__power1_average='31000000')
        got = self.computer().look(0)[0]
        self.assertEqual([got[k] for k in ('busy', 'vram', 'heat', 'watts')], [.45, (1024, 8192), 54, 31])

    def test_intel_counts_programs_and_each_client_once(self):
        text = 'drm-driver:\ti915\ndrm-client-id:\t{}\ndrm-engine-render:\t{} ns\ndrm-engine-video:\t{} ns\ndrm-engine-capacity-video:\t2\n'
        self.program(12, 6, 'renderD128', text.format(8, 10**9, 0))
        self.program(11, 5, 'renderD128', '')
        (self.root/'proc/11/fdinfo/5').unlink()
        (self.root/'proc/11/fdinfo/5').symlink_to(self.root/'proc/10/fdinfo/3')
        got = self.busy(text.format(7, 10**9, 0), text.format(7, 15*10**8, 3*10**9))
        self.assertAlmostEqual(got['busy'], .75)

    def test_a_program_that_just_started_counts_at_once(self):
        text = 'drm-client-id:\t{}\ndrm-engine-render:\t{} ns\n'
        self.card('gpu', 'i915')
        clock = [10**9]
        with mock.patch.object(dd.time, 'monotonic_ns', lambda: clock[0]):
            g = self.computer()
            self.program(10, 3, 'renderD128', text.format(1, 9*10**9))
            g.look(0)
            clock[0] += 2 * 10**9
            self.program(11, 3, 'renderD128', text.format(2, 10**9))
            self.assertAlmostEqual(g.look(2)[0]['busy'], .5)

    def test_new_intel_driver_counts_cycles(self):
        text = 'drm-driver:\txe\ndrm-client-id:\t3\ndrm-cycles-rcs:\t{}\ndrm-total-cycles-rcs:\t{}\ndrm-engine-capacity-rcs:\t1\n'
        self.assertAlmostEqual(self.busy(text.format(100, 1000), text.format(400, 2000), driver='xe')['busy'], .3)

    def test_boards_without_pci(self):
        for driver, engine, name in (('v3d', 'render', 'VideoCore'), ('panthor', 'panthor', 'Mali'), ('msm_dpu', 'gpu', 'Adreno'),
                                     ('etnaviv', '3D', 'Vivante')):
            with self.subTest(driver):
                self.setUp()
                text = f'drm-client-id:\t1\ndrm-engine-{engine}:\t%d ns\ndrm-cycles-{engine}:\t5\ndrm-maxfreq-{engine}:\t800000000 Hz\n'
                got = self.busy(text % 0, text % 10**9, driver=driver)
                self.assertEqual((got['name'], got['busy']), (name, .5))

    def test_a_counter_that_steps_back_is_no_work(self):
        text = 'drm-client-id:\t1\ndrm-engine-gfx:\t%d ns\n'
        self.assertEqual(self.busy(text % 500, text % 400)['busy'], 0)

    def test_old_intel_kernels_tell_how_long_it_rested(self):
        for path, driver in (('drm__card0__gt__gt0__rc6_residency_ms', 'i915'), ('drm__card0__power__rc6_residency_ms', 'i915'),
                             ('tile0__gt0__gtidle__idle_residency_ms', 'xe')):
            with self.subTest(path):
                self.setUp()
                dev = self.card('0000:00:02.0', driver, vendor='0x8086', **{path: 1000})
                g = self.computer()
                self.assertIsNone(g.look(0)[0]['busy'])
                self.put(dev, path.replace('__', '/'), 2500)
                self.assertAlmostEqual(g.look(2)[0]['busy'], .25)

    def test_unknown_load_is_not_called_zero(self):
        self.card('0000:01:00.0', 'nouveau', vendor='0x10de', **{'class': '0x030000'}, hwmon__hwmon1__temp1_input='48000')
        self.card('mali', 'panfrost', profiling='0')
        self.program(10, 3, 'renderD129', 'drm-client-id:\t1\ndrm-engine-fragment:\t0 ns\n')
        g = self.computer()
        g.look(0)
        cards = g.look(3)
        self.assertEqual([c['busy'] for c in cards], [None, None])
        self.assertFalse(self.asked)
        self.assertIn('load unknown · 48°C', dd.gpu_text(cards[0]))

    def test_what_is_no_card_and_cards_that_come_and_go(self):
        self.card('vgem', 'vgem')
        self.card('0000:05:00.0', 'vfio-pci', False, vendor='0x10de', **{'class': '0x030000'})
        g = self.computer()
        self.assertEqual(g.look(0), [])
        self.card('0000:06:00.0', 'amdgpu', vendor='0x1002', gpu_busy_percent='5')
        self.card('0000:00:02.0', 'i915', vendor='0x8086')
        self.assertEqual(g.look(30), [])
        self.assertEqual([c['busy'] for c in g.look(61)], [None, .05])

    def test_names(self):
        ids = self.root/'pci.ids'
        ids.write_text('# list\n1002  AMD\n\t15bf  Phoenix1 [Radeon 740M / 760M / 780M Graphics]\n'
                       '\t744c  Navi 31 [Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M]\n\t1638  Cezanne [Radeon Vega Series / Radeon Vega Mobile Series]\n'
                       '10de  NVIDIA\n\t28a1  AD107M [GeForce RTX 4050 Max-Q / Mobile]\n\t\t1043 28a1  Other\n8086  Intel\n\t56a0  DG2 [Arc A770]\n\ta7a8  Raptor Lake-P [UHD Graphics]\n\t0046  Core Processor\n')
        for n, (vendor, device, name) in enumerate((
                ('0x1002', '0x744c', 'Radeon RX 7900 XT/7900 XTX/…'), ('0x1002', '0x15bf', 'Radeon 740M / 760M / 780M'),
                ('0x1002', '0x1638', 'Radeon Vega'), ('0x10de', '0x28a1', 'RTX 4050'), ('0x8086', '0x56a0', 'Arc A770'), ('0x8086', '0xa7a8', 'UHD Graphics'),
                ('0x8086', '0x0046', 'Intel Core Processor'), ('0x8086', '0xffff', 'Intel graphics'), ('0x1af4', '0x0010', 'Virtual graphics'))):
            self.assertEqual(dd.card_name(self.card(f'c{n}', 'x', vendor=vendor, device=device), [ids]), name)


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

    def test_the_clock_reads_as_chosen(self):
        import datetime
        for hour, wide, short in ((0, '00:05', '12:05 AM'), (9, '09:05', '9:05 AM'), (12, '12:05', '12:05 PM'), (23, '23:05', '11:05 PM')):
            at = datetime.datetime(2026, 1, 2, hour, 5)
            for t in (at, at.timetuple()):
                for twelve, want in ((False, wide), (True, short)):
                    with mock.patch.object(dl, 'prefs', return_value={'clock_12': twelve}):
                        self.assertEqual(dl.clock_text(t), want)
                        self.assertEqual(dl.clock_text(t, half=False), want.split()[0])
        for kept, size in ((None, 1), (50, .5), (75, .75), (5, .5), (400, 1), ('50', 1), (True, 1)):
            with mock.patch.object(dl, 'prefs', return_value={} if kept is None else {'clock_size': kept}):
                self.assertEqual(dl.clock_size(), size)
        with mock.patch.object(dl, 'prefs', return_value={'clock_12': 'yes'}):
            self.assertEqual(dl.clock_half(at), '')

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

    def test_every_row_is_in_plain_words(self):
        try:
            import keysheet
        except (ImportError, ValueError):
            self.skipTest('needs GTK 4')
        rows = keysheet.build({'keys': [('alt+c', '', 'exec /x/awm center'), ('alt+grave', '', 'exec /x/awm widgets toggle bar')],
                               'mouse': [('alt+middle', 'on-window', 'maximize-window-snapped')]})
        self.assertEqual(rows['window'], [('Alt + C', 'Center it clear of the status bar'),
                                          ('Alt + C C', 'Tap twice: maximize, and back'),
                                          ('Alt + `', 'Show or hide the status bar')])
        self.assertEqual(rows['mouse'], [('Alt + middle click', 'Maximize with snapped neighbours — window')])


if __name__ == '__main__':
    sys.exit(unittest.main())
