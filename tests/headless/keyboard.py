#!/usr/bin/python3
"""Keyboard languages: added, used, ordered and removed in Settings, then typed with real keys.

    tests/headless/keyboard.py ASCIIWM [PICTURES]
"""
import json
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time
import tomllib

from check import HERE, until, verify_peer
from rig import Stage, quiet_config

PROBE = '''
def _tell(s):
    import json
    cx, cy = s.corner()
    found = {}
    for name, w in s.typing.controls.items():
        ok, r = w.compute_bounds(s.win)
        if ok and w.get_mapped():
            found[name] = [cx+r.get_x()+r.get_width()/2, cy+r.get_y()+r.get_height()/2, w.has_css_class('lit'), w.get_sensitive()]
    ok, r = s.typing.entry.compute_bounds(s.win)
    if ok and s.typing.entry.get_mapped():
        found['entry'] = [cx+r.get_x()+r.get_width()/2, cy+r.get_y()+r.get_height()/2, False, True]
    a = s.scroll.get_vadjustment()
    out = os.environ['SPOTS']
    Path(out + '.new').write_text(json.dumps(dict(at=found, text=s.typing.entry.get_text(), high=[a.get_upper(), a.get_page_size()])))
    os.replace(out + '.new', out)
    return True


_run = Settings.run
Settings.run = lambda s: GLib.timeout_add(80, _tell, s) and _run(s)
'''
Q, ENTER, ALT, SHIFT, CTRL, SUPER, SPACE = 16, 28, 56, 42, 29, 125, 57


def exercise(s, pictures):
    for name, libs in (('drag', []), ('keys', ['-lxkbcommon'])):
        kind = {'drag': 'seat', 'keys': 'keys'}[name]
        for mode, output in (('client-header', f'{kind}.h'), ('private-code', f'{kind}-code.c')):
            s.run('wayland-scanner', mode, HERE/f'{kind}.xml', s.tmp/output)
        s.run('cc', f'-I{s.tmp}', HERE/f'{name}.c', s.tmp/f'{kind}-code.c', '-lwayland-client', *libs, '-o', s.tmp/name)
    path, mark = s.root/'widgets/settings.py', "if __name__ == '__main__':"
    text = path.read_text()
    assert text.count(mark) == 1
    path.write_text(text.replace(mark, PROBE + '\n\n' + mark))
    lib = s.root/'awmlib.py'
    lib.write_text(lib.read_text() + '\n\ndef is_session(pid=None):\n    return True\n')
    prefs = s.home/'.local/state/awm/panel.json'
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text(json.dumps({'page': 'system'}))
    spots, typed = s.tmp/'spots.json', s.tmp/'typed'

    def outside(program, *args):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([s.tmp/program, str(sock.fileno()), *args], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=12)

    def shown():
        return json.loads(spots.read_text())

    def click(name):
        until(lambda: name in shown()['at'], name)
        time.sleep(.5)
        x, y, _, works = shown()['at'][name]
        assert works, name + ' cannot be clicked'
        outside('drag', f'click:{round(x)},{round(y * 944 / s.size[1])}')

    def search(text):
        click('entry')
        s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'wtype', text)
        until(lambda: shown()['text'] == text, 'typed ' + text)
        time.sleep(.3)

    def kept():
        return tomllib.loads((s.root/'config.toml').read_text())

    def layouts():
        return kept().get('input', {}).get('keyboard', {}).get('layout')

    def now():
        return s.state()['layout_short']

    def shot(name):
        time.sleep(.5)
        if pictures:
            s.run('grim', pictures/f'keyboard-{name}.png')

    def panel(on):
        s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} {s.root}/awmw toggle settings')
        until(lambda: ('awm-settings' in s.state()['layers']) is on, 'the panel')
        time.sleep(1.5)

    def writes(*keys):
        before = len(typed.read_bytes())
        outside('keys', *map(str, keys))
        time.sleep(.3)
        return typed.read_bytes()[before:].decode()

    with s.up():
        panel(True)
        until(lambda: 'kbd-use-0' in shown()['at'], 'the list')
        assert layouts() is None and 'kbd-off-0' not in shown()['at']
        shot('start')
        search('french')
        shot('search')
        click('kbd-add-fr')
        until(lambda: layouts() == 'us,fr', 'French is added')
        until(lambda: 'kbd-use-1' in shown()['at'] and shown()['text'] == '', 'French in the list')
        assert now() == 'us', 'adding one does not change what you type'
        assert kept()['keybindings']['alt+shift'] == 'switch-layout next'
        click('kbd-use-1')
        until(lambda: now() == 'fr' and shown()['at']['kbd-use-1'][2], 'French in use')
        search('russian')
        click('kbd-add-ru')
        until(lambda: layouts() == 'us,fr,ru', 'Russian is added')
        until(lambda: now() == 'fr', 'French stays in use')
        until(lambda: 'kbd-use-2' in shown()['at'], 'three in the list')
        shot('three')
        print('page', shown()['high'])
        panel(False)

        wid = s.open(f"foot --app-id=typing sh -c 'stty raw -echo; cat > {typed}'", 'typing')
        s.msg('focus', '--id', str(wid))
        until(typed.exists, 'the terminal')
        time.sleep(1)
        got = [writes(Q)]
        for _ in range(3):
            got.append(writes(f'{ALT}+{SHIFT}', Q))
        print('Alt + Shift', got)
        assert got == ['a', 'й', 'q', 'a'], got

        panel(True)
        click('kbd-key-super+space')
        until(lambda: kept()['keybindings'].get('super+space') == 'switch-layout next', 'Super + Space')
        assert kept()['keybindings']['alt+shift'] == 'none'
        assert now() == 'fr'
        panel(False)
        s.msg('focus', '--id', str(wid))
        time.sleep(.5)
        got = [writes(f'{SUPER}+{SPACE}', Q), writes(f'{ALT}+{SHIFT}', Q), writes(f'{SUPER}+{SPACE}', Q)]
        print('Super + Space', got)
        assert got == ['й', 'й', 'q'], got

        panel(True)
        click('kbd-up-1')
        until(lambda: layouts() == 'fr,us,ru', 'French first')
        until(lambda: now() == 'us', 'English stays in use')
        until(lambda: shown()['at']['kbd-use-1'][2], 'and is lit')
        click('kbd-off-1')
        until(lambda: layouts() == 'fr,ru', 'English is gone')
        until(lambda: 'kbd-use-2' not in shown()['at'], 'two in the list')
        assert not shown()['at']['kbd-off-0'][3], 'the last Latin keyboard stays'
        for word, name in (('dvorak', 'us-dvorak'), ('german', 'de')):
            search(word)
            click('kbd-add-' + name)
            until(lambda: kept()['input']['keyboard']['layout'].endswith(name.split('-')[0]), word)
        until(lambda: 'kbd-use-3' in shown()['at'] and 'entry' not in shown()['at'], 'four are enough')
        assert (layouts(), kept()['input']['keyboard']['variant']) == ('fr,ru,us,de', ',,dvorak,')
        shot('four')
        panel(False)


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(quiet_config)
        try:
            exercise(s, pictures)
        except Exception:
            log.seek(0)
            print(log.read()[-1500:])
            raise
    print('Keyboard: languages added, used, ordered and removed, and real keys switch between them OK')


if __name__ == '__main__':
    main()
