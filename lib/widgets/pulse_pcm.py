"""Short-lived stereo output samples for the ASCII lyric spectrum."""
from collections import deque
import ctypes as ct
import os
import time
import select
import shutil
import subprocess as sp
from pulse_levels import Levels, _source, _output, _Meter


class Analysis:
    def __init__(self, spectrum):
        self.spectrum = spectrum
        spectrum.argtypes = [ct.c_char_p, ct.POINTER(ct.c_float)]
        spectrum.restype = None
        self.values = (ct.c_float * 64)()
        self.buffer = bytes(8192)
        self.meter = _Meter()
        self.peaks = (0.,) * 64
        self.tail = b''

    def feed(self, chunk):
        raw = self.tail + chunk
        n = len(raw) // 4 * 4
        self.tail = raw[n:]
        self.buffer = (self.buffer + raw[:n])[-8192:]

    def read(self, now):
        self.spectrum(self.buffer, self.values)
        self.peaks = tuple(max(a, b*.73) for a, b in zip(self.values, self.peaks))
        bands = bytes(int(max(self.values[i:i+4])*255) for i in range(0, 64, 4))
        return self.peaks, self.meter.sample(bands, now)[1]


class PCM(Levels):
    """late: how long the sound takes to the speaker (ms). What is seen waits for what is heard."""
    OWN = 45

    def __init__(self, callback, spectrum):
        super().__init__(callback)
        self.spectrum = spectrum
        self.late = 0

    def _ready(self):
        return self.spectrum is not None and ('AWM_PULSE_FIFO' in os.environ or
                all(shutil.which(name) for name in ('parec', 'pactl', 'setpriv')))

    def _listen(self, cancel, env):
        with _source(env) as (method, source):
            if method == 'fifo':
                fd = os.open(source, os.O_RDONLY | os.O_NONBLOCK)
                try:
                    self._consume(fd, cancel, None, env)
                finally:
                    os.close(fd)
                return
            if cancel.is_set():
                return
            args = ['setpriv', '--pdeathsig', 'KILL', 'parec', '--raw', '--device='+source,
                    '--format=s16le', '--channels=2', '--rate=44100', '--latency-msec=20']
            with sp.Popen(args, env=env, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL) as proc:
                with self._lock:
                    self._child = proc
                try:
                    self._consume(proc.stdout.fileno(), cancel, source, env)
                finally:
                    proc.kill()

    def _consume(self, fd, cancel, monitor, env):
        analysis, held = Analysis(self.spectrum), deque()
        received = check = last = time.monotonic()
        while not cancel.is_set():
            now = time.monotonic()
            while held and held[0][0] <= now:
                self._offer(cancel, *held.popleft()[1])
            if monitor and now - check >= 4:
                if _output(env) != monitor:
                    return
                check = now
            if not select.select([fd], [], [], max(0., min(.06, held[0][0] - now)) if held else .06)[0]:
                if now - received > 2:
                    return
                continue
            raw = os.read(fd, 32768)
            if not raw:
                return
            received = time.monotonic()
            analysis.feed(raw)
            if received - last >= .021:
                held.append((received + max(0, self.late - self.OWN) / 1000, analysis.read(received)))
                last = received
