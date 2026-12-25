"""AsciiWm as the window manager: the shortcuts, the login entry and the question setup.sh asks."""
import os
import pty
import re
import subprocess as sp
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

REPO = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(REPO/'lib'), str(REPO/'lib/widgets')]
import awmlib as dl  # noqa: E402

try:
    import keysheet
except (ImportError, ValueError):
    keysheet = None


def live(mod):
    """What `asciiwm msg bindings` prints for the shipped config, with `mod` as the key."""
    config = tomllib.loads((REPO/'config/asciiwm.toml').read_text())
    real = lambda key: key.replace('mod+', mod + '+')  # noqa: E731
    lines = [f'mod {mod}', 'keys', *(f'  {real(k)} = {a}' for k, a in config['keybindings'].items()),
             'mouse', *(f'  {real(k)} = {a}' for k, a in config['mouse']['anywhere'].items()),
             f'  {mod}+left [on-window] = move-window']
    return '\n'.join(lines)


class Shortcuts(unittest.TestCase):
    def test_no_shortcut_is_tied_to_alt(self):
        config = tomllib.loads((REPO/'config/asciiwm.toml').read_text())
        self.assertNotIn('mod_key', config)  # the compositor picks it: Alt in a window, Super otherwise
        keys = [*config['keybindings'], *config['mouse']['anywhere']]
        self.assertEqual([k for k in keys if 'alt' in k], [])
        self.assertGreater(sum(k.startswith('mod+') for k in keys), 50)

    def test_texts_name_the_key_that_works(self):
        with patch.object(dl, '_mod_cache', None), \
                patch.object(dl, 'canvas_json', return_value={'Ok': {'Bindings': {'mod_key': 'super'}}}):
            self.assertEqual(dl.keys('Alt + 1…4, Alt+`, Alternative'), 'Super + 1…4, Super+`, Alternative')
        with patch.object(dl, '_mod_cache', None), patch.object(dl, 'canvas_json', return_value=None), \
                patch.object(dl, 'root', return_value=Path('/nonexistent')):
            self.assertEqual(dl.keys('Alt + D'), 'Alt + D')

    def test_a_session_is_told_from_a_window(self):
        for backend, want in (('udev', True), ('winit', False)):
            with sp.Popen([sys.executable, '-c', 'print(flush=True); input()', '--backend', backend, '--config', 'x'],
                          stdin=sp.PIPE, stdout=sp.PIPE) as p:
                p.stdout.readline()  # it runs, so its command line is there
                self.assertEqual(dl.is_session(p.pid), want)
                p.communicate(b'\n')
        with patch.object(dl, 'ipc_socket', return_value=None):
            self.assertFalse(dl.is_session())

    @unittest.skipUnless(keysheet, 'needs GTK')
    def test_the_key_sheet_shows_super_as_the_window_manager(self):
        for mod, session in (('super', True), ('alt', False)):
            with patch.object(keysheet, 'is_session', return_value=session), patch.object(keysheet, 'has_touch', return_value=False):
                rows = keysheet.build(keysheet.parse(live(mod)))
            name, other = ('Super', 'Alt') if session else ('Alt', 'Super')
            shown = [key for group in rows.values() for key, _ in group]
            self.assertIn(f'{name} + Enter', shown)
            self.assertIn(f'{name} + `', shown)
            self.assertIn(f'{name} + wheel', shown)
            self.assertIn(f'{name} + drag', shown)
            self.assertEqual([key for key in shown if other in key], [])
            self.assertEqual(bool(rows['system']), session)
            if session:
                self.assertIn(('Super + L', 'Lock the screen'), rows['system'])
                self.assertIn(('Volume up', 'Louder'), rows['system'])
                self.assertIn(('Volume down', 'Quieter'), rows['system'])
                self.assertFalse([text for _, text in rows['system'] if '/' in text or '@' in text])


class Cards(unittest.TestCase):
    def test_a_card_never_opens_under_the_bar(self):
        window = {'app_id': 'foot', 'position': [0, 0], 'size': [1000, 520]}
        state = {'camera': [0, 0], 'zoom': 1.0, 'outputs': [{'size': [1440, 900], 'active': True}], 'windows': [window]}
        for name in ('power', 'quick', 'calendar'):
            for side in dl.BAR_SIDES:
                for layers in (['asciiwm-bar'], []):
                    with patch.object(dl, 'bar_side', return_value=side):
                        x, y = dl.widget_target(name, dict(state, layers=layers))
                        left, top, right, bottom = dl.bar_room({'layers': layers})
                    w, h = dl.WIDGET_SIZES[name]
                    self.assertGreaterEqual(x - w / 2, left - 720, (name, side))
                    self.assertLessEqual(x + w / 2, 720 - right, (name, side))
                    self.assertLessEqual(y + h / 2, 450 - top, (name, side))
                    self.assertGreaterEqual(y - h / 2, bottom - 450, (name, side))


class Login(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.sessions = self.tmp/'sessions'
        self.sessions.mkdir()
        self.env = dict(os.environ, AWM_SESSIONS_DIR=str(self.sessions), XDG_CONFIG_HOME=str(self.tmp/'config'))

    def login(self, what, root='/home/you/awm'):
        return sp.run([REPO/'lib/login.sh', what, root], env=self.env, capture_output=True, text=True)

    def test_add_twice_then_remove(self):
        self.assertEqual(self.login('status').returncode, 1)
        for _ in range(2):
            self.assertEqual(self.login('add').returncode, 0)
        entry = self.sessions/'asciiwm.desktop'
        self.assertEqual([f.name for f in self.sessions.iterdir()], [entry.name])
        self.assertIn('Exec=/home/you/awm/session\n', entry.read_text())
        self.assertIn('DesktopNames=asciiwm\n', entry.read_text())
        self.assertEqual(self.login('status').stdout.strip(), str(entry))
        self.assertEqual(self.login('remove').returncode, 0)
        self.assertEqual(list(self.sessions.iterdir()), [])
        self.assertEqual([f for f in (self.tmp/'config').rglob('*') if f.is_file()], [])
        self.assertEqual(self.login('remove').returncode, 0)

    def test_the_entry_of_somebody_else_stays(self):
        entry = self.sessions/'asciiwm.desktop'
        entry.write_text('[Desktop Entry]\nExec=/home/guest/other/session\n')
        before = entry.read_text()
        self.assertEqual(self.login('add').returncode, 0)
        self.assertEqual(len(list(self.sessions.iterdir())), 2)
        self.assertEqual(self.login('remove').returncode, 0)
        self.assertEqual([f.name for f in self.sessions.iterdir()], [entry.name])
        self.assertEqual(entry.read_text(), before)

    def test_portal_choices_of_the_user_stay(self):
        mine = self.tmp/'config/xdg-desktop-portal/asciiwm-portals.conf'
        mine.parent.mkdir(parents=True)
        mine.write_text('[preferred]\ndefault=kde\n')
        self.login('add')
        self.login('remove')
        self.assertIn('kde', mine.read_text())


class Question(unittest.TestCase):
    def ask(self, now, typed):
        """Run the question of setup.sh on a terminal of its own."""
        text = (REPO/'setup.sh').read_text()
        ask = re.search(r'(?ms)^ask_use\(\)\{.*?^\}\n', text)[0]
        main, side = pty.openpty()
        os.write(main, typed.encode())
        got = sp.run(['bash', '-c', f'set -euo pipefail\n. lib/look.sh\nuse=\n{ask}ask_use {now} >&2; echo "$use"'], stdin=side,
                     capture_output=True, text=True, timeout=10, cwd=REPO)
        os.close(main)
        os.close(side)
        self.assertEqual(got.returncode, 0, got.stderr)
        return got.stdout.strip(), got.stderr

    def test_answers(self):
        for now, typed, want in (('window', '1\n', 'window'), ('window', '2\n', 'session'), ('window', '\n', 'window'),
                                 ('session', '\n', 'session'), ('session', '1\n', 'window'),
                                 ('window', 'yes\n3\n2\n', 'session'), ('session', '\x04', 'session')):
            self.assertEqual(self.ask(now, typed)[0], want, (now, typed))

    def test_it_says_which_key_and_that_it_needs_a_password(self):
        said = self.ask('window', '1\n')[1]
        for word in ('Super', 'Alt', 'password', 'login screen', 'Hyprland'):
            self.assertIn(word, said)


if __name__ == '__main__':
    unittest.main()
