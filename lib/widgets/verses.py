from bisect import bisect_right
from collections import namedtuple
import math
import random
import re

import cairo
import gi
gi.require_version('Pango', '1.0')
gi.require_version('PangoCairo', '1.0')
from gi.repository import Pango, PangoCairo  # noqa: E402

import chars  # noqa: E402
from pulse_track import LEAD, SHORT_GAP, sung  # noqa: E402

DOTS = '● ● ●'
INTRO, SCRAPS = 3500, 5
Row = namedtuple('Row', 'line start end words')
Lane = namedtuple('Lane', 'first last left right top bottom rtl')
Word = namedtuple('Word', 'first last start')


def grain(size):
    ch = max(4, size / 13)
    return ch * .62, ch


def clamp(v, low=0., high=1.):
    return max(low, min(high, v))


def ease(v):
    return 1 - (1 - clamp(v)) ** 3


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


def words_of(r):
    text = r.line or DOTS
    found = [m.span() for m in re.finditer(r'\S+', text)]
    if len(found) == 1 and len(text) > 6 and ord(text[0]) > 0x2e7f:
        found = [(n, min(n + 4, len(text))) for n in range(0, len(text), 4)]
    if r.words:
        def when(n):
            i = max(0, bisect_right(r.words, n, key=lambda cue: cue[1]) - 1)
            at, first = r.words[i]
            if i + 1 == len(r.words) or first >= n:
                return at
            end, last = r.words[i+1]
            return at + (min(end - at, 900)) * (n - first) / max(1, last - first)
    else:
        room = (r.end or r.start + 4000) - r.start
        room = room if not r.line else min(room * .85, 95 * len(text))

        def when(n):
            return r.start + room * n / max(1, len(text))
    return [Word(a, b, when(a)) for a, b in found]


class Lines:
    pad = drop = 0

    def __init__(self, layout, text, inset=0):
        self.lanes, self.at = self.measure(layout, text)
        if inset:
            self.lanes = [n._replace(left=n.left + inset, right=n.right + inset, top=n.top + inset, bottom=n.bottom + inset)
                          for n in self.lanes]
            self.at = [[x + inset for x in places] for places in self.at]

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

    def spans(self, first, last):
        for lane, places in zip(self.lanes, self.at):
            a, b = max(first, lane.first), min(last, lane.last)
            if a < b:
                ends = places[a - lane.first], places[b - lane.first]
                yield lane, min(ends), max(ends)


class Sprite(Lines):
    centre, inset, face = False, 0, 'DejaVu Sans Bold'

    def __init__(self, text, size, wide, scale, look, ascii=True, scraps=True):
        self.cw, self.ch = grain(size) if ascii else (1, 1)
        self.scale, self.size = scale, size
        back = chars.DEPTH if ascii else 0
        room = wide - back * self.cw - 2 - 2 * self.inset
        layout = balanced(composed(blank_context(), text, size, room, self.face, size * .12), room)
        if self.centre:
            layout.set_alignment(Pango.Alignment.CENTER)
        super().__init__(layout, text, self.inset)
        high = layout.get_pixel_size()[1] + 2 * self.inset
        self.body = layout.get_width() / Pango.SCALE + 2 * self.inset
        self.wide = min(wide, math.ceil(self.body + back * self.cw + 2))
        room = self.body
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

    def cells(self, layout, wide, high):
        cols, rows = math.ceil(wide / self.cw) + 1, math.ceil(high / self.ch) + 1
        img = cairo.ImageSurface(cairo.FORMAT_A8, cols, rows)
        cr = cairo.Context(img)
        cr.scale(1 / self.cw, 1 / self.ch)
        cr.translate(self.inset, self.inset)
        PangoCairo.layout_path(cr, layout)
        self.trace(cr)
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

    def trace(self, cr):
        cr.fill()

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
