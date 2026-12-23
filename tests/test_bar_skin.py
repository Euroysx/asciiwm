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
        out = pathlib.Path(self.tmp.name) / 'bar-strip.so'  # a fresh file, so a fresh state, for every test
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

    def test_missing_painter_is_not_an_error(self):
        self.assertIsNone(skin.load(pathlib.Path(self.tmp.name) / 'none.so'))


if __name__ == '__main__':
    unittest.main()
