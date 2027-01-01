#!/usr/bin/python3
"""Arrange windows and the sound cards with a real keyboard and mouse, on a private desktop with a made-up sound card.

    tests/headless/arrange_windows.py ASCIIWM [PICTURES] [PREFS]
"""
import json
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, REPO, until, verify_peer
from rig import Stage, quiet_config

sys.path[:0] = [str(REPO/'lib/widgets'), str(REPO/'lib')]
import formations

VIEW = '56+42+30'
ENTER, RIGHT, TAB, U, ESC = '28', '106', '15', '22', '1'
FULL = {'front-left': {'value': 32768}, 'front-right': {'value': 32768}}
CARD = {'sinks': [{'index': 1, 'name': 'pc', 'description': 'Speakers', 'mute': False, 'volume': FULL, 'balance': 0, 'ports': []},
                  {'index': 2, 'name': 'box', 'description': 'Party box', 'mute': False, 'volume': FULL, 'balance': 0, 'ports': []}],
        'sources': [{'index': 3, 'name': 'inside', 'description': 'Digital Microphone', 'mute': False, 'volume': FULL, 'ports': []}],
        'sink-inputs': [{'index': 8, 'mute': False, 'volume': FULL, 'properties': {'application.name': 'Music player'}}],
        'source-outputs': [{'index': 9, 'source': 3, 'mute': False, 'volume': FULL, 'properties': {'application.name': 'Voice chat'}}]}
PACTL = """#!/bin/bash
echo "$*" >> "$SPY/log"
case "$*" in
  "-f json list "*) cat "$SPY/${@: -1}";;
  get-default-sink) echo pc;;
  get-default-source) echo inside;;
  subscribe) exec sleep 1000;;
esac
"""
PROBE = '''

def _spots(bar):
    found = {}
    for name in ('volume', 'mic'):
        ok, b = getattr(bar, name).compute_bounds(bar.win)
        if ok and getattr(bar, name).get_mapped():
            x, y = bar.skin.origin() if bar.skin else (0, 0)
            found[name] = [x + b.get_x() + b.get_width()/2, y + b.get_y() + b.get_height()/2]
    Path(os.environ['SPY'], 'spots').write_text(json.dumps(found))
    return True


_run = Bar.run
Bar.run = lambda bar: GLib.timeout_add(200, _spots, bar) and _run(bar)


'''
MARK = "if __name__ == '__main__':"


def exercise(s, pictures, prefs):
    for mode, output in (('client-header', 'keys.h'), ('private-code', 'keys-code.c')):
        s.run('wayland-scanner', mode, HERE/'keys.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'keys.c', s.tmp/'keys-code.c', '-lwayland-client', '-lxkbcommon', '-o', s.tmp/'keys')
    for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
    s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
    path = s.root/'widgets/bar.py'
    text = path.read_text()
    assert text.count(MARK) == 1
    path.write_text(text.replace(MARK, PROBE + MARK))
    choices = s.home/'.local/state/awm/panel.json'
    choices.parent.mkdir(parents=True, exist_ok=True)
    choices.write_text(json.dumps(prefs))
    spy = s.tmp/'spy'
    spy.mkdir()
    for name, text in (('pactl', PACTL), ('wpctl', '#!/bin/bash\n[[ $1 == get-volume ]] && echo "Volume: 0.50"\nexit 0\n'),
                       ('parec', '#!/bin/bash\nexec head -c 400000 /dev/urandom\n'), ('pw-play', '#!/bin/bash\necho play "$*" >> "$SPY/log"\n')):
        (spy/name).write_text(text)
        (spy/name).chmod(0o755)
    for name, what in CARD.items():
        (spy/name).write_text(json.dumps(what))
    s.env.update(SPY=str(spy), PATH=f'{spy}:{s.env.get("PATH", "/usr/bin:/bin")}')

    def send(tool, *what):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/tool, str(sock.fileno()), *what], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=20)

    def picture(name):
        if pictures:
            s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/f'{name}.png')

    def view(open_):
        until(lambda: ('awm-arrange' in s.state()['layers']) == open_, f'the view is {"open" if open_ else "closed"}', 12)

    def apps():
        return {w['app_id']: w for w in s.state()['windows'] if not w['app_id'].startswith('awm-')}

    def still():
        last = None
        for _ in range(60):
            now = [(w['position'], w['size']) for w in apps().values()], s.state()['zoom'], s.state()['camera']
            if now == last:
                return
            last = now
            time.sleep(.5)
        raise RuntimeError('the windows never came to rest')

    def check(key, places, first):
        send('keys', VIEW)
        view(True)
        time.sleep(1.2)
        send('keys', *key)
        view(False)
        time.sleep(.6)
        still()
        st = s.state()
        wide, high = s.size
        found = sorted(apps().values(), key=lambda w: (w['app_id'] != first, w['id']))
        zoom = formations.plan(places, s.size, (0, 58, 0, 0))[0]
        assert abs(st['zoom'] - zoom) < .02, (key, st['zoom'], zoom)
        boxes = []
        for w in found:
            x, y = wide/2 + (w['position'][0] - st['camera'][0]) * st['zoom'], high/2 - (w['position'][1] - st['camera'][1]) * st['zoom']
            a, b = w['size'][0] * st['zoom'], w['size'][1] * st['zoom']
            boxes.append((x - a/2, y - b/2, a, b))
            assert x - a/2 >= -1 and y - b/2 >= 57 and x + a/2 <= wide + 1 and y + b/2 <= high + 1, (key, w['app_id'], boxes[-1])
        assert formations.apart([tuple(round(v) for v in (x, y, a - 1, b - 1)) for x, y, a, b in boxes]), (key, boxes)
        for (x, y, a, b), (px, py, pw, ph) in zip(boxes, places):
            at = (px + pw/2) * wide, 58 + (py + ph/2) * (high - 58)
            assert abs(x + a/2 - at[0]) < 12 and abs(y + b/2 - at[1]) < 12, (key, (x + a/2, y + b/2), at)
        assert next(w['app_id'] for w in found if w['is_focused']) == first, (key, 'focus')

    with s.up():
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} {s.root}/awm widgets on bar')
        until((spy/'spots').exists, 'the bar', 30)
        send('keys', VIEW)
        view(True)
        time.sleep(1)
        picture('empty')
        send('keys', ESC)
        view(False)
        for n in range(7):
            wid = str(s.open(f'foot --app-id app{n} sh -c "ls --color=always -la /usr/bin | head -{20 + 9*n}; sleep 1000"', f'app{n}'))
            s.msg('resize', '--id', wid, str(700 + 60*n), str(500 + 30*n))
            s.msg('move', '--id', wid, str(1600*n), str(-700*(n % 3)))
        s.msg('focus', '--id', str(apps()['app3']['id']))
        s.settle()
        time.sleep(.5)
        before = {k: (w['position'], w['size']) for k, w in apps().items()}
        look = s.state()['camera'], s.state()['zoom']
        options = formations.options(7, s.size[0] / (s.size[1] - 58))
        names = [name for name, _ in options]
        send('keys', VIEW)
        view(True)
        time.sleep(2.5)
        picture('view')
        send('keys', RIGHT, RIGHT, RIGHT)
        time.sleep(.8)
        picture('view-4')
        assert {k: (w['position'], w['size']) for k, w in apps().items()} == before, 'looking moved a window'
        send('keys', VIEW)
        view(False)
        check([ENTER], options[0][1], 'app3')
        picture('done-first')
        at = names.index('4 × 2 × 2')
        check([RIGHT] * at + [ENTER], options[at][1], 'app3')
        picture('done-422')
        send('keys', VIEW)
        view(True)
        time.sleep(1)
        picture('view-undo')
        send('keys', U)
        view(False)
        time.sleep(1)
        still()
        check(['10' if 'Orbit' == names[8] else str(names.index('Main and side') + 2)], options[8 if 'Orbit' == names[8] else names.index('Main and side')][1], 'app3')
        picture('done-main')
        send('keys', VIEW)
        view(True)
        time.sleep(.8)
        send('keys', U)
        view(False)
        time.sleep(1)
        still()

        card = {}
        for name, app in (('volume', 'awm-volume'), ('mic', 'awm-mic')):
            x, y = json.loads((spy/'spots').read_text())[name]

            def shown():
                card.clear()
                card.update(next((w for w in s.state()['pinned'] if w['app_id'] == app), {}))
                return bool(card)
            send('drag', f'menu:{round(x)},{round(y)}')
            until(shown, f'the {name} card', 15)
            time.sleep(2)
            picture('card-' + name)
            middle = s.size[0]/2 + card['position'][0]
            assert abs(middle - min(x, s.size[0] - card['size'][0]/2 - 8)) < 6, (name, middle, x)
            send('drag', f'menu:{round(x)},{round(y)}')
            until(lambda: not shown(), f'the {name} card closes', 10)
        return names


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    prefs = json.loads(sys.argv[3]) if len(sys.argv) > 3 else {}
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        try:
            names = exercise(s, pictures, prefs)
        except BaseException:
            log.seek(0)
            print(log.read()[-5000:], file=sys.stderr)
            for f in (s.home/'.local/state/awm/widgets').glob('*.log'):
                print(f.name, f.read_text()[-2500:], file=sys.stderr)
            raise
    print('Arrange windows: looks without moving, arranges, puts back; sound cards open below their icons OK', names)


if __name__ == '__main__':
    main()
