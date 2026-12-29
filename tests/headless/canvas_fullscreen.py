import json
import os
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

HERE = Path(__file__).resolve()


def probe(out):
    if 'libgtk4-layer-shell' not in os.getenv('LD_PRELOAD', ''):
        os.environ['LD_PRELOAD'] = 'libgtk4-layer-shell.so.0'
        os.execv(sys.executable, [sys.executable, *sys.argv])
    path = Path(os.environ['AWM_ROOT'])/'widgets/bar.py'
    g = {'__name__': 'bar', '__file__': str(path)}
    exec(compile(path.read_text(), str(path), 'exec'), g)
    g['GLib'].set_prgname(g['NAME'])
    g['Gtk'].init()
    bar = g['Bar']()
    button = bar.kit['fullscreen']

    def note():
        if not button.get_visible():
            out.unlink(missing_ok=True)
            return True
        ok, b = button.compute_bounds(bar.win)
        if ok and button.get_mapped() and b.get_width() > 0:
            x, y = bar.corner()
            point = round(x + b.get_x() + b.get_width()/2), round(y + b.get_y() + b.get_height()/2)
            out.with_suffix('.new').write_text(json.dumps(point))
            out.with_suffix('.new').replace(out)
        return True
    g['GLib'].timeout_add(120, note)
    bar.run()


def main(binary, pictures=None):
    from check import until, verify_peer
    from rig import Stage, quiet_config
    with tempfile.TemporaryDirectory(prefix='awm-fs.', ignore_cleanup_errors=True) as td:
        tmp = Path(td)
        with open(Path(pictures)/'canvas.log' if pictures else tmp/'log', 'w') as log:
            s = Stage(tmp, Path(binary).resolve(), log, size=(1440, 944))
            s.install(quiet_config)
            for mode, name in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
                s.run('wayland-scanner', mode, HERE.parent/'seat.xml', name)
            s.run('cc', '-I.', HERE.parent/'drag.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'drag')
            with s.up():
                sway = next(s.rt.glob('sway-ipc.*.sock'))

                def canvas():
                    nodes = [json.loads(s.run('swaymsg', '-s', sway, '-t', 'get_tree', '-r'))]
                    for node in nodes:
                        if node.get('app_id') == 'io.github.euroysx.AsciiWm':
                            return node
                        nodes.extend(node['nodes'] + node['floating_nodes'])
                    return None

                def key(name):
                    sp.run(['wtype', '-M', 'alt', '-s', '60', '-k', name, '-s', '60', '-m', 'alt'],
                           env=s.inner(), check=True, timeout=5)

                def check(full):
                    def settled():
                        node = canvas()
                        rect = node['rect']
                        size = (rect['width'], rect['height'])
                        return (bool(node['fullscreen_mode']) == full and (size == s.size if full else rect == initial)
                                and tuple(s.state()['outputs'][0]['size']) == size)
                    until(settled, f'host fullscreen = {full}', 5)
                    print('host fullscreen:', full, canvas()['rect'], flush=True)

                def picture(name):
                    if pictures:
                        s.run('grim', Path(pictures)/(name+'.png'))

                bindings = json.loads(s.msg('--json', 'bindings'))['Ok']['Bindings']['keys']
                assert any(k['trigger'].lower() == 'alt+f11' and k['action'] == 'toggle-canvas-fullscreen' for k in bindings)
                until(lambda: (node := canvas()) and node['rect']['width'] == s.size[0]
                      and tuple(s.state()['outputs'][0]['size']) == s.size, 'initial host window')
                s.run('swaymsg', '-s', sway, '[app_id="[.]AsciiWm$"] resize set 950 640')
                until(lambda: canvas()['rect']['width'] == 950 and s.state()['outputs'][0]['size'] == [950, 640],
                      'smaller host window')
                time.sleep(.4)
                initial = canvas()['rect']
                key('F11')
                check(True)
                assert not s.state()['fullscreen']
                key('F11')
                check(False)
                assert canvas()['rect'] == initial
                key('F11')
                check(True)
                s.open(f'{s.root}/launch --welcome', 'awm-guide')
                point = tmp/'point.json'
                s.msg('action', 'exec', f'env AWM_ROOT={s.root} /usr/bin/python3 {HERE} --probe {point}')
                until(point.exists, 'fullscreen button')
                panel = s.home/'.local/state/awm/panel.json'
                previous = panel.read_text() if panel.exists() else '{}'
                panel.parent.mkdir(parents=True, exist_ok=True)
                panel.write_text(json.dumps({**json.loads(previous), 'bar_hide': ['fullscreen']}))
                until(lambda: not point.exists(), 'fullscreen button hidden')
                panel.write_text(previous)
                until(point.exists, 'fullscreen button restored')
                time.sleep(1)
                picture('canvas-guide')
                x, y = json.loads(point.read_text())
                print('click at', x, y, flush=True)
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.connect(str(s.rt/'wayland-1'))
                    verify_peer(sock, s.sway.pid)
                    sp.run([tmp/'drag', str(sock.fileno()), f'click:{x},{y}'], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=10)
                check(False)
                key('F11')
                check(True)
                wid = s.open('foot --app-id=fs-check', 'fs-check')
                s.msg('focus', '--id', str(wid))
                key('f')
                until(lambda: s.state()['fullscreen'], 'app fullscreen')
                inner = s.state()['fullscreen']
                key('F11')
                check(False)
                assert inner == s.state()['fullscreen']
                key('f')
                until(lambda: not s.state()['fullscreen'], 'app restored')
                check(False)
                key('F11')
                check(True)
                s.open(f'{s.root}/launch alt+slash', 'awm-keysheet')
                time.sleep(1)
                picture('canvas-keys')
                print('PASS: canvas, restore, bar, app fullscreen isolation and keyboard sheet')


if __name__ == '__main__':
    if sys.argv[1] == '--probe':
        probe(Path(sys.argv[2]))
    else:
        main(*sys.argv[1:])
