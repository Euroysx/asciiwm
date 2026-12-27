"""One cancellable output-monitor worker; GTK receives only spectrum levels."""
import atexit
from contextlib import contextmanager
import json
import math
import os
import re
import stat
import subprocess as sp
import threading
import time

from gi.repository import GLib


_SILENCE = (0.,) * 16


class _Meter:
    previous = (0.,) * 4
    flux = 0.
    last_hit = -1.
    bands = _SILENCE

    def sample(self, frame, now):
        # Detect before display smoothing. The first four log bins span
        # roughly 35–160 Hz; a bright transient alone must not drive edges.
        raw = tuple(v / 255. for v in frame)
        # Positive spectral flux: catch the drum even under a louder held
        # bass note. Favour the low fundamental over the upper harmonics.
        low = raw[:4]
        jumps = [max(0., v - old) * weight for v, old, weight in
                 zip(low, self.previous, (1., 1., .86, .65))]
        rise = max(jumps) * .65 + sum(jumps) * .35
        hit = 0.
        if now - self.last_hit >= .20 and max(low) > .095 and rise > .065 + 1.48 * self.flux:
            hit = min(1., math.sqrt(rise / (.41 + self.flux)))
            self.last_hit = now
        self.previous = low
        self.flux += .11 * (rise - self.flux)
        self.bands = tuple(max(v, old * .46 if old > .008 else 0.) for v, old in zip(raw, self.bands))
        return self.bands, hit


def _monitor(default, sinks):
    # Check the *sink's* own monitor field. Never infer a source from a
    # suffix alone or fall back to the system microphone.
    if re.fullmatch(r'[A-Za-z0-9_.-]{1,119}', default) and isinstance(sinks, list):
        for sink in sinks:
            if (isinstance(sink, dict) and sink.get('name') == default
                    and sink.get('monitor_source') == default + '.monitor'):
                return sink['monitor_source']
    return None


def _output(env):
    def pactl(*args):
        return sp.check_output(['pactl', *args], stdin=sp.DEVNULL, stderr=sp.DEVNULL,
                               timeout=.8, text=True, env=env).strip()
    return _monitor(pactl('get-default-sink'), json.loads(pactl('-f', 'json', 'list', 'sinks')))


@contextmanager
def _source(env):
    fifo = env.get('AWM_PULSE_FIFO')
    if fifo is not None:
        if not os.path.isabs(fifo):
            raise ValueError('expected absolute FIFO path')
        # Pin the pipe so replacing it with a file cannot enable replay.
        fd = os.open(fifo, os.O_PATH | os.O_NOFOLLOW)
        try:
            if not stat.S_ISFIFO(os.fstat(fd).st_mode):
                raise ValueError('not a FIFO')
            yield 'fifo', f'/proc/self/fd/{fd}'
        finally:
            os.close(fd)
    else:
        monitor = _output(env)
        if not monitor:
            raise ValueError('no output monitor')
        yield 'pulse', monitor


class Levels:
    """One worker and at most one parec. callback(bands, hit) runs on GTK."""
    def __init__(self, callback):
        self._callback = callback
        self._lock = threading.Lock()
        self._session = self._worker = self._child = None
        self._pending = None
        self._shown = _SILENCE, 0.
        self._scheduled = 0
        self._last = 0.

    def set_listening(self, active):
        with self._lock:
            if bool(active) == bool(self._session):
                return
            if not active:
                self._session.set()
                self._session = self._pending = None
                self._shown = _SILENCE, 0.
                if self._scheduled:
                    GLib.source_remove(self._scheduled)
                    self._scheduled = 0
                if self._child:
                    self._child.kill()  # reap off the GTK thread
                return
            self._session = threading.Event()
            if not self._worker:
                self._worker = threading.Thread(target=self._run, name='pulse-levels', daemon=True)
                atexit.register(self._shutdown)
                self._worker.start()

    def stop(self):
        self.set_listening(False)

    def _shutdown(self):
        self.stop()
        worker = self._worker
        if worker:
            worker.join(2)

    def _run(self):
        while True:
            with self._lock:
                cancel = self._session
                if not cancel:
                    atexit.unregister(self._shutdown)
                    self._worker = None
                    return
            if not self._ready():
                cancel.wait()
                continue
            delay = .5
            env = os.environ.copy()
            while not cancel.is_set():
                start = time.monotonic()
                try:
                    self._listen(cancel, env)
                except (OSError, ValueError, sp.SubprocessError):
                    pass  # optional, including on a system without pipewire-pulse
                finally:
                    with self._lock:
                        self._child = None
                if cancel.is_set():
                    break
                self._offer(cancel, _SILENCE, 0.)
                if time.monotonic() - start > 4:
                    delay = .5
                cancel.wait(delay)
                delay = min(8., delay * 2)

    def _offer(self, cancel, bands, hit):
        with self._lock:
            if cancel.is_set() or (bands, hit) == (self._pending or self._shown):
                return
            # Coalesce levels, not attacks: a delayed GTK frame must not
            # erase a one-sample kick before the next paint.
            self._pending = bands, max(hit, self._pending[1] if self._pending else 0.)
            if not self._scheduled:
                self._scheduled = GLib.idle_add(self._deliver)

    def _deliver(self):
        with self._lock:
            remaining = self._last + .025 - time.monotonic()
            if remaining > 0:
                self._scheduled = GLib.timeout_add(math.ceil(remaining * 1000), self._deliver)
                return False
            self._scheduled = 0
            sample, self._pending = self._pending, None
            self._shown = sample
            self._last = time.monotonic()
        self._callback(*sample)
        return False
