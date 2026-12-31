"""AsciiWm as the window manager: the shortcuts, the login entry and the question setup.sh asks."""
from contextlib import redirect_stderr, redirect_stdout
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
from io import StringIO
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
        self.assertNotIn('mod_key', config)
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
                p.stdout.readline()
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
                self.assertIn(('Super + Shift + L', 'Sleep screen · a key or a click ends it'), rows['system'])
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


class LockScreen(unittest.TestCase):
    """`awm lock` with programs that only write down how they were called."""
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        loader = SourceFileLoader('awm_lock_cli', str(REPO/'bin/awm'))
        self.awm = module_from_spec(spec_from_loader(loader.name, loader))
        loader.exec_module(self.awm)
        self.awm.ROOT = self.root
        self.calls = self.root/'calls'
        self.program('awm-lock')
        (self.root/'bin').mkdir()
        (self.root/'config.toml').write_text(f'[background]\ntype = "wallpaper"\npath = "{self.root}/backgrounds/titan.jpg"\n')
        self.session = True
        for name, value in (('nested_display', lambda: 'wayland-7'), ('_dl', lambda: dl)):
            p = patch.object(self.awm, name, value)
            p.start()
            self.addCleanup(p.stop)
        for p in (patch.object(dl, 'is_session', lambda: self.session),
                  patch.dict(os.environ, PATH=f'{self.root}/bin:/usr/bin:/bin', WAYLAND_DISPLAY='wayland-1')):
            p.start()
            self.addCleanup(p.stop)

    def program(self, path, code=0):
        p = self.root/path
        p.write_text(f'#!/bin/sh\necho "${{0##*/}} $WAYLAND_DISPLAY $*" >> {self.calls}\nexit {code}\n')
        p.chmod(0o755)

    def lock(self, *args):
        self.calls.write_text('')
        with redirect_stdout(StringIO()), redirect_stderr(StringIO()):
            rc = self.awm.cmd_lock(['awm', 'lock', *args])
        return rc, self.calls.read_text().splitlines()

    def test_scene(self):
        titan, owl = (dl.BACKDROPS[n][1].lstrip('#') for n in ('titan', 'owl'))
        self.assertEqual(self.lock(), (0, [f'awm-lock wayland-7 titan {titan}']))
        self.assertEqual(self.lock('set', 'owl'), (0, []))
        self.assertEqual(self.lock(), (0, [f'awm-lock wayland-7 owl {owl}']))
        self.assertEqual(self.lock('set', 'nobody')[0], 2)
        self.lock('set', 'same')
        (self.root/'config.toml').write_text('[background]\ntype = "none"\n')
        self.assertTrue(self.lock()[1][0].startswith('awm-lock wayland-7 eye '))

    def test_lock_and_login_follow_every_wallpaper(self):
        look = self.root/'look'
        look.touch()
        with patch.object(self.awm, 'LOGIN_LOOK', look), patch.object(dl, 'prefs', return_value={}):
            for name, (_, colour) in dl.BACKDROPS.items():
                with self.subTest(scene=name):
                    (self.root/'config.toml').write_text(
                        f'[background]\ntype = "wallpaper"\npath = "{self.root}/backgrounds/{name}.jpg"\n')
                    expected = f'{name} {colour.lstrip("#")}'
                    self.assertEqual(self.lock(), (0, [f'awm-lock wayland-7 {expected}']))
                    self.assertTrue(self.awm._login_look())
                    self.assertEqual(look.read_text().split()[:2], expected.split())

    def test_another_program(self):
        self.program('bin/swaylock')
        self.program('awm-lock', 14)
        rc, calls = self.lock()
        self.assertEqual((rc, [c.split()[0] for c in calls]), (0, ['awm-lock', 'swaylock']), 'ours failed: the next one locks')
        self.lock('set', 'other')
        self.assertEqual([c.split()[0] for c in self.lock()[1]], ['swaylock'])

    def test_window(self):
        self.session = False
        self.program('bin/loginctl')
        self.assertEqual([c.split()[0] for c in self.lock()[1]], ['loginctl'], 'the desktop around it locks')
        self.assertTrue(self.lock('--screen')[1][0].startswith('awm-lock wayland-1 titan '))
        with patch.dict(os.environ, WAYLAND_DISPLAY='wayland-7'):
            self.assertEqual(self.lock('--screen'), (1, []), 'locking only the canvas is no lock')
        self.assertEqual(self.lock('--sreen'), (2, []), 'a typo locks nothing and says so')

    def sleep(self, *args):
        self.calls.write_text('')
        with redirect_stdout(StringIO()) as out, redirect_stderr(StringIO()):
            rc = self.awm.cmd_sleep(['awm', 'sleep', *args])
        return rc, self.calls.read_text().splitlines(), out.getvalue()

    def test_the_sleep_screen(self):
        titan = dl.BACKDROPS['titan'][1].lstrip('#')
        state = self.root/'state'
        state.mkdir()
        watched = []
        with patch.object(dl, 'awm_state', return_value=state), patch.object(self.awm, '_watch_idle', lambda: watched.append(dl.sleep_after())), \
                patch.dict(os.environ, XDG_RUNTIME_DIR=str(self.root)):
            self.assertEqual(self.sleep()[:2], (0, [f'awm-lock wayland-7 --sleep titan {titan}']))
            self.assertIn('after 5 min', self.sleep('status')[2])
            self.sleep('lock', 'on')
            self.assertEqual(self.sleep('--idle')[1], [f'awm-lock wayland-7 --sleep --ask titan {titan}'])
            self.sleep('lock', 'off')
            for word, minutes in (('12', 12), ('off', 0)):
                self.assertEqual(self.sleep('after', word)[:2], (0, []))
                self.assertEqual(dl.sleep_after(), minutes)
            self.assertEqual(watched, [12, 0], 'a new time counts at once')
            for wrong in (('after',), ('after', '0'), ('after', '-3'), ('after', '²'), ('lock', 'maybe'), ('nwo',)):
                self.assertEqual(self.sleep(*wrong)[:2], (2, []), wrong)
            (self.root/'awm').mkdir()
            with sp.Popen(['sh', '-c', 'read x', 'systemd-inhibit'], stdin=sp.PIPE) as hold:
                (self.root/'awm/awake.pid').write_text(str(hold.pid))
                self.assertEqual(self.sleep('--idle')[:2], (0, []), 'Keep awake holds it off')
                self.assertEqual(len(self.sleep()[1]), 1, 'but not when you ask for it')
                hold.communicate(b'\n')
            self.assertEqual(len(self.sleep('--idle')[1]), 1)

    def test_the_pc_goes_to_sleep(self):
        state = self.root/'state'
        state.mkdir()
        self.program('bin/systemctl')
        started = []
        with patch.object(dl, 'awm_state', return_value=state), patch.dict(os.environ, XDG_RUNTIME_DIR=str(self.root)):
            with patch.object(self.awm, '_watch_idle', lambda: started.append(dl.suspend_after())):
                self.assertEqual(dl.suspend_after(), 0, 'nobody is put to sleep unasked')
                self.assertIn('never by itself', self.sleep('status')[2])
                self.assertEqual(self.sleep('pc', '10')[:2], (0, []))
                self.assertIn('PC sleep: after 10 min', self.sleep('status')[2])
                self.assertEqual(started, [10], 'a new time counts at once')
                for wrong in (('pc',), ('pc', '0'), ('pc', '²'), ('pc', '1441')):
                    self.assertEqual(self.sleep(*wrong)[:2], (2, []), wrong)
            self.assertEqual(self.sleep('--pc')[:2], (0, ['systemctl wayland-1 suspend --check-inhibitors=yes']))
            (self.root/'awm').mkdir()
            with sp.Popen(['sh', '-c', 'read x', 'systemd-inhibit'], stdin=sp.PIPE) as hold:
                (self.root/'awm/awake.pid').write_text(str(hold.pid))
                self.assertEqual(self.sleep('--pc')[:2], (0, []), 'Keep awake holds it off')
                self.assertIn('held off now', self.sleep('status')[2])
                hold.communicate(b'\n')
            self.program('bin/systemctl', 1)
            self.assertEqual(self.sleep('--pc')[0], 1, 'another program said no')

    def test_what_swayidle_is_told(self):
        state = self.root/'state'
        state.mkdir()
        self.program('bin/swayidle')
        awm = f'{self.root}/awm'
        ends = ['before-sleep', f'{awm} lock', 'lock', f'{awm} lock']
        screen = lambda n: ['timeout', str(n*60), f'{awm} sleep --idle']  # noqa: E731
        pc = lambda n: ['timeout', str(n*60), f'{awm} sleep --pc', 'after-resume', f'{awm} sleep --watch']  # noqa: E731
        with patch.object(dl, 'awm_state', return_value=state):
            for after, sleeps, want in ((5, 0, screen(5)), (5, 10, screen(5) + pc(10)), (10, 10, pc(10)), (30, 10, pc(10)), (0, 0, [])):
                dl.set_pref('sleep_after', after)
                dl.set_pref('suspend_after', sleeps)
                with patch.object(self.awm.sp, 'Popen') as start:
                    self.awm._watch_idle()
                self.assertEqual(start.call_args.args[0], ['swayidle', '-w', *want, *ends], (after, sleeps))

    def test_the_battery_asks_for_its_charger(self):
        def day(*levels, limit=8):
            told, out = None, []
            for pct, plugged in levels:
                step = self.awm._battery_step(told, (pct, plugged), limit)
                told = pct if step == 'warn' else None if step == 'clear' else told
                out.append(step)
            return out
        self.assertEqual(day((9, False), (8, False), (7, False), (5, False), (4, False), (3, False)), [None, 'warn', None, None, 'warn', None])
        self.assertEqual(day((8, False), (9, False), (8, False), (8, True), (8, False)), ['warn', None, None, 'clear', 'warn'])
        self.assertEqual(day((3, True), (8, True)), [None, None], 'plugged in')
        self.assertEqual(day((8, False), limit=0), [None], 'switched off')
        state = self.root/'state'
        state.mkdir()
        with patch.object(dl, 'awm_state', return_value=state), patch.object(self.awm, '_battery', return_value=(42, False)), \
                redirect_stdout(StringIO()), redirect_stderr(StringIO()):
            self.assertEqual(dl.battery_warn(), 8)
            for word, rc, limit in (('15', 0, 15), ('off', 0, 0), ('60', 2, 0), ('²', 2, 0)):
                self.assertEqual(self.awm.cmd_battery(['awm', 'battery', 'warn', word]), rc)
                self.assertEqual(dl.battery_warn(), limit)

    def test_the_login_screen_shows_the_scene_of_the_background(self):
        look, state = self.root/'look', self.root/'state'
        state.mkdir()
        self.program('greeter.sh')
        (self.root/'greeter').mkdir()
        (self.root/'greeter.sh').rename(self.root/'greeter/greeter.sh')

        def login(*args):
            with redirect_stdout(StringIO()) as out, redirect_stderr(StringIO()):
                return self.awm.cmd_login(['awm', 'login', *args]), out.getvalue()
        with patch.object(dl, 'awm_state', return_value=state), patch.object(self.awm, 'LOGIN_LOOK', look):
            self.assertEqual(login('scene', 'owl')[0], 0)
            self.assertFalse(look.exists(), 'only the switch makes it')
            look.touch()
            login('scene', 'owl')
            self.assertRegex(look.read_text(), '^owl ' + dl.BACKDROPS['owl'][1].lstrip('#') + r' 24 \d+\n$')
            with patch.object(dl, 'clock_12', return_value=True):
                login('look')
            self.assertEqual(look.read_text().split()[2], '12')
            login('scene', 'same')
            self.assertEqual(look.read_text().split()[:3], ['titan', dl.BACKDROPS['titan'][1].lstrip('#'), '24'])
            before = look.read_text().split()[3]
            with patch.object(self.awm.time, 'time', return_value=int(before) + 60):
                login('look')
                self.assertEqual(look.read_text().split()[3], before, 'a new wallpaper leaves the pick of the login screen alone')
                login('scene', 'same')
            self.assertEqual(int(look.read_text().split()[3]), int(before) + 60, 'choosing here again counts more')
            self.assertIn("own", login('status')[1])
            self.calls.write_text('')
            with patch('os.geteuid', return_value=0), patch.dict(os.environ, AWM_LOGIN_BEFORE='ly@tty2.service\nlightdm.service', SUDO_USER='you'):
                login('on')
                login('update')
            self.assertEqual([' '.join(c.split()[2:]) for c in self.calls.read_text().splitlines()],
                             [f'on {self.root} you ly@tty2.service lightdm.service', f'update {self.root} you'])
            self.calls.write_text('')
            for wrong in (('scene',), ('scene', 'nobody'), ('on', 'now'), ('maybe',)):
                self.assertEqual(login(*wrong)[0], 2, wrong)
            self.assertEqual(self.calls.read_text(), '', 'a typo switches nothing')

    def test_a_sleep_screen_is_locked_by_ours_even_if_another_program_is_chosen(self):
        import fcntl
        self.program('bin/swaylock')
        self.lock('set', 'other')
        with patch.dict(os.environ, XDG_RUNTIME_DIR=str(self.root)), (self.root/'awm-lock-wayland-7').open('w') as up:
            fcntl.flock(up, fcntl.LOCK_EX)
            self.assertEqual([c.split()[0] for c in self.lock()[1]], ['awm-lock'])
            fcntl.flock(up, fcntl.LOCK_UN)
            self.assertEqual([c.split()[0] for c in self.lock()[1]], ['swaylock'])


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

    def test_the_login_screen_changes_only_with_a_clear_yes(self):
        ask = re.search(r'(?ms)^ask_login\(\)\{.*?^\}\n', (REPO/'setup.sh').read_text())[0]
        for typed, want in (('\n', 'no'), ('n\n', 'no'), ('\x04', 'no'), ('1\n', 'no'), ('y\n', 'yes'), ('Yes\n', 'yes')):
            for old in ('ly and lightdm', ''):
                main, side = pty.openpty()
                os.write(main, typed.encode())
                got = sp.run(['bash', '-c', f'set -euo pipefail\n. lib/look.sh\nroot=/home/you/awm login=\n{ask}ask_login "$1" >&2; echo "$login"', '-', old],
                             stdin=side, capture_output=True, text=True, timeout=10, cwd=REPO)
                os.close(main)
                os.close(side)
                self.assertEqual((got.returncode, got.stdout.strip()), (0, want), (typed, got.stderr))
                self.assertIn('login off', got.stderr)
                self.assertIn('replaces ly and lightdm' if old else 'no login screen here now', got.stderr)

    def test_the_login_screen_does_not_go_with_a_window(self):
        for args in (('--window', '--login'), ('--login', '--window'), ('--login', '--hypr')):
            got = sp.run([REPO/'setup.sh', '--check', *args], capture_output=True, text=True, timeout=30, stdin=sp.DEVNULL)
            self.assertNotEqual(got.returncode, 0, args)

    def test_it_says_which_key_and_that_it_needs_a_password(self):
        said = self.ask('window', '1\n')[1]
        for word in ('Super', 'Alt', 'password', 'login screen', 'Hyprland'):
            self.assertIn(word, said)


if __name__ == '__main__':
    unittest.main()
