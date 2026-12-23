#!/usr/bin/python3
"""Fuzzel picker for the canvas: window switcher and command palette.

Runs *inside* infinitycastlewm (launch widget:... / action exec), so fuzzel maps on the
canvas. The list is written by ``castle switch`` / ``castle palette``.
"""
import os
import shutil
import subprocess as sp
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
mode = sys.argv[1] if len(sys.argv) > 1 else 'windows'
runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
src = runtime / 'castle' / f'picker-{mode}.txt'
fuzzel = shutil.which('fuzzel') or '/usr/bin/fuzzel'

try:
    lines = src.read_text().splitlines()
except OSError:
    sys.exit(f'picker: no list at {src}')
lines = [l for l in lines if l.strip()]
if not lines:
    sys.exit('picker: nothing to pick')

prompt = {'windows': 'Windows   ', 'palette': 'Canvas   '}.get(mode, 'Castle   ')
cmd = [fuzzel, '--config=' + str(root / 'fuzzel.ini'),
       '--dmenu', '--prompt=' + prompt, '--width=64', '--lines=14']
try:
    r = sp.run(cmd, input='\n'.join(lines) + '\n', capture_output=True,
               text=True, timeout=120)
except (OSError, sp.TimeoutExpired) as e:
    sys.exit(f'picker: fuzzel failed: {e}')
choice = r.stdout.strip()
if not choice:
    sys.exit(0)

head = choice.split('\t', 1)[0].strip()
if mode == 'windows':
    try:
        wid = int(head)
    except ValueError:
        sys.exit('picker: bad selection')
    sp.run([str(root / 'infinitycastlewm'), 'msg', 'focus', '--id', str(wid)], check=False)
else:
    env = dict(os.environ)
    env['PATH'] = str(root) + ':' + env.get('PATH', '/usr/bin')
    sp.run(['/bin/sh', '-c', head], env=env, check=False)
