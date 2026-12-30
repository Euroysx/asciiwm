#!/usr/bin/python3
"""The news card: once after an update, short, and never on a first install."""
from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(REPO / 'lib'), str(REPO / 'lib/widgets')]
import awmlib as dl  # noqa: E402
import lang_fr  # noqa: E402
import news  # noqa: E402

TOLD = (('2.1', (('Third', 'c'), ('Only there', 'w', 'window'))), ('2.0', (('Second', 'b'),)), ('1.9', (('First', 'a'),)))


class NewsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        for patch in (mock.patch.object(news, 'ROOT', self.root), mock.patch.object(news, 'NEWS', TOLD),
                      mock.patch.object(dl, 'awm_state', lambda: self.root), mock.patch.object(dl, 'is_session', lambda: True)):
            patch.start()
            self.addCleanup(patch.stop)

    def names(self, now, **more):
        return [row[0] for row in news.take(now, **more)]

    def test_a_first_install_stays_quiet_and_the_next_update_speaks_once(self):
        self.assertEqual(self.names('1.9'), [])
        self.assertEqual(self.names('1.9'), [])
        (self.root / '.updated').touch()
        self.assertEqual(self.names('2.1'), ['Third', 'Second'])
        self.assertEqual(self.names('2.1'), [])

    def test_an_update_from_before_this_card_shows_the_newest(self):
        (self.root / '.updated').touch()
        self.assertEqual(self.names('2.1'), ['Third'])

    def test_looking_does_not_take(self):
        dl.write_json(self.root / 'news.json', {'seen': '2.0'})
        self.assertEqual(self.names('2.1', claim=False), ['Third'])
        self.assertEqual(self.names('2.1'), ['Third'])
        self.assertEqual(self.names('2.1', claim=False), [])

    def test_asking_shows_it_again_once(self):
        self.names('2.1')
        news.again()
        self.assertEqual(self.names('2.1'), ['Third', 'Second', 'First'])
        self.assertEqual(self.names('2.1'), [])

    def test_versions_count_as_numbers(self):
        self.assertLess(news.number('1.9.3'), news.number('1.10.0'))
        dl.write_json(self.root / 'news.json', {'seen': '2.1'})
        self.assertEqual(self.names('2.0'), [])
        self.assertEqual(self.names(''), [])

    def test_a_broken_note_does_no_harm(self):
        (self.root / 'news.json').write_text('[')
        self.assertEqual(self.names('2.1'), [])

    def test_window_lines_only_in_a_window(self):
        with mock.patch.object(dl, 'is_session', lambda: False):
            dl.write_json(self.root / 'news.json', {'seen': '2.0'})
            self.assertEqual(self.names('2.1'), ['Third', 'Only there'])


class TextTest(unittest.TestCase):
    def test_short_translated_and_in_order(self):
        versions = [news.number(version) for version, _ in news.NEWS]
        self.assertEqual(versions, sorted(versions, reverse=True))
        for _, rows in news.NEWS:
            for what, where in (row[:2] for row in rows):
                self.assertLessEqual(len(what), 26)
                self.assertLessEqual(len(where), 40)
                self.assertIn(what, lang_fr.WORDS)
                self.assertIn(where, lang_fr.WORDS)

    def test_every_release_has_its_line(self):
        shipped = re.search(r'(?m)^version = "(.+)"', (REPO / 'compositor/Cargo.toml').read_text())[1]
        self.assertGreaterEqual(news.number(news.NEWS[0][0]), news.number(shipped))


if __name__ == '__main__':
    unittest.main()
