"""No desktop or sound server required."""
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib/widgets'))
try:
    import pulse_levels as pulse
    from pulse_pcm import PCM
except ImportError:
    raise unittest.SkipTest('needs GLib')


class Spectrum(unittest.TestCase):
    def test_silence_treble_and_noise_do_not_trigger(self):
        meter = pulse._Meter()
        self.assertEqual(meter.sample(bytes(16), 0), ((0.,) * 16, 0.))
        for i in range(20):
            bands, hit = meter.sample(bytes([i % 10] * 3 + [0] * 12 + [255]), i / 30)
            self.assertEqual(bands[-1], 1.)
            self.assertEqual(hit, 0.)

    def test_onset_not_sustain_or_release(self):
        meter = pulse._Meter()
        bass = bytes([0, 200, 0] + [0] * 13)
        bands, hit = meter.sample(bass, 0)
        self.assertTrue(0 < hit <= 1)
        faded, hit = meter.sample(bytes(16), .03)
        self.assertTrue(0 < faded[1] < bands[1])
        self.assertEqual(hit, 0.)
        for i in range(2, 60):  # immediate second edge, then sustained
            self.assertEqual(meter.sample(bass, i / 30)[1], 0.)
        for i in range(60, 90):
            bands, hit = meter.sample(bytes(16), i / 30)
            self.assertEqual(hit, 0.)
        self.assertEqual(bands, (0.,) * 16)
        self.assertGreater(meter.sample(bass, 3)[1], 0.)

    def test_kicks_over_a_louder_steady_bass_note(self):
        meter = pulse._Meter()
        hits = []
        for i in range(64):
            # A sustained note masks a repeating drum if we only track max(bins).
            kick = 165 if i % 16 == 0 else 20
            if meter.sample(bytes([205, kick, 51, 30] + [0] * 12), i/32)[1]:
                hits.append(i)
        self.assertEqual(hits, [0, 16, 32, 48])

    def test_only_the_default_sinks_real_monitor(self):
        sink = 'alsa_output.pci-0.analog-stereo'
        monitor = sink + '.monitor'
        sinks = [{'name': sink, 'monitor_source': monitor}]
        self.assertEqual(pulse._monitor(sink, sinks), monitor)
        self.assertIsNone(pulse._monitor('elsewhere', sinks))
        for other in ['auto', 'alsa_input.mic', 'other.monitor', None, 3]:
            self.assertIsNone(pulse._monitor(sink, [{'name': sink, 'monitor_source': other}]))
        for bad in ['bad\nmethod = pulse', 'bad;comment', '', '@DEFAULT_SOURCE@']:
            self.assertIsNone(pulse._monitor(bad, [{'name': bad, 'monitor_source': bad + '.monitor'}]))

    def test_monitor_config_without_a_server(self):
        replies = ['out\n', '[{"name":"out","monitor_source":"out.monitor"}]']
        with mock.patch.object(sp, 'check_output', side_effect=replies), mock.patch.object(sp, 'Popen') as spawn:
            env = {'PULSE_SOURCE': 'mic'}
            levels = PCM(None, None)
            with mock.patch.object(levels, '_consume'):
                levels._listen(threading.Event(), env)
            self.assertIn('--device=out.monitor', spawn.call_args.args[0])


class Worker(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / 'clicks #1'
        os.mkfifo(self.path, 0o600)
        env = mock.patch.dict(os.environ, AWM_PULSE_FIFO=str(self.path), HOME=tmp.name,
                              XDG_RUNTIME_DIR=tmp.name, PULSE_SERVER='unix:' + tmp.name + '/absent',
                              PIPEWIRE_REMOTE='absent')
        env.start()
        self.addCleanup(env.stop)
        self.frames = []
        self.levels = PCM(lambda b, h: self.frames.append((time.monotonic(), b, h, threading.get_ident())), None)
        self.addCleanup(self.finish)

    def finish(self):
        self.levels.stop()
        self.wait(lambda: self.levels._worker is None)

    def wait(self, done, timeout=2):
        end = time.monotonic() + timeout
        while not done():
            if time.monotonic() > end:
                self.fail('timed out')
            pulse.GLib.MainContext.default().iteration(False)
            time.sleep(.002)

    def test_fifo_is_exclusive_and_must_be_a_named_pipe(self):
        for bad in ['', str(self.path.parent), __file__, 'relative', str(self.path) + '.absent']:
            with mock.patch.dict(os.environ, AWM_PULSE_FIFO=bad), mock.patch.object(sp, 'Popen') as spawn:
                with self.assertRaises((ValueError, OSError)):
                    with pulse._source(os.environ) as source:
                        self.fail(source)
                spawn.assert_not_called()

    def test_dead_helper_reaped_and_backoff_cancelled(self):
        children = []

        popen = sp.Popen

        def dead(*args, **kwargs):
            children.append(popen(['/usr/bin/true'], stdout=sp.PIPE))
            return children[-1]

        with mock.patch.object(sp, 'Popen', dead), mock.patch.object(self.levels, '_ready', return_value=True), \
                mock.patch.dict(os.environ, {}, clear=True), mock.patch.object(pulse, '_output', return_value='out.monitor'), \
                mock.patch.object(self.levels, '_consume'):
            self.levels.set_listening(True)
            self.levels.set_listening(True)
            self.wait(lambda: children and children[0].returncode is not None)
            self.finish()
        self.assertEqual(len(children), 1)
        self.assertFalse(self.frames)

    def test_effects_wait_for_the_speaker(self):
        for late, least in (0, 0.), (30, 0.), (245, .2):
            offered, cancel = [], threading.Event()
            levels = PCM(None, None)
            levels.late = late
            read, write = os.pipe()
            with mock.patch.object(levels, '_offer', lambda _c, *what: offered.append((time.monotonic(), what))), \
                    mock.patch('pulse_pcm.Analysis') as analysis:
                analysis.return_value.read.side_effect = lambda now: ((now,), 0.)
                worker = threading.Thread(target=levels._consume, args=(read, cancel, None, {}))
                worker.start()
                end = time.monotonic() + .5
                while time.monotonic() < end:
                    os.write(write, bytes(1764))
                    time.sleep(.01)
                cancel.set()
                worker.join(2)
            for fd in read, write:
                os.close(fd)
            waits = [at - what[0][0] for at, what in offered]
            self.assertGreater(len(waits), 8)
            self.assertGreaterEqual(min(waits), least)
            self.assertLess(sorted(waits)[len(waits) // 2], least + .03)

    def test_missing_helper_pause_and_coalescing(self):
        with mock.patch.object(shutil, 'which', return_value=None), mock.patch.object(sp, 'Popen') as spawn:
            self.levels.set_listening(True)
            old = self.levels._session
            self.levels._offer(old, (1.,) * 16, .9)
            self.levels.set_listening(False)
            self.levels.set_listening(True)
            current = self.levels._session
            self.levels._offer(current, (.4,) * 16, .6)
            self.levels._offer(current, (.3,) * 16, 0.)
            self.levels._offer(old, (1.,) * 16, 1.)
            self.wait(lambda: self.frames)
            self.finish()
            spawn.assert_not_called()
        self.assertEqual([f[1:3] for f in self.frames], [((.3,) * 16, .6)])


if __name__ == '__main__':
    unittest.main()
