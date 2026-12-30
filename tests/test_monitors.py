import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'lib'))
import awmlib as dl


class Monitors(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        env = patch.dict(os.environ, AWM_ROOT=temp.name)
        env.start()
        self.addCleanup(env.stop)
        self.config = self.root / 'config.toml'
        self.config.write_text(f'[background]\ntype = "wallpaper"\npath = "{self.root}/backgrounds/eye.jpg"\n')
        self.state = {'zoom': 1, 'camera': [0, 0], 'layers': ['asciiwm-bar'], 'outputs': [
            {'name': 'eDP-1', 'active': True, 'size': [1920, 1080], 'zoom': 1, 'camera': [0, 0]},
            {'name': 'DP-2', 'active': False, 'size': [1280, 720], 'zoom': .5, 'camera': [-100, 40]}]}

    def test_rotation_preferences(self):
        self.assertEqual(dl.rotation_settings(), (False, 5))
        for data in ([], {'enabled': 'yes'}, {'enabled': True, 'minutes': True},
                     {'enabled': True, 'minutes': 0}, {'minutes': -1}):
            dl.write_json(self.root / 'background-rotation', data)
            self.assertEqual(dl.rotation_settings(), (False, 5))
        dl.set_rotation(True)
        dl.set_rotation(step=-1)
        dl.set_rotation(step=-1)
        self.assertEqual(dl.rotation_settings(), (True, 1))
        dl.set_rotation(False)
        self.assertEqual(dl.rotation_settings(), (False, 1))
        dl.set_rotation(step=100)
        self.assertEqual(dl.rotation_settings(), (False, 60))

    def test_rotation_targets(self):
        folder = self.root / 'backgrounds'
        folder.mkdir(exist_ok=True)
        for name in ('eye', 'ink', 'matrix'):
            (folder / f'{name}.jpg').touch()
        cycle = dl.BackgroundRotation()
        scenes = {None: 'eye', 'DP-2': 'matrix', 'DP-3': 'custom'}
        self.assertEqual(cycle.due(scenes, 0), {})
        dl.set_rotation(True, step=-1)
        self.assertEqual(cycle.due(scenes, 10), {})
        self.assertEqual(cycle.due(scenes, 69), {})
        self.assertEqual(cycle.due(scenes, 70), {None: 'ink', 'DP-2': 'eye'})
        self.assertEqual(cycle.due(scenes, 71), {})
        scenes[None] = 'ink'
        self.assertEqual(cycle.due(scenes, 85), {})
        self.assertEqual(cycle.due(scenes, 130), {'DP-2': 'eye'})
        del scenes['DP-2']
        self.assertEqual(cycle.due(scenes, 145), {None: 'matrix'})
        self.assertEqual(cycle.due({}, 180), {})
        self.assertEqual(cycle.due(scenes, 260), {})
        dl.set_rotation(step=1)
        self.assertEqual(cycle.due(scenes, 320), {})
        self.assertEqual(cycle.due(scenes, 619), {})
        self.assertEqual(cycle.due(scenes, 620), {None: 'matrix'})
        dl.set_rotation(False)
        self.assertEqual(cycle.due(scenes, 930), {})
        dl.set_rotation(True)
        self.assertEqual(cycle.due(scenes, 931), {})

    def test_selection(self):
        view = dl.monitor_view(self.state, 'DP-2')
        self.assertEqual(dl.viewport(view), (1280, 720))
        self.assertEqual(dl.camera(view), (-100, 40))
        self.assertEqual(dl.zoom(view), .5)
        self.assertEqual(dl.viewport(self.state), (1920, 1080))
        dl.monitor_set('DP-2', 'side', 'right')
        self.assertGreater(dl.bar_room(view)[2], 0)
        self.assertEqual(dl.bar_room(self.state)[2], 0)

    def test_persistence(self):
        dl.monitor_set('eDP-1', 'scene', 'skull')
        dl.monitor_set('DP-2', 'scene', 'matrix')
        dl.monitor_set('DP-2', 'motion', 'still')
        dl.monitor_set('eDP-1', 'reset')
        self.assertEqual(dl.monitor_profiles(), {'DP-2': {'scene': 'matrix', 'motion': 'still'}})
        self.assertEqual(dl.shared_scene(), 'eye')
        self.config.write_text('[background]\ntype = "wallpaper"\npath = "/custom/eye.jpg"\n')
        self.assertIsNone(dl.shared_scene())
        self.assertEqual(dl.monitor_profiles()['DP-2']['scene'], 'matrix')

    def test_invalid_profiles(self):
        for key, value in [('scene', '../bad'), ('motion', 'fast'), ('side', 'middle')]:
            with self.assertRaises(ValueError):
                dl.monitor_set('DP-2', key, value)
        with self.assertRaises(ValueError):
            dl.monitor_set('../escape', 'side', 'top')
        path = self.root / 'monitors.json'
        path.write_text('broken')
        self.assertEqual(dl.monitor_profiles(), {})
        dl.write_json(path, {'DP-2': {'scene': [], 'side': 'bottom'}, 'eDP-1': None})
        self.assertEqual(dl.monitor_profiles(), {'DP-2': {'side': 'bottom'}})

    def test_animation_switch(self):
        bg = runpy.run_path(str(REPO / 'bin/awm'))['change_background']
        dl.monitor_set('DP-2', 'scene', 'matrix')
        dl.monitor_set('DP-2', 'motion', 'slow')
        dl.monitor_set('DP-3', 'motion', 'still')
        before = dl.monitor_profiles()
        config = self.config.read_bytes()
        self.assertTrue(dl.background_animation())
        with patch.dict(bg.__globals__, state=lambda: self.state, _dl=lambda: dl):
            for mode, speeds in [('off', ['still', 'still', 'still']), ('on', ['slow', 'still', 'live'])]:
                self.assertEqual(bg(['awm', 'bg', 'motion', mode]), 0)
                self.assertEqual(dl.background_animation(), mode == 'on')
                with patch('builtins.print') as output:
                    self.assertEqual(bg(['awm', 'bg', 'outputs']), 0)
                self.assertEqual([call.args[3] for call in output.call_args_list], speeds)
                self.assertEqual(dl.monitor_profiles(), before)
                self.assertEqual(self.config.read_bytes(), config)
        (self.root / 'background-motion').write_text('broken')
        self.assertTrue(dl.background_animation())

    def test_commands(self):
        bg = runpy.run_path(str(REPO / 'bin/awm'))['change_background']
        before = self.config.read_bytes()
        with patch.dict(bg.__globals__, state=lambda: self.state, socket=lambda: None, _dl=lambda: dl):
            self.assertEqual(bg(['awm', 'bg', '--output', 'DP-2', 'set', 'matrix']), 0)
            self.assertEqual(bg(['awm', 'bg', 'cycle']), 0)
            self.assertEqual(dl.monitor_profiles()['DP-2']['scene'], 'matrix')
            self.assertEqual(dl.monitor_profiles()['eDP-1']['scene'], 'skull')
            self.assertEqual(bg(['awm', 'bg', '--output', 'DP-2', 'reset']), 0)
            self.assertNotIn('DP-2', dl.monitor_profiles())
        self.assertEqual(before, self.config.read_bytes())
