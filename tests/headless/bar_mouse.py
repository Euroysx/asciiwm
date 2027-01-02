#!/usr/bin/python3
"""The characters on the bar follow the mouse only while it is on the bar. Its wheel over the music changes the volume.

    tests/headless/bar_mouse.py ASCIIWM [PICTURES]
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

MARK = "if __name__ == '__main__':"
PROBE = '''
_draws = [0]
_draw = bar_date.Skin.draw


def _count(s, *a):
    _draws[0] += 1
    _draw(s, *a)


bar_date.Skin.draw = _count


def _tell(bar):
    s = bar.skin
    if not s.surface:
        return True
    if Path(os.environ['BAR'] + '.music').exists() and not bar.media.get_mapped():
        bar.want(media=True)
        bar.pulse.track(dict(player=('test', None), status='Paused', position=60, length=200, title='A song', artist='Somebody'))
        bar.fit()
    spots = []
    for part in (bar.media_ring, bar.pulse):
        ok, b = part.compute_bounds(bar.win)
        if ok and part.get_mapped():
            spots.append([b.get_x() + b.get_width()/2, b.get_y() + b.get_height()/2])
    w, h, row = s.surface.get_width(), s.surface.get_height(), s.surface.get_stride()
    data = bytes(s.surface.get_data())
    light = [sum(sum(data[y*row + x*4:y*row + min(w, x + 80)*4]) for y in range(h)) for x in range(0, w, 80)]
    out = os.environ['BAR']
    Path(out + '.new').write_text(json.dumps(dict(corner=s.origin(), size=(s.get_width(), s.get_height()),
                                                  draws=_draws[0], light=light, music=spots, moving=s.ticking)))
    os.replace(out + '.new', out)
    return True


_run = Bar.run
Bar.run = lambda bar: GLib.timeout_add(100, _tell, bar) and _run(bar)
'''


def exercise(s, side, pictures):
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    path = s.root/'widgets/bar.py'
    was = path.read_text()
    assert was.count(MARK) == 1
    path.write_text(was.replace(MARK, PROBE + '\n\n' + MARK))
    prefs = s.home/'.local/state/awm/panel.json'
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text(json.dumps({'bar_side': side}))
    out, spy = s.tmp/'bar.json', s.tmp/'spy'
    spy.mkdir()
    for name, answer in (('wpctl', 'case $1 in get-volume) echo "Volume: 0.50";; esac'), ('playerctl', '')):
        (spy/name).write_text(f'#!/bin/bash\necho {name} "$*" >> {spy}/log\n{answer}\n')
        (spy/name).chmod(0o755)

    def bar():
        return json.loads(out.read_text())

    def mouse(what):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'drag', str(sock.fileno()), what], env=s.env, pass_fds=(sock.fileno(),),
                   check=True, timeout=12)

    def move(x, y, name):
        mouse(f'move:{round(x)},{round(y)}')
        time.sleep(1.5)
        until(lambda: not bar()['moving'], 'the bar lies still', 6)
        time.sleep(.3)
        if pictures:
            s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/f'mouse-{side}-{name}.png')
        return bar()

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} BAR={out} PATH={spy}:/usr/bin:/bin /usr/bin/python3 {path}')
        until(out.exists, 'the bar', 30)
        time.sleep(3)
        (left, top), (wide, high) = bar()['corner'], bar()['size']
        y = top + high/2
        ends = left + wide*.3, left + wide*.8
        far = [move(x, top + high + gap, f'off-{n}') for n, (x, gap) in
               enumerate(((ends[0], 3), (ends[1], 3), (ends[1], 600)))] if side == 'top' else \
              [move(x, top - 3, f'off-{n}') for n, x in enumerate(ends)]
        calm = far[0]['light']
        for other in far[1:]:
            assert all(abs(a - b) < .04*a for a, b in zip(calm, other['light'])), ('the bar follows from outside', calm, other)
        for n, x in enumerate(ends):
            lit = move(x, y, f'on-{n}')['light']
            spot, other = int((x - left)//80), int((ends[1 - n] - left)//80)
            gain = [b/a for a, b in zip(calm, lit)]
            near = max(gain[spot-1:spot+2])
            assert near > 1.05 and near > max(gain[other-1:other+2]) + .03, ('no light', gain)
        gone = move(ends[0], 500, 'left')
        assert all(abs(a - b) < .04*a for a, b in zip(calm, gone['light'])), ('the glow stays', calm, gone)
        Path(str(out) + '.music').touch()
        until(lambda: len(bar()['music']) == 2, 'the music', 6)
        time.sleep(.5)
        for x, y in bar()['music']:
            for turn, step in ((-1, '5%+'), (1, '5%-')):
                (spy/'log').write_text('')
                mouse(f'wheel:{round(bar()["corner"][0] + x)},{round(bar()["corner"][1] + y)},{turn}')
                until(lambda: f'set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ {step}' in (spy/'log').read_text(), f'the volume goes {step}', 4)
                said = (spy/'log').read_text()
                assert said.count('set-volume') == 1 and 'play-pause' not in said and 'next' not in said, said


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    for side in ('top', 'bottom'):
        with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
            s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
            s.install(quiet_config)
            try:
                exercise(s, side, pictures)
            except BaseException:
                log.seek(0)
                print(log.read()[-4000:], file=sys.stderr)
                raise
    print('Bar: follows the mouse on itself and stays calm everywhere else, the wheel over the music changes the volume OK')


if __name__ == '__main__':
    main()
