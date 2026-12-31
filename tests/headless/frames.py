#!/usr/bin/python3
import json
import math
import os
from pathlib import Path
import struct
import sys
import tempfile
import threading
import time

import cairo

from arrange import probed
from check import HERE, child, until
from lyrics_window import tool
from rig import Stage, quiet_config

FIFO = "import os\nos.environ['AWM_PULSE_FIFO'] = %r\n"
BAR = '''
def _tell(s):
    p = s.pulse
    out = os.environ['SPOTS']
    Path(out + '.n').write_text(json.dumps(dict(line=p.current[0], shakes=p.shakes, glow=p.glow, deaf=p.frames.deaf, hears=bool(p.levels._session))))
    os.replace(out + '.n', out)
    return True


_run = Bar.run
Bar.run = lambda s: GLib.timeout_add(50, _tell, s) and _run(s)
'''
PANEL = '''
def _tell(s):
    import json
    b, a = s.controls['pulse_frames'], s.scroll.get_vadjustment()
    cx, cy = s.corner()

    def at(w):
        ok, r = w.compute_bounds(s.win)
        return [cx+r.get_x(), cy+r.get_y(), r.get_width(), r.get_height()] if ok and w.get_mapped() else None
    out = os.environ['PANEL']
    Path(out + '.n').write_text(json.dumps(dict(at=at(b), tab=at(s.controls['bar-music']), on=b.get_active(), works=b.get_sensitive(),
        need=a.get_upper(), have=a.get_page_size())))
    os.replace(out + '.n', out)
    return True


_run = Settings.run
Settings.run = lambda s: GLib.timeout_add(100, _tell, s) and _run(s)
'''


def drum(path, stop):
    fd, n, begun = os.open(path, os.O_RDWR | os.O_NONBLOCK), 0, time.monotonic()
    while not stop:
        out = bytearray()
        for i in range(882):
            t = (n + i) / 44100
            v = .6 * math.exp(-(t * 2 % 1) * 9) * math.sin(math.tau * 58 * t) + .1 * math.sin(math.tau * 330 * t)
            out += struct.pack('<hh', *(int(v * 30000),) * 2)
        n += 882
        try:
            os.write(fd, out)
        except BlockingIOError:
            pass
        time.sleep(max(0, begun + n / 44100 - time.monotonic()))
    os.close(fd)


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        pipe, stop = s.tmp/'bar.pcm', []
        os.mkfifo(pipe)
        probed(s.root/'widgets/bar.py', FIFO % str(pipe) + BAR)
        probed(s.root/'widgets/settings.py', PANEL)
        threading.Thread(target=drum, args=(pipe, stop), daemon=True).start()
        state = s.home/'.local/state/awm'
        state.mkdir(parents=True, exist_ok=True)
        prefs = state/'panel.json'
        prefs.write_text(json.dumps(dict(page='bar', pulse_spectrum=False)))
        drag = tool(s)
        song = json.dumps(dict(title='Little Bar', artist='AsciiWm demo', url=f'file://{s.tmp}/none.ogg', at=0))
        files = {k: s.tmp/f'{k}.json' for k in ('spots', 'panel')}
        read = lambda k: json.loads(files[k].read_text())
        sock = s.rt/'asciiwm-canvas-demo.bus'

        def frame(name):
            st = s.state()
            win = next(w for w in st['windows'] if w['title'] == name)
            cam, zoom, (w, h) = st['camera'], st['zoom'], win['size']
            x, y = 720 + (win['position'][0] - cam[0]) * zoom, 472 - (win['position'][1] - cam[1]) * zoom
            return round(x - w*zoom/2), round(y - h*zoom/2), round(w*zoom), round(30*zoom)

        def film(kind, name, count=14):
            x, y, w, h = frame(name)
            seen = set()
            for n in range(count):
                path = s.tmp/f'{kind}-{name}-{n:02}.png'
                s.run('grim', '-g', f'{x},{y} {w}x{h}', path)
                seen.add(bytes(cairo.ImageSurface.create_from_png(str(path)).get_data()))
                if pictures:
                    (pictures/path.name).write_bytes(path.read_bytes())
                time.sleep(.045)
            return len(seen)

        def look(kind, moves):
            for name in ('Alpha', 'Beta'):
                got = film(kind, name)
                assert got > 6 if moves else got == 1, f'{kind}: {got} different pictures of {name}'

        def press(name):
            x, y, w, h = read('panel')[name]
            drag(f'click:{round(x + w/2)},{round(y + h/2)}')

        def flip(want):
            press('at')
            until(lambda: json.loads(prefs.read_text()).get('pulse_frames') is want and read('panel')['on'] is want, f'a click turns it {want}')
        try:
            with s.up():
                with child(['dbus-daemon', '--session', '--nofork', f'--address=unix:path={sock}'], s.env, log):
                    until(sock.is_socket, 'the bus')
                    env = f'env AWM_ROOT={s.root} ' + ' '.join(f'{k.upper()}={v}' for k, v in files.items())
                    for name, x in (('Alpha', -400), ('Beta', 400)):
                        s.msg('action', 'exec', f'foot -T {name} -W 80x20 -o cursor.blink=no -o locked-title=yes sleep 900')
                        until(lambda: any(w['title'] == name for w in s.state()['windows']), name, 20)
                        time.sleep(.5)
                        win = next(w for w in s.state()['windows'] if w['title'] == name)
                        s.msg('move', '--id', str(win['id']), str(x), '-250')
                    s.msg('camera', '0', '0')
                    s.msg('action', 'exec', f'{env} {s.root}/launch --bar')
                    until(files['spots'].exists, 'the bar', 30)
                    drag('click:720,80')
                    time.sleep(2)
                    look('silent', False)
                    with child([sys.executable, HERE/'demo_player.py', song], dict(s.env, DBUS_SESSION_BUS_ADDRESS=f'unix:path={sock}'), log):
                        until(lambda: read('spots')['shakes'] or read('spots')['deaf'], 'music reaches the bar', 25)
                        time.sleep(1)
                        assert not read('spots')['glow'], read('spots')
                        look('on', True)
                        if pictures:
                            s.run('grim', pictures/'desktop.png')
                        s.msg('action', 'exec', f'{env} {s.root}/awmw toggle settings')
                        until(files['panel'].exists, 'the settings', 20)
                        time.sleep(1.5)
                        press('tab')
                        until(lambda: read('panel')['at'], 'the music page')
                        time.sleep(1)
                        got = read('panel')
                        assert got['on'] and got['works'], got
                        print('music page: needs', got['need'], 'has', got['have'])
                        if pictures:
                            s.run('grim', pictures/'settings.png')
                        flip(False)
                        until(lambda: not read('spots')['hears'], 'it stops listening')
                        time.sleep(1.2)
                        look('off', False)
                        flip(True)
                        s.msg('action', 'exec', f'{s.root}/awmw toggle settings')
                        until(lambda: read('spots')['shakes'], 'it listens again')
                        time.sleep(1)
                        look('again', True)
                        config = s.root/'config.toml'
                        text = config.read_text()
                        assert 'title_bar_glow = "' in text
                        config.write_text('\n'.join('title_bar_glow = "none"' if line.startswith('title_bar_glow') else line for line in text.split('\n')))
                        s.msg('action', 'reload-config')
                        time.sleep(1.5)
                        look('without-mouse', True)
                        prefs.write_text(json.dumps(dict(json.loads(prefs.read_text()), pulse_reduce=True)))
                        until(lambda: not read('spots')['hears'], 'Reduce motion keeps them still')
                        time.sleep(1.2)
                        look('reduced', False)
        except Exception:
            log.seek(0)
            print(log.read()[-3500:])
            raise
        finally:
            stop.append(True)
        log.seek(0)
        said = log.read() + ''.join(p.read_text() for p in (state/'widgets').glob('*.log'))
        assert 'Traceback' not in said, said[said.index('Traceback'):][:3000]
    print('Window titles: light up on the beat, with or without the mouse glow, and a click in Settings stops them OK')


if __name__ == '__main__':
    main()
