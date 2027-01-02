import json
import os
import re
import shutil
import socket
import sqlite3
import time
from contextlib import closing
from pathlib import Path


HOME = Path.home()
STATE = Path(os.getenv('XDG_STATE_HOME') or HOME / '.local/state') / 'asciiguard'
DATA = Path(os.getenv('XDG_DATA_HOME') or HOME / '.local/share') / 'asciiguard'
SOCK = str(os.getenv('ASCIIGUARD_CLAMD') or DATA / 'run/clamd.sock')


def binary():
    return shutil.which(str(HOME / '.local/bin/asciiguard')) or shutil.which('asciiguard')


def launch(start):
    exe = binary()
    if not exe:
        return
    for cmd in [('foot', '--app-id=asciiguard', '--title=AsciiGuard',
                 '--override=pad=0x0',
                 '--override=colors-dark.background=0c111c',
                 '--override=colors-light.background=0c111c'),
                ('kitty', '--class', 'asciiguard', '--title', 'AsciiGuard'),
                ('alacritty', '--class', 'asciiguard', '-t', 'AsciiGuard', '-e')]:
        if shutil.which(cmd[0]) and start(*cmd, exe):
            return


def watcher():
    try:
        d = json.loads((STATE / 'watch.json').read_text())
        if d['pid'] > 0 and d['directories'] > 0 and 0 <= time.time() - d['at'] < 90:
            os.kill(d['pid'], 0)
            root = ''.join(c for c in Path(d['root']).name if c.isprintable())[:32]
            return root, int(d['rules']), int(d.get('review', 0)), int(d.get('partial', 0))
    except (OSError, ValueError, TypeError, KeyError, OverflowError, RecursionError):
        pass
    return None


def engine():
    try:
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(.5)
            sock.connect(SOCK)
            sock.sendall(b'zVERSION\0')
            version = re.match(rb'ClamAV [0-9.]+(?=/)', sock.recv(256))
            if version:
                return version[0].decode('ascii')
    except (OSError, ValueError):
        pass
    return None


def summary():
    try:
        uri = (STATE / 'events.sqlite').as_uri() + '?mode=ro'
        with closing(sqlite3.connect(uri, uri=True, timeout=.15)) as db:
            row = db.execute("SELECT body FROM events WHERE json_extract(body, '$.status')='SUMMARY' "
                             "ORDER BY id DESC LIMIT 1").fetchone()
        if row:
            d = json.loads(row[0])
            return time.strftime('%m/%d %H:%M', time.localtime(d['timestamp'])), int(d['review']), int(d['partial'])
    except (OSError, sqlite3.Error, TypeError, KeyError, ValueError, OverflowError, RecursionError):
        return False
    return None


def sample():
    return (watcher(), engine(), summary()) if binary() else None


def describe(data, t):
    watch, clam, last = data
    healthy = bool(watch and watch[1] > 0 and clam)
    warning = last is False or bool(last and any(last[1:]))
    lines = ['AsciiGuard']

    def counts(review, partial):
        return f"{t('Review')}: {review}  ·  {t('Incomplete')}: {partial}"

    if watch:
        root, rules, review, partial = watch
        lines.append(f"{t('Watching')}: {root}")
        if review or partial:
            lines.append(counts(review, partial))
        warning |= bool(review or partial or rules <= 4)
    else:
        lines.append(t('Watcher offline'))
    lines.append((clam or t('ClamAV offline')) + (f"  ·  YARA-X: {watch[1]} {t('rules')}" if watch else ''))
    if last:
        lines.extend([f"{t('Last scan')}  ·  {last[0]}", counts(*last[1:])])
    elif last is False:
        lines.append(t('History unavailable'))
    lines.append(t('Click to open'))
    glyph = 'gpp_bad' if not healthy else 'gpp_maybe' if warning else 'gpp_good'
    return glyph, healthy, warning or not healthy, '\n'.join(lines)
