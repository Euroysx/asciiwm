"""The bar, the settings panel and the app menu drawn from characters that follow the pointer.

lib/eye/strip.c does the drawing. This side tells it where the islands, gauges and controls
are, feeds it the pointer, and stops asking for frames as soon as everything has settled.
"""
import ctypes as ct
import json
from pathlib import Path
import socket
import threading
import time

import cairo
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import GLib, Gtk  # noqa: E402

ISLAND, QUIET, BUTTON, GAUGE, BOX, FRAME, CLOCK, PANEL, SLIDER, SWITCH, WORD = range(11)
LIT, FLAT, OFF, PICTURE, HELD = 1, 2, 4, 8, 16  # flags of a panel's BUTTON
FRAME_TIME = 1 / 62  # a 144 Hz screen gains nothing from more
REST, MOVING = .034, .012  # seconds between looks at the pointer


class Item(ct.Structure):
    _fields_ = [('kind', ct.c_int32), ('flags', ct.c_int32), ('x', ct.c_float), ('y', ct.c_float), ('w', ct.c_float),
                ('h', ct.c_float), ('value', ct.c_float), ('colour', ct.c_uint32), ('text', ct.c_char * 8)]


def rgb(text):
    return int(text.lstrip('#')[:6], 16)


def load(path):
    """The painter, or None where it was never built: the bar then keeps its plain look."""
    try:
        lib = ct.CDLL(str(path))
        lib.strip_open.argtypes, lib.strip_open.restype = [ct.c_int] * 3, ct.c_bool
        lib.strip_items.argtypes, lib.strip_items.restype = [ct.POINTER(Item), ct.c_int], None
        lib.strip_colours.argtypes, lib.strip_colours.restype = [ct.POINTER(ct.c_uint32)], None
        lib.strip_step.argtypes, lib.strip_step.restype = [ct.c_float] * 3, ct.c_bool
        lib.strip_ping.argtypes, lib.strip_ping.restype = [ct.c_float] * 2, None
        lib.strip_paint.argtypes, lib.strip_paint.restype = [ct.c_void_p], None
        lib.strip_clock_width.argtypes, lib.strip_clock_width.restype = [ct.c_char_p], ct.c_float
        lib.strip_word_width.argtypes, lib.strip_word_width.restype = [ct.c_int], ct.c_float
    except (OSError, AttributeError):
        return None
    return lib


class Pointer(threading.Thread):
    """Where the mouse is on the canvas. Calls moved() on the main loop when it starts to move."""
    def __init__(self, sock, moved):
        super().__init__(daemon=True)
        self.path, self.moved = str(sock), moved
        self.at, self.busy, self.on = None, False, threading.Event()
        self.same = b''

    def run(self):
        while Path(self.path).is_socket():
            try:
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(3)
                    sock.connect(self.path)
                    with sock.makefile('rb') as lines:
                        while True:
                            self.on.wait()
                            sock.sendall(b'"Cursor"\n')
                            line = lines.readline()
                            if not line:
                                break
                            self.look(line)
                            time.sleep(MOVING if self.busy else REST)
            except OSError:
                pass
            time.sleep(1)

    def look(self, line):
        if line == self.same:
            return
        self.same = line
        try:
            got = json.loads(line)['Ok']['Cursor']
            at = float(got['x']), float(got['y'])
        except (ValueError, KeyError, TypeError):
            return
        if at != self.at:
            self.at = at
            if not self.busy:
                self.busy = True
                GLib.idle_add(self.moved)


class Skin(Gtk.DrawingArea):
    """Lies under the real widgets and paints everything behind the words and symbols."""
    def __init__(self, lib, sock, collect, frame=FRAME_TIME):
        super().__init__(can_target=False)
        self.lib, self.collect, self.frame = lib, collect, frame
        self.stale, self.ticking, self.last = True, False, 0
        self.surface = self.memory = None
        self.items = b''
        self.moving = 0  # until then, controls slide and are looked up again for every picture
        self.origin = lambda: (0, 0)
        self.pointer = Pointer(sock, self.wake)
        self.set_draw_func(self.draw)
        self.pointer.start()

    def switch(self, on):
        self.set_visible(on)
        (self.pointer.on.set if on else self.pointer.on.clear)()
        if on:
            self.touch()

    def colours(self, *values):
        self.lib.strip_colours((ct.c_uint32 * 6)(*map(rgb, values)))
        self.queue_draw()

    def touch(self, seconds=0):
        """Something changed place or value, and may go on changing for a moment."""
        self.stale = True
        if seconds:
            self.moving = time.monotonic() + seconds
            self.wake()
        self.queue_draw()

    def refresh(self):
        """Something may have changed. Look, and draw again only if it did."""
        if b''.join(map(bytes, self.collect(self))) != self.items:
            self.touch()

    def ping(self, x, y):
        self.lib.strip_ping(x, y)
        self.wake()

    def wake(self):
        if not self.ticking and self.get_visible():
            self.ticking, self.pointer.busy, self.last = True, True, 0
            self.add_tick_callback(self.tick)
        return False

    def tick(self, _w, clock):
        now = clock.get_frame_time() / 1e6
        gap = now - self.last if self.last else self.frame
        if gap < self.frame * .8:
            return True
        self.last = now
        sliding = time.monotonic() < self.moving
        self.stale = self.stale or sliding
        if (self.step(gap) or sliding) and self.get_visible():
            self.queue_draw()
            return True
        self.queue_draw()
        self.ticking = self.pointer.busy = False
        return False

    def step(self, gap):
        x, y = self.pointer.at or (0, 0)
        ox, oy = self.origin()
        return self.lib.strip_step(x - ox, y - oy, gap)

    def draw(self, _a, cr, w, h):
        k = max(1, min(4, self.get_scale_factor()))
        if not self.lib.strip_open(w, h, k):
            return
        fresh = not self.surface or (self.surface.get_width(), self.surface.get_height()) != (w*k, h*k)
        if self.stale or fresh:
            self.stale = False
            found = self.collect(self)
            self.items = b''.join(map(bytes, found))
            self.lib.strip_items((Item * len(found))(*found), len(found))
        if fresh:
            self.surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, w*k, h*k)
            self.memory = ct.c_char.from_buffer(self.surface.get_data())
            if self.pointer.at:
                self.step(FRAME_TIME)  # a new size starts dark: light it before it is seen
        self.surface.flush()
        self.lib.strip_paint(ct.addressof(self.memory))
        self.surface.mark_dirty()
        cr.scale(1/k, 1/k)
        cr.set_source_surface(self.surface, 0, 0)
        cr.paint()
