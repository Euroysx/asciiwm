"""The living island: it opens over the middle of the bar, or below one part of it, tells one thing and closes again."""
import ctypes as ct
import math
from pathlib import Path
import random
import subprocess
import threading
import time

import cairo
from gi.repository import Gdk, Gio, GLib, Gtk, Pango, PangoCairo

import awmlib as dl
import bar_skin as skin
import desktop_data as dd
import senses
from kit import cairo_rgba, rounded_rect

WIDE, LEAST, METER = 470, 230, 318
OPEN, CLOSE = .20, .17
HIGH, GAP, SLIDE = 42, 5, .24
STAY = {'meter': 1.5, 'song': 3.2, 'notice': 6.0, 'timer': 4.0, 'eyes': 20.0}
NOISE = '#%&8@x+=:7$*'
PLAIN = 0x250


class Live(ct.Structure):
    _fields_ = [(n, ct.c_float) for n in ('x0', 'x1', 'mx', 'my', 'age', 'level', 'g0', 'g1', 'digits', 'fade')] + [
        ('ink', ct.c_uint32), ('text', ct.c_char * 8)]


def scramble(text, age, seed=0):
    """The words arrive as noise and settle from the left."""
    if age > .62 or not text or any(ord(c) >= PLAIN for c in text):
        return text
    pace = min(.014, .40 / len(text))
    turn = int(age * 28)
    return ''.join(c if c == ' ' or age > .12 + i * pace else NOISE[random.Random(i * 977 + turn * 31 + seed).randrange(len(NOISE))]
                   for i, c in enumerate(text))


def ease(t):
    t = max(0., min(1., t))
    return 1 - (1 - t) ** 3


class Island(Gtk.DrawingArea):
    slides = False

    def __init__(self, bar):
        super().__init__(content_width=WIDE, halign=Gtk.Align.CENTER, valign=Gtk.Align.FILL, visible=False, can_target=False)
        self.bar, self.now, self.waiting = bar, None, None
        self.width = self.goal = self.level = self.aim = 0.
        self.began = self.ends = self.last = self.leaving = 0.
        self.ticking, self.seen = 0, None
        self.paint = getattr(getattr(bar.skin, 'lib', None), 'strip_live', None)
        if self.paint:
            self.paint.argtypes, self.paint.restype = [ct.c_void_p, ct.c_int, ct.c_int, ct.POINTER(Live)], None
        self.surface = None
        self.set_draw_func(self.draw)
        for number in (1, 3):
            click = Gtk.GestureClick(button=number)
            click.connect('released', self.clicked)
            self.add_controller(click)

    def clicked(self, gesture, *_):
        now = self.now
        if now and now.get('action'):
            now['action'](gesture.get_current_button() == 1)
        self.shut()

    def say(self, kind, glyph='', title='', detail='', level=None, action=None, stay=None):
        """Show something. A second word about the same thing only moves the needle."""
        clock = time.monotonic()
        if self.now and self.now['kind'] == 'notice' and kind != 'notice' and not self.leaving and self.ends - clock > 1.2:
            self.waiting = dict(self.now, left=self.ends - clock)
        same = self.now and not self.leaving and kind == 'meter' == self.now['kind'] and self.now['name'] == (glyph.split('_')[0])
        self.now = dict(kind=kind, name=glyph.split('_')[0], glyph=glyph, title=title, detail=detail, action=action)
        if level is not None:
            self.aim = max(0., min(1., level))
            self.now['value'] = str(round(level * 100))
            if not same:
                self.level = 0. if not self.get_visible() else self.level
        self.ends = clock + (stay or STAY[kind])
        if not same:
            self.began = clock
        self.leaving = 0.
        room = max(LEAST, min(WIDE, self.bar.win.get_width() - 24))
        padding = 96 if kind == 'song' else 66
        self.goal = min(room, METER if level is not None else max(LEAST, padding + max(self.long(title, 13), self.long(detail, 10))))
        self.set_can_target(bool(action))
        if not self.get_visible():
            self.width = self.goal if self.slides else 40.
        self.appear()
        self.bar.win.trigger_tooltip_query()
        if not self.ticking:
            self.last = 0.
            self.ticking = self.add_tick_callback(self.tick)

    def appear(self):
        self.set_visible(True)

    def vanish(self):
        self.set_visible(False)

    def busy(self):
        return bool(self.now and not self.leaving)

    def step_aside(self):
        """Another message needs this room. What was not read yet comes back afterwards."""
        left = self.ends - time.monotonic()
        if self.now['kind'] != 'meter' and left > 1.2:
            self.bar.parked.append((self, self.now, left))
        self.shut()

    def shut(self):
        if self.now and not self.leaving:
            self.leaving = time.monotonic()

    def long(self, text, size):
        return self.layout(text, size, None).get_pixel_size()[0] if text else 0

    def layout(self, text, size, wide):
        layout = self.create_pango_layout(text[:200])
        layout.set_single_paragraph_mode(True)
        font = Pango.FontDescription.from_string('DejaVu Sans Mono Bold')
        font.set_absolute_size(size * Pango.SCALE)
        layout.set_font_description(font)
        if wide:
            layout.set_ellipsize(Pango.EllipsizeMode.END)
            layout.set_width(int(wide * Pango.SCALE))
        return layout

    def follow(self):
        pass

    def tick(self, _w, _clock):
        clock = time.monotonic()
        self.follow()
        gap, self.last = min(.05, clock - self.last) if self.last else .016, clock
        if not self.leaving and clock > self.ends:
            back, self.waiting = self.waiting, None
            if back:
                self.say(back['kind'], back['glyph'], back['title'], back['detail'], action=back['action'], stay=back['left'])
            else:
                self.shut()
        if self.leaving and self.gone(clock, gap):
            self.now, self.waiting, self.ticking = None, None, 0
            self.vanish()
            self.bar.win.trigger_tooltip_query()
            self.set_can_target(False)
            return False
        pull = 1 - math.exp(-gap * 19)
        self.width += (self.goal - self.width) * pull
        self.level += (self.aim - self.level) * (1 - math.exp(-gap * 22))
        seen = (round(self.width, 1), round(self.level, 3), self.bar.accent, self.spot(), bool(self.leaving) and clock, min(.9, clock - self.began))
        if seen != self.seen:
            self.seen = seen
            self.queue_draw()
        return True

    def gone(self, clock, _gap):
        return clock - self.leaving > CLOSE

    def spot(self):
        at = self.bar.skin and self.bar.skin.pointer.at
        if not at:
            return -500., -500.
        x, y = self.bar.corner()
        left, top = self.place()
        return at[0] - x - left, at[1] - y - top

    def place(self):
        """Where this starts, seen from the corner of the bar."""
        return (self.bar.win.get_width() - self.get_width()) / 2, 0

    def draw(self, _a, cr, w, h):
        now = self.now
        if not now:
            return
        clock, colors = time.monotonic(), self.bar.colors
        gone = ease((clock - self.leaving) / CLOSE) if self.leaving and not self.slides else 0.
        age, wide = clock - self.began, self.width * (1 - gone) + 30 * gone
        fade = 1 - gone
        wide = min(wide, w)
        x0, x1 = (w - wide) / 2, (w + wide) / 2
        ink = self.bar.accent
        meter = now['kind'] == 'meter'
        if self.paint and self.bar.ascii:
            k = max(1, min(4, self.get_scale_factor()))
            if not self.surface or (self.surface.get_width(), self.surface.get_height()) != (w*k, h*k):
                self.surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, w*k, h*k)
                self.memory = ct.c_char.from_buffer(self.surface.get_data())
            mx, my = self.spot()
            value = now.get('value', '') if meter else ''
            long = self.bar.skin.lib.strip_date_width(value.encode()) if value else 0
            live = Live(x0, x1, mx, my, age, self.level if meter else -1, x0 + 46, x1 - 26 - max(long, 34), x1 - 18 - long, fade, skin.rgb(ink), value.encode())
            self.surface.flush()
            self.paint(ct.addressof(self.memory), w, h, ct.byref(live))
            self.surface.mark_dirty()
            cr.save()
            cr.scale(1/k, 1/k)
            cr.set_source_surface(self.surface, 0, 0)
            cr.paint()
            cr.restore()
        else:
            rounded_rect(cr, x0 + .5, .5, wide - 1, h - 1, min(21, wide/2, h/2))
            cr.set_source_rgba(*cairo_rgba(colors['bg'], .98))
            cr.fill_preserve()
            cr.set_source_rgba(*cairo_rgba(ink, .7))
            cr.set_line_width(1)
            cr.stroke()
            if meter:
                long = x1 - 60 - x0 - 46
                for part, colour in ((1, colors['line']), (self.level, ink)):
                    if part > .01:
                        rounded_rect(cr, x0 + 46, h/2 - 3, long * part, 6, min(3, long * part / 2))
                        cr.set_source_rgba(*cairo_rgba(colour, fade))
                        cr.fill()
                self.words(cr, now['value'], 14, x1 - 50, h/2, 40, colors['text'], fade)
        if wide < 60 or fade < .3:
            return
        cr.save()
        cr.rectangle(x0 + 8, 0, wide - 16, h)
        cr.clip()
        cr.save()
        cr.translate(x0 + 18, h/2 - 9)
        cr.set_source_rgba(*cairo_rgba(ink, fade))
        if now['glyph'] == 'gamma':
            self.words(cr, 'γ', 20, 3, 8, 18, ink, fade)
        else:
            skin.draw_symbol(cr, now['glyph'], 18, 18)
        cr.restore()
        if not meter:
            left = x0 + 46
            room = max(1, wide - (92 if now['kind'] == 'song' else 62))
            title, detail = (scramble(now[key], age, n) if self.bar.ascii else now[key] for n, key in enumerate(('title', 'detail')))
            self.words(cr, title, 13, left, h/2 - (7 if detail else 0), room, colors['text'], fade)
            if detail:
                self.words(cr, detail, 10, left, h/2 + 9, room, ink, fade)
        cr.restore()

    def words(self, cr, text, size, x, y, room, colour, alpha):
        layout = self.layout(text, size, room)
        if self.now['kind'] == 'song':
            layout.set_alignment(Pango.Alignment.CENTER)
        cr.set_source_rgba(*cairo_rgba(colour, alpha))
        cr.move_to(round(x), round(y - layout.get_pixel_size()[1] / 2))
        PangoCairo.show_layout(cr, layout)


class Drop(Island):
    """The same, below the part of the bar it is about. It slides out of the bar and back into it."""
    slides = True

    def __init__(self, bar, part, above=False):
        super().__init__(bar)
        self.part, self.above, self.out = part, above, 0.
        self.set_content_height(HIGH + GAP)
        self.bubble = Gtk.Popover(child=self, autohide=False, has_arrow=False, can_focus=False, css_classes=['drop'],
                                  position=Gtk.PositionType.TOP if above else Gtk.PositionType.BOTTOM)

        self.bubble.set_offset(0, -GAP if above else GAP)
        self.host = part.get_ancestor(Gtk.Button) or part if isinstance(part, Gtk.DrawingArea) else part
        self.bubble.set_parent(self.host)
        self.target = None

    def follow(self):
        """GTK places a popover only on a widget with a layout, so one about a drawing area hangs from its button."""
        ok, at = self.part.compute_bounds(self.host)
        spot = tuple(round(v) for v in (at.get_x(), at.get_y(), at.get_width(), at.get_height())) if ok else None
        if self.host is not self.part and spot and spot != self.target:
            self.target = spot
            box = Gdk.Rectangle()
            box.x, box.y, box.width, box.height = spot
            self.bubble.set_pointing_to(box)

    def appear(self):
        self.follow()
        self.set_content_width(round(self.goal))
        super().appear()
        if not self.bubble.get_mapped():
            self.bubble.popup()

    def tick(self, w, clock):
        before, last = self.out, self.last
        gap = min(.05, time.monotonic() - last) if last else .016
        if not self.leaving:
            self.out = min(1., self.out + gap / SLIDE)
        going = super().tick(w, clock)
        if self.out != before:
            self.queue_draw()
        return going

    def gone(self, _clock, gap):
        self.out = max(0., self.out - gap / SLIDE)
        self.queue_draw()
        return not self.out

    def draw(self, area, cr, w, _h):
        away = (1 - ease(self.out)) * (HIGH + GAP)
        cr.translate(0, round(away if self.above else GAP - away))
        wide = min(w, self.width)
        rounded_rect(cr, (w - wide) / 2, 0, wide, HIGH, 16)
        cr.clip()
        super().draw(area, cr, w, HIGH)

    def vanish(self):
        self.out = 0.
        self.bubble.popdown()
        super().vanish()
        GLib.idle_add(self.bar.dropped)

    def span(self):
        """From where to where it reaches on the screen."""
        wide, middle = self.bar.screen()[0], self.bar.spot_of(self.part) or 0
        left = max(0, min(wide - self.goal, middle - self.goal / 2))
        return left, left + self.goal

    def meets(self, other):
        (a, b), (c, d) = self.span(), other.span()
        return a < d + 8 and c < b + 8

    def place(self):
        surface = self.bubble.get_surface()
        ok, at = self.compute_bounds(self.bubble)
        if not surface or not ok:
            return 9000, 9000
        x, y = self.bubble.get_surface_transform()
        return surface.get_position_x() + x + at.get_x(), surface.get_position_y() + y + at.get_y() + (0 if self.above else GAP)


class Ears:
    """Hears the volume, the microphone and the brightness change, whoever changed them. Costs nothing in between."""
    def __init__(self, heard, recorded=None, screens=Path('/sys/class/backlight')):
        self.heard, self.recorded, self.screens = heard, recorded, screens
        self.stopped, self.process = False, None
        self.known, self.files = {}, []

    def start(self):
        for folder in sorted(self.screens.glob('*'))[:1]:
            self.folder = folder
            self.known['light'] = self.light()
            for path in (folder / 'brightness', dl.runtime() / 'awm/night.lock'):
                watch = Gio.File.new_for_path(str(path)).monitor_file(Gio.FileMonitorFlags.NONE, None)
                watch.set_rate_limit(25)
                watch.connect('changed', lambda *_: self.compare('light', self.light()))
                self.files.append(watch)
        threading.Thread(target=self.listen, daemon=True).start()

    def light(self):
        now, most = dd.number(self.folder / 'brightness'), dd.number(self.folder / 'max_brightness')
        return (dd.screen_level(round(100 * now / most) if now > 1 else 0), False) if most and now is not None else None

    def compare(self, name, now):
        old, self.known[name] = self.known.get(name), now
        if now and old and now != old and not self.stopped:
            self.heard(name, *now)
        return False

    def sound(self):
        for name, target in (('speaker', dd.SINK), ('mic', dd.MIC)):
            GLib.idle_add(self.compare, name, dd.audio(target))

    def recording(self):
        if self.recorded:
            GLib.idle_add(self.recorded, senses.listeners())

    def listen(self):
        import os
        while not self.stopped:
            self.sound()
            try:
                self.process = subprocess.Popen(['pactl', 'subscribe'], env=dict(os.environ, LC_ALL='C'), text=True,
                                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            except OSError:
                return
            self.recording()
            for line in self.process.stdout:
                if ' source-output #' in line:
                    self.recording()
                if "'change' on s" in line and (' sink #' in line or ' source #' in line or ' server' in line):
                    self.sound()
            self.process.wait()
            time.sleep(3)

    def stop(self):
        self.stopped = True
        senses.end(self.process)


def timers(now=None, runtime=None, state=None):
    """What is running: (name, seconds, counts down). A recording comes first."""
    now = time.clock_gettime(time.CLOCK_BOOTTIME) if now is None else now
    runtime, state = runtime or dl.runtime() / 'awm', state or dl.awm_state()
    if dd.recording():
        try:
            return 'record', max(0, time.time() - (runtime / 'record.lock').stat().st_mtime), False
        except OSError:
            pass
    focus = dl.read_json(runtime / 'focus.json', {}) or {}
    if isinstance(focus, dict) and isinstance(focus.get('ends'), (int, float)) and focus['ends'] > now and \
            Path(f'/proc/{focus.get("pid")}').exists():
        return ('focus' if focus.get('mode') == 'work' else 'break'), focus['ends'] - now, True
    watch = dl.read_json(state / 'stopwatch.json', {}) or {}
    try:
        boot = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
        if watch.get('start') is not None and watch.get('boot') == boot:
            return 'stopwatch', max(0, (watch.get('base') or 0) + now * 1000 - watch['start']) / 1000, False
    except (OSError, TypeError, AttributeError):
        pass
    return None


def clock(seconds, down=False):
    seconds = math.ceil(seconds) if down else int(seconds)
    if seconds >= 3600:
        return f'{seconds // 3600}:{seconds // 60 % 60:02d}:{seconds % 60:02d}'
    return f'{seconds // 60:02d}:{seconds % 60:02d}'
