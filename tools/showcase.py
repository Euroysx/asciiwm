#!/usr/bin/python3
"""Film the scenes on a private desktop: tools/showcase.py INFINITECASTLEVM OUTDIR [mouse|change]

mouse   one clip per scene while a scripted mouse moves over it
change  one take: apps stay open while the scene behind them changes

The mouse, the home folder and every window belong to a throwaway Sway. Nothing
is drawn over the films, so what they show is what the canvas showed.
"""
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
from rig import Stage, quiet_config

SIZE = (1280, 720)
MOUSE = ['owl', 'dragon', 'skull', 'letters', 'eye', 'lighthouse']
CHANGE = ['sakura', 'kaiju', 'koi', 'blackhole', 'fireworks', 'jelly', 'highway', 'torii']
# Stops the mouse passes, as parts of the screen. The curve between them is smooth.
PATHS = {
    'owl': [(.50, .50), (.16, .28), (.30, .78), (.62, .86), (.86, .52), (.74, .16), (.50, .50)],
    'dragon': [(.62, .50), (.84, .30), (.66, .16), (.36, .30), (.24, .62), (.46, .80), (.62, .50)],
    'skull': [(.50, .45), (.12, .40), (.30, .85), (.70, .80), (.92, .35), (.60, .12), (.50, .45)],
    'letters': [(.05, .30), (.28, .52), (.46, .40), (.64, .60), (.90, .44), (.97, .80), (.97, .88)],
    'eye': [(.50, .50), (.08, .50), (.30, .10), (.75, .14), (.94, .55), (.60, .92), (.50, .50)],
    'lighthouse': [(.55, .40), (.88, .26), (.74, .62), (.40, .72), (.30, .20), (.70, .12), (.55, .40)],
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
        stage.run('cc', '-I.', demo.REPO/'tools/glide.c', 'seat.c', '-lwayland-client', '-o', 'glide')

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
        self.s.castle('bg', 'set', name)
        layer = demo_layers()[name]
        until(lambda: layer in self.s.state()['layers'], name + ' scene', 15)

    def record(self, name, seconds):
        proc = sp.Popen([self.s.root/'castle', 'record', self.out/f'{name}.mp4', '--fps', '30', '--seconds', str(seconds)],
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

    def change(self, each=1.5):
        d, s = demo.Demo(self.s), self.s
        code = demo.write(s.home/'canvas/flight.py', (demo.REPO/'lib/tour.py').read_text())
        demo.write(s.home/'.vimrc', 'syntax on\nset number noshowmode laststatus=0 noruler\ncolorscheme habamax\n'
                                    'hi Normal ctermbg=NONE guibg=NONE\n')
        # Low and to the sides, so the middle of every scene stays in view.
        d.at(s.open(demo.term('flight.py', f'exec vim +118 {code}', (520, 330)), 'term'), -490, -210)
        d.widget('clock', 600, -300)
        s.msg('action', 'exec', f'{s.root}/launch --bar')
        until(lambda: 'castlevm-bar' in s.state()['layers'], 'bar', 15)
        self.scene(CHANGE[0])
        d.view(0, 0, .8)
        self.glide([WANDER[0]] * 2, .3)()
        time.sleep(2.5)
        total = each * len(CHANGE)
        filmed, started = self.record('change', total), time.monotonic()
        moved = self.glide(WANDER, total)
        for n, name in enumerate(CHANGE[1:], 1):
            time.sleep(max(0, started + n * each - time.monotonic()))
            s.castle('bg', 'set', name)
        moved()
        filmed()


def demo_layers():
    sys.path.insert(0, str(demo.REPO/'lib'))
    import castlelib
    return {name: layer for name, (layer, _) in castlelib.BACKDROPS.items()}


def main():
    binary, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    only = sys.argv[3:] or ['mouse', 'change']
    os.environ['TZ'] = 'UTC'
    for what in only:
        with tempfile.TemporaryDirectory(prefix='castle-film.', ignore_cleanup_errors=True) as tmp:
            tmp = Path(tmp)
            with (tmp/'log').open('w+') as log:
                stage = Stage(tmp, binary, log, SIZE, gpu=True)
                stage.env['TZ'] = 'UTC'
                stage.install(lambda text: quiet_config(text) + '\n[cursor]\nsize = 40\n')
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
