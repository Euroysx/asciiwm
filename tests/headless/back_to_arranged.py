#!/usr/bin/python3
"""Alt+W brings an arrangement back after Alt+C and two taps of it, but leaves what was resized by hand.

    tests/headless/back_to_arranged.py ASCIIWM [PICTURES]
"""
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, until, verify_peer
from rig import Stage, quiet_config

VIEW, W, C, CC, ENTER, U = '56+42+30', '56+17', '56+46', '56+46*2', '28', '22'


def close(a, b, by=3):
    return all(abs(x - y) <= by for x, y in zip(a, b))


def hands(text):
    """The right button alone resizes, as Alt and the right button do."""
    text = quiet_config(text)
    assert text.count('"mod+right" = "resize-window-snapped"') == 1
    return text.replace('"mod+right" = "resize-window-snapped"', '"right" = "resize-window"')


def exercise(s, pictures):
    for name, xml, code in (('keys', 'keys.xml', 'keys.c'), ('seat', 'seat.xml', 'drag.c')):
        for mode, output in (('client-header', f'{name}.h'), ('private-code', f'{name}-code.c')):
            s.run('wayland-scanner', mode, HERE/xml, s.tmp/output)
        s.run('cc', f'-I{s.tmp}', HERE/code, s.tmp/f'{name}-code.c', '-lwayland-client', '-lxkbcommon', '-o', s.tmp/name)

    def send(tool, *what):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/tool, str(sock.fileno()), *what], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=20)

    def view(shown):
        until(lambda: ('awm-arrange' in s.state()['layers']) == shown, 'the view', 12)

    def look():
        """Everything at rest: {app: (position, size)}, camera, zoom, the app in use."""
        last, since = None, time.monotonic()
        while time.monotonic() - since < 12:
            st = s.state()
            apps = {w['app_id']: (w['position'], w['size']) for w in st['windows']}
            now = apps, st['camera'], st['zoom'], next((w['app_id'] for w in st['windows'] if w['is_focused']), None)
            if now == last:
                return now
            last = now
            time.sleep(.6)
        raise RuntimeError('the view never came to rest')

    def press(what, name=None):
        send('keys', what)
        time.sleep(1)
        got = look()
        if pictures and name:
            s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/f'{name}.png')
        return got

    def same(got, want, what, view_too=True):
        for app, (spot, size) in want[0].items():
            assert close(got[0][app][0], spot) and close(got[0][app][1], size), (what, app, got[0][app], (spot, size))
        if view_too:
            assert close(got[1], want[1]) and abs(got[2] - want[2]) < .01, (what, got[1:], want[1:])

    def focus(app):
        s.msg('focus', '--id', str(next(w['id'] for w in s.state()['windows'] if w['app_id'] == app)))
        look()

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} {s.root}/awm widgets on bar')
        until(lambda: any(n.endswith('-bar') for n in s.state()['layers']), 'the bar', 20)
        time.sleep(1)
        for n in range(5):
            wid = str(s.open(f'foot --app-id app{n}', f'app{n}'))
            time.sleep(.6)
            s.msg('resize', '--id', wid, str(700 + 40*n), str(500 + 20*n))
            until(lambda: abs(next(w['size'][0] for w in s.state()['windows'] if str(w['id']) == wid) - 700 - 40*n) < 20, 'the size', 8)
            s.msg('move', '--id', wid, str(1500*n), '0')
        before = look()
        plain = press(W)
        assert plain[2] < .5, 'without an arrangement every window comes into view'
        same(plain, before, 'plain', False)
        same(press(W), before, 'plain and back')
        send('keys', VIEW)
        view(True)
        time.sleep(1)
        send('keys', ENTER)
        view(False)
        time.sleep(2)
        own = look()

        focus('app2')
        one = press(C, 'c')
        same(one, own, 'Alt+C changes no window', False)
        assert one[2] > .99 and one[3] == 'app2', one
        same(press(W, 'w'), own, 'back from Alt+C')
        same(press(W), one, 'and there again')

        big = press(CC, 'cc')
        assert big[0]['app2'][1][0] > 1350 and big[0]['app2'][1][1] > 830, big[0]['app2']
        same(press(W, 'w-after-cc'), own, 'back from two taps')
        same(press(W), big, 'and big again')
        same(press(W), own, 'and back again')
        for app in ('app0', 'app1', 'app3', 'app4'):
            focus(app)
            press(CC)
        same(press(W), own, 'back after all of them')
        focus('app1')
        send('keys', CC)
        send('keys', W)
        time.sleep(1.5)
        same(look(), own, 'pressed in a hurry')
        for pause in (.12, .25, .45):
            focus('app1')
            press(C)
            send('keys', W)
            time.sleep(pause)
            send('keys', CC)
            time.sleep(1.5)
            hurry = look()
            assert hurry[2] > .99 and hurry[3] == 'app1' and hurry[0]['app1'][1][0] > 1350, ('two taps right after Alt+W', pause, hurry)
            same(press(W), own, 'back after the hurry')

        focus('app3')
        s.msg('action', 'maximize-window')
        time.sleep(.5)
        assert look()[0]['app3'][1][0] > 1300
        same(press(W), own, 'back from maximized')

        focus('app3')
        press(C)
        st = s.state()
        win = next(w for w in st['windows'] if w['app_id'] == 'app3')
        x = round(720 + (win['position'][0] + win['size'][0]/2 - st['camera'][0]) * st['zoom']) + 1
        y = round(472 - (win['position'][1] - st['camera'][1]) * st['zoom'])
        send('seat', f'drag:{x},{y},{x - 130},{y}')
        time.sleep(1)
        hand = look()
        assert 90 < win['size'][0] - hand[0]['app3'][1][0] < 160, ('the edge did not follow the mouse', win['size'], hand[0]['app3'])
        mixed = {**own[0], 'app3': hand[0]['app3']}, *own[1:]
        same(press(W, 'hand'), mixed, 'resized by hand')
        focus('app3')
        press(CC)
        same(press(W), mixed, 'resized by hand, then borrowed')

        def drag(app, by):
            """Pull the lower right corner of a window by hand, as the screen shows it."""
            st = s.state()
            win = next(w for w in st['windows'] if w['app_id'] == app)
            zoom = st['zoom']
            x = round(720 + (win['position'][0] + win['size'][0]*.35 - st['camera'][0]) * zoom)
            y = round(472 - (win['position'][1] - win['size'][1]*.35 - st['camera'][1]) * zoom)
            send('seat', f'carry:{x},{y},{x + by},{y + by}')
            return win['size']

        def keeps(what, app, old, *after):
            """The size made by hand is still there after each Alt+W."""
            time.sleep(.8)
            made = look()[0][app][1]
            if close(made, old, 8):
                return wrong.append((what, 'the mouse did not resize it', old, made))
            for turn in range(3):
                now = press(W)[0][app][1]
                if not close(now, made):
                    return wrong.append((what, f'Alt+W number {turn + 1}', 'made', made, 'now', now))

        def arranged():
            send('keys', VIEW)
            view(True)
            time.sleep(1)
            send('keys', ENTER)
            view(False)
            time.sleep(2)
            return look()

        wrong = []
        arranged()
        keeps('in the arranged view', 'app4', drag('app4', -60))
        arranged()
        focus('app2')
        press(CC)
        press(W)
        keeps('in the arranged view, after two taps', 'app2', drag('app2', -60))
        arranged()
        focus('app1')
        press(CC)
        keeps('while it is big', 'app1', drag('app1', -300))
        arranged()
        focus('app1')
        press(CC)
        keeps('a little, while it is big', 'app1', drag('app1', -18))
        arranged()
        focus('app0')
        send('keys', CC)
        keeps('right after two taps', 'app0', drag('app0', -300))
        arranged()
        focus('app3')
        s.msg('action', 'maximize-window')
        time.sleep(1)
        keeps('while it is maximized', 'app3', drag('app3', -200))
        arranged()
        focus('app3')
        wide = look()[0]['app3']
        s.msg('resize', '--id', str(next(w['id'] for w in s.state()['windows'] if w['app_id'] == 'app3')), '2400', '1400')
        press(W)
        focus('app3')
        huge = press(CC)[0]['app3'][1]
        if not (1350 < huge[0] <= 1440 and 830 < huge[1] <= 944):
            wrong.append(('two taps on a window larger than the screen', huge, wide))
        assert not wrong, '\n'.join(map(str, wrong))
        send('keys', VIEW)
        view(True)
        time.sleep(1)
        send('keys', U)
        view(False)
        time.sleep(2)
        put = look()
        seen = press(W)
        same(seen, put, 'no arrangement after U', False)


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(hands)
        try:
            exercise(s, pictures)
        except BaseException:
            log.seek(0)
            print(log.read()[-4000:], file=sys.stderr)
            raise
    print('Arrangement: back with Alt+W after centring and maximizing, hand-made sizes stay OK')


if __name__ == '__main__':
    main()
