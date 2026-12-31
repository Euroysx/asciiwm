#!/usr/bin/python3
"""Unit tests for tuning animation speeds from the settings panel.

The panel rewrites two keys in the live `config.toml`; `render_config` has to
carry those values across a re-install, exactly as it already does the
background, or every `./install.sh` would silently undo the tuning.
"""
import importlib.util
import os
import pathlib
import re
import sys
import tempfile
import unittest
import tomllib
from importlib.machinery import SourceFileLoader

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'lib'))
os.environ['XDG_STATE_HOME'] = tempfile.mkdtemp(prefix='awm-config-')

import awmlib as dl  # noqa: E402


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


    def test_the_top_of_the_file_is_editable_without_touching_tables(self):
        text = 'focus_follows_mouse = true  # hover\n\n[zoom]\nstep = 1.3\n'
        out = dl.set_config_value(text, '', 'focus_follows_mouse', False)
        self.assertEqual(out, text.replace('= true', '= false'))
        added = tomllib.loads(dl.set_config_value('a = 1\n\n[zoom]\nstep = 1.3\n', '', 'b', True))
        self.assertEqual(added, {'a': 1, 'b': True, 'zoom': {'step': 1.3}})


class RenderCarryOver(unittest.TestCase):
    def setUp(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix='awm-render-'))
        self.template = ROOT / 'config' / 'asciiwm.toml'
        self.src = self.root / 'asciiwm.toml'
        self.src.write_text(self.template.read_text())

    def tuned_install(self):
        text = self.template.read_text().replace('__AWM_ROOT__', str(self.root))
        text = text.replace('camera_speed = 0.42', 'camera_speed = 0.25')
        text = text.replace('animation_speed = 0.60', 'animation_speed = 0.35')
        text = text.replace('[background]', '[effects]\nblur_radius = 7\n\n[background]')
        (self.root / 'config.toml').write_text(text)

    def test_tuned_speeds_survive_a_reinstall(self):
        self.tuned_install()
        out = load_render().render(self.src, self.root)
        self.assertIn('camera_speed = 0.25', out)
        self.assertIn('animation_speed = 0.35', out)
        self.assertNotIn('__AWM_ROOT__', out)

    def test_panel_switches_and_zoom_step_survive_a_reinstall(self):
        text = self.template.read_text().replace('__AWM_ROOT__', str(self.root))
        for table, key, value in (('zoom', 'step', 1.55), ('', 'focus_follows_mouse', False),
                                  ('navigation.edge_pan', 'cursor_pan', True)):
            text = dl.set_config_value(text, table, key, value)
        (self.root / 'config.toml').write_text(text)
        kept = tomllib.loads(load_render().render(self.src, self.root))
        self.assertEqual((kept['zoom']['step'], kept['focus_follows_mouse'],
                          kept['navigation']['edge_pan']['cursor_pan']), (1.55, False, True))
        fresh = tomllib.loads(load_render().render(self.src, self.root, keep=False))
        self.assertEqual((fresh['zoom']['step'], fresh['focus_follows_mouse']), (1.3, True))

    def test_see_through_apps_survive_a_reinstall(self):
        want = {'opacity': 0.75, 'opacity_focused': 0.75, 'blur': True}
        text = self.template.read_text().replace('__AWM_ROOT__', str(self.root))
        for key, value in want.items():
            text = dl.set_config_value(text, 'decorations', key, value)
        (self.root / 'config.toml').write_text(text)
        kept = tomllib.loads(load_render().render(self.src, self.root))['decorations']
        self.assertEqual({k: kept[k] for k in want}, want)

    def test_a_hash_inside_quotes_is_not_a_comment(self):
        out = dl.set_config_value('[decorations]\nbg_color = "#202638"  # title # bar\n', 'decorations', 'bg_color', '#000000')
        self.assertEqual(out, '[decorations]\nbg_color = "#000000"  # title # bar\n')

    def test_the_title_bar_colour_survives_a_reinstall(self):
        text = self.template.read_text().replace('__AWM_ROOT__', str(self.root))
        (self.root / 'config.toml').write_text(dl.set_config_value(text, 'decorations', 'bg_color', '#000000'))
        kept = tomllib.loads(load_render().render(self.src, self.root))
        self.assertEqual(kept['decorations']['bg_color'], '#000000')

    def test_characters_in_apps_survive_a_reinstall(self):
        text = self.template.read_text().replace('__AWM_ROOT__', str(self.root))
        for key, value in (('app_background', 'plain'), ('app_background_strength', 0.6)):
            text = dl.set_config_value(text, 'decorations', key, value)
        (self.root / 'config.toml').write_text(text)
        kept = tomllib.loads(load_render().render(self.src, self.root))
        self.assertEqual((kept['decorations']['app_background'], kept['decorations']['app_background_strength']),
                         ('plain', 0.6))

    def test_an_older_compositor_gets_a_config_it_can_read(self):
        binary = self.root / 'asciiwm'
        for answer, young in ((1, None), (0, 'ascii')):
            binary.write_text(f'#!/bin/sh\nexit {answer}\n')
            binary.chmod(0o755)
            out = load_render().render(self.src, self.root)
            data = tomllib.loads(out)
            self.assertEqual(data['decorations'].get('app_background'), young)
            self.assertEqual('\n#next app_background = "ascii"' in out, young is None)
            own = [r for r in data['window_rules'] if r['app_id'] == 'awm-*']
            self.assertEqual([r.get('app_background') for r in own], ['plain' if young else None])

    def test_a_warning_about_the_canvas_key_defers_only_that_binding(self):
        binary = self.root / 'asciiwm'
        binary.write_text('#!/bin/sh\nif grep -q toggle-canvas-fullscreen "$2"; then echo "Config OK, 1 warning(s)"; fi\n')
        binary.chmod(0o755)
        out = load_render().render(self.src, self.root)
        bindings = tomllib.loads(out)['keybindings'].values()
        self.assertNotIn('toggle-canvas-fullscreen', bindings)
        self.assertIn('toggle-fullscreen', bindings)
        self.assertIn('toggle-canvas-fullscreen', tomllib.loads(out.replace('#next ', ''))['keybindings'].values())

    def test_a_setting_waits_only_for_the_compositor_that_lacks_it(self):
        binary = self.root / 'asciiwm'
        binary.write_text('#!/bin/sh\n! grep -q title_bar_glow "$2"\n')
        binary.chmod(0o755)
        out = load_render().render(self.src, self.root)
        self.assertEqual(tomllib.loads(out)['decorations']['app_background'], 'ascii')
        self.assertIn('\n#next title_bar_glow = ', out)

    def test_title_bars_take_the_colour_of_the_scene_unless_they_keep_still(self):
        text = '[decorations]\ntitle_bar_glow = "#86e0d1"\n\n[background]\npath = "/x/spider.jpg"\n'
        glow = lambda t: tomllib.loads(dl.tint_titles(t))['decorations'].get('title_bar_glow')  # noqa: E731
        self.assertEqual(glow(text), dl.BACKDROPS['spider'][1])
        self.assertEqual(glow(text.replace('spider', 'my own')), dl.STILL_ACCENT)
        self.assertEqual(glow(text.replace('#86e0d1', 'none')), 'none')
        self.assertIsNone(glow(text.replace('title_bar_glow', '#next title_bar_glow')))

    def test_mouse_scenes_have_matching_layers_and_readable_accents(self):
        for name in ('unseam', 'address', 'orchard', 'lowtide', 'loosethread'):
            layer, colour = dl.BACKDROPS[name]
            self.assertEqual(layer, 'awm-' + name)
            self.assertEqual(dl.scene_accent(f'[background]\npath = "{name}.jpg"'), colour)
            self.assertLess(dl.brightness(dl.paler(colour)), .155)

    def test_every_shipped_background_has_a_tile(self):
        shipped = {p.stem for p in (ROOT / 'config' / 'backgrounds').glob('*.jpg')}
        self.assertEqual(shipped, set(dl.BACKDROPS))

    def test_every_scene_is_in_exactly_one_group(self):
        grouped = [n for _, names in dl.SCENE_GROUPS.values() for n in names]
        self.assertEqual(sorted(grouped), sorted(dl.BACKDROPS))

    def test_scenes_have_one_order_everywhere(self):
        for _, names in dl.SCENE_GROUPS.values():
            self.assertEqual(list(names), [n for n in dl.BACKDROPS if n in names])
        source = (ROOT / 'lib/eye/scenes.h').read_text()
        names = source.split('names[] = {')[1].split('}')[0]
        self.assertEqual(re.findall(r'"(\w+)"', names), list(dl.BACKDROPS))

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

    def test_a_fresh_install_passes_its_own_check(self):
        first = load_render().render(self.src, self.root)
        (self.root / 'config.toml').write_text(first)
        self.assertEqual(load_render().render(self.src, self.root), first)


if __name__ == '__main__':
    sys.exit(unittest.main(verbosity=2))
