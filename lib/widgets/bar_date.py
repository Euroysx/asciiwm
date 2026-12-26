"""Dates on the horizontal bar. Keep the clock's digits, even in a mixed-script date."""
from functools import lru_cache
import re

import cairo

import bar_skin as skin
import lang


@lru_cache(maxsize=64)
def ink(code, word, scale):
    """Shape a whole word before filling its strokes with characters. Never split Arabic joins."""
    cr = cairo.Context(cairo.ImageSurface(cairo.FORMAT_A8, 1, 1))
    cr.select_font_face('DejaVu Sans', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size({'ru': 29, 'ar': 23}.get(code, 25))
    layout = lang.drawn(cr, word)
    from gi.repository import PangoCairo
    box, _ = layout.get_pixel_extents()
    if layout.get_unknown_glyphs_count() or not box.width or not box.height:
        return None
    # Share a baseline across words, including descenders like Д and Arabic dots.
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
    # Leave a little ink under the letters so fine strokes and vowel marks survive.
    cr.paint_with_alpha(.24)
    cr.select_font_face('DejaVu Sans Mono', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(5.5)
    ramp = '#@%8&*+'
    for y in range(0, h + 4, 4):
        for x in range(0, w, 3):
            cr.move_to(x, y)
            cr.show_text(ramp[(x + y * 3) % len(ramp)])
    return mask


def layout(lib, text, code, scale):
    """Return width and (offset, clock text or mask, day highlight) in visual order."""
    text = text.upper().replace('.', '')
    if code in ('en', 'fr'):
        text = lang.bare(text)
    if code == 'ar':  # the bar itself stays left-to-right; keep numerals in reading order
        text = ' '.join(reversed(text.split()))
    runs, x = [], 0
    # In 月 / 日 dates the month is numeric too, and there may be no spaces at all.
    numbers = list(re.finditer(r'[0-9]+', text))
    if not numbers:
        return 0, ()
    for match in re.finditer(r'[0-9]+| +|[^0-9 ]+', text):
        part = match.group()
        raw = part.encode()
        width = lib.strip_date_width(raw) if part.isascii() and len(raw) <= 8 else 0
        if width:
            if not part.isspace():
                runs.append((x, raw, match.start() == numbers[-1].start()))
            x += width - 1
        else:
            mask = ink(code, part, scale)
            if mask is None:
                return 0, ()
            runs.append((x, mask, False))
            x += mask.get_width() // scale + 2
    return x + 1, runs


class Skin(skin.Skin):
    """Add shaped words to the bar, in the same coordinates as the clock."""
    words = ()

    def date_items(self, runs, bounds, colour, accent):
        self.words = []
        if not bounds:
            return
        x, y, w, h = bounds
        for dx, part, day in runs:
            if isinstance(part, bytes):
                yield skin.Item(skin.DATE, 0, x + dx, y, w, h, 0, skin.rgb(accent if day else colour), part)
            else:
                high = part.get_height() / part.get_device_scale()[1]
                self.words.append((part, round(x + dx), round(y + (h - high) / 2), skin.rgb(colour)))

    def draw(self, area, cr, w, h):
        cr.save()
        super().draw(area, cr, w, h)
        cr.restore()
        for mask, x, y, rgb in self.words:
            cr.set_source_rgb((rgb >> 16) / 255, (rgb >> 8 & 255) / 255, (rgb & 255) / 255)
            cr.mask_surface(mask, x, y)
