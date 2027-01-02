#!/usr/bin/python3
"""Everything chosen in Settings is still there after AsciiWm starts again and after an update.

    tests/headless/relogin.py ASCIIWM

Changes every switch, slider and row of choices, starts AsciiWm again and compares what Settings shows.
Then an update brings new defaults, "Use new defaults" is the answer, and it compares again."""
import json
from pathlib import Path
import sys
import tempfile
import time

from check import until
from rig import REPO, Stage, quiet_config

MARK = "if __name__ == '__main__':"
PROBE = '''
import json
OTHERS = {'volume', 'brightness', 'light', 'auto-background', 'file-icons', 'claude-meter', 'bar'}
HARDWARE = 'keyboard-light', 'gpu-awake', 'cpu-limit', 'fan-'
ROWS = ('side-', 'rings-', 'clock-', 'eyes-', 'sleep-', 'pc-sleep-', 'battery-', 'pulse_mode-', 'pulse_lyrics-', 'pulse_style-', 'ptr-size-', 'ptr-', 'bg-', 'group-', 'lang-')


def _named(s):
    return {n: w for n, w in s.controls.items() if not n.startswith(HARDWARE)}


def _rows(s):
    rows = {}
    for name, w in _named(s).items():
        if isinstance(w, Gtk.Button):
            row = next((r for r in sorted(ROWS, key=len, reverse=True) if name.startswith(r)), None)
            if row and name not in ('sleep-now',):
                rows.setdefault(row, []).append(name)
    return rows


def _shown(s):
    got = {n: w.get_active() for n, w in _named(s).items() if isinstance(w, Gtk.Switch)}
    got |= {n: round(w.get_value(), 2) for n, w in _named(s).items() if isinstance(w, Gtk.Range) and n not in OTHERS}
    got |= {row: next((n for n in names if s.controls[n].has_css_class('lit')), None) for row, names in _rows(s).items()}
    return got


def _write(name, data):
    path = Path(os.environ['SPOTS']) / name
    path.with_suffix('.new').write_text(json.dumps(data))
    os.replace(path.with_suffix('.new'), path)


def _steps(s):
    for name, w in list(_named(s).items()):
        if isinstance(w, Gtk.Switch) and name not in OTHERS:
            yield lambda w=w: w.set_active(not w.get_active())
        elif isinstance(w, Gtk.Range) and name not in OTHERS:
            a = w.get_adjustment()
            yield lambda w=w, a=a: w.set_value(a.get_lower() + (a.get_upper() - a.get_lower()) * .6)
    for row, names in _rows(s).items():
        if row == 'lang-':
            continue
        rest = [n for n in names if not s.controls[n].has_css_class('lit')]
        if rest:
            yield lambda n=rest[len(rest)//2]: s.controls[n].emit('clicked')


def _tell(s):
    want = Path(os.environ['SPOTS']) / 'go'
    if want.exists() and not hasattr(s, 'steps'):
        s.steps = list(_steps(s))
    if getattr(s, 'steps', None) and not s.busy and not s.waiting:
        s.steps.pop(0)()
    _write('shown', dict(shown=_shown(s), left=len(s.steps) if hasattr(s, 'steps') else 999, busy=bool(s.busy or s.waiting)))
    return True


_run = Settings.run
Settings.run = lambda s: GLib.timeout_add(350, _tell, s) and _run(s)
'''


def compare(was, now, when):
    lost = {k: (v, now.get(k)) for k, v in was.items() if now.get(k) != v}
    assert not lost, f'lost {when}: {lost}'


def main():
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1920, 1080))
        s.install()
        path = s.root/'widgets/settings.py'
        text = path.read_text()
        assert text.count(MARK) == 1
        path.write_text(text.replace(MARK, PROBE + '\n\n' + MARK))
        config = s.root/'config.toml'
        config.write_text(quiet_config(config.read_text()).replace(
            'autostart = []', f'autostart = ["{s.root}/launch --dock", "{s.root}/launch --bar", "{s.root}/awm helpers", "{s.root}/eye-start"]'))
        (s.root/'.package-defaults').write_bytes(config.read_bytes())
        prefs = s.home/'.local/state/awm/panel.json'
        spots = s.tmp/'spots'
        spots.mkdir()

        def panel():
            (spots/'shown').unlink(missing_ok=True)
            s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} /usr/bin/python3 {path}')
            until((spots/'shown').exists, 'Settings', 30)
            time.sleep(3)

        def shown():
            return json.loads((spots/'shown').read_text())

        def parts():
            st = s.state()
            return {n: any(x.endswith('-' + n) for x in st['layers']) or any((w['app_id'] or '').endswith('.' + n) for w in st['pinned'])
                    for n in ('bar', 'dock', 'hud')}

        try:
            with s.up():
                until(lambda: parts() == dict(bar=True, dock=True, hud=False), 'bar and dock', 30)
                panel()
                before = shown()['shown']
                (spots/'go').touch()
                until(lambda: shown()['left'] == 0 and not shown()['busy'], 'every control was changed', 150)
                time.sleep(4)
                chosen = shown()['shown']
                changed = [k for k in chosen if chosen[k] != before.get(k)]
                print(f'{len(changed)} of {len(chosen)} changed; the same:', sorted(set(chosen) - set(changed)))
                assert len(changed) > 30
                until(lambda: parts() == dict(bar=True, dock=False, hud=True), 'dock off, small clock on', 10)
                s.awm('widgets', 'toggle')
                until(lambda: not any(parts().values()), 'all hidden for now', 10)
            (spots/'go').unlink()
            with s.up():
                until(lambda: parts() == dict(bar=True, dock=False, hud=True), 'the same parts after a login', 30)
                time.sleep(3)
                assert parts() == dict(bar=True, dock=False, hud=True), parts()
                panel()
                compare(chosen, shown()['shown'], 'after a login')
            print('After a login: all there')
            mine = config.read_bytes()
            fresh = s.tmp/'fresh.toml'
            fresh.write_text((s.root/'.package-defaults').read_text().replace('fit_padding = 60.0', 'fit_padding = 61.0'))
            offer = [sys.executable, '-B', REPO/'lib/widgets/config_offer.py', 'deploy', s.root, fresh]
            sys.path.insert(0, str(REPO/'lib/widgets'))
            import config_offer
            (s.root/'.config-decision').write_text(f'next {config_offer.digest(mine)} reset')
            s.run(*offer, 'next', '')
            assert b'fit_padding = 61.0' in config.read_bytes() and (s.root/'config.toml.previous').read_bytes() == mine
            with s.up():
                until(lambda: parts() == dict(bar=True, dock=False, hud=True), 'the same parts after an update', 30)
                panel()
                compare(chosen, shown()['shown'], 'after an update with new defaults')
            print('After an update with new defaults: all there')
            json.loads(prefs.read_text())
        except BaseException:
            log.seek(0)
            print(log.read()[-3000:], file=sys.stderr)
            raise
    print('Settings: every choice survives a login and an update OK')


if __name__ == '__main__':
    main()
