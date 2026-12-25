#!/usr/bin/python3
"""The dock looks like the bar and does what its buttons say, clicked with a real pointer.

    tests/headless/dock.py ASCIIWM [PICTURES]       (needs sway; opens its own private desktop)
"""
import json
import os
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

HERE = Path(__file__).resolve()
SIZE = 1440, 944  # what drag.c counts on
FAKE = '''#!/bin/sh
echo "${0##*/} $* preload=$LD_PRELOAD renderer=$GSK_RENDERER" >>%s
case "$*" in alt+d|pick) exec sleep 60;; esac
'''


def probe(out):
    """Inside the canvas: the installed dock, noting where its buttons are on the screen and how it looks."""
    if 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', '') and 'DOCK_PROBE' not in os.environ:
        os.environ.update(DOCK_PROBE='1', LD_PRELOAD='libgtk4-layer-shell.so.0')
        os.execv(sys.executable, [sys.executable, *sys.argv])
    path = os.path.join(os.environ['AWM_ROOT'], 'widgets/dock.py')
    g = {'__name__': 'dock', '__file__': path}
    exec(compile(Path(path).read_text(), path, 'exec'), g)
    Gtk, GLib = g['Gtk'], g['GLib']
    Gtk.init()
    dock = g['Dock']()

    def note():
        x, y = dock.corner()
        at = []
        for island in dock.islands:
            b = island.get_first_child()
            while b:
                ok, r = b.compute_bounds(dock.win)
                at.append([round(x + r.get_x() + r.get_width()/2), round(y + r.get_y() + r.get_height()/2)])
                b = b.get_next_sibling()
        now = dict(at=at, accent=dock.accent, ascii=dock.ascii, corner=[x, y], size=[dock.win.get_width(), dock.win.get_height()])
        Path(out + '.new').write_text(json.dumps(now))
        os.replace(out + '.new', out)
        return True
    GLib.timeout_add(100, note)
    GLib.MainLoop().run()


def main(binary, pictures=None):
    from check import until, verify_peer
    from rig import Stage, quiet_config
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        tmp = Path(tmp)
        s = Stage(tmp, Path(binary).resolve(), log, size=SIZE)
        s.install(quiet_config)
        for mode, name in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
            s.run('wayland-scanner', mode, HERE.parent/'seat.xml', name)
        s.run('cc', '-I.', HERE.parent/'drag.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'drag')
        prefs = s.home/'.local/state/awm/panel.json'
        prefs.parent.mkdir(parents=True, exist_ok=True)

        def choose(**what):
            prefs.with_suffix('.new').write_text(json.dumps(what))
            prefs.with_suffix('.new').replace(prefs)
        choose()
        out, done = tmp/'dock.json', tmp/'done'
        done.touch()

        def now():
            return json.loads(out.read_text())

        with s.up():
            outer = s.rt/'wayland-1'

            def mouse(what):
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.connect(str(outer))
                    verify_peer(sock, s.sway.pid)
                    sp.run([tmp/'drag', str(sock.fileno()), what], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=10)

            def picture(name):
                if pictures:
                    sp.run(['grim', str(Path(pictures)/f'dock-{name}.png')], env=s.inner(), check=True, timeout=20)

            s.msg('action', 'exec', f'{s.root}/launch --bar')
            s.msg('action', 'exec', f'env AWM_ROOT={s.root} /usr/bin/python3 {HERE} --probe {out}')
            until(lambda: out.exists() and {'asciiwm-dock', 'asciiwm-bar'} <= set(s.state()['layers']), 'bar and dock', 30)
            until(lambda: now()['size'][0] > 200, 'the dock at its size')
            assert len(now()['at']) == 9, now()
            time.sleep(1)
            picture('rest')

            # Every scene brings its own colour, without a click.
            for scene, accent in (('letters', '#5fd8d0'), ('dragon', None)):
                s.awm('bg', 'set', scene)
                before = now()['accent']
                until(lambda: now()['accent'] == accent if accent else now()['accent'] != before, 'the colour of ' + scene, 8)

            for name in ('launch', 'awm', 'awmw'):  # note what is asked for instead of doing it
                (s.root/name).rename(s.root/(name + '.real'))
                (s.root/name).write_text(FAKE % done)
                (s.root/name).chmod(0o755)

            def press(n, expect, how='click'):
                had = len(done.read_text().splitlines())
                mouse('{}:{},{}'.format(how, *now()['at'][n]))
                if expect is None:
                    time.sleep(.6)
                    assert len(done.read_text().splitlines()) == had, done.read_text()
                    return
                until(lambda: len(done.read_text().splitlines()) > had, f'button {n}: {expect}')
                assert done.read_text().splitlines()[-1] == f'{expect} preload= renderer=', (expect, done.read_text())

            for n, expect in enumerate(('launch alt+return', 'launch alt+e', 'launch alt+b', 'launch alt+v', 'launch alt+m', 'awm snip')):
                press(n, expect)
            press(5, 'awm shot --copy', 'menu')
            picture('pointer')
            for n, expect in ((6, 'awmw pick'), (7, 'launch alt+d')):  # these close with a second click
                press(n, expect)
                press(n, None)
                press(n, expect)
                press(n, None)
            print('Dock: the colour of the scene, every button and a second click OK')

            tall = now()['size'][1]
            choose(bar_ascii=False)
            until(lambda: not now()['ascii'], 'the plain look')
            time.sleep(.6)
            picture('plain')
            choose(bar_side='bottom')
            until(lambda: now()['ascii'] and now()['corner'][1] + tall <= SIZE[1] - 58, 'the dock over a bar at the bottom')
            time.sleep(2.5)  # the bar moves
            picture('bottom')
            press(1, 'launch alt+e')
            choose(bar_side='left')
            until(lambda: now()['corner'][1] + tall == SIZE[1] - 8, 'back at the edge')
            time.sleep(1)
            press(0, 'launch alt+return')
            mouse('click:{},{}'.format(*now()['at'][8]))
            until(lambda: 'asciiwm-dock' not in s.state()['layers'], 'the dock hides itself')
            print('Dock: plain look, clear of a bar at the bottom, and its close button OK')


if __name__ == '__main__':
    if sys.argv[1] == '--probe':
        probe(sys.argv[2])
    else:
        main(*sys.argv[1:3])
