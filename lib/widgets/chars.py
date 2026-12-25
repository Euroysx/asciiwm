"""Cards and signs drawn with characters. Settings, Look switches back to the plain look."""
import math

import cairo
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk  # noqa: E402

import lang  # noqa: E402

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


# ---- the live skin: one look for every card and sheet
def drawn_css(accent, text):
    """On top of a card's own style: the characters under the words replace every surface."""
    return f"""
window {{ background: transparent; }}
.drawn {{ background: transparent; border-color: transparent; border-radius: 0; box-shadow: none; color: {text}; }}
.drawn, .drawn label, .drawn entry, .drawn passwordentry, .drawn textview, .drawn button {{ font-family: {MONO}; letter-spacing: 0; }}
.drawn button, .drawn button:hover, .drawn button:active, .drawn button:focus, .drawn button:checked,
.drawn button.primary, .drawn button.primary:hover, .drawn button.ghost, .drawn button.ghost:hover,
.drawn .close, .drawn .close:hover, .drawn .key {{ background: transparent; border-color: transparent;
    border-radius: 0; box-shadow: none; outline: none; }}
.drawn button {{ color: {text}; }}
.drawn button:disabled {{ opacity: .45; }}
.drawn button.primary, .drawn button.primary label, .drawn button:hover, .drawn .key {{ color: mix({accent}, white, .35); }}
.drawn button.ghost {{ color: mix({text}, black, .3); }}
.drawn .close {{ font-weight: 700; font-size: 12px; }}
.drawn .close:hover, .drawn .close:hover label {{ color: #ff8fa3; }}
.drawn button.swatch {{ padding: 5px; }}
.drawn entry, .drawn entry:focus, .drawn passwordentry, .drawn passwordentry:focus, .drawn textview, .drawn textview text {{
    background: transparent; border-color: transparent; border-radius: 0; box-shadow: none; outline: none; color: {text}; caret-color: {accent}; }}
.drawn separator {{ background: transparent; min-height: 9px; margin: 0; }}
.drawn levelbar block, .drawn levelbar block.filled, .drawn levelbar block.empty, .drawn levelbar trough,
.drawn progressbar trough, .drawn progressbar progress {{ background: transparent; border: 0; box-shadow: none; min-height: 10px; }}
.drawn scale trough, .drawn scale highlight, .drawn scale slider,
.drawn switch, .drawn switch:checked, .drawn switch slider, .drawn switch:checked slider {{ background: transparent; }}
.drawn checkbutton check, .drawn checkbutton check:checked {{ background: transparent; border-color: transparent; color: transparent;
    box-shadow: none; -gtk-icon-source: none; min-width: 20px; min-height: 16px; }}
.drawn list, .drawn row, .drawn row:hover, .drawn row:selected {{ background: transparent; border-radius: 0; outline: none; }}
.drawn .pill {{ background: transparent; border-radius: 0; padding: 1px 2px; }}
.drawn scrollbar, .drawn scrollbar trough {{ background: transparent; border: 0; }}
.drawn scrollbar slider {{ background: alpha({accent}, .45); border-radius: 0; min-width: 4px; min-height: 4px; }}
tooltip, tooltip.background {{ background: #0d131d; border: 1px solid #35435a; border-radius: 0; box-shadow: none; }}
tooltip label {{ font-family: {MONO}; font-size: 11px; color: {text}; }}
"""


COLOURS = '#86e0d1', '#edf2ff', '#93a2bd', '#35435a', '#141b2a', '#1f2c3e'  # accent, text, dim, line, ground, raised


def painter():
    """The library that draws the characters, or None: cards then get the plain character frame."""
    import awmlib
    import bar_skin
    return bar_skin.load(awmlib.root() / 'bar-strip.so')


class Heading(Gtk.DrawingArea):
    """A sheet's name. The skin draws the English one in dots; it has no letters for the other languages,
    so those are drawn here, in letters filled with small characters."""
    def __init__(self, word, lib, colour):
        super().__init__(valign=Gtk.Align.CENTER, halign=Gtk.Align.START, can_target=False)
        self.word, self.lib, self.colour = word, lib, colour
        self.set_draw_func(self.draw)
        self.fit()
        lang.changed(self.fit)

    def fit(self):
        self.shown = str(lang.t(self.word))
        self.dots = lang.now == 'en' or self.shown == self.word
        if self.dots:
            self.set_size_request(round(self.lib.strip_word_width(len(self.word))), 34)
        else:
            wide, _high = self.layout(cairo.Context(cairo.ImageSurface(cairo.FORMAT_A8, 1, 1))).get_pixel_size()
            self.set_size_request(wide + 4, 34)
        self.queue_draw()

    def layout(self, cr):
        cr.select_font_face('DejaVu Sans', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(23)
        return lang.drawn(cr, self.shown)

    def draw(self, _a, cr, _w, h):
        if self.dots:
            return
        from gi.repository import PangoCairo
        layout = self.layout(cr)
        wide, high = layout.get_pixel_size()
        cr.move_to(2, (h - high) / 2)
        PangoCairo.layout_path(cr, layout)
        cr.clip()
        cr.set_source_rgba(*rgb(self.colour), .62)
        cr.paint()
        cr.set_source_rgb(*mix(rgb(self.colour), (1, 1, 1), .4))
        cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cr.set_font_size(5.5)
        for row in range(h // 4 + 1):
            for col in range(wide // 3 + 2):
                cr.move_to(col*3.3, row*4 + 3)
                cr.show_text(RAMP[3 + (row*7 + col*5) % (len(RAMP) - 3)])


def heading(word, lib, colour='#edf2ff'):
    """A sheet's name, and room for it."""
    return Heading(word, lib, colour)


def dressed(child, colours=COLOURS, word=None, sock=None, lib=None):
    """The child on a ground of characters that follow the mouse. word: (box from heading(), name)."""
    lib = lib or painter()
    if not lib:
        return framed(child)
    import bar_skin
    child.add_css_class('drawn')
    style = Gtk.CssProvider()
    style.load_from_string(drawn_css(*colours[:2]))
    Gtk.StyleContext.add_provider_for_display(child.get_display(), style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 20)
    skin = bar_skin.Sheet(lib, child, colours, word, sock)
    skin.switch(True)
    stack = Gtk.Overlay(child=skin)
    stack.add_overlay(child)
    stack.set_measure_overlay(child, True)
    stack.skin = skin
    if not sock:
        move = Gtk.EventControllerMotion(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        move.connect('enter', skin.mouse)
        move.connect('motion', skin.mouse)
        move.connect('leave', skin.gone)
        stack.add_controller(move)
    press = Gtk.GestureClick(button=0, propagation_phase=Gtk.PropagationPhase.CAPTURE)
    press.connect('pressed', lambda _g, _n, x, y: skin.ping(x, y))
    stack.add_controller(press)
    return stack


def plot(cr, w, h, values, colour, peak=None, lost='#ff8fa3'):
    """A chart of characters, newest value on the right. None is a value that never came."""
    cols, rows = max(1, int(w // 6)), max(1, int(h // 7))
    dx, dy = w / cols, h / rows
    peak = peak or max([v for v in values if v is not None] or [0]) or 1
    cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(8.6)
    room = getattr(values, 'maxlen', None) or len(values) or 1  # a chart that is not full yet leaves the left empty
    values = [0] * (room - len(values)) + list(values)
    shown = [values[int(i * room / cols)] for i in range(cols)]
    for c in range(cols):
        v = shown[c]
        level = rows if v is None else min(1, v / peak) * rows
        base = rgb(lost if v is None else colour)
        for r in range(rows):
            full = level - r
            ch = '#' if full >= 1 else RAMP[int(full * len(RAMP))] if full > .08 else '.' if r % 3 == 0 else ''
            if ch:
                cr.set_source_rgba(*base, (.45 + .55 * (r + 1) / max(1, level) if full > .08 else .2))
                cr.move_to(c * dx, h - r * dy - 1)
                cr.show_text(ch)


def outline(cr, x, y, w, h, colour='#86fae1'):
    """A frame of characters just outside a rectangle, with a hairline on its exact edge."""
    cr.set_source_rgba(*rgb(colour), .9)
    cr.set_line_width(1)
    cr.rectangle(x - .5, y - .5, w + 1, h + 1)
    cr.stroke()
    cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(13)
    cr.set_source_rgb(*rgb(colour))
    across, down = max(1, round(w / 9)), max(1, round(h / 13))

    def put(ch, at, row):
        cr.move_to(at - 4, row + 4.5)
        cr.show_text(ch)
    for i in range(1, across):
        for row in (y - 8, y + h + 8):
            put('=', x + w * i / across, row)
    for i in range(1, down):
        for at in (x - 8, x + w + 8):
            put('|', at, y + h * i / down)
    for at in (x - 8, x + w + 8):
        for row in (y - 8, y + h + 8):
            put('+', at, row)


def block(cr, w, h, colour):
    """A sample of a colour. The middle stays pure, so it still shows the exact shade."""
    cr.set_source_rgb(*rgb(colour))
    cr.rectangle(7, 7, w - 14, h - 14)
    cr.fill()
    cols, rows = max(2, int(w // 6)), max(2, int(h // 7))
    cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(8.6)
    for r in range(rows):
        for c in range(cols):
            if r in (0, rows - 1) or c in (0, cols - 1):
                cr.move_to(c * w / cols, (r + 1) * h / rows - 1)
                cr.show_text('#')


class Big(Sign):
    """A number in big characters that changes. Answers to the calls a label would get."""
    def __init__(self, text, size, colour):
        self.size, self.text = size, None
        super().__init__(text or ' ', size, colour)
        self.text = text
        self.set_valign(Gtk.Align.CENTER)
        self.set_halign(Gtk.Align.START)

    def get_text(self):
        return self.text

    def set_text(self, text):
        if text != self.text:
            self.text = text
            cols, rows, self.cells = plan(text or ' ', self.size)
            self.set_size_request(math.ceil(cols*self.cw), math.ceil(rows*self.ch))
            self.queue_draw()

    def set_xalign(self, at):
        self.set_halign(Gtk.Align.START if at < .3 else Gtk.Align.END if at > .7 else Gtk.Align.CENTER)
