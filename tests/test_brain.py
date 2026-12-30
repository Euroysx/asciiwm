import ctypes
from pathlib import Path
import random
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
HARNESS = """
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include "brain.h"
void wipe(float rate) { memset(&brain, 0, sizeof brain); fixed_rate = rate; }
void load(float busy, float waiting) { feel_load(busy, waiting); }
int level(void) { return brain.load; }
const char *why(void) { return brain.why; }
double decide(double at, int flags) {
    int64_t step = think((struct senses){(int64_t)(at * 1e6) + 1000000, flags & 1, flags & 2});
    return step > 0 ? 1e6 / step : -1;
}
"""
BATTERY, TIED = 1, 2


@unittest.skipUnless(shutil.which('cc'), 'needs a C compiler')
class BrainTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = tempfile.TemporaryDirectory()
        source, out = Path(cls.folder.name, 'brain.c'), Path(cls.folder.name, 'brain.so')
        source.write_text(HARNESS)
        subprocess.run(['cc', '-O2', '-Wall', '-Werror', '-shared', '-fPIC', f'-I{ROOT}/lib/eye', source, '-lm', '-o', out], check=True)
        cls.lib = ctypes.CDLL(str(out))
        cls.lib.decide.restype, cls.lib.why.restype = ctypes.c_double, ctypes.c_char_p
        cls.lib.decide.argtypes = [ctypes.c_double, ctypes.c_int]
        cls.lib.load.argtypes, cls.lib.wipe.argtypes = [ctypes.c_float] * 2, [ctypes.c_float]

    @classmethod
    def tearDownClass(cls):
        cls.folder.cleanup()

    def setUp(self):
        self.at = 0.0
        self.lib.wipe(0)

    def run_for(self, seconds, flags=0):
        rates, end = [], self.at + seconds
        while self.at < end:
            rates.append(self.lib.decide(self.at, flags))
            self.at += 1 / rates[-1]
        return rates

    def why(self):
        return self.lib.why().decode()

    def test_it_runs_at_full_speed_from_the_first_frame(self):
        self.assertGreater(min(self.run_for(20)), 45)
        self.assertEqual(self.why(), 'full')

    def test_the_rate_never_drops_in_a_jump(self):
        rates = self.run_for(1) + self.run_for(6, flags=BATTERY)
        self.assertLess(max(a - b for a, b in zip(rates, rates[1:])), 1.5)

    def test_a_battery_lowers_it_and_the_charger_brings_it_back(self):
        self.assertAlmostEqual(self.run_for(6, flags=BATTERY)[-1], 20, delta=.5)
        self.assertEqual(self.why(), 'battery')
        self.assertGreater(self.run_for(.6)[-1], 43)

    def test_windows_do_not_count(self):
        """See-through apps show the background, so it moves there as it does beside them."""
        for name in ('brain.h', 'eye.c', 'eye-start'):
            text = (ROOT / 'lib/eye' / name).read_text()
            for word in ('behind', '"window"', '"covered"', '"State\\"', 'solid()'):
                self.assertNotIn(word, text, name)

    def test_a_short_burst_of_work_changes_nothing(self):
        self.lib.load(1, .9)
        self.assertEqual(self.lib.level(), 0)
        self.lib.load(.1, 0)
        self.lib.load(1, .9)
        self.assertEqual(self.lib.level(), 0)

    def test_a_busy_processor_is_noticed_and_forgotten_slowly(self):
        for _ in range(2):
            self.lib.load(.8, .05)
        self.assertEqual(self.lib.level(), 1)
        for _ in range(2):
            self.lib.load(1, .9)
        self.assertEqual(self.lib.level(), 2)
        self.assertAlmostEqual(self.run_for(6)[-1], 12, delta=.5)
        for _ in range(3):
            self.lib.load(.1, 0)
        self.assertEqual(self.lib.level(), 2)
        self.lib.load(.1, 0)
        self.assertEqual(self.lib.level(), 0)

    def test_waiting_programs_on_an_idle_processor_do_not_count(self):
        for _ in range(9):
            self.lib.load(.2, .9)
        self.assertEqual(self.lib.level(), 0)

    def test_one_busy_core_of_many_does_not_count(self):
        for _ in range(9):
            self.lib.load(1 / 16, .02)
        self.assertEqual(self.lib.level(), 0)

    def test_a_scene_that_needs_more_frames_keeps_more_on_battery(self):
        self.assertAlmostEqual(self.run_for(6, flags=TIED | BATTERY)[-1], 30, delta=.5)

    def test_a_fixed_rate_is_obeyed(self):
        self.lib.wipe(45)
        for _ in range(4):
            self.lib.load(1, .9)
        self.assertAlmostEqual(self.run_for(4)[-1], 45, delta=.1)

    def test_anything_at_all_stays_in_bounds(self):
        dice = random.Random(7)
        for _ in range(60000):
            rate = self.lib.decide(self.at, dice.randrange(4))
            self.assertTrue(11.9 <= rate <= 45.5, rate)
            self.at = max(0, self.at + dice.choice((0, .0001, .02, .2, 5, 90000)))
            if dice.random() < .1:
                self.lib.load(dice.random(), dice.random())


if __name__ == '__main__':
    unittest.main()
