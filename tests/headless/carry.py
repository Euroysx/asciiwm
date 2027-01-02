#!/usr/bin/python3
"""The settings panel follows the mouse while the window key is held, with either button.

    tests/headless/carry.py ASCIIWM [PICTURES]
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

PROBE = '''
def _tell(s):
    import json
    ok, r = s.controls['tab-mouse'].compute_bounds(s.win)
    x, y = s.corner()
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps(dict(at=[x, y], page=s.page, wide=s.win.get_width(),
        tab=[x + r.get_x() + r.get_width()/2, y + r.get_y() + r.get_height()/2])))
    os.replace(out + '.new', out)
    return True


_run = Settings.run
Settings.run = lambda s: GLib.timeout_add(50, _tell, s) and _run(s)
'''


def exercise(s, key, pictures):
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    path, mark = s.root/'widgets/settings.py', "if __name__ == '__main__':"
    text = path.read_text()
    assert text.count(mark) == 1
    path.write_text(text.replace(mark, PROBE + '\n\n' + mark))
    prefs = s.home/'.local/state/awm/panel.json'
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text(json.dumps({'page': 'look'}))
    spots = s.tmp/'spots.json'
    shown = lambda: json.loads(spots.read_text())

    def mouse(action, x, y, *end):
        points = [round(v) if n % 2 == 0 else round(v * 944 / s.size[1]) for n, v in enumerate((x, y, *end))]
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'drag', str(sock.fileno()), action + ':' + ','.join(map(str, points))],
                   env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=12)

    def held(action, *points):
        with sp.Popen(['wtype', '-M', key, '-s', '2600', '-m', key], env=s.inner()) as keys:
            time.sleep(.5)
            mouse(action, *points)
            assert keys.wait(8) == 0
        time.sleep(.4)

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} /usr/bin/python3 {s.root}/widgets/settings.py')
        until(spots.exists, 'the panel', 30)
        time.sleep(2)
        view = s.state()['camera']
        for action, dx, dy in (('drag', -90, 14), ('carry', 120, -9)):
            before = shown()
            x, y = before['tab']
            held(action, x, y, x + dx, y + dy)
            now = shown()
            moved = [b - a for a, b in zip(before['at'], now['at'])]
            print(key, action, 'moved', moved)
            assert abs(moved[0] - dx) <= 3 and abs(moved[1] - dy) <= 3, (action, moved)
            assert now['page'] == 'look', 'the button under the mouse was pressed'
            assert s.state()['camera'] == view, 'the canvas moved instead'
            if pictures:
                s.run('grim', pictures/f'carry-{key}-{action}.png')
        before = shown()
        x, y = before['tab']
        mouse('drag', x, y, x + 60, y + 9)
        time.sleep(.4)
        assert shown()['at'] == before['at'], 'moved without the key'
        mouse('click', x, y)
        until(lambda: shown()['page'] == 'mouse', 'a plain click still works', 5)
        held('drag', 60, 860, 160, 860)
        assert s.state()['camera'] != view, 'the key no longer pans the empty canvas'


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    for key, name in (('alt', 'alt'), ('logo', 'super')):
        with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
            s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log)
            s.install(lambda text: f'mod_key = "{name}"\n' + quiet_config(text))
            try:
                exercise(s, key, pictures)
            except Exception:
                log.seek(0)
                print(*log.read().split('\n')[-25:], sep='\n')
                raise
    print('Settings: moves with the window key and either button, anywhere on it OK')


if __name__ == '__main__':
    main()
