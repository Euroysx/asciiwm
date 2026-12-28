"""User theme round trips without touching the real desktop."""
import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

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
