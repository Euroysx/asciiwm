"""Dates on the horizontal bar. Keep the clock's digits, even in a mixed-script date."""
import ctypes as ct
from functools import lru_cache
import re
import time

import cairo

import bar_skin as skin
import lang

LINE = 29


@lru_cache(maxsize=64)
def ink(code, word, scale, size=1):
    """Shape a whole word before filling its strokes with characters. Never split Arabic joins."""
    cr = cairo.Context(cairo.ImageSurface(cairo.FORMAT_A8, 1, 1))
    cr.select_font_face('DejaVu Sans', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size({'ru': 29, 'ar': 23}.get(code, 25) * size)
    layout = lang.drawn(cr, word)
    from gi.repository import PangoCairo
    box, _ = layout.get_pixel_extents()
    if layout.get_unknown_glyphs_count() or not box.width or not box.height:
        return None
    if code in ('ru', 'ar'):
        sample = 'НД' if code == 'ru' else 'سبت أبريل'
        ref, _ = lang.drawn(cr, sample).get_pixel_extents()
        bottom = max(box.y + box.height, ref.y + ref.height)
        box.y = min(box.y, ref.y)
        box.height = bottom - box.y
    w, h = box.width + 2, box.height + 2
    mask = cairo.ImageSurface(cairo.FORMAT_A8, w * scale, h * scale)
    mask.set_device_scale(scale, scale)
    cr = cairo.Context(mask)
    cr.move_to(1 - box.x, 1 - box.y)
    PangoCairo.layout_path(cr, layout)
    cr.clip()
    if size < .8:
        cr.paint_with_alpha(.92)
        return mask
    cr.paint_with_alpha(.24)
    cr.select_font_face('DejaVu Sans Mono', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(5.5)
    ramp = '#@%8&*+'
    for y in range(0, h + 4, 4):
        for x in range(0, w, 3):
            cr.move_to(x, y)
            cr.show_text(ramp[(x + y * 3) % len(ramp)])
    return mask


def rows(lib, text, code, scale, size=1):
    """Return the width, a list of runs for each line of text, and their size. Two lines share the height of the bar."""
    lines = text.split('\n')
    if len(lines) > 1:
        size = min(.55, size * .75)
    made = [layout(lib, line, code, scale, size, plain=len(lines) > 1) for line in lines]
    if not all(wide for wide, _ in made):
        return 0, (), size
    width = max(wide for wide, _ in made)
    centered = [[(x + (width - wide) / 2, part, day) for x, part, day in runs] for wide, runs in made]
    return width, centered, size


def layout(lib, text, code, scale, size=1, plain=False):
    """Return width and (offset, clock text or mask, day highlight) in visual order. plain: a line may have no number."""
    text = text.upper().replace('.', '')
    if code in ('en', 'fr'):
        text = lang.bare(text)
    if code == 'ar':
        text = ' '.join(reversed(text.split()))
    runs, x = [], 0
    numbers = list(re.finditer(r'(?<![0-9])[0-9]{1,2}(?![0-9月])', text))
    if not numbers and not plain:
        return 0, ()
    for match in re.finditer(r'[0-9]+| +|[^0-9 ]+', text):
        part = match.group()
        raw = part.encode()
        width = lib.strip_date_width(raw) if part.isascii() and len(raw) <= 8 else 0
        if width:
            if not part.isspace():
                runs.append((x, raw, bool(numbers) and match.start() == numbers[-1].start()))
            x += (width - 1) * size
        else:
            mask = ink(code, part, scale, size)
            if mask is None:
                return 0, ()
            runs.append((x, mask, False))
            x += mask.get_width() // scale + 2 * size
    return x + 1, runs


class Skin(skin.Skin):
    """Add shaped words to the bar, in the same coordinates as the clock."""
    words = ()
    away = asleep = False
    used = None

    def __init__(self, lib, *rest):
        self.attend = getattr(lib, 'strip_attend', None)
        if self.attend:
            self.attend.argtypes, self.attend.restype = [ct.c_bool], None
        super().__init__(lib, *rest)

    def touched(self):
        """Whether the mouse is on the bar itself."""
        if not self.pointer.at:
            return False
        (x, y), (left, top) = self.pointer.at, self.origin()
        return left <= x < left + self.get_width() and top <= y < top + self.get_height()

    def ping(self, x, y):
        self.asleep = False
        super().ping(x, y)

    def wake(self):
        if self.asleep and time.monotonic() >= self.moving and not self.touched():
            self.pointer.busy = False
            return False
        return super().wake()

    def tick(self, area, clock):
        going = super().tick(area, clock)
        if not going:
            self.asleep = self.away
            if self.pointer.at != self.used:
                self.wake()
        return going

    def step(self, gap):
        self.used = self.pointer.at
        if self.attend:
            self.away = not self.touched()
            self.attend(not self.away)
        return super().step(gap)

    def date_items(self, lines, bounds, colour, accent, size=1):
        self.words = []
        if not bounds:
            return
        x, y, w, h = bounds
        for n, runs in enumerate(lines):
            top = y + (n - (len(lines) - 1) / 2) * LINE * size
            for dx, part, day in runs:
                if isinstance(part, bytes):
                    yield skin.Item(skin.DATE, 0, x + dx, top, w, h, size, skin.rgb(accent if day else colour), part)
                else:
                    high = part.get_height() / part.get_device_scale()[1]
                    self.words.append((part, round(x + dx), round(top + (h - high) / 2), skin.rgb(colour)))

    def draw(self, area, cr, w, h):
        cr.save()
        super().draw(area, cr, w, h)
        cr.restore()
        for mask, x, y, rgb in self.words:
            cr.set_source_rgb((rgb >> 16) / 255, (rgb >> 8 & 255) / 255, (rgb & 255) / 255)
            cr.mask_surface(mask, x, y)
