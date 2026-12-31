#!/usr/bin/python3
from collections import namedtuple
import colorsys
import io
import math
import random
import threading
import time
from urllib.parse import unquote, urlsplit
from urllib.request import Request, urlopen

import cairo
from kit import ASCII, Card, Gdk, GLib, Gtk, Pango, clipped, dl, label, row, task
import gi
gi.require_version('GdkPixbuf', '2.0')
gi.require_version('PangoCairo', '1.0')
from gi.repository import GdkPixbuf, Gio, PangoCairo  # noqa: E402
import bar_skin  # noqa: E402
import chars  # noqa: E402
import lang  # noqa: E402
import tint  # noqa: E402
from desktop_data import playback  # noqa: E402
from pulse_pcm import PCM  # noqa: E402
from pulse_track import EMPTY, LEAD, SHORT_GAP, Tracker, sung  # noqa: E402

ACCENT, INK, DIM = '#86e0d1', '#edf2ff', '#93a2bd'
DOTS = '● ● ●'
INTRO, SCRAPS, HOLD = 3500, 5, 3.0
ENTER, LEAVE = .62, .5
COVER = 8 * 1024 * 1024
CSS = """
.song { font-size: 15px; font-weight: 700; }
.who { color: #93a2bd; font-size: 12px; }
.when { font-size: 11px; color: #93a2bd; font-feature-settings: 'tnum'; }
.say { font-size: 15px; }
.card button.key { min-width: 30px; padding: 1px 4px; font-weight: 700; }
"""

Row = namedtuple('Row', 'line start end words')
Lane = namedtuple('Lane', 'first last left right top bottom rtl')


def grain(size):
    ch = max(4, size / 13)
    return ch * .62, ch


def clamp(v, low=0., high=1.):
    return max(low, min(high, v))


def ease(v):
    return 1 - (1 - clamp(v)) ** 3


def stamp(seconds):
    minutes, seconds = divmod(max(0, int(seconds or 0)), 60)
    return f'{minutes}:{seconds:02d}'


def rows_of(lyrics):
    if not lyrics.times:
        return [Row(line.strip(), None, None, ()) for line in lyrics.plain.splitlines()]
    found = []
    for i, start in enumerate(lyrics.times):
        end = lyrics.times[i+1] if i + 1 < len(lyrics.times) else None
        if lyrics.lines[i] or end is not None and end - start >= SHORT_GAP:
            found.append(Row(lyrics.lines[i], start, end, lyrics.words[i] if lyrics.words else ()))
    if found and found[0].line and found[0].start > INTRO:
        found.insert(0, Row('', 0, found[0].start, ()))
    return found


def row_at(rows, now):
    at = None
    if now is not None:
        for i, r in enumerate(rows):
            if r.start is None or r.start > now + LEAD:
                break
            at = i
    return at


def reach(r, now, reduced=False):
    if now is None:
        return 0.
    if not r.line:
        return len(DOTS) * clamp((now - r.start) / max(1, r.end - r.start))
    if r.words:
        at = sung(r.words, now)
        return float(next((n for _, n in r.words if n >= at), at)) if reduced else at
    return len(r.line) * (1. if reduced else ease((now + LEAD - r.start) / 520))


def accent_of(pixels, stride, wide, high, channels):
    best, total = {}, 0
    for y in range(high):
        for x in range(wide):
            at = y*stride + x*channels
            hue, level, strength = colorsys.rgb_to_hls(*(v / 255 for v in pixels[at:at+3]))
            weight = strength * (1 - abs(2*level - 1))
            if weight > .12:
                kept = best.setdefault(int(hue * 18) % 18, [0, 0, 0])
                kept[0] += weight
                kept[1] += weight * hue
                kept[2] += weight * strength
                total += weight
    if total < wide * high * .03:
        return ACCENT
    weight, hue, strength = max(best.values())
    r, g, b = colorsys.hls_to_rgb(hue / weight, .72, clamp(strength / weight, .55, .92))
    return '#%02x%02x%02x' % (round(r*255), round(g*255), round(b*255))


def read_cover(url, online):
    parts = urlsplit(url)
    if parts.scheme == 'file' and parts.netloc in ('', 'localhost'):
        file = Gio.File.new_for_path(unquote(parts.path))
        info = file.query_info('standard::type,standard::size', Gio.FileQueryInfoFlags.NONE, None)
        if info.get_file_type() != Gio.FileType.REGULAR or info.get_size() > COVER:
            return None
        data = file.load_contents(None)[1]
    elif parts.scheme == 'https' and online:
        with urlopen(Request(url, headers={'User-Agent': 'AsciiWm/1'}), timeout=6) as answer:
            data = answer.read(COVER + 1)
    else:
        return None
    if not data or len(data) > COVER:
        return None
    image = GdkPixbuf.Pixbuf.new_from_stream_at_scale(Gio.MemoryInputStream.new_from_data(data), 640, 640, True, None)
    tiny = image.scale_simple(24, 24, GdkPixbuf.InterpType.BILINEAR)
    colour = accent_of(tiny.get_pixels(), tiny.get_rowstride(), 24, 24, tiny.get_n_channels())
    ok, png = image.save_to_bufferv('png', ['compression'], ['1'])
    return (cairo.ImageSurface.create_from_png(io.BytesIO(png)), colour) if ok else None


def record():
    size = 480
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    cr = cairo.Context(s)
    cr.set_source_rgb(.05, .07, .1)
    cr.paint()
    for r in range(226, 84, -3):
        cr.arc(size/2, size/2, r, 0, math.tau)
        cr.set_source_rgb(*(.20 + .16 * (r // 3 % 4 == 0) + d for d in (0, .03, .07)))
        cr.fill()
    for turn in (.35, .35 + math.pi):
        cr.move_to(size/2, size/2)
        cr.arc(size/2, size/2, 226, turn, turn + .42)
        cr.close_path()
        cr.set_source_rgba(.8, .95, 1, .30)
        cr.fill()
    for r, colour in ((82, ACCENT), (58, '#5fb7aa'), (12, '#0c131c')):
        cr.arc(size/2, size/2, r, 0, math.tau)
        cr.set_source_rgb(*chars.rgb(colour))
        cr.fill()
    return s


def composed(cr, text, size, wide, face='DejaVu Sans Bold', gap=0):
    layout = PangoCairo.create_layout(cr)
    font = Pango.FontDescription.from_string(face)
    font.set_absolute_size(size * Pango.SCALE)
    layout.set_font_description(font)
    layout.set_width(int(max(40, wide) * Pango.SCALE))
    layout.set_wrap(Pango.WrapMode.WORD_CHAR)
    layout.set_spacing(round(gap * Pango.SCALE))
    layout.set_text(text, -1)
    return layout


def balanced(layout, wide):
    many = layout.get_line_count()
    if many < 2 or any(layout.get_line_readonly(n).get_resolved_direction() == Pango.Direction.RTL for n in range(many)):
        return layout
    low, high = wide / many * .7, wide
    while high - low > 6:
        middle = (low + high) / 2
        layout.set_width(int(middle * Pango.SCALE))
        if layout.get_line_count() > many or layout.get_pixel_size()[0] > middle + 1:
            low = middle
        else:
            high = middle
    layout.set_width(int(high * Pango.SCALE))
    return layout


def blank_context():
    cr = cairo.Context(cairo.ImageSurface(cairo.FORMAT_A8, 1, 1))
    options = cairo.FontOptions()
    options.set_hint_style(cairo.HINT_STYLE_NONE)
    options.set_hint_metrics(cairo.HINT_METRICS_OFF)
    cr.set_font_options(options)
    return cr


class Sprite:
    def __init__(self, text, size, wide, scale, look, ascii=True, scraps=True):
        self.cw, self.ch = grain(size) if ascii else (1, 1)
        self.scale = scale
        back = chars.DEPTH if ascii else 0
        room = wide - back * self.cw - 2
        layout = balanced(composed(blank_context(), text, size, room, gap=size * .12), room)
        self.lanes, self.at = self.measure(layout, text)
        high = layout.get_pixel_size()[1]
        self.wide = wide
        self.high = high + (back + 1) // 2 * self.ch + 2
        self.pad = back * self.cw
        self.drop = (back + 1) // 2 * self.ch
        cold, hot, flash, up = look
        if ascii:
            cells = self.cells(layout, room, high)
            self.cold, self.hot, self.flash = (self.paint(cells, c, up) for c in (cold, hot, flash))
            self.scraps = []
            if scraps:
                piles = [{} for _ in range(SCRAPS)]
                for at, cell in cells.items():
                    piles[random.Random(at[0] * 991 + at[1] * 13).randrange(SCRAPS)][at] = cell
                self.scraps = [(self.paint(p, cold, up), self.paint(p, hot, up)) for p in piles]
        else:
            self.cold, self.hot, self.flash = (self.plain(layout, c) for c in (cold, hot, flash))
            self.scraps = [(self.cold, self.hot)] if scraps else []

    @staticmethod
    def measure(layout, text):
        offsets = [0]
        for ch in text:
            offsets.append(offsets[-1] + len(ch.encode()))
        index = {b: n for n, b in enumerate(offsets)}
        lanes, places, walk = [], [0.] * (len(text) + 1), layout.get_iter()
        while True:
            line, (_ink, box) = walk.get_line_readonly(), walk.get_line_extents()
            first, last = index[line.start_index], index[line.start_index + line.length]
            rtl = line.get_resolved_direction() == Pango.Direction.RTL
            left = box.x / Pango.SCALE
            for n in range(first, last + 1):
                places[n] = left + line.index_to_x(offsets[n], False) / Pango.SCALE
            lanes.append([first, last, left, left + box.width / Pango.SCALE, box.y / Pango.SCALE,
                          (box.y + box.height) / Pango.SCALE, rtl, places[first:last + 1]])
            if not walk.next_line():
                break
        return [Lane(*lane[:7]) for lane in lanes], [lane[7] for lane in lanes]

    def cells(self, layout, wide, high):
        cols, rows = math.ceil(wide / self.cw) + 1, math.ceil(high / self.ch) + 1
        img = cairo.ImageSurface(cairo.FORMAT_A8, cols, rows)
        cr = cairo.Context(img)
        cr.scale(1 / self.cw, 1 / self.ch)
        PangoCairo.layout_path(cr, layout)
        cr.fill()
        img.flush()
        data, stride = bytes(img.get_data()), img.get_stride()
        cover = {(c, r): v for r in range(rows) for c, v in enumerate(data[r*stride:r*stride + cols]) if v > 96}
        top = len(chars.RAMP) - 1
        out = {(c, r): (min(top, v * len(chars.RAMP) // 255), 'face' if (c, r-1) in cover else 'roof')
               for (c, r), v in cover.items()}
        for d in range(1, chars.DEPTH + 1):
            for c, r in cover:
                if d == 1 and (c, r + 2) in cover and (c, r + 1) not in cover:
                    continue
                out.setdefault((c + d, r + (d + 1) // 2), (top + (1 if d < chars.DEPTH else 2), 'wall'))
        return out

    def surface(self):
        s = cairo.ImageSurface(cairo.FORMAT_ARGB32, math.ceil(self.wide * self.scale), math.ceil(self.high * self.scale))
        s.set_device_scale(self.scale, self.scale)
        return s

    def paint(self, cells, colour, up):
        s = self.surface()
        cr = cairo.Context(s)
        cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(self.ch * 1.06)
        signs = [cr.get_scaled_font().text_to_glyphs(0, 0, ch, False)[0].index for ch in chars.RAMP + '/:']
        shades = {'wall': (chars.mix(colour, (0, 0, 0) if sum(up) else (1, 1, 1), .52), .62), 'face': (colour, .5),
                  'roof': (chars.mix(colour, up, .55), .5)}
        for part, (tone, ground) in shades.items():
            mine = [(c * self.cw, r * self.ch, n) for (c, r), (n, p) in cells.items() if p == part]
            cr.set_source_rgba(*tone, ground)
            for x, y, _n in mine:
                cr.rectangle(x, y, self.cw + .4, self.ch + .4)
            cr.fill()
            cr.set_source_rgb(*tone)
            cr.show_glyphs([cairo.Glyph(signs[n], x, y + self.ch * .82) for x, y, n in mine])
        return s

    def plain(self, layout, colour):
        s = self.surface()
        cr = cairo.Context(s)
        cr.set_source_rgb(*colour)
        PangoCairo.show_layout(cr, layout)
        return s

    def swept(self, at):
        found = []
        for lane, places in zip(self.lanes, self.at):
            if at >= lane.last:
                found.append((lane, lane.left - 2, lane.right + self.pad + 2, None))
            elif at > lane.first:
                n = int(at) - lane.first
                x = places[n] + (places[n+1] - places[n]) * (at - int(at))
                found.append((lane, x, lane.right + self.pad + 2, x) if lane.rtl else (lane, lane.left - 2, x, x))
        return found

    def fill(self, cr, x, y, at, alpha=1., soft=16):
        edges = []
        for lane, left, right, edge in self.swept(at):
            top, high = y + lane.top, lane.bottom - lane.top + self.drop
            cr.save()
            if edge is None:
                cr.rectangle(x + left, top, right - left, high)
                cr.clip()
                cr.set_source_surface(self.hot, x, y)
                cr.paint_with_alpha(alpha)
            else:
                cr.rectangle(x + left - (soft if lane.rtl else 0), top, right - left + soft, high)
                cr.clip()
                fade = cairo.LinearGradient(x + edge - soft, 0, x + edge + soft, 0)
                fade.add_color_stop_rgba(0, 0, 0, 0, 0 if lane.rtl else alpha)
                fade.add_color_stop_rgba(1, 0, 0, 0, alpha if lane.rtl else 0)
                cr.set_source_surface(self.hot, x, y)
                cr.mask(fade)
                middle = y + (lane.top + lane.bottom) / 2
                glow = cairo.RadialGradient(x + edge, middle, 0, x + edge, middle, high * .8)
                glow.add_color_stop_rgba(0, 0, 0, 0, .85 * alpha)
                glow.add_color_stop_rgba(1, 0, 0, 0, 0)
                cr.set_source_surface(self.flash, x, y)
                cr.mask(glow)
                edges.append((x + edge, top, lane.bottom - lane.top))
            cr.restore()
        return edges


class Stage(Gtk.DrawingArea):
    def __init__(self, clock, jump):
        super().__init__(hexpand=True, vexpand=True)
        self.clock, self.jump = clock, jump
        self.rows, self.now, self.was = [], None, None
        self.changed = self.appeared = self.last = self.touched = 0.
        self.scroll = self.aim = 0.
        self.hover = self.ticking = None
        self.playing = self.reduced = self.stale = False
        self.drawn = None
        self.accent = ACCENT
        self.sprites, self.wanted, self.heights, self.words = {}, set(), {}, {}
        self.shown, self.sparks, self.edge, self.spent = [], [], None, 0.
        self.bands, self.target, self.heard = [0.] * 64, (0.,) * 64, 0.
        self.lock = threading.Condition()
        self.queue, self.done = [], False
        self.set_draw_func(self.draw)
        self.connect('resize', lambda *_: self.forget())
        tint.changed(self.forget)
        move = Gtk.EventControllerMotion()
        move.connect('enter', lambda _c, x, y: self.point(y))
        move.connect('motion', lambda _c, x, y: self.point(y))
        move.connect('leave', lambda *_: self.point(None))
        wheel = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL)
        wheel.connect('scroll', self.wheel)
        press = Gtk.GestureClick()
        press.connect('released', self.press)
        for c in (move, wheel, press):
            self.add_controller(c)
        threading.Thread(target=self.work, daemon=True).start()

    def close(self):
        with self.lock:
            self.done = True
            self.lock.notify()

    def forget(self):
        with self.lock:
            self.queue.clear()
        self.sprites.clear()
        self.wanted.clear()
        self.heights.clear()
        self.words.clear()
        self.animate()

    def load(self, rows):
        self.rows, self.now, self.was = rows, None, None
        self.scroll = self.aim = 0.
        self.appeared = time.monotonic()
        self.sparks.clear()
        self.forget()

    def dye(self, accent):
        if accent != self.accent:
            self.accent = accent
            self.forget()

    def sizes(self):
        wide = max(200, self.get_width() - 2 * self.margin())
        return clamp(wide / 14, 26, 92), clamp(wide / 40, 13, 24)

    def margin(self):
        return 22

    def look(self):
        return chars.mix(chars.tone(DIM), chars.tone('#141b2a'), .25), chars.tone(self.accent), \
            chars.mix(chars.tone(self.accent), chars.lifted(), .75), chars.lifted()

    def text(self, i):
        return self.rows[i].line or DOTS

    def height(self, i, big):
        key = i, big
        if key not in self.heights:
            size = self.sizes()[0 if big else 1]
            wide = self.get_width() - 2 * self.margin()
            if big:
                back = chars.DEPTH if ASCII else 0
                cw, ch = grain(size)
                got = composed(blank_context(), self.text(i), size, wide - back * cw - 2, gap=size * .12)
                self.heights[key] = got.get_pixel_size()[1] + (back + 1) // 2 * ch + size * .5
            else:
                self.heights[key] = self.small(i).get_pixel_size()[1] + size * .85
        return self.heights[key]

    def small(self, i):
        if i not in self.words:
            text = self.rows[i].line or ('♪' if self.rows[i].start is not None else ' ')
            self.words[i] = composed(blank_context(), text, self.sizes()[1],
                                     self.get_width() - 2 * self.margin() - 52, 'DejaVu Sans Mono Bold')
        return self.words[i]

    def sprite(self, i):
        if i is None or not 0 <= i < len(self.rows):
            return None
        got = self.sprites.get(i)
        if not got and i not in self.wanted:
            self.wanted.add(i)
            job = (i, self.text(i), self.sizes()[0], self.get_width() - 2 * self.margin(),
                   max(1, self.get_scale_factor()), self.look())
            with self.lock:
                self.queue.append(job)
                self.lock.notify()
        return got

    def work(self):
        while True:
            with self.lock:
                while not self.queue and not self.done:
                    self.lock.wait()
                if self.done:
                    return
                i, text, size, wide, scale, look = self.queue.pop(0)
            made = Sprite(text, size, wide, scale, look, ASCII, not self.reduced)
            GLib.idle_add(self.made, i, (size, wide, scale, look), made)

    def made(self, i, key, sprite):
        if i in self.wanted and key == (self.sizes()[0], self.get_width() - 2 * self.margin(),
                                        max(1, self.get_scale_factor()), self.look()) \
                and i < len(self.rows):
            self.sprites[i] = sprite
            self.wanted.discard(i)
            for old in [k for k in self.sprites if self.now is not None and k not in (self.was, *range(self.now - 1, self.now + 4))]:
                del self.sprites[old]
            self.animate()
        return False

    def listen(self, frame, _hit):
        if len(frame) == 64:
            self.target, self.heard = tuple(frame), time.monotonic()
            self.animate()

    def point(self, y):
        self.hover = y
        found = self.under(y)
        self.set_cursor_from_name('pointer' if found is not None and self.rows[found].start is not None else None)
        self.animate()

    def under(self, y):
        return None if y is None else next((i for i, top, bottom in self.shown if top <= y < bottom), None)

    def wheel(self, _c, _dx, dy):
        self.aim += dy * 58
        self.touched = time.monotonic()
        self.animate()
        return True

    def press(self, _g, _n, _x, y):
        found = self.under(y)
        if found is not None and self.rows[found].start is not None:
            self.touched = 0.
            self.aim = 0.
            self.jump(self.rows[found].start)

    def follow(self):
        now = self.clock()
        at = row_at(self.rows, now)
        if at != self.now:
            near = self.now is not None and at is not None and abs(at - self.now) < 5
            self.was, self.now = self.now if near else None, at
            self.changed = time.monotonic()
            self.edge = None
        for i in (at, None if at is None else at + 1, 0 if at is None else at + 2):
            if self.rows and self.rows[0].start is not None:
                self.sprite(i)
        return now

    def animate(self):
        self.stale = True
        if not self.ticking and self.get_mapped():
            self.last = 0.
            self.ticking = self.add_tick_callback(self.tick)

    def tick(self, _w, clock):
        now = time.monotonic()
        fast = now - self.changed < 1 or abs(self.aim - self.scroll) > .5 or now - self.appeared < 1
        gap = now - self.last if self.last else .016
        if not fast and gap < 1 / 42:
            return True
        self.last = now
        dt = min(.06, gap)
        if self.scroll and now - self.touched > HOLD and self.rows and self.rows[0].start is not None:
            self.aim = 0.
        self.scroll = self.aim if self.reduced else self.scroll + (self.aim - self.scroll) * (1 - math.exp(-dt * 12))
        if abs(self.aim - self.scroll) < .4:
            self.scroll = self.aim
        quiet = now - self.heard > .2 or self.reduced
        for i in range(64):
            want = 0. if quiet else self.target[i]
            self.bands[i] += (want - self.bands[i]) * (1 - math.exp(-dt * (38 if want > self.bands[i] else 9)))
        loud = max(self.bands) > .01
        if not loud:
            self.bands = [0.] * 64
        at = row_at(self.rows, self.clock())
        drawn = at, None if at is None else round(reach(self.rows[at], self.clock(), self.reduced) * 6)
        if fast or loud or self.sparks or self.scroll or self.stale or drawn != self.drawn:
            self.stale, self.drawn = False, drawn
            self.queue_draw()
        if not (fast or loud or self.sparks or self.playing or self.scroll):
            self.ticking = None
            return False
        return True

    def draw(self, _a, cr, w, h):
        cr.set_source_rgba(*chars.tone('#141b2a'), .9)
        cr.paint()
        self.floor(cr, w, h)
        self.shown = []
        if not self.rows:
            return
        now, clock = self.follow(), time.monotonic()
        since = clock - self.changed
        come = 1. if self.reduced else clamp(since / ENTER)
        go = 1. if self.reduced else clamp(since / LEAVE)
        slide = ease(come)
        rest = (self.now if self.now is not None else 0) if self.rows[0].start is not None else 0
        anchor = h * .42 if self.rows[0].start is not None else 40

        def share(i):
            return slide if i == self.now else 1 - slide if i == self.was else 0.

        def high(i):
            s = share(i)
            return self.height(i, False) * (1 - s) + (self.height(i, True) * s if s else 0)
        first = rest if self.was is None else min(rest, self.was)
        tops, y = {}, 0.
        for i in range(first, len(self.rows)):
            tops[i] = y
            y += high(i)
            if y > 2 * h + abs(self.scroll):
                break
        middle = tops.get(rest, 0) + high(rest) / 2
        if self.was in tops:
            middle = middle * slide + (tops[self.was] + high(self.was) / 2) * (1 - slide)
        whole = y
        shift = anchor - middle - self.scroll
        y = 0.
        for i in range(first - 1, -1, -1):
            y -= high(i)
            tops[i] = y
            if y + shift < -60:
                break
        low, top = min(tops.values()), max(tops)
        if low + shift > anchor and 0 in tops and self.aim < 0:
            self.aim = max(self.aim, anchor - middle - low - anchor)
        if top == len(self.rows) - 1 and whole + shift < anchor and self.aim > 0:
            self.aim = min(self.aim, max(0, whole - middle))
        fresh = 1. if self.reduced else ease((clock - self.appeared) / .7)
        over = self.under(self.hover) if self.hover is not None else None
        for i in sorted(tops):
            y, tall = tops[i] + shift, high(i)
            if y > h or y + tall < 0:
                continue
            self.shown.append((i, y, y + tall))
        if self.hover is not None:
            over = self.under(self.hover)
        for i, y, bottom in self.shown:
            s = share(i)
            ready = self.sprites.get(i)
            if s < 1 or not ready:
                self.line(cr, i, y, bottom, w, h, anchor, (1 - min(1, s * 2.2) if ready else 1) * fresh, over == i)
            if ready and i == self.now:
                self.enter(cr, ready, i, self.margin(), y, come, now, fresh)
            elif ready and i == self.was and go < 1:
                self.leave(cr, ready, self.margin(), y, go)
        self.sprinkle(cr, clock)

    def line(self, cr, i, y, bottom, w, h, anchor, alpha, over):
        layout, r = self.small(i), self.rows[i]
        size = self.sizes()[1]
        middle = (y + bottom) / 2
        near = clamp(1 - abs(middle - anchor) / (h * .66)) if r.start is not None else 1
        past = self.now is not None and i < self.now
        edge = clamp((y + 6) / 34) * clamp((h - bottom + 10) / 44)
        alpha *= edge * (.95 if over else (.16 + .62 * near) * (.62 if past else 1))
        if alpha <= .01:
            return
        wide, high = layout.get_pixel_size()
        top = middle - high / 2
        cr.set_source_rgba(*chars.tone(self.accent if over and r.start is not None else INK), alpha)
        cr.move_to(self.margin(), top)
        PangoCairo.show_layout(cr, layout)
        if over and r.start is not None:
            cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
            cr.set_font_size(max(11, size * .72))
            word = stamp(r.start / 1000)
            cr.move_to(w - self.margin() - cr.text_extents(word).x_advance, middle + size * .26)
            cr.show_text(word)
            cr.move_to(6, middle + size * .26)
            cr.show_text('>')

    def enter(self, cr, sprite, i, x, y, part, now, fresh):
        at = reach(self.rows[i], now, self.reduced)
        if part < 1 and len(sprite.scraps) > 1:
            for n, (cold, _hot) in enumerate(sprite.scraps):
                t = ease((part - n * .09) / .64)
                away = 1 - t
                cr.set_source_surface(cold, x + (-1) ** n * (10 + 11 * n) * away, y + (30 - 13 * n) * away)
                cr.paint_with_alpha(t * fresh)
        else:
            cr.set_source_surface(sprite.cold, x, y)
            cr.paint_with_alpha((1 if part == 1 else ease(part)) * fresh)
        edges = sprite.fill(cr, x, y, at, clamp(part * 1.6) * fresh)
        if edges and self.playing and not self.reduced and ASCII:
            ex, top, high = edges[0]
            moved = abs(ex - self.edge[0]) if self.edge and self.edge[1] == top else 0
            self.edge = ex, top
            self.spent += min(moved, 30)
            while self.spent > 9 and len(self.sparks) < 40:
                self.spent -= 9
                self.sparks.append((ex, top + random.random() * high * .8, random.uniform(-26, 34), random.uniform(-62, -18),
                                    time.monotonic(), random.choice(chars.RAMP[2:])))

    def leave(self, cr, sprite, x, y, part):
        many = len(sprite.scraps)
        if not many:
            return
        for n, (_cold, hot) in enumerate(sprite.scraps):
            t = clamp((part - n * .05) / .75) if many > 1 else part
            cr.set_source_surface(hot, x + (-1) ** n * 9 * n * t * t, y - (10 + 13 * n) * t * t)
            cr.paint_with_alpha((1 - t) ** 1.5)

    def sprinkle(self, cr, now):
        self.sparks = [s for s in self.sparks if now - s[4] < .9]
        if not self.sparks:
            return
        cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(clamp(self.sizes()[0] / 5, 7, 14))
        colour = chars.mix(chars.tone(self.accent), chars.lifted(), .4)
        for x, y, dx, dy, born, ch in self.sparks:
            t = now - born
            cr.set_source_rgba(*colour, 1 - t / .9)
            cr.move_to(x + dx * t, y + dy * t + 46 * t * t)
            cr.show_text(ch)

    def floor(self, cr, w, h):
        if max(self.bands) <= .01:
            return
        cw, ch, tall = 8, 9, clamp(h * .26, 40, 190)
        cols = int(w // cw)
        cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(9.5)
        ramp = chars.RAMP if ASCII else '|' * len(chars.RAMP)
        signs = [cr.get_scaled_font().text_to_glyphs(0, 0, c, False)[0].index for c in ramp]
        levels = {}
        for c in range(cols):
            spot = abs(2 * c / max(1, cols - 1) - 1) * 62
            n = int(spot)
            level = (self.bands[n] + (self.bands[n+1] - self.bands[n]) * (spot - n)) * tall / ch
            for r in range(math.ceil(level)):
                part = clamp(level - r)
                levels.setdefault(r, []).append(cairo.Glyph(signs[int(part * (len(signs) - 1))], c * cw, h - r * ch - 2))
        colour = chars.tone(self.accent)
        for r, glyphs in levels.items():
            cr.set_source_rgba(*colour, .34 * (1 - r * ch / (tall * 1.15)))
            cr.show_glyphs(glyphs)


class Cover(Gtk.DrawingArea):
    def __init__(self):
        super().__init__()
        self.source = None
        self.set_draw_func(self.draw)

    def put(self, surface):
        self.source = surface
        self.queue_draw()

    def draw(self, _a, cr, w, h):
        if self.source:
            wide, high = self.source.get_width(), self.source.get_height()
            fit = min(w / wide, h / high)
            cr.translate((w - wide * fit) / 2, (h - high * fit) / 2)
            cr.scale(fit, fit)
            cr.set_source_surface(self.source, 0, 0)
            cr.paint()


class Track(Gtk.DrawingArea):
    def __init__(self, jump):
        super().__init__(content_height=20, hexpand=True)
        self.jump, self.part, self.held, self.accent = jump, 0., None, ACCENT
        self.set_draw_func(self.draw)
        self.set_cursor_from_name('pointer')
        drag = Gtk.GestureDrag()
        drag.connect('drag-begin', lambda _g, x, _y: self.hold(x))
        drag.connect('drag-update', lambda g, dx, _dy: self.hold(g.get_start_point()[1] + dx))
        drag.connect('drag-end', self.drop)
        self.add_controller(drag)

    def hold(self, x):
        self.held = clamp(x / max(1, self.get_width()))
        self.queue_draw()

    def drop(self, *_):
        if self.held is not None:
            part, self.part, self.held = self.held, self.held, None
            self.jump(part)
            self.queue_draw()

    def put(self, part):
        if abs(part - self.part) * max(1, self.get_width()) >= .5:
            self.part = part
            self.queue_draw()

    def draw(self, _a, cr, w, h):
        part = self.part if self.held is None else self.held
        accent, rest = chars.tone(self.accent), chars.tone('#5f8296')
        if not ASCII:
            cr.set_line_width(4)
            cr.set_line_cap(cairo.LINE_CAP_ROUND)
            for colour, end in ((rest, w - 4), (accent, 4 + (w - 8) * part)):
                cr.set_source_rgb(*colour)
                cr.move_to(4, h / 2)
                cr.line_to(end, h / 2)
                cr.stroke()
            return
        cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(12)
        step = cr.text_extents('=').x_advance
        cols = max(3, int(w // step))
        at = round(part * (cols - 1))
        for c in range(cols):
            cr.set_source_rgba(*(chars.mix(accent, chars.lifted(), .4) if c == at else accent if c < at else rest), 1 if c <= at else .7)
            cr.move_to(c * w / cols, h / 2 + 4)
            cr.show_text('@' if c == at else '=' if c < at else '-')


class Song:
    def __init__(self):
        wide, high = dl.WIDGET_SIZES['lyrics']
        room = dl.viewport(dl.state() or {})
        size = min(wide, int(room[0]) - 40), min(high, int(room[1]) - 90)
        self.card = Card('lyrics', 'AWM   /   LYRICS', 'Sing along', size, resizable=True)
        self.card.win.set_size_request(640, 440)
        style = Gtk.CssProvider()
        tint.css(style, CSS)
        Gtk.StyleContext.add_provider_for_display(self.card.win.get_display(), style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 21)
        self.choice = self.prefs = self.art = self.meta = self.lyrics = None
        self.length, self.busy, self.status = 0., False, ''
        self.lib = chars.painter() if ASCII else None
        self.stage = Stage(lambda: self.tracker.lyric_time(), self.jump)
        self.tracker = Tracker(self.show)

        body = row(20)
        body.set_vexpand(True)
        body.append(self.side())
        self.message = label('', 'say', .5, wrap=True)
        self.message.set_justify(Gtk.Justification.CENTER)
        self.message.set_max_width_chars(34)
        self.online = Gtk.Button(label='Find lyrics online', css_classes=['primary'], halign=Gtk.Align.CENTER,
                                 tooltip_text='Sends artist, title, album and duration to LRCLIB')
        self.online.connect('clicked', lambda *_: task(lambda: dl.set_pref('pulse_lyrics', 'online'), lambda _: self.configure()))
        note = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, valign=Gtk.Align.CENTER)
        note.append(self.message)
        note.append(self.online)
        self.pages = Gtk.Stack(hexpand=True, vexpand=True)
        self.pages.add_named(self.stage, 'stage')
        self.pages.add_named(note, 'note')
        body.append(self.pages)
        self.card.body.append(body)

        self.levels = PCM(self.stage.listen, getattr(self.lib, 'strip_spectrum', None))
        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect('key-pressed', self.key)
        self.card.win.add_controller(keys)
        self.watch = Gio.File.new_for_path(str(dl.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.watch.connect('changed', lambda *_: self.configure())
        self.stage.connect('resize', lambda *_: GLib.idle_add(self.fit))
        self.stage.connect('map', lambda *_: self.stage.animate())
        self.configure()

    def side(self):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7, valign=Gtk.Align.CENTER, hexpand=False)
        self.cover = bar_skin.Picture(self.lib, '#141b2a') if self.lib else Cover()
        for way in ('hexpand', 'vexpand'):
            self.cover.set_property(way, False)
        self.title, self.artist = clipped('', 'song'), clipped('', 'who')
        self.track = Track(lambda part: self.jump(part * self.length * 1000, False))
        times = row()
        times.set_direction(Gtk.TextDirection.LTR)
        self.gone, self.left = label('', 'when'), label('', 'when', 1)
        self.gone.set_hexpand(True)
        for w in (self.gone, self.left):
            w.set_direction(Gtk.TextDirection.LTR)
            times.append(w)
        controls = row(6)
        controls.set_homogeneous(True)
        controls.set_direction(Gtk.TextDirection.LTR)
        self.keys = {}
        for name, sign, tip in (('previous', '|<', 'Previous'), ('play-pause', '|>', 'Play'), ('next', '>|', 'Next')):
            b = self.keys[name] = Gtk.Button(label=lang.own(sign), tooltip_text=tip, css_classes=['key'], focusable=False)
            b.connect('clicked', lambda _b, n=name: self.control(n))
            b.get_child().set_direction(Gtk.TextDirection.LTR)
            controls.append(b)
        self.keys['play-pause'].add_css_class('primary')
        timing = row(6)
        timing.set_direction(Gtk.TextDirection.LTR)
        self.offset = label('', 'when', .5)
        self.offset.set_hexpand(True)
        self.less = Gtk.Button(label=lang.own('−'), tooltip_text='Show lyrics 100 ms later', focusable=False)
        self.more = Gtk.Button(label=lang.own('+'), tooltip_text='Show lyrics 100 ms earlier', focusable=False)
        self.less.connect('clicked', lambda *_: self.adjust(-100))
        self.more.connect('clicked', lambda *_: self.adjust(100))
        for w in (self.less, self.offset, self.more):
            timing.append(w)
        for w in (self.cover, self.title, self.artist, self.track, times, controls, timing):
            box.append(w)
        self.fit()
        self.dress(None)
        return box

    def fit(self):
        wide, high = self.card.win.get_width(), self.card.win.get_height()
        size = round(clamp(min(wide * .27, high - 330), 150, 460)) if wide > 1 else 252
        if self.cover.get_size_request()[0] != size:
            self.cover.set_size_request(size, size)
        return False

    def dress(self, got):
        picture, accent = got or (record(), ACCENT)
        self.cover.put(picture)
        self.stage.dye(accent)
        self.track.accent = accent
        self.track.queue_draw()
        skin = getattr(self.card.win.get_child(), 'skin', None)
        if skin and skin.accent != accent:
            skin.accent = accent
            skin.colours(accent, *skin.chosen[1:])
            skin.touch()

    def paint(self, url):
        self.art = url
        online = self.prefs['pulse_lyrics'] == 'online'

        def read():
            try:
                return read_cover(url, online) if url else None
            except (GLib.Error, cairo.Error, TypeError, AttributeError):
                return None

        def ready(got):
            if self.art == url:
                self.dress(got)
        task(read, ready)

    def configure(self):
        p = dl.pulse_prefs()
        if p == self.prefs:
            return
        old, self.prefs = self.prefs, p
        self.stage.reduced = p['pulse_reduce']
        offset = p['pulse_offset']
        self.offset.set_text(lang.own(f'{offset:+d} ms' if offset else '0 ms'))
        self.less.set_sensitive(offset > -dl.PULSE_LIMIT)
        self.more.set_sensitive(offset < dl.PULSE_LIMIT)
        self.tracker.configure(lyrics=p['pulse_lyrics'], offset=offset)
        if old and old['pulse_lyrics'] != p['pulse_lyrics'] and self.art:
            self.paint(self.art)
        self.listen()
        self.stage.animate()

    def listen(self):
        self.levels.set_listening(bool(self.lib) and self.status == 'Playing' and self.prefs['pulse_spectrum']
                                  and not self.prefs['pulse_reduce'])

    def adjust(self, step):
        value = max(-dl.PULSE_LIMIT, min(dl.PULSE_LIMIT, self.prefs['pulse_offset'] + step))
        task(lambda: dl.set_pref('pulse_offset', value), lambda _: self.configure())

    def jump(self, ms, lyric=True):
        self.tracker.seek(max(0, ms - (self.prefs['pulse_offset'] if lyric else 0)) / 1000)
        self.stage.animate()

    def control(self, action):
        if self.busy or not self.choice:
            return
        self.busy = True

        def done(_ok):
            self.busy = False
            self.tracker.refresh()
        task(lambda: playback(self.choice, action), done)

    def key(self, _c, key, _code, state):
        if state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SUPER_MASK):
            return False
        if key == Gdk.KEY_Escape:
            self.card.win.close()
        elif key == Gdk.KEY_space:
            self.control('play-pause')
        elif key in (Gdk.KEY_Left, Gdk.KEY_Right):
            now = self.tracker.lyric_time()
            if now is not None:
                self.jump(now + (5000 if key == Gdk.KEY_Right else -5000))
        elif key in (Gdk.KEY_Up, Gdk.KEY_Down) and self.stage.now is not None:
            at = self.stage.now + (1 if key == Gdk.KEY_Down else -1)
            if 0 <= at < len(self.stage.rows):
                self.jump(self.stage.rows[at].start)
        else:
            return False
        return True

    def show(self, data):
        self.choice, self.length = data['player'], data['length'] or 0.
        status = data['status'] if self.choice else ''
        meta = self.choice, data['title'], data['artist'], status
        if meta != self.meta:
            self.meta = meta
            self.title.set_text(lang.own(data['title']) or ('No track information' if self.choice else 'Waiting for music'))
            self.artist.set_text(lang.own(data['artist']))
            for text in (self.title, self.artist):
                text.set_tooltip_text(lang.own(text.get_text()) if len(text.get_text()) > 24 else None)
            playing = status == 'Playing'
            self.keys['play-pause'].get_child().set_text(lang.own('||' if playing else '|>'))
            self.keys['play-pause'].set_tooltip_text('Pause' if playing else 'Play')
            for b in self.keys.values():
                b.set_sensitive(bool(self.choice))
            self.status = status
            self.stage.playing = playing
            self.listen()
            self.stage.animate()
        art = self.tracker.cover()
        if art != self.art:
            self.paint(art)
        where = data['position'] or 0.
        self.track.put(clamp(where / self.length) if self.length else 0.)
        for text, words in ((self.gone, stamp(where) if self.choice else ''), (self.left, stamp(self.length) if self.length else '')):
            if text.get_text() != words:
                text.set_text(lang.own(words))
        lyrics = self.tracker.lyrics
        if lyrics is not self.lyrics:
            self.lyrics = lyrics
            self.stage.load(rows_of(lyrics))
        if not data['status'] == 'Playing':
            self.stage.animate()
        self.explain()

    def explain(self):
        mode = self.prefs['pulse_lyrics']
        ask = False
        if self.stage.rows:
            page = 'stage'
        else:
            page = 'note'
            if not self.choice or self.status not in ('Playing', 'Paused'):
                words = 'Start music in Spotify or a browser'
            elif self.tracker.searching():
                words = 'Looking for lyrics…'
            else:
                words, ask = 'No lyrics available', mode != 'online'
            if self.message.get_text() != words:
                self.message.set_text(words)
        if self.online.get_visible() != ask:
            self.online.set_visible(ask)
        if self.pages.get_visible_child_name() != page:
            self.pages.set_visible_child_name(page)

    def solid(self):
        for _ in range(20):
            own = dl.widget_running('lyrics')
            if own:
                dl.msg_ok('opacity', '--id', str(own['id']), '1')
                return
            time.sleep(.05)

    def run(self):
        self.tracker.start()
        self.card.win.connect('map', lambda *_: threading.Thread(target=self.solid, daemon=True).start())
        try:
            self.card.present(GLib.MainLoop())
        finally:
            self.watch.cancel()
            self.levels.stop()
            self.stage.close()
            self.tracker.stop()


if __name__ == '__main__':
    Song().run()
