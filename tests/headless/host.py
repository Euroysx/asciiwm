#!/usr/bin/python3
"""The host's pointer comes and goes, then the host itself. Usage: host.py ASCIIWM

A virtual pointer that ends takes the pointer away from the seat. When that met a
clipboard change, the canvas used to lose its host connection and hang.
"""
import os
from pathlib import Path
import signal
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, until
from rig import Stage, quiet_config


def exercise(tmp, binary, log):
    stage = Stage(tmp, binary, log)
    stage.install(quiet_config)
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        stage.run('wayland-scanner', mode, HERE/'seat.xml', output)
    stage.run('cc', '-I.', HERE/'drag.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'drag')

    def hover(where):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(stage.rt/'wayland-1'))
            stage.run(tmp/'drag', sock.fileno(), where, pass_fds=(sock.fileno(),))

    with stage.up() as awm:
        # The clipboard changes all the time, so some change meets the moment the
        # pointer goes away.
        busy = [sp.Popen(['sh', '-c', 'while :; do timeout .02 wl-copy --foreground x; done'], env=stage.env,
                         stderr=sp.DEVNULL, start_new_session=True) for _ in range(6)]
        try:
            for i in range(40):
                hover('hover-left' if i % 2 else 'hover-right')  # each one arrives and leaves
                time.sleep(.05)
                assert awm.poll() is None, f'the canvas ended in round {i}'
                with open(log.name, errors='replace') as seen:
                    assert 'not a valid new object' not in seen.read(5_000_000), f'host connection lost in round {i}'
        finally:
            for job in busy:
                os.killpg(job.pid, signal.SIGKILL)
                job.wait()
        stage.msg('zoom', '0.5')
        assert abs(stage.settle()['zoom'] - .5) < .01
        print('Host pointer comes and goes during clipboard changes OK')
        stage.sway.kill()
        until(lambda: awm.poll() is not None, 'the canvas ends with its host', 8)
        assert Path(log.name).stat().st_size < 5_000_000, 'the log exploded'
        print('Host gone: the canvas ends OK')


def main():
    with tempfile.TemporaryDirectory(prefix='awm-host.', ignore_cleanup_errors=True) as tmp:
        with (Path(tmp)/'log').open('w+') as log:
            try:
                exercise(Path(tmp), Path(sys.argv[1]).resolve(), log)
            except BaseException:
                log.seek(0)
                print(log.read()[:200000][-2500:], file=sys.stderr)
                raise


if __name__ == '__main__':
    main()
