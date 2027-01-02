#!/usr/bin/python3
"""A window the bar took you to closes, and the view goes back to where you were. Clicked with a real pointer.

    tests/headless/way_back.py ASCIIWM [FILES]        (FILES: an installed copy to test instead of this tree)
"""
import json
from pathlib import Path
import shutil
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, until, verify_peer
from rig import Stage, quiet_config

MARK = "if __name__ == '__main__':"
PROBE = '''
def _tell(bar):
    def middle(w):
        ok, r = w.compute_bounds(bar.win)
        x, y = bar.corner()
        return [round(x + r.get_x() + r.get_width()/2), round(y + r.get_y() + r.get_height()/2)] if ok and w.get_mapped() else None
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps({n: middle(w) for n, w in bar.units.items()}))
    os.replace(out + '.new', out)
    return True


_run = Bar.run
Bar.run = lambda bar: GLib.timeout_add(100, _tell, bar) and _run(bar)
'''


def exercise(s):
    for mode, name in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/name)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    path = s.root/'widgets/bar.py'
    was = path.read_text()
    assert was.count(MARK) == 1
    path.write_text(was.replace(MARK, PROBE + '\n\n' + MARK))
    apps = s.home/'.local/share/applications'
    apps.mkdir(parents=True)
    (apps/'quickapp.desktop').write_text('[Desktop Entry]\nType=Application\nName=quickapp\nExec=foot --app-id=quickapp sleep 90\n')
    prefs = s.home/'.local/state/awm/panel.json'
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text('{}')
    out = s.tmp/'spots.json'

    def click(name):
        x, y = json.loads(out.read_text())[name]
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/'drag', str(sock.fileno()), f'click:{x},{y}'], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=12)

    def win(app):
        return next((w for w in s.state()['windows'] if w['app_id'] == app), None)

    def view(zoom, x, y, used=None):
        if used:
            s.msg('focus', '--id', str(win(used)['id']))
        s.msg('zoom', str(zoom))
        s.msg('camera', str(x), str(y))
        if used:
            s.msg('focus', '--id', str(win(used)['id']))
        return s.settle(.5)

    def arrived(app):
        until(lambda: win(app), app, 15)

        def there():
            st, w = s.state(), win(app)
            return w and abs(st['zoom'] - 1) < .01 and abs(st['camera'][0] - w['position'][0]) < 3 and w['is_focused']
        until(there, f'{app} at 100%', 8)
        s.settle(.6)

    def close(app, how=None):
        how() if how else s.msg('close', '--id', str(win(app)['id']))
        until(lambda: not win(app), f'{app} closes', 8)

    def same(a, b):
        return abs(a['zoom'] - b['zoom']) < .003 and all(abs(p - q) < 2 for p, q in zip(a['camera'], b['camera']))

    def returned(before, label, used=None):
        begun = time.monotonic()
        try:
            until(lambda: same(s.state(), before), label, 5)
            took = time.monotonic() - begun
            st = s.settle(.8)
            assert same(st, before), 'it did not stay there'
            if used:
                assert win(used)['is_focused'], f'{used} is not in use again'
        except Exception:
            print('FAIL', label, {k: before[k] for k in ('zoom', 'camera')}, {k: s.state()[k] for k in ('zoom', 'camera')})
            raise
        print(f'OK   {label}: back in {took:.2f} s', flush=True)

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={out} /usr/bin/python3 {path}')
        until(out.exists, 'the bar', 30)
        time.sleep(2.5)
        s.open('foot --app-id=resident sleep 600', 'resident')
        s.open('foot --app-id=neighbour sleep 600', 'neighbour')
        s.msg('resize', '--id', str(win('resident')['id']), '1000', '700')
        s.msg('move', '--id', str(win('resident')['id']), '4000', '900')
        s.msg('move', '--id', str(win('neighbour')['id']), '5100', '900')
        time.sleep(.5)
        again = lambda card: lambda: click(card)

        before = view(1, 4060, 930, 'resident')
        click('notes')
        arrived('awm-notes')
        close('awm-notes', again('notes'))
        returned(before, 'notes, closed from the bar, to the window in use', 'resident')

        before = view(.3, 4500, 700, 'neighbour')
        click('stats')
        arrived('awm-sysmon')
        close('awm-sysmon')
        returned(before, 'system monitor, to a view at 30%', 'neighbour')

        before = view(.25, -6000, 3000)
        click('clock')
        arrived('awm-calendar')
        close('awm-calendar', lambda: s.msg('action', 'close-window'))
        returned(before, 'calendar, closed with the keyboard, to an empty spot')

        before = view(.7, 4300, 900, 'resident')
        click('launcher')
        until(lambda: 'launcher' in s.state()['layers'], 'the app list', 15)
        time.sleep(.8)
        sp.run(['wtype', '-s', '100', 'quickapp', '-s', '500', '-k', 'Return'], env=s.inner(), check=True, timeout=10)
        arrived('quickapp')
        close('quickapp')
        returned(before, 'an app from the list', 'resident')

        before = view(.5, 4300, 900, 'resident')
        click('notes')
        arrived('awm-notes')
        first = s.settle()
        click('stats')
        arrived('awm-sysmon')
        close('awm-sysmon')
        returned(first, 'from one tool to the other', 'awm-notes')
        close('awm-notes')
        returned(before, 'and from there to the start', 'resident')

        view(.5, 4300, 900, 'resident')
        click('notes')
        arrived('awm-notes')
        at = win('awm-notes')['position']
        s.msg('move', '--id', str(win('neighbour')['id']), str(at[0] + 2600), str(at[1]))
        moved = view(1, at[0] + 2600, at[1], 'neighbour')
        close('awm-notes')
        time.sleep(1.5)
        assert same(s.settle(), moved), ('the view was taken away', at, moved['camera'], s.state()['camera'])
        print('OK   after you moved on the view stays yours')

        view(.5, 4300, 900, 'resident')
        s.open('foot --app-id=own sleep 600', 'own')
        still = s.settle(.5)
        close('own')
        time.sleep(1.5)
        assert same(s.settle(), still), 'moved for a window the bar did not open'
        print('OK   a window the bar did not open changes nothing')


def main():
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        for files in map(Path, sys.argv[2:]):
            for src in (*files.glob('*.py'), *files.glob('widgets/*.py'), *files.glob('*.so'), files/'awm', files/'awmw', files/'launch'):
                if src.is_file():
                    shutil.copy2(src, s.root/src.relative_to(files))
        try:
            exercise(s)
        except BaseException:
            log.seek(0)
            print(*[t for t in log.read().split('\n') if 'INFO' not in t and 'GL_' not in t][-40:], sep='\n', file=sys.stderr)
            raise
        log.seek(0)
        assert 'Traceback' not in log.read()
    print('Way back: closing what the bar opened returns to the view and window from before OK')


if __name__ == '__main__':
    main()
