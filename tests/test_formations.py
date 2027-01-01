"""The layouts of Arrange windows, and what the sound cards read."""
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import formations as f
import overview
import sound

FULL = {'front-left': {'value': 65536}, 'front-right': {'value': 32768}}


class Layouts(unittest.TestCase):
    def test_every_window_has_a_place_of_its_own(self):
        for aspect in (1920/1022, 1440/842, 1010/1920):
            for n in range(1, 31):
                found = f.options(n, aspect)
                self.assertTrue(found, n)
                self.assertEqual(len({name for name, _ in found}), len(found))
                for name, places in found:
                    self.assertEqual(len(places), n, name)
                    self.assertTrue(f.apart(places), (n, name))
                    for x, y, w, h in places:
                        self.assertTrue(x > -1e-6 and y > -1e-6 and x + w < 1 + 1e-6 and y + h < 1 + 1e-6, (n, name))
        self.assertEqual(f.options(0, 1.8), [])

    def test_the_ones_people_ask_for(self):
        names = {n: [name for name, _ in f.options(n, 1.88)] for n in (4, 8, 16)}
        self.assertEqual(names[4][0], '2 × 2')
        self.assertIn('4 × 2 × 2', names[8])
        self.assertEqual(names[16][0], '4 × 4')
        rows = [round(y, 3) for _, y, _, _ in f.pattern([4, 2, 2], 8)]
        self.assertEqual([rows.count(y) for y in sorted(set(rows))], [4, 2, 2])

    def test_windows_stay_large_enough_and_inside_the_view(self):
        view, bar = (1920, 1080), (0, 58, 0, 0)
        for n in range(1, 17):
            for name, places in f.options(n, 1920/1022):
                zoom, aside, spots = f.plan(places, view, bar)
                self.assertLessEqual(zoom, 1)
                for x, y, w, h in spots:
                    self.assertTrue(w >= f.LEAST[0] - 1 and h >= f.LEAST[1] - 1, (n, name, w, h))
                    left = 960 + (x - w/2 - aside[0]) * zoom
                    top = 540 - (y + h/2 - aside[1]) * zoom
                    self.assertTrue(left >= 0 and top >= 58 and left + w*zoom <= 1920 and top + h*zoom <= 1080, (n, name))


class Sound(unittest.TestCase):
    def test_reads_devices_and_apps(self):
        sinks = [{'index': 1, 'name': 'hdmi', 'description': 'HDMI', 'active_port': 'h', 'mute': False, 'volume': FULL,
                  'ports': [{'name': 'h', 'description': 'HDMI 1', 'availability': 'not available'}]},
                 {'index': 2, 'name': 'pc', 'description': 'Long chipset name Speaker', 'active_port': 's', 'mute': True, 'volume': FULL,
                  'balance': -.5, 'ports': [{'name': 's', 'description': 'Speaker', 'availability': 'availability unknown'}],
                  'properties': {'device.api': 'alsa', 'device.bus': 'pci'}},
                 {'index': 3, 'name': 'easyeffects_sink', 'mute': False, 'volume': FULL, 'ports': []}]
        told = {'default': 'pc', 'sinks': sinks, 'sink-inputs': [
            {'index': 7, 'mute': False, 'volume': FULL, 'properties': {'application.name': 'Music'}}]}
        got = sound.read('sink', 'sink-input', told.get)
        self.assertEqual(got['devices'], [('pc', 'Speaker')])
        self.assertEqual((got['level'], got['muted'], got['balance'], got['apps']), (100, True, -.5, [(7, 'Music', 100, False)]))

    def test_the_bar_itself_does_not_listen(self):
        told = {'default': 'mic', 'sources': [{'index': 4, 'name': 'mic', 'mute': False, 'volume': FULL, 'ports': []},
                                              {'index': 5, 'name': 'pc.monitor', 'mute': False, 'volume': FULL, 'ports': []}],
                'source-outputs': [{'index': 1, 'source': 5, 'mute': False, 'volume': FULL, 'properties': {'application.name': 'parec'}},
                                   {'index': 2, 'source': 4294967295, 'mute': False, 'volume': FULL, 'properties': {'stream.capture.sink': 'true'}},
                                   {'index': 3, 'source': 4, 'mute': False, 'volume': FULL, 'properties': {'application.name': 'Discord'}}]}
        got = sound.read('source', 'source-output', told.get)
        self.assertEqual((got['devices'], [a[1] for a in got['apps']]), ([('mic', 'mic')], ['Discord']))
        self.assertIsNone(sound.read('source', 'source-output', lambda _what: []))

    def test_balance_and_peak(self):
        self.assertEqual(sound.channels(80, 0), ['80%', '80%'])
        self.assertEqual(sound.channels(80, .5), ['40%', '80%'])
        self.assertEqual(sound.channels(80, -1), ['80%', '0%'])
        self.assertEqual((sound.peak(b''), sound.peak(b'\0\0')), (0, 0))
        self.assertAlmostEqual(sound.peak(b'\xff\x7f'), 1, 3)


class Overview(unittest.TestCase):
    def entry(self, **more):
        return {'position': [0, 0], 'size': [800, 600], 'given': [[1920, 1022]], 'hand': False, **more}

    def test_a_borrowed_size_is_not_the_windows_own(self):
        for size, mode in (([1920, 1022], 'Normal'), ([1500, 900], 'Fit'), ([1500, 900], 'Fill')):
            entry = self.entry()
            self.assertTrue(overview.judge(entry, {'size': size, 'position': [5, 5], 'mode': mode}), size)
            self.assertEqual((entry['size'], entry['position']), ([800, 600], [0, 0]))

    def test_an_app_may_stop_short_of_the_size_it_was_lent(self):
        entry = self.entry(asked=[1920, 1022])
        self.assertTrue(overview.judge(entry, {'size': [1906, 1010], 'position': [5, 5], 'mode': 'Normal'}))

    def test_a_small_change_by_hand_counts(self):
        entry = self.entry()
        self.assertFalse(overview.judge(entry, {'size': [1906, 1010], 'position': [5, 5], 'mode': 'Normal'}))
        self.assertEqual(entry['size'], [1906, 1010])

    def test_going_back_does_not_undo_a_size_made_by_hand(self):
        entry = self.entry(id=4)
        kept = {'back': {'windows': [[4, [0, 0], [1920, 1022]], [5, [0, 0], [1920, 1022]]]}, 'windows': [entry]}
        overview.borrowed(kept, entry, {'size': [1000, 700], 'position': [5, 5], 'mode': 'Normal'})
        self.assertEqual([b[0] for b in kept['back']['windows']], [5])

    def test_a_size_chosen_by_hand_stays(self):
        entry = self.entry()
        self.assertFalse(overview.judge(entry, {'size': [1000, 700], 'position': [90, 40], 'mode': 'Normal'}))
        self.assertEqual((entry['size'], entry['position'], entry['hand']), ([1000, 700], [90, 40], True))
        overview.judge(entry, {'size': [1000, 700], 'position': [200, 40], 'mode': 'Normal'})
        self.assertEqual(entry['position'], [200, 40])

    def test_a_window_only_moved_goes_back(self):
        entry = self.entry()
        self.assertFalse(overview.judge(entry, {'size': [800, 600], 'position': [300, 0], 'mode': 'Normal'}))
        self.assertEqual(entry['position'], [0, 0])

    def test_the_view(self):
        view, bar = (1920, 1080), (0, 58, 0, 0)
        own = overview.view_of([(0, 0, 1900, 1000)], (0, 29, 1), view, bar, 60, .03)
        self.assertEqual(own, (0, 29, 1))
        x, y, z = overview.view_of([(0, 0, 1900, 1000), (4000, 500, 800, 600)], (0, 29, 1), view, bar, 60, .03)
        self.assertTrue(z < .5)
        for bx, by, w, h in ((0, 0, 1900, 1000), (4000, 500, 800, 600)):
            self.assertTrue(abs(bx - x) + w/2 <= 960/z and by + h/2 <= y + (540 - 58)/z and by - h/2 >= y - 540/z)


if __name__ == '__main__':
    unittest.main()
