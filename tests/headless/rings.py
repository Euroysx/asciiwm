#!/usr/bin/python3
"""Flowers or circles around the tools on the bar, clicked in Settings while the bar is running.

    tests/headless/rings.py ASCIIWM [PICTURES]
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
PANEL = '''
def _tell(s):
    import json
    spots = {}
    x, y = s.corner()
    for key in dl.BAR_RINGS:
        b = s.controls['rings-' + key]
        ok, r = b.compute_bounds(s.win)
        if ok:
            spots[key] = [x + r.get_x() + r.get_width()/2, y + r.get_y() + r.get_height()/2, b.has_css_class('lit')]
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps(spots))
    os.replace(out + '.new', out)
    return True


_run = Settings.run
Settings.run = lambda s: s.bar_view('parts') or GLib.timeout_add(50, _tell, s) and _run(s)
'''
BAR = '''
def _tell(bar):
    rings = [r for r in bar.rings if r.get_mapped()]
    at = []
    for r in rings:
        ok, b = r.area.compute_bounds(bar.win)
        at.append([b.get_x(), b.get_y()])
    out = os.environ['RINGS']
    Path(out + '.new').write_text(json.dumps(dict(flowers=bar.flowers, pid=os.getpid(), at=at, gap=bar.pair.get_spacing())))
    os.replace(out + '.new', out)
    return True


_run = Bar.run
Bar.run = lambda bar: GLib.timeout_add(50, _tell, bar) and _run(bar)
'''


def probe(path, text):
    was = path.read_text()
    assert was.count(MARK) == 1, path
    path.write_text(was.replace(MARK, text + '\n\n' + MARK))


def exercise(s, side, look, pictures):
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    probe(s.root/'widgets/settings.py', PANEL)
    probe(s.root/'widgets/bar.py', BAR)
    prefs = s.home/'.local/state/awm/panel.json'
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text(json.dumps({'page': 'bar', 'bar_side': side, 'bar_ascii': look == 'ascii'}))
    spots, rings = s.tmp/'spots.json', s.tmp/'rings.json'
    panel, bar = (lambda: json.loads(spots.read_text())), (lambda: json.loads(rings.read_text()))

    def click(x, y):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'drag', str(sock.fileno()), f'click:{round(x)},{round(y)}'], env=s.env, pass_fds=(sock.fileno(),),
                   check=True, timeout=12)

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} RINGS={rings} /usr/bin/python3 {s.root}/widgets/bar.py')
        until(rings.exists, 'the bar', 30)
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} /usr/bin/python3 {s.root}/widgets/settings.py')
        until(lambda: spots.exists() and len(panel()) == 2, 'the panel', 30)
        time.sleep(1.5)
        first = bar()
        assert first['flowers'] and panel()['flower'][2] and not panel()['circle'][2], (first, panel())
        seen = {}
        for shape in ('circle', 'flower', 'circle'):
            click(*panel()[shape][:2])
            until(lambda: json.loads(prefs.read_text()).get('bar_rings') == shape, f'{shape} is kept', 6)
            until(lambda: bar()['flowers'] == (shape == 'flower'), f'the bar shows {shape}', 6)
            until(lambda: panel()[shape][2] and sum(v[2] for v in panel().values()) == 1, f'{shape} is lit', 6)
            time.sleep(.8)
            now = bar()
            assert now['pid'] == first['pid'], 'the bar restarted'
            assert seen.setdefault(shape, now['at']) == now['at'], 'the tools did not go back to their places'
            if pictures:
                s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/f'rings-{side}-{look}-{shape}.png')
        assert seen['flower'] == first['at']


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    for side, look in (('top', 'ascii'), ('left', 'ascii'), ('top', 'plain')):
        with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
            s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
            s.install(quiet_config)
            try:
                exercise(s, side, look, pictures)
            except BaseException:
                log.seek(0)
                print(log.read()[-4000:], file=sys.stderr)
                raise
    print('Rings: flowers and circles from Settings, at once, in characters and plain, on top and at the side OK')


if __name__ == '__main__':
    main()
