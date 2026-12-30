#!/usr/bin/python3
"""Use an installed package on a private headless desktop. Usage: package_use.py first|update"""
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess as sp
import sys
import time

home, runtime = Path.home(), Path(os.environ['XDG_RUNTIME_DIR'])
root, config = home/'.local/share/asciiwm', home/'.local/share/asciiwm/config.toml'
env = dict(os.environ, WLR_BACKENDS='headless', WLR_LIBINPUT_NO_DEVICES='1', WLR_RENDERER='pixman', LIBGL_ALWAYS_SOFTWARE='1',
           LP_NUM_THREADS='4', GTK_A11Y='none', NO_AT_BRIDGE='1', XDG_SESSION_TYPE='wayland')
log = open(home/'use.log', 'a')


def until(test, what, seconds=60):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        got = test()
        if got:
            return got
        time.sleep(.2)
    print((home/'use.log').read_text()[-6000:])
    sys.exit('Timed out: ' + what)


def msg(*args):
    got = sp.run(['asciiwm', 'msg', *args], env=dict(env, ASCIIWM_SOCKET=str(ipc)), capture_output=True, text=True, timeout=20)
    return got.stdout if not got.returncode else ''


def state():
    try:
        return json.loads(msg('--json', 'state'))['Ok']['State']
    except (ValueError, KeyError):
        return {}


def running():
    names = set()
    for comm in Path('/proc').glob('[0-9]*/comm'):
        try:
            names.add(comm.read_text().strip())
        except OSError:
            continue
    return names


updating = sys.argv[1] == 'update'
if updating:
    config.write_text(config.read_text().replace('\nfocus_follows_mouse = true\n', '\nfocus_follows_mouse = false\n'))
for old in runtime.glob('wayland-*'):
    old.unlink()
shutil.rmtree(runtime/'asciiwm', ignore_errors=True)
(home/'sway.conf').write_text('output HEADLESS-1 mode 1440x900\nxwayland disable\ndefault_border none\n'
                              'for_window [app_id="[.]AsciiWm$"] floating enable, resize set width 1440 px height 900 px, move position 0 px 0 px\n')
ipc = runtime/'asciiwm/ipc-wayland-2.sock'
sway = sp.Popen(['sway', '-c', home/'sway.conf'], env=env, stdout=log, stderr=log)
awm = None
try:
    until((runtime/'wayland-1').is_socket, 'the private desktop')
    env['WAYLAND_DISPLAY'] = 'wayland-1'
    awm = sp.Popen(['asciiwm'], env=env, stdout=log, stderr=log)
    until(ipc.is_socket, 'AsciiWm', 120)
    until(lambda: {'asciiwm-bar', 'asciiwm-dock'} <= set(state().get('layers', [])), 'bar and dock')
    print('bar and dock are up, scene:', [n for n in state()['layers'] if n.startswith('awm-')])
    until(lambda: any(n.startswith('awm-') for n in state()['layers']), 'the moving background')
    msg('action', 'exec', 'foot')
    until(lambda: any(w['app_id'] == 'foot' for w in state().get('windows', [])), 'a terminal')
    if shutil.which('xwayland-satellite') or (root/'xwayland-satellite').is_file():
        until(lambda: 'Xwayland' in running(), 'Xwayland')
        print('terminal and Xwayland are up')
    print(sp.run(['awm', 'status'], env=dict(env, ASCIIWM_SOCKET=str(ipc)), capture_output=True, text=True, check=True).stdout.strip())
    sp.run(['awm', 'doctor'], env=env, check=True, stdout=log)
    sp.run(['awmfetch'], env=env, check=True, stdout=sp.DEVNULL)
    if updating:
        assert '\nfocus_follows_mouse = false\n' in config.read_text(), 'the update lost a setting'
        print('settings survived the update')
finally:
    for program in (awm, sway):
        if program and program.poll() is None:
            program.terminate()
            try:
                program.wait(8)
            except sp.TimeoutExpired:
                program.kill()
    for proc in Path('/proc').glob('[0-9]*'):
        try:
            if int(proc.name) != os.getpid() and b'XDG_CURRENT_DESKTOP=asciiwm' in (proc/'environ').read_bytes():
                os.kill(int(proc.name), signal.SIGKILL)
        except (OSError, ValueError):
            continue
text = (home/'use.log').read_text()
if 'Traceback' in text:
    print(text[-6000:])
    sys.exit('a part of the desktop crashed')
