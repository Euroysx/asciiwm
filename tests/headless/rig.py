"""A disposable desktop: private home, runtime directory, Sway and Castle."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess as sp
import time

from check import HERE, REPO, child, sweep, until, verify_peer


class Stage:
    def __init__(self, tmp, binary, log, size=(1440, 900), gpu=False):
        self.tmp, self.binary, self.log, self.size = tmp, binary, log, size
        self.rt, self.root, self.home = tmp/'run', tmp/'prefix', tmp/'home'
        for path in (self.rt, self.root, self.home):
            path.mkdir(mode=0o700)
        self.env = dict(PATH='/usr/bin:/bin', HOME=str(self.home), TMPDIR=str(tmp), XDG_RUNTIME_DIR=str(self.rt),
                        CASTLE_ROOT=str(self.root), WLR_BACKENDS='headless', WLR_LIBINPUT_NO_DEVICES='1',
                        WLR_HEADLESS_OUTPUTS='1', XDG_SESSION_TYPE='wayland', GTK_A11Y='none', NO_AT_BRIDGE='1',
                        LANG='C.UTF-8')
        self.env |= dict(WLR_RENDERER='gles2') if gpu else dict(
            WLR_RENDERER='pixman', LIBGL_ALWAYS_SOFTWARE='1', LP_NUM_THREADS='4')

    def run(self, *args, timeout=20, **kw):
        return sp.check_output([str(a) for a in args], env=self.env, cwd=self.tmp, timeout=timeout, **kw)

    def inner(self, **more):
        """Environment of a program inside the canvas."""
        return dict(self.env, WAYLAND_DISPLAY='wayland-2', XDG_CURRENT_DESKTOP='infinitycastlewm', **more)

    def msg(self, *args):
        return self.run(self.root/'infinitycastlewm', 'msg', *args)

    def state(self):
        return json.loads(self.msg('--json', 'state'))['Ok']['State']

    def castle(self, *args, ok=True, timeout=60):
        got = sp.run([self.root/'castle', *map(str, args)], env=self.env, cwd=self.tmp, timeout=timeout,
                     capture_output=True, text=True)
        self.log.write(got.stdout + got.stderr)
        self.log.flush()
        if ok and got.returncode:
            raise RuntimeError(f'castle {args}: {got.stdout}{got.stderr}')
        return got

    def install(self, config=lambda text: text):
        shutil.copy2(self.binary, self.root/'infinitycastlewm')
        (self.root/'.castle-setup-owner').write_text(str(self.root) + '\n')
        self.run(REPO/'install.sh', '--no-hypr', timeout=120, stderr=self.log)
        path = self.root/'config.toml'
        path.write_text(config(path.read_text()))

    @contextmanager
    def up(self, mhz=None):
        w, h = self.size
        conf = self.tmp/'sway.conf'
        conf.write_text(f'output HEADLESS-1 mode {w}x{h}\nseat seat0 fallback true\nxwayland disable\n'
                        'default_border none\nfocus_follows_mouse no\nfor_window [app_id="[.]InfinityCastleWM$"] '
                        f'floating enable, resize set width {w} px height {h} px, move position 0 px 0 px\n')
        if mhz:
            self.env['CASTLE_HOST_MHZ'] = str(mhz)
        try:
            with child(['sway', '-c', conf], self.env, self.log) as sway:
                self.sway = sway
                outer = self.rt/'wayland-1'
                until(outer.is_socket, 'headless Sway')
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.connect(str(outer))
                    verify_peer(sock, sway.pid)
                self.env['WAYLAND_DISPLAY'] = outer.name
                with child([self.root/'start'], self.env, self.log) as castle:
                    ipc = self.rt/'infinitycastlewm/ipc-wayland-2.sock'
                    until(ipc.is_socket, 'private Castle')
                    with socket.socket(socket.AF_UNIX) as sock:
                        sock.connect(str(ipc))
                        verify_peer(sock, castle.pid)
                    self.env['INFINITYCASTLEWM_SOCKET'] = str(ipc)
                    until(lambda: self.state()['outputs'], 'canvas output')
                    yield castle
        finally:
            sweep(self.tmp)

    def open(self, command, app, timeout=12):
        """Start a program through the compositor and return its window."""
        before = {w['id'] for w in self.state()['windows']}
        self.msg('action', 'exec', command)
        found = []

        def mapped():
            found[:] = [w for w in self.state()['windows'] if w['id'] not in before and w['app_id'] == app]
            return found
        until(mapped, app + ' window', timeout)
        return found[0]['id']

    def settle(self, quiet=.25):
        """Wait until the view stops moving."""
        last, since = None, time.monotonic()
        end = since + 12
        while time.monotonic() < end:
            st = self.state()
            now = st['camera'], st['zoom']
            if now != last:
                last, since = now, time.monotonic()
            elif time.monotonic() - since > quiet:
                return st
            time.sleep(.03)
        raise RuntimeError('the view never came to rest')


def quiet_config(text):
    """No autostart and no Xwayland: tests start what they need."""
    text = re.sub(r'(?ms)^autostart = \[.*?\]$', 'autostart = []', text)
    return text.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
