#!/usr/bin/python3
import json
import math
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

import cairo

from check import HERE, REPO, child, until, verify_peer
from rig import Stage, quiet_config

sys.path.insert(0, str(REPO/'lib'))
import awmlib as dl  # noqa: E402

SIZE = 1440, 944


def timed(at, end, words):
    words, t = words.split(' '), at
    total, out = sum(len(w) + 1 for w in words), f'[00:{at:05.2f}]'
    for n, w in enumerate(words):
        out += f'<00:{t:05.2f}>{w}' + (' ' if n < len(words) - 1 else '')
        t += (end - at) * (len(w) + 1) / total
    return out


LRC = '\n'.join((timed(6, 9, 'I left my windows in the dark'), timed(10, 13, 'and every letter found a spark'),
                 timed(14, 19, 'now the whole wide canvas hums along with me until the morning comes'), '[00:20.00]',
                 '[00:25.00]a line without any timing of its own', timed(29, 32, 'غدا نغني معا'),
                 timed(33, 36, '七色の 文字が 歌う'), timed(37, 40, 'so sing it slow, sing it loud'),
                 timed(41, 44, 'one little bar above the clouds'), '[00:46.00]'))
WINDOW = '''
def _spots():
    import json
    import os
    from pathlib import Path
    s = Song.live
    g = s.stage
    ok, b = g.compute_bounds(s.card.win)
    out = os.environ['WORDS']
    Path(out + '.n').write_text(json.dumps(dict(now=g.now, clock=s.tracker.lyric_time(), rows=[r.line for r in g.rows], ticks=g.count,
        shown=g.shown, stage=[b.get_x(), b.get_y(), b.get_width(), b.get_height()], accent=g.accent, ready=len(g.sprites),
        style=g.name, pick=(lambda b: [b.get_x(), b.get_y(), b.get_width(), b.get_height()])(s.worn.compute_bounds(s.card.win)[1]),
        page=s.pages.get_visible_child_name(), size=[s.card.win.get_width(), s.card.win.get_height()])))
    os.replace(out + '.n', out)
    return True


_draw = Stage.draw
_init = Song.__init__
Stage.count = 0


def _counted(s, *a):
    s.count += 1
    _draw(s, *a)


def _kept(s):
    Song.live = s
    _init(s)
    GLib.timeout_add(100, _spots)


Stage.draw, Song.__init__ = _counted, _kept
'''
BAR = '''
def _spots(s):
    ok, r = s.pulse.compute_bounds(s.win)
    ok2, k = s.media_ring.compute_bounds(s.win)
    out = os.environ['SPOTS']
    Path(out + '.n').write_text(json.dumps(dict(words=[r.get_x(), r.get_y(), r.get_width(), r.get_height()] if ok and s.pulse.get_mapped() else None,
        ring=[k.get_x(), k.get_y(), k.get_width(), k.get_height()] if ok2 else None)))
    os.replace(out + '.n', out)
    return True


_run = Bar.run
Bar.run = lambda s: GLib.timeout_add(200, _spots, s) and _run(s)
'''


def cover(path):
    s = cairo.ImageSurface(cairo.FORMAT_RGB24, 640, 640)
    cr = cairo.Context(s)
    sky = cairo.LinearGradient(0, 0, 0, 640)
    for at, colour in ((0, (.12, .05, .3)), (.55, (.85, .25, .45)), (.75, (1, .62, .3))):
        sky.add_color_stop_rgb(at, *colour)
    cr.set_source(sky)
    cr.paint()
    cr.set_source_rgb(1, .86, .5)
    cr.arc(320, 380, 120, 0, math.tau)
    cr.fill()
    for base, tall, colour in ((430, 90, (.35, .1, .35)), (510, 70, (.16, .05, .22))):
        cr.set_source_rgb(*colour)
        cr.move_to(0, 640)
        for x in range(0, 641, 8):
            cr.line_to(x, base - tall * math.sin(x / 70 + base) * .5 - tall * .3 * math.sin(x / 31))
        cr.line_to(640, 640)
        cr.fill()
    s.write_to_png(str(path))


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    more = json.loads(sys.argv[3]) if len(sys.argv) > 3 else {}
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=SIZE)
        s.install(quiet_config)
        for name, probe in (('bar', BAR), ('lyrics', WINDOW)):
            path = s.root/f'widgets/{name}.py'
            text, mark = path.read_text(), "if __name__ == '__main__':"
            assert text.count(mark) == 1
            path.write_text(text.replace(mark, probe + '\n\n' + mark))
        state = s.home/'.local/state/awm'
        state.mkdir(parents=True, exist_ok=True)
        (state/'panel.json').write_text(json.dumps(more))
        (s.tmp/'song.lrc').write_text(LRC)
        cover(s.tmp/'cover.png')
        drag = tool(s)
        song = json.dumps(dict(title='Little Bar', artist='AsciiWm demo', url=f'file://{s.tmp}/song.ogg', at=0,
                               cover=f'file://{s.tmp}/cover.png'))
        spots, words, sock = s.tmp/'spots.json', s.tmp/'words.json', s.rt/'asciiwm-canvas-demo.bus'
        bar, seen = lambda: json.loads(spots.read_text()), lambda: json.loads(words.read_text())
        window = lambda: next((w for w in s.state()['windows'] if w['app_id'] == 'awm-lyrics'), None)

        def shoot(name):
            s.run('grim', s.tmp/f'{name}.png')
            if pictures:
                (pictures/f'{name}.png').write_bytes((s.tmp/f'{name}.png').read_bytes())
        try:
            with s.up():
                with child(['dbus-daemon', '--session', '--nofork', f'--address=unix:path={sock}'], s.env, log):
                    until(sock.is_socket, 'the bus')
                    s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} WORDS={words} {s.root}/launch --bar')
                    until(spots.exists, 'the bar', 30)
                    time.sleep(2)
                    env = dict(s.env, DBUS_SESSION_BUS_ADDRESS=f'unix:path={sock}')
                    with child([sys.executable, HERE/'demo_player.py', song], env, log):
                        until(lambda: bar()['words'], 'lyrics on the bar', 25)
                        time.sleep(.6)
                        x, y, w, h = bar()['words']
                        left = (SIZE[0] - 1424) / 2
                        drag(f'click:{round(left + x + w/2)},{round(8 + y + h/2)}')
                        until(lambda: window() and words.exists(), 'a click on the lyrics opens the window', 15)
                        until(lambda: seen()['page'] == 'stage' and seen()['accent'] != '#86e0d1', 'the words and the colour of the cover', 15)
                        got = seen()
                        assert got['rows'][0] == '' and got['rows'][1] == 'I left my windows in the dark', got['rows']

                        def wait(ms, name):
                            until(lambda: (seen()['clock'] or 0) >= ms, name, 45)
                            shoot(name)
                        for at, name in ((5000, 'intro'), (7800, 'word'), (10150, 'change'), (11800, 'second'), (17600, 'long'),
                                         (22800, 'gap'), (26500, 'plain'), (31000, 'rtl'), (35000, 'cjk')):
                            wait(at, name)
                        busy = seen()
                        time.sleep(2)
                        print('drawn per second:', round((seen()['ticks'] - busy['ticks']) / 2))

                        def place():
                            win = window()
                            st = s.state()
                            cam, zoom = st['camera'], st['zoom']
                            return (SIZE[0]/2 + (win['position'][0] - cam[0]) * zoom - got['size'][0]/2,
                                    SIZE[1]/2 - (win['position'][1] - cam[1]) * zoom - got['size'][1]/2)
                        ox, oy = place()
                        now = seen()
                        sx, sy, sw, _sh = now['stage']
                        target = next(i for i, top, _b in now['shown'] if i == now['now'] + 1)
                        _i, top, bottom = next(r for r in now['shown'] if r[0] == target)
                        drag(f'click:{round(ox + sx + sw*.3)},{round(oy + sy + (top + bottom)/2)}')
                        until(lambda: seen()['now'] == target, 'a click on a line jumps there', 8)
                        shoot('jumped')
                        px, py, pw, ph = seen()['pick']
                        for name in [*list(dl.LYRIC_STYLES)[1:], 'blocks']:
                            drag(f'click:{round(ox + px + pw/2)},{round(oy + py + ph/2)}')
                            until(lambda: seen()['style'] == name, f'the style {name}', 5)
                            time.sleep(.7)
                            assert seen()['shown'], name
                            shoot('style-' + name)
                        until(lambda: json.loads((state/'panel.json').read_text()).get('pulse_style') == 'blocks', 'the style is kept', 5)
                        drag(f'click:{round(left + x + w/2)},{round(8 + y + h/2)}')
                        until(lambda: not window(), 'a second click closes it', 10)
        except Exception:
            log.seek(0)
            print(log.read()[-3500:])
            extra = state/'widgets/lyrics.log'
            print(extra.read_text()[-3000:] if extra.exists() else 'no window log')
            raise
        said = (state/'widgets/lyrics.log').read_text()
        assert 'Traceback' not in said and 'CRITICAL' not in said, said[-3000:]
    print('Lyrics window: opens from the bar, sings, jumps to a clicked line, changes its style and closes OK')


def tool(s):
    for mode, out in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/out)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')

    def drag(what):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'drag', str(sock.fileno()), what], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=20)
    return drag


if __name__ == '__main__':
    main()
