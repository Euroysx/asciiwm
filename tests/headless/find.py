#!/usr/bin/python3
"""Search in the settings panel, typed on a private desktop.

    tests/headless/find.py ASCIIWM [PICTURES] [WIDTH HEIGHT]
"""
import json
from pathlib import Path
import sys
import tempfile
import time

from check import until
from rig import Stage, quiet_config

PROBE = """
def _tell(s):
    a = s.scroll.get_vadjustment()
    def seen(w):
        ok, b = w.compute_bounds(s.scroll)
        return ok and b.get_y() >= 0 and b.get_y() + b.get_height() <= s.scroll.get_height() + 1
    Path(os.environ['SPOTS'] + '.new').write_text(json.dumps(dict(query=s.search.get_text(), hits=[(e['text'], e['page'], e['section']) for e in s.hits],
        page=s.pages.get_visible_child_name(), kept=s.page, spot=bool(s.spot), inside=bool(s.spot) and seen(s.spot), size=len(s.index),
        wide=s.outer.measure(Gtk.Orientation.HORIZONTAL, -1)[0], room=s.scroll.get_width())))
    os.replace(os.environ['SPOTS'] + '.new', os.environ['SPOTS'])
    return True


import json
_run = Settings.run
Settings.run = lambda s: GLib.timeout_add(50, _tell, s) and _run(s)
"""


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    size = tuple(map(int, sys.argv[3:5])) if len(sys.argv) > 4 else (1920, 1080)
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=size)
        s.install(quiet_config)
        path, mark = s.root/'widgets/settings.py', "if __name__ == '__main__':"
        text = path.read_text()
        assert text.count(mark) == 1
        path.write_text(text.replace(mark, PROBE + '\n\n' + mark))
        lib = s.root/'awmlib.py'
        lib.write_text(lib.read_text() + '\n\ndef is_session(pid=None):\n    return True\n')
        spots = s.tmp/'spots.json'
        shown = lambda: json.loads(spots.read_text())

        def shot(name):
            if pictures:
                s.run('grim', pictures/f'{name}.png')

        def type_in(*args):
            s.run('env', 'WAYLAND_DISPLAY=wayland-2', 'wtype', *args)
        try:
            with s.up():
                s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} /usr/bin/python3 {s.root}/widgets/settings.py')
                until(spots.exists, 'the panel', 30)
                time.sleep(2)
                assert shown()['size'] > 150, shown()
                assert shown()['wide'] <= shown()['room'], ('too wide', shown())
                shot('settings')
                for query, want in (('blur', 'Blur background'), ('dnd', 'Do not disturb'), ('blue light', 'Night light'), ('volum', 'Volume'),
                                    ('dragon', 'Dragon'), ('usb', 'USB drives'), ('azerty', 'Keyboard'), ('brigthness', 'Brightness'), ('lyrics', 'Lyrics'), ('zzzz', None)):
                    type_in(query)
                    until(lambda: shown()['query'] == query and shown()['page'] == 'found', 'typed ' + query, 6)
                    hits = [h[0] for h in shown()['hits']]
                    print(f'{query:12}', shown()['hits'][:4])
                    assert (hits[0] == want) if want else not hits, (query, hits)
                    if query == 'blur':
                        time.sleep(.4)
                        shot('found')
                    if want:
                        type_in('-k', 'Return')
                        until(lambda: shown()['spot'] and shown()['page'] == shown()['kept'], 'there', 4)
                        until(lambda: shown()['inside'], 'in view ' + query, 3)
                        time.sleep(.45)
                        shot('at-' + query.replace(' ', '-'))
                        until(lambda: not shown()['spot'], 'the frame leaves', 4)
                    else:
                        type_in('-k', 'Escape')
                        until(lambda: shown()['query'] == '' and shown()['page'] == shown()['kept'], 'Escape clears first', 4)
                assert 'awm-settings' in s.state()['layers']
                type_in('-k', 'Escape')
                until(lambda: 'awm-settings' not in s.state()['layers'], 'Escape closes then', 5)
        except Exception:
            log.seek(0)
            print(*log.read().split('\n')[-25:], sep='\n')
            print(spots.read_text() if spots.exists() else 'no panel')
            raise
    print('Settings: search finds, goes there and shows the place OK')


if __name__ == '__main__':
    main()
