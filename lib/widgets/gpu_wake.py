import fcntl
import os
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
if __package__:
    from .desktop_data import graphics_devices
else:
    from desktop_data import graphics_devices

SLOT = '[0-9a-f]{4,8}:[0-9a-f]{2}:[0-9a-f]{2}[.][0-7]'
PCI = Path('/sys/bus/pci/devices')
DRM = Path('/sys/class/drm')
IDLE = 300
TITLE = 'Keep all GPUs awake'
TIP = 'Allow sleep after 5 min idle. Uses more power.'
ERROR = 'GPU power change failed'
PARTIAL = 'Some GPUs could not be kept awake.'


def text(path):
    try:
        return path.read_text().strip()
    except OSError:
        return ''


def devices(restoring=False):
    result = {}
    for dev, driver in graphics_devices(DRM, PCI):
        power = dev / 'power'
        if text(power / 'control') not in ('on', 'auto') or (not restoring and text(power / 'runtime_status')
                not in ('active', 'suspended', 'resuming', 'suspending')):
            continue
        if re.fullmatch(SLOT, dev.name):
            if (PCI / dev.name).resolve() != dev:
                continue
            result[dev.name] = PCI / dev.name / 'power'
        elif (dev / 'subsystem').resolve().name in ('platform', 'amba'):
            try:
                result[f'drm:{dev.stat().st_ino}'] = power
            except OSError:
                continue
    return result


def write(power, value):
    if value not in ('on', 'auto') or power not in devices(restoring=value == 'auto').values():
        return False
    path = power / 'control'
    try:
        if os.access(path, os.W_OK):
            path.write_text(value + '\n')
        elif path.resolve().is_relative_to('/sys/devices'):
            sp.run(['/usr/bin/sudo', '-n', '/usr/bin/tee', str(path)], input=value + '\n',
                   text=True, stdout=sp.DEVNULL, stderr=sp.DEVNULL, timeout=6, check=True)
        else:
            return False
        return text(path) == value
    except (OSError, sp.SubprocessError):
        return False


def wish():
    return dl.root() / 'gpu-awake'


def state():
    return dl.runtime() / 'awm' / 'gpu-wake'


def enabled():
    return wish().is_file()


def status():
    return text(state() / 'status')


def message():
    return {'error': ERROR, 'partial': PARTIAL}.get(status(), TIP)


def toggle(on):
    if on:
        wish().touch()
    else:
        wish().unlink(missing_ok=True)
    if on or (state() / 'held').is_file():
        sp.Popen([sys.executable, Path(__file__).resolve()], start_new_session=True,
                 stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)


class Hold:
    def __init__(self, folder):
        self.path = folder / 'held'
        self.held = set()
        self.identity = {}
        self.active = 0
        for item in text(self.path).split():
            slot, _, inode = item.partition('@')
            if re.fullmatch(SLOT, slot) or re.fullmatch('drm:[0-9]+', slot):
                self.held.add(slot)
                self.identity[slot] = inode

    def save(self):
        if self.held:
            tmp = self.path.with_suffix('.new')
            tmp.write_text(' '.join(f'{s}@{self.identity[s]}' for s in sorted(self.held)))
            tmp.replace(self.path)
        else:
            self.path.unlink(missing_ok=True)

    def forget(self, slot):
        self.held.discard(slot)
        self.identity.pop(slot, None)

    def restore(self, slot, power):
        if slot not in self.held:
            return
        try:
            inode = str(power.stat().st_ino)
        except OSError:
            return
        if self.identity[slot] not in ('', inode) or text(power / 'control') == 'auto' or write(power, 'auto'):
            self.forget(slot)

    def wake(self):
        cards = devices()
        self.active = 0
        self.present = bool(cards)
        pending = {}
        for slot, power in cards.items():
            try:
                inode = str(power.stat().st_ino)
            except OSError:
                continue
            if self.identity.get(slot) not in (None, '', inode):
                self.forget(slot)
            mode = text(power / 'control')
            if mode == 'auto':
                self.held.add(slot)
                self.identity[slot] = inode
                self.save()
                if not write(power, 'on'):
                    self.restore(slot, power)
                    continue
            elif mode != 'on':
                continue
            pending[slot] = power
        deadline = time.monotonic() + 2
        while pending:
            for slot, power in list(pending.items()):
                if text(power / 'runtime_status') == 'active' and text(power / 'control') == 'on':
                    self.active += 1
                    del pending[slot]
            if not pending or time.monotonic() >= deadline:
                break
            time.sleep(.05)
        for slot, power in pending.items():
            self.restore(slot, power)
        if pending or self.active != len(cards):
            self.save()
        return bool(cards) and self.active == len(cards)

    def release(self):
        if not self.held:
            return True
        cards = devices(restoring=True)
        for slot in self.held.copy():
            if slot in cards:
                self.restore(slot, cards[slot])
            elif slot.startswith('drm:') or not (PCI / slot).exists():
                self.forget(slot)
        self.save()
        return not self.held


def watch(hold, owner, folder):
    stopping = False

    def stop(*_):
        nonlocal stopping
        stopping = True

    for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sig, stop)
    idle = sp.Popen(['/usr/bin/swayidle', '-C', '/dev/null', '-w', 'timeout', str(IDLE),
                     'echo idle', 'resume', 'echo active'], stdout=sp.PIPE)
    try:
        active = True
        due = 0
        while not stopping and enabled():
            ready, _, _ = select.select([owner, idle.stdout], [], [], 0 if not due else 1)
            if owner in ready:
                break
            if idle.stdout in ready:
                events = os.read(idle.stdout.fileno(), 4096).splitlines()
                if not events:
                    return stopping or bool(select.select([owner], [], [], .25)[0])
                if events[-1] not in (b'idle', b'active'):
                    return False
                active = events[-1] == b'active'
                due = 0
            if not stopping and enabled() and time.monotonic() >= due:
                if active:
                    complete = hold.wake()
                    if hold.present and not hold.active:
                        return False
                    phase = 'active' if complete else 'partial'
                else:
                    phase = 'idle' if hold.release() else 'error'
                (folder / 'status').write_text(phase)
                due = time.monotonic() + {'idle': 3600, 'partial': 60}.get(phase, 15)
        return True
    finally:
        idle.terminate()
        try:
            idle.wait(timeout=2)
        except sp.TimeoutExpired:
            idle.kill()
            idle.wait()
        idle.stdout.close()


def run():
    folder = state()
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (folder / 'lock').open('a') as lock:
        for _ in range(21):
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                time.sleep(.1)
        else:
            return
        hold = Hold(folder)
        ok = False
        try:
            if not enabled():
                ok = True
                return
            sock = dl.ipc_socket(refresh=True)
            if not sock or dl.display_name() != os.environ.get('WAYLAND_DISPLAY'):
                return
            pid = dl._peer_pid(Path(sock))
            if Path(f'/proc/{pid}/exe').resolve() != dl.root() / 'asciiwm':
                return
            owner = os.pidfd_open(pid)
            try:
                ok = watch(hold, owner, folder)
            finally:
                os.close(owner)
        finally:
            released = hold.release()
            if not ok or not released:
                wish().unlink(missing_ok=True)
            (folder / 'status').write_text('off' if ok and released else 'error')


if __name__ == '__main__':
    run()