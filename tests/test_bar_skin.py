"""The bar's character painter, without a display."""
import ctypes as ct
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
try:
    import bar_skin as skin
except (ImportError, ValueError):
    skin = None
W, H = 400, 42


def buildable():
    return skin and shutil.which('cc') and shutil.which('pkg-config') and \
        not subprocess.run(['pkg-config', '--exists', 'cairo']).returncode


@unittest.skipUnless(buildable(), 'needs GTK for Python, cc and cairo')
class Painter(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        out = pathlib.Path(self.tmp.name) / 'bar-strip.so'
        flags = subprocess.check_output(['pkg-config', '--cflags', '--libs', 'cairo'], text=True).split()
        subprocess.run(['cc', '-O1', '-Wall', '-Werror', '-shared', '-fPIC', ROOT / 'lib/eye/strip.c', *flags, '-lm',
                        '-o', out], check=True)
        self.lib = skin.load(out)
        self.assertTrue(self.lib.strip_open(W, H, 1))
        self.lib.strip_colours((ct.c_uint32 * 6)(0x5fd8d0, 0xffffff, 0x9aa8c1, 0x33415a, 0x0f1522, 0x212c40))
        self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21), skin.Item(skin.GAUGE, 0, 60, 7, 28, 28, .5, 0x5fd8d0),
                   skin.Item(skin.BUTTON, 0, 200, 4, 30, 34), skin.Item(skin.CLOCK, 0, 300, 3, 78, 36, 0, 0xffffff, b'12:34'))

    def items(self, *items):
        self.lib.strip_items((skin.Item * len(items))(*items), len(items))

    def paint(self):
        out = ct.create_string_buffer(W * H * 4)
        self.lib.strip_paint(ct.addressof(out))
        return out.raw

    def test_controls_without_icon_fonts(self):
        from widgets import desktop_data
        names = set(skin.STROKES)
        for path in ('widgets/bar.py', 'widgets/dock.py', 'lib/widgets/pulse_view.py'):
            source = (ROOT / path).read_text()
            for name in tuple(names):
                if repr(name) in source:
                    names.discard(name)
        for codes, _, name in desktop_data.SKY:
            for day in (True, False):
                key = desktop_data.sky(codes[0], day)[1]
                self.assertIn(key, skin.STROKES)
                names.discard(key)
        self.assertFalse(names)
        for name in skin.STROKES:
            canvas = skin.cairo.ImageSurface(skin.cairo.FORMAT_ARGB32, 16, 16)
            skin.draw_symbol(skin.cairo.Context(canvas), name, 16, 16)
            self.assertTrue(any(canvas.get_data()), name)

    def test_spectrum_inherits_live_palette(self):
        self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21), skin.Item(skin.LYRICS, 0, 20, 6, 354, 30, 70))
        audio = self.lib.strip_audio
        audio.argtypes = [ct.POINTER(ct.c_float), ct.c_float]
        audio.restype = None
        audio((ct.c_float * 64)(*([1.] * 64)), 1.)
        for accent, channel in ((0xff0000, 2), (0x0000ff, 0)):
            self.lib.strip_colours((ct.c_uint32 * 6)(accent, 0xffffff, 0x777777, 0x333333, 0x111111, 0x222222))
            rgba = self.paint()
            self.assertEqual(rgba[1::4], rgba[2-channel::4])
            self.assertGreater(max(rgba[channel::4]), 190)

    def test_audio_never_changes_pixels_outside_the_caption(self):
        audio = self.lib.strip_audio
        audio.argtypes = [ct.POINTER(ct.c_float), ct.c_float]
        audio.restype = None
        data = (ct.c_float * 64)(*([1.] * 64))
        island = skin.Item(skin.ISLAND, 0, 0, 0, W, H, 20)
        for scale in (1, 2):
            self.assertTrue(self.lib.strip_open(W, H, scale))

            def render(gain):
                audio(data, gain)
                out = ct.create_string_buffer(W * H * scale**2 * 4)
                self.lib.strip_paint(ct.addressof(out))
                return out.raw

            for x, width, pad in ((21, 354, 70), (136, 192, 24)):
                self.items(island, skin.Item(skin.LYRICS, 0, x, 6, width, 30, pad),
                           skin.Item(skin.QUIET, 0, x+pad, 6, width-2*pad, 30, .06))
                rest, beat = render(0.), render(1.)
                changed = [(i//4 % (W*scale), i//4 // (W*scale))
                           for i, (a, b) in enumerate(zip(rest, beat)) if a != b]
                self.assertTrue(any(i < (x+pad)*scale for i, j in changed))
                self.assertTrue(any(i >= (x+width-pad)*scale for i, j in changed))
                self.assertTrue(all(x*scale <= i < (x+width)*scale and 6*scale <= j < 36*scale
                                    for i, j in changed))
            self.items(island)
            self.assertEqual(render(0.), render(1.))

    def test_spectrum_preserves_bar_shape_and_goes_idle(self):
        self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21), skin.Item(skin.LYRICS, 0, 20, 6, 354, 30, 70))
        audio = self.lib.strip_audio
        audio.argtypes = [ct.POINTER(ct.c_float), ct.c_float]
        audio.restype = None
        data = (ct.c_float * 64)(*([.6] * 64))
        rest = self.paint()
        audio(data, 1.)
        active = self.paint()
        self.assertNotEqual(active, rest)
        self.assertEqual(list(map(bool, active[3::4])), list(map(bool, rest[3::4])))
        audio(data, 0.)
        self.assertEqual(rest, self.paint())

    def settle(self, x, y, limit=400):
        for n in range(limit):
            if not self.lib.strip_step(x, y, 1/60):
                return n
        self.fail('still moving after a pointer that stopped')

    @staticmethod
    def light(picture, x0, x1):
        return sum(sum(picture[(j*W + i)*4:(j*W + i)*4 + 3]) for j in range(H) for i in range(x0, x1))

    def test_follows_the_pointer_and_comes_to_rest(self):
        self.settle(110, 20)
        left = self.paint()
        self.assertLess(self.settle(260, 20), 180)
        right = self.paint()
        self.assertGreater(self.light(left, 95, 125), 1.5 * self.light(right, 95, 125))
        self.assertGreater(self.light(right, 245, 275), 1.5 * self.light(left, 245, 275))
        self.assertFalse(self.lib.strip_step(260, 20, 1/60))
        self.assertEqual(right, self.paint())

    def test_reacts_to_a_pointer_far_below(self):
        self.settle(20, 700)
        before = self.paint()
        self.settle(380, 700)
        self.assertNotEqual(before, self.paint())

    def test_draws_only_on_islands(self):
        self.settle(5, 20)
        picture = self.paint()
        for x in (0, 5, 9, 391, 399):
            self.assertEqual(bytes(4), picture[(20*W + x)*4:(20*W + x)*4 + 4])
        self.assertGreater(picture[(20*W + 150)*4 + 3], 200)

    def test_a_click_sends_out_a_wave_that_ends(self):
        self.settle(110, 20)
        self.lib.strip_ping(110, 20)
        self.assertTrue(self.lib.strip_step(110, 20, 1/60))
        self.settle(110, 20)

    def test_odd_input(self):
        self.assertFalse(self.lib.strip_open(0, 42, 1))
        self.assertFalse(self.lib.strip_open(W, H, 9))
        self.items(skin.Item(skin.BOX, 1, -50, -9, 4000, 900, 0, 0xffffff), skin.Item(skin.FRAME, 0, -5, -5, 900, 90),
                   skin.Item(skin.GAUGE, 0, 395, 30, 28, 28, 1, 0xffffff), skin.Item(skin.CLOCK, 0, 390, 3, 78, 36, 0, 1, b'x9:/'))
        self.lib.strip_step(-1e6, 1e6, 0)
        self.paint()
        self.assertTrue(self.lib.strip_open(W, H, 2))
        out = ct.create_string_buffer(W * H * 16)
        self.lib.strip_paint(ct.addressof(out))

    def test_the_clock_can_be_drawn_both_ways(self):
        for text in (b'13:07', b'1:07 PM', b'12:59 AM', b'PM'):
            self.assertGreater(self.lib.strip_clock_width(text), 20, text)
            self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21))
            empty = self.paint()
            self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21), skin.Item(skin.CLOCK, 0, 200, 3, 120, 36, 0, 0xffffff, text))
            self.assertGreater(self.light(self.paint(), 200, 330), self.light(empty, 200, 330), text)

    def test_local_dates_keep_the_clock_digits(self):
        import datetime
        import bar_date
        import lang
        self.addCleanup(lang.load, lang.now)
        when = datetime.date(2026, 12, 26)
        for code in lang.LANGUAGES:
            lang.load(code)
            text = lang.strftime('%a %d %b', when)
            with self.subTest(language=code):
                width, runs = bar_date.layout(self.lib, text, code, 1)
                if not width and not text.isascii():
                    import cairo
                    cr = cairo.Context(cairo.ImageSurface(cairo.FORMAT_A8, 1, 1))
                    cr.select_font_face('DejaVu Sans', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
                    if lang.drawn(cr, text).get_unknown_glyphs_count():
                        self.skipTest(f'no font for {code}')
                self.assertGreater(width, 70)
                self.assertEqual([part for _, part, day in runs if day], [b'26'])
                if code in ('zh', 'ja'):
                    self.assertEqual(runs[0], (0, b'12', False))
                if code == 'ar':
                    self.assertIs(runs[0][1], bar_date.ink('ar', 'ديسمبر', 1))
                if code in ('en', 'fr'):
                    self.assertEqual([part for _, part, _ in runs], [b'SAT' if code == 'en' else b'SAM', b'26', b'DEC'])
                for _, part, _ in runs:
                    if not isinstance(part, bytes):
                        self.assertTrue(any(part.get_data()))
                        self.assertLessEqual(part.get_height(), H)
                self.assertAlmostEqual(bar_date.layout(self.lib, text, code, 2)[0], width)

    def test_every_english_date_can_be_drawn(self):
        for text in ('MON TUE WED THU FRI SAT SUN 0123456789 JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC').split():
            self.assertGreater(self.lib.strip_date_width(text.encode()), 20, text)
            self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21))
            blank = self.paint()
            self.items(skin.Item(skin.ISLAND, 0, 10, 0, 380, 42, 21), skin.Item(skin.DATE, 0, 20, 3, 200, 36, 0, 0xffffff, text.encode()[:8]))
            self.assertGreater(self.light(self.paint(), 20, 180), self.light(blank, 20, 180), text)
        self.assertEqual(self.lib.strip_date_width('ZÁŘ'.encode()), 0)

    def panel(self, **more):
        self.assertTrue(self.lib.strip_open(300, 400, 1))
        self.items(skin.Item(skin.PANEL, 0, 0, 0, 300, 400),
                   skin.Item(skin.BUTTON, more.get('flags', 0), 40, 100, 80, 32),
                   skin.Item(skin.SLIDER, 0, 40, 200, 200, 22, more.get('slider', .5), 0x5fd8d0),
                   skin.Item(skin.SWITCH, 0, 40, 260, 36, 20, more.get('switch', 0), 0x5fd8d0),
                   skin.Item(skin.WORD, 0, 10, 10, 175, 34, 0, 0xffffff, b'SETTINGS'))
        out = ct.create_string_buffer(300 * 400 * 4)
        self.lib.strip_paint(ct.addressof(out))
        return out.raw

    @staticmethod
    def glow(picture, x, y, r=20):
        return sum(sum(picture[(j*300 + i)*4:(j*300 + i)*4 + 3]) for j in range(y-r, y+r) for i in range(x-r, x+r))

    def test_a_panel_follows_the_pointer_both_ways_and_rests(self):
        self.panel()
        self.settle(240, 80)
        top = self.panel()
        self.settle(240, 350)
        low = self.panel()
        self.assertGreater(self.glow(top, 240, 80), 1.4 * self.glow(low, 240, 80))
        self.assertGreater(self.glow(low, 240, 350), 1.4 * self.glow(top, 240, 350))
        self.assertFalse(self.lib.strip_step(240, 350, 1/60))
        self.assertEqual(low, self.panel())

    def test_controls_show_their_value(self):
        self.panel()
        self.settle(-900, 200)
        self.assertGreater(self.glow(self.panel(slider=.9), 180, 211, 8), self.glow(self.panel(slider=.1), 180, 211, 8))
        self.assertNotEqual(self.panel(switch=0), self.panel(switch=1))
        self.assertGreater(self.glow(self.panel(flags=skin.LIT), 80, 116, 14), self.glow(self.panel(), 80, 116, 14))

    def test_the_frame_stays_on_a_held_row(self):
        rows = [skin.Item(skin.BUTTON, skin.FLAT, 20, 60 + 40*n, 260, 36) for n in range(4)]

        def picture(held):
            self.assertTrue(self.lib.strip_open(300, 400, 1))
            self.items(skin.Item(skin.PANEL, 0, 0, 0, 300, 400),
                       *(skin.Item(skin.BUTTON, skin.LIT | skin.HELD, *map(float, (20, 60 + 40*n, 260, 36)))
                         if n == held else row for n, row in enumerate(rows)))
            self.settle(150, 78)
            out = ct.create_string_buffer(300 * 400 * 4)
            self.lib.strip_paint(ct.addressof(out))
            return out.raw
        first, last = picture(0), picture(3)
        self.assertGreater(self.glow(last, 40, 198, 16), 1.3 * self.glow(first, 40, 198, 16))
        self.assertFalse(self.lib.strip_step(150, 78, 1/60))

    def test_every_letter_of_the_name_is_drawn(self):
        self.panel()
        self.settle(-900, 200)
        picture = self.panel()
        wide = self.lib.strip_word_width(8) / 8
        for n in range(8):
            x = round(12 + n * wide)
            self.assertGreater(max(max(picture[(j*300 + i)*4:(j*300 + i)*4 + 3]) for j in range(12, 42)
                                   for i in range(x, x + 16)), 180, 'SETTINGS'[n])

    def test_bars_checks_and_rings_show_their_value(self):
        def picture(kind, value, flags=0, box=(20, 60, 200, 200)):
            self.assertTrue(self.lib.strip_open(300, 400, 1))
            self.items(skin.Item(skin.PANEL, 0, 0, 0, 300, 400), skin.Item(skin.QUIET, 0, *box, 0),
                       skin.Item(kind, flags, *box, value, 0x86e0d1))
            self.settle(-900, 200)
            out = ct.create_string_buffer(300 * 400 * 4)
            self.lib.strip_paint(ct.addressof(out))
            raw, (x, y, wide, high) = out.raw, box
            return sum(raw[(j*300 + i)*4 + 1] for j in range(y, y + high) for i in range(x, x + wide))
        for kind, flags, box in ((skin.SLIDER, 1, (20, 60, 200, 12)), (skin.CHECK, 0, (20, 60, 20, 16)),
                                 (skin.RING, 0, (20, 60, 200, 200))):
            self.assertGreater(picture(kind, 1, flags, box), 1.02 * picture(kind, 0, flags, box))

    def test_a_picture_keeps_its_colours_and_clears_under_the_mouse(self):
        w, h = 200, 120
        source = (ct.c_uint32 * (w*h))(*(0xff202020 if x < 100 else 0xffd02020 for _y in range(h) for x in range(w)))
        out = (ct.c_uint32 * (w*h))()

        def draw(x, y, reach):
            self.lib.strip_picture(ct.addressof(source), ct.addressof(out), w, h, x, y, reach)
            return list(out)
        plain = draw(0, 0, 0)
        self.assertTrue(all(p >> 24 == 255 for p in plain))
        self.assertGreater(len(set(plain)), 20)
        red = [p for y in range(h) for p in plain[y*w + 120:y*w + 190]]
        self.assertGreater(sum(p >> 16 & 255 for p in red), 2 * sum(p & 255 for p in red))
        clear = draw(150, 60, 50)
        self.assertEqual(clear[60*w + 150] & 0xffffff, 0xd02020)
        self.assertEqual(clear[60*w + 20], plain[60*w + 20])
        for size in ((1, 1), (3, 200), (200, 3)):
            self.lib.strip_picture(ct.addressof(source), ct.addressof(out), *size, 0, 0, 40)

    def test_missing_painter_is_not_an_error(self):
        self.assertIsNone(skin.load(pathlib.Path(self.tmp.name) / 'none.so'))


if __name__ == '__main__':
    unittest.main()
