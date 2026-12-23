"""Cards and signs drawn with characters. Settings, Look switches back to the plain look."""
import math

import cairo
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk  # noqa: E402

MONO = "'JetBrains Mono','DejaVu Sans Mono',monospace"
FACE = 'DejaVu Sans Mono'
CW, CH = 7, 12  # one character of a frame

# On top of a card's own style. Text keeps its font: only names, buttons and edges change.
CARD = f"""
.card {{ border-radius: 0; border-color: transparent; }}
.brand, .title, .tiny, .pill, .close {{ font-family: {MONO}; }}
.head {{ padding: 19px 17px 0 19px; }}
.brand {{ letter-spacing: 1.2px; }}
.title {{ font-size: 16px; letter-spacing: 0; }}
.close {{ font-size: 12px; font-weight: 700; border-radius: 0; }}
.close:hover {{ background: transparent; color: #ff8fa3; }}
.pill, button, entry, passwordentry, switch, switch slider {{ border-radius: 0; }}
levelbar block, progressbar trough, progressbar progress {{ border-radius: 0; }}
"""


# The same for the settings panel, Window Jump and Mission Control.
PANEL = f"""
.panel {{ border-radius: 0; border-color: transparent; }}
.panel .title, .panel .section, .heading, .name, .key {{ font-family: {MONO}; }}
.panel button, .panel button.thumb, .thumb picture, .key {{ border-radius: 0; }}
.panel scale trough, .panel scale highlight, .panel scale slider, .panel switch, .panel switch slider {{ border-radius: 0; }}
"""


def frame_line(cells, left='+', fill='-', right='+'):
    return left + fill * max(0, cells - 2) + right


def rgb(text):
    return tuple(int(text.lstrip('#')[i:i+2], 16) / 255 for i in (0, 2, 4))


def draw_frame(_area, cr, w, h, colour):
    cols, rows = max(2, w // CW), max(2, h // CH)
    dx, dy = w / cols, h / rows  # spread the rest, so both corners sit in their corner
    cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(11)
    e = cr.text_extents('+')
    cr.set_source_rgba(*rgb(colour), .75)

    def put(ch, col, row):
        cr.move_to(col*dx + (dx - e.x_advance)/2, (row + .5)*dy + 4)
        cr.show_text(ch)
    for col, ch in enumerate(frame_line(cols)):
        put(ch, col, 0)
        put(ch, col, rows - 1)
    for row in range(1, rows - 1):
        put('|', 0, row)
        put('|', cols - 1, row)


def framed(child, colour='#5f8296'):
    """The child with a border of characters over its edge. Clicks go through it."""
    over = Gtk.Overlay(child=child)
    area = Gtk.DrawingArea(can_target=False)
    area.set_draw_func(draw_frame, colour)
    over.add_overlay(area)
    return over


# ---- signs
RAMP = '.:-=+*#%@'
DEPTH = 3  # cells the letters stand out, down and to the right


def cell(size):
    """Width and height of a character in a sign this big: always about eleven rows a letter."""
    ch = max(5, size / 13)
    return ch * .62, ch


def plan(text, size):
    """(columns, rows, {(col, row): (character, part)}); part: face, roof or wall."""
    cw, ch = cell(size)
    probe = cairo.Context(cairo.ImageSurface(cairo.FORMAT_A8, 1, 1))
    probe.select_font_face('DejaVu Sans', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    probe.set_font_size(size)
    font = probe.font_extents()
    cols = math.ceil(probe.text_extents(text).x_advance / cw) + DEPTH + 1
    rows = math.ceil((font[0] + font[1]) / ch) + 2
    k = 4  # look at each cell this finely
    img = cairo.ImageSurface(cairo.FORMAT_A8, cols*k, rows*k)
    cr = cairo.Context(img)
    cr.scale(k/cw, k/ch)
    cr.select_font_face('DejaVu Sans', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(size)
    cr.move_to(0, font[0])
    cr.show_text(text)
    img.flush()
    data, stride = bytes(img.get_data()), img.get_stride()
    cover = {}
    for r in range(rows):
        for c in range(cols):
            v = sum(sum(data[(r*k+y)*stride + c*k:(r*k+y)*stride + c*k + k]) for y in range(k)) / (255*k*k)
            if v > .22:
                cover[c, r] = v
    out = {}
    for (c, r), v in cover.items():
        out[c, r] = (RAMP[min(len(RAMP)-1, int(v*len(RAMP)))], 'face' if (c, r-1) in cover else 'roof')
    for d in range(1, DEPTH + 1):
        for c, r in cover:
            at = (c + d, r + (d + 1)//2)
            if at not in out and at[0] < cols and at[1] < rows:
                out[at] = ('/' if d < DEPTH else ':', 'wall')
    return cols, rows, out


def mix(a, b, t):
    return tuple(x + (y - x)*t for x, y in zip(a, b))


class Sign(Gtk.DrawingArea):
    """A name in big characters. The ones near the pointer light up."""
    def __init__(self, text, size, colour):
        super().__init__()
        self.cw, self.ch = cell(size)
        cols, rows, self.cells = plan(text, size)
        self.near = None
        self.reach = size * .55
        base = rgb(colour)
        self.colours = {'face': base, 'roof': mix(base, (1, 1, 1), .55), 'wall': mix(base, (0, 0, 0), .52)}
        self.set_size_request(math.ceil(cols*self.cw), math.ceil(rows*self.ch))
        self.set_draw_func(self.draw)
        move = Gtk.EventControllerMotion()
        move.connect('motion', lambda _c, x, y: self.look((x, y)))
        move.connect('leave', lambda *_: self.look(None))
        self.add_controller(move)

    def look(self, at):
        self.near = at
        self.queue_draw()

    def draw(self, _a, cr, _w, _h):
        cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(self.ch * 1.06)
        for part in ('wall', 'face', 'roof'):
            colour = self.colours[part]
            # A dim block behind each character keeps the name readable when the view is far out.
            cr.set_source_rgba(*colour, .50 if part != 'wall' else .62)
            for (c, r), (_ch, p) in self.cells.items():
                if p == part:
                    cr.rectangle(c*self.cw, r*self.ch, self.cw + .4, self.ch + .4)
            cr.fill()
            cr.set_source_rgb(*colour)
            for (c, r), (ch, p) in self.cells.items():
                if p != part:
                    continue
                x, y = c*self.cw, r*self.ch
                if self.near:
                    d = math.hypot(x - self.near[0], y - self.near[1]) / self.reach
                    if d < 1:
                        cr.set_source_rgb(*mix(colour, (1, 1, 1), (1 - d) * .8))
                        cr.move_to(x, y + self.ch*.82)
                        cr.show_text(RAMP[int(d*len(RAMP))] if part == 'face' else ch)
                        cr.set_source_rgb(*colour)
                        continue
                cr.move_to(x, y + self.ch*.82)
                cr.show_text(ch)
