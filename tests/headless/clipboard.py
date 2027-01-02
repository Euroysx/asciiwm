#!/usr/bin/python3
"""The clipboard card records copies, follows them while it is open and forgets them all on two clicks.

    tests/headless/clipboard.py ASCIIWM [PICTURES]
"""
import json
import os
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, until, verify_peer
from rig import Stage, quiet_config

MARK = "card.present(GLib.MainLoop())"
PROBE = '''
import json, os
from pathlib import Path
draws = [0]
_draw = draw


def draw(*a):
    draws[0] += 1
    _draw(*a)


def _tell():
    ok, b = clear.compute_bounds(card.win)
    rows, line = 0, items.get_first_child()
    while line:
        rows, line = rows + isinstance(line, Gtk.Box), line.get_next_sibling()
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps(dict(texts=list(entries.values()), rows=rows, draws=draws[0], status=status.get_text(),
        label=clear.get_label(), at=[b.get_x() + b.get_width()/2, b.get_y() + b.get_height()/2])))
    os.replace(out + '.new', out)
    return True


GLib.timeout_add(40, _tell)
'''


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        for mode, output in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
            s.run('wayland-scanner', mode, HERE/'seat.xml', s.tmp/output)
        s.run('cc', f'-I{s.tmp}', HERE/'drag.c', s.tmp/'seat.c', '-lwayland-client', '-o', s.tmp/'drag')
        path, spots = s.root/'widgets/clipboard.py', s.tmp/'spots.json'
        text = path.read_text()
        assert text.count(MARK) == 1
        path.write_text(text.replace(MARK, PROBE + '\n\n' + MARK))
        now = lambda: json.loads(spots.read_text())
        db = s.home/'.cache/cliphist/db'

        def copy(what, *more):
            sp.run(['wl-copy', *more], input=what, env=s.inner(), stdout=sp.DEVNULL, stderr=sp.DEVNULL, check=True, timeout=5)

        def watchers():
            return [p for p in Path('/proc').glob('[0-9]*') if p.stat().st_uid == os.getuid() and is_ours(p)]

        def is_ours(p):
            try:
                return b'cliphist' in (p/'cmdline').read_bytes() and (p/'cmdline').read_bytes().startswith(b'wl-paste') and \
                    os.fsencode(s.home) in (p/'environ').read_bytes()
            except OSError:
                return False

        def click():
            w = next(w for w in s.state()['windows'] if w['app_id'] == 'awm-clipboard')
            st = s.state()
            x = 720 + (w['position'][0] - st['camera'][0]) - w['size'][0]/2 + now()['at'][0]
            y = 472 - (w['position'][1] - st['camera'][1]) - w['size'][1]/2 + now()['at'][1]
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(s.rt/'wayland-1'))
                verify_peer(sock, s.sway.pid)
                sp.run([s.tmp/'drag', str(sock.fileno()), f'click:{round(x)},{round(y)}'], env=s.env, pass_fds=(sock.fileno(),),
                       check=True, timeout=12)

        try:
            with s.up():
                s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} /usr/bin/python3 {path}')
                until(spots.exists, 'the card', 30)
                until(lambda: len(watchers()) == 2, 'both recorders', 10)
                time.sleep(.6)
                slowest = 0
                for n in range(25):
                    copy(f'copy {n}'.encode())
                    start = time.monotonic()
                    until(lambda: now()['texts'][:1] == [f'copy {n}'], f'copy {n} on the card', 5)
                    slowest = max(slowest, time.monotonic() - start)
                picture = s.tmp/'a.png'
                s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', '-g', '0,0 90x60', picture)
                copy(picture.read_bytes(), '--type', 'image/png')
                until(lambda: 'binary data' in now()['texts'][0], 'a picture', 5)
                copy(b'hunter2', '--sensitive')
                time.sleep(1)
                assert not any('hunter2' in t for t in now()['texts']), 'a secret was saved'
                assert len(now()['texts']) == now()['rows'] == 26, now()
                still = now()['draws']
                time.sleep(2)
                assert now()['draws'] == still, 'the card keeps redrawing'
                if pictures:
                    s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/'clipboard.png')
                label = now()['label']
                click()
                until(lambda: now()['label'] != label, 'the question', 5)
                assert len(now()['texts']) == 26
                if pictures:
                    s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/'clipboard-sure.png')
                until(lambda: now()['label'] == label, 'the question goes away', 8)
                click()
                until(lambda: now()['label'] != label, 'the question again', 5)
                click()
                until(lambda: now()['texts'] == [] and not now()['rows'], 'an empty list', 5)
                time.sleep(.5)
                assert not db.exists() or b'copy 7' not in db.read_bytes(), 'old copies are still in the file'
                if pictures:
                    s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'grim', pictures/'clipboard-empty.png')
                copy(b'after')
                until(lambda: now()['texts'] == ['after'], 'copies after clearing', 5)
                assert len(watchers()) == 2
            print(f'Clipboard: 25 copies and a picture shown at once (slowest {slowest*1000:.0f} ms), secrets left out, cleared with two clicks OK')
        except BaseException:
            log.seek(0)
            print(log.read()[-3000:], spots.read_text()[-600:] if spots.exists() else '', file=sys.stderr)
            raise


if __name__ == '__main__':
    main()
