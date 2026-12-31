"""A cat of dots. The harder the PC works, the faster it runs; when there is nothing to do, it sleeps."""
import math

import gi
gi.require_version('Gtk', '4.0')
from gi.repository import GLib, Gtk  # noqa: E402

from kit import cairo_rgba  # noqa: E402

WIDE, HIGH, STEPS = 30, 15, 10
REST = .06


def blank():
    return [[False] * WIDE for _ in range(HIGH)]


def oval(dots, cx, cy, rx, ry):
    for y in range(HIGH):
        for x in range(WIDE):
            if ((x + .5 - cx) / rx) ** 2 + ((y + .5 - cy) / ry) ** 2 <= 1:
                dots[y][x] = True


def stroke(dots, points):
    for (ax, ay), (bx, by) in zip(points, points[1:]):
        n = max(1, math.ceil(2 * max(abs(bx - ax), abs(by - ay))))
        for i in range(n + 1):
            x, y = int(ax + (bx - ax) * i / n), int(ay + (by - ay) * i / n)
            if 0 <= x < WIDE and 0 <= y < HIGH:
                dots[y][x] = True


def head(dots, x, y):
    oval(dots, x, y, 3.6, 2.6)
    for side in (-1, 1):
        stroke(dots, [(x + 2.1 * side + .2, y - 2), (x + 2.6 * side + .2, y - 3.2)])
        stroke(dots, [(x + 1.2 * side + .2, y - 2), (x + 2.1 * side + .2, y - 2)])
    dots[int(y - .3)][int(x + 1.6)] = False


def running(step):
    """One step of a gallop: the back bends and stretches, the legs gather and reach."""
    dots, turn = blank(), 2 * math.pi * step / STEPS
    reach, lift = math.sin(turn), .8 * math.cos(turn)
    y = 7.4 - lift
    oval(dots, 15, y - .5 * (reach < -.3), 6.2 + .8 * reach, 1.9 - .2 * reach)
    oval(dots, 11 - .4 * reach, y + .2, 2.6, 2.3)
    oval(dots, 19 + .5 * reach, y - .1, 2.4, 2)
    head(dots, 24.4 + .7 * reach, y - 2.2 - .3 * reach)
    wave = .9 * math.sin(turn - 1)
    stroke(dots, [(9.5, y - .6), (6.5, y - .4 + wave), (4, y - 1.6 + wave), (2.4, y - 3.6 - wave), (2.6, y - 5.4 - wave)])
    stroke(dots, [(9.5, y), (6.5, y + .4 + wave), (4.6, y - .6 + wave)])
    for hip, phase in ((19.5, 0), (18.5, .8), (11, math.pi), (10, math.pi + .8)):
        swing, up = math.sin(turn + phase), max(0, math.cos(turn + phase))
        foot = 13.8 - 2.4 * up
        knee = (hip + 1.6 * swing + (.8 if hip < 14 else -.4), (y + foot) / 2 + 1)
        stroke(dots, [(hip, y + 1), knee, (hip + 4.6 * swing, foot)])
    return dots


def sleeping():
    dots = blank()
    oval(dots, 13, 10.6, 8, 4)
    oval(dots, 21.5, 11.4, 3.9, 2.9)
    for side in (-1, 1):
        stroke(dots, [(21.7 + 2.3 * side, 9), (21.7 + 2.7 * side, 7.6)])
        stroke(dots, [(21.7 + 1.4 * side, 9), (21.7 + 2.3 * side, 9)])
    for x, y in ((19, 11), (20, 11), (23, 11), (24, 11), (17, 9), (17, 10), (17, 11), (17, 12), (18, 13)):
        dots[y][x] = False
    stroke(dots, [(5, 11), (3.4, 12.6), (4.4, 14), (12, 14.2), (17, 14.2)])
    for x in range(6, 16):
        dots[13][x] = x > 13
    return dots


FRAMES = [running(n) for n in range(STEPS)]
ASLEEP = sleeping()


def pace(busy):
    """Seconds for one picture; none at rest."""
    return None if busy < REST else .13 - .095 * min(1, busy) ** .7


class Cat(Gtk.DrawingArea):
    def __init__(self, bar, dot=1.55):
        super().__init__(content_width=round(WIDE * dot), content_height=round(HIGH * dot), valign=Gtk.Align.CENTER)
        self.dot = dot
        self.bar, self.busy, self.step, self.timer = bar, 0., 0, 0
        self.set_draw_func(self.draw)
        self.connect('map', lambda *_: self.go())
        self.connect('unmap', lambda *_: self.halt())

    def work(self, busy):
        self.busy = self.busy * .4 + busy * .6
        if self.get_mapped():
            self.go()

    def go(self):
        if not self.timer and pace(self.busy):
            self.timer = GLib.timeout_add(round(pace(self.busy) * 1000), self.run)
        elif not self.timer:
            self.queue_draw()

    def halt(self):
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0

    def run(self):
        self.timer, self.step = 0, (self.step + 1) % STEPS
        self.queue_draw()
        self.go()
        return False

    def draw(self, _a, cr, w, h):
        dots, size = FRAMES[self.step] if pace(self.busy) else ASLEEP, self.dot
        left, top = (w - WIDE * size) / 2, (h - HIGH * size) / 2
        cr.set_source_rgba(*cairo_rgba(self.bar.accent, .95))
        for y, line in enumerate(dots):
            for x, on in enumerate(line):
                if on:
                    cr.arc(left + (x + .5) * size, top + (y + .5) * size, size * .47, 0, 7)
                    cr.fill()
