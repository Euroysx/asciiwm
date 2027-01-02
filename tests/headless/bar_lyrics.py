#!/usr/bin/python3
import array
import json
import math
import os
from pathlib import Path
import sys
import tempfile
import threading
import time

from check import HERE, child, until
from lyrics import LRC, PROBE
from rig import Stage, quiet_config

STYLES = 'sweep', 'word', 'type', 'wave', 'neon', 'rain', 'flap', 'ball', 'beat', 'glitch', 'decode', 'fire', 'spot', 'rainbow', 'munch'
TIMES = 4060, 4300, 4650, 5250, 6200, 7300, 8700, 11500, 18700, 19600, 23800
LINES = {4: 'Every word lights up now', 5: 'Every word lights up now', 7: 'This line is', 11: 'This line is',
         18: 'A line without', 19: 'A line without', 23: 'غدا نغني معا'}


def play(path, over):
    fd = os.open(path, os.O_WRONLY)
    n, step = 0, 1764
    begun = time.monotonic()
    try:
        while not over.is_set():
            out = array.array('h')
            for i in range(n, n + step):
                t = i / 44100
                kick = math.exp(-9 * (t % .5)) * math.sin(2 * math.pi * 62 * t)
                lead = .12 * math.sin(2 * math.pi * (900 + 500 * math.sin(3 * t)) * t)
                v = int(21000 * (.8 * kick + lead))
                out.extend((v, v))
            os.write(fd, out.tobytes())
            n += step
            time.sleep(max(0, begun + n / 44100 - time.monotonic()))
    except BrokenPipeError:
        pass
    finally:
        os.close(fd)


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    styles = sys.argv[3].split(',') if len(sys.argv) > 3 else STYLES
    more = json.loads(sys.argv[4]) if len(sys.argv) > 4 else {}
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        path, mark = s.root/'widgets/bar.py', "if __name__ == '__main__':"
        text = path.read_text()
        assert text.count(mark) == 1
        path.write_text(text.replace(mark, PROBE + '\n\n' + mark))
        state = s.home/'.local/state/awm'
        state.mkdir(parents=True, exist_ok=True)
        (s.tmp/'song.lrc').write_text(LRC)
        song = json.dumps(dict(title='Demo song', artist='Test crew', url=f'file://{s.tmp}/song.ogg', at=2.6))
        spots, sock, fifo = s.tmp/'spots.json', s.rt/'asciiwm-canvas-demo.bus', s.tmp/'audio'
        os.mkfifo(fifo, 0o600)
        over = threading.Event()
        hold = os.open(fifo, os.O_RDWR)
        threading.Thread(target=play, args=(fifo, over), daemon=True).start()
        shown = lambda: json.loads(spots.read_text())

        def wear(name):
            new = state/'panel.new'
            new.write_text(json.dumps({'pulse_bar_style': name, **more}))
            new.replace(state/'panel.json')
        wear(styles[0])
        try:
            with s.up(), child(['dbus-daemon', '--session', '--nofork', f'--address=unix:path={sock}'], s.env, log):
                until(sock.is_socket, 'the bus')
                s.msg('action', 'exec', f'env AWM_PULSE_FIFO={fifo} AWM_ROOT={s.root} SPOTS={spots} {s.root}/launch --bar')
                until(spots.exists, 'the bar', 30)
                time.sleep(2)
                env = dict(s.env, DBUS_SESSION_BUS_ADDRESS=f'unix:path={sock}')
                for name in styles:
                    wear(name)
                    time.sleep(.5)
                    with child([sys.executable, HERE/'demo_player.py', song], env, log):
                        until(lambda: shown()['line'] == 'Demo song' and shown()['box'], 'the title before the first line', 25)
                        frames = []
                        for at in TIMES:
                            until(lambda: (shown()['now'] or 0) >= at, f'{name} {at}', 30)
                            got = shown()
                            x, y, w, h = got['box']
                            file = s.tmp/f'{name}-{at:05}.png'
                            s.run('grim', '-g', f'{round(8 + x)},{round(8 + y)} {round(w)}x{round(h)}', file)
                            frames.append(file.read_bytes())
                            if pictures:
                                (pictures/file.name).write_bytes(frames[-1])
                            if at // 1000 in LINES:
                                assert got['line'].startswith(LINES[at // 1000]), (name, at, got)
                        assert len(set(frames[:5])) >= 4, f'{name} does not move'
                    until(lambda: not shown()['box'], 'the player is gone', 15)
            log.seek(0)
            said = log.read()
            assert 'Traceback' not in said, said[said.index('Traceback'):][:2500]
        except Exception:
            log.seek(0)
            print(log.read()[-2500:])
            raise
        finally:
            over.set()
            os.close(hold)
    print(f'Bar: {len(styles)} lyric styles sing, glide and draw right-to-left lines OK')


if __name__ == '__main__':
    main()
