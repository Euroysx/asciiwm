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
static float sat(float v) { return v < 0 ? 0 : v > 1 ? 1 : v; }
#include "brain.h"
void wipe(float rate) { memset(&brain, 0, sizeof brain); fixed_rate = rate; }
void load(float busy, float waiting) { feel_load(busy, waiting); }
int level(void) { return brain.load; }
const char *why(void) { return brain.why; }
double decide(double at, float speed, float cost, int flags) {
    int64_t step = think((struct senses){(int64_t)(at * 1e6) + 1000000, speed, cost, flags & 1, flags & 2, flags & 4, flags & 8});
    return step > 0 ? 1e6 / step : -1;
}
"""
OVER, BEHIND, BATTERY, TIED = 1, 2, 4, 8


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
        cls.lib.decide.argtypes = [ctypes.c_double, ctypes.c_float, ctypes.c_float, ctypes.c_int]
        cls.lib.load.argtypes, cls.lib.wipe.argtypes = [ctypes.c_float] * 2, [ctypes.c_float]

    @classmethod
    def tearDownClass(cls):
        cls.folder.cleanup()

    def setUp(self):
        self.at = 0.0
        self.lib.wipe(0)

    def run_for(self, seconds, speed=0.0, cost=5.0, flags=0):
        rates, end = [], self.at + seconds
        while self.at < end:
            rates.append(self.lib.decide(self.at, speed, cost, flags))
            self.at += 1 / rates[-1]
        return rates

    def why(self):
        return self.lib.why().decode()

    def test_fast_movement_gets_the_full_rate_quickly(self):
        self.run_for(3, .05)
        self.assertAlmostEqual(self.run_for(.1, 1)[0], 30, delta=9)
        self.assertGreater(self.run_for(.2, 1)[-1], 43)
        self.assertEqual(self.why(), 'fast')

    def test_slow_movement_settles_at_thirty(self):
        self.run_for(1, 1)
        self.assertAlmostEqual(self.run_for(5, .05)[-1], 30, delta=1)
        self.assertEqual(self.why(), 'slow')

    def test_a_cheap_scene_keeps_the_full_rate(self):
        self.assertGreater(self.run_for(4, .05, cost=1)[-1], 44)

    def test_the_rate_never_drops_in_a_jump_while_visible(self):
        rates = self.run_for(1, 1) + self.run_for(4, 0)
        self.assertLess(max(a - b for a, b in zip(rates, rates[1:])), 1.5)

    def test_the_lowest_limit_wins(self):
        for flags, rate, why in ((OVER, 30, 'window'), (OVER | BATTERY, 20, 'battery'), (OVER | BATTERY | BEHIND, 5, 'covered')):
            with self.subTest(why=why):
                self.assertAlmostEqual(self.run_for(6, 1, flags=flags)[-1], rate, delta=.5)
                self.assertEqual(self.why(), why)
        self.assertGreater(self.run_for(.6, 1)[-1], 43)

    def test_resting_only_after_a_while(self):
        self.run_for(7, 0)
        self.assertEqual(self.why(), 'slow')
        self.assertAlmostEqual(self.run_for(6, 0)[-1], 24, delta=.5)
        self.assertEqual(self.why(), 'resting')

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
        self.assertAlmostEqual(self.run_for(6, 1)[-1], 12, delta=.5)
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

    def test_a_scene_that_needs_every_frame_gets_them(self):
        self.assertAlmostEqual(self.run_for(12, 0, flags=TIED | OVER)[-1], 45, delta=.1)
        self.assertEqual(self.why(), 'tied')
        self.assertAlmostEqual(self.run_for(6, 1, flags=TIED | BATTERY)[-1], 30, delta=.5)
        self.assertAlmostEqual(self.run_for(6, 1, flags=TIED | BEHIND)[-1], 5, delta=.5)

    def test_a_fixed_rate_is_obeyed(self):
        self.lib.wipe(45)
        for _ in range(4):
            self.lib.load(1, .9)
        self.assertAlmostEqual(self.run_for(4, .01, flags=OVER)[-1], 45, delta=.1)
        self.assertAlmostEqual(self.run_for(4, 1, flags=BEHIND)[-1], 5, delta=.5)

    def test_anything_at_all_stays_in_bounds(self):
        dice = random.Random(7)
        for _ in range(60000):
            rate = self.lib.decide(self.at, dice.choice((0, .01, .3, 2, 500, 1e9)), dice.choice((0, .5, 3, 40, 1e6)), dice.randrange(16))
            self.assertTrue(4.9 <= rate <= 45.1, rate)
            self.at = max(0, self.at + dice.choice((0, .0001, .02, .2, 5, 90000)))
            if dice.random() < .1:
                self.lib.load(dice.random(), dice.random())


if __name__ == '__main__':
    unittest.main()
