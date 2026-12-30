#!/usr/bin/python3
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, child, until
from rig import Stage, quiet_config

LRC = '''[00:04.00]<00:04.00>Every <00:04.50>word <00:05.00>lights <00:05.50>up <00:06.00>now
[00:07.00]<00:07.00>This <00:07.40>line <00:07.80>is <00:08.20>much <00:08.60>too <00:09.00>long <00:09.40>for <00:09.80>the <00:10.20>little <00:10.60>bar, <00:11.00>so <00:11.40>it <00:11.80>glides <00:12.20>along
[00:13.50]
[00:18.50]A line without any timing of its own, just as long as the other one
[00:23.00]<00:23.00>غدا <00:23.60>نغني <00:24.20>معا
[00:26.00]'''
PROBE = '''
def _spots(s):
    p = s.pulse
    ok, r = p.compute_bounds(s.win)
    scene = p.current[1]
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps({'line': p.current[0], 'sings': bool(scene), 'next': scene and scene['next'],
        'now': p.tracker.lyric_time(), 'box': [r.get_x(), r.get_y(), r.get_width(), r.get_height()] if ok and p.get_mapped() else None}))
    os.replace(out + '.new', out)
    return True


_run = Bar.run
Bar.run = lambda s: GLib.timeout_add(60, _spots, s) and _run(s)
'''


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    more = json.loads(sys.argv[3]) if len(sys.argv) > 3 else {}
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        path = s.root/'widgets/bar.py'
        text, mark = path.read_text(), "if __name__ == '__main__':"
        assert text.count(mark) == 1
        path.write_text(text.replace(mark, PROBE + '\n\n' + mark))
        state = s.home/'.local/state/awm'
        state.mkdir(parents=True, exist_ok=True)
        (state/'panel.json').write_text(json.dumps(more))
        (s.tmp/'song.lrc').write_text(LRC)
        song = json.dumps(dict(title='Demo song', artist='Test crew', url=f'file://{s.tmp}/song.ogg', at=0))
        spots, sock = s.tmp/'spots.json', s.rt/'asciiwm-canvas-demo.bus'
        shown = lambda: json.loads(spots.read_text())
        try:
            with s.up():
                with child(['dbus-daemon', '--session', '--nofork', f'--address=unix:path={sock}'], s.env, log):
                    until(sock.is_socket, 'the bus')
                    s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} {s.root}/launch --bar')
                    until(spots.exists, 'the bar', 30)
                    time.sleep(2)
                    env = dict(s.env, DBUS_SESSION_BUS_ADDRESS=f'unix:path={sock}')
                    with child([sys.executable, HERE/'demo_player.py', song], env, log):
                        until(lambda: shown()['line'] == 'Demo song' and shown()['box'], 'the title before the first line', 25)
                        seen = {}

                        def look(name, at):
                            until(lambda: (shown()['now'] or 0) >= at, name, 30)
                            seen[name] = shown()
                            x, y, w, h = seen[name]['box']
                            left = (1440 - 1424) / 2
                            s.run('grim', '-g', f'{round(left + x)},{round(8 + y)} {round(w)}x{round(h)}', s.tmp/f'{name}.png')
                            if pictures:
                                (pictures/f'{name}.png').write_bytes((s.tmp/f'{name}.png').read_bytes())
                        for name, at in (('start', 4300), ('middle', 5300), ('long', 8000), ('glide', 11600), ('gap', 15500),
                                         ('plain', 19000), ('plain-end', 22300), ('rtl', 24000), ('over', 28000)):
                            look(name, at)
        except Exception:
            log.seek(0)
            print(log.read()[-2500:])
            raise
        want = dict(start='Every word lights up now', middle='Every word lights up now', gap='♪', rtl='غدا نغني معا', over='Demo song')
        for name, line in want.items():
            assert seen[name]['line'] == line, (name, seen[name])
        assert seen['long']['line'] == seen['glide']['line'] and seen['long']['line'].startswith('This line is'), seen['long']
        assert seen['middle']['next'].startswith('This line is') and seen['gap']['next'].startswith('A line without'), seen
        assert not seen['over']['sings'], seen['over']
        for a, b in (('start', 'middle'), ('long', 'glide'), ('plain', 'plain-end')):
            assert (s.tmp/f'{a}.png').read_bytes() != (s.tmp/f'{b}.png').read_bytes(), f'{a} and {b} look the same'
    print('Bar: lyrics word by word, long lines glide, gaps and the title around them OK')


if __name__ == '__main__':
    main()
