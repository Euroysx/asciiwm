"""Tests operate only on temporary installations, never on the user session."""
import io
import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch, Mock

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'lib'))
import upgrade


class Updates(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.current = self.root / 'asciiwm'
        self.current.write_bytes(b'old')
        self.config = self.root / 'config.toml'
        self.config.write_text('[background]\ntype = "default"\n\n[bindings]\n')
        self.source = self.root / 'build'
        self.source.write_bytes(b'new')
        self.candidate = self.root / 'asciiwm.next'
        self.cli = runpy.run_path(str(REPO / 'bin/awm'))
        self.cli['_login_look'].__globals__['LOGIN_LOOK'] = self.root / 'look'
        self.mock = patch.object(upgrade.sp, 'run', return_value=Mock(returncode=0))
        self.mock_run = self.mock.start()
        self.addCleanup(self.mock.stop)

    def stage(self):
        with redirect_stdout(io.StringIO()):
            upgrade.stage(self.root, self.source)
        self.assertEqual(self.current.read_bytes(), b'old')

    def test_defer_then_activate_once(self):
        self.stage()
        self.assertTrue(upgrade.promote(self.root))
        self.assertFalse(upgrade.promote(self.root))
        self.assertEqual(self.current.read_bytes(), b'new')
        self.assertEqual((self.root / 'asciiwm.previous').read_bytes(), b'old')
        self.assertEqual(self.mock_run.call_count, 2)

    def test_settings_for_the_new_compositor_wait_for_it(self):
        waiting = '[decorations]\n#next app_background = "ascii"\n# a note\n'
        self.config.write_text(waiting)
        self.stage()
        self.assertEqual(self.config.read_text(), waiting)
        self.assertTrue(upgrade.promote(self.root))
        self.assertEqual(self.config.read_text(), waiting.replace('#next ', ''))
        self.config.write_text(waiting)
        self.mock_run.return_value = Mock(returncode=1)
        upgrade.wake_settings(self.root)
        self.assertEqual(self.config.read_text(), waiting)

    def test_corrupt_or_stale_update(self):
        for target in (self.current, self.candidate):
            self.current.write_bytes(b'old')
            self.stage()
            target.write_bytes(b'changed')
            prior = self.current.read_bytes()
            with self.assertRaises(RuntimeError):
                upgrade.promote(self.root)
            self.assertEqual(self.current.read_bytes(), prior)

    def test_unsafe_mode(self):
        self.stage()
        self.candidate.chmod(0o777)
        with self.assertRaises(RuntimeError):
            upgrade.promote(self.root)
        self.assertEqual(self.current.read_bytes(), b'old')

    def test_failed_validation(self):
        self.stage()
        self.mock_run.side_effect = OSError('bad executable')
        with self.assertRaises(OSError):
            upgrade.promote(self.root)
        self.assertEqual(self.current.read_bytes(), b'old')

    def test_protected_clients(self):
        restart = self.cli['cmd_restart']
        protect = {'AWM_PROTECT': 'terminal64.exe,metaeditor64.exe'}
        for status, windows in [('active', None), ('active', {}), ('', None),
                                ('activating', None),
                                ('active', {'windows': [{'app_id': 'TERMINAL64.EXE'}]}),
                                ('active', {'windows': [], 'pinned': [{'app_id': 'metaeditor64.exe'}]})]:
            with self.subTest(status=status, windows=windows), redirect_stdout(io.StringIO()), \
                    patch.dict(restart.__globals__, unit=lambda _: status, state=lambda: windows), \
                    patch.dict(os.environ, protect):
                self.assertEqual(restart(), 1)
                self.mock_run.assert_not_called()

    def test_unprotected_clients_may_restart(self):
        restart = self.cli['cmd_restart']
        windows = {'windows': [{'app_id': 'firefox'}]}
        with redirect_stdout(io.StringIO()), \
                patch.dict(restart.__globals__, unit=lambda _: 'active', state=lambda: windows), \
                patch.dict(os.environ, {'AWM_PROTECT': ''}):
            self.assertEqual(restart(), 0)

    def test_cycle_starts_tracking_only_for_interactive_presets(self):
        bg = self.cli['cmd_bg']
        folder = self.root / 'backgrounds'
        folder.mkdir()
        for name in ('eye.jpg', 'skull.jpg', 'ink.jpg', 'matrix.jpg', 'torii.jpg', 'peaks.jpg', 'knot.jpg',
                     'blackhole.jpg', 'whale.jpg', 'wheat.jpg', 'forest.jpg', 'swarm.jpg', 'city.jpg',
                     'dragon.jpg', 'kraken.jpg', 'spider.jpg', 'dungeon.jpg', 'lighthouse.jpg', 'gears.jpg',
                     'harp.jpg', 'letters.jpg',
                     'ufo.jpg', 'sakura.jpg', 'owl.jpg', 'astronaut.jpg', 'tornado.jpg', 'fireworks.jpg',
                     'silk.jpg', 'train.jpg',
                     'kaiju.jpg', 'bamboo.jpg', 'puppet.jpg', 'snowglobe.jpg', 'pyramids.jpg',
                     'dandelion.jpg', 'carousel.jpg', 'koi.jpg',
                     'plasma.jpg', 'frost.jpg', 'fox.jpg', 'pinball.jpg',
                     'vinyl.jpg', 'jelly.jpg', 'kaleido.jpg', 'highway.jpg', 'bloom.jpg', 'castle.jpg',
                     'shrine.jpg', 'titan.jpg', 'wave.jpg', 'phoenix.jpg', 'hourglass.jpg',
                     'hollow.jpg', 'thunder.jpg', 'clash.jpg', 'angler.jpg',
                     'shark.jpg', 'python.jpg', 'scorpion.jpg', 'crocodile.jpg', 'eagle.jpg', 'manta.jpg', 'tiger.jpg',
                     'centipede.jpg', 'hummingbird.jpg', 'cuttlefish.jpg', 'turtle.jpg', 'horse.jpg',
                     'jet.jpg', 'helicopter.jpg', 'driftcar.jpg', 'submarine.jpg', 'mechspider.jpg',
                     'ferro.jpg', 'pawn.jpg', 'diamond.jpg', 'katana.jpg', 'crane.jpg',
                     'statue.jpg', 'worlds.jpg', 'sleeper.jpg',
                     'unseam.jpg', 'address.jpg', 'orchard.jpg', 'lowtide.jpg', 'loosethread.jpg'):
            (folder / name).touch()
        renderer = self.root / 'eye-render'
        renderer.touch(mode=0o755)
        dispatch = Mock()
        with patch.dict(bg.__globals__, ROOT=self.root, socket=lambda: 'private', msg=dispatch,
                        state=lambda: {'layers': list(self.cli['TRACKING'].values())}), redirect_stdout(io.StringIO()):
            self.assertEqual(bg(['awm', 'bg', 'set', 'eye']), 0)
            self.assertIn('eye.jpg', self.config.read_text())
            for preset in ('skull', 'ink', 'matrix', 'torii', 'peaks', 'knot',
                           'blackhole', 'whale', 'wheat', 'forest', 'swarm', 'city',
                           'dragon', 'kraken', 'spider', 'dungeon', 'lighthouse', 'gears', 'harp', 'letters',
                           'ufo', 'sakura', 'owl', 'astronaut', 'tornado', 'fireworks', 'silk', 'train',
                           'kaiju', 'bamboo', 'puppet', 'snowglobe', 'pyramids', 'dandelion', 'carousel', 'koi',
                           'plasma', 'frost', 'fox', 'pinball',
                           'vinyl', 'jelly', 'kaleido', 'highway', 'bloom', 'castle',
                           'shrine', 'titan', 'wave', 'phoenix', 'hourglass',
                           'hollow', 'thunder', 'clash', 'angler',
                           'shark', 'python', 'scorpion', 'crocodile', 'eagle', 'manta', 'tiger',
                           'centipede', 'hummingbird', 'cuttlefish', 'turtle', 'horse',
                           'jet', 'helicopter', 'driftcar', 'submarine', 'mechspider',
                           'ferro', 'pawn', 'diamond', 'katana', 'crane',
                           'statue', 'worlds', 'sleeper',
                           'unseam', 'address', 'orchard', 'lowtide', 'loosethread'):
                self.assertEqual(bg(['awm', 'bg', 'cycle']), 0)
                self.assertIn(preset + '.jpg', self.config.read_text())
            self.assertEqual(dispatch.call_count, 86)
            self.assertEqual(bg(['awm', 'bg', 'cycle']), 0)
            self.assertIn('eye.jpg', self.config.read_text())
        self.assertEqual(dispatch.call_count, 87)
        dispatch.assert_called_with('action', 'exec', str(self.root / 'eye-start'))

    def test_background_never_restarts(self):
        fn = self.cli['cmd_bg']
        picture = self.root / 'my "blue" sky.png'
        picture.touch()
        with patch.dict(fn.__globals__, ROOT=self.root), redirect_stdout(io.StringIO()):
            self.assertEqual(fn(['awm', 'bg', 'image', str(picture), '--mirror']), 0)
        self.assertIn(r'my \"blue\" sky.png', self.config.read_text())
        self.assertIn('mirror_tile = true', self.config.read_text())
        self.assertTrue(self.config.read_text().endswith('[bindings]\n'))
        self.mock_run.assert_called_once()
        self.assertIn('--check-config', self.mock_run.call_args.args[0])

    def test_invalid_background_leaves_config_intact(self):
        fn = self.cli['_bg_write']
        prior = self.config.read_bytes()
        self.mock_run.return_value.returncode = 1
        with patch.dict(fn.__globals__, ROOT=self.root):
            self.assertEqual(fn('invalid').returncode, 1)
        self.assertEqual(prior, self.config.read_bytes())