#!/usr/bin/python3
"""Light mode for apps changes only what keeps them dark, and gives every byte back."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(REPO / 'lib'), str(REPO / 'lib/widgets')]
import apps  # noqa: E402
import awmlib as dl  # noqa: E402

FILES = {
    'gtk-3.0/gtk.css': '@define-color window_bg_color #000000;\n@define-color x rgba(225, 232, 242, 0.08);\n',
    'gtk-4.0/gtk.css': '@media (prefers-color-scheme: light) {\n    @define-color window_bg_color #0A0B0E;\n}\n',
    'gtk-3.0/settings.ini': '[Settings]\r\ngtk-theme-name=Some-Dark\r\ngtk-application-prefer-dark-theme = true\r\n',
    'kdeglobals': '[Colors:Window]\nBackgroundNormal=#000000\nForegroundNormal=242,247,255\n\n[Icons]\nTheme=A=B\n\n[WM]\nactiveFont=X,10,-1\nactiveBackground=11,13,16',
}


class LightAppsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.config = self.root / 'config'
        for name, text in FILES.items():
            path = self.config / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(text.encode())
        (self.root / 'data/themes/Some').mkdir(parents=True)
        self.on = True
        for patch in (mock.patch.dict(os.environ, XDG_CONFIG_HOME=str(self.config), XDG_DATA_HOME=str(self.root / 'data')),
                      mock.patch.object(dl, 'awm_state', lambda: self.root / 'state'), mock.patch.object(dl, 'light', lambda *_: self.on),
                      mock.patch.object(apps, 'desktop', lambda: None), mock.patch.object(apps.shutil, 'which', lambda _: None), mock.patch.object(apps, 'tell', lambda: None)):
            patch.start()
            self.addCleanup(patch.stop)

    def turn(self, on):
        self.on = on
        apps.switch(lambda: {True: 'light', False: None}.get(on, on))

    def text(self, name):
        return (self.config / name).read_bytes().decode()

    def test_there_and_back(self):
        self.turn(True)
        self.turn(True)
        for name in FILES:
            self.assertNotEqual(self.text(name), FILES[name])
        for name in apps.SHEETS:
            self.assertFalse(apps.is_dark(self.text(name)))
        self.assertIn('gtk-theme-name=Some\r\n', self.text('gtk-3.0/settings.ini'))
        self.assertIn('prefer-dark-theme = 0\r\n', self.text('gtk-3.0/settings.ini'))
        self.assertIn('Theme=A=B', self.text('kdeglobals'))
        self.assertIn('activeFont=X,10,-1', self.text('kdeglobals'))
        self.assertRegex(self.text('kdeglobals'), r'ForegroundNormal=\d+,\d+,\d+\n')
        self.turn(False)
        self.assertEqual({name: self.text(name) for name in FILES}, FILES)
        self.assertFalse(apps.notes().exists())

    def test_what_others_changed_meanwhile_stays(self):
        self.turn(True)
        (self.config / 'gtk-3.0/gtk.css').write_text('mine')
        path = self.config / 'kdeglobals'
        path.write_text(path.read_text().replace('Theme=A=B', 'Theme=New') + '\n\n[Late]\nkey=1\n')
        self.turn(False)
        self.assertEqual(self.text('gtk-3.0/gtk.css'), 'mine')
        self.assertEqual(self.text('kdeglobals'), FILES['kdeglobals'].replace('A=B', 'New') + '\n\n[Late]\nkey=1\n')

    def test_links_and_light_themes_are_left_alone(self):
        link = self.config / 'gtk-4.0/gtk.css'
        link.rename(self.root / 'real.css')
        link.symlink_to(self.root / 'real.css')
        light = '@define-color window_bg_color #fafafa;'
        (self.config / 'gtk-3.0/gtk.css').write_text(light)
        self.turn(True)
        self.assertTrue(link.is_symlink())
        self.assertEqual((self.root / 'real.css').read_text(), FILES['gtk-4.0/gtk.css'])
        self.assertEqual(self.text('gtk-3.0/gtk.css'), light)

    def test_a_stop_halfway_can_still_go_back(self):
        with mock.patch.object(apps, 'write', side_effect=OSError), self.assertRaises(OSError):
            self.turn(True)
        self.turn(False)
        self.assertEqual({name: self.text(name) for name in FILES}, FILES)

    def test_nothing_happens_without_light_mode(self):
        self.turn(False)
        self.assertEqual({name: self.text(name) for name in FILES}, FILES)

    def test_open_gtk4_apps_find_both_looks_in_dark_mode(self):
        name, dark = 'gtk-4.0/gtk.css', '@media (prefers-color-scheme: dark) {\n    @define-color window_bg_color #000000;\n}\n'
        (self.config / name).write_text(FILES[name] + dark)
        for mode in ('dark', 'dark', True, 'dark'):
            self.turn(mode)
            light = self.text(name).removesuffix(dark)
            self.assertNotEqual(light, self.text(name), mode)
            self.assertFalse(apps.is_dark(light))
        self.assertEqual(self.text('kdeglobals'), FILES['kdeglobals'])
        self.turn(False)
        self.assertEqual(self.text(name), FILES[name] + dark)
        self.assertFalse(apps.notes().exists())

    def test_cosmic_files_is_told_and_gets_its_choice_back(self):
        path = self.config / apps.COSMIC
        for before in (None, 'Dark'):
            if before:
                path.write_text(before)
            with mock.patch.object(apps.shutil, 'which', lambda _: '/usr/bin/cosmic-files'):
                self.turn(True)
                self.turn(True)
                self.assertEqual(path.read_text(), 'Light')
                self.turn('dark')
                self.assertEqual(path.read_text(), before or 'System')
                self.turn(True)
            self.turn(False)
            self.assertEqual(path.read_text(), before or 'System')

    def test_names_of_themes(self):
        for name in ('adw-gtk3', 'Materia-light-compact'):
            (self.root / 'data/themes' / name).mkdir()
        self.assertEqual(apps.partner('adw-gtk3-dark'), 'adw-gtk3')
        self.assertEqual(apps.partner('Adwaita-dark'), 'Adwaita')
        self.assertEqual(apps.partner('Only-Night-Dark'), 'Only-Night-Dark')
        self.assertEqual(apps.partner('Darkly'), 'Darkly')


if __name__ == '__main__':
    unittest.main()
