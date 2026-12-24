import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib'))
import awmlib as dl
from widgets.desktop_data import duration, matches
from widgets.extra_models import Watch, calculate, city_times, elapsed_text
from widget_tools import WIDGET_TITLES  # last: it puts an installed copy first on the path


class ExtraWidgets(unittest.TestCase):
    def test_decimal_precedence(self):
        self.assertEqual(calculate('0.1 + .2'), '0.3')
        self.assertEqual(calculate('200 × 15% - (6 + 4) ÷ 2'), '25')
        self.assertEqual(calculate('2 + 3 * -4'), '-10')

    def test_invalid_calculation(self):
        for text in ['1/0', '(', '2**3', '2 2', 'abs(-4)', '1' * 121, '.']:
            with self.subTest(text=text), self.assertRaises(ValueError):
                calculate(text)

    def test_resume_and_pause(self):
        w = Watch({}, 'boot', 0)
        w.toggle(100)
        w.lap(1300)
        saved = w.snapshot()
        w = Watch(saved, 'boot', 1700)
        self.assertEqual(w.laps, [1200])
        w.toggle(2200)
        self.assertEqual(w.elapsed(2500), 2100)
        self.assertEqual(Watch(saved, 'other', 2500).elapsed(2500), 1200)
        self.assertEqual(elapsed_text(61020), '01:01.02')

    def test_invalid_state(self):
        for bad in [[], {'base': 'bad', 'laps': [None], 'start': -1, 'boot': 'x'}]:
            w = Watch(bad, 'x', 100)
            self.assertEqual((w.elapsed(200), w.laps), (0, []))

    def test_hour_preview_and_dst(self):
        utc = timezone.utc
        winter = dict(city_times(datetime(2026, 1, 1, 23, tzinfo=utc), 1))
        self.assertEqual(winter['UTC'], datetime(2026, 1, 2, tzinfo=utc))
        if winter['New York'] is None:
            self.skipTest('tzdata unavailable')
        summer = dict(city_times(datetime(2026, 7, 2, tzinfo=utc), 0))
        self.assertEqual(winter['New York'].hour, 19)
        self.assertEqual(summer['New York'].hour, 20)

    def test_radar(self):
        rows = [dict(id=9, app_id='browser', title='Inbox'),
                dict(id=2, app_id='browser', title='Work'),
                dict(id=1, app_id='awm-radar'), dict(id=7, is_widget=True)]
        self.assertEqual([w['id'] for w in matches(rows, 'BROWSER')], [2, 9])
        self.assertEqual(matches(rows, '#9'), [rows[0]])
        self.assertEqual(matches(rows, 'work'), [rows[1]])
        self.assertEqual(len(matches(rows, '')), 2)

    def test_player_clock(self):
        self.assertEqual(duration('61234000'), 61)
        for unknown in ('', 'Unknown', '-1', '1'*100):
            self.assertEqual(duration(unknown), 0)

    def test_control_placement(self):
        self.check_placement(('quick', 'media', 'thermal', 'radar'))

    def test_picker_and_placement(self):
        self.check_placement(('calendar', 'world', 'calc', 'stopwatch'))

    def test_picker_open_first_and_independent_clocks(self):
        import widget_tools as wt
        state = {'pinned': [{'app_id': 'asciiwm.hud'}, {'app_id': 'awm-pin'}],
                 'layers': ['awm-map', 'asciiwm-dock'], 'windows': [{'app_id': 'awm-notes'}]}
        names, rows = wt.picker_rows(state)
        self.assertEqual(set(names[:5]), {'hud', 'dock', 'map', 'pin', 'notes'})
        self.assertTrue(all(row['mark'] == '[x]' for row in rows[:5]))
        self.assertTrue(all(row['mark'] == '[ ]' for row in rows[5:]))
        self.assertEqual(rows[names.index('hud')]['name'], 'Small clock')
        self.assertFalse(wt.is_open('clock', state))
        state.update(pinned=[], windows=[{'app_id': 'awm-clock'}])
        self.assertFalse(wt.is_open('hud', state))
        self.assertTrue(wt.is_open('clock', state))

    def check_placement(self, names):
        self.assertEqual(set(WIDGET_TITLES), set(dl.WIDGET_NAMES))
        state = dict(outputs=[dict(active=True, size=[1440, 900])],
                     camera=[320, -150], zoom=1, windows=[])
        for name in names:
            x, y = dl.widget_target(name, state)
            w, h = dl.WIDGET_SIZES[name]
            self.assertLessEqual(abs(x - 320) + w / 2, 720)
            self.assertLessEqual(abs(y + 150) + h / 2, 450)
            for old in state['windows']:
                ox, oy = old['position']
                ow, oh = old['size']
                self.assertTrue(abs(x - ox) >= (w + ow)/2 or abs(y - oy) >= (h + oh)/2)
            state['windows'].append(dict(position=(x, y), size=(w, h)))