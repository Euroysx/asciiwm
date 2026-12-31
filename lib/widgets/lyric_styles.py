import colorsys
import math
import random
import textwrap

import cairo
import gi
gi.require_version('PangoCairo', '1.0')
from gi.repository import Pango, PangoCairo  # noqa: E402

import chars  # noqa: E402
from verses import DOTS, Lines, Sprite, blank_context, clamp, composed, ease, grain, reach, words_of  # noqa: E402

GROUND, INK, DIM = '#141b2a', '#edf2ff', '#93a2bd'
CHANCE = [random.Random(7).random() for _ in range(1)] + [random.Random(n).random() for n in range(1, 1024)]


def noise(*parts):
    n = 0
    for p in parts:
        n = n * 131 + int(p) * 37 + 11
    return CHANCE[(n ^ n >> 10) & 1023]


def vivid(colour):
    hue, level, strength = colorsys.rgb_to_hls(*colour)
    return colorsys.hls_to_rgb(hue, clamp(level, .3, .62), 1. if strength > .15 else strength)


def mono(cr, size):
    cr.select_font_face(chars.FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(size)
    return cr.get_scaled_font()


def signs(font, text):
    return [font.text_to_glyphs(0, 0, ch, False)[0].index for ch in text]


class Middle(Sprite):
    centre = True


class Tube(Sprite):
    centre, face = True, 'DejaVu Sans ExtraLight'

    def __init__(self, text, size, wide, scale, look, ascii=True, scraps=False):
        self.inset = round(size * .42)
        cold, hot, flash, up = look
        super().__init__(text, size, wide, scale, (cold, vivid(hot), flash, up), True, False)
        self.lanes = [n._replace(top=n.top - self.inset * .3, bottom=n.bottom + self.inset * .3) for n in self.lanes]
        self.pad = self.inset * .5
        self.hot = self.lit(self.hot, self.flash, sum(up) > 0)

    def trace(self, cr):
        cr.set_line_width(self.size * .045)
        cr.set_line_join(cairo.LINE_JOIN_ROUND)
        cr.fill_preserve()
        cr.stroke()

    def cells(self, layout, wide, high):
        self.cw, self.ch = max(2.6, self.size / 17), max(3.6, self.size / 12)
        found = super().cells(layout, wide, high)
        return {at: (max(3, n), 'roof') for at, (n, part) in found.items() if part != 'wall'}

    def lit(self, tube, core, dark):
        out = self.surface()
        cr = cairo.Context(out)
        for shrink, times in ((6, (1., 1., .6) if dark else (.55,)), (20, (1., 1.) if dark else (.8,))):
            low = cairo.ImageSurface(cairo.FORMAT_ARGB32, max(1, math.ceil(self.wide / shrink)), max(1, math.ceil(self.high / shrink)))
            c = cairo.Context(low)
            c.scale(1 / shrink, 1 / shrink)
            c.set_source_surface(tube, 0, 0)
            c.get_source().set_filter(cairo.FILTER_GOOD)
            c.paint()
            cr.save()
            cr.scale(shrink, shrink)
            cr.set_source_surface(low, 0, 0)
            cr.get_source().set_filter(cairo.FILTER_GOOD)
            for strength in times:
                cr.paint_with_alpha(strength)
            cr.restore()
        cr.set_source_surface(tube, 0, 0)
        cr.paint()
        cr.set_source_surface(core, 0, 0)
        cr.paint_with_alpha(.42 if dark else .12)
        return out


class Style:
    kind, floor, steady, keep, centre = Middle, True, False, 10, True

    def __init__(self, stage):
        self.s = stage

    def reset(self):
        pass

    def suits(self):
        return True

    def bass(self):
        return max(self.s.bands[:9])

    def size(self):
        return self.s.sizes()[0]

    def wide(self):
        return self.s.get_width() - 2 * self.s.margin()

    def sprite(self, i):
        if i is None or not 0 <= i < len(self.s.rows):
            return None
        return self.s.want(i, self.kind, self.s.text(i), self.size(), self.wide())

    def around(self, cr, w, h, top, bottom, come, fresh, before=1, after=2):
        s, at = self.s, -1 if self.s.now is None else self.s.now
        slide = (1 - ease(come)) * 26
        spots, y = [], bottom + slide
        for i in range(at + 1, min(len(s.rows), at + 1 + after)):
            high = s.height(i, False)
            if y + high > h + 6:
                break
            spots.append((i, y, y + high))
            y += high
        y = top + slide
        for i in range(at - 1, max(-1, at - 1 - before), -1):
            y -= s.height(i, False)
            if y < -6:
                break
            spots.append((i, y, y + s.height(i, False)))
        s.shown.extend(spots)
        over = s.under(s.hover)
        for i, a, b in spots:
            s.line(cr, i, a, b, w, h, h * .42, fresh, over == i, True)

    def draw(self, cr, w, h, now, clock, come, go, fresh):
        s = self.s
        at = -1 if s.now is None else s.now
        for i in (at, at + 1, at + 2):
            self.sprite(i)
        sprite, old = self.sprite(s.now), s.sprites.get(s.was) if s.was is not None else None
        middle = h * .42
        self.behind(cr, w, h, middle, now, fresh)
        tall = sprite.high if sprite else self.size() * 1.4
        top, bottom = middle - tall / 2, middle + tall / 2
        if s.now is not None:
            s.shown.append((s.now, top, bottom))
        self.around(cr, w, h, top - 8, bottom + 12, come, fresh)
        if old and go < 1:
            self.leave(cr, old, (w - old.wide) / 2, middle - old.high / 2, s.was, go, fresh)
        if sprite:
            self.enter(cr, sprite, (w - sprite.wide) / 2, top, s.now, now, come, fresh)

    def behind(self, cr, w, h, middle, now, fresh):
        pass

    def enter(self, cr, sprite, x, y, i, now, come, fresh):
        pass

    def leave(self, cr, sprite, x, y, i, part, fresh):
        pass


class Wave(Style):
    steady, step = True, 7

    def strips(self, cr, sprite, x, y, at, tall, alpha, lift=0.):
        s, step = self.s, self.step
        swept = {lane.first: (left, right, edge) for lane, left, right, edge in sprite.swept(at)}
        flow = s.flow * 2.7
        for row, lane in enumerate(sprite.lanes):
            left, right, edge = swept.get(lane.first, (0, 0, None))
            high = lane.bottom - lane.top + sprite.drop
            for n in range(math.ceil((lane.right + sprite.pad + 4 - lane.left) / step)):
                sx = lane.left - 2 + n * step
                mid = sx + step / 2
                face = sprite.hot if left <= mid < right else sprite.cold
                dy = math.sin(mid * .019 + flow + row * .9) * tall + math.sin(mid * .043 - flow * 1.4) * tall * .35
                if edge is not None:
                    near = math.exp(-((mid - edge) / 30) ** 2)
                    dy -= 0 if s.reduced else self.size() * .32 * near
                    if near > .72:
                        face = sprite.flash
                dy = round(dy + lift)
                cr.save()
                cr.rectangle(x + sx, y + lane.top + dy, step, high)
                cr.clip()
                cr.set_source_surface(face, x, y + dy)
                cr.paint_with_alpha(alpha)
                cr.restore()

    def tall(self):
        return 0 if self.s.reduced else (5 + 13 * self.bass()) * self.size() / 46

    def enter(self, cr, sprite, x, y, i, now, come, fresh):
        t = ease(come)
        self.strips(cr, sprite, x, y, reach(self.s.rows[i], now, self.s.reduced), self.tall() + 46 * (1 - t), t * fresh)

    def leave(self, cr, sprite, x, y, i, part, fresh):
        self.strips(cr, sprite, x, y, len(self.s.text(i)), self.tall() + 60 * part, (1 - part) ** 1.4 * fresh, -46 * part)


class Neon(Style):
    kind, floor, steady = Tube, False, True
    FLICKER = .9, .15, 1., .3, .85, .2, 1.

    def reset(self):
        self.wall = None

    def bricks(self, w, h):
        k = max(1, self.s.get_scale_factor())
        img = cairo.ImageSurface(cairo.FORMAT_ARGB32, w * k, h * k)
        img.set_device_scale(k, k)
        cr = cairo.Context(img)
        font = mono(cr, 11)
        step, line = font.text_extents('_').x_advance, 13
        bar, low = signs(font, '|_')
        cr.set_source_rgb(*chars.mix(chars.tone(DIM), vivid(chars.tone(self.s.accent)), .6))
        cr.show_glyphs([cairo.Glyph(bar if (c + 5 * (r % 2)) % 10 == 0 else low, c * step, r * line)
                        for r in range(1, h // line + 2) for c in range(int(w / step) + 1)])
        return img

    def behind(self, cr, w, h, middle, now, fresh):
        s = self.s
        if not self.wall or self.wall[0] != (w, h):
            wall = self.bricks(w, h)
            k = max(1, s.get_scale_factor())
            lit = cairo.ImageSurface(cairo.FORMAT_ARGB32, w * k, h * k)
            lit.set_device_scale(k, k)
            glow = cairo.RadialGradient(w / 2, middle, 0, w / 2, middle, w * .5)
            glow.add_color_stop_rgba(0, 0, 0, 0, 1)
            glow.add_color_stop_rgba(1, 0, 0, 0, 0)
            c = cairo.Context(lit)
            c.set_source_surface(wall, 0, 0)
            c.mask(glow)
            self.wall = (w, h), wall, lit
        cr.set_source_surface(self.wall[1], 0, 0)
        cr.paint_with_alpha(.07 * fresh)
        if s.now is None:
            return
        part = reach(s.rows[s.now], now) / max(1, len(s.text(s.now)))
        cr.set_source_surface(self.wall[2], 0, 0)
        cr.paint_with_alpha(clamp((.12 + .42 * part + .2 * self.bass()) * fresh))

    def enter(self, cr, sprite, x, y, i, now, come, fresh):
        s, r = self.s, self.s.rows[i]
        cr.set_source_surface(sprite.cold, x, y)
        cr.paint_with_alpha(.55 * ease(come) * fresh)
        words = words_of(r) if r.words or not r.line else [(0, len(r.line), r.start)]
        hum = fresh * (1 if s.reduced else .93 + .07 * math.sin(s.flow * 31) * math.sin(s.flow * 7))
        time, steady = now or 0, 60 * len(self.FLICKER)
        settled = max((last for _first, last, start in words if s.reduced and time >= start or time >= start + steady), default=0)
        for lane, left, right in sprite.spans(0, settled):
            self.burn(cr, sprite, x, y, lane, left, right, hum)
        for first, last, start in words:
            if last > settled and time >= start:
                for lane, left, right in sprite.spans(first, last):
                    self.burn(cr, sprite, x, y, lane, left, right, self.FLICKER[min(len(self.FLICKER) - 1, int((time - start) / 60))] * fresh)

    def burn(self, cr, sprite, x, y, lane, left, right, light):
        soft = sprite.size * .16
        cr.save()
        cr.rectangle(x + left - soft, y + lane.top, right - left + 2 * soft, lane.bottom - lane.top)
        cr.clip()
        fade = cairo.LinearGradient(x + left - soft, 0, x + right + soft, 0)
        edge = clamp(soft / max(1, right - left + 2 * soft), 0, .49)
        for stop, alpha in ((0, 0), (edge, light), (1 - edge, light), (1, 0)):
            fade.add_color_stop_rgba(stop, 0, 0, 0, alpha)
        cr.set_source_surface(sprite.hot, x, y)
        cr.mask(fade)
        cr.restore()

    def leave(self, cr, sprite, x, y, i, part, fresh):
        light = (1 - part) * (1 if part < .2 else .3 if int(part * 12) % 2 else .9)
        cr.set_source_surface(sprite.hot, x, y)
        cr.paint_with_alpha(light * fresh)


class Rain(Style):
    floor, steady = False, True
    TEXT = '0123456789ABCDEFGHKLNPRSTXYZ<>*+=$#%&@?/'
    levels = ()

    def reset(self):
        self.drops = self.veil = None

    def fall(self, w, h):
        cw, ch = 10, 13
        down = int(h // ch) + 2
        if not self.drops or self.drops[0] != (w, h):
            marks, found = signs(mono(blank_context(), 12), self.TEXT), []
            for c in range(int(w // cw) + 1):
                for n in range(2):
                    long = 7 + int(12 * noise(c, n, 2))
                    loop = down + long + 12 * noise(c, n, 3)
                    found.append((c, 5 + 11 * noise(c, n, 1), long, loop, loop * noise(c, n, 4)))
            self.drops = (w, h), marks, found
        _size, marks, found = self.drops
        many, levels, flow = len(marks), [[] for _ in range(6)], self.s.flow + 40
        for c, pace, long, loop, phase in found:
            head = int((flow * pace + phase) % loop)
            turn = int(flow * (1 + c % 4))
            for n in range(max(0, head - down + 1), min(long, head + 1)):
                r = head - n
                mark = marks[(c * 31 + r * 17 + turn * (1 + (c + r) % 3)) % many]
                levels[0 if n == 0 else 1 + min(4, n * 5 // long)].append(cairo.Glyph(mark, c * cw, r * ch + 10))
        return levels

    def pour(self, cr, strength):
        accent = chars.tone(self.s.accent)
        mono(cr, 12)
        for n, glyphs in enumerate(self.levels):
            colour = chars.mix(accent, chars.lifted(), .75) if n == 0 else accent
            cr.set_source_rgba(*colour, strength * (1 if n == 0 else .85 - .16 * n))
            cr.show_glyphs(glyphs)

    def behind(self, cr, w, h, middle, now, fresh):
        self.levels = () if self.s.reduced else self.fall(w, h)
        self.pour(cr, .72 * fresh)
        if not self.veil or self.veil.get_height() != h:
            self.veil = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1, h)
            shade, ground = cairo.LinearGradient(0, 0, 0, h), chars.tone(GROUND)
            for at, alpha in ((0, 0), (.14, .35), (.26, .68), (.58, .72), (.78, .4), (1, 0)):
                shade.add_color_stop_rgba(at, *ground, alpha)
            c = cairo.Context(self.veil)
            c.set_source(shade)
            c.paint()
        cr.set_source_surface(self.veil, 0, 0)
        cr.get_source().set_extend(cairo.EXTEND_REPEAT)
        cr.get_source().set_filter(cairo.FILTER_NEAREST)
        cr.paint()

    def slip(self, cr, face, sprite, x, y, t, alpha, down):
        step = 14
        for n in range(math.ceil(sprite.wide / step)):
            part = clamp(t * 1.7 - .7 * noise(n, sprite.wide))
            shift = round(130 * part * part if down else -110 * (1 - ease(part)))
            strength = alpha * ((1 - part) if down else part)
            if strength <= .01:
                continue
            cr.save()
            cr.rectangle(x + n * step, y + shift, step, sprite.high)
            cr.clip()
            cr.set_source_surface(face, x, y + shift)
            cr.paint_with_alpha(strength)
            cr.restore()

    def enter(self, cr, sprite, x, y, i, now, come, fresh):
        if come < 1:
            self.slip(cr, sprite.cold, sprite, x, y, come, .62 * fresh, False)
        else:
            cr.set_source_surface(sprite.cold, x, y)
            cr.paint_with_alpha(.62 * fresh)
        if not self.levels:
            cr.set_source_surface(sprite.cold, x, y)
            cr.paint_with_alpha(.5 * fresh)
        cr.save()
        cr.rectangle(x, y, sprite.wide, sprite.high)
        cr.clip()
        cr.push_group()
        self.pour(cr, ease(come) * fresh)
        cr.pop_group_to_source()
        cr.mask_surface(sprite.cold, x, y)
        cr.restore()
        sprite.fill(cr, x, y, reach(self.s.rows[i], now, self.s.reduced), clamp(come * 1.5) * fresh, 26)

    def leave(self, cr, sprite, x, y, i, part, fresh):
        self.slip(cr, sprite.hot, sprite, x, y, part, fresh, True)


class Word(Style):
    keep, steady = 26, True

    def size(self):
        return clamp(self.s.get_height() * .3, 60, 240)

    def word(self, i, n, words):
        key = i, n
        got = self.s.sprites.get(key)
        if got or key in self.s.wanted:
            return got
        piece = self.s.text(i)[words[n].first:words[n].last].strip()
        size, room = self.size(), self.wide() * .9
        long = composed(blank_context(), piece, size, 9000).get_pixel_size()[0] + chars.DEPTH * grain(size)[0] + 8
        return self.s.want(key, self.kind, piece, max(18, size * min(1, room / long)), self.wide())

    def draw(self, cr, w, h, now, clock, come, go, fresh):
        s = self.s
        middle, size = h * .40, self.size()
        top, bottom = middle - size * .9, middle + size * .9
        at = -1 if s.now is None else s.now
        if at < 0:
            self.around(cr, w, h, top, bottom, come, fresh, 0, 2)
        else:
            r = s.rows[at]
            high = s.height(at, False) if r.line else 0
            s.shown.append((at, top, bottom + high))
            self.around(cr, w, h, top, bottom + high + 6, come, fresh, 0, 2)
            if r.line:
                self.pop(cr, w, middle, at, now, fresh)
                self.whole(cr, w, bottom, r, now, fresh)
            else:
                sprite = s.want(at, self.kind, DOTS, size * .5, self.wide())
                if sprite:
                    x, y = (w - sprite.wide) / 2, middle - sprite.high / 2
                    cr.set_source_surface(sprite.cold, x, y)
                    cr.paint_with_alpha(ease(come) * fresh)
                    sprite.fill(cr, x, y, reach(r, now, s.reduced), fresh)
        for i in (at, at + 1):
            if 0 <= i < len(s.rows) and s.rows[i].line:
                words = words_of(s.rows[i])
                for n in range(min(len(words), 12)):
                    if i > at or words[n].start > (now or 0) - 500:
                        self.word(i, n, words)

    def pop(self, cr, w, middle, i, now, fresh):
        s, words, time = self.s, words_of(self.s.rows[i]), (now or 0) + 40
        n = max((k for k, word in enumerate(words) if word.start <= time), default=None)
        if n is None:
            return
        age = (time - words[n].start) / 1000
        old, new = self.word(i, n - 1, words) if n and age < .3 else None, self.word(i, n, words)
        if old and not s.reduced:
            t = age / .3
            self.put(cr, old, old.hot, w / 2, middle, 1 + .9 * t, (1 - t) ** 2 * .5 * fresh)
        if new:
            t = 1. if s.reduced else clamp(age / .2)
            grow = 1 if s.reduced else .55 + .45 * (1 + 2.7 * (t - 1) ** 3 + 1.7 * (t - 1) ** 2) + .07 * self.bass()
            self.put(cr, new, new.hot, w / 2, middle, grow, clamp(t * 2.5) * fresh)
            if t < 1:
                self.put(cr, new, new.flash, w / 2, middle, grow, (1 - t) * fresh)

    def put(self, cr, sprite, face, x, y, grow, alpha):
        cr.save()
        cr.translate(x, y)
        if abs(grow - 1) > .004:
            cr.scale(grow, grow)
        cr.set_source_surface(face, -sprite.wide / 2, -sprite.high / 2)
        cr.paint_with_alpha(clamp(alpha))
        cr.restore()

    def whole(self, cr, w, y, r, now, fresh):
        s = self.s
        layout = s.small(s.now)
        x = (w - layout.get_width() / Pango.SCALE) / 2
        cr.set_source_rgba(*chars.tone(DIM), .8 * fresh)
        cr.move_to(x, y)
        PangoCairo.show_layout(cr, layout)
        cr.save()
        cr.new_path()
        for lane, left, right, _edge in Lines(layout, r.line).swept(reach(r, now, s.reduced)):
            cr.rectangle(x + left, y + lane.top, right - left, lane.bottom - lane.top)
        cr.clip()
        cr.set_source_rgba(*chars.tone(s.accent), fresh)
        cr.move_to(x, y)
        PangoCairo.show_layout(cr, layout)
        cr.restore()


class Terminal(Style):
    kind, floor, steady, centre = None, False, True, False

    def reset(self):
        self.made, self.mesh = {}, None

    def lines(self, i):
        if i not in self.made:
            size, text = clamp(self.wide() / 27, 15, 44), self.s.rows[i].line or ' '
            layout = composed(blank_context(), text, size, self.wide() - 2 * size, 'DejaVu Sans Mono Bold', size * .2)
            self.made[i] = layout, Lines(layout, text), layout.get_pixel_size()[1], size
        return self.made[i]

    @staticmethod
    def typed(r, now):
        if now is None:
            return 0
        if r.words:
            return min(len(r.line), math.ceil(reach(r, now)))
        pace = min(48, ((r.end or r.start + 4000) - r.start) * .8 / max(1, len(r.line)))
        return int(clamp((now - r.start) / max(1, pace), 0, len(r.line)))

    @staticmethod
    def put(cr, x, y, text, size, colour, alpha):
        mono(cr, size)
        cr.set_source_rgba(*colour, alpha)
        cr.move_to(x, y)
        cr.show_text(text)

    def draw(self, cr, w, h, now, clock, come, go, fresh):
        s, x = self.s, self.s.margin()
        accent, dim = chars.tone(s.accent), chars.tone(DIM)
        at = 0 if s.now is None else s.now
        _layout, _lines, high, size = self.lines(at)
        y = h * .56 + (0 if s.now is None else 1 - ease(come)) * (high + size * .5)
        spots = [(at, y)]
        for i in range(at - 1, -1, -1):
            y -= self.lines(i)[2] + size * .5
            if y < -size:
                break
            spots.append((i, y))
        s.shown.extend((i, y - size * .2, y + self.lines(i)[2] + size * .2) for i, y in spots)
        coming = next((i for i in range(at + 1, len(s.rows)) if s.rows[i].line), None)
        if coming is not None:
            low = h * .56 + high + size * 1.5
            s.shown.append((coming, low, low + s.height(coming, False)))
        over = s.under(s.hover)
        for i, y in spots:
            r, mine = s.rows[i], i == s.now
            strong = fresh if mine or over == i else fresh * clamp(.72 - .11 * (at - i), .12, 1) * clamp((y + size) / (size * 2))
            if s.now is None:
                strong *= .4
            self.put(cr, x, y + size * .98, '>', size, accent, strong)
            if r.line:
                self.typing(cr, i, x + size * 1.3, y, now, mine, accent, dim, strong)
            else:
                self.waiting(cr, r, x + size * 1.3, y + size * .98, now, mine, size, accent, strong)
        if coming is not None:
            tall = s.height(coming, False)
            self.put(cr, x, low + tall / 2 + 5, '#', s.sizes()[1], dim, .5 * fresh)
            cr.save()
            cr.translate(size * .9, 0)
            s.line(cr, coming, low, low + tall, w - size, h, h * .56, .9 * fresh, over == coming)
            cr.restore()
        self.screen(cr, w, h)

    def waiting(self, cr, r, x, y, now, mine, size, accent, strong):
        part = clamp(((now or 0) - r.start) / max(1, r.end - r.start)) if mine else 1.
        wide = max(8, int(self.wide() / (size * .8 * .602)) - 12)
        full = round(part * wide)
        left = f' {math.ceil(max(0, r.end - (now or 0)) / 1000)}s' if mine else ''
        self.put(cr, x, y, '[' + '#' * full + '.' * (wide - full) + ']' + left, size * .8, accent, strong)

    def typing(self, cr, i, x, y, now, mine, accent, dim, strong):
        layout, lines, _high, size = self.lines(i)
        text = self.s.rows[i].line
        count = self.typed(self.s.rows[i], now) if mine else len(text)
        cr.save()
        if count < len(text):
            cr.new_path()
            for lane, a, b, _edge in lines.swept(count):
                cr.rectangle(x + a, y + lane.top - 2, b - a, lane.bottom - lane.top + 4)
            cr.clip()
        if mine:
            for dx, dy in ((-1.5, 0), (1.5, 0), (0, 1.5)):
                cr.set_source_rgba(*accent, .22 * strong)
                cr.move_to(x + dx, y + dy)
                PangoCairo.show_layout(cr, layout)
        cr.set_source_rgba(*(chars.mix(accent, chars.lifted(), .35) if mine else chars.mix(accent, dim, .35)), strong)
        cr.move_to(x, y)
        PangoCairo.show_layout(cr, layout)
        cr.restore()
        if mine:
            self.cursor(cr, lines, count, x, y, size, accent, strong)

    def cursor(self, cr, lines, count, x, y, size, accent, strong):
        lane, places = next(((n, p) for n, p in zip(lines.lanes, lines.at) if count <= n.last), (lines.lanes[-1], lines.at[-1]))
        at = places[max(0, min(count, lane.last) - lane.first)]
        if self.s.reduced or not self.s.playing or self.s.flow % .9 < .5 or 0 < count < lines.lanes[-1].last:
            cr.set_source_rgba(*accent, .9 * strong)
            cr.rectangle(x + at + (-size * .62 if lane.rtl else 2), y + lane.top + size * .08, size * .56, (lane.bottom - lane.top) * .88)
            cr.fill()

    def screen(self, cr, w, h):
        if not self.mesh:
            line = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1, 3)
            c = cairo.Context(line)
            c.set_source_rgba(*chars.tone('#05080f'), .34)
            c.rectangle(0, 2, 1, 1)
            c.fill()
            self.mesh = cairo.SurfacePattern(line)
            self.mesh.set_extend(cairo.EXTEND_REPEAT)
            self.mesh.set_filter(cairo.FILTER_NEAREST)
        cr.set_source(self.mesh)
        cr.paint()
        if not self.s.reduced and self.s.playing:
            y = (self.s.flow * 90) % (h * 1.6) - 60
            band = cairo.LinearGradient(0, y, 0, y + 60)
            for at, alpha in ((0, 0), (.8, .07), (1, 0)):
                band.add_color_stop_rgba(at, *chars.tone(self.s.accent), alpha)
            cr.set_source(band)
            cr.rectangle(0, y, w, 60)
            cr.fill()


class Crawl(Style):
    floor, steady, keep = False, True, 16

    def size(self):
        return clamp(self.wide() / 12, 26, 96)

    def tall(self, i):
        key, heights = (i, 'crawl'), self.s.heights
        if key not in heights:
            size = self.size()
            cw, ch = grain(size)
            got = composed(blank_context(), self.s.text(i), size, self.wide() - chars.DEPTH * cw - 2, gap=size * .12)
            heights[key] = got.get_pixel_size()[1] + 2 * ch + size * .55
        return heights[key]

    def stars(self, cr, w, h, fresh):
        marks, flow = signs(mono(cr, 11), '.+*'), self.s.flow
        ink = chars.tone(INK)
        for n in range(90):
            shine = .25 + .5 * noise(n, 3) + .25 * math.sin(flow * (1 + 3 * noise(n, 4)) + n)
            cr.set_source_rgba(*ink, clamp(shine) * .6 * fresh)
            cr.show_glyphs([cairo.Glyph(marks[int(noise(n, 5) ** 3 * 3)], noise(n, 1) * w, noise(n, 2) * h)])

    def draw(self, cr, w, h, now, clock, come, go, fresh):
        s = self.s
        self.stars(cr, w, h, fresh)
        sky, deep, at = h * .02, 330 * h / 480, -1 if s.now is None else s.now
        first = max(0, at)
        mine = self.tall(first)
        if at < 0:
            top = deep * .55 - 1.5 * mine * clamp((s.rows[0].start - (now or 0)) / 4000)
        else:
            r = s.rows[at]
            until = s.rows[at+1].start if at + 1 < len(s.rows) else r.end or r.start + 5000
            top = deep * .55 + mine * (.4 if s.reduced else clamp(((now or 0) - r.start) / max(1, until - r.start)))

        def shape(u):
            return 1 / (1 + max(-deep * .7, u) / deep)

        def screen(u):
            return sky + (h - sky) * shape(u)
        spots, u = [], top
        for i in range(first, min(len(s.rows), first + 6)):
            u -= self.tall(i)
            spots.append((i, u))
            if screen(u) > h:
                break
        u = top
        for i in range(first - 1, -1, -1):
            if shape(u) < .13:
                break
            spots.append((i, u))
            u += self.tall(i)
        spots = [(i, u, screen(u + self.tall(i)), screen(u)) for i, u in sorted(spots)]
        s.shown.extend((i, y1, min(h, y2)) for i, _u, y1, y2 in spots if y1 < h and y2 > 0)
        over = s.under(s.hover)
        for i, u, y1, _y2 in spots:
            sprite = self.sprite(i)
            if sprite and y1 < h:
                done = len(s.text(i)) if i < at else reach(s.rows[i], now, s.reduced) if i == at else 0
                self.lay(cr, sprite, w, h, u + (self.tall(i) + sprite.high) / 2, screen, shape, done, fresh, i == over, i == at)

    def lay(self, cr, sprite, w, h, top, screen, shape, done, fresh, over, mine):
        swept = {lane.first: (left, right) for lane, left, right, _edge in sprite.swept(done)}
        cold, hot = (sprite.flash, sprite.flash) if over else (sprite.cold, sprite.hot)
        a = 0.
        while a < sprite.high:
            far = shape(top - a)
            b = min(sprite.high, a + clamp(5 / far, 4, 18))
            y1, y2 = screen(top - a), screen(top - b)
            alpha = clamp((far - .12) * 2.4) * clamp((h + 30 - y1) / 90) * fresh
            if y1 < h and y2 - y1 > .05 and alpha > .01:
                lane = next((n for n in sprite.lanes if a < n.bottom + sprite.drop), sprite.lanes[-1])
                left, right = swept.get(lane.first, (0, 0))
                cr.save()
                cr.rectangle(0, y1, w, y2 - y1)
                cr.clip()
                cr.translate(w / 2, y1)
                cr.scale(far, (y2 - y1) / (b - a))
                cr.translate(-sprite.wide / 2, -a)
                if right - left < lane.right - lane.left:
                    cr.set_source_surface(cold, 0, 0)
                    cr.get_source().set_filter(cairo.FILTER_BILINEAR)
                    cr.paint_with_alpha(alpha)
                if right > left:
                    cr.rectangle(left, a - 1, right - left, b - a + 2)
                    cr.clip()
                    cr.set_source_surface(hot, 0, 0)
                    cr.get_source().set_filter(cairo.FILTER_BILINEAR)
                    cr.paint_with_alpha(alpha * (1 if mine else .8))
                cr.restore()
            a = b


class Flap(Style):
    kind, floor, centre = None, False, False
    BREAK = '●  ●  ●'
    GAP, TURN = 4, .26

    def reset(self):
        self.grid, self.fits, self.text = None, None, {}

    def suits(self):
        if self.fits is None:
            font = mono(blank_context(), 20)
            letters = {ch for r in self.s.rows for ch in self.capitals(r.line) if not ch.isspace()}
            self.fits = not any('\u0590' <= ch <= '\u08ff' for ch in letters) and all(signs(font, letters))
        return self.fits

    @staticmethod
    def capitals(line):
        return line.upper() if len(line.upper()) == len(line) else line

    def plan(self, h):
        cols = int(clamp(self.wide() / 27, 14, 34))
        cw = self.wide() / cols
        return cols, max(5, int((h - 24) // (cw * 1.42 + self.GAP))), cw, cw * 1.42

    def wrap(self, i, cols):
        if i not in self.text:
            line, found, at = self.capitals(self.s.rows[i].line), [], 0
            for part in textwrap.wrap(line, cols):
                at = line.find(part, at)
                found.append((part, at))
                at += len(part)
            self.text[i] = found or [(self.BREAK, 0)]
        return self.text[i]

    def page(self, i, cols, rows):
        cells, spots, s = {}, [], self.s
        at, mine = (-1, []) if i is None else (i, self.wrap(i, cols))
        y = max(2, min(rows - len(mine) - 2, round(rows * .42 - len(mine) / 2)))
        jobs = [(i, y, mine)] if mine else []
        low = y + len(mine) + 1
        for n in range(at + 1, min(len(s.rows), at + 3)):
            text = self.wrap(n, cols)
            if not s.rows[n].line or low + len(text) > rows:
                break
            jobs.append((n, low, text))
            low += len(text) + 1
        if i and len(self.wrap(i - 1, cols)) < y:
            text = self.wrap(i - 1, cols)
            jobs.append((i - 1, y - 1 - len(text), text))
        for n, top, text in jobs:
            spots.append((n, top, len(text)))
            for r, (part, where) in enumerate(text):
                left = (cols - len(part)) // 2
                cells.update({(left + c, top + r): (ch, n, where + c) for c, ch in enumerate(part) if not ch.isspace()})
        return cells, spots

    def draw(self, cr, w, h, now, clock, come, go, fresh):
        s = self.s
        cols, rows, cw, ch = self.plan(h)
        key, high = (s.now, cols, rows), ch + self.GAP
        if not self.grid or self.grid[0] != key:
            old = self.grid[1] if self.grid and self.grid[0][1:] == key[1:] else {}
            self.grid = (key, *self.page(s.now, cols, rows), old, clock)
        _key, cells, spots, old, since = self.grid
        x0, y0 = s.margin(), (h - rows * high) / 2
        s.shown.extend((n, y0 + top * high, y0 + (top + many) * high) for n, top, many in spots)
        over, accent = s.under(s.hover), chars.tone(s.accent)
        done = reach(s.rows[s.now], now, s.reduced) if s.now is not None else 0
        if s.now is not None and not s.rows[s.now].line:
            done *= len(self.BREAK) / len(DOTS)
        lead = next((top for n, top, _many in spots if n == s.now), 0)
        font = mono(cr, cw * 1.12)
        wide, faces, flat, warm = font.text_extents('M').x_advance, {}, [], []
        for r in range(rows):
            for c in range(cols):
                x, y = x0 + c * cw, y0 + r * high
                got, was = cells.get((c, r)), old.get((c, r))
                wait = .007 * c + (.05 * (r - lead) if r >= lead else .2) + .06 * noise(c, r, s.now or 0)
                same = (got and got[0]) == (was and was[0])
                part = 1. if s.reduced or same else clamp((clock - since - wait) / self.TURN)
                lit = bool(got) and got[1] == s.now and got[2] < done and part == 1
                (warm if lit else flat).append((x, y))
                if part < 1:
                    sign, kind = (was[0] if was else '') if part == 0 else chr(65 + int(noise(c, r, clock * 22) * 26)), 'dim'
                elif got:
                    sign, kind = got[0], 'sung' if lit else 'cold' if got[1] == s.now else 'over' if got[1] == over else 'dim'
                else:
                    continue
                if sign:
                    faces.setdefault(kind, []).append(cairo.Glyph(signs(font, sign)[0], x + (cw - wide) / 2, y + ch * .74))
        plate = chars.tone('#223047')
        for boxes, colour, strength in ((flat, plate, .75), (warm, chars.mix(plate, accent, .30), .95)):
            cr.set_source_rgba(*colour, strength * fresh)
            for x, y in boxes:
                cr.rectangle(x + 1.5, y, cw - 3, ch)
            cr.fill()
        inks = {'sung': (chars.mix(accent, chars.lifted(), .55), 1), 'cold': (chars.tone(INK), 1), 'dim': (chars.tone(DIM), .55), 'over': (accent, 1)}
        for kind, glyphs in faces.items():
            colour, strength = inks[kind]
            cr.set_source_rgba(*colour, strength * fresh)
            cr.show_glyphs(glyphs)
        cr.set_source_rgba(*chars.tone(GROUND), .85 * fresh)
        for r in range(rows):
            cr.rectangle(x0, y0 + r * high + ch / 2 - .8, cols * cw, 1.6)
        cr.fill()


STYLES = {'word': Word, 'type': Terminal, 'wave': Wave, 'neon': Neon, 'rain': Rain, 'crawl': Crawl, 'flap': Flap}
