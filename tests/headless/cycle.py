#!/usr/bin/python3
"""Alt+Tab with real keys: it reaches every window and puts each in the middle of what the bar leaves.

    tests/headless/cycle.py ASCIIWM [PICTURES]
"""
import json
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, until, verify_peer
from rig import Stage, quiet_config

ALT, SHIFT, TAB, SUPER = 56, 42, 15, 125
WIDE, HIGH = 1920, 1080
MIDDLES = {'top': (960, 569), 'bottom': (960, 511), 'left': (995, 540), 'right': (925, 540)}


def glide(s, side):
    x, y = next(w for w in s.state()['windows'] if w['is_focused'])['position']
    goal = x + 960 - MIDDLES[side][0], y + MIDDLES[side][1] - 540
    s.msg('zoom', '0.4')
    s.msg('camera', str(x + 700), str(y + 300))
    s.settle()
    time.sleep(.5)
    path, start = [], time.monotonic()
    with sp.Popen([s.root/'awm', 'center'], env=s.env, cwd=s.tmp):
        while time.monotonic() - start < 1.4:
            st = s.state()
            path.append((st['camera'][0] - goal[0], st['camera'][1] - goal[1], st['zoom']))
    assert len(path) > 40, len(path)
    assert all(abs(v) <= 1 for v in path[-1][:2]) and abs(path[-1][2] - 1) < .005, (side, path[-1])
    assert min(min(p[:2]) for p in path) > -2, (side, 'the view flew past the window', min(p[1] for p in path))


def exercise(s, side, key, pictures):
    for mode, output in (('client-header', 'keys.h'), ('private-code', 'keys-code.c')):
        s.run('wayland-scanner', mode, HERE/'keys.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'keys.c', s.tmp/'keys-code.c', '-lwayland-client', '-lxkbcommon', '-o', s.tmp/'keys')
    prefs = s.home/'.local/state/awm/panel.json'
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text(json.dumps({'bar_side': side}))

    def keys(*chords):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'keys', str(sock.fileno()), *chords], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=20)

    def seen():
        st = s.settle()
        w = next(w for w in st['windows'] if w['is_focused'])
        middle = (WIDE/2 + (w['position'][0] - st['camera'][0]) * st['zoom'], HIGH/2 - (w['position'][1] - st['camera'][1]) * st['zoom'])
        assert all(abs(a - b) <= 1 for a, b in zip(middle, MIDDLES[side])), (side, w['app_id'], middle, MIDDLES[side])
        return w['app_id']

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} {s.root}/awm widgets on bar')
        until(lambda: any(name.endswith('-bar') for name in s.state()['layers']), 'the bar', 20)
        time.sleep(1)
        for name, x, y, w, h in (('one', 0, 0, 1900, 1000), ('two', 3000, 700, 1200, 800), ('three', 6000, 0, 500, 400), ('four', 6540, 90, 500, 400)):
            wid = str(s.open(f'foot --app-id {name}', name))
            s.msg('resize', '--id', wid, str(w), str(h))
            time.sleep(.3)
            s.msg('move', '--id', wid, str(x), str(y))
            time.sleep(.3)
            s.msg('focus', '--id', wid)
            s.settle()
        got = []
        for chord in (f'{key}+{TAB}', f'{key}+{TAB}', f'{key}+{TAB}*2', f'{key}+{TAB}*3', f'{key}+{SHIFT}+{TAB}'):
            keys(chord)
            got.append(seen())
            if pictures:
                s.run('grim', pictures/f'cycle-{side}-{len(got)}.png')
        print(side, got)
        assert got == ['three', 'four', 'two', 'one', 'two'], got
        glide(s, side)


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    for side in MIDDLES:
        key, name = (SUPER, 'super') if side == 'top' else (ALT, 'alt')
        with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
            s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(WIDE, HIGH))
            s.install(lambda text: f'mod_key = "{name}"\n' + quiet_config(text))
            try:
                exercise(s, side, key, pictures)
            except Exception:
                log.seek(0)
                print(*log.read().split('\n')[-25:], sep='\n')
                raise
    print('Cycling: every window in turn, in the middle beside a bar on any edge, and one glide from far out OK')


if __name__ == '__main__':
    main()
