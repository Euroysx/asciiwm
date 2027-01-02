#!/usr/bin/python3
"""Focus mode follows the window in use, and a window that was centered or fitted keeps the focus.

    tests/headless/focus.py ASCIIWM
"""
import json
import os
from pathlib import Path
import signal
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, until, verify_peer
from rig import Stage, quiet_config


def exercise(s):
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    mark = s.rt/'awm-zen.json'

    def point(x, y=472):
        for at in ((x - 8, y + 8), (x, y)):
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(s.rt/'wayland-1'))
                verify_peer(sock, s.sway.pid)
                sp.run([s.tmp/'drag', str(sock.fileno()), f'move:{at[0]},{at[1]}'], env=s.env, pass_fds=(sock.fileno(),),
                       check=True, timeout=12)

    def focused():
        return next((w['id'] for w in s.state()['windows'] if w['is_focused']), None)

    def opacity(wid):
        return round(float(s.msg('opacity', '--id', str(wid))), 2)

    def levels():
        return {w['id']: opacity(w['id']) for w in s.state()['windows']}

    def only(wid, what):
        until(lambda: all(v == (1 if i == wid else .32) for i, v in levels().items()), what, 4)

    def follower():
        return json.loads(mark.read_text())['pid']

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} /usr/bin/python3 {s.root}/widgets/bar.py')
        until(lambda: 'asciiwm-bar' in s.state()['layers'], 'the bar', 30)
        row = [s.open('foot', 'foot') for _ in range(4)]
        for n, wid in enumerate(row):
            s.msg('resize', '--id', str(wid), '500', '500')
            s.msg('move', '--id', str(wid), str(-1050 + 525*n), '0')
        left, this, middle, right = row

        for zoom, x in ((1, 210), (.6, 310)):
            for how in (['center'], ['center', '--max'], ['fit']):
                s.msg('zoom', str(zoom))
                s.msg('camera', '0', '0')
                time.sleep(.9)
                point(x)
                until(lambda: focused() == this, 'the window under the mouse', 4)
                s.awm(*how)
                for _ in range(8):
                    time.sleep(.15)
                    assert focused() == this, (how, zoom, 'another window took the focus', focused(), this)
                if '--max' in how:
                    s.awm(*how)
                    time.sleep(.6)
                    assert focused() == this
        print('Center and fit: the window keeps the focus OK', flush=True)

        s.msg('zoom', '1')
        s.msg('camera', '0', '0')
        time.sleep(.9)
        s.msg('opacity', '--id', str(right), '0.7')
        before = levels()
        point(720)
        until(lambda: focused() == middle, 'the middle window', 4)
        s.awm('zen')
        only(middle, 'the middle one is bright')
        for x, wid in ((210, this), (720, middle), (1240, right), (210, this)):
            point(x)
            only(wid, f'the mouse on {wid}')
        for x in (720, 1240, 720, 210):
            point(x)
        only(this, 'after a quick tour')
        s.awm('center')
        only(this, 'centered')
        s.msg('focus', '--id', str(right))
        only(right, 'the keyboard')
        new = s.open('foot', 'foot')
        only(focused(), 'a new window')
        s.msg('focus', '--id', str(new))
        only(new, 'the new one')
        s.msg('close', '--id', str(new))
        until(lambda: len(levels()) == 4, 'closed', 5)
        s.msg('focus', '--id', str(middle))
        only(middle, 'the middle one again')
        pid = follower()
        ticks = lambda: sum(map(int, Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()[11:13]))
        was = ticks()
        time.sleep(3)
        assert ticks() - was <= 1, 'focus mode works without need'
        s.awm('zen')
        assert not mark.exists() and not Path(f'/proc/{pid}').exists()
        assert levels() == before, (levels(), before)

        s.awm('zen', 'on')
        s.awm('zen', 'on')
        only(middle, 'on once more')
        os.kill(follower(), signal.SIGKILL)
        time.sleep(.2)
        s.awm('zen')
        assert levels() == before and not mark.exists(), 'all back after a crash'
        s.awm('zen', 'on')
        pid = follower()
    until(lambda: not Path(f'/proc/{pid}').exists(), 'it ends with AsciiWm', 8)
    print('Focus mode: follows the mouse and the keyboard, rests, and gives every window its own look back OK')


def main():
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(lambda text: quiet_config(text).replace('focus_follows_mouse = false', 'focus_follows_mouse = true'))
        assert 'focus_follows_mouse = true' in (s.root/'config.toml').read_text()
        try:
            exercise(s)
        except BaseException:
            log.seek(0)
            print(log.read()[-2500:], file=sys.stderr)
            raise


if __name__ == '__main__':
    main()
