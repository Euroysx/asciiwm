#!/usr/bin/python3
"""Unit tests for the process, layout, colour, update and watch tools."""
import io
import json
import os
import pathlib
import sys
import tempfile
import time
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib')]
import driftlib as dl  # noqa: E402
from widgets import gadgets  # noqa: E402


def win(i, app, title='', at=(0, 0)):
    return {'id': i, 'app_id': app, 'title': title, 'position': list(at), 'size': [100, 100]}


class Layouts(unittest.TestCase):
    def test_two_windows_of_one_app_are_matched_once_each(self):
        live = [win(1, 'foot', 'a'), win(2, 'foot', 'b')]
        got = dl.match_layout([win(0, 'foot', 'b'), win(0, 'foot', 'gone'), win(0, 'foot', 'x')], live)
        self.assertEqual([g and g['id'] for g in got], [2, 1, None])

    def test_windows_programs_and_protected_apps_are_left_alone(self):
        live = [win(1, 'terminal64.exe'), win(2, 'Ledger'), win(3, 'drift-notes')]
        self.assertEqual(dl.match_layout([win(0, w['app_id']) for w in live], live[:1] + live[2:]), [None]*3)
        with mock.patch.dict(os.environ, DRIFT_PROTECT='ledger'):
            self.assertTrue(dl.hands_off(live[1]))
        self.assertTrue(dl.hands_off(live[0]))
        self.assertFalse(dl.hands_off(win(4, 'firefox')))

    def test_session_records_cards_but_not_overlays_or_apps(self):
        st = {'windows': [win(1, 'drift-todo', at=(3.4, -2)), win(2, 'firefox'), win(3, 'drift-keysheet')],
              'pinned': [win(4, 'dcanvas.hud')], 'layers': ['drift-settings']}
        self.assertEqual(dl.session_widgets(st), {'todo': [3, -2], 'hud': None})


class Stored(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = pathlib.Path(self.tmp.name)
        patch = mock.patch.dict(os.environ, XDG_STATE_HOME=str(self.root/'state'), DRIFT_ROOT=str(self.root))
        patch.start()
        self.addCleanup(patch.stop)

    def test_damaged_files_fall_back(self):
        for text in ('[]', 'nope', '{"bar_hide": "x"}'):
            dl.prefs_path().write_text(text)
            self.assertEqual(dl.bar_hidden(), set())
        dl.set_pref('bar_hide', ['date', 'unknown'])
        self.assertEqual(dl.bar_hidden(), {'date'})
        (dl.drift_state()/'places.json').write_text('{"a": {"camera": [1]}, "b": {"camera": [1, 2], "zoom": 0.5}}')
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
                           ('driftwm', ['driftwm']), ('Hyprland', ['Hyprland']), ('wineserver', ['wineserver'])):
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


if __name__ == '__main__':
    sys.exit(unittest.main())
