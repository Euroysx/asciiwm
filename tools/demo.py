#!/usr/bin/python3
"""Film the README pictures on a private desktop: tools/demo.py ASCIIWM OUTDIR

Everything on screen is made up here. Home, state and windows are thrown away
afterwards, so no picture can show somebody's real desktop.
"""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'tests/headless'))
from check import until  # noqa: E402
from rig import Stage, quiet_config  # noqa: E402

SIZE = (1600, 900)
SCENE = 'torii'  # what a new installation starts with
FOOT = '''font=DejaVu Sans Mono:size=11
pad=14x10
[colors-dark]
background=11182a
foreground=dfe7ff
alpha=0.96
regular0=1d2740
regular1=ff8fa3
regular2=9be08a
regular3=ffc27a
regular4=8fb8ff
regular5=c9a4ff
regular6=86e0d1
regular7=dfe7ff
bright0=5b6b8c
'''


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return path


def term(title, command, size=(760, 460)):
    return f"foot -a term -T '{title}' -w {size[0]}x{size[1]} sh -c '{command}'"


class Demo:
    def __init__(self, stage):
        self.s = stage

    def at(self, wid, x, y):
        self.s.msg('move', '--id', str(wid), str(x), str(y))

    def widget(self, name, x, y):
        self.s.msg('action', 'exec', f'{self.s.root}/awmw open {name}')
        found = []

        def up():
            found[:] = [w['id'] for w in self.s.state()['windows'] if w['app_id'] == 'awm-' + name]
            return found
        until(up, name, 15)
        time.sleep(.5)
        self.at(found[0], x, y)

    def sign(self, text, x, y, size=200):
        store = self.s.home/'.local/state/awm/signs.json'
        have = json.loads(store.read_text()) if store.exists() else []
        colours = ['#86e0d1', '#ffc27a', '#8fb8ff', '#ff8fa3']
        have.append(dict(id=len(have)+1, text=text, x=x, y=y, size=size, color=colours[len(have) % 4]))
        write(store, json.dumps(have))

    def view(self, x, y, z, wait=True):
        self.s.msg('camera', str(x), str(y))
        self.s.msg('zoom', str(z))
        if wait:
            self.s.settle()

    def scene(self, name):
        self.s.awm('bg', 'set', name)
        time.sleep(2)

    def still(self, path):
        time.sleep(.6)
        sp.run(['grim', '-t', 'png', path], env=self.s.inner(), check=True, timeout=20)


def build(stage):
    d, home = Demo(stage), stage.home
    code = write(home/'canvas/flight.py', (REPO/'lib/tour.py').read_text())
    write(home/'canvas/ink.c', (REPO/'lib/eye/eye.c').read_text())
    write(home/'.vimrc', 'syntax on\nset number noshowmode laststatus=0 noruler\ncolorscheme habamax\nhi Normal ctermbg=NONE guibg=NONE\n')
    git = ('git init -q -b main . && git config user.name You && git config user.email you@example.org && '
           'for m in "First sketch" "Pull back before travelling" "Land without a jolt" "Name places on the floor" "Film it"; '
           'do git commit -q --allow-empty -m "$m"; done; ')
    sp.run(['sh', '-c', git], cwd=home/'canvas', env=stage.env, check=True)
    state = home/'.local/state/awm'
    write(state/'todo.json', json.dumps([
        dict(id=i, text=t, done=done) for i, (t, done) in enumerate([
            ('Zoom out until it makes sense', True), ('Name the places', True), ('Film the tour', False),
            ('Water the plants', False), ('Go outside', False)], 1)]))

    x, y = 0, 0                                                             # BUILD
    d.at(stage.open(term('flight.py', f'exec vim +118 {code}', (860, 640)), 'term'), x-330, y)
    d.at(stage.open(term('git log', 'cd ~/canvas; git log --color --graph --format="%C(yellow)%h %C(reset)%s %C(cyan)%an"; exec sleep 9999', (560, 300)), 'term'), x+430, y+190)
    d.at(stage.open(term('checks', f'cd {REPO}; printf "\\033[1;36m> python -m unittest discover -s tests\\033[0m\\n"; /usr/bin/python3 -B -m unittest discover -s tests 2>&1 | grep -v showing | tail -4; exec sleep 9999', (560, 290)), 'term'), x+430, y-170)
    d.sign('BUILD', x, y+500)
    x, y = 2700, 60                                                         # PLAN
    for name, wx, wy in (('todo', -380, 0), ('focus', 0, 30), ('calendar', 390, 0)):
        d.widget(name, x+wx, y+wy)
    d.sign('PLAN', x, y+430)
    x, y = 120, -1750                                                       # PLAY
    life = ('av://lavfi:life=s=240x160:mold=12:r=20:ratio=0.12:seed=7:death_color=0x2b4a7a:life_color=0x86e0d1,'
            'scale=720:480:flags=neighbor')
    d.at(stage.open(f'mpv --no-config --osc=no --ao=null --vo=wlshm --title=Life {life}', 'mpv', 25), x-420, y)
    d.widget('calc', x+80, y)
    d.widget('stopwatch', x+440, y)
    d.sign('PLAY', x, y+430)
    x, y = 2700, -1700                                                      # WATCH
    for name, wx, wy in (('sysmon', -370, 0), ('world', 0, 0), ('clock', 340, 40)):
        d.widget(name, x+wx, y+wy)
    d.sign('WATCH', x, y+400)
    stage.awm('sign', '--restore')
    until(lambda: sum(w['app_id'] == 'awm-sign' for w in stage.state()['windows']) == 4, 'signs', 15)
    stage.msg('action', 'exec', f'{stage.root}/launch --bar')
    until(lambda: 'asciiwm-bar' in stage.state()['layers'], 'bar', 15)
    time.sleep(2.5)
    return d


def main():
    binary, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    only = sys.argv[3:]
    os.environ['TZ'] = 'UTC'
    with tempfile.TemporaryDirectory(prefix='awm-demo.', ignore_cleanup_errors=True) as tmp:
        tmp = Path(tmp)
        with (tmp/'log').open('w+') as log:
            stage = Stage(tmp, binary, log, SIZE, gpu=True)
            stage.env['TZ'] = 'UTC'
            stage.install(quiet_config)
            write(stage.home/'.config/foot/foot.ini', FOOT)
            try:
                with stage.up(mhz=60000):
                    d = build(stage)
                    ws = [w for w in stage.state()['windows']]
                    print(len(ws), 'windows')
                    if not only or 'stills' in only:
                        d.scene(SCENE)
                        d.view(1350, -640, .27)
                        d.still(out/'overview.png')
                        d.view(0, 160, .8)
                        d.still(out/'build.png')
                        d.view(2700, 200, 1)
                        d.still(out/'plan.png')
                        d.view(120, -1600, 1)
                        d.still(out/'play.png')
                        d.view(2700, -1560, 1)
                        d.still(out/'watch.png')
                        stage.msg('action', 'exec', f'{stage.root}/launch alt+d')
                        until(lambda: 'launcher' in stage.state()['layers'], 'app menu')
                        time.sleep(1)
                        sp.run(['wtype', 'cl'], env=stage.inner(), check=True, timeout=10)
                        d.still(out/'menu.png')
                        sp.run(['wtype', '-k', 'Escape'], env=stage.inner(), check=True, timeout=10)
                        until(lambda: 'launcher' not in stage.state()['layers'], 'app menu close')
                        stage.msg('action', 'exec', f'{stage.root}/awmw toggle settings')
                        until(lambda: 'awm-settings' in stage.state()['layers'], 'settings')
                        time.sleep(1.5)
                        d.still(out/'settings.png')
                        stage.msg('action', 'exec', f'{stage.root}/awmw toggle settings')
                        until(lambda: 'awm-settings' not in stage.state()['layers'], 'settings close')
                        stage.msg('action', 'exec', f'{stage.root}/awmw toggle mission')
                        until(lambda: 'awm-mission' in stage.state()['layers'], 'mission')
                        time.sleep(2.5)
                        d.still(out/'mission.png')
                        stage.msg('action', 'exec', f'{stage.root}/awmw toggle mission')
                        until(lambda: 'awm-mission' not in stage.state()['layers'], 'mission close')
                    if not only or 'tour' in only:
                        d.scene(SCENE)
                        d.view(1350, -640, .27)
                        print(stage.awm('tour', '--dry').stdout)
                        film = sp.run([stage.root/'awm', 'record', out/'tour.mp4', '--fps', '30', '--tour'],
                                      env=stage.env, timeout=180, capture_output=True, text=True)
                        print(film.stdout, film.stderr)
            except BaseException:
                log.seek(0)
                print(log.read()[-3000:], file=sys.stderr)
                raise


if __name__ == '__main__':
    main()
