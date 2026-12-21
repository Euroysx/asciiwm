#!/usr/bin/python3
"""Replay pointer entry + native snips in a disposable desktop, never the host."""
from contextlib import contextmanager
import argparse
import io
import json
import os
from pathlib import Path
import re
import shutil
import socket
import struct
import subprocess as sp
import tempfile
import time

import cairo

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]


def until(test, description):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        if test():
            return
        time.sleep(.06)
    raise RuntimeError('Timed out: ' + description)


@contextmanager
def child(args, env, log):
    with sp.Popen(args, env=env, stdout=log, stderr=log) as proc:
        try:
            yield proc
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except sp.TimeoutExpired:
                    proc.kill()


def verify_peer(sock, pid):
    creds = sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
    if struct.unpack('iii', creds)[:2] != (pid, os.getuid()):
        raise RuntimeError('Wrong display owner; refusing test')


def exercise(tmp, binary, log, startup=False):
    rt, root, home = tmp/'run', tmp/'prefix', tmp/'home'
    for path in (rt, root, home):
        path.mkdir(mode=0o700)
    env = dict(PATH='/usr/bin:/bin', HOME=str(home), TMPDIR=str(tmp),
               XDG_RUNTIME_DIR=str(rt), DRIFT_ROOT=str(root), WLR_BACKENDS='headless',
               WLR_LIBINPUT_NO_DEVICES='1', WLR_RENDERER='pixman', WLR_HEADLESS_OUTPUTS='1',
               XDG_SESSION_TYPE='wayland', LIBGL_ALWAYS_SOFTWARE='1', LP_NUM_THREADS='2',
               GTK_A11Y='none', LANG='C.UTF-8')

    def run(*args, **kw):
        return sp.check_output(args, env=env, cwd=tmp, timeout=12, **kw)

    for mode, output in [('client-header', 'seat.h'), ('private-code', 'seat.c')]:
        run('wayland-scanner', mode, HERE/'seat.xml', output)
    run('cc', '-I.', HERE/'drag.c', 'seat.c', '-lwayland-client', '-o', 'drag')
    shutil.copy2(binary, root/'driftwm')
    if (binary.parent/'xwayland-satellite').is_file():
        shutil.copy2(binary.parent/'xwayland-satellite', root/'xwayland-satellite')
    (root/'.drift-setup-owner').write_text(str(root)+'\n')
    run(REPO/'install.sh', '--no-hypr')
    config = root/'config.toml'
    text = re.sub(r'(?ms)^autostart = \[.*?\]$', 'autostart = []', config.read_text())
    text = text.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    if 'autostart = []' not in text or '[xwayland]\nenabled = false' not in text:
        raise RuntimeError('Unsupported config template')
    if startup:
        text = config.read_text().replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    config.write_text(text)
    swayconf = tmp/'sway.conf'
    swayconf.write_text('output HEADLESS-1 mode 1440x944\nseat seat0 fallback true\n'
                        'xwayland disable\ndefault_border none\nfocus_follows_mouse no\n'
                        'for_window [app_id="local.canvas.DriftCanvas"] floating enable, '
                        'resize set width 1440 px height 900 px, move position 0 px 44 px\n')
    with child(['sway', '-c', swayconf], env, log) as sway:
        outer = rt/'wayland-1'
        until(outer.is_socket, 'headless Sway')
        env['WAYLAND_DISPLAY'] = outer.name

        def drag(action):
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(outer))
                verify_peer(sock, sway.pid)
                run(tmp/'drag', str(sock.fileno()), action, pass_fds=(sock.fileno(),))

        with child([root/'start'], env, log) as drift:
            ipc = rt/'driftwm/ipc-wayland-2.sock'
            until(ipc.is_socket, 'private Drift')
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(ipc))
                verify_peer(sock, drift.pid)
            env['DRIFTWM_SOCKET'] = str(ipc)

            def msg(*args):
                return run(root/'driftwm', 'msg', *args)

            def picking():
                return 'drift-snip' in json.loads(msg('--json', 'state'))['Ok']['State']['layers']

            def paste():
                return [sp.check_output(['wl-paste', '-n', '-t', 'image/png'], timeout=3,
                                        env=dict(env, WAYLAND_DISPLAY=w))
                        for w in ('wayland-1', 'wayland-2')]

            if startup:
                def desktop():
                    state = json.loads(msg('--json', 'state'))['Ok']['State']
                    return ('dcanvas-dock' in state['layers'] and
                            any(w['app_id'] == 'dcanvas.hud' for w in state['pinned']) and
                            any(w['app_id'] == 'drift-guide' for w in state['windows']))
                until(desktop, 'guide, HUD and dock')
                print(run(root/'drift', 'doctor').decode().strip())
                run(root/'drift', 'sheet')
                until(lambda: b'drift-keysheet' in msg('--json', 'state'), 'keyboard sheet')
                if sp.run([root/'start'], env=env, timeout=3, stderr=log).returncode == 0:
                    raise RuntimeError('duplicate startup accepted')
                run(root/'driftw', 'open', 'map')
                until(lambda: b'drift-map' in msg('--json', 'state'), 'map')
                run(root/'driftw', 'map', 'off')
                until(lambda: b'drift-map' not in msg('--json', 'state'), 'map closed')
                print('Guide, HUD, dock, keyboard sheet, minimap and duplicate launch guard OK')
                return
            time.sleep(.9)
            for i, zoom in enumerate((1, .9141716566866268, .5, .25, .10, .03)):
                msg('zoom', str(zoom))
                until(lambda: abs(float(msg('zoom')) - zoom) < 1e-6, 'zoom')
                drag('enter')
                x, y = map(float, msg('cursor').split()[:2])
                if max(abs(x-521), abs(y-366)) > 1:
                    raise RuntimeError(f'first entry at {zoom}: got {x,y} expected (521,366)')
                action = 'reverse' if i % 2 else 'forward'
                for gesture in [action, 'cancel']:
                    out = tmp/f'{i}-{gesture}.png'
                    previous = paste() if gesture == 'cancel' else None
                    with child([root/'drift', 'snip', '--quiet', out], env, log) as proc:
                        until(picking, 'picker mapped')
                        time.sleep(.2)
                        drag(gesture)
                        if proc.wait(timeout=6) or picking():
                            raise RuntimeError('picker failed to close')
                    if gesture == 'cancel':
                        if out.exists() or previous != paste():
                            raise RuntimeError('cancel modified disk or clipboard')
                    else:
                        data = out.read_bytes()
                        image = cairo.ImageSurface.create_from_png(io.BytesIO(data))
                        if (image.get_width(), image.get_height()) != (453, 280):
                            raise RuntimeError('wrong crop dimensions')
                        if out.stat().st_mode & 0o777 != 0o600 or paste() != [data, data]:
                            raise RuntimeError('file permissions or clipboard mismatch')
                print(f'{zoom:g}: entry, {action}, both clipboards and cancel OK', flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path, help='driftwm or driftwm.next, beside xwayland-satellite')
    parser.add_argument('--startup', action='store_true', help='test desktop autostart instead of snips')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='drift-check.') as scratch:
        with tempfile.TemporaryFile() as log:
            try:
                exercise(Path(scratch), args.binary.resolve(), log, args.startup)
            except Exception:
                log.seek(0)
                print(log.read()[-1200:].decode(errors='replace'))
                raise