#!/usr/bin/python3
"""awm tour: fly the view through your windows, signs or saved places.

  awm tour                 start (run it again to stop)
  awm tour windows|signs|places
  awm tour --hold 3        seconds to stay at each stop
  awm tour --speed 1.5     faster or slower flights
  awm tour --loop          until you stop it
  awm tour --dry           print the stops and leave the view alone

The camera follows the path from van Wijk and Nuij, "Smooth and efficient
zooming and panning" (2003): it pulls back, travels, then dives in, and the
picture appears to move at a constant pace. Pan, zoom or jump yourself and the
tour ends where you are. No window is moved, focused or resized.
"""
import argparse
import fcntl
import json
import math
import os
from pathlib import Path
import signal
import socket
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import awmlib as dl  # noqa: E402

RHO = 1.35          # how much a flight prefers zooming out over travelling
SECONDS = .62       # per unit of path length
RATE = 1 / 90


class TakenOver(Exception):
    """Somebody else moved the view."""


# ------------------------------------------------------------------ the path
def flight(start, end, width):
    """Path from one (x, y, zoom) to another. Returns (length, at(s))."""
    x0, y0, z0 = start
    x1, y1, z1 = end
    w0, w1 = width / z0, width / z1
    far = math.hypot(x1 - x0, y1 - y0)
    if far < 1e-3 * min(w0, w1):
        length = abs(math.log(w1 / w0)) / RHO
        way = 1 if w1 > w0 else -1

        def zoom_only(s):
            f = s / length if length else 1
            return (x0 + (x1 - x0) * f, y0 + (y1 - y0) * f,
                    width / (w0 * math.exp(way * RHO * s)))
        return length, zoom_only

    def r(i):
        w = (w1, w0)[i == 0]
        b = (w1 * w1 - w0 * w0 + (-1) ** i * RHO ** 4 * far * far) / (2 * w * RHO * RHO * far)
        return -math.asinh(b)
    r0, r1 = r(0), r(1)
    length = (r1 - r0) / RHO

    def at(s):
        u = w0 / (RHO * RHO) * (math.cosh(r0) * math.tanh(RHO * s + r0) - math.sinh(r0))
        w = w0 * math.cosh(r0) / math.cosh(RHO * s + r0)
        f = u / far
        return x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, width / w
    return length, at


def ease(t):
    """Smootherstep: no jolt when a flight starts or lands."""
    t = min(1.0, max(0.0, t))
    return t * t * t * (t * (6 * t - 15) + 10)


def frames(start, end, width, speed=1.0):
    """(duration, view(seconds)) for one flight; the last view is exactly `end`."""
    length, at = flight(start, end, width)
    took = min(6.0, max(.45, length * SECONDS)) / speed

    def view(seconds):
        if seconds >= took:
            return end
        return at(length * ease(seconds / took))
    return took, view


# ------------------------------------------------------------------ the stops
def zones(signs, windows, limit=2600):
    """Every sign with the windows closest to it, in the order of the signs."""
    found = [[s, []] for s in signs]
    for w in windows:
        def gap(entry):
            return math.hypot(entry[0]['position'][0] - w['position'][0], entry[0]['position'][1] - w['position'][1])
        if found and gap(near := min(found, key=gap)) <= limit:
            near[1].append(w)
    return [(s, near) for s, near in found]


def reading_order(windows):
    """Left to right in rows, top row first (the canvas has y up)."""
    rest = sorted(windows, key=lambda w: -w['position'][1])
    out = []
    while rest:
        top = rest[0]
        line = [w for w in rest if top['position'][1] - w['position'][1] <= max(200, top['size'][1] / 2)]
        out += sorted(line, key=lambda w: w['position'][0])
        rest = [w for w in rest if w not in line]
    return out


def stops(st, kind=None, places=None):
    """[(name, (x, y, zoom))]: places if you saved some, else signs, else windows."""
    size = dl.viewport(st)
    every = dl.windows(st)
    signs = [w for w in every if w.get('app_id') == 'awm-sign']
    rest = [w for w in every if w not in signs and not w.get('suspended')]
    apps = [w for w in rest if dl.is_app(w)]
    places = dl.places() if places is None else places

    def fit(ws, pad):
        (x, y), z = dl.fit_view(ws, size, padding=pad)
        return x, y, z
    if kind is None:
        kind = 'places' if len(places) > 1 else 'signs' if len(signs) > 1 else 'windows'
    if kind == 'places':
        return [(n, (*map(float, p['camera']), float(p['zoom']))) for n, p in places.items()]
    if kind == 'signs':
        return [(s.get('title', '').removeprefix('AsciiWm sign · '), fit([s, *near], 90))
                for s, near in zones(reading_order(signs), rest)]  # AsciiWm's own cards belong to a place too
    return [(w.get('title') or w['app_id'], fit([w], 70)) for w in reading_order(apps)]


def overview(st):
    ws = [w for w in dl.windows(st) if not w.get('suspended')]
    (x, y), z = dl.fit_view(ws, dl.viewport(st), padding=70)
    return x, y, z


# ------------------------------------------------------------------ steering
class Pilot:
    """One IPC connection that steers the view and notices when you do."""

    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(3)
        self.sock.connect(path)
        self.lines = self.sock.makefile('rb')
        self.sent = None

    def ask(self, *requests):
        self.sock.sendall(b''.join(json.dumps(r).encode() + b'\n' for r in requests))
        out = []
        for _ in requests:
            reply = json.loads(self.lines.readline() or b'{"Err": "canvas closed"}')
            if 'Err' in reply:
                raise OSError(reply['Err'])
            out.append(reply['Ok'])
        return out

    def view(self):
        camera, zoom = self.ask({'Camera': None}, {'Zoom': None})
        return camera['Camera']['x'], camera['Camera']['y'], zoom['Zoom']

    def mine(self, reply):
        """Is the view still heading where we sent it? The compositor knows a new
        target at once, also when no frame was drawn since."""
        got = reply['Landing']
        x, y, z = self.sent
        off = math.hypot(got['x'] - x, got['y'] - y) * z + 600 * abs(math.log(got['zoom'] / z))
        return off <= 1.5

    def check(self):
        if self.sent and not self.mine(self.ask('Landing')[0]):
            raise TakenOver

    def steer(self, view):
        x, y, z = view
        # Sent together, so nobody can slip in between the look and the change.
        before, _, _, after = self.ask('Landing', {'Camera': [x, y]}, {'Zoom': z}, 'Landing')
        if self.sent and not self.mine(before):
            theirs = before['Landing']  # give back the view they asked for
            self.ask({'Camera': [theirs['x'], theirs['y']]}, {'Zoom': theirs['zoom']})
            raise TakenOver
        after = after['Landing']  # the zoom may have been held to its limits
        self.sent = after['x'], after['y'], after['zoom']

    def fly(self, end, width, speed):
        took, view = frames(self.view(), end, width, speed)
        begun = time.monotonic()
        while True:
            now = time.monotonic() - begun
            self.steer(view(now))
            if now >= took:
                return
            time.sleep(max(0, RATE - (time.monotonic() - begun - now)))

    def land(self, view, focused):
        """Come to rest at home. Hover focus may have followed the pointer onto a
        window we flew past, so the keyboard goes back to where it was. Sent
        together: focusing alone would move the view."""
        x, y, z = view
        now = next((w['id'] for w in self.ask('State')[0]['State']['windows'] if w['is_focused']), None)
        if focused is not None and now != focused:
            self.ask({'Focus': focused}, {'Camera': [x, y]}, {'Zoom': z})

    def stay(self, seconds):
        until = time.monotonic() + seconds
        while (left := until - time.monotonic()) > 0:
            self.check()
            time.sleep(min(.1, left))


def lock_path():
    path = dl.runtime() / 'awm'
    path.mkdir(mode=0o700, parents=True, exist_ok=True)
    return path / 'tour.lock'


def stop_running():
    """End a running tour. True when there was one."""
    with lock_path().open('a+') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return False
        except OSError:
            lock.seek(0)
            pid = lock.read().strip()
            if pid.isdecimal():  # the holder of the lock wrote it, so it is alive and ours
                os.kill(int(pid), signal.SIGTERM)
            return True


def main(argv):
    ap = argparse.ArgumentParser(prog='awm tour', description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('kind', nargs='?', choices=('windows', 'signs', 'places', 'stop'))
    ap.add_argument('--hold', type=float, default=1.6)
    ap.add_argument('--speed', type=float, default=1.0)
    ap.add_argument('--loop', action='store_true')
    ap.add_argument('--dry', action='store_true')
    args = ap.parse_args(argv)
    if not .1 <= args.speed <= 10 or not 0 <= args.hold <= 600:
        ap.error('--speed takes 0.1 to 10 and --hold 0 to 600')
    if args.kind == 'stop':
        print('tour stopped' if stop_running() else 'no tour is running')
        return 0
    if not args.dry and stop_running():
        print('tour stopped')
        return 0
    st = dl.state()
    if not st:
        print('canvas is not running', file=sys.stderr)
        return 1
    route = stops(st, args.kind)
    if not route:
        print('nothing to visit: open some windows, or save a place first', file=sys.stderr)
        return 1
    if args.dry:
        for name, (x, y, z) in route:
            print(f'{name[:40]:<40} {x:>9.0f} {y:>9.0f} {z * 100:>5.0f}%')
        return 0

    def quit_(*_):
        raise SystemExit(0)
    signal.signal(signal.SIGTERM, quit_)
    signal.signal(signal.SIGINT, quit_)
    with lock_path().open('a+') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            return 0
        lock.truncate(0)
        lock.write(str(os.getpid()))
        lock.flush()
        pilot = Pilot(dl.ipc_socket())
        width, home = dl.viewport(st)[0], pilot.view()
        focused = next((w['id'] for w in st['windows'] if w.get('is_focused')), None)
        try:
            while True:
                if len(route) > 1:
                    pilot.fly(overview(dl.state() or st), width, args.speed)
                    pilot.stay(args.hold / 2)
                for _, view in route:
                    pilot.fly(view, width, args.speed)
                    pilot.stay(args.hold)
                if not args.loop:
                    break
            pilot.fly(home, width, args.speed)
            pilot.stay(.35)
            pilot.land(home, focused)
        except TakenOver:
            print('tour ended: the view is yours')
        except (OSError, ValueError) as exc:
            print('tour ended:', exc, file=sys.stderr)
            return 1
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
