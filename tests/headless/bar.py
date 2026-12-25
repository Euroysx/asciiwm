#!/usr/bin/python3
"""The bar stays inside every screen, however many windows are open and while the clock moves on.

    tests/headless/bar.py ASCIIWM        (needs sway; opens its own private desktop)
"""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

HERE = Path(__file__).resolve()
FREE = 16  # the margins at both ends


def probe(out):
    """Inside the canvas: the installed bar with everything to tell about, noting its size."""
    if 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', '') and 'BAR_PROBE' not in os.environ:
        os.environ.update(BAR_PROBE='1', LD_PRELOAD='libgtk4-layer-shell.so.0')
        os.execv(sys.executable, [sys.executable, *sys.argv])
    path = os.path.join(os.environ['AWM_ROOT'], 'widgets/bar.py')
    g = {'__name__': 'bar', '__file__': path}
    exec(compile(Path(path).read_text(), path, 'exec'), g)
    dd, GLib = g['dd'], g['GLib']
    dd.track = lambda *_: ('Playing', 'x', ('Playing', '60000000', '200000000', 'Somebody', 'A song with a long title'))
    dd.backlight, dd.battery, dd.audio, dd.wired = lambda: 60, lambda: (80, True), lambda *_: (40, False), lambda: False
    dd.wifi = lambda: {'on': True, 'networks': [{'active': True, 'signal': 80, 'ssid': 'Home'}]}
    dd.bluetooth = lambda: {'on': True, 'devices': []}
    dd.Graphics.look, dd.gpu_text = lambda *_: [{'busy': .3, 'heat': 50}], lambda _card: 'Card'
    GLib.set_prgname(g['NAME'])
    g['Gtk'].init()
    bar = g['Bar']()

    def note():
        now = dict(size=(bar.win.get_width(), bar.win.get_height()), windows=len(bar.windows), icons=getattr(bar, 'icons_shown', 0))
        Path(out + '.new').write_text(json.dumps(now))
        os.replace(out + '.new', out)
        return True
    GLib.timeout_add(200, note)
    # The clock's minute step, more often than once a minute.
    GLib.timeout_add(500, lambda: bar.tell_time() or bar.fit() or True)
    bar.run()


def windows(path):
    """Inside the canvas: as many windows as the file says."""
    import gi
    gi.require_version('Gtk', '4.0')
    from gi.repository import GLib, Gtk
    GLib.set_prgname('many')
    Gtk.init()
    held = []

    def follow():
        want = int(Path(path).read_text() or 0)
        while len(held) < want:
            held.append(Gtk.Window(title='A window with a rather long title', default_width=300, default_height=200))
            held[-1].present()
        while len(held) > want:
            held.pop().destroy()
        return True
    GLib.timeout_add(200, follow)
    GLib.MainLoop().run()


def main(binary):
    from check import until
    from rig import Stage, quiet_config
    for side, start, others in (('top', (1920, 1080), ((1366, 768), (640, 480), (2560, 1440))),
                                ('left', (1440, 900), ((800, 600),))):
        with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, \
                open(tmp + '/log', 'w+') as log:
            s = Stage(Path(tmp), Path(binary).resolve(), log, size=start)
            s.install(quiet_config)
            state = s.home/'.local/state/awm'
            state.mkdir(parents=True, exist_ok=True)
            (state/'panel.json').write_text(json.dumps({'bar_side': side}))
            count, out = Path(tmp)/'count', Path(tmp)/'bar.json'
            count.write_text('0')
            along = side == 'left'
            with s.up():
                s.msg('action', 'exec', f'env AWM_ROOT={s.root} /usr/bin/python3 {HERE} --probe {out}')
                s.msg('action', 'exec', f'/usr/bin/python3 {HERE} --windows {count}')
                until(out.exists, 'the bar', 30)

                def now():
                    return json.loads(out.read_text())

                def stays_inside(size, n):
                    room = size[along] - FREE
                    until(lambda: s.state()['outputs'][0]['size'] == list(size), f'a screen of {size}', 20)
                    until(lambda: now()['windows'] == n and now()['size'][along] <= room, f'{n} windows fit on {size}', 20)
                    end = time.monotonic() + 3
                    while time.monotonic() < end:
                        assert now()['size'][along] <= room, ('the bar is longer than the screen', side, size, n, now())
                        time.sleep(.1)
                    return now()['icons']

                for n in (3, 8, 24, 1):
                    count.write_text(str(n))
                    stays_inside(start, n)
                count.write_text('24')
                sway = next(s.rt.glob('sway-ipc.*'))
                icons = {}
                for size in others:
                    w, h = size
                    sp.run(['swaymsg', '-s', str(sway), f'output HEADLESS-1 mode {w}x{h}'], env=s.env, stdout=sp.DEVNULL, check=True)
                    time.sleep(1)
                    sp.run(['swaymsg', '-s', str(sway), f'[app_id="[.]AsciiWm$"] resize set width {w} px height {h} px, '
                            'move position 0 px 0 px'], env=s.env, stdout=sp.DEVNULL, check=True)
                    icons[size] = stays_inside(size, 24)
                if side == 'top':
                    assert icons[640, 480] < 9 < icons[2560, 1440], ('icons do not follow the room', icons)
    print('Bar: inside screens from 640 to 2560 px, with up to 24 windows, at the minute and as the screen changes OK')


if __name__ == '__main__':
    if sys.argv[1] == '--probe':
        probe(sys.argv[2])
    elif sys.argv[1] == '--windows':
        windows(sys.argv[2])
    else:
        main(sys.argv[1])
