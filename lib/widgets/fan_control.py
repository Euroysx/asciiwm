import errno
import fcntl
import json
import os
from contextlib import contextmanager
from pathlib import Path
import re
import select
import signal
import subprocess as sp
import sys
import time

if __name__ == '__main__':
    here = Path(__file__).resolve().parent.parent
    os.environ['AWM_ROOT'] = str(here)
    sys.path.insert(0, str(here))

import awmlib as dl

HWMON = Path('/sys/class/hwmon')
DEVICES = Path('/sys/devices')
HOT = 95
TICK = 2
BOARD = re.compile('nct|it8|w83|f71|f81|sch5|asus_?ec|adt7|max6|emc')
CPU_HEAT = ('coretemp', 'k10temp', 'zenpower')
GPU_FANS = ('amdgpu', 'nouveau', 'xe', 'i915')
TIP = 'Drag to hold a speed. Auto lets the computer decide.'
NOTES = {'hot': 'It got too hot, so the fans are back on Auto.',
         'error': 'The fan speed could not be changed.'}


def text(path):
    try:
        return path.read_text().strip()
    except (OSError, UnicodeDecodeError):
        return ''


def number(path):
    try:
        return int(text(path))
    except ValueError:
        return None


def writable(path):
    try:
        return bool(path.stat().st_mode & 0o200)
    except OSError:
        return False


class Fan:
    def __init__(self, chip, driver, n):
        self.chip, self.driver, self.n = chip, driver, n
        device = (chip / 'device').resolve().name if (chip / 'device').exists() else ''
        self.key = f'{driver}@{device}:{n}'
        self.board = bool(BOARD.match(driver))
        self.floor = 50 if self.board else 30
        self.pwm, self.mode = chip / f'pwm{n}', chip / f'pwm{n}_enable'

    def rpm(self):
        return number(self.chip / f'fan{self.n}_input')

    def kind(self):
        name = text(self.chip / f'fan{self.n}_label').lower()
        if 'pump' in name or 'aio' in name:
            return None
        if self.driver in GPU_FANS or 'gpu' in name or 'video' in name or (self.driver == 'acer' and self.n == 2):
            return 'GPU fan'
        if 'cpu' in name or 'processor' in name or (self.driver == 'acer' and self.n == 1):
            return 'CPU fan'
        return 'Fan'


def fans(held=()):
    found = []
    for chip in HWMON.glob('hwmon*'):
        driver = text(chip / 'name')
        for mode in chip.glob('pwm*_enable'):
            match = re.fullmatch('pwm([0-9]+)_enable', mode.name)
            if not match:
                continue
            fan = Fan(chip, driver, int(match[1]))
            rpm = fan.rpm()
            if rpm is None or not writable(fan.pwm) or not writable(fan.mode) or fan.kind() is None:
                continue
            if fan.board and rpm <= 0 and fan.key not in held:
                continue
            found.append(fan)
    found.sort(key=lambda f: (('CPU fan', 'GPU fan', 'Fan').index(f.kind()), f.key.rpartition(':')[0], f.n))
    kinds = [f.kind() for f in found]
    for i, fan in enumerate(found):
        fan.name = kinds[i] if kinds.count(kinds[i]) == 1 else f'{kinds[i]} {kinds[:i + 1].count(kinds[i])}'
    return found


def heat():
    found = []
    for chip in HWMON.glob('hwmon*'):
        driver = text(chip / 'name')
        probes = [1] if driver in CPU_HEAT + GPU_FANS else [1, 2] if driver == 'acer' else []
        for n in probes:
            value = number(chip / f'temp{n}_input')
            if value is not None and 1000 <= value <= 125000:
                found.append(value / 1000)
    return max(found, default=None)


def write(path, value):
    try:
        if os.access(path, os.W_OK):
            path.write_text(f'{value}\n')
        elif re.fullmatch('pwm[0-9]+(_enable)?', path.name) and path.resolve().is_relative_to(DEVICES):
            sp.run(['/usr/bin/sudo', '-n', '/usr/bin/tee', str(path)], input=f'{value}\n', text=True,
                   stdout=sp.DEVNULL, stderr=sp.DEVNULL, timeout=6, check=True)
        else:
            return False
        return True
    except (OSError, sp.SubprocessError):
        return False


def state():
    folder = dl.runtime() / 'awm' / 'fans'
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    return folder


def load(name):
    try:
        data = json.loads(text(state() / name) or '{}')
    except ValueError:
        return {}
    return {k: v for k, v in data.items() if isinstance(v, int)} if isinstance(data, dict) else {}


def save(name, data):
    path = state() / name
    if data:
        tmp = path.with_suffix('.new')
        tmp.write_text(json.dumps(data))
        tmp.replace(path)
    else:
        path.unlink(missing_ok=True)


@contextmanager
def editing():
    with (state() / 'edit').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def wanted():
    return load('want')


def status():
    return text(state() / 'status')


def note():
    return NOTES.get(status(), TIP)


def running():
    with (state() / 'lock').open('a') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
            return False
        except BlockingIOError:
            return True


def poke():
    try:
        pipe = os.open(state() / 'poke', os.O_WRONLY | os.O_NONBLOCK)
    except OSError as error:
        if error.errno not in (errno.ENXIO, errno.ENOENT):
            raise
        return False
    try:
        os.write(pipe, b'.')
    except BlockingIOError:
        pass
    finally:
        os.close(pipe)
    return True


def start():
    if not (running() and poke()):
        sp.Popen([sys.executable, Path(__file__).resolve()], start_new_session=True,
                 stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)


def choose(key, percent=None):
    with editing():
        want = wanted()
        if percent is None:
            want.pop(key, None)
        else:
            want[key] = max(30, min(100, round(percent)))
        save('want', want)
        (state() / 'status').write_text('')
    if percent is not None or (state() / 'held').is_file():
        start()


def recover():
    if (state() / 'held').is_file() and not running():
        start()


class Hold:
    def __init__(self):
        self.held = load('held')
        self.sent = {}
        self.strange = {}

    def find(self):
        return {f.key: f for f in fans(self.held)}

    def apply(self, fan, percent):
        percent = max(fan.floor, percent)
        if self.sent.get(fan.key) == percent:
            return True
        if fan.key not in self.held:
            before = number(fan.mode)
            self.held[fan.key] = before if before is not None and before >= 2 else 2
            save('held', self.held)
        if fan.key not in self.sent and not write(fan.mode, 1):
            return False
        if not write(fan.pwm, round(percent * 255 / 100)) or number(fan.mode) not in (None, 1):
            return False
        self.sent[fan.key] = percent
        return True

    def release(self, key, fan):
        if key not in self.held:
            return True
        if fan is None:
            self.sent.pop(key, None)
            self.strange.pop(key, None)
            return True
        if not any(write(fan.mode, self.held[key]) for _ in range(3)):
            return False
        del self.held[key]
        self.sent.pop(key, None)
        self.strange.pop(key, None)
        save('held', self.held)
        return True

    def release_all(self):
        found = self.find()
        return all([self.release(key, found.get(key)) for key in list(self.held)])

    def follow(self, want):
        found = self.find()
        failed = []
        for key in list(self.held):
            if key not in want and not self.release(key, found.get(key)):
                failed.append(key)
        for key, percent in want.items():
            if key not in found or not self.apply(found[key], percent):
                self.release(key, found.get(key))
                failed.append(key)
        return failed

    def taken(self):
        found = self.find()
        gone = []
        for key in self.sent:
            mode = number(found[key].mode) if key in found else None
            self.strange[key] = self.strange.get(key, 0) + 1 if mode not in (None, 1) else 0
            if self.strange[key] >= 2:
                gone.append(key)
        return gone


def forget(keys, why):
    with editing():
        want = wanted()
        for key in keys:
            want.pop(key, None)
        save('want', want)
        (state() / 'status').write_text(why)


def watch(hold, owner, pipe):
    stopping = []
    for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sig, lambda *_: stopping.append(1))
    fresh, hot, ticks = True, 0, 0
    asleep = time.clock_gettime(time.CLOCK_BOOTTIME) - time.monotonic()
    while not stopping:
        if fresh:
            want = wanted()
            if want and heat() is None:
                forget(want, 'error')
                want = {}
            failed = hold.follow(want)
            if failed:
                forget(failed, 'error')
                want = wanted()
            if not want:
                return
        ready, _, _ = select.select([owner, pipe], [], [], TICK)
        if owner in ready:
            return
        fresh = pipe in ready
        if fresh:
            os.read(pipe, 4096)
            continue
        ticks += 1
        away = time.clock_gettime(time.CLOCK_BOOTTIME) - time.monotonic()
        if away - asleep > 1:
            asleep, fresh = away, True
            hold.sent.clear()
            hold.strange.clear()
            continue
        warm = heat()
        hot = hot + 1 if warm is None or warm >= HOT else 0
        slow = [key for key, percent in hold.sent.items() if percent < 100]
        if hot >= 3 and slow:
            forget(slow, 'hot' if warm is not None else 'error')
            fresh = True
        elif ticks % 5 == 0 and (gone := hold.taken()):
            for key in gone:
                hold.held.pop(key, None)
                hold.sent.pop(key, None)
                hold.strange.pop(key, None)
            save('held', hold.held)
            forget(gone, '')
            fresh = True


def compositor():
    sock = dl.ipc_socket(refresh=True)
    if not sock or dl.display_name() != os.environ.get('WAYLAND_DISPLAY'):
        return None
    pid = dl._peer_pid(Path(sock))
    if Path(f'/proc/{pid}/exe').resolve() != dl.root() / 'asciiwm':
        return None
    return os.pidfd_open(pid)


def run():
    folder = state()
    with (folder / 'lock').open('a') as lock:
        for _ in range(21):
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                time.sleep(.1)
        else:
            return
        (folder / 'poke').unlink(missing_ok=True)
        os.mkfifo(folder / 'poke', 0o600)
        pipe = os.open(folder / 'poke', os.O_RDWR | os.O_NONBLOCK)
        hold, owner, ok = Hold(), None, False
        try:
            owner = compositor()
            if owner is not None:
                watch(hold, owner, pipe)
                ok = True
        finally:
            if not hold.release_all() or not ok:
                forget(wanted(), 'error')
            elif wanted():
                forget(wanted(), '')
            (folder / 'poke').unlink(missing_ok=True)
            os.close(pipe)
            if owner is not None:
                os.close(owner)


if __name__ == '__main__':
    run()
