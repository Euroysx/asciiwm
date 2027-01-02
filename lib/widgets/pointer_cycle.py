import fcntl
import os
from pathlib import Path
import random
import select
import subprocess
import sys
import time
import tomllib
from contextlib import contextmanager

if __name__ == '__main__':
    here = Path(__file__).resolve().parent.parent
    os.environ['AWM_ROOT'] = str(here)
    sys.path.insert(0, str(here))

import awmlib as dl
import pointers

INTERVALS = (10, 30, 60, 300, 600, 900, 1800, 3600)
POOLS = {'all': 'All', 'still': 'Still', 'live': 'Live'}
DEFAULT = False, 300, 'all'


def settings():
    data = dl.read_json(dl.root() / 'pointer-rotation', {})
    if not isinstance(data, dict):
        return DEFAULT
    seconds, pool = data.get('seconds'), data.get('pool')
    if type(seconds) is not int or seconds not in INTERVALS or not isinstance(pool, str) or pool not in POOLS:
        return DEFAULT
    return data.get('enabled') is True, seconds, pool


@contextmanager
def editing():
    with (dl.root() / '.pointer-edit.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def configure(enabled=None, step=0, pool=None):
    with editing():
        active, seconds, group = settings()
        i = max(0, min(len(INTERVALS) - 1, INTERVALS.index(seconds) + step))
        active = active if enabled is None else enabled
        dl.write_json(dl.root() / 'pointer-rotation', dict(enabled=active, seconds=INTERVALS[i], pool=pool or group))
    if active and enabled:
        subprocess.Popen([sys.executable, Path(__file__).resolve()], start_new_session=True,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def set_pointer(change):
    with editing():
        return dl.tune(change)


def current():
    try:
        return tomllib.loads((dl.root() / 'config.toml').read_text()).get('cursor', {}).get('theme', 'none')
    except (OSError, ValueError, AttributeError):
        return None


class Shuffle:
    def __init__(self):
        self.pool = None
        self.left = []

    def pick(self, pool, theme):
        if self.pool != pool:
            self.pool = pool
            self.left.clear()
        self.left = [n for n in self.left if n != theme]
        while self.left:
            name = self.left.pop()
            if (dl.root() / 'icons' / name / 'cursors/default').is_file():
                return name
        for key in pointers.STYLES:
            if pool != 'all' and (key in pointers.LIVE) != (pool == 'live'):
                continue
            name = pointers.PREFIX + key
            if name != theme and (dl.root() / 'icons' / name / 'cursors/default').is_file():
                self.left.append(name)
        random.shuffle(self.left)
        return self.left.pop() if self.left else None


def advance(deck, pool, theme):
    if theme is not None:
        name = deck.pick(pool, theme)
        if name and dl.tune({('cursor', 'theme'): name}):
            return name
    return theme


def next_pointer():
    with editing():
        return advance(Shuffle(), settings()[2], current())


def stamp(name):
    try:
        return (dl.root() / name).stat().st_mtime_ns
    except OSError:
        return None


def run():
    if not settings()[0]:
        return
    sock = dl.ipc_socket(refresh=True)
    if not sock or dl.display_name() != os.environ.get('WAYLAND_DISPLAY'):
        return
    pid = dl._peer_pid(Path(sock))
    if Path(f'/proc/{pid}/exe').resolve() != dl.root() / 'asciiwm':
        return
    with (dl.root() / '.pointer-rotation.lock').open('a') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return
        watch = select.poll()
        fd = os.pidfd_open(pid)
        watch.register(fd, select.POLLIN)
        deck = Shuffle()
        last = previous = None
        deadline = 0
        try:
            while not watch.poll(0):
                state = stamp('pointer-rotation'), stamp('config.toml')
                if state != previous or time.monotonic() >= deadline:
                    with editing():
                        enabled, seconds, pool = settings()
                        if not enabled:
                            fcntl.flock(lock, fcntl.LOCK_UN)
                            return
                        theme = current()
                        if previous is None or state[0] != previous[0] or theme != last:
                            deadline = time.monotonic() + seconds
                        elif time.monotonic() >= deadline:
                            if watch.poll(0) or dl._peer_pid(Path(sock)) != pid:
                                return
                            theme = advance(deck, pool, theme)
                            deadline = time.monotonic() + seconds
                        last, previous = theme, state
                if watch.poll(max(1, min(1000, int((deadline - time.monotonic()) * 1000)))):
                    return
        finally:
            os.close(fd)


if __name__ == '__main__':
    run()
