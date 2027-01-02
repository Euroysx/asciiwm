import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import Mock, patch

with patch.object(sys, 'path', [str(Path(__file__).resolve().parents[1]/'lib/widgets'), *sys.path]):
    import config_offer as offer


class ConfigOffer(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.object(offer, 'ROOT', self.root))
        self.enterContext(patch.object(os, 'geteuid', return_value=1000))
        self.path = self.root/'config.toml'
        self.fresh = self.root/'new.toml'
        self.pending = self.root/'.config-pending'
        self.backup = self.root/'config.toml.previous'
        self.fresh.write_bytes(b'focus_follows_mouse = true\n')
        self.personal = b'focus_follows_mouse = false\r\n\r\n[custom]\r\nname = "test"\r\n'
        (self.root/'package.id').write_text('release')

    def deploy(self, build='release'):
        offer.deploy(self.root, self.fresh, build, False)

    def test_new_and_unmodified_configs_follow_the_release(self):
        self.deploy()
        self.assertFalse(self.pending.exists())
        before = self.path.read_bytes()
        self.fresh.write_bytes(b'focus_follows_mouse = false\n')
        self.deploy()
        self.assertEqual(self.path.read_bytes(), self.fresh.read_bytes())
        self.assertEqual(self.backup.read_bytes(), before)
        self.assertFalse(self.pending.exists())

    def test_legacy_or_custom_file_stays_byte_exact_until_explicit_reset(self):
        self.path.write_bytes(self.personal)
        self.deploy()
        self.assertTrue(self.pending.exists())
        self.assertFalse(offer.run('defer'))
        with patch.object(offer, 'dialog', return_value=False) as ask:
            self.assertFalse(offer.run('gui'))
            self.assertFalse(offer.run('gui'))
            ask.assert_called_once()
        self.assertFalse(self.pending.exists())
        self.assertEqual(self.path.read_bytes(), self.personal)
        self.assertFalse(self.backup.exists())
        self.deploy()
        with patch.object(offer, 'dialog', return_value=True), patch.object(subprocess, 'run') as check:
            self.assertTrue(offer.run('gui'))
            self.assertIn('--check-config', check.call_args.args[0])
        self.assertEqual(self.path.read_bytes(), b'focus_follows_mouse = false\n')
        self.assertEqual(self.backup.read_bytes(), self.personal)
        self.assertFalse(self.pending.exists())

    def test_terminal_requires_explicit_no(self):
        with patch.object(sys.stdin, 'isatty', return_value=True), patch.object(sys.stdout, 'isatty', return_value=True):
            for reply in ('', 'yes', 'typo', 'no'):
                with patch('builtins.input', return_value=reply):
                    self.assertEqual(offer.choose('terminal'), reply == 'no')
            with patch('builtins.input', side_effect=EOFError):
                self.assertIsNone(offer.choose('setup'))

    def test_only_the_reviewed_release_and_config_may_use_a_saved_decision(self):
        for reset, build, edit in [(True, 'release', False), (False, 'release', False),
                                   (True, 'newer', False), (True, 'release', True)]:
            self.path.write_bytes(self.personal)
            with patch.object(offer, 'choose', return_value=reset), patch.object(offer, 'restart') as restart:
                offer.run('update', self.root, 'release')
                restart.assert_called_once()
            self.assertEqual(self.path.read_bytes(), self.personal)
            if edit:
                self.path.write_bytes(self.personal + b'\n')
            before = self.path.read_bytes()
            self.deploy(build)
            stale = edit or build != 'release'
            expected = self.fresh.read_bytes() if reset and not stale else before
            self.assertEqual(self.path.read_bytes(), expected)
            self.assertEqual(self.pending.exists(), stale)

    def test_edits_during_a_prompt_and_failed_validation_are_safe(self):
        self.path.write_bytes(self.personal)
        self.deploy()
        with patch.object(offer, 'choose', side_effect=lambda mode: self.path.write_bytes(b'changed')):
            self.assertFalse(offer.run('gui'))
        with patch.object(offer, 'choose', return_value=True), patch.object(
                subprocess, 'run', side_effect=subprocess.CalledProcessError(1, 'check')):
            with self.assertRaises(subprocess.CalledProcessError):
                offer.run('gui')
        self.assertEqual(self.path.read_bytes(), b'changed')
        self.assertTrue(self.pending.exists())

    def test_new_defaults_keep_what_was_chosen_in_settings(self):
        picture = self.root/'whale.jpg'
        picture.touch()
        base = '[navigation]\ncamera_speed = 0.42\n\n[zoom]\nstep = 1.3\n\n[cursor]\ntheme = "arrow"\n\n[background]\npath = "torii.jpg"\n\n' \
               '[keybindings]\n"mod+q" = "close-window"\n'
        mine = base.replace('0.42', '0.35').replace('torii.jpg', str(picture)).replace('"arrow"', '"key"').replace('mod+q', 'mod+k') + \
            '"alt+shift" = "switch-layout next"\n\n[input.keyboard]\nlayout = "us,fr"\n\n[session]\nrestore_windows = false\n'
        new = base.replace('1.3', '1.5').replace('"arrow"', '"cross"')
        for how in ('asked before', 'asked after', 'no picture'):
            (self.root/'.package-defaults').write_text(base)
            self.path.write_text(mine)
            self.fresh.write_text(new)
            if how == 'no picture':
                picture.unlink()
            with patch.object(subprocess, 'run'):
                if how == 'asked after':
                    self.deploy()
                    self.assertEqual((self.root/'.config-base').read_text(), base)
                    with patch.object(offer, 'choose', return_value=True):
                        self.assertTrue(offer.run('gui'))
                else:
                    (self.root/'.config-decision').write_text('release ' + offer.digest(mine.encode()) + ' reset')
                    self.deploy()
            got = tomllib.loads(self.path.read_text())
            self.assertEqual(got['background']['path'], 'torii.jpg' if how == 'no picture' else str(picture), how)
            self.assertEqual((got['navigation']['camera_speed'], got['zoom']['step'], got['cursor']['theme']), (.35, 1.5, 'key'), how)
            self.assertEqual(got['keybindings'], {'mod+q': 'close-window', 'alt+shift': 'switch-layout next'}, how)
            self.assertEqual((got['input']['keyboard']['layout'], got['session']['restore_windows']), ('us,fr', False), how)
            self.assertEqual(self.backup.read_text(), mine)
            self.assertFalse((self.root/'.config-base').exists() or self.pending.exists(), how)

    def test_choices_asciiwm_refuses_leave_the_new_defaults(self):
        with patch.object(subprocess, 'run', side_effect=subprocess.CalledProcessError(1, 'check')), patch.object(sys, 'stderr', io.StringIO()):
            self.assertEqual(offer.carried(self.root, self.personal, self.fresh.read_bytes()), self.fresh.read_bytes())

    def test_only_explicit_confirmation_quits_the_canvas(self):
        for session in (True, False):
            desktop = Mock()
            desktop.is_session.return_value = session
            with patch.object(sys, 'path', sys.path.copy()), patch.dict(sys.modules, awmlib=desktop), \
                    patch.object(offer, 'dialog', side_effect=[None, False, True]) as ask:
                offer.restart()
                offer.restart()
                desktop.canvas_msg.assert_not_called()
                offer.restart()
                self.assertEqual(ask.call_args.args[-1], 'Log out' if session else 'Close AsciiWm')
                desktop.canvas_msg.assert_called_once_with('action', 'quit')
