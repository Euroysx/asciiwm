"""Exercise the exact native analyzer shipped with the bar."""
import ctypes as ct
import math
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'lib/widgets'))
try:
    from pulse_pcm import Analysis
except ImportError:
    Analysis = None


@unittest.skipUnless(Analysis and shutil.which('cc') and shutil.which('pkg-config') and
                     not subprocess.call(['pkg-config', '--exists', 'cairo']), 'needs cairo, GLib and cc')
class Views(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        out = pathlib.Path(tmp.name) / 'strip.so'
        flags = subprocess.check_output(['pkg-config', '--cflags', '--libs', 'cairo'], text=True).split()
        subprocess.run(['cc', '-O2', '-shared', '-fPIC', ROOT / 'lib/eye/strip.c', *flags, '-lm', '-o', out], check=True)
        cls.lib = ct.CDLL(str(out))

    def sample(self, freq, level):
        a = Analysis(self.lib.strip_spectrum)
        buf = b''.join(struct.pack('<h', int(math.sin(math.tau*freq*i/44100)*level))*2 for i in range(4096))
        a.feed(buf[:711])
        a.feed(buf[711:])
        values, hit = a.read(1.)
        self.assertEqual(len(values), 64)
        self.assertTrue(all(0 <= v <= 1 for v in values))
        return values, hit

    def test_pitch_and_onset(self):
        low, beat = self.sample(86, 17000)
        high, other = self.sample(1700, 17000)
        self.assertGreater(beat, 0)
        self.assertEqual(other, 0)
        self.assertLess(low.index(max(low)), high.index(max(high)))

    def test_quiet_and_dynamic_range(self):
        self.assertEqual(self.sample(86, 0), ((0.,)*64, 0.))
        soft, _ = self.sample(86, 3200)
        loud, _ = self.sample(86, 17000)
        self.assertGreater(max(loud), max(soft))
