#!/usr/bin/python3
"""Unit tests for tuning animation speeds from the settings panel.

The panel rewrites two keys in the live `config.toml`; `render_config` has to
carry those values across a re-install, exactly as it already does the
background, or every `./install.sh` would silently undo the tuning.
"""
import importlib.util
import os
import pathlib
import sys
import tempfile
import unittest
import tomllib
from importlib.machinery import SourceFileLoader

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'lib'))
os.environ['XDG_STATE_HOME'] = tempfile.mkdtemp(prefix='drift-config-')

import driftlib as dl  # noqa: E402


def load_render():
    loader = SourceFileLoader('render_config', str(ROOT / 'lib' / 'render_config.py'))
    spec = importlib.util.spec_from_loader('render_config', loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


class SetConfigValue(unittest.TestCase):
    def test_only_the_named_table_changes_and_the_comment_survives(self):
        text = ('[navigation]\ncamera_speed = 0.42  # tuned by hand\n'
                '\n[effects]\nanimation_speed = 0.60\n')
        out = dl.set_config_value(text, 'navigation', 'camera_speed', 0.30)
        self.assertIn('camera_speed = 0.3  # tuned by hand', out)
        self.assertIn('animation_speed = 0.60', out)
        self.assertEqual(out.count('camera_speed'), 1)

    def test_everything_outside_the_key_line_is_preserved(self):
        text = ('# top comment\n[zoom]\nmin = 0.03\n\n[navigation]\n'
                'camera_speed = 0.42\n\n[effects]\nanimation_speed = 0.60\n')
        out = dl.set_config_value(text, 'effects', 'animation_speed', 0.4)
        self.assertEqual(out, text.replace('animation_speed = 0.60',
                                           'animation_speed = 0.4'))

    def test_a_missing_key_is_inserted_inside_its_table(self):
        text = '[navigation]\n# comment\ncamera_speed = 0.42\n\n[effects]\nanimation_speed = 0.6\n'
        out = dl.set_config_value(text, 'navigation', 'friction', 0.5)
        nav = out.split('[effects]')[0]
        self.assertIn('friction = 0.5', nav)
        self.assertTrue(nav.index('friction') > nav.index('camera_speed'))

    def test_a_missing_table_is_appended_and_still_parses(self):
        text = '[zoom]\nmin = 0.03\n'
        out = dl.set_config_value(text, 'effects', 'animation_speed', 0.55)
        self.assertIn('[effects]\nanimation_speed = 0.55', out)
        self.assertEqual(tomllib.loads(out)['effects']['animation_speed'], 0.55)

    def test_one_stays_a_float_not_an_integer(self):
        out = dl.set_config_value('[effects]\n', 'effects', 'animation_scale', 1.0)
        self.assertIn('animation_scale = 1.0', out)
        self.assertIsInstance(tomllib.loads(out)['effects']['animation_scale'], float)


class RenderCarryOver(unittest.TestCase):
    def setUp(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix='drift-render-'))
        self.template = ROOT / 'config' / 'driftwm.toml'
        self.src = self.root / 'driftwm.toml'
        self.src.write_text(self.template.read_text())

    def tuned_install(self):
        # A live config is the template after path rendering, then tuned.
        text = self.template.read_text().replace('__DRIFT_ROOT__', str(self.root))
        text = text.replace('camera_speed = 0.42', 'camera_speed = 0.25')
        text = text.replace('animation_speed = 0.60', 'animation_speed = 0.35')
        text = text.replace('[background]', '[effects]\nblur_radius = 7\n\n[background]')
        (self.root / 'config.toml').write_text(text)

    def test_tuned_speeds_survive_a_reinstall(self):
        self.tuned_install()
        out = load_render().render(self.src, self.root)
        self.assertIn('camera_speed = 0.25', out)
        self.assertIn('animation_speed = 0.35', out)
        self.assertNotIn('__DRIFT_ROOT__', out)

    def test_reset_restores_the_shipped_speeds(self):
        self.tuned_install()
        out = load_render().render(self.src, self.root, keep=False)
        self.assertIn('camera_speed = 0.42', out)
        self.assertIn('animation_speed = 0.60', out)
        self.assertNotIn('blur_radius = 7', out)

    def test_a_fresh_install_needs_no_current_config(self):
        out = load_render().render(self.src, self.root)
        self.assertIn('camera_speed = 0.42', out)
        self.assertIn('animation_speed = 0.60', out)


if __name__ == '__main__':
    sys.exit(unittest.main(verbosity=2))
