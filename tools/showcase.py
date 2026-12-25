#!/usr/bin/python3
"""Film the scenes on a private desktop: tools/showcase.py ASCIIWM OUTDIR [hero|mouse|change|bar|lock|install]

hero    one take: the tour flies through four places while the scene behind them changes
mouse   one clip per scene while a scripted mouse moves over it
change  one take: apps stay open while the scene behind them changes
bar     the mouse passes the status bar and two title bars
lock    the screen locks over open windows, refuses a wrong password and opens for the right one
install ./setup.sh in a terminal, from an empty home folder; needs bwrap and takes minutes

The mouse, the home folder and every window belong to a throwaway Sway. Nothing
is drawn over the films, so what they show is what the canvas showed.
"""
import json
import math
import os
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

import demo
from check import HERE, until, verify_peer
import lock
from rig import Stage, quiet_config

SIZE = (1280, 720)
MOUSE = ['whale', 'dragon', 'spider', 'ufo', 'koi', 'matrix', 'eye', 'kraken', 'titan', 'angler']
CHANGE = ['ufo', 'whale', 'eye', 'koi', 'dragon', 'matrix', 'kraken', 'titan']
HERO = ['dragon', 'titan', 'koi', 'kraken', 'eye']
# Along the bar and back, then over both title bars: parts of a 1280x720 screen.
BAR = [(.04, .040), (.22, .034), (.42, .046), (.62, .036), (.80, .046), (.96, .036), (.90, .20), (.72, .222), (.56, .214),
       (.44, .222), (.26, .214), (.08, .222), (.12, .10), (.30, .044), (.52, .040)]
# Stops the mouse passes, as parts of the screen. The curve between them is smooth.
PATHS = {
    'whale': [(.74, .34), (.86, .56), (.62, .74), (.34, .60), (.28, .32), (.52, .22), (.76, .36)],
    'spider': [(.60, .40), (.80, .24), (.86, .62), (.58, .80), (.30, .64), (.36, .30), (.62, .44)],
    'ufo': [(.24, .34), (.40, .42), (.40, .42), (.62, .34), (.80, .42), (.80, .42), (.56, .28)],
    'matrix': [(.50, .50), (.74, .34), (.80, .66), (.50, .76), (.22, .60), (.28, .28), (.54, .46)],
    'kraken': [(.62, .34), (.82, .30), (.72, .56), (.46, .44), (.26, .28), (.40, .18), (.64, .30)],
    'titan': [(.50, .62), (.20, .40), (.36, .18), (.70, .16), (.86, .48), (.62, .56), (.46, .42)],
    'angler': [(.44, .52), (.50, .55), (.54, .52), (.68, .42), (.52, .58), (.36, .46), (.48, .54)],
    'owl': [(.50, .50), (.16, .28), (.30, .78), (.62, .86), (.86, .52), (.74, .16), (.50, .50)],
    'dragon': [(.62, .50), (.84, .30), (.66, .16), (.36, .30), (.24, .62), (.46, .80), (.62, .50)],
    'skull': [(.50, .45), (.12, .40), (.30, .85), (.70, .80), (.92, .35), (.60, .12), (.50, .45)],
    'letters': [(.05, .30), (.28, .52), (.46, .40), (.64, .60), (.90, .44), (.97, .80), (.97, .88)],
    'eye': [(.50, .50), (.08, .50), (.30, .10), (.75, .14), (.94, .55), (.60, .92), (.50, .50)],
    'lighthouse': [(.55, .40), (.88, .26), (.74, .62), (.40, .72), (.30, .20), (.70, .12), (.55, .40)],
    'kaiju': [(.70, .30), (.90, .20), (.80, .62), (.55, .50), (.30, .16), (.62, .12), (.86, .40)],
    'clash': [(.50, .50), (.30, .44), (.72, .52), (.24, .58), (.80, .42), (.36, .50), (.50, .50)],
    'koi': [(.20, .30), (.44, .24), (.74, .34), (.80, .66), (.52, .78), (.24, .64), (.34, .40)],
    'jelly': [(.50, .60), (.26, .44), (.40, .20), (.70, .26), (.84, .60), (.58, .82), (.36, .60)],
}
WANDER = [(.62, .42), (.80, .28), (.90, .60), (.66, .86), (.36, .90), (.12, .70), (.08, .30), (.36, .10), (.66, .14),
          (.92, .30), (.86, .74), (.58, .90), (.62, .42)]


def curve(stops, seconds, size, rate=120):
    """Lines of "ms x y" along a Catmull-Rom curve that starts and ends softly."""
    last, out = len(stops) - 1, []
    for n in range(int(seconds * rate) + 1):
        t = n / (seconds * rate)
        at = (.75 * t + .25 * (.5 - .5 * math.cos(math.pi * t))) * last
        i = min(int(at), last - 1)
        u = at - i
        p = [stops[max(0, min(last, i + k))] for k in (-1, 0, 1, 2)]
        x, y = (.5 * (2 * b + (c - a) * u + (2 * a - 5 * b + 4 * c - d) * u * u + (3 * b - a - 3 * c + d) * u ** 3)
                for a, b, c, d in zip(*p))
        out.append(f'{round(n * 1000 / rate)} {round(x * size[0])} {round(y * size[1])}\n')
    return ''.join(out)


class Film:
    def __init__(self, stage, out):
        self.s, self.out = stage, out
        for args in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
            stage.run('wayland-scanner', args[0], HERE/'seat.xml', args[1])
        stage.run('cc', '-I.', demo.REPO/'tools/glide.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'glide')

    def glide(self, stops, seconds):
        """Start the mouse; the returned function waits for it to finish."""
        sock = socket.socket(socket.AF_UNIX)
        sock.connect(str(self.s.rt/'wayland-1'))
        verify_peer(sock, self.s.sway.pid)
        w, h = self.s.size
        proc = sp.Popen([self.s.tmp/'glide', str(sock.fileno()), str(w), str(h)], stdin=sp.PIPE, text=True,
                        env=self.s.env, pass_fds=(sock.fileno(),))
        sock.close()
        proc.stdin.write(curve(stops, seconds, (w, h)))
        proc.stdin.close()

        def done():
            if proc.wait(timeout=seconds + 10):
                raise RuntimeError(f'the mouse stopped early ({proc.returncode})')
        return done

    def scene(self, name):
        self.s.awm('bg', 'set', name)
        layer = demo_layers()[name]
        until(lambda: layer in self.s.state()['layers'], name + ' scene', 15)

    def record(self, name, seconds):
        proc = sp.Popen([self.s.root/'awm', 'record', self.out/f'{name}.mp4', '--fps', '30', '--seconds', str(seconds)],
                        env=self.s.env, stdout=sp.PIPE, stderr=sp.STDOUT, text=True)
        proc.stdout.readline()                      # "recording ...": the first frame is next

        def done():
            text = proc.communicate(timeout=seconds + 60)[0]
            print(text.strip().splitlines()[-1])
            if proc.returncode:
                raise RuntimeError(text)
        return done

    def mouse(self, seconds=5.0):
        for name in MOUSE:
            self.scene(name)
            self.glide([PATHS[name][0]] * 2, .3)()
            time.sleep(1.5)
            filmed = self.record(name, seconds)
            self.glide(PATHS[name], seconds)()
            filmed()

    def hero(self, seconds=15.0):
        d, s = demo.Demo(self.s), self.s
        code = demo.write(s.home/'canvas/flight.py', (demo.REPO/'lib/tour.py').read_text())
        demo.write(s.home/'.vimrc', 'syntax on\nset number noshowmode laststatus=0 noruler\ncolorscheme habamax\n'
                                    'hi Normal ctermbg=NONE guibg=NONE\n')
        demo.write(s.home/'.local/state/awm/todo.json', json.dumps([
            dict(id=i, text=t, done=i < 3) for i, t in enumerate(['Zoom out until it makes sense', 'Name the places', 'Film the tour', 'Go outside'], 1)]))
        life = ('av://lavfi:life=s=200x160:mold=12:r=20:ratio=0.12:seed=7:death_color=0x2b4a7a:life_color=0x86e0d1,'
                'scale=400:320:flags=neighbor')
        # Two windows to a place, one on each side: the middle belongs to whoever lives behind them.
        x, y, side = 0, 0, 500
        d.at(s.open(demo.term('flight.py', f'exec vim +118 {code}', (400, 400)), 'term'), x-side, y)
        d.at(s.open(demo.term('notes', 'printf "\\n  do not look behind the windows\\n"; exec sleep 9999', (400, 260)), 'term'), x+side, y+60)
        d.sign('BUILD', x, y-330, 150)
        x, y = 2500, 100
        d.widget('todo', x-side, y)
        d.widget('calendar', x+side, y)
        d.sign('PLAN', x, y-330, 150)
        x, y = 100, -1500
        d.at(s.open(f'mpv --no-config --osc=no --ao=null --vo=wlshm --title=Life {life}', 'mpv', 25), x-side, y)
        d.widget('stopwatch', x+side, y)
        d.sign('PLAY', x, y-330, 150)
        x, y = 2500, -1400
        d.widget('sysmon', x-side, y)
        d.widget('world', x+side, y)
        d.sign('WATCH', x, y-330, 150)
        s.awm('sign', '--restore')
        until(lambda: sum(w['app_id'] == 'awm-sign' for w in s.state()['windows']) == 4, 'signs', 15)
        s.msg('action', 'exec', f'{s.root}/launch --bar')
        until(lambda: 'asciiwm-bar' in s.state()['layers'], 'bar', 15)
        self.scene(HERO[0])
        d.view(0, -60, .84)
        self.glide([WANDER[0]] * 2, .3)()
        time.sleep(2.5)
        filmed, started = self.record('hero', seconds), time.monotonic()
        moved = self.glide(WANDER, seconds)
        time.sleep(.6)
        s.msg('action', 'exec', f'{s.root}/awm tour signs --hold 1.5')
        for n, name in enumerate(HERO[1:], 1):
            time.sleep(max(0, started + n * seconds / len(HERO) - time.monotonic()))
            s.awm('bg', 'set', name)
        moved()
        filmed()

    def lock(self, seconds=15.0):
        d, s = demo.Demo(self.s), self.s
        lock.build(s.tmp, s.root/'awm-lock')  # with the password of the tests
        code = demo.write(s.home/'canvas/flight.py', (demo.REPO/'lib/tour.py').read_text())
        demo.write(s.home/'.vimrc', 'syntax on\nset number noshowmode laststatus=0 noruler\ncolorscheme habamax\n'
                                    'hi Normal ctermbg=NONE guibg=NONE\n')
        d.at(s.open(demo.term('flight.py', f'exec vim +118 {code}', (420, 440)), 'term'), -400, 0)
        d.widget('todo', 400, 60)
        s.msg('action', 'exec', f'{s.root}/launch --bar')
        until(lambda: 'asciiwm-bar' in s.state()['layers'], 'bar', 15)
        self.scene('titan')
        d.view(0, -30, .95)
        path = [(.62, .30), (.80, .22), (.86, .50), (.66, .30), (.30, .16), (.14, .40), (.30, .62), (.52, .66), (.72, .60),
                (.80, .40), (.78, .34), (.78, .34), (.78, .34), (.78, .34), (.70, .26), (.60, .30)]
        self.glide([path[0]] * 2, .3)()
        time.sleep(2)
        screen = lock.Lock(s, 'wayland-2')
        filmed, started = self.record('lock', seconds), time.monotonic()
        moved = self.glide(path, seconds)

        def at(second):
            time.sleep(max(0, started + second - time.monotonic()))
        at(1.8)
        screen.start('titan', demo_colour('titan'))
        at(8.2)
        screen.type('-d', '95', 'open sesame', '-k', 'Return')
        at(11.0)
        screen.type('-d', '95', lock.SECRET, '-k', 'Return')
        screen.opens()
        moved()
        filmed()

    def bar(self, seconds=9.0):
        d, s = demo.Demo(self.s), self.s
        code = demo.write(s.home/'canvas/scene.h', (demo.REPO/'lib/eye/legends.h').read_text())
        demo.write(s.home/'.vimrc', 'syntax on\nset number noshowmode laststatus=0 noruler\ncolorscheme habamax\n'
                                    'hi Normal ctermbg=NONE guibg=NONE\n')
        d.at(s.open(demo.term('scene.h', f'exec vim +60 {code}', (560, 380)), 'term'), -310, -20)
        d.at(s.open(demo.term('notes', 'printf "\\n  zoom out until it makes sense\\n"; exec sleep 9999', (560, 380)), 'term'), 310, -20)
        s.msg('action', 'exec', f'{s.root}/launch --bar')
        until(lambda: 'asciiwm-bar' in s.state()['layers'], 'bar', 15)
        self.scene('dragon')
        d.view(0, 0, 1)
        self.glide([BAR[0]] * 2, .3)()
        time.sleep(3)
        filmed = self.record('bar', seconds)
        self.glide(BAR, seconds)()
        filmed()

    def install(self):
        """The real thing: an empty home, packages already there, Rust and the libraries downloaded."""
        s, home = self.s, self.s.tmp/'guest'
        home.mkdir()
        sp.run(['git', 'clone', '-q', demo.REPO, home/'asciiwm'], check=True)
        seen = home/'seen'
        script = demo.write(s.tmp/'install.sh', 'sleep 1.5\ncd ~/asciiwm\nprintf "\\033[36m~/asciiwm $\\033[0m ./setup.sh"\nsleep 1\necho\n'
                                                'date +%s.%N > ~/seen\n./setup.sh --window\ndate +%s.%N >> ~/seen\nsleep 9999\n')
        box = (f'bwrap --dev-bind / / --tmpfs /home --bind {home} /home/you --ro-bind {script} /home/you/.go --chdir /home/you '
               '--setenv HOME /home/you --unsetenv AWM_ROOT --unsetenv TMPDIR --setenv AWM_BUILD_JOBS 10 '
               '--setenv COLORTERM truecolor bash /home/you/.go')
        wid = s.open(f'foot -a term -T install -w 900x600 {box}', 'term')
        s.msg('move', '--id', str(wid), '0', '0')
        s.msg('camera', '0', '0')
        self.glide([(.98, .98)] * 2, .2)()
        began = time.time()
        film = sp.Popen([s.root/'awm', 'record', self.out/'install.mp4', '--fps', '30', '--seconds', '1500'], env=s.env)
        until(lambda: seen.exists() and len(seen.read_text().split()) == 2, 'setup ends', 1400)
        time.sleep(3)
        sp.run([s.root/'awm', 'record'], env=s.env, check=True)
        film.wait(60)
        begin, end = map(float, seen.read_text().split())
        (self.out/'install.txt').write_text(f'{begin - began:.2f} {end - began:.2f}\n')

    def change(self, each=1.5):
        d, s = demo.Demo(self.s), self.s
        code = demo.write(s.home/'canvas/flight.py', (demo.REPO/'lib/tour.py').read_text())
        demo.write(s.home/'.vimrc', 'syntax on\nset number noshowmode laststatus=0 noruler\ncolorscheme habamax\n'
                                    'hi Normal ctermbg=NONE guibg=NONE\n')
        # Low and to the sides, so the middle of every scene stays in view.
        d.at(s.open(demo.term('flight.py', f'exec vim +118 {code}', (520, 330)), 'term'), -490, -210)
        d.widget('clock', 600, -300)
        s.msg('action', 'exec', f'{s.root}/launch --bar')
        until(lambda: 'asciiwm-bar' in s.state()['layers'], 'bar', 15)
        self.scene(CHANGE[0])
        d.view(0, 0, .8)
        self.glide([WANDER[0]] * 2, .3)()
        time.sleep(2.5)
        total = each * len(CHANGE)
        filmed, started = self.record('change', total), time.monotonic()
        moved = self.glide(WANDER, total)
        for n, name in enumerate(CHANGE[1:], 1):
            time.sleep(max(0, started + n * each - time.monotonic()))
            s.awm('bg', 'set', name)
        moved()
        filmed()


def demo_colour(name):
    sys.path.insert(0, str(demo.REPO/'lib'))
    import awmlib
    return awmlib.BACKDROPS[name][1].lstrip('#')


def demo_layers():
    sys.path.insert(0, str(demo.REPO/'lib'))
    import awmlib
    return {name: layer for name, (layer, _) in awmlib.BACKDROPS.items()}


def main():
    binary, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    only = sys.argv[3:] or ['hero', 'mouse', 'change', 'bar', 'lock', 'install']
    os.environ['TZ'] = 'UTC'
    for what in only:
        with tempfile.TemporaryDirectory(prefix='awm-film.', ignore_cleanup_errors=True) as tmp:
            tmp = Path(tmp)
            with (tmp/'log').open('w+') as log:
                stage = Stage(tmp, binary, log, SIZE, gpu=True)
                stage.env['TZ'] = 'UTC'
                stage.install(lambda text: quiet_config(text).replace('\nsize = 32\n', '\nsize = 40\n', 1))
                demo.write(stage.home/'.config/foot/foot.ini', demo.FOOT)
                try:
                    with stage.up(mhz=60000):
                        getattr(Film(stage, out), what)()
                except BaseException:
                    log.seek(0)
                    print(log.read()[-3000:], file=sys.stderr)
                    raise


if __name__ == '__main__':
    main()
