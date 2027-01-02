"""The Claude limits, who listens and watches, eye breaks, drives and the cat."""
import json
import os
from pathlib import Path
import sys
import tempfile
import threading
import unittest
from unittest import mock
import urllib.error
from http.client import IncompleteRead
from http.server import BaseHTTPRequestHandler, HTTPServer

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT/'lib'), str(ROOT/'lib/widgets')]
import senses  # noqa: E402

try:
    import cat
    import drives
except (ImportError, ValueError):
    cat = drives = None

NOW = 1_800_000_000
ANSWER = {'limits': [{'kind': 'session', 'percent': 20, 'resets_at': '2027-01-15T09:00:00+00:00', 'scope': None},
                     {'kind': 'weekly_all', 'percent': 47, 'resets_at': '2027-01-20T19:00:00+00:00'},
                     {'kind': 'weekly_scoped', 'percent': 91, 'resets_at': None, 'scope': {'model': {'display_name': 'Opus'}}}, 'junk']}


class Claude(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        for patch in (mock.patch.dict(os.environ, CLAUDE_CONFIG_DIR=tmp.name), mock.patch.object(senses.dl, 'awm_state', lambda: self.tmp)):
            patch.start()
            self.addCleanup(patch.stop)
        self.login(NOW + 3600)
        self.asked = []

    def login(self, until):
        self.text = json.dumps({'claudeAiOauth': {'accessToken': 'secret-token', 'refreshToken': 'other-secret', 'expiresAt': until * 1000}})
        (self.tmp/'.credentials.json').write_text(self.text)

    def answer(self, token):
        self.asked.append(token)
        return ANSWER

    def test_reads_every_limit(self):
        self.assertEqual([row[:2] for row in senses.limits(ANSWER)], [['Session', 20.], ['Week', 47.], ['Opus', 91.]])
        self.assertEqual([row[:2] for row in senses.limits({'five_hour': {'utilization': 3}, 'seven_day': None})], [['Session', 3.]])
        self.assertEqual(senses.limits({}), [])

    def test_asks_at_most_every_five_minutes_and_keeps_no_secret(self):
        senses.claude_ask(NOW, self.answer)
        senses.claude_ask(NOW + 60, self.answer)
        self.assertEqual(self.asked, ['secret-token'])
        senses.claude_ask(NOW + 300, self.answer)
        self.assertEqual(len(self.asked), 2)
        self.assertNotIn('secret', senses.claude_file().read_text())
        self.assertEqual((self.tmp/'.credentials.json').read_text(), self.text)

    def test_waits_as_long_as_it_is_told(self):
        def busy(_token):
            raise urllib.error.HTTPError('', 429, '', {'retry-after': '1800'}, None)
        senses.claude_ask(NOW, self.answer)
        senses.claude_ask(NOW + 300, busy)
        senses.claude_ask(NOW + 1900, self.answer)
        self.assertEqual(len(self.asked), 1)
        self.assertEqual((senses.claude_known(NOW)['problem'], len(senses.claude_known(NOW)['limits'])), ('busy', 3))
        senses.claude_ask(NOW + 2200, self.answer)
        self.assertEqual(len(self.asked), 2)

    def test_an_old_login_is_never_sent(self):
        self.login(NOW - 5)
        senses.claude_ask(NOW, self.answer)
        self.assertEqual((self.asked, senses.claude_known(NOW)['problem']), ([], 'login'))
        (self.tmp/'.credentials.json').unlink()
        senses.claude_ask(NOW + 400, self.answer)
        self.assertEqual(self.asked, [])

    def test_a_limit_that_started_over(self):
        senses.dl.write_json(senses.claude_file(), {'limits': [['Session', 80, NOW - 1], ['Week', 50, NOW + 9], 'junk']})
        self.assertEqual(senses.claude_known(NOW)['limits'], [['Session', 0., 0], ['Week', 50, NOW + 9]])

    def test_a_broken_answer_or_file_or_clock_does_not_end_it(self):
        def cut(_token):
            raise IncompleteRead(b'{')
        senses.claude_ask(NOW, cut)
        self.assertEqual(senses.claude_known(NOW)['problem'], 'offline')
        senses.claude_file().write_text('[1, 2]')
        senses.claude_ask(NOW + 400, self.answer)
        self.assertEqual(len(self.asked), 1)
        senses.dl.write_json(senses.claude_file(), {'wait': NOW + 10 ** 9})
        senses.claude_ask(NOW + 800, self.answer)
        self.assertEqual(len(self.asked), 2)

    def test_the_login_does_not_follow_a_redirect(self):
        got = []

        class Server(BaseHTTPRequestHandler):
            def do_GET(self):
                got.append(self.path)
                self.send_response(302 if self.path == '/first' else 200)
                self.send_header('Location', '/second')
                self.end_headers()

            def log_message(self, *_):
                pass
        server = HTTPServer(('127.0.0.1', 0), Server)
        self.addCleanup(server.server_close)
        thread = threading.Thread(target=server.handle_request, daemon=True)
        thread.start()
        with self.assertRaises(urllib.error.HTTPError) as seen:
            senses.claude_fetch('secret-token', f'http://127.0.0.1:{server.server_port}/first')
        seen.exception.close()
        thread.join(5)
        self.assertEqual(got, ['/first'])


class Spies(unittest.TestCase):
    def test_only_real_listeners(self):
        streams = [dict(source=1, properties={'application.name': 'Discord'}), dict(source=2, properties={'application.name': 'parec'}),
                   dict(source=1, corked=True, properties={'application.name': 'Paused'}),
                   dict(source=1, properties={'application.name': 'Mixer', 'application.id': 'org.PulseAudio.pavucontrol'}), dict(source=1)]
        streams.append(dict(source=4294967295, properties={'application.name': 'parec', 'stream.capture.sink': 'true'}))
        told = {'source-outputs': streams, 'sources': [dict(index=1, name='mic'), dict(index=2, name='speaker.monitor')]}
        self.assertEqual(senses.listeners(told.get), ['', 'Discord'])
        self.assertEqual(senses.listeners({'source-outputs': []}.get), [])
        self.assertEqual(senses.listeners(lambda _what: 5), [])

    def test_a_camera(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            module = tmp/'dev/video0/device/driver/module'
            module.mkdir(parents=True)
            (tmp/'proc/77/fd').mkdir(parents=True)
            (tmp/'proc/77/comm').write_text('zoom\n')
            os.symlink('/dev/video0', tmp/'proc/77/fd/5')
            for count, names in ((0, []), (1, ['zoom'])):
                (module/'refcnt').write_text(f'{count}\n')
                self.assertEqual(senses.watchers(tmp/'dev', tmp/'proc'), names)


class Eyes(unittest.TestCase):
    def test_rest_counts(self):
        told = []
        with mock.patch.object(senses.shutil, 'which', lambda _n: None):
            eyes = senses.Eyes(lambda: told.append(1))
            eyes.look(1e9)
            eyes.follow(20)
            start = eyes.since
            eyes.look(start + 1100)
            self.assertEqual(told, [])
            eyes.look(start + 1201)
            eyes.look(start + 1300)
            self.assertEqual(told, [1])
            eyes.away = True
            eyes.look(start + 9000)
            self.assertEqual(told, [1])

    def test_the_users_own_idle_rules_stay_out(self):
        with mock.patch.object(senses.shutil, 'which', lambda _n: '/bin/x'), mock.patch.object(senses.subprocess, 'Popen') as popen:
            popen.return_value.stdout = []
            popen.return_value.poll.return_value = None
            eyes = senses.Eyes(lambda: None)
            eyes.follow(20)
            self.assertEqual(popen.call_args.args[0][:3], ['swayidle', '-C', '/dev/null'])
            eyes.stop()
            popen.return_value.terminate.assert_called_once()
            popen.return_value.wait.assert_called_once()


@unittest.skipUnless(cat, 'needs GTK')
class Bar(unittest.TestCase):
    def test_the_cat(self):
        self.assertIsNone(cat.pace(.01))
        self.assertLess(cat.pace(1), cat.pace(.2))
        for dots in [*cat.FRAMES, cat.ASLEEP]:
            self.assertEqual((len(dots), {len(line) for line in dots}), (cat.HIGH, {cat.WIDE}))
            self.assertGreater(sum(map(sum, dots)), 60)

    def test_drives(self):
        def volume(name, out):
            drive = mock.Mock(**{'is_removable.return_value': out, 'can_eject.return_value': out, 'can_stop.return_value': False})
            return mock.Mock(**{'get_name.return_value': name, 'get_drive.return_value': drive})
        monitor, seen, gone, backup = mock.Mock(), [], [], volume('BACKUP', True)
        monitor.get_volumes.return_value = [volume('Disk', False), backup]
        d = drives.Drives(lambda names, fresh: seen.append((names, fresh)), lambda *a: gone.append(a), monitor)
        d.look()
        stick, twin = volume('STICK', True), volume('STICK', True)
        for new in (stick, twin):
            monitor.get_volumes.return_value.append(new)
            d.look()
        self.assertEqual(seen, [(['BACKUP'], []), (['STICK', 'BACKUP'], [stick]), (['STICK', 'STICK', 'BACKUP'], [twin])])
        with mock.patch.object(drives.Gtk, 'MountOperation'):
            d.eject(stick)
        call = stick.get_drive().eject_with_operation
        call.call_args.args[3](stick.get_drive(), None)
        self.assertEqual(gone, [('STICK', True)])
        for other in (backup, twin):
            other.get_drive().eject_with_operation.assert_not_called()
        with mock.patch.object(drives.Gtk, 'MountOperation'):
            d.eject()
        twin.get_drive().eject_with_operation.assert_called_once()


if __name__ == '__main__':
    unittest.main()
