import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

LIB = Path(__file__).resolve().parent.parent / 'lib'
sys.path[:0] = [str(LIB), str(LIB / 'widgets')]
import pointer_cycle as cycle


class PointerCycle(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.enterContext(patch.object(cycle.dl, 'root', return_value=self.root))

    def test_opt_in_and_limits(self):
        self.assertEqual(cycle.settings(), (False, 300, 'all'))
        cycle.configure(step=-99, pool='live')
        self.assertEqual(cycle.settings(), (False, 10, 'live'))
        with patch.object(cycle.subprocess, 'Popen') as start:
            cycle.configure(True)
            cycle.configure(step=99)
            self.assertEqual(cycle.settings(), (True, 3600, 'live'))
            cycle.configure(False)
            start.assert_called_once()
        self.assertEqual(cycle.settings(), (False, 3600, 'live'))
        self.assertFalse((self.root / 'background-rotation').exists())

    def test_bad_preferences_are_off(self):
        for value in ([], {'enabled': True, 'pool': [], 'seconds': 60},
                      {'enabled': True, 'pool': 'all', 'seconds': 0},
                      {'enabled': True, 'pool': 'system', 'seconds': 60}):
            cycle.dl.write_json(self.root / 'pointer-rotation', value)
            self.assertEqual(cycle.settings(), cycle.DEFAULT)

    def test_pools_and_shuffle(self):
        deck = cycle.Shuffle()
        self.assertIsNone(deck.pick('all', 'none'))
        still, live = {'asciiwm-arrow', 'asciiwm-sword'}, {'asciiwm-rain', 'asciiwm-orbit'}
        for name in still | live | {'default', 'asciiwm-unknown'}:
            path = self.root / 'icons' / name / 'cursors/default'
            path.parent.mkdir(parents=True)
            path.touch()
        for pool, choices in [('still', still), ('live', live), ('all', still | live)]:
            theme = 'none'
            seen = set()
            for _ in choices:
                theme = deck.pick(pool, theme)
                seen.add(theme)
            self.assertEqual(seen, choices)
            self.assertNotEqual(deck.pick(pool, theme), theme)

    def test_next_is_independent_of_timer_and_size(self):
        (self.root / 'config.toml').write_text('[cursor]\ntheme = "asciiwm-arrow"\nsize = 48\n')
        path = self.root / 'icons/asciiwm-rain/cursors/default'
        path.parent.mkdir(parents=True)
        path.touch()
        cycle.configure(pool='live')
        with patch.object(cycle.dl, 'tune', return_value=True) as tune:
            self.assertEqual(cycle.next_pointer(), 'asciiwm-rain')
            tune.assert_called_once_with({('cursor', 'theme'): 'asciiwm-rain'})
        self.assertFalse(cycle.settings()[0])
