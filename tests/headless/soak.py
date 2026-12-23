#!/usr/bin/python3
"""Hours of use in a few minutes, watching for leaks. Usage: soak.py INFINITYCASTLEWM [ROUNDS]

Every round opens, moves, zooms to and closes windows and cards. Memory and open
files must level off, and nothing may crash or be left behind.
"""
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

from check import until
from rig import Stage, quiet_config


def usage(pid):
    rss = int(next(l for l in Path(f'/proc/{pid}/status').read_text().splitlines() if l.startswith('VmRSS')).split()[1])
    return rss / 1024, len(list(Path(f'/proc/{pid}/fd').iterdir()))


def exercise(tmp, binary, log, rounds):
    stage = Stage(tmp, binary, log, gpu=any(Path('/dev/dri').glob('renderD*')))
    stage.install(quiet_config)
    seen = []
    with stage.up(mhz=144000) as castle:
        stage.castle('bg', 'set', 'sakura')
        bar = sp.Popen([stage.root/'launch', '--bar'], env=stage.inner(), stdout=log, stderr=log)
        until(lambda: 'castlewm-bar' in stage.state()['layers'], 'bar', 15)
        for i in range(rounds):
            apps = [sp.Popen(['foot', '-a', 'demo', '-T', f'S{n}', 'sleep', '600'], env=stage.inner(), stdout=log, stderr=log)
                    for n in range(6)]
            until(lambda: sum(w['app_id'] == 'demo' for w in stage.state()['windows']) == 6, 'windows open', 15)
            for n, w in enumerate(w for w in stage.state()['windows'] if w['app_id'] == 'demo'):
                stage.msg('move', '--id', str(w['id']), str(1500 * (n % 3)), str(-1100 * (n // 3)))
            for name in ('calc', 'todo'):
                stage.msg('action', 'exec', f'{stage.root}/castlew open {name}')
            for zoom in ('.1', '1', '.3', '1.5', '.5'):
                stage.msg('camera', str(500 * n), '0')
                stage.msg('zoom', zoom)
                time.sleep(.12)
            for name in ('mission', 'settings'):
                for _ in range(2):  # open, then close half way through its entrance
                    stage.msg('action', 'exec', f'{stage.root}/castlew toggle {name}')
                    time.sleep(.45)
            stage.castle('bg', 'set', ('torii', 'ink', 'sakura')[i % 3])
            for a in apps:
                a.kill()
                a.wait()
            for name in ('calc', 'todo'):
                stage.castle('widgets', 'close', name, ok=False)
            until(lambda: not any(w['app_id'] == 'demo' for w in stage.state()['windows']), 'windows close')
            assert castle.poll() is None and bar.poll() is None, f'something ended in round {i}'
            seen.append(usage(castle.pid))
            if i % 5 == 0:
                print(f'round {i:3}: canvas {seen[-1][0]:.0f} MB, {seen[-1][1]} files; bar {usage(bar.pid)[0]:.0f} MB', flush=True)
    half = seen[len(seen) // 2:]
    grew, files = half[-1][0] - half[0][0], half[-1][1] - half[0][1]
    print(f'second half: {grew:+.1f} MB, {files:+} open files')
    assert grew < 25 and files < 12, 'the canvas keeps growing'
    text = Path(log.name).read_text(errors='replace')
    assert 'Traceback' not in text and 'panicked' not in text, text[text.find('Traceback'):][:1500]
    print(f'Soak: {rounds} rounds, no crash, no traceback, no leak OK')


def main():
    with tempfile.TemporaryDirectory(prefix='castle-soak.', ignore_cleanup_errors=True) as tmp:
        with (Path(tmp)/'log').open('w+') as log:
            exercise(Path(tmp), Path(sys.argv[1]).resolve(), log, int((sys.argv[2:] or [30])[0]))


if __name__ == '__main__':
    main()
