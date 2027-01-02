#!/usr/bin/python3
import json
from pathlib import Path
import random
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, REPO, until, verify_peer
from rig import Stage, quiet_config

sys.path.insert(0, str(REPO/'lib'))
import awmlib as dl  # noqa: E402

PROBE = '''
def _spots(s):
    import json
    cx, cy = s.corner()

    def at(w):
        ok, r = w.compute_bounds(s.win)
        return [cx+r.get_x(), cy+r.get_y(), r.get_width(), r.get_height()] if ok and w.get_mapped() else None
    b = s.board
    found = {**{n: at(c) for n, c in b.chips.items()}, **{f'place-{n}': at(c.get_parent()) for n, c in enumerate(b.columns)},
             **{n: at(getattr(b, n)) for n in ('off', 'back', 'on', 'switch', 'reset')}, 'tab': at(s.controls['bar-arrange']),
             'all': at(s.controls['bar-all']), 'few': at(s.controls['bar-few']),
             'chosen': b.chosen if b.on.get_sensitive() else None,
             'high': [s.outer.measure(Gtk.Orientation.VERTICAL, s.scroll.get_width())[0], s.scroll.get_height()]}
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps(found))
    os.replace(out + '.new', out)
    return True


_run = Settings.run
Settings.run = lambda s: GLib.timeout_add(150, _spots, s) and _run(s)
'''
BAR = '''
def _spots(s):
    ok = {}
    for name, w in s.units.items():
        good, r = w.compute_bounds(s.win)
        if good and w.get_mapped():
            ok[name] = [r.get_x(), r.get_y(), r.get_width(), r.get_height()]
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps({'units': ok, 'wide': s.win.get_width(), 'places': s.places}))
    os.replace(out + '.new', out)
    return True


_run = Bar.run
Bar.run = lambda s: GLib.timeout_add(150, _spots, s) and _run(s)
'''


def probed(path, extra):
    text, mark = path.read_text(), "if __name__ == '__main__':"
    assert text.count(mark) == 1
    path.write_text(text.replace(mark, extra + '\n\n' + mark))


def exercise(s, side, pictures):
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    probed(s.root/'widgets/settings.py', PROBE)
    probed(s.root/'widgets/bar.py', BAR)
    state = s.home/'.local/state/awm'
    state.mkdir(parents=True, exist_ok=True)
    prefs, spots, bar = state/'panel.json', s.tmp/'spots.json', s.tmp/'bar.json'
    prefs.write_text(json.dumps({'page': 'bar', 'bar_side': side}))
    env = f'env AWM_ROOT={s.root} SPOTS='

    def mouse(action):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'drag', str(sock.fileno()), action], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=12)

    def kept():
        return json.loads(prefs.read_text())

    def at(name):
        return json.loads(spots.read_text())[name]

    def middle(name):
        seen = [None, at(name)]
        while not seen[-1] or seen[-1] != seen[-2]:
            assert len(seen) < 40, name + ' does not come to rest'
            time.sleep(.4)
            seen.append(at(name))
        x, y, w, h = seen[-1]
        return round(x + w/2), round(y + h/2)

    def click(name):
        mouse('click:%d,%d' % middle(name))

    def drag(name, x, y):
        time.sleep(.4)
        mouse('drag:%d,%d,%d,%d' % (*middle(name), round(x), round(y)))

    def drop(name, place, top=False):
        x, y, w, h = at(f'place-{place}')
        drag(name, x + w/2, y + 2 if top else y + h - 8)

    def layout():
        return dl.bar_layout(kept().get('bar_layout'))

    def shown():
        return json.loads(bar.read_text())
    with s.up():
        s.msg('action', 'exec', f'{env}{bar} {s.root}/launch --bar')
        until(bar.exists, 'the bar', 30)
        s.msg('action', 'exec', f'{env}{spots} {s.root}/awmw toggle settings')
        until(spots.exists, 'settings', 30)
        time.sleep(1.5)
        click('tab')
        until(lambda: at('notes'), 'the arrange page')

        def fits(what):
            time.sleep(.6)
            need, have = at('high')
            assert need <= have, (what + ' does not fit', need, have)
            if pictures:
                s.run('grim', pictures/f'{what}-{side}.png')
        fits('all')
        click('few')
        until(lambda: set(kept().get('bar_hide', [])) == set(dl.BAR_PARTS) - dl.BAR_FEW, 'only the essentials')
        until(lambda: 'notes' not in shown()['units'], 'notes leaves the bar')
        fits('few')
        click('all')
        until(lambda: not kept()['bar_hide'], 'everything is back')
        until(lambda: 'notes' in shown()['units'], 'notes is back')
        assert layout() == [list(names) for names in dl.BAR_HOMES], 'the places changed'

        drop('notes', 0, True)
        until(lambda: layout()[0][0] == 'notes', 'notes in front of everything')
        drop('clock', 2)
        until(lambda: layout()[2][-1] == 'clock', 'the clock in the middle')
        until(lambda: shown()['places'] == layout(), 'the bar follows')
        along = side in ('left', 'right')
        time.sleep(1)
        units = shown()['units']
        order = sorted(units, key=lambda n: units[n][along])
        assert order[0] == 'notes', order
        assert order.index('clock') < order.index('settings'), order

        x, y, w, h = at('off')
        drag('calc', x + w/2, y + h/2)
        until(lambda: kept().get('bar_hide') == ['calc'], 'the calculator leaves the bar')
        until(lambda: 'calc' not in shown()['units'], 'the calculator is gone')
        drag('settings', x + w/2, y + h/2)
        time.sleep(1)
        assert kept()['bar_hide'] == ['calc'], 'Settings can be taken off the bar'
        drop('calc', 4)
        until(lambda: layout()[4][-1] == 'calc' and not kept()['bar_hide'], 'the calculator at the far end')
        if pictures:
            s.run('grim', pictures/f'arrange-{side}.png')

        before = layout()
        click('snip')
        until(lambda: at('chosen') == 'snip', 'the snip is picked')
        time.sleep(.5)
        click('on')
        until(lambda: layout() == dl.bar_step(before, 'snip', 1), 'one step on')
        time.sleep(.5)
        click('back')
        until(lambda: layout() == before, 'and back')
        time.sleep(.5)
        click('switch')
        until(lambda: kept()['bar_hide'] == ['snip'], 'taken off')
        time.sleep(.5)
        click('switch')
        until(lambda: not kept()['bar_hide'], 'put back')

        s.msg('action', 'exec', f'{env}{spots} {s.root}/awmw toggle settings')
        until(lambda: 'awm-settings' not in s.state()['layers'], 'settings closes')
        until(lambda: 'notes' in shown()['units'], 'notes on the bar')
        x, y, w, h = shown()['units']['notes']
        margin = (1440 - shown()['wide'])/2
        px, py = {'top': (margin + x, 8 + y), 'left': (8 + x, None)}[side]
        if py is not None:
            mouse(f'click:{round(px + w/2)},{round(py + h/2)}')
            until(lambda: any(w['app_id'] == 'awm-notes' for w in s.state()['windows']), 'a moved tool still opens its card')

        names, rnd = [n for row in dl.BAR_HOMES for n in row], random.Random(7)
        for turn in range(6):
            rnd.shuffle(names)
            cuts = sorted(rnd.choices(range(len(names) + 1), k=4)) if turn else [0, 0, len(names), len(names)]
            places = [names[a:b] for a, b in zip([0, *cuts], [*cuts, len(names)])]
            fresh = prefs.with_suffix('.new')
            fresh.write_text(json.dumps({**kept(), 'bar_layout': places}))
            fresh.replace(prefs)
            until(lambda: shown()['places'] == places, 'any order at all')
            time.sleep(1)
            units, wide = shown()['units'], shown()['wide']
            assert {'clock', 'settings', 'power', 'zoom'} <= set(units), units
            assert along or wide <= 1440 - 16, ('the bar is longer than the screen', wide)
            flat = [n for row in places for n in row if n in units]
            if not along:
                assert sorted(flat, key=lambda n: units[n][0]) == flat, 'drawn in another order'
            if pictures:
                s.run('grim', pictures/f'any-{side}-{turn}.png')


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    for side in ('top', 'left'):
        with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
            s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
            s.install(quiet_config)
            try:
                exercise(s, side, pictures)
            except Exception:
                log.seek(0)
                print(log.read()[-1500:])
                raise
    print('Bar: every tool goes where it is dragged, on and off, at the top and at the left, in any order OK')


if __name__ == '__main__':
    main()
