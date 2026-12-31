import json
from pathlib import Path
import socket
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import awmlib as dl  # noqa: E402
try:
    import frame_beat
except (ImportError, ValueError):
    frame_beat = None


class Choice(unittest.TestCase):
    def test_on_until_switched_off(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(dl, 'prefs_path', lambda: Path(tmp) / 'panel.json'):
            self.assertIs(dl.pulse_prefs()['pulse_frames'], True)
            dl.set_pref('pulse_frames', False)
            self.assertIs(dl.pulse_prefs()['pulse_frames'], False)


@unittest.skipUnless(frame_beat, 'needs GTK for Python')
class Sender(unittest.TestCase):
    def serve(self, reply, wait=0.):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        path, got = Path(tmp.name) / 's', []
        server = socket.socket(socket.AF_UNIX)
        self.addCleanup(server.close)
        server.bind(str(path))
        server.listen()

        def run():
            conn, _ = server.accept()
            with conn, conn.makefile('rb') as lines:
                for line in lines:
                    got.append(json.loads(line)['Beat'])
                    time.sleep(wait)
                    conn.sendall(reply + b'\n')
        threading.Thread(target=run, daemon=True).start()
        return path, got

    def until(self, check):
        end = time.monotonic() + 5
        while not check():
            self.assertLess(time.monotonic(), end)
            time.sleep(.01)

    def test_a_beat_is_never_lost_behind_a_slow_answer(self):
        path, got = self.serve(b'{"Ok":"Ok"}', .15)
        frames = frame_beat.Frames(path, lambda: None)
        frames.play((.5,) * 64, 0., '#9fe8ff')
        self.until(lambda: got)
        frames.play((.2,) * 64, .9, '#9fe8ff', .5)
        frames.play((.4,) * 64, 0., '#9fe8ff', .5)
        self.until(lambda: len(got) == 2)
        self.assertEqual(got[0], dict(levels=[.5] * 16, hit=0., color='#9fe8ff'))
        self.assertEqual(got[1], dict(levels=[.2] * 16, hit=.45, color='#9fe8ff'))
        self.assertFalse(frames.deaf)

    def test_an_older_compositor_is_asked_only_once(self):
        path, got = self.serve(b'{"Err":"invalid request: unknown variant `Beat`"}')
        with mock.patch.object(frame_beat.GLib, 'idle_add') as told:
            frames = frame_beat.Frames(path, 'refused')
            frames.play((0.,) * 16, 1., '#9fe8ff')
            self.until(lambda: frames.deaf)
            frames.play((.5,) * 64, 1., '#9fe8ff')
            time.sleep(.1)
            self.until(lambda: told.called)
        told.assert_called_once_with('refused')
        self.assertEqual(len(got), 1)


if __name__ == '__main__':
    unittest.main()
