"""The looks of the line being sung on the bar: one strip of letters, moved piece by piece."""
from bisect import bisect_right
from collections import namedtuple
import colorsys
import math
import re

import cairo
import gi
gi.require_version('Pango', '1.0')
gi.require_version('PangoCairo', '1.0')
from gi.repository import Pango, PangoCairo

import chars
from pulse_track import sung
from verses import Row, clamp, ease, words_of

JOINED = re.compile('[\u0590-\u109f\u1780-\u17ff\ufb1d-\ufdff\ufe70-\ufeff]')
BOARD = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789#%&*+='
MARGIN = 6
Piece = namedtuple('Piece', 'left right start blank')
View = namedtuple('View', 'now age left right high bands punch still clock')


def noise(*parts):
    n = 7
    for p in parts:
        n = (n * 1103515245 + int(p) * 12345 + 54321) & 0x7fffffff
    return (n >> 8) % 1009 / 1009


def moment(scene, n, pace):
    """When the letter at n is sung. Without word timing the line runs in quickly."""
    cues = scene['words']
    if not cues:
        return scene['start'] + n * min(pace, 900 / max(1, len(scene['line'])))
    i = max(0, bisect_right(cues, n, key=lambda cue: cue[1]) - 1)
    at, first = cues[i]
    if i + 1 == len(cues) or first >= n:
        return at
    end, last = cues[i+1]
    return at + min(end - at, 900) * (n - first) / max(1, last - first)


class Strip:
    def __init__(self, layout, scene, scale, look, accent, ink, still=False):
        text = self.text = scene['line']
        self.scene, self.scale, self.look = scene, scale, look
        self.long, self.high = layout.get_pixel_size()
        self.base = layout.get_baseline() / Pango.SCALE
        self.layout, self.accent, self.ink = layout, chars.tone(accent), chars.tone(ink)
        self.made = {}
        spots, at = [], 0
        for ch in text:
            box = layout.index_to_pos(at)
            ends = box.x / Pango.SCALE, (box.x + box.width) / Pango.SCALE
            spots.append((min(ends), max(ends)))
            at += len(ch.encode())
        self.rtl = bool(text) and layout.index_to_pos(0).width < 0
        self.joined = bool(JOINED.search(text))
        self.words = words_of(Row(text, scene['start'], scene['end'], scene['words']))
        if look.words or self.joined:
            runs = [(w.first, w.last, w.start if look.words else moment(scene, w.first, look.pace)) for w in self.words]
        else:
            runs = [(n, n + 1, moment(scene, n, look.pace)) for n in range(len(text))]
            if still:
                first = {n: w.first for w in self.words for n in range(w.first, w.last)}
                runs = [(n, m, moment(scene, first.get(n, n), look.pace)) for n, m, _ in runs]
        self.pieces = [Piece(min(a for a, _ in spots[i:j]), max(b for _, b in spots[i:j]), start, not text[i:j].strip())
                       for i, j, start in runs]

    def surface(self, name):
        if name not in self.made:
            self.made[name] = self.halo() if name == 'halo' else self.letters(
                {'cold': self.ink, 'hot': self.accent, 'core': chars.mix(self.accent, chars.lifted(), .5),
                 'red': (1., .23, .42), 'blue': (.2, .85, 1.)}[name])
        return self.made[name]

    def blank(self):
        s = cairo.ImageSurface(cairo.FORMAT_ARGB32, math.ceil((self.long + 2*MARGIN) * self.scale),
                               math.ceil((self.high + 2*MARGIN) * self.scale))
        s.set_device_scale(self.scale, self.scale)
        return s

    def letters(self, colour):
        s = self.blank()
        cr = cairo.Context(s)
        cr.set_source_rgb(*colour)
        cr.move_to(MARGIN, MARGIN)
        PangoCairo.show_layout(cr, self.layout)
        return s

    def halo(self):
        out, lit = self.blank(), self.surface('hot')
        cr = cairo.Context(out)
        for shrink, times in ((2.5, 1), (5, 2)):
            low = cairo.ImageSurface(cairo.FORMAT_ARGB32, math.ceil((self.long + 2*MARGIN) / shrink) + 1,
                                     math.ceil((self.high + 2*MARGIN) / shrink) + 1)
            c = cairo.Context(low)
            c.scale(1 / shrink, 1 / shrink)
            c.set_source_surface(lit, 0, 0)
            c.get_source().set_filter(cairo.FILTER_GOOD)
            c.paint()
            cr.save()
            cr.scale(shrink, shrink)
            cr.set_source_surface(low, 0, 0)
            cr.get_source().set_filter(cairo.FILTER_BILINEAR)
            for _ in range(times):
                cr.paint()
            cr.restore()
        return out

    def edge(self, now):
        """How far the line is sung, in pixels from its left side."""
        if self.scene['words']:
            at = sung(self.scene['words'], now)
            whole = min(int(at), len(self.text))
            if whole == len(self.text):
                return 0 if self.rtl else self.long
            box = self.layout.index_to_pos(len(self.text[:whole].encode()))
            return (box.x + box.width * (at - whole)) / Pango.SCALE
        done = [p for p in self.pieces if p.start <= now]
        if not done:
            return self.long if self.rtl else 0
        return done[-1].left if self.rtl else done[-1].right

    def put(self, cr, x, top, view, moves):
        """Each move is (down, layers), with layers as (surface, strength). Equal neighbours go in one piece."""
        runs = []
        for p, move in zip(self.pieces, moves):
            if move is None or x + p.right < view.left or x + p.left > view.right:
                continue
            last = runs[-1] if runs else None
            if last and last[2] == move and (abs(last[1] - p.left) < .5 or abs(last[0] - p.right) < .5):
                last[0], last[1] = min(last[0], p.left), max(last[1], p.right)
            else:
                runs.append([p.left, p.right, move])
        for left, right, (down, layers) in runs:
            down = round(down * self.scale) / self.scale
            for name, strength in layers:
                if strength <= .01:
                    continue
                spill = MARGIN if name == 'halo' else 0
                a = left - spill if left < 1 or spill == 0 else left
                b = right + spill if right > self.long - 1 or spill == 0 else right
                cr.save()
                cr.rectangle(x + a, top + down - MARGIN, b - a, self.high + 2*MARGIN)
                cr.clip()
                cr.set_source_surface(self.surface(name), x - MARGIN, top + down - MARGIN)
                cr.paint_with_alpha(min(1., strength))
                cr.restore()


def lit(part, cold=.55):
    return (('hot', 1.),) if part >= 1 else (('cold', cold), ('hot', round(part, 1))) if part > 0 else (('cold', cold),)


def sign(cr, ch, x, y, colour, strength, size=13):
    cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(size)
    cr.set_source_rgba(*colour, strength)
    cr.move_to(x, y)
    cr.show_text(ch)


class Look:
    """pace: ms per letter without word timing. lift: where the line sits. enter: seconds the arrival takes."""
    pace, lift, enter, following, words, live, listens = 14, -6, .18, True, False, False, False

    def paint(self, cr, s, x, top, v):
        s.put(cr, x, top, v, [self.move(p, n, s, x, v) for n, p in enumerate(s.pieces)])

    def move(self, p, n, s, x, v):
        return 0, lit((v.now - p.start) / 110)


class Wave(Look):
    lift = -5

    def move(self, p, n, s, x, v):
        part = (v.now - p.start) / 420
        return (-3.5 * math.sin(math.pi * part) if 0 < part < 1 and not v.still else 0), lit(part * 4)


class Typed(Look):
    pace, live = 30, True

    def paint(self, cr, s, x, top, v):
        shown = [p for p in s.pieces if p.start <= v.now]
        s.put(cr, x, top, v, [(0, (('hot', 1.),)) if p.start <= v.now else None for p in s.pieces])
        at = (s.long if s.rtl else 0) if not shown else shown[-1].left if s.rtl else shown[-1].right
        idle = v.now - shown[-1].start if shown else 0
        if v.still or idle < 450 or int(v.clock / .5) % 2:
            cr.set_source_rgba(*s.accent, .85)
            cr.rectangle(x + at - 8 if s.rtl else x + at + 1, top + 2, 7, s.high - 4)
            cr.fill()


class Neon(Look):
    enter = .5

    def paint(self, cr, s, x, top, v):
        on = 1. if v.still or v.age > .46 else (.25, 1., .15, .6, .2, 1.)[int(clamp(v.age / .46, 0, .99) * 6)]
        glow, moves = [], []
        for p in s.pieces:
            part = round(clamp((v.now - p.start) / 130), 1)
            glow.append((0, (('halo', part * on * (.8 + .2 * v.punch)),)))
            moves.append((0, (('cold', .32 * (1 - part)), ('core', part * (.4 + .6 * on)))))
        s.put(cr, x, top, v, glow)
        s.put(cr, x, top, v, moves)


class Rain(Look):
    enter = .7

    def paint(self, cr, s, x, top, v):
        moves = []
        for n, p in enumerate(s.pieces):
            land = .12 + .5 * noise(n, len(s.text))
            part = 1. if v.still else v.age / land
            moves.append(super().move(p, n, s, x, v) if part >= 1 else None)
            if part >= 1 or p.blank or x + p.right < v.left or x + p.left > v.right:
                continue
            for back, strength in ((0, .95), (9, .4), (18, .18)):
                y = top + s.base - 24 * (1 - part) - back
                ch = BOARD[int(noise(n, back, v.clock * 18) * len(BOARD))]
                sign(cr, ch, x + p.left, y, s.accent, strength)
        s.put(cr, x, top, v, moves)


class Board(Look):
    enter = .8

    def paint(self, cr, s, x, top, v):
        moves, middle = [], top + s.high / 2
        cr.set_source_rgba(*s.ink, .15)
        for p in s.pieces:
            if not p.blank and x + p.right >= v.left and x + p.left <= v.right:
                for y, high in ((top + 1, s.high/2 - 1.5), (middle + .5, s.high/2 - 1.5)):
                    cr.rectangle(x + p.left + .5, y, p.right - p.left - 1, high)
        cr.fill()
        for n, p in enumerate(s.pieces):
            seen = (x + p.left - v.left) / max(1, v.right - v.left)
            ready = v.still or v.age >= .1 + .5 * clamp(seen) + .12 * noise(n)
            moves.append(super().move(p, n, s, x, v) if ready else None)
            if not ready and not p.blank and v.left <= x + p.right and x + p.left <= v.right:
                sign(cr, BOARD[int(noise(n, v.clock * 20) * len(BOARD))], x + p.left, top + s.base, s.ink, .6)
        s.put(cr, x, top, v, moves)


class Ball(Look):
    lift, following, words, live = 5, False, True, True

    def move(self, p, n, s, x, v):
        since = v.now - p.start
        return (1.5 * (1 - since / 140) if 0 <= since < 140 and not v.still else 0), lit(since / 70)

    def paint(self, cr, s, x, top, v):
        super().paint(cr, s, x, top, v)
        if not s.pieces:
            return
        at = max(0, bisect_right(s.pieces, v.now, key=lambda p: p.start) - 1)
        here = s.pieces[at]
        spot, up = (here.left + here.right) / 2, 0.
        if at + 1 < len(s.pieces) and not v.still:
            following = s.pieces[at+1]
            leap = min(650, max(1, following.start - here.start))
            part = clamp((v.now - following.start + leap) / leap)
            spot += ((following.left + following.right) / 2 - spot) * part
            up = 4 * part * (1 - part)
        cr.set_source_rgb(*s.accent)
        cr.arc(x + spot, top - .5 - 8 * up, 2.6, 0, math.tau)
        cr.fill()


class Beat(Look):
    lift, listens = -4, True

    def move(self, p, n, s, x, v):
        seen = clamp((x + (p.left + p.right) / 2 - v.left) / max(1, v.right - v.left))
        spot = abs(2 * seen - 1) * (len(v.bands) - 1)
        low = int(spot)
        level = v.bands[low] + (v.bands[min(low + 1, len(v.bands) - 1)] - v.bands[low]) * (spot - low)
        return -5.5 * clamp(level) ** 1.4, lit((v.now - p.start) / 110)


class Glitch(Look):
    enter = .4

    def paint(self, cr, s, x, top, v):
        since = [v.now - w.start for w in s.words if w.start <= v.now] if s.scene['words'] else []
        force = max(1 - v.age / .38, .7 if since and since[-1] < 110 else 0, v.punch if v.punch > .5 else 0)
        if v.still or force <= 0:
            return super().paint(cr, s, x, top, v)
        step, y = int(v.clock * 22), top - 1
        for n, high in enumerate((4, 3, 5, 3, s.high)):
            dx = round((noise(step, n) - .5) * 12 * force)
            cr.save()
            cr.rectangle(v.left, y, v.right - v.left, high)
            cr.clip()
            for name, away in (('red', -2), ('blue', 2)):
                cr.set_source_surface(s.surface(name), x + dx + away - MARGIN, top - MARGIN)
                cr.paint_with_alpha(.6 * force)
            super().paint(cr, s, x + dx, top, v)
            cr.restore()
            y += high


class Single(Look):
    """One word at a time over the whole height, with its neighbours beside it."""
    lift, following, words, live = 0, False, True, True

    def paint(self, cr, s, x, top, v):
        pass

    def word(self, cr, bar, s, mid, y, opacity, v):
        at = max(0, bisect_right(s.words, v.now, key=lambda w: w.start) - 1)
        here, room = s.words[at], v.right - v.left
        text = s.text[here.first:here.last]
        long = bar.layout(text, 20, None).get_pixel_size()[0]
        size = min(20, 20 * room / max(1, long))
        long = min(long, room)
        part = 1. if v.still else ease((v.now - here.start) / 150)
        grown = .72 + .28 * part
        cr.save()
        cr.translate(mid, y)
        cr.scale(grown, grown)
        bar.write(cr, text, bar.bar.accent, size, 0, long + 8, 0, opacity * (.35 + .65 * part))
        cr.restore()
        side = -1 if s.rtl else 1
        for step in (-1, 1):
            if not 0 <= at + step < len(s.words):
                continue
            w = s.words[at + step]
            near = s.text[w.first:w.last]
            wide = bar.layout(near, 11, None).get_pixel_size()[0]
            spot = long / 2 + 12 + wide / 2
            if spot + wide / 2 <= room / 2:
                bar.write(cr, near, bar.bar.colors['text'], 11, mid + side * step * spot, wide + 4, y + 2,
                          opacity * (.3 if step < 0 else .5))


class Decode(Look):
    """Letters are noise until their turn comes."""
    pace, live = 30, True

    def paint(self, cr, s, x, top, v):
        moves, turn = [], int(v.clock * 14)
        for n, p in enumerate(s.pieces):
            early = p.start - v.now
            moves.append((0, lit(1 - early / 90)) if early < 90 or v.still else None)
            if moves[-1] or p.blank or x + p.right < v.left or x + p.left > v.right:
                continue
            for k in range(max(1, round((p.right - p.left) / 8))):
                ch = BOARD[int(noise(n, k, turn // (2 if early > 700 else 1)) * len(BOARD))]
                sign(cr, ch, x + p.left + 8*k, top + s.base, s.ink if early > 260 else s.accent, .34 if early > 260 else .8)
        s.put(cr, x, top, v, moves)


class Fire(Look):
    lift, following, live, listens = 6, False, True, True

    def paint(self, cr, s, x, top, v):
        moves = []
        for n, p in enumerate(s.pieces):
            since = v.now - p.start
            fresh = clamp(1 - since / 900) if since >= 0 else 0.
            moves.append((0, (('hot', 1.), ('core', round(fresh, 1))) if since >= 0 else (('cold', .5),)))
            if since < 0 or p.blank or v.still or x + p.right < v.left or x + p.left > v.right:
                continue
            heat = max(.42 + .5 * v.punch, fresh)
            for k in range(2 * max(1, round((p.right - p.left) / 8))):
                up = (v.clock * (1.3 + noise(n, k)) + noise(k, n, 3)) % 1
                if noise(n, k, int(v.clock * (1.3 + noise(n, k)) + noise(k, n, 3))) > heat:
                    continue
                spot = x + p.left + 4*k + 2 * math.sin(v.clock * 7 + n + k)
                sign(cr, '&*^\'.'[int(up * 5)], spot, top + 7 - 11 * up, s.accent, heat * (1 - up), 9)
        s.put(cr, x, top, v, moves)


class Spot(Look):
    """A beam from above follows the voice, the rest of the line waits in the dark."""
    lift, following, live, pace = 2, False, True, 45

    def paint(self, cr, s, x, top, v):
        spot, reach = x + s.edge(v.now), 46
        cr.move_to(spot - 5, 0)
        cr.line_to(spot + 5, 0)
        cr.line_to(spot + reach * .8, v.high)
        cr.line_to(spot - reach * .8, v.high)
        cr.close_path()
        cr.set_source_rgba(*s.accent, .15)
        cr.fill()
        s.put(cr, x, top, v, [(0, (('hot', .55),) if p.start <= v.now else (('cold', .26),)) for p in s.pieces])
        pool = cairo.LinearGradient(spot - reach, 0, spot + reach, 0)
        for at, strength in ((0, 0), (.3, 1), (.7, 1), (1, 0)):
            pool.add_color_stop_rgba(at, 0, 0, 0, strength)
        cr.set_source_surface(s.surface('core'), x - MARGIN, top - MARGIN)
        cr.mask(pool)


class Rainbow(Look):
    live, lift = True, -5

    def paint(self, cr, s, x, top, v):
        sung = [p.start <= v.now for p in s.pieces]
        s.put(cr, x, top, v, [None if on else (0, (('cold', .5),)) for on in sung])
        level, turn = .70 if sum(chars.lifted()) else .36, 0 if v.still else v.clock * .22
        for n, (p, on) in enumerate(zip(s.pieces, sung)):
            if not on or p.blank or x + p.right < v.left or x + p.left > v.right:
                continue
            part = clamp((v.now - p.start) / 260)
            down = 0 if v.still else round(-3 * math.sin(math.pi * part) * s.scale) / s.scale
            cr.save()
            cr.rectangle(x + p.left, top + down - MARGIN, p.right - p.left, s.high + 2*MARGIN)
            cr.clip()
            colours = cairo.LinearGradient(x + p.left, 0, x + p.right, 0)
            for at in (0, .5, 1) if p.right - p.left > 20 else (0, 1):
                hue = (p.left + (p.right - p.left) * at) / 260 - turn
                colours.add_color_stop_rgb(at, *colorsys.hls_to_rgb(hue % 1, level, .95))
            cr.set_source(colours)
            cr.mask_surface(s.surface('hot'), x - MARGIN, top + down - MARGIN)
            cr.restore()


class Munch(Look):
    """Something hungry runs along the line and leaves crumbs."""
    lift, following, live, pace = 0, False, True, 45

    def paint(self, cr, s, x, top, v):
        spot, way, r = x + s.edge(v.now), -1 if s.rtl else 1, 8
        done = v.now >= s.pieces[-1].start + 500 if s.pieces else True
        for ahead, move in ((True, (0, (('cold', .9),))), (False, (0, (('hot', .30),)))):
            side = ahead == (way > 0)
            a, b = (spot + (6 if ahead else -4), v.right) if side else (v.left, spot - (6 if ahead else -4))
            if b > a:
                cr.save()
                cr.rectangle(a, 0, b - a, v.high)
                cr.clip()
                s.put(cr, x, top, v, [move] * len(s.pieces))
                cr.restore()
        open_ = .5 if v.still else .08 + .62 * abs(math.sin(v.clock * (4 if done else 11)))
        y, face = top + s.high / 2, math.pi if way < 0 else 0
        cr.set_source_rgb(*s.accent)
        cr.move_to(spot - 2 * way, y)
        cr.arc(spot, y, r, face + open_, face + math.tau - open_)
        cr.close_path()
        cr.fill()
        cr.set_operator(cairo.OPERATOR_CLEAR)
        cr.arc(spot + 1.5 * way, y - 4.3, 1.3, 0, math.tau)
        cr.fill()
        cr.set_operator(cairo.OPERATOR_OVER)


LOOKS = dict(word=Single(), type=Typed(), wave=Wave(), neon=Neon(), rain=Rain(), flap=Board(),
             ball=Ball(), beat=Beat(), glitch=Glitch(), decode=Decode(), fire=Fire(), spot=Spot(),
             rainbow=Rainbow(), munch=Munch())
