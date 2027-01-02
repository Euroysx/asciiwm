from pathlib import Path
import sys
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT/'lib'), str(ROOT/'lib/widgets')]
import awmlib as dl

try:
    import cairo
    import bar_lyrics as bl
    from verses import composed, blank_context
except (ImportError, ValueError):
    bl = None

CUES = ((1000, 0), (1500, 4), (2500, 8), (2900, 12))


def scene(line='One two four', words=CUES, start=1000, end=5000):
    return dict(line=line, next='', start=start, end=end, words=words)


class Choice(unittest.TestCase):
    def test_a_wrong_choice_is_the_first_style(self):
        for wrong in None, 7, 'nothing', ['word']:
            with mock.patch.object(dl, 'prefs', return_value={'pulse_bar_style': wrong}):
                self.assertEqual(dl.pulse_prefs()['pulse_bar_style'], 'sweep')
        with mock.patch.object(dl, 'prefs', return_value={'pulse_bar_style': 'ball', 'pulse_style': 'neon'}):
            self.assertEqual([dl.pulse_prefs()[k] for k in ('pulse_bar_style', 'pulse_style')], ['ball', 'neon'])


@unittest.skipUnless(bl, 'needs Pango and cairo')
class Strips(unittest.TestCase):
    def strip(self, name, got, still=False):
        layout = composed(blank_context(), got['line'], 13, 4000, 'DejaVu Sans Mono Bold')
        layout.set_width(-1)
        return bl.Strip(layout, got, 1, bl.LOOKS[name], '#86e0d1', '#edf2ff', still)

    def view(self, now, age=9., still=False):
        return bl.View(now, age, 0, 300, 30, (.5,) * 16, .9, still, 12.3)

    def test_every_choice_has_a_look(self):
        self.assertEqual({'sweep', *bl.LOOKS}, set(dl.BAR_LYRIC_STYLES))

    def test_letters_follow_the_word_times(self):
        s = self.strip('wave', scene())
        self.assertEqual([p.start for p in s.pieces][:5], [1000, 1125, 1250, 1375, 1500])
        self.assertEqual([p.start for p in self.strip('wave', scene(), True).pieces][4:7], [1500] * 3)
        self.assertEqual([p.start for p in self.strip('ball', scene()).pieces], [1000, 1500, 2500])

    def test_a_line_without_word_times_is_lit_within_a_second(self):
        for line in 'Short', 'long ' * 60:
            s = self.strip('wave', scene(line, ()))
            self.assertLess(s.pieces[-1].start, 2000)

    def test_arabic_moves_by_word(self):
        s = self.strip('wave', scene('غدا نغني معا', ()))
        self.assertTrue(s.rtl)
        self.assertEqual(len(s.pieces), 3)
        self.assertGreater(s.pieces[0].left, s.pieces[2].left)
        self.assertEqual((s.edge(0), s.edge(9000)), (s.long, 0))

    def test_every_look_paints_any_line(self):
        for name, look in bl.LOOKS.items():
            for got in scene(), scene('غدا نغني معا', ()), scene('七色の虹をかけて', ()), scene('a', ((1000, 0),), end=None), scene('🎵 é', ()):
                s = self.strip(name, got)
                for now, age in (0, 0.), (1000, .05), (1600, .3), (9000, 9.):
                    for still in False, True:
                        img = cairo.ImageSurface(cairo.FORMAT_ARGB32, 300, 30)
                        look.paint(cairo.Context(img), s, 10, 4, self.view(now, age, still))

    def test_nothing_moves_when_motion_is_reduced(self):
        for name in 'wave', 'rain', 'flap', 'beat', 'glitch', 'decode', 'fire', 'spot', 'rainbow', 'munch':
            s, seen = self.strip(name, scene(), True), set()
            for age, clock in (0., 1.), (.1, 7.7):
                img = cairo.ImageSurface(cairo.FORMAT_ARGB32, 300, 30)
                bl.LOOKS[name].paint(cairo.Context(img), s, 10, 4, self.view(1600, age, True)._replace(clock=clock, bands=(0.,)*16, punch=0.))
                seen.add(bytes(img.get_data()))
            self.assertEqual(len(seen), 1, name)


if __name__ == '__main__':
    unittest.main()
