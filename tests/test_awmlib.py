#!/usr/bin/python3
"""Unit tests for the pure canvas logic in lib/awmlib.py.

No compositor, no GTK, no network: these run anywhere Python runs. The GTK
widgets are exercised by tests/smoke.sh on a real machine.
"""
import importlib.util
import os
import pathlib
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'lib'))

STATE = pathlib.Path(tempfile.mkdtemp(prefix='awm-test-'))
os.environ['XDG_STATE_HOME'] = str(STATE)

import awmlib as dl  # noqa: E402


class SpectrumPrefs(unittest.TestCase):
    def test_lyric_zero(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp, patch.object(dl, 'prefs_path', return_value=pathlib.Path(tmp) / 'panel.json'):
            dl.set_pref('pulse_offset', -300)
            self.assertEqual(dl.pulse_prefs()['pulse_timing'], -300)
            dl.set_pref('pulse_zero', -300)
            for value, timing in ((0, -300), (100, -200), (-100, -400), (300, 0), (0, -300)):
                dl.set_pref('pulse_offset', value)
                p = dl.pulse_prefs()
                self.assertEqual((p['pulse_offset'], p['pulse_timing']), (value, timing))
            for bad in (True, '300', dl.PULSE_LIMIT + 1):
                dl.set_pref('pulse_zero', bad)
                self.assertEqual(dl.pulse_prefs()['pulse_timing'], 0)

    def test_independent_spectrum_toggle(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp, patch.object(dl, 'prefs_path', return_value=pathlib.Path(tmp) / 'panel.json'):
            self.assertTrue(dl.pulse_prefs()['pulse_spectrum'])
            dl.set_pref('pulse_mode', 'off')
            self.assertFalse(dl.pulse_prefs()['pulse_spectrum'])
            dl.set_pref('pulse_spectrum', True)
            self.assertEqual(dl.pulse_prefs()['pulse_mode'], 'full')
            dl.set_pref('pulse_mode', 'subtle')
            dl.set_pref('pulse_offset', 100)
            before = dl.pulse_prefs()
            dl.set_pref('pulse_spectrum', False)
            self.assertEqual(dl.pulse_prefs(), dict(before, pulse_spectrum=False))
            dl.set_pref('pulse_spectrum', True)
            self.assertEqual(before, dl.pulse_prefs())


_next_id = [0]


def win(app, x, y, w, h, title=''):
    _next_id[0] += 1
    return {'id': _next_id[0], 'app_id': app, 'title': title,
            'position': [x, y], 'size': [w, h], 'is_focused': False}


def boxes_overlap(a, b):
    ax, ay = a['position']
    aw, ah = a['size']
    bx, by = b['position']
    bw, bh = b['size']
    return (abs(ax - bx) * 2 < aw + bw) and (abs(ay - by) * 2 < ah + bh)


class Geometry(unittest.TestCase):
    def test_bbox(self):
        ws = [win('a', 0, 0, 100, 50), win('b', 200, 100, 60, 40)]
        self.assertEqual(dl.bbox(ws), (-50, -25, 230, 120))

    def test_bbox_empty(self):
        self.assertEqual(dl.bbox([]), (0, 0, 0, 0))

    def test_fit_view_frames_every_window(self):
        ws = [win('a', 0, 0, 800, 600), win('b', 1500, 400, 700, 500)]
        cam, z = dl.fit_view(ws, (1920, 1036), padding=40)
        self.assertTrue(0.03 <= z <= 1.0)
        vw, vh = 1920 / z, 1036 / z
        for w in ws:
            self.assertLessEqual(abs(w['position'][0] - cam[0]) + w['size'][0] / 2, vw / 2 + 1)
            self.assertLessEqual(abs(w['position'][1] - cam[1]) + w['size'][1] / 2, vh / 2 + 1)

    def test_fit_view_does_not_zoom_past_100(self):
        cam, z = dl.fit_view([win('a', 0, 0, 40, 30)], (1920, 1036), max_zoom=1.0)
        self.assertEqual(z, 1.0)
        self.assertEqual(cam, (0.0, 0.0))

    def test_fit_view_never_below_floor(self):
        ws = [win('a', 0, 0, 100000, 100000)]
        _, z = dl.fit_view(ws, (1920, 1036), min_zoom=0.03)
        self.assertEqual(z, 0.03)


class Arrange(unittest.TestCase):
    def test_grid_has_no_overlaps(self):
        ws = [win(f'w{i}', i * 300, i * 200, 400 + i * 10, 300 + i * 5) for i in range(7)]
        placed, bb = dl.arrange(ws, 'grid', gap=48)
        self.assertEqual(len(placed), 7)
        moved = [dict(w, position=[x, y]) for w, x, y in placed]
        for i, a in enumerate(moved):
            for b in moved[i + 1:]:
                self.assertFalse(boxes_overlap(a, b), f'{a["app_id"]} overlaps {b["app_id"]}')
        for w in moved:
            x, y = w['position']
            cw, ch = w['size']
            self.assertGreaterEqual(x - cw / 2, bb[0] - 0.01)
            self.assertLessEqual(x + cw / 2, bb[2] + 0.01)
            self.assertGreaterEqual(y - ch / 2, bb[1] - 0.01)
            self.assertLessEqual(y + ch / 2, bb[3] + 0.01)

    def test_row_and_column(self):
        ws = [win('a', 0, 0, 200, 100), win('b', 0, 0, 200, 100), win('c', 0, 0, 200, 100)]
        row, _ = dl.arrange(ws, 'row', gap=10)
        self.assertEqual({round(y) for _, _, y in row}, {round(row[0][2])})
        col, _ = dl.arrange(ws, 'column', gap=10)
        self.assertEqual({round(x) for _, x, _ in col}, {round(col[0][1])})

    def test_arrange_is_centered(self):
        ws = [win('a', 0, 0, 200, 200)]
        placed, _ = dl.arrange(ws, 'grid', center=(500, 300))
        self.assertEqual((round(placed[0][1]), round(placed[0][2])), (500, 300))

    def test_bad_mode(self):
        with self.assertRaises(ValueError):
            dl.arrange([win('a', 0, 0, 10, 10)], 'spiral')

    def test_empty(self):
        placed, bb = dl.arrange([], 'grid')
        self.assertEqual(placed, [])
        self.assertEqual(bb, (0.0, 0.0, 0.0, 0.0))

    def test_sorting(self):
        ws = [win('z', 0, 0, 100, 100, 'zebra'), win('a', 900, 900, 100, 100, 'apple')]
        placed, _ = dl.arrange(ws, 'row', sort='app')
        self.assertEqual([w['app_id'] for w, _, _ in placed], ['a', 'z'])


class Minimap(unittest.TestCase):
    def test_world_map_roundtrip(self):
        t = dl.map_transform((0, 0, 300, 200), (-1000, -800, 1200, 900), pad=10)
        for point in ((0, 0), (-1000, 900), (400, -250)):
            self.assertAlmostEqual(dl.map_to_world(*dl.world_to_map(*point, t), t)[0], point[0], 6)
            self.assertAlmostEqual(dl.map_to_world(*dl.world_to_map(*point, t), t)[1], point[1], 6)

    def test_y_axis_flips(self):
        t = dl.map_transform((0, 0, 100, 100), (0, 0, 10, 10), pad=0)
        _, y_low = dl.world_to_map(0, 0, t)
        _, y_high = dl.world_to_map(0, 10, t)
        self.assertGreater(y_low, y_high)


class Scenes(unittest.TestCase):
    def test_slug_sanitizes(self):
        self.assertEqual(dl.scene_slug('my work / 2026'), 'my-work-2026')
        self.assertTrue(dl.scene_slug('...').strip('.'))

    def test_match_respects_one_to_one(self):
        saved = [win('foot', 0, 0, 100, 100, '~ - fish'),
                 win('foot', 0, 0, 100, 100, '~ - fish')]
        current = [win('foot', 0, 0, 100, 100, '~ - fish')]
        matched, missing, extra = dl.match_scene(saved, current)
        self.assertEqual(len(matched), 1)
        self.assertEqual(len(missing), 1)
        self.assertEqual(extra, [])

    def test_match_prefers_exact_app_and_title(self):
        saved = [win('code', 0, 0, 100, 100, 'a.py'),
                 win('code', 0, 0, 100, 100, 'b.py')]
        current = [win('code', 0, 0, 100, 100, 'b.py'),
                   win('code', 0, 0, 100, 100, 'a.py')]
        matched, missing, extra = dl.match_scene(saved, current)
        pairs = {(s['title'], c['title']) for s, c in matched}
        self.assertIn(('a.py', 'a.py'), pairs)
        self.assertIn(('b.py', 'b.py'), pairs)
        self.assertEqual(missing + extra, [])

    def test_save_and_load_roundtrip(self):
        st = {'camera': [10, 20], 'zoom': 0.5,
              'windows': [win('foot', 5, 6, 700, 500, 'shell')]}
        p = dl.save_scene('unit-test', st)
        loaded = dl.read_json(p, None)
        self.assertEqual(loaded['name'], 'unit-test')
        self.assertEqual(loaded['camera'], [10.0, 20.0])
        self.assertEqual(loaded['zoom'], 0.5)
        self.assertEqual(len(loaded['windows']), 1)
        names = [pathlib.Path(s['_path']).stem for s in dl.list_scenes()]
        self.assertIn('unit-test', names)
        p.unlink()

    def test_no_such_scene(self):
        self.assertIsNone(dl.read_json(dl.scene_path('does-not-exist'), None))


class Notes(unittest.TestCase):
    def tearDown(self):
        for p in (dl.notes_path(), dl.todo_path()):
            p.unlink(missing_ok=True)

    def test_title_from_first_line(self):
        self.assertEqual(dl.note_title('  buy milk  \nsecond line'), 'buy milk')
        self.assertEqual(dl.note_title('\n\n', fallback='Untitled'), 'Untitled')
        self.assertLessEqual(len(dl.note_title('x' * 200)), 72)

    def test_add_note_persists(self):
        dl.add_note('hello canvas\nwith a body')
        notes = dl.load_notes()
        self.assertEqual(len(notes), 1)
        self.assertEqual(notes[0]['title'], 'hello canvas')
        self.assertIn('with a body', notes[0]['body'])

    def test_todo_lifecycle(self):
        a = dl.add_todo('write tests')
        dl.add_todo('ship it')
        items = dl.load_todo()
        self.assertEqual([i['text'] for i in items], ['write tests', 'ship it'])
        self.assertFalse(items[0]['done'])
        items[0]['done'] = True
        dl.save_todo(items)
        self.assertTrue(dl.load_todo()[0]['done'])
        self.assertEqual(a['text'], 'write tests')


class Registry(unittest.TestCase):
    def test_widget_names_unique(self):
        self.assertEqual(len(dl.WIDGET_NAMES), len(set(dl.WIDGET_NAMES)))

    def test_every_widget_has_a_size(self):
        for name in dl.WIDGET_NAMES:
            self.assertIn(name, dl.WIDGET_SIZES)
            w, h = dl.WIDGET_SIZES[name]
            self.assertTrue(80 <= w <= 1200 and 80 <= h <= 900)

    def test_interactive_widgets_exist(self):
        for name in dl.INTERACTIVE:
            self.assertIn(name, dl.WIDGET_NAMES)

    def test_scratchpads_well_formed(self):
        self.assertEqual(set(dl.SCRATCHPADS), {'terminal', 'calc', 'files', 'notes'})
        for name, spec in dl.SCRATCHPADS.items():
            self.assertTrue(spec.get('apps'), name)
            self.assertTrue(spec.get('cmd'), name)

    def test_pick_window_scoring(self):
        ws = [win('firefox', 0, 0, 10, 10, 'GitHub — Mozilla Firefox'),
              win('foot', 0, 0, 10, 10, '~ - fish')]
        state = {'windows': ws}
        self.assertEqual(dl.pick_window('fire', state)['app_id'], 'firefox')
        self.assertEqual(dl.pick_window('fish', state)['app_id'], 'foot')
        self.assertIsNone(dl.pick_window('nope', state))


class ToolParsing(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location('widget_tools', ROOT / 'lib/widget_tools.py')
        cls.tools = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.tools)

    def test_zoom_parser(self):
        f = dl.parse_zoom
        self.assertAlmostEqual(f('25%', 1.0), 0.25)
        self.assertAlmostEqual(f('0.5', 1.0), 0.5)
        self.assertAlmostEqual(f('50', 1.0), 0.5)
        self.assertIsNone(f('fit', 1.0))
        self.assertIsNone(f('banana', 1.0))

    def test_zoom_is_clamped(self):
        f = dl.parse_zoom
        self.assertEqual(f('5000', 1.0), 4.0)
        self.assertEqual(f('0.0001', 1.0), 0.001)

    def test_completions_cover_every_subcommand(self):
        import io
        import contextlib
        for shell in ('bash', 'zsh', 'fish'):
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                self.tools.completions([shell])
            text = buf.getvalue()
            self.assertIn('awmw', text)
            for cmd in ('open', 'note', 'todo', 'zoom', 'completions'):
                self.assertIn(cmd, text)


class Switches(unittest.TestCase):
    def test_a_refresh_leaves_a_switch_alone_unless_its_value_changed(self):
        class Switch:
            on, sets = True, 0

            def get_active(self):
                return self.on

            def set_active(self, on):
                self.on, self.sets = on, self.sets + 1
        s = Switch()
        dl.show_switch(s, True)
        self.assertEqual(s.sets, 0)
        dl.show_switch(s, False)
        self.assertEqual((s.on, s.sets), (False, 1))

    def test_every_refresh_goes_through_it(self):
        import re
        for p in (pathlib.Path(dl.__file__).parent / 'widgets').glob('*.py'):
            for line in p.read_text().splitlines():
                if re.search(r'\.set_active\(', line):
                    self.assertIn('idle_add', line, p.name)


if __name__ == '__main__':
    unittest.main(verbosity=2)
