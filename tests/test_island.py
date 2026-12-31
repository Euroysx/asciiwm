"""The island, the inbox behind the bell, the night light and the running timers."""
import json
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT/'lib'), str(ROOT/'lib/widgets')]
import awmlib as dl  # noqa: E402
import notices  # noqa: E402

try:
    import gi
    gi.require_version('Gtk', '4.0')
    import island
except (ImportError, ValueError):
    island = None


def note(number=1, title='Mia', body='hello', actions=(), wait=-1, **hints):
    return notices.Notice(number, 'Discord', '', title, body, list(actions), hints, wait)


class Past(unittest.TestCase):
    def test_newest_first_and_counted(self):
        past = notices.Past()
        for n in range(1, 4):
            past.add(note(n, str(n)))
        self.assertEqual([e['title'] for e in past.items], ['3', '2', '1'])
        self.assertEqual(past.unread, 3)
        past.seen()
        self.assertEqual(past.unread, 0)

    def test_an_update_replaces_only_a_living_one(self):
        past = notices.Past()
        past.add(note(5, '10%'))
        past.add(note(5, '20%'))
        self.assertEqual([e['title'] for e in past.items], ['20%'])
        past.closed(5)
        past.add(note(5, 'another'))
        self.assertEqual(len(past.items), 2)

    def test_gauges_and_passing_ones_are_not_kept(self):
        past = notices.Past()
        past.add(note(1, 'Volume', **{'x-canonical-private-synchronous': 'volume'}))
        past.add(note(2, transient=True))
        past.add(note(3, '', ''))
        self.assertEqual(past.items, [])

    def test_dropping_and_the_limit(self):
        past = notices.Past()
        for n in range(1, notices.KEPT + 20):
            past.add(note(n))
        self.assertEqual(len(past.items), notices.KEPT)
        key = past.items[3]['key']
        past.drop(key)
        self.assertIsNone(past.find(key))
        past.drop(0)
        self.assertEqual(past.items, [])
        json.dumps(past.items)

    def test_what_fits_the_island(self):
        self.assertTrue(notices.brief(note()))
        self.assertTrue(notices.brief(note(actions=['default', 'Open'])))
        for other in (note(actions=['yes', 'Accept']), note(body='x' * 80), note(body='a\nb'), note(urgency=2), note(wait=0), note(value=40)):
            self.assertFalse(notices.brief(other))


class Night(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        for name, value in (('awm_state', lambda: self.tmp), ('prefs_path', lambda: self.tmp/'panel.json'), ('is_session', lambda *_: False)):
            patch = mock.patch.object(dl, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def wish(self):
        return (self.tmp/'night-light').read_text().split()

    def test_the_choice_reaches_the_program(self):
        dl.set_night(on=True, kelvin=3000)
        self.assertEqual(self.wish(), ['1', '3000', '1200', '420'])
        dl.set_night(always=True)
        self.assertEqual(self.wish(), ['1', '3000', '0', '0'])
        self.assertTrue(dl.set_night(on=False))
        self.assertEqual(self.wish()[0], '0')

    def test_the_screen_in_use(self):
        two = [dict(name='A', active=False), dict(name='B', active=True)]
        self.assertEqual(dl.eyes_on(dict(outputs=two)), 'B')
        self.assertEqual(dl.eyes_on(dict(outputs=two, fullscreen=[dict(output='A')])), 'B')
        self.assertIsNone(dl.eyes_on(dict(outputs=two, fullscreen=[dict(output='B')])))
        self.assertEqual(dl.eyes_on(None), '')

    def test_damaged_choices(self):
        for wrong in (None, 5, {'on': 'yes', 'kelvin': '9', 'from': True}, []):
            dl.set_pref('night', wrong)
            self.assertEqual(dl.night(), dl.NIGHT)
        dl.set_pref('night', {'kelvin': 90000, 'from': 1500})
        self.assertEqual((dl.night()['kelvin'], dl.night()['from']), (6000, 60))


@unittest.skipUnless(island, 'needs GTK')
class Island(unittest.TestCase):
    def test_words_settle(self):
        text = 'are you coming tonight?'
        self.assertEqual(island.scramble(text, .7), text)
        early = island.scramble(text, .02)
        self.assertNotEqual(early, text)
        self.assertEqual([c == ' ' for c in early], [c == ' ' for c in text])
        self.assertEqual(island.scramble('غدا نغني', .02), 'غدا نغني')

    def test_clock(self):
        self.assertEqual([island.clock(s) for s in (0, 61.9, 3725)], ['00:00', '01:01', '1:02:05'])
        self.assertEqual(island.clock(59.2, True), '01:00')

    def test_timers(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(island.dd, 'recording', lambda: False):
            tmp = Path(tmp)
            now = time.clock_gettime(time.CLOCK_BOOTTIME)
            look = lambda: island.timers(now, tmp, tmp)
            self.assertIsNone(look())
            boot = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
            (tmp/'stopwatch.json').write_text(json.dumps(dict(boot=boot, base=5000, start=int(now*1000) - 2000, laps=[])))
            self.assertEqual((look()[0], round(look()[1]), look()[2]), ('stopwatch', 7, False))
            (tmp/'focus.json').write_text(json.dumps(dict(pid=1, mode='work', ends=now + 60)))
            self.assertEqual((look()[0], round(look()[1]), look()[2]), ('focus', 60, True))
            (tmp/'focus.json').write_text(json.dumps(dict(pid=2**30, mode='work', ends=now + 60)))
            self.assertEqual(look()[0], 'stopwatch')
            for wrong in ('[]', '{"ends": "x"}', '{'):
                (tmp/'focus.json').write_text(wrong)
                self.assertEqual(look()[0], 'stopwatch')


if __name__ == '__main__':
    unittest.main()
