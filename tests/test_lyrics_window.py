import math
from pathlib import Path
import sys
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import awmlib as dl  # noqa: E402
import pulse_track as pulse  # noqa: E402
try:
    import lyrics
    import verses
except (ImportError, ValueError):
    lyrics = None

SONG = pulse.parse_lrc('[00:05.00]<00:05.00>One <00:05.50>two\n[00:07.00]\n[00:08.00]three\n[00:10.00]\n[00:20.00]four\n[00:22.00]')


@unittest.skipUnless(lyrics, 'needs GTK for Python')
class Window(unittest.TestCase):
    def test_rows(self):
        rows = lyrics.rows_of(SONG)
        self.assertEqual([(r.line, r.start, r.end) for r in rows],
                         [('', 0, 5000), ('One two', 5000, 7000), ('three', 8000, 10000), ('', 10000, 20000), ('four', 20000, 22000)])
        self.assertEqual([lyrics.row_at(rows, ms) for ms in (None, 0, 4950, 7500, 8000, 15000, 99000)], [None, 0, 1, 1, 2, 3, 4])
        plain = lyrics.rows_of(pulse.Lyrics(plain='a\n\nb'))
        self.assertEqual([r.line for r in plain], ['a', '', 'b'])
        self.assertIsNone(lyrics.row_at(plain, 5000))
        self.assertEqual(lyrics.rows_of(pulse.EMPTY), [])

    def test_how_far_it_is_sung(self):
        rows = lyrics.rows_of(SONG)
        self.assertEqual([lyrics.reach(rows[1], ms) for ms in (5000, 5250, 5500, 6500)], [0, 2, 4, 7])
        self.assertEqual(lyrics.reach(rows[1], 5100, True), 4)
        self.assertEqual(lyrics.reach(rows[2], 9000), 5)
        self.assertAlmostEqual(lyrics.reach(rows[3], 15000), len(lyrics.DOTS) / 2)
        self.assertEqual(lyrics.reach(rows[1], None), 0)

    def test_big_letters_in_every_direction(self):
        look = (.5, .5, .6), (.9, .5, .7), (1, 1, 1), (1, 1, 1)
        for text, rtl in (('sing it slow and sing it loud again', False), ('غدا نغني معا', True), ('七色の文字', False), (lyrics.DOTS, False)):
            for characters in (True, False):
                s = lyrics.Sprite(text, 40, 420, 1, look, characters)
                self.assertEqual((s.lanes[0].first, s.lanes[-1].last, s.lanes[0].rtl), (0, len(text), rtl))
                self.assertEqual(s.swept(0), [])
                self.assertEqual(len(s.swept(len(text))), len(s.lanes))
                _lane, left, right, edge = s.swept(1.5)[0]
                self.assertTrue(left < right and edge in (left, right))
                self.assertEqual(edge == left, rtl)
                self.assertTrue(any(bytes(s.hot.get_data())))
                self.assertEqual(len(s.scraps), verses.SCRAPS if characters else 1)

    def test_colour_of_the_cover(self):
        def found(*colour):
            return lyrics.accent_of(bytes(colour) * 576, 72, 24, 24, 3)
        self.assertEqual(found(90, 90, 90), lyrics.ACCENT)
        red = found(150, 20, 30)
        self.assertGreater(int(red[1:3], 16), int(red[3:5], 16) + 40)
        self.assertGreater(dl.brightness(red), .25)

    def test_covers_from_strange_places(self):
        with mock.patch.object(lyrics, 'urlopen') as net:
            for url in ('http://a/b.png', 'ftp://a/b', 'data:image/png;base64,AA', 'https://a/b.png', ''):
                self.assertIsNone(lyrics.read_cover(url, False))
            net.assert_not_called()
            net.return_value.__enter__.return_value.read.return_value = b'x' * (lyrics.COVER + 1)
            self.assertIsNone(lyrics.read_cover('https://a/b.png', True))


@unittest.skipUnless(lyrics, 'needs GTK for Python')
class Styles(unittest.TestCase):
    TEXTS = 'Sing it slow and sing it loud, again', 'غدا نغني معا', '七色の文字が歌う', ''

    def stage(self, reduced=False, rows=None, wide=640, high=460):
        import cairo
        rows = rows or [verses.Row(t, 5000 * n, 5000 * n + 5000, ()) for n, t in enumerate(self.TEXTS)]
        s = mock.Mock(rows=rows, now=None, was=None, hover=None, scroll=0, aim=0, flow=3.2, changed=0, accent='#e08fc0', reduced=reduced,
                      playing=True, bands=[.4] * 64, sprites={}, wanted=set(), heights={}, words={}, shown=[], style=None)
        s.name = 'blocks'
        s.get_width.return_value, s.get_height.return_value, s.get_scale_factor.return_value = wide, high, 1
        for name in ('sizes', 'margin', 'look', 'text', 'height', 'small', 'line', 'under'):
            setattr(s, name, getattr(lyrics.Stage, name).__get__(s))

        def want(key, kind, text, size, room):
            if key not in s.sprites:
                s.sprites[key] = kind(text, size, room, 1, s.look(), True, False)
            return s.sprites[key]
        s.want = want
        return s, cairo.ImageSurface(cairo.FORMAT_ARGB32, wide, high)

    def test_all_styles_draw_every_script_at_every_moment(self):
        import cairo
        self.assertEqual(set(lyrics.STYLES) | {'blocks', 'clean'}, set(dl.LYRIC_STYLES))
        for name, kind in lyrics.STYLES.items():
            for reduced in (False, True):
                s, surface = self.stage(reduced)
                s.style = kind(s)
                s.style.reset()
                for now, was, clock, part in ((None, None, None, 1.), (0, None, 100, .2), (0, None, 2600, 1.), (1, 0, 5100, .3), (1, 0, 9000, 1.),
                                              (2, 1, 10060, .1), (2, 1, 14000, 1.), (3, 2, 17000, 1.)):
                    s.now, s.was, s.shown = now, was, []
                    cr = cairo.Context(surface)
                    cr.set_operator(cairo.OPERATOR_CLEAR)
                    cr.paint()
                    cr.set_operator(cairo.OPERATOR_OVER)
                    s.style.draw(cr, 640, 460, clock, 50 + part, part, part, 1.)
                    surface.flush()
                    self.assertTrue(any(bytes(surface.get_data())), (name, now))
                    if now is not None:
                        self.assertIn(now, [i for i, _top, _bottom in s.shown], (name, now))

    def test_the_board_knows_its_letters(self):
        for text, fits in (('Où vas-tu, été ?', True), ('Привет мир', True), ('غدا', False), ('七色', False)):
            s, _surface = self.stage(rows=[verses.Row(text, 0, 5000, ())])
            board = lyrics.STYLES['flap'](s)
            board.reset()
            self.assertEqual(board.suits(), fits, text)
        line = 'now the whole wide canvas hums along with me until the morning comes'
        s, _surface = self.stage(rows=[verses.Row(line, 0, 5000, ())])
        board = lyrics.STYLES['flap'](s)
        board.reset()
        cells, _spots = board.page(0, 22, 11)
        self.assertEqual(sorted((where, ch) for ch, _n, where in cells.values()), [(n, ch.upper()) for n, ch in enumerate(line) if ch != ' '])

    def test_when_each_word_starts(self):
        rows = lyrics.rows_of(SONG)
        self.assertEqual([(w.first, w.last, w.start) for w in verses.words_of(rows[1])], [(0, 3, 5000), (4, 7, 5500)])
        words = verses.words_of(verses.Row('one two three', 1000, 9000, ()))
        self.assertEqual([w.start for w in words], sorted(w.start for w in words))
        self.assertLess(words[-1].start, 9000)
        self.assertEqual(len(verses.words_of(verses.Row('七色の文字が歌う', 0, 4000, ()))), 2)

    def test_a_strange_choice(self):
        for wrong in ('xx', 5, None, ['neon']):
            with mock.patch.object(dl, 'prefs', return_value={'pulse_style': wrong}):
                self.assertEqual(dl.pulse_prefs()['pulse_style'], 'blocks')


class Place(unittest.TestCase):
    def test_in_the_middle_of_the_room_the_bar_leaves(self):
        state = dict(outputs=[dict(active=True, size=[1440, 900])], camera=[320, -150], zoom=1, windows=[])
        with mock.patch.object(dl, 'bar_room', return_value=(0, 58, 0, 0)):
            self.assertEqual(dl.widget_target('lyrics', state), (320, -179))
        self.assertLess(math.hypot(*dl.WIDGET_SIZES['lyrics']), 1200)


class Seek(unittest.TestCase):
    def test_both_ways_to_jump(self):
        pair = 'spotify', 'bus'
        for track, method, where in (('/song/1', 'SetPosition', 30_000_000), (None, 'Seek', 20_000_000)):
            t = pulse.Tracker(lambda _: None)
            t.running, t.glib = True, mock.Mock()
            t.glib.Variant.is_object_path.return_value = True
            p = t.players[pair] = pulse.Player()
            p.update({'PlaybackStatus': 'Paused', 'Metadata': {'xesam:title': 'a', 'mpris:length': 60_000_000, 'mpris:trackid': track}}, 1)
            p.update({'Position': 10_000_000}, 1)
            t.buses['bus'] = object()
            with mock.patch.object(t, '_call') as call, mock.patch.object(t, '_load'):
                t.seek(30)
            self.assertEqual(call.call_args.args[4], method)
            self.assertEqual(t.glib.Variant.call_args.args[1][-1], where)
            self.assertEqual(p.position(9), 30)
            self.assertEqual(t.cover(), '')


if __name__ == '__main__':
    unittest.main()
