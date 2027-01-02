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

    def test_hints_change_their_frame_too(self):
        sys.path.insert(0, str(REPO / 'lib/widgets'))
        self.addCleanup(sys.path.remove, str(REPO / 'lib/widgets'))
        try:
            import bar_skin
            import tint
        except (ImportError, ValueError):
            self.skipTest('needs GTK')
        provider = mock.Mock()
        self.addCleanup(tint.sheets.clear)
        with mock.patch.object(tint, 'watch'):
            tint.css(provider, lambda: bar_skin.tooltip_css('#86e0d1', '#edf2ff', '#141b2a'))
        dark = provider.load_from_string.call_args[0][0]
        self.assertIn('data:image/png;base64,', dark)
        self.assertIn('#141b2a', dark)
        dl.set_light(True)
        tint.load(provider, tint.sheets[provider])
        light = provider.load_from_string.call_args[0][0]
        self.assertNotIn('#141b2a', light)
        frames = [text.split('base64,')[1].split('"')[0] for text in (dark, light)]
        self.assertNotEqual(*frames)

    def test_cards_take_the_colours_of_settings(self):
        self.addCleanup(dl._worn.clear)
        self.assertEqual(dl.shade('#141b2a'), '#141b2a')
        (self.root / 'colors.json').write_text('{"surface_container_low": "#0B0D10", "on_surface": "#F2F7FF"}')
        self.config.write_text(self.config.read_text().replace('torii', 'ufo'))
        self.assertTrue(dl.wear())
        self.assertFalse(dl.wear())
        accent = dl.BACKDROPS['ufo'][1]
        self.assertEqual((dl.shade('#141b2a'), dl.shade('#EDF2FF'), dl.shade('#86e0d1')), ('#0B0D10', '#F2F7FF', accent))
        self.assertEqual(dl.shade('a { color: #86e0d1; background: rgba(16,22,36,0.86); border: 1px solid #ff8fa3; }'),
                         'a { color: %s; background: rgba(11,13,16,0.86); border: 1px solid #ff8fa3; }' % accent)
        self.config.write_text(self.config.read_text().replace('ufo', 'torii'))
        self.assertTrue(dl.wear())
        self.assertEqual(dl.shade('#86e0d1'), dl.BACKDROPS['torii'][1])
        dl.set_light(True)
        dl.wear()
        for words in ('#edf2ff', '#93a2bd', '#86e0d1'):
            self.assertGreaterEqual(contrast(dl.shade(words), dl.shade('#141b2a')), 4.5, words)
        self.assertGreater(contrast(dl.shade('#0c3136'), dl.shade('#95e5d7')), 4)

    def test_every_card_colour_has_one_part(self):
        written = [colour for part in dl.CARD_COLOURS.values() for colour in part]
        self.assertEqual(len(written), len(set(written)))
        self.assertEqual(set(dl.CARD_COLOURS), {*dl.shell_palette(), 'accent'})

    def test_cards_stay_solid_when_apps_are_see_through(self):
        said = []
        windows = [{'id': 1, 'app_id': 'awm-notes'}, {'id': 2, 'app_id': 'foot'}]
        with mock.patch.object(dl, 'state', lambda: {'windows': windows}), \
                mock.patch.object(dl, 'canvas_json', lambda *_: {'Ok': {'Opacity': 1.0}}), \
                mock.patch.object(dl, 'canvas_msg', lambda *args: said.append(args)):
            self.assertTrue(dl.see_through(12))
        self.assertEqual(said, [('opacity', '--id', '2', '0.88')])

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
