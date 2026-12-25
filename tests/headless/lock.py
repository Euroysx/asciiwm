#!/usr/bin/python3
"""The lock screen, on a private desktop: lock.py ASCIIWM [PICTURES]

Uses a build of lib/eye/lock.c with a made-up password: failed tries of the real one would
lock the account of whoever runs this. In a container AWM_LOCK_REAL=1 tests the installed one
instead, with a user whose password is the one below.
"""
import fcntl
import os
from pathlib import Path
import signal
import socket
import subprocess as sp
import sys
import tempfile
import time
from unittest import mock

from check import HERE, REPO, child, until, verify_peer
from rig import Stage, quiet_config

SECRET = 'let me in'
REAL = bool(os.environ.get('AWM_LOCK_REAL') and (os.environ.get('CI') or os.environ.get('AWM_THROWAWAY')))


def build(tmp, out, *more, libs=()):
    def var(*args):
        return sp.check_output(['pkg-config', *args], text=True).split()
    if '-DLOGIN' not in more and not sp.run(['pkg-config', '--exists', 'pangocairo']).returncode:  # as in lib/eye/build.sh
        more, libs = (*more, '-DWORDS'), (*libs, 'pangocairo')
    protocols = var('--variable=pkgdatadir', 'wayland-protocols')[0]
    parts = []
    for name, xml in (('lock-protocol', 'staging/ext-session-lock/ext-session-lock-v1'), ('viewporter', 'stable/viewporter/viewporter')):
        for kind, end in (('client-header', 'h'), ('private-code', 'c')):
            sp.run(['wayland-scanner', kind, f'{protocols}/{xml}.xml', tmp/f'{name}.{end}'], check=True)
        parts.append(tmp/f'{name}.c')
    sp.run(['cc', '-O1', '-g', '-fno-math-errno', f'-DLOCK_TEST_PASSWORD="{SECRET}"', *more, f'-I{tmp}', REPO/'lib/eye/lock.c', *parts,
            *var('--cflags', '--libs', 'wayland-client', 'wayland-cursor', 'cairo', 'xkbcommon', *libs), *os.environ.get('LOCK_CFLAGS', '').split(),
            '-lm', '-o', out], check=True)


class Lock:
    """awm-lock on one of the two displays of the stage."""
    def __init__(self, stage, display):
        self.s, self.display = stage, display
        self.env = dict(stage.env, WAYLAND_DISPLAY=display, ASAN_OPTIONS='detect_leaks=0')
        self.held, self.wire = stage.rt/f'awm-lock-{display}', stage.tmp/f'wire-{display}'

    def on(self):
        """The watching process holds a lock on this file for as long as the screen is shut."""
        if not self.held.exists():
            return False
        with self.held.open('a') as f:
            try:
                fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return True
        return False

    def start(self, scene='eye', rgb='ff5068', *how):
        started = time.monotonic()
        with self.wire.open('w') as wire:  # what it hears, for when a test fails
            got = sp.run([self.s.root/'awm-lock', *how, scene, rgb], env=dict(self.env, WAYLAND_DEBUG='client'), cwd=self.s.root, timeout=20,
                         stdin=sp.DEVNULL, stdout=wire, stderr=wire)
        assert got.returncode == 0, ('the screen did not lock', got.returncode)
        assert self.on()
        return time.monotonic() - started

    def type(self, *args):
        sp.run(['wtype', *args], env=self.env, check=True, timeout=10)

    def workers(self):
        """The process that draws: a child of the watcher that has a child itself."""
        found = {}
        for p in Path('/proc').glob('[0-9]*'):
            try:
                if (p/'comm').read_text().strip() != 'awm-lock':
                    continue
                # The real one lets nobody look inside; it only runs where it is the only one.
                if REAL or f'WAYLAND_DISPLAY={self.display}\0' in (p/'environ').read_text(errors='replace') and str(self.s.rt) in (p/'environ').read_text(errors='replace'):
                    found[int(p.name)] = int((p/'stat').read_text().rsplit(')', 1)[1].split()[1])
            except (OSError, PermissionError):
                pass
        return [pid for pid, parent in found.items() if parent in found and pid in found.values()]

    def opens(self):
        try:
            until(lambda: not self.on(), 'the screen opens')
        except RuntimeError:
            told = [line for line in self.wire.read_text(errors='replace').splitlines()
                    if any(word in line for word in ('wl_keyboard', 'wl_pointer', 'wl_seat', 'session_lock', 'refused', 'rror', 'runtime'))]
            print('What it heard:', *told[-60:], sep='\n  ')
            raise


def exercise(tmp, binary, log, pictures):
    stage = Stage(tmp, binary, log, size=(1440, 900))
    stage.install(quiet_config)
    if REAL:
        for word, code in ((SECRET, 0), ('wrong', 1)):
            got = sp.run([stage.root/'awm-lock', '--check'], input=word + '\n', text=True, capture_output=True, timeout=30)
            assert got.returncode == code, (word, got)
        print('Password check:', got.stdout.strip())
    else:
        build(tmp, stage.root/'awm-lock')

    def picture(name):
        if pictures:
            sp.run(['grim', pictures/f'{name}.png'], env=dict(stage.env, WAYLAND_DISPLAY='wayland-1'), check=True, timeout=10)

    def pixels():
        return sp.check_output(['grim', '-t', 'ppm', '-'], env=dict(stage.env, WAYLAND_DISPLAY='wayland-1'), timeout=10)

    with stage.up() as awm:
        heard = tmp/'heard'
        stage.open(f"foot -a spy sh -c 'cat > {heard}'", 'spy')
        time.sleep(.6)
        lock = Lock(stage, 'wayland-2')
        took = lock.start()
        time.sleep(1.2)
        picture('lock-1')
        assert lock.start() < 1  # a second one finds it locked and leaves it alone
        lock.type('-d', '40', 'wrong one')
        time.sleep(.1)
        picture('lock-2')
        lock.type('-k', 'Return')
        time.sleep(4 if REAL else .9)  # the system takes its time over a wrong one
        picture('lock-3')
        assert lock.on(), 'a wrong password opened the screen'
        lock.type('-k', 'Return')  # Enter alone does not count as a try
        time.sleep(.6)
        assert lock.on()
        lock.type(SECRET + 'xé', '-k', 'BackSpace', '-k', 'BackSpace', '-k', 'Return')
        lock.opens()
        time.sleep(.3)
        lock.type('after', '-k', 'Return')
        until(lambda: heard.read_text() == 'after\n', 'the window behind has the keyboard again')
        print(f'Lock: up in {took:.1f}s, wrong and right password, nothing typed reaches a window OK')

        lock.start()
        for blow, name in ((signal.SIGSEGV, 'crash'), (signal.SIGUSR2, 'hang')):  # the test build hangs on SIGUSR2
            time.sleep(.5)
            first = lock.workers()
            assert len(first) == 1, first
            os.kill(first[0], blow)
            until(lambda: lock.workers() and lock.workers() != first, f'a new picture after a {name}', 25)
            time.sleep(.8)
            picture('lock-plain')
            assert lock.on()
        lock.type(SECRET, '-k', 'Return')
        lock.opens()
        lock.start('dragon', 'ff9a5c')
        time.sleep(.3)
        os.kill(lock.workers()[0], signal.SIGUSR1)
        lock.opens()
        assert awm.poll() is None
        print('Lock: stays shut through a crash and a hang, opens on SIGUSR1 OK')

        if not REAL:
            speaking(lock, picture)
            dozing(stage, tmp, lock, picture)

        # The same program on another compositor, with screens that come and go.
        host = Lock(stage, 'wayland-1')
        sway = ['swaymsg', '-s', str(next(stage.rt.glob('sway-ipc.*'))), '--']

        def say(*words):
            sp.run([*sway, *words], env=stage.env, check=True, stdout=log, timeout=10)
        say('create_output')
        # wtype alone would plug a keyboard in, type and pull it out within 40 ms, before anybody can listen.
        with child(['wtype', '-s', '600000'], host.env, log):
            swaying(stage, lock, host, say, log, pixels, picture)
        print('Lock: on Sway, with screens plugged in, taken out and resized OK')


def speaking(lock, picture):
    """The lock in every language, with a wrong password, a crash, and words that cannot be used."""
    sys.path[:0] = [str(REPO/'lib'), str(REPO/'lib/widgets')]
    import awmlib
    import lang
    plain, normal = dict(lock.env), lang.now
    for code in lang.LANGUAGES:
        with mock.patch.object(awmlib, 'prefs', return_value={'language': code}), \
             mock.patch.object(awmlib, 'root', return_value=REPO/'lib'):
            words = awmlib.lock_words()
        assert (code == 'en') == (not words), code
        lock.env = {**plain, **words}
        lock.start()
        time.sleep(.9)
        picture(f'say-{code}-1')
        for _ in range(2):
            lock.type('no', '-k', 'Return')
            time.sleep(.9)
        picture(f'say-{code}-2')
        assert lock.on(), 'a wrong password opened the screen'
        os.kill(lock.workers()[0], signal.SIGSEGV)
        time.sleep(1.2)
        until(lock.workers, 'a new picture after a crash')
        time.sleep(.5)
        picture(f'say-{code}-3')
        assert lock.on()
        lock.type(SECRET, '-k', 'Return')
        lock.opens()
        lock.start('titan', '7fd4ff', '--sleep')
        time.sleep(.9)
        picture(f'say-{code}-4')
        lock.type('-k', 'a')
        lock.opens()
    good = words['AWM_WORDS'].split('\n')
    for bad in ('', 'one line', '\n'.join(good[:-1]), '\n'.join(good + ['more']), '\n'.join(['%s%n%s', *good[1:-1], '']),
                '\n'.join(['x'*3000, *good[1:]]), '\n'.join(['%n%s{#0}{#0}']*len(good)), b'\xff\xfe'.decode('utf-8', 'surrogateescape')):
        lock.env = {**plain, 'AWM_LANG': 'ja', 'AWM_WORDS': bad}
        lock.start()
        first = lock.workers()
        for _ in range(2):
            lock.type('no', '-k', 'Return')
            time.sleep(.7)
        assert lock.workers() == first, ('it crashed over these words', bad[:40])
        lock.type(SECRET, '-k', 'Return')
        lock.opens()
    lock.env = plain
    lang.load(normal)
    print('Lock: in every language, English after a crash or with words it cannot use OK')


def dozing(stage, tmp, lock, picture):
    """The sleep screen: opens freely, plays with the mouse, and becomes a lock when one is asked for."""
    for args in (('client-header', 'seat.h'), ('private-code', 'seat.c')):
        stage.run('wayland-scanner', args[0], HERE/'seat.xml', args[1])
    stage.run('cc', '-I.', HERE/'drag.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'drag')

    def mouse(what):  # a movement comes first: only that tells the canvas where the mouse is
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(stage.rt/'wayland-1'))
            verify_peer(sock, stage.sway.pid)
            sp.run([tmp/'drag', str(sock.fileno()), what], env=stage.env, pass_fds=(sock.fileno(),), check=True, timeout=10)

    def sleep(*how):
        lock.start('titan', '7fd4ff', '--sleep', *how)
        time.sleep(.5)
    sleep()
    mouse('move:1100,300')
    time.sleep(.5)
    picture('sleep-mouse')
    assert lock.on(), 'moving the mouse only plays with it'
    lock.type('-k', 'a')
    lock.opens()
    sleep()
    mouse('click:700,400')
    lock.opens()

    # The PC goes to sleep while the sleep screen is up: from then on only the password opens it.
    for _ in range(3):
        sleep()
        lock.start()
        lock.type('-k', 'a', '-k', 'Escape')
        mouse('click:700,400')
        time.sleep(.3)
        assert lock.on(), 'a sleep screen that was told to lock opened without a password'
        os.kill(lock.workers()[0], signal.SIGSEGV)  # and it stays that way through a crash
        time.sleep(1.2)
        until(lock.workers, 'a new picture after a crash')
        time.sleep(.5)
        lock.type('b', '-k', 'Escape')
        time.sleep(.3)
        assert lock.on(), 'a crash took the password away'
        lock.start('titan', '7fd4ff', '--sleep')  # asking for sleep does not weaken a lock
        lock.type('b', '-k', 'Escape')
        time.sleep(.3)
        assert lock.on()
        lock.type(SECRET, '-k', 'Return')
        lock.opens()

    # A key and the lock at the same moment: whoever comes first, the command ends with a locked screen.
    for k in range(12):
        sleep()
        with child(['sh', '-c', f'sleep {k * .02:.2f}; exec wtype -k a'], lock.env, stage.log):
            lock.start()
            time.sleep(.5)
            assert lock.on(), ('locked, but open', k)
        lock.type('-k', 'Escape', SECRET, '-k', 'Return')
        lock.opens()

    sleep('--ask')
    lock.type('-k', 'Escape')
    time.sleep(.6)
    assert lock.on()
    picture('sleep-asked')
    lock.type(SECRET, '-k', 'Return')
    lock.opens()

    build(tmp, stage.root/'awm-lock', '-DDOZE=2')  # the lock screen falls asleep too
    lock.start('titan', '7fd4ff')
    lock.type('half a pass')
    mouse('move:1000,300')
    time.sleep(11)
    picture('sleep-alone')
    assert lock.on()
    lock.type(SECRET, '-k', 'Return')  # the half was thrown away, and the first letter counts
    lock.opens()
    build(tmp, stage.root/'awm-lock')
    print('Sleep: follows the mouse, a key or a click opens it, locks for good when told, crash and race OK')


def swaying(stage, lock, host, say, log, pixels, picture):
    stage.awm('bg', 'set', 'titan')
    # `awm lock --screen` is for the desktop around the canvas; the canvas alone would be no lock at all.
    refused = sp.run([stage.root/'awm', 'lock', '--screen'], env=dict(stage.env, WAYLAND_DISPLAY='wayland-2'), capture_output=True, text=True, timeout=20)
    assert refused.returncode == 1 and 'only the canvas' in refused.stderr and not lock.on(), refused
    sp.run([stage.root/'awm', 'lock', '--screen'], env=dict(stage.env, WAYLAND_DISPLAY='wayland-1'), check=True, timeout=20, stdout=log, stderr=log)
    assert host.on()
    time.sleep(1)
    say('create_output')
    time.sleep(.5)
    say('output HEADLESS-2 unplug')
    time.sleep(.5)
    say('output HEADLESS-1 mode 1024x600')
    time.sleep(1)
    assert host.on()
    assert len(set(pixels()[20:])) > 8, 'nothing on the screen'
    picture('lock-small')
    say('output HEADLESS-1 scale 2 mode 2560x1600')
    time.sleep(1.2)
    picture('lock-hidpi')
    host.type(SECRET, '-k', 'Return')
    host.opens()


def main():
    pictures = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix='awm-locktest.', ignore_cleanup_errors=True) as tmp:
        with (Path(tmp)/'log').open('w+') as log:
            try:
                exercise(Path(tmp), Path(sys.argv[1]).resolve(), log, pictures)
            except BaseException:
                log.flush()
                print(Path(log.name).read_text(errors='replace')[-3500:], file=sys.stderr)
                raise


if __name__ == '__main__':
    main()
