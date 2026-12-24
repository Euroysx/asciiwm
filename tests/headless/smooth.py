#!/usr/bin/python3
"""The canvas adapts to the PC: refresh rate of the host, detail of the scenes. Usage: smooth.py ASCIIWM [PICTURES]"""
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile
import time

from check import until
from rig import Stage, quiet_config

RATE = """
import gi
gi.require_version('Gdk', '4.0')
gi.require_version('Gtk', '4.0')
from gi.repository import Gdk, Gtk
Gtk.init()
print(Gdk.Display.get_default().get_monitors().get_item(0).get_refresh_rate())
"""


def exercise(tmp, binary, log, pictures):
    stage = Stage(tmp, binary, log, size=(2560, 1440))
    stage.env['EYE_STATS'] = '1'
    stage.install(quiet_config)

    def told():
        return int(sp.check_output(['/usr/bin/python3', '-c', RATE], env=stage.inner(GDK_BACKEND='wayland'), text=True))

    def host(mhz):
        sp.run(['swaymsg', '-s', next(stage.rt.glob('sway-ipc.*')), '--',
                f'output HEADLESS-1 mode --custom 2560x1440@{mhz}Hz'], env=stage.env, check=True, stdout=log)

    def painted():
        log.flush()
        found = re.findall(r'^paint \d+ (\d+) (\d+) ', Path(log.name).read_text(errors='replace'), re.M)
        return tuple(map(int, found[-1])) if found else None

    with stage.up() as awm:
        for mhz in (144, 75, 240):
            host(mhz)
            until(lambda: abs(told() - mhz * 1000) < 100, f'apps hear of {mhz} Hz')
        print('Refresh rate: follows the host, 75 to 240 Hz OK')

        stage.awm('bg', 'set', 'castle')
        until(painted, 'the scene draws')
        for word, size in (('light', (1280, 720)), ('full', (2560, 1440))):
            stage.awm('bg', 'detail', word)
            until(lambda: painted() == size, f'{word} detail')
            time.sleep(1.5)
            if pictures:
                stage.run('grim', pictures/f'detail-{word}.png')
        assert awm.poll() is None
        print('Scene detail: light, full OK')

        # Each needs the layer-shell library loaded first, from wherever this distribution keeps it.
        for command, layer in ((f'{stage.root}/awmw toggle settings', 'settings'), (f'{stage.root}/launch alt+d', 'menu'),
                               (f'{stage.root}/awmw toggle mission', 'jump')):
            before = set(stage.state()['layers'])
            stage.msg('action', 'exec', command)
            until(lambda: set(stage.state()['layers']) - before, layer + ' as a layer of the screen', 20)
            stage.msg('action', 'exec', command)
            until(lambda: set(stage.state()['layers']) <= before, layer + ' closes', 20)
        print('Settings, app menu, Mission Control: open and close OK')


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-smooth.', ignore_cleanup_errors=True) as tmp:
        with (Path(tmp)/'log').open('w+') as log:
            exercise(Path(tmp), Path(sys.argv[1]).resolve(), log, pictures)


if __name__ == '__main__':
    main()
