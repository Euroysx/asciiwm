#!/usr/bin/python3
"""Light mode: every colour gets a readable partner, and switching back leaves nothing behind."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(REPO / 'lib')]
import awmlib as dl  # noqa: E402


def contrast(a, b):
    high, low = sorted((dl.brightness(a), dl.brightness(b)), reverse=True)
    return (high + .05) / (low + .05)


class LightTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.config = self.root / 'config.toml'
        self.config.write_text('[background]\npath = "/x/torii.jpg"\n\n[decorations]\nbg_color = "#202638"\n'
                               'fg_color = "#e5e9f7"\ntitle_bar_glow = "#ff7a55"\n')

        def tune(changes):
            text = self.config.read_text()
            for (table, key), value in changes.items():
                text = dl.set_config_value(text, table, key, value)
            self.config.write_text(text)
            return True
        for name, value in (('root', lambda: self.root), ('prefs_path', lambda: self.root / 'panel.json'), ('tune', tune),
                            ('shell_colors', lambda: self.root / 'colors.json')):
            patch = mock.patch.object(dl, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        dl.light(True)
        self.addCleanup(dl._light.__setitem__, 0, 0.0)

    def test_nothing_changes_while_it_is_off(self):
        self.assertFalse(dl.light(True))
        self.assertEqual(dl.shade('a { color: #edf2ff; background: rgba(1,2,3,.5); }'),
                         'a { color: #edf2ff; background: rgba(1,2,3,.5); }')

    def test_words_and_accents_stay_readable(self):
        dl.set_light(True)
        colours = dl.shell_palette()
        ground = dl.shade(colours['bg'])
        self.assertGreater(dl.brightness(ground), .85)
        for colour in (colours['text'], colours['dim'], '#93a2bd', '#ffc27a', '#ff8fa3', '#ff838b',
                       *(accent for _, accent in dl.BACKDROPS.values())):
            self.assertGreaterEqual(contrast(dl.shade(colour), ground), 4.5, colour)
        self.assertGreater(contrast(dl.shade('#0c3136'), dl.shade('#95e5d7')), 4)

    def test_style_sheets(self):
        dl.set_light(True)
        got = dl.shade('a { color: mix(#86e0d1, white, .35); background: rgba(16,22,36,0.86); } b { color: mix(#edf2ff, black, .3); }')
        self.assertIn(', black, .35)', got)
        self.assertIn(', white, .3)', got)
        self.assertNotIn('rgba(16,22,36', got)
        self.assertNotIn('#86e0d1', got)

    def test_switching_there_and_back(self):
        before = self.config.read_text()
        dl.set_light(True)
        self.assertTrue(dl.light())
        self.assertNotIn('#202638', self.config.read_text())
        self.assertNotIn('"#ff7a55"', self.config.read_text())
        dl.set_light(True)
        dl.set_light(False)
        self.assertEqual(self.config.read_text(), before)

    def test_own_title_colours_are_left_alone(self):
        self.config.write_text(self.config.read_text().replace('#202638', '#ffffff').replace('#e5e9f7', '#333333'))
        dl.set_light(True)
        self.assertIn('bg_color = "#ffffff"', self.config.read_text())
        dl.set_light(False)
        self.assertIn('bg_color = "#ffffff"', self.config.read_text())
        dl.set_light(True)
        self.config.write_text(self.config.read_text().replace('bg_color = "#ffffff"', 'bg_color = "#abcdef"'))
        dl.set_light(False)
        self.assertIn('bg_color = "#abcdef"', self.config.read_text())

    def test_a_light_shell_around_us_is_not_turned_dark(self):
        dl.write_json(self.root / 'colors.json', {'surface_container_low': '#f7f2fa', 'on_surface': '#1d1b20'})
        dl.set_light(True)
        self.assertGreater(dl.brightness(dl.shade(dl.shell_palette()['bg'])), .85)


if __name__ == '__main__':
    unittest.main()
