import os
import shutil
import subprocess as sp
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'lib'))
import awmlib as dl


class SceneSwitch(unittest.TestCase):
    def test_the_login_screen_knows_every_colour(self):
        header = sp.check_output([REPO / 'lib/eye/colours.sh'], text=True)
        for name, (_, colour) in dl.BACKDROPS.items():
            with self.subTest(scene=name):
                self.assertIn(f'{{"{name}", 0x{colour.lstrip("#")}}},', header)
        self.assertEqual(header.count('0x'), len(dl.BACKDROPS))

    def test_every_background_can_follow_every_other(self):
        if not all(map(shutil.which, ('cc', 'pkg-config'))) or sp.run(['pkg-config', '--exists', 'cairo']).returncode:
            self.skipTest('needs a C compiler and cairo')
        flags = sp.check_output(['pkg-config', '--cflags', '--libs', 'cairo'], text=True).split()
        with tempfile.TemporaryDirectory() as tmp:
            sp.run(['cc', '-O1', '-fno-math-errno', REPO / 'tests/scene_switch.c', *flags, '-lm', '-o', Path(tmp) / 'switch'], check=True)
            out = sp.check_output([Path(tmp) / 'switch'], text=True, env=dict(os.environ), timeout=120)
        seen = [line.split() for line in out.splitlines()]
        self.assertEqual({name for _, name, _ in seen}, set(dl.BACKDROPS))
        self.assertEqual([row for row in seen if int(row[2]) < 5000], [])


if __name__ == '__main__':
    unittest.main()
