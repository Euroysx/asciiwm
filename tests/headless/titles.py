#!/usr/bin/python3
import json
import os
from pathlib import Path
import sys
import tempfile
import time

import cairo

from lyrics_window import tool
from rig import Stage, quiet_config

NAMES = {'hermes': '~: hermes - hermes', 'long': 'Volatility 90 Index, M15 - MetaTrader 5 - Netting - [chart 3 of 12] - Deriv demo account',
         'mixed': 'Caf\u00e9 \u2014 \u65e5\u672c\u8a9e #7', 'arabic': '\u0645\u0631\u062d\u0628\u0627 \u0628\u0627\u0644\u0639\u0627\u0644\u0645'}


def black(text):
    assert 'title_bar_style = "ascii"' in text and 'bg_color = "#000000"' in text
    return quiet_config(text)


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1440, 944))
        s.install(black)
        drag = tool(s)
        ids = {}

        def bar(name):
            st = s.state()
            win = next(w for w in st['windows'] if w['id'] == ids[name])
            (cx, cy), (w, h) = st['camera'], win['size']
            return round(720 + win['position'][0] - cx - w/2), round(472 - win['position'][1] + cy - h/2), w, 30

        def shot(kind, name):
            x, y, w, h = bar(name)
            path = s.tmp/f'{kind}-{name}.png'
            s.run('grim', '-g', f'{x},{y} {w}x{h}', path)
            if pictures:
                (pictures/path.name).write_bytes(path.read_bytes())
            image = cairo.ImageSurface.create_from_png(str(path))
            data, stride = bytes(image.get_data()), image.get_stride()
            return [[max(data[r*stride + c*4:r*stride + c*4 + 3]) for c in range(w)] for r in range(h)]

        def tall(rows):
            return sum(any(v > 110 for v in row[len(row)//2 - 60:len(row)//2 + 60]) for row in rows)
        try:
            with s.up():
                for n, (name, title) in enumerate(NAMES.items()):
                    env = f'env TITLE={json.dumps(title, ensure_ascii=False)}'
                    ids[name] = s.open(f"{env} sh -c 'exec foot -T \"$TITLE\" -W 90x7 -o cursor.blink=no -o locked-title=yes sleep 900'", 'foot')
                    s.msg('move', '--id', str(ids[name]), '0', str(300 - 190*n))
                s.msg('camera', '0', '0')
                s.settle()
                drag('click:1400,930')
                time.sleep(1.5)
                big = {name: shot('ascii', name) for name in NAMES}
                for name, rows in big.items():
                    assert tall(rows) >= (12 if name == 'arabic' else 18), f'{name}: {tall(rows)} rows of ink'
                    assert max(rows[2][40:80]) < 40, f'{name}: the bar is not black'
                if pictures:
                    s.run('grim', pictures/'desktop.png')
                x, y, w, h = bar('hermes')
                drag(f'move:{x + w//2},{y + 15}')
                time.sleep(1)
                assert shot('mouse', 'hermes') != big['hermes'], 'the letters glow under the mouse'
                config = s.root/'config.toml'
                config.write_text(config.read_text().replace('title_bar_height = 30', 'title_bar_height = 24'))
                s.msg('action', 'reload-config')
                drag('move:1400,930')
                time.sleep(1.5)
                assert tall(shot('low', 'hermes')) < 18, 'a low bar keeps the small letters'
        except Exception:
            log.seek(0)
            print(log.read()[-3500:])
            raise
    print('Titles: letters built from characters on a black bar, in every script, and small ones on a low bar OK')


if __name__ == '__main__':
    main()
