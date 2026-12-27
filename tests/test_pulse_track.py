"""Pulse playback and lyric tests. No GTK, session bus, or network needed."""
import io
import json
import os
from pathlib import Path
import sys
import threading
import time
import unittest
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib'))
from widgets import pulse_track as pulse


LRC = '''\ufeff[ar:Test crew]
[00:04.000][00:07.50]七色
[00:01.2]Start
[bad]skip
[00:99]invalid
[00:05.05]
[offset:+100]
'''
A = ('spotify', 'private')
B = ('browser', 'private')
C = ('spotify', 'login')
META = {'xesam:title': 'Test & turn', 'xesam:artist': ['Test crew'], 'xesam:album': 'Blue',
        'mpris:length': 185_250_000, 'mpris:trackid': '/track/1', 'xesam:url': 'file:///secret/test.ogg'}


def player(status='Playing', position=1_250_000):
    p = pulse.Player()
    p.update({'Metadata': META, 'Position': position, 'PlaybackStatus': status, 'Rate': 1.0}, 10)
    return p


class Lyrics(unittest.TestCase):
    def test_lines(self):
        lyrics = pulse.parse_lrc(LRC)
        self.assertEqual(lyrics.at(0), ('', '', 'Start'))
        self.assertEqual(lyrics.at(1.099), ('', '', 'Start'))
        self.assertEqual(lyrics.at(1.1), ('', 'Start', '七色'))
        self.assertEqual(lyrics.at(3.9), ('Start', '七色', ''))
        self.assertEqual(lyrics.at(5), ('七色', '', '七色'))
        self.assertEqual(lyrics.at(7.4), ('', '七色', ''))
        self.assertEqual(lyrics.at(30), ('', '七色', ''))
        self.assertEqual(lyrics.at(3.8, 100), ('Start', '七色', ''))
        self.assertEqual(lyrics.at(3.8, -200), ('', 'Start', '七色'))
        self.assertEqual(lyrics.at(None), ('', '', ''))
        self.assertEqual(pulse.parse_lrc('[00:02]one\n[00:02]two').at(2), ('', 'one / two', ''))
        self.assertEqual(pulse.parse_lrc('untimed\ntext').plain, 'untimed\ntext')
        self.assertEqual(pulse.parse_lrc('[ar:x]\n[01:78]bad').plain, '')

    def test_local_paths(self):
        for url in ('file://host/song.mp3', 'https://example.org/song.mp3', 'file:../relative',
                    'file:///tmp/../secret', 'file:///foo%00.mp3', 'file:///song?key=1', 'file:///'):
            self.assertIsNone(pulse.sidecar(url), url)
        self.assertEqual(pulse.sidecar('file://localhost/music/A%20B.flac'), Path('/music/A B.lrc'))
        self.assertEqual(pulse.sidecar('file:///music/%E4%B8%83.ogg'), Path('/music/七.lrc'))

    def test_local_before_online(self):
        fd = os.memfd_create('original-lyrics')
        self.addCleanup(os.close, fd)
        os.write(fd, LRC.encode())
        os.lseek(fd, 0, os.SEEK_SET)
        with patch.object(pulse.os, 'open', return_value=os.dup(fd)) as read:
            self.assertEqual(pulse.local_lyrics(META).at(5), ('七色', '', '七色'))
            self.assertEqual(read.call_args.args[0], Path('/secret/test.lrc'))


class Clock(unittest.TestCase):
    def test_anchor_pause_rate_seek_loop(self):
        p = player()
        self.assertEqual(p.position(11), 2.25)
        p.update({'PlaybackStatus': 'Paused'}, 11)
        self.assertEqual(p.position(20), 2.25)
        p.update({'PlaybackStatus': 'Playing', 'Rate': 1.5}, 20)
        self.assertEqual(p.position(22), 5.25)
        p.update({'Position': 250_000}, 22)
        self.assertEqual(p.position(23), 1.75)
        self.assertEqual(p.position(200), 185.25)
        p.update({'Position': 0}, 200)
        self.assertEqual(p.position(201), 1.5)
        p.update({'PlaybackStatus': 'Stopped'}, 201)
        self.assertIsNone(p.position(204))

    def test_unknown_and_track_change(self):
        p = player(position=None)
        self.assertIsNone(p.position(10))
        p.update({'Position': 88_000_000}, 20)
        p.update({'Metadata': {**META, 'mpris:trackid': '/track/2'}}, 21)
        self.assertIsNone(p.position(22))
        p.update({'Metadata': {**META, 'xesam:artist': ['A', 'B']}, 'Position': 0}, 23)
        self.assertEqual(p.artist, 'A, B')
        self.assertEqual(p.position(24), 1.0)

    def test_choice_and_loss(self):
        players = {A: player('Paused'), B: player(), C: player('Stopped')}
        self.assertEqual(pulse.choose(players, None), B)
        self.assertEqual(pulse.choose(players, C), C)
        del players[C]
        self.assertEqual(pulse.choose(players, C), B)
        self.assertIsNone(pulse.choose({}, None))

    def test_seek_beats_late_read(self):
        t = pulse.Tracker(lambda _: None)
        p = t.players[A] = player('Paused')
        t.buses[A[1]] = object()
        with patch.object(t, '_call') as call, patch.object(t, 'glib', create=True):
            t._read(A)
            p.update({'Position': 42_000_000}, 11)
            call.call_args.args[-1](({'Position': 0},))
            self.assertEqual(p.position(12), 42.0)

    def test_snapshots_and_stale_lyrics(self):
        received = []
        t = pulse.Tracker(received.append)
        t.running = True
        t.players[A] = player('Paused')
        with patch.object(t, '_load') as load, patch.object(pulse.time, 'monotonic', return_value=12):
            t._publish()
            self.assertEqual(received[-1], dict(player=A, players=[A], title='Test & turn', artist='Test crew',
                status='Paused', position=1.25, length=185.25, line='', previous='', next='', plain=''))
            first = load.call_args.args[0]
            t.players[A].update({'Metadata': {**META, 'xesam:title': 'New'}, 'Position': 1_250_000}, 12)
            t._publish()
            second = load.call_args.args[0]
            t._loaded(first, pulse.parse_lrc('old'))
            self.assertEqual(received[-1]['plain'], '')
            t._loaded(second, pulse.parse_lrc(LRC))
            self.assertEqual(received[-1]['line'], 'Start')
            t.configure(offset=3000)
            self.assertEqual(received[-1]['line'], '七色')
            self.assertEqual(load.call_count, 2)
            t.configure(lyrics='off')
            self.assertEqual(received[-1]['line'], '')
            t._loaded(second, pulse.parse_lrc('stale'))
            self.assertEqual(received[-1]['plain'], '')
            t.players.clear()
            t._publish()
            self.assertIsNone(received[-1]['player'])
            self.assertEqual(received[-1]['status'], 'Stopped')


class Online(unittest.TestCase):
    def setUp(self):
        self.query = pulse.query_for(A, player())
        self.provider = pulse.Provider()
        self.reply = dict(trackName='Test & turn', artistName='Test crew', albumName='Blue',
                          duration=185, syncedLyrics=LRC, plainLyrics='fallback')
        request = patch.object(pulse, 'urlopen')
        self.urlopen = request.start()
        self.addCleanup(request.stop)

    def reply_with(self, **changes):
        self.urlopen.return_value = io.BytesIO(json.dumps({**self.reply, **changes}).encode())

    def test_exact_lookup(self):
        self.reply_with()
        self.assertEqual(self.provider.lookup(self.query).at(4), ('Start', '七色', ''))
        request = self.urlopen.call_args.args[0]
        self.assertIn('AsciiWm/', request.get_header('User-agent'))
        self.assertLessEqual(self.urlopen.call_args.kwargs['timeout'], 5)
        url = urlsplit(request.full_url)
        self.assertEqual((url.scheme, url.netloc, url.path), ('https', 'lrclib.net', '/api/get'))
        self.assertEqual(parse_qs(url.query), dict(track_name=['Test & turn'], artist_name=['Test crew'],
                                                 album_name=['Blue'], duration=['185']))
        self.assertNotIn('secret', request.full_url)
        self.provider.lookup(self.query)
        self.urlopen.assert_called_once()

    def test_ineligible(self):
        self.assertIsNone(pulse.query_for(B, player()))
        for field, bad in [('xesam:artist', []), ('xesam:title', 'https://example.org'),
                           ('xesam:album', '/home/guest/private'), ('mpris:length', 0)]:
            p = player()
            p.update({'Metadata': {**META, field: bad}}, 11)
            self.assertIsNone(pulse.query_for(A, p))

    def test_fallbacks(self):
        self.reply_with(syncedLyrics=None)
        self.assertEqual(self.provider.lookup(self.query).plain, 'fallback')
        for changes in (dict(artistName='Different'), dict(duration=194), dict(instrumental=True)):
            self.reply_with(**changes)
            self.assertEqual(pulse.Provider().lookup(self.query), pulse.EMPTY)
        self.urlopen.return_value = io.BytesIO(b'x' * (pulse.LIMIT + 1))
        self.assertEqual(pulse.Provider().lookup(self.query), pulse.EMPTY)

    def test_negative_cache_disconnect_and_rate_limit(self):
        for error in (HTTPError('', 404, '', {}, None), ConnectionResetError()):
            self.urlopen.reset_mock()
            self.urlopen.side_effect = error
            provider = pulse.Provider()
            for _ in range(2):
                self.assertEqual(provider.lookup(self.query), pulse.EMPTY)
            self.urlopen.assert_called_once()
        self.urlopen.reset_mock()
        self.urlopen.side_effect = HTTPError('', 429, '', {'Retry-After': '120'}, None)
        with patch.object(pulse.time, 'monotonic', return_value=1):
            self.provider.lookup(self.query)
        with patch.object(pulse.time, 'monotonic', return_value=111):
            self.provider.lookup(('Another', 'Artist', 'Album', 100))
        self.urlopen.assert_called_once()


@unittest.skipUnless(os.getenv('PULSE_TEST_PRIVATE_BUS') == '1', 'opt-in, dbus-run-session only')
class PrivateBus(unittest.TestCase):
    """Optional Gio test: PULSE_TEST_PRIVATE_BUS=1 dbus-run-session -- ..."""
    def test_events_and_peers(self):
        from gi.repository import Gio, GLib
        address = os.environ['DBUS_SESSION_BUS_ADDRESS']
        v = GLib.Variant
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        info = Gio.DBusNodeInfo.new_for_xml('''<node><interface name="org.mpris.MediaPlayer2.Player">
            <property name="PlaybackStatus" type="s" access="read"/>
            <property name="Position" type="x" access="read"/>
            <property name="Metadata" type="a{sv}" access="read"/>
            <property name="Rate" type="d" access="read"/>
            </interface></node>''')
        props = {'PlaybackStatus': v('s', 'Playing'), 'Position': v('x', 1_250_000), 'Rate': v('d', 1.0),
                 'Metadata': v('a{sv}', {key: v('as' if isinstance(value, list) else 'x' if isinstance(value, int)
                                                else 's', value) for key, value in META.items()})}
        obj = bus.register_object(pulse.PATH, info.interfaces[0], None, lambda *args: props[args[-1]], None)
        self.addCleanup(bus.unregister_object, obj)
        loop = GLib.MainLoop()

        def pump(ms=100):
            GLib.timeout_add(ms, loop.quit)
            loop.run()

        def own(name):
            return Gio.bus_own_name_on_connection(bus, pulse.MPRIS + name, Gio.BusNameOwnerFlags.NONE, None, None)

        a, b, threads = [], [], []
        first = pulse.Tracker(lambda snap: (a.append(snap), threads.append(threading.current_thread())))
        second = pulse.Tracker(b.append)
        # Restrict discovery to the temporary session, never the login bus.
        with patch.object(pulse, 'addresses', return_value=[address]), patch.object(pulse, 'read_local', return_value=''), \
                patch.object(pulse, 'PROVIDER', pulse.Provider()), patch.object(pulse, 'urlopen') as mock:
            mock.return_value = io.BytesIO(json.dumps(dict(trackName='Test & turn', artistName='Test crew',
                albumName='Blue', duration=185, syncedLyrics=LRC)).encode())
            first.configure('online')
            second.configure('online')
            self.addCleanup(first.stop)
            self.addCleanup(second.stop)
            first.start()
            pump()
            primary = own('pulse_test')
            self.addCleanup(Gio.bus_unown_name, primary)
            pump(200)
            self.assertEqual(a[-1]['line'], 'Start')
            self.assertEqual(a[-1]['player'], ('pulse_test', address))
            # Simulate the card having its own process-local cache.
            pulse.PROVIDER.key = None
            second.start()
            pump(200)
            self.assertEqual(b[-1]['line'], 'Start')
            self.assertIsNotNone(second.answer)
            mock.assert_called_once()
            count, start, pos = len(a), time.monotonic(), a[-1]['position']
            pump(650)
            self.assertIn(len(a)-count, range(4, 7))
            self.assertAlmostEqual(a[-1]['position']-pos, time.monotonic()-start, delta=0.15)
            props['Position'] = v('x', 4_000_000)
            bus.emit_signal(None, pulse.PATH, pulse.PLAYER, 'Seeked', v('(x)', (4_000_000,)))
            pump(50)
            self.assertEqual(a[-1]['line'], '七色')
            props['PlaybackStatus'] = v('s', 'Paused')
            bus.emit_signal(None, pulse.PATH, pulse.PROPS, 'PropertiesChanged', v('(sa{sv}as)',
                            (pulse.PLAYER, {'PlaybackStatus': props['PlaybackStatus']}, [])))
            pump()
            self.assertEqual(a[-1]['status'], 'Paused')
            self.assertEqual(a[-1]['position'], 4.0)
            count = len(a)
            pump(250)
            self.assertEqual(len(a), count)
            other = own('pulse_test2')
            pump()
            second.select(('pulse_test2', address))
            pump()
            self.assertEqual(a[-1]['player'], ('pulse_test2', address))
            Gio.bus_unown_name(other)
            pump()
            self.assertEqual(a[-1]['player'], ('pulse_test', address))
            self.assertTrue(all(t is threading.main_thread() for t in threads))
            with patch.object(pulse, 'read_local', return_value='[00:00]Local first'):
                first.configure('off')
                self.assertEqual(a[-1]['line'], '')
                first.configure('online')
                pump()
                self.assertEqual(a[-1]['line'], 'Local first')
            first.refresh()
            first.stop()
            second.stop()
            count = len(a)
            pump()
            self.assertEqual(len(a), count)


if __name__ == '__main__':
    unittest.main()
