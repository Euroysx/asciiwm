#!/usr/bin/python3
"""Lists on the canvas: window switcher and command palette.

Runs *inside* asciiwm (launch widget:... / action exec), so the list opens on the
canvas. The list is written by ``awm switch`` / ``awm palette``.
"""
import os
import subprocess as sp
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
sys.path.insert(0, str(root))
import awmlib as dl  # noqa: E402

mode = sys.argv[1] if len(sys.argv) > 1 else 'windows'
runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
src = runtime / 'awm' / f'picker-{mode}.txt'

try:
    lines = src.read_text().splitlines()
except OSError:
    sys.exit(f'picker: no list at {src}')
lines = [l for l in lines if l.strip()]
if not lines:
    sys.exit('picker: nothing to pick')

rows = []
for line in lines:
    _head, _, text = line.partition('\t')
    kind, _, rest = text.partition('   ')
    name, _, about = rest.strip().partition(' · ')
    rows.append({'name': name or kind, 'about': about or (kind if name else '')})
title, prompt = {'windows': ('WINDOWS', 'Go to a window'), 'palette': ('CANVAS', 'Run a command')}.get(mode, ('CANVAS', ''))
try:
    choice = dl.choose(title, rows, prompt, 64)
except (OSError, sp.TimeoutExpired) as e:
    sys.exit(f'picker: {e}')
if choice is None:
    sys.exit(0)

head = lines[choice].split('\t', 1)[0].strip()
if mode == 'windows':
    try:
        wid = int(head)
    except ValueError:
        sys.exit('picker: bad selection')
    sp.run([str(root / 'asciiwm'), 'msg', 'focus', '--id', str(wid)], check=False)
else:
    env = dict(os.environ)
    env['PATH'] = str(root) + ':' + env.get('PATH', '/usr/bin')
    sp.run(['/bin/sh', '-c', head], env=env, check=False)
