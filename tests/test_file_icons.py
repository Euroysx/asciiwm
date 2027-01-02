"""User theme round trips without touching the real desktop."""
import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'lib/widgets'))
spec = importlib.util.spec_from_file_location('file_icons', Path(__file__).resolve().parents[1]/'lib/widgets/file_icons.py')
icons = importlib.util.module_from_spec(spec)
spec.loader.exec_module(icons)


class FileIcons(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.enterContext(patch.object(sys, 'path', [str(Path(icons.__file__).parent), *sys.path]))
        self.root = Path(tmp.name)
        self.config = self.root/'config'
        self.config.mkdir()
        self.kde = self.config/'kdeglobals'
        self.enterContext(patch.multiple(icons, CONFIG=self.config, DATA=self.root, STATE=self.root/'state',
                                         SAVE=self.root/'state/save.json', THEME=self.root/'icons'/icons.NAME))
        self.enterContext(patch.dict(os.environ, XDG_DATA_DIRS=str(self.root), XDG_CURRENT_DESKTOP='',
                                     DBUS_SESSION_BUS_ADDRESS=''))
        self.enterContext(patch.object(icons, 'desktops', return_value=[]))

    def test_preserve_existing_config(self):
        for old in ('', '# comment', '[Other]\nTheme=Blue', '[Icons]', '[Icons]\nTheme = Original',
                    '[Icons]\r\nTheme=Original\r\n[Other]\r\nTheme=Green\r\n'):
            with self.subTest(old=old):
                self.kde.write_bytes(old.encode())
                before = icons.setting('kdeglobals')
                icons.setting('kdeglobals', None)
                self.assertIn('Theme='+icons.NAME, self.kde.read_text())
                icons.setting('kdeglobals', before)
                self.assertEqual(self.kde.read_bytes(), old.encode())

    def test_keep_later_edits(self):
        for new in (icons.NAME, 'Other'):
            self.kde.write_text('[Icons]\nTheme=Old')
            before = icons.setting('kdeglobals')
            icons.setting('kdeglobals', None)
            self.kde.write_text('[Icons]\nTheme='+new+'\nSize=64\n')
            icons.setting('kdeglobals', before)
            expected = 'Old' if new == icons.NAME else new
            self.assertEqual(self.kde.read_text(), '[Icons]\nTheme='+expected+'\nSize=64\n')

    def test_no_clobber(self):
        self.kde.symlink_to(self.root/'other')
        with self.assertRaises(ValueError):
            icons.setting('kdeglobals', None)
        icons.THEME.mkdir(parents=True)
        with self.assertRaises(ValueError):
            icons.install([])

    def test_local_mime_catalog(self):
        mime = self.root/'mime'
        mime.mkdir()
        (mime/'types').write_text('image/test\n../../escape\napplication/test\n')
        (mime/'aliases').write_text('application/example application/pdf\n')
        names = icons.names()
        self.assertEqual(names['inode-directory'], 'folder')
        self.assertEqual(names['application-example'], 'application-pdf')
        self.assertEqual(names['application-test'], 'unknown')
        self.assertEqual(names['text-x-mql5'], 'text-x-mql5')
        self.assertEqual(names['image-test'], 'image-x-generic')
        self.assertTrue(all('/' not in k for k in names))

    @unittest.skipUnless(importlib.util.find_spec('cairo') and importlib.util.find_spec('gi'), 'needs Cairo and Gio')
    def test_switch_and_restore(self):
        self.kde.write_text('[Icons]\nTheme=Old\n')
        with patch.object(icons, 'SIZES', (16, 64)):
            self.assertTrue(icons.switch('on'))
            self.assertTrue(icons.switch('on'))
            self.assertIn('Inherits=Old,', (icons.THEME/'index.theme').read_text())
            for size in icons.SIZES:
                folder = icons.THEME/f'{size}x{size}'
                for name in icons.names():
                    self.assertTrue((folder/(name+'.png')).read_bytes().startswith(b'\x89PNG'))
            self.assertFalse(icons.switch('toggle'))
            self.assertFalse(icons.switch('off'))
            self.assertFalse((self.config/'gtk-3.0/settings.ini').exists())
            self.assertEqual(self.kde.read_text(), '[Icons]\nTheme=Old\n')

    @unittest.skipUnless(importlib.util.find_spec('cairo') and importlib.util.find_spec('gi'), 'needs Cairo and Gio')
    def test_light_and_dark_and_an_older_set(self):
        self.kde.write_text('[Colors:Window]\nBackgroundNormal=#f5f7fa\n\n[Icons]\nTheme=Old\n')
        with patch.object(icons, 'SIZES', (16, 64)), patch.object(icons, 'bright', icons.paper):
            icons.follow(True)
            self.assertFalse(icons.THEME.exists())
            icons.switch('on')
            self.assertIn('Theme='+icons.LIGHT, self.kde.read_text())
            (icons.THEME/'.awm-generated').write_text('')
            icons.follow(False)
            self.assertIn('Theme='+icons.NAME+'\n', self.kde.read_text())
            self.assertTrue(icons.current())
            icons.follow(True)
            icons.switch('off')
            self.assertIn('Theme=Old\n', self.kde.read_text())

    def test_the_ground_decides(self):
        for value, light in (('#000000', False), ('245,247,250', True), ('12,13,16', False), ('broken', False)):
            self.kde.write_text(f'[Colors:View]\nBackgroundNormal=#ffffff\n\n[Colors:Window]\nA=1\nBackgroundNormal={value}\n')
            self.assertEqual(icons.paper(), light, value)

    def test_types_of_others_are_kept(self):
        (self.root/'mime').mkdir()
        (self.root/'mime/globs2').write_text('50:text/x-other:*.mq5\n50:text/plain:*.ini\n')
        with patch.object(icons.sp, 'run'), patch.object(icons.shutil, 'which', return_value='/bin/true'):
            icons.teach(True)
            text = (self.root/'mime/packages/awm-files.xml').read_text()
            self.assertNotIn('"*.mq5"', text)
            self.assertIn('"*.ini"', text)
            self.assertIn('"*.ex5"', text)
            icons.teach(False)
        self.assertFalse((self.root/'mime/packages/awm-files.xml').exists())

    def test_every_picture_is_readable(self):
        import file_art
        seen = {}
        for name, (colour, word, rows, aliases) in file_art.ART.items():
            self.assertTrue(rows and all(32 <= ord(c) < 127 for c in word+''.join(rows)), name)
            for alias in aliases.split():
                self.assertNotIn(alias, file_art.ART, name)
                self.assertNotIn(alias, seen, (name, seen.get(alias)))
                seen[alias] = name
            for light in (False, True):
                ground, line, ink, words = file_art.inks(colour, light)
                self.assertGreater(min(file_art.contrast(line, ground), file_art.contrast(ink, ground), file_art.contrast(words, line)), 4.5, name)
