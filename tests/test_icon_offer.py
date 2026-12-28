from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

with patch.object(sys, 'path', [str(Path(__file__).resolve().parents[1]/'lib/widgets'), *sys.path]):
    import icon_offer as offer


class IconOffer(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.pending = root/'.file-icons-pending'
        self.enterContext(patch.multiple(offer, ROOT=root, PENDING=self.pending))
        self.enterContext(patch.object(offer.os, 'geteuid', return_value=1000))
        self.enterContext(patch.object(sys, 'path', sys.path.copy()))
        self.enterContext(patch.dict(sys.modules, lang=Mock()))
        self.tty = self.enterContext(patch.object(sys.stdin, 'isatty', return_value=True))
        self.enterContext(patch.object(sys.stdout, 'isatty', return_value=True))
        self.activate = self.enterContext(patch.object(offer.file_icons, 'switch'))
        self.answer = self.enterContext(patch('builtins.input'))
        self.dialog = self.enterContext(patch.object(offer, 'dialog'))

    def test_only_explicit_yes_applies(self):
        for value in ('', 'n', 'no', 'anything'):
            self.answer.return_value = value
            offer.ask('setup')
            self.assertFalse(self.pending.exists())
        self.activate.assert_not_called()
        self.answer.return_value = ' YES '
        offer.ask('setup')
        offer.ask('terminal')
        self.activate.assert_called_once_with('on')
        self.assertFalse(self.pending.exists())

    def test_unattended_install_and_update(self):
        self.tty.return_value = False
        offer.ask('setup')
        self.answer.assert_not_called()
        self.assertTrue(self.pending.exists())
        self.dialog.return_value = None
        offer.ask('gui')
        self.assertTrue(self.pending.exists())
        self.dialog.return_value = False
        offer.ask('gui')
        self.assertFalse(self.pending.exists())
        self.activate.assert_not_called()
        offer.ask('defer')
        self.dialog.return_value = True
        offer.ask('gui')
        offer.ask('gui')
        self.activate.assert_called_once_with('on')
        self.assertFalse(self.pending.exists())

    def test_stale_prompt_cannot_apply(self):
        offer.ask('defer')
        self.dialog.side_effect = lambda *args: self.pending.write_text('updated')
        offer.ask('gui')
        self.activate.assert_not_called()
        self.assertEqual(self.pending.read_text(), 'updated')

    def test_root_does_not_prompt(self):
        with patch.object(offer.os, 'geteuid', return_value=0):
            offer.ask('setup')
        self.answer.assert_not_called()
        self.assertFalse(self.pending.exists())
