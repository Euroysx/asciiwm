#!/usr/bin/python3
"""How smooth is it here? Usage: pace.py ASCIIWM [--gpu] [--cores N] [--size WxH] [--scene NAME] [--plain]

Flies the camera over four terminals on a private desktop without a pause and
counts the frames that reach the screen. Without --gpu everything is drawn by the
processor, which stands in for a PC with no usable graphics card.
"""
import argparse
import os
from pathlib import Path
import re
from statistics import median
import subprocess as sp
import tempfile
import time

from check import until
from rig import Stage, quiet_config


def cpu(pid):
    fields = Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf('SC_CLK_TCK')


def measure(stage, awm, log, seconds, move):
    """Frames per second, the slowest twentieth of them, and processor use."""
    log.flush()
    start, used, begin = Path(log.name).stat().st_size, cpu(awm.pid), time.monotonic()
    n = 0
    while time.monotonic() - begin < seconds:
        if move:
            stage.camera(300 * (n % 40 - 20) / 20, 90 * (n % 26 - 13) / 13)
            n += 1
        time.sleep(.012)
    took = time.monotonic() - begin
    with open(log.name, 'rb') as f:
        f.seek(start)
        text = f.read().decode(errors='replace')
    # Only the canvas draws with EGL here, so its frames stand out in the protocol log.
    stamps = [1000 * (int(h) * 3600 + int(m) * 60 + float(s)) for h, m, s in
              re.findall(r'\[(\d+):(\d+):([\d.]+)\] \{[^}]*(?:egl|EGL)[^}]*\}\s+-> wl_surface#\d+\.commit', text)]
    gaps = sorted(b - a for a, b in zip(stamps, stamps[1:]) if b > a)
    late = gaps[int(len(gaps) * .95)] if gaps else 0
    return len(stamps) / took, median(gaps) if gaps else 0, late, 100 * (cpu(awm.pid) - used) / took


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('binary', type=Path)
    ap.add_argument('--gpu', action='store_true')
    ap.add_argument('--cores', type=int, default=0)
    ap.add_argument('--size', default='1920x1080')
    ap.add_argument('--scene', default='castle')
    ap.add_argument('--plain', action='store_true', help='no characters behind apps')
    ap.add_argument('--mhz', type=int)
    ap.add_argument('--hz', type=int, help='refresh rate of the test screen, 60 otherwise')
    ap.add_argument('--floor', type=float, default=0, help='fail below this many frames per second')
    args = ap.parse_args()
    if args.cores:
        os.sched_setaffinity(0, sorted(os.sched_getaffinity(0))[:args.cores])
    size = tuple(map(int, args.size.split('x')))

    def config(text):
        text = quiet_config(text)
        return text.replace('app_background = "ascii"', 'app_background = "plain"', 1) if args.plain else text
    with tempfile.TemporaryDirectory(prefix='awm-pace.', ignore_cleanup_errors=True) as tmp:
        with (Path(tmp)/'log').open('w+') as log:
            stage = Stage(Path(tmp), args.binary.resolve(), log, size=size, gpu=args.gpu)
            if not args.gpu:
                stage.env['LP_NUM_THREADS'] = str(args.cores or 4)
            stage.install(config)
            stage.env['WAYLAND_DEBUG'] = 'client'
            with stage.up(mhz=args.mhz) as awm:
                if args.hz:
                    sp.run(['swaymsg', '-s', next(stage.rt.glob('sway-ipc.*')), '--',
                            f'output HEADLESS-1 mode --custom {args.size}@{args.hz}Hz'], env=stage.env, check=True, stdout=log)
                    time.sleep(2)
                import json
                import socket
                ipc = socket.socket(socket.AF_UNIX)
                ipc.connect(stage.env['ASCIIWM_SOCKET'])
                reader = ipc.makefile()

                def camera(x, y):
                    ipc.sendall((json.dumps({'Camera': [x, y]}) + '\n').encode())
                    reader.readline()
                stage.camera = camera
                env = stage.inner()
                env.pop('WAYLAND_DEBUG', None)
                apps = [sp.Popen(['foot', '-a', 'demo', '-W', '110x36', 'sleep', '600'], env=env,
                                 stdout=log, stderr=log) for _ in range(4)]
                until(lambda: sum(w['app_id'] == 'demo' for w in stage.state()['windows']) == 4, 'windows', 30)
                w, h = size[0] // 2 + 20, size[1] // 2 + 20
                for i, win in enumerate(w for w in stage.state()['windows'] if w['app_id'] == 'demo'):
                    stage.msg('move', '--id', str(win['id']), str((i % 2 * 2 - 1) * w // 2), str((i // 2 * 2 - 1) * h // 2))
                time.sleep(2)
                kind = ('GPU' if args.gpu else 'no GPU') + (f', {args.cores} cores' if args.cores else '')
                print(f'{args.size}, {kind}, 4 terminals')
                rest = measure(stage, awm, log, 3, False)
                print(f'  at rest       {rest[0]:6.1f} frames/s, {rest[3]:5.1f}% of a core')
                for name, move, scene in (('flying', True, None), ('scene', False, args.scene), ('scene, flying', True, args.scene)):
                    if scene and scene != 'none':
                        stage.awm('bg', 'set', scene)
                        time.sleep(1.5)
                    fps, mid, late, use = measure(stage, awm, log, 5, move)
                    print(f'  {name:13} {fps:6.1f} frames/s, {mid:5.1f} ms, slowest 5% over {late:5.1f} ms, {use:5.1f}% of a core')
                    if move and args.floor:
                        assert fps >= args.floor, f'{name}: {fps:.1f} frames a second'
                for a in apps:
                    a.kill()


if __name__ == '__main__':
    main()
