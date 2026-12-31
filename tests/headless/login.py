#!/usr/bin/python3
"""The login screen on a private desktop, with a stand-in for greetd: login.py ASCIIWM [PICTURES]"""
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess as sp
import sys
import tempfile
import threading
import time

import lock
from check import HERE, REPO, child, until, verify_peer
from rig import Stage, quiet_config

GOOD = 'open sesame'


class Greetd(threading.Thread):
    """Answers like greetd 0.10 and keeps what it was told."""
    def __init__(self, path):
        super().__init__(daemon=True)
        self.heard, self.mode = [], 'password'
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.bind(str(path))
        self.sock.listen()
        self.start()

    def run(self):
        while True:
            conn, _ = self.sock.accept()
            with conn:
                while head := conn.recv(4, socket.MSG_WAITALL):
                    said = json.loads(conn.recv(struct.unpack('=I', head)[0], socket.MSG_WAITALL))
                    self.heard.append(said)
                    back = json.dumps(self.answer(said)).encode()
                    conn.sendall(struct.pack('=I', len(back)) + back)

    def answer(self, said):
        ask = {'type': 'auth_message', 'auth_message_type': 'secret', 'auth_message': 'Password: '}
        if said['type'] == 'create_session':
            self.info = self.mode == 'info'
            return dict(ask, auth_message_type='info', auth_message='Welcome to the test') if self.info else ask
        if said['type'] == 'post_auth_message_response':
            if self.info:
                self.info = False
                return ask
            time.sleep(.3)
            if said.get('response') == GOOD:
                return {'type': 'success'}
            return {'type': 'error', 'error_type': 'auth_error', 'description': 'pam_authenticate: AUTH_ERR'}
        return {'type': 'success'}

    def types(self):
        return [h['type'] for h in self.heard]


def desktops(tmp):
    data = tmp/'data'
    for path, text in {
            'wayland-sessions/asciiwm.desktop': "Name=AsciiWm\nExec=/home/you/it's here/session\nDesktopNames=asciiwm",
            'wayland-sessions/zebra.desktop': 'Name=Zebra\nExec=zebra --flag %U 100%%\nDesktopNames=Zebra;wlroots;',
            'wayland-sessions/gone.desktop': 'Name=Gone\nExec=gone\nTryExec=/nonexistent/gone',
            'wayland-sessions/hidden.desktop': 'Name=Hidden\nExec=true\nHidden=true',
            'wayland-sessions/long.desktop': 'Name=Long\nExec=true ' + 'x' * 900,
            'xsessions/boxes.desktop': 'Name=Boxes\nExec=boxes\n[Desktop Action x]\nExec=wrong'}.items():
        (data/path).parent.mkdir(parents=True, exist_ok=True)
        (data/path).write_text('[Desktop Entry]\n' + text + '\n')
    return data


def exercise(tmp, binary, log, pictures):
    s = Stage(tmp, binary, log, size=(1440, 900))
    s.install(quiet_config)
    lock.build(tmp, s.root/'awm-login', '-DLOGIN', '-DAWM_LOGIN_RUN="/lib/run"', libs=('json-c',))
    greetd = Greetd(tmp/'greetd.sock')
    state = tmp/'state'
    state.mkdir()
    (state/'last').write_text('guest x11/boxes.desktop\nyou asciiwm.desktop\nstranger zebra.desktop\n')
    tools = tmp/'tools'
    tools.mkdir()
    (tools/'startx').write_text('#!/bin/sh\n')
    (tools/'startx').chmod(0o755)
    s.env |= dict(GREETD_SOCK=str(tmp/'greetd.sock'), AWM_LOGIN_STATE=str(state), AWM_LOGIN_USERS='you,guest', AWM_TURN='77', XDG_DATA_DIRS=str(desktops(tmp)),
                  PATH=f'{tools}:/usr/bin:/bin')
    for args in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        s.run('wayland-scanner', args[0], HERE/'seat.xml', args[1])
    s.run('cc', '-I.', HERE/'drag.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'drag')

    def mouse(what):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(s.rt/'wayland-1'))
            verify_peer(sock, s.sway.pid)
            sp.run([tmp/'drag', str(sock.fileno()), what], env=s.env, pass_fds=(sock.fileno(),), check=True, timeout=10)

    def click(x, y):
        mouse(f'click:{x},{round((873 - 330 + y) * 944 / 900)}')

    def picture(name):
        if pictures:
            sp.run(['grim', pictures/f'{name}.png'], env=dict(s.env, WAYLAND_DISPLAY='wayland-1'), check=True, timeout=10)

    said = tmp/'said'
    with s.up() as awm:
        env = dict(s.env, WAYLAND_DISPLAY='wayland-2', ASAN_OPTIONS='detect_leaks=0')
        keys = lambda *a: (sp.run(['wtype', *a], env=env, check=True, timeout=10), time.sleep(.25))  # noqa: E731
        with said.open('w') as out:
            assert not sp.run([s.root/'awm-login', 'dragon', 'ff9a5c'], env=env, cwd=s.root, stdin=sp.DEVNULL, stdout=out, stderr=out, timeout=20).returncode
        until((s.rt/'awm-login.up').exists, 'the login screen')
        with child(['wtype', '-s', '600000'], env, log):
            time.sleep(1.5)
            mouse('move:1050,300')
            picture('login-1')
            keys('-k', 'Down')
            keys('-k', 'Return')
            keys('-k', 'Escape')
            assert greetd.heard == [], 'nothing was typed, nothing is asked'
            keys('wrong')
            keys('-k', 'Return')
            time.sleep(1)
            picture('login-wrong')
            assert greetd.types() == ['cancel_session', 'create_session', 'post_auth_message_response', 'cancel_session'], greetd.heard
            assert greetd.heard[1]['username'] == 'you' and greetd.heard[2]['response'] == 'wrong'
            assert not (s.rt/'awm-login.ok').exists() and awm.poll() is None
            workers = [int(p.name) for p in Path('/proc').glob('[0-9]*') if (p/'comm').exists() and (p/'comm').read_text() == 'awm-login\n']
            for pid in workers:
                os.kill(pid, signal.SIGUSR1)
            time.sleep(.5)
            assert awm.poll() is None and not (s.rt/'awm-login.ok').exists()
            keys('-k', 'F2')
            picture('login-sure')
            assert 'power' not in said.read_text(), 'once is not enough'
            keys('-k', 'F2')
            until(lambda: 'power reboot' in said.read_text(), 'restart')
            keys('half')
            keys('-k', 'F4')
            time.sleep(.5)
            picture('login-list')
            keys('oo')
            keys('-k', 'Return')
            until(lambda: (state/'scene').exists(), 'the picked background')
            assert (state/'scene').read_text() == 'owl 77\n', (state/'scene').read_text()
            time.sleep(1)
            picture('login-owl')
            keys('-k', 'F4')
            for _ in range(3):
                keys('-k', 'Down')
            time.sleep(.6)
            picture('login-preview')
            keys('-k', 'Escape')
            assert (state/'scene').read_text() == 'owl 77\n', 'Escape keeps the one before'
            keys('-k', 'F4')
            keys('-k', 'Home')
            keys('-k', 'Return')
            until(lambda: not (state/'scene').exists(), 'back to the background of the desktop')
            click(720 + 215, 309)
            time.sleep(.5)
            picture('login-clicked')
            click(720 - 310 + 18 + 40, 36 + 9)
            time.sleep(1)
            picture('login-first')
            click(720 - 18 * 9 + 40, 309)
            until(lambda: (state/'scene').exists(), 'a background picked with the mouse')
            assert (state/'scene').read_text() == 'address 77\n', (state/'scene').read_text()
            assert greetd.types().count('create_session') == 1, 'nothing typed in the list is a password'
            assert awm.poll() is None and 'starting again' not in said.read_text(), said.read_text()
            keys('-k', 'Escape')
            keys('-k', 'Left')
            greetd.heard.clear()
            greetd.mode = 'info'
            picture('login-zebra')
            keys(GOOD)
            keys('-k', 'Return')
            until(lambda: 'start_session' in greetd.types(), 'the session')
            time.sleep(.15)
            picture('login-start')
            awm.wait(10)
    start = greetd.heard[-1]
    assert start['cmd'] == ['/lib/run', 'wayland', "'zebra --flag  100%'"], start
    assert set(start['env']) == {'XDG_SESSION_TYPE=wayland', 'DESKTOP_SESSION=zebra', 'XDG_SESSION_DESKTOP=zebra', 'XDG_CURRENT_DESKTOP=Zebra:wlroots'}, start
    assert (s.rt/'awm-login.ok').exists()
    assert (state/'last').read_text() == 'you zebra.desktop\nguest x11/boxes.desktop\n', (state/'last').read_text()
    print('Login: wrong and right password, people, desktops, backgrounds and power keys, hands over to greetd OK')


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-logintest.', ignore_cleanup_errors=True) as tmp:
        with (Path(tmp)/'log').open('w+') as log:
            try:
                exercise(Path(tmp), Path(sys.argv[1]).resolve(), log, pictures)
            except BaseException:
                log.flush()
                print(Path(log.name).read_text(errors='replace')[-2500:], file=sys.stderr)
                raise


if __name__ == '__main__':
    main()
