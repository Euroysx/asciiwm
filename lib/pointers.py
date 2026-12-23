#!/usr/bin/python3
"""Mouse pointers drawn with characters, as ordinary XCursor themes, and the ones already installed.

    pointers.py DIR     write every theme below DIR (the installer uses ROOT/icons)

Themes are files, so the compositor, X11 apps and toolkits all read them the usual way.
"""
import os
from pathlib import Path
import shutil
import struct
import sys
import tempfile

FACE = 'DejaVu Sans Mono'
PREFIX = 'asciiwm-'
SIZES = (24, 32, 48, 64)
MARK = '.asciiwm-pointers'  # only folders with this file are ever replaced

# ---- shapes: rows of characters and the cell that points (column, row; .5 is its middle)
ARROWS = {
    'arrow': (['#', '##', '###', '####', '#####', '###', '# ##', '  ##'], (0, 0)),
    'outline': (['|\\', '| \\', '|  \\', '|   \\', '|  __\\', '|/\\ \\', '   \\_\\'], (0, 0)),
    'matrix': (['1', '01', '101', '0110', '10011', '010', '1 01', '  10'], (0, 0)),
    'fade': (['@', '@@', '@%#', '%#*+', '#*+=-', '*+=', '+ =-', '  -:'], (0, 0)),
    'cross': (['  |  ', '  |  ', '--+--', '  |  ', '  |  '], (2.5, 2.5)),
    'block': (['###', '###', '###', '###', '   ', '___'], (0, 0)),
    'sword': (['#', '##', ' ##', '  ##  *', '   ##*', '    *#', '   * ==', '      ='], (0, 0)),
    'wand': ([' * ', '***', ' *#', '   #', '    #', '     #'], (1.5, 0)),
    'bolt': (['##', '###', ' ###', '#####', '  ###', '   ##', '    #'], (0, 0)),
    'pencil': (['@', '@%', ' ###', '  ###', '   ##=', '    =='], (0, 0)),
    'plane': (['#', '###', ' #%###', ' ##%####', '  ##%', '  ###', '   #'], (0, 0)),
    'candle': ([' | ', ' | ', '###', '###', '###', '###', ' | '], (1.5, 0)),
    'target': ([' ### ', '#   #', '# + #', '#   #', ' ### '], (2.5, 2.5)),
    'rocket': (['  #  ', ' ### ', ' #o# ', ' ### ', '#####', ' * * '], (2.5, 0)),
    'fish': (['  ###  #', '#o##### ', '####### ', '  ###  #'], (0, 2)),
    'ghost': ([' ### ', '#####', '#o#o#', '#####', '# # #'], (2.5, 0)),
    'skull': ([' ### ', '#####', '#o#o#', '## ##', ' ### ', ' === '], (2.5, 0)),
    'heart': ([' # # ', '#####', '#####', ' ### ', '  #  '], (2.5, 5)),
    'comet': (['##', '###', ' ##%', '  %%*', '   **+', '    ++:', '      :'], (0, 0)),
    'cat': (['#   #', '## ##', '#o#o#', '##w##', ' ### '], (0, 0)),
    'bull': (['=    =', '==  ==', '######', '#o##o#', ' #### ', ' #::# '], (0, 0)),
    'ufo': (['  oo  ', ' oooo ', '######', '#*##*#', '  ::  ', ' :::: '], (3, 0)),
    'invader': ([' #   # ', '  ###  ', ' #o#o# ', '#######', '# ### #', '  # #  '], (1.5, 0)),
    'eye': (['   ###   ', ' ##ooo## ', '##oo@oo##', ' ##ooo## ', '   ###   '], (4.5, 0)),
    'ninja': (['#   #', '## ##', ' #+# ', '## ##', '#   #'], (0, 0)),
    'snake': (['##   ', '#o#  ', ' ##  ', '  %## ', '    #%', ' #%## ', ' ##   '], (0, 0)),
    'gem': ([' ##### ', '##%#%##', ' ##%## ', '  ###  ', '   #   '], (3.5, 5)),
    'rose': ([' ## ', '#@@#', '#@##', ' ## ', ' =  ', ' == ', ' =  '], (2, 0)),
}
FULL = {'arrow', 'matrix', 'fade'}  # filled, whatever their characters are
HAND = ([' _', '|#|', '|#|__', '|#####', '|#####', ' \\###/'], (1.5, 0))
SHAPES = {
    'pointer': HAND,
    'text': (['_ _', ' | ', ' | ', ' | ', '_|_'], (1.5, 2.8)),
    'vertical-text': (['|   |', '|---|', '|   |'], (2.5, 1.5)),
    'crosshair': (['  |  ', '  |  ', '-- --', '  |  ', '  |  '], (2.5, 2.5)),
    'cell': ([' _|_ ', '|   |', '| + |', '|_ _|', '  |  '], (2.5, 2.5)),
    'move': (['  ^  ', '  |  ', '<-+->', '  |  ', '  v  '], (2.5, 2.5)),
    'grab': ([' _ _ _', '| | | |', '|#####|', '|#####|', ' \\###/'], (3.5, 2)),
    'grabbing': ([' _____', '|#|#|#|', '|#####|', ' \\###/'], (3.5, 2)),
    'not-allowed': (['#   #', ' # # ', '  #  ', ' # # ', '#   #'], (2.5, 2.5)),
    'ew-resize': (['<--->'], (2.5, .5)),
    'ns-resize': (['^', '|', '|', 'v'], (.5, 2)),
    'nwse-resize': (['+-  ', '|\\  ', '  \\|', '  -+'], (2, 2)),
    'nesw-resize': (['  -+', '  /|', '|/  ', '+-  '], (2, 2)),
    'col-resize': ([' | | ', '<| |>', ' | | '], (2.5, 1.5)),
    'row-resize': (['  ^  ', '-----', '-----', '  v  '], (2.5, 2)),
    'zoom-in': ([' ___ ', '/ + \\', '\\___/', '    \\\\'], (2.5, 1.5)),
    'zoom-out': ([' ___ ', '/ - \\', '\\___/', '    \\\\'], (2.5, 1.5)),
}
BADGES = {'help': '?', 'copy': '+', 'alias': '@', 'context-menu': '='}  # beside the style's own arrow
SPIN = '|/-\\'
# Characters of a style's own arrow with a colour of their own.
TINTS = {
    'sword': {'*': '#ffd166', '=': '#c98a5a'}, 'wand': {'*': '#ffe27a'}, 'pencil': {'@': '#9aa6c4', '%': '#f3d9b0', '=': '#ff8fa3'},
    'plane': {'%': '#7d9cc8'}, 'target': {'+': '#ffffff'}, 'rocket': {'o': '#6fd3ff', '*': '#ff9a3c'},
    'comet': {'%': '#8fd8ff', '*': '#5f9bff', '+': '#6a6cff', ':': '#8a5ce0'}, 'cat': {'o': '#7dff9a', 'w': '#ff9fc4'},
    'bull': {'=': '#fff3d6', 'o': '#ffe14a', ':': '#ffb0a0'}, 'ufo': {'o': '#8fe9ff', '*': '#ffe14a', ':': '#6dffa0'},
    'invader': {'o': '#ff5af0'}, 'eye': {'o': '#3fb8ff', '@': '#39405c'}, 'ninja': {'+': '#ff5a5a'},
    'snake': {'o': '#ffe14a', '%': '#d8ff6a'}, 'gem': {'%': '#ffffff'}, 'rose': {'@': '#ff9db0', '=': '#58c46a'},
    'fish': {'o': '#ffffff'}, 'ghost': {'o': '#3a4a86'}, 'skull': {'o': '#ff5a5a', '=': '#a9b0bd'},
}

# Every other name programs ask for: the CSS names a shape covers, then the old X11 ones.
NAMES = {
    'default': 'left_ptr arrow top_left_arrow left-arrow',
    'pointer': 'hand hand1 hand2 pointing_hand',
    'text': 'xterm ibeam', 'wait': 'watch', 'progress': 'left_ptr_watch half-busy',
    'help': 'question_arrow whats_this left_ptr_help', 'crosshair': 'cross tcross cross_reverse diamond_cross',
    'cell': 'plus', 'move': 'all-scroll fleur size_all', 'grab': 'openhand', 'grabbing': 'closedhand dnd-move dnd-none',
    'not-allowed': 'no-drop circle crossed_circle forbidden dnd-no-drop', 'copy': 'dnd-copy', 'alias': 'link dnd-link dnd-ask',
    'ew-resize': 'e-resize w-resize left_side right_side sb_h_double_arrow h_double_arrow size_hor',
    'ns-resize': 'n-resize s-resize top_side bottom_side sb_v_double_arrow v_double_arrow size_ver',
    'nwse-resize': 'nw-resize se-resize top_left_corner bottom_right_corner size_fdiag bd_double_arrow',
    'nesw-resize': 'ne-resize sw-resize top_right_corner bottom_left_corner size_bdiag fd_double_arrow',
    'col-resize': 'split_h', 'row-resize': 'split_v',
}

# style -> (name on the button, what it is, colour, lit colour)
STYLES = {
    'arrow': ('Arrow', 'Solid, with a lit edge and a shaded side', '#8fe3d6', '#ffffff'),
    'outline': ('Outline', 'Only the lines of an arrow', '#edf2ff', '#ffffff'),
    'matrix': ('Matrix', 'An arrow of ones and zeros', '#5fe07c', '#d8ffe0'),
    'fade': ('Fade', 'Dense at the tip, thin at the tail', '#ffb45c', '#fff0d0'),
    'cross': ('Cross', 'Points with its middle', '#ff7d8f', '#ffd6dc'),
    'block': ('Block', 'The cursor of a terminal', '#b9a1ff', '#efe8ff'),
    'sword': ('Sword', 'A blade with a golden guard', '#c9d6ea', '#ffffff'),
    'wand': ('Wand', 'Points with the tip of its star', '#c79bff', '#f0e2ff'),
    'bolt': ('Bolt', 'A flash of lightning', '#ffd84a', '#fffbe0'),
    'pencil': ('Pencil', 'Points with its lead', '#ffc145', '#fff0c2'),
    'plane': ('Plane', 'Folded from paper', '#cfe2ff', '#ffffff'),
    'candle': ('Candle', 'A green candle; its wick points', '#35d08a', '#c8ffe4'),
    'target': ('Target', 'A ring around the spot', '#ff6b6b', '#ffd0d0'),
    'rocket': ('Rocket', 'Points with its nose', '#e6ecf7', '#ffffff'),
    'fish': ('Fish', 'Swims to the left', '#ff9b5c', '#ffe2cc'),
    'ghost': ('Ghost', 'Points with the top of its head', '#dfe4ff', '#ffffff'),
    'skull': ('Skull', 'Red eyes; points with its top', '#e9e4d8', '#ffffff'),
    'heart': ('Heart', 'Points with its lower tip', '#ff6f9c', '#ffd3e1'),
    'comet': ('Comet', 'A white head and a tail that cools to violet', '#eefaff', '#ffffff'),
    'cat': ('Cat', 'Points with its left ear', '#ff9d4a', '#ffe0b8'),
    'bull': ('Bull', 'Points with its left horn', '#d9573f', '#ffb39c'),
    'ufo': ('Ufo', 'Points with its dome; the beam is on', '#aeb8d0', '#ffffff'),
    'invader': ('Invader', 'From space; points with an antenna', '#5dff7a', '#dcffe2'),
    'eye': ('Eye', 'Points with its upper lid', '#eef0ff', '#ffffff'),
    'ninja': ('Ninja', 'A throwing star; points with its upper left blade', '#b8c2d6', '#ffffff'),
    'snake': ('Snake', 'Points with its head', '#4fc46a', '#c4ffd0'),
    'gem': ('Gem', 'Points with its lower tip', '#4ad4ff', '#d8f7ff'),
    'rose': ('Rose', 'Points with the top of its flower', '#ff3f62', '#ffb8c6'),
}


def rgb(text):
    return tuple(int(text.lstrip('#')[i:i+2], 16) / 255 for i in (0, 2, 4))


def frames(style, shape):
    """[(rows, hot spot, milliseconds)]; more than one when the shape moves."""
    rows, hot = ARROWS[style]
    if shape == 'default':
        return [(rows, hot, 0)]
    if shape in BADGES or shape == 'progress':
        # A sign to the right of the arrow, level with its upper half.
        wide = max(map(len, rows)) + 1
        signs = SPIN if shape == 'progress' else BADGES[shape]
        return [([r.ljust(wide) + s if i == 1 else r for i, r in enumerate(rows)], hot, 120 if len(signs) > 1 else 0)
                for s in signs]
    if shape == 'wait':
        return [(['+---+', f'| {s} |', '+---+'], (2.5, 1.5), 120) for s in SPIN]
    return [(*SHAPES[shape], 0)]


def draw(rows, hot, size, colour, lit, full=False, tints={}):
    """(width, height, hot x, hot y, pixels) of one picture. `full`: every character gets a body.
    `tints`: characters with a colour of their own."""
    import cairo
    ch = size * .205  # an arrow of eight rows is a little taller than the size it goes by
    cw = ch * .74
    edge = max(1.0, size / 22)
    pad = edge + 1
    cols = max(map(len, rows))
    w, h = int(cols*cw + 2*pad + edge) + 1, int(len(rows)*ch + 2*pad + edge) + 1
    img = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    cr = cairo.Context(img)
    cr.select_font_face(FACE, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(ch * 1.28)
    cr.set_line_join(cairo.LINE_JOIN_ROUND)
    cells = [(c, r, s) for r, row in enumerate(rows) for c, s in enumerate(row) if s != ' ']
    solid = {(c, r) for c, r, s in cells if full or s not in '|/\\_-+<>^v'}

    def text(dx=0.0, dy=0.0):
        for c, r, s in cells:
            e = cr.text_extents(s)
            cr.move_to(pad + c*cw + (cw - e.x_advance)/2 + dx, pad + r*ch + ch*.86 + dy)
            cr.text_path(s)

    def blocks(grow, dx=0.0, dy=0.0):
        for c, r in solid:
            cr.rectangle(pad + c*cw - grow + dx, pad + r*ch - grow + dy, cw + 2*grow, ch + 2*grow)
    # Shadow and rim first: a pointer has to be seen on white pages and black walls alike.
    base, top = rgb(colour), rgb(lit)
    cr.set_source_rgba(.02, .03, .06, .92)
    for d in (0, edge * .7):
        text(d, d)
        cr.set_line_width(2 * edge)
        cr.stroke()
        blocks(edge * .8, d, d)
        cr.fill()
    # A dim body behind the characters keeps the outline whole at small sizes.
    for c, r, s in cells:
        if (c, r) in solid:
            cr.set_source_rgb(*(v * .42 for v in rgb(tints.get(s, colour))))
            cr.rectangle(pad + c*cw, pad + r*ch, cw + .3, ch + .3)
            cr.fill()
    for c, r, s in cells:
        e = cr.text_extents(s)
        roof = s not in tints and (c, r) in solid and ((c, r - 1) not in solid or (c - 1, r) not in solid)
        cr.set_source_rgb(*(top if roof else rgb(tints.get(s, colour))))
        cr.move_to(pad + c*cw + (cw - e.x_advance)/2, pad + r*ch + ch*.86)
        cr.text_path(s)
        cr.fill_preserve()
        cr.set_line_width(0 if (c, r) in solid else size / 40)  # lone lines need more weight
        cr.stroke()
    img.flush()
    stride, data = img.get_stride(), bytes(img.get_data())
    return (w, h, min(w-1, round(pad + hot[0]*cw)), min(h-1, round(pad + hot[1]*ch)),
            b''.join(data[y*stride:y*stride + w*4] for y in range(h)))


# ---- XCursor files
IMAGE = 0xfffd0002


def pack(images):
    """[(size, delay, (w, h, hot x, hot y, pixels))] as one XCursor file."""
    at = 16 + 12*len(images)
    toc, body = b'', b''
    for size, delay, (w, h, x, y, pixels) in images:
        toc += struct.pack('<3I', IMAGE, size, at + len(body))
        body += struct.pack('<9I', 36, IMAGE, size, 1, w, h, x, y, delay) + pixels
    return struct.pack('<4s3I', b'Xcur', 16, 0x10000, len(images)) + toc + body


def read(path, size):
    """[(w, h, hot x, hot y, delay, pixels)] nearest to the size; empty if it is not a pointer file."""
    try:
        data = Path(path).read_bytes()
        magic, header, _version, count = struct.unpack_from('<4s3I', data)
        if magic != b'Xcur':
            return []
        toc = [struct.unpack_from('<3I', data, header + 12*i) for i in range(min(count, 4096))]
        toc = [(s, at) for kind, s, at in toc if kind == IMAGE]
        best = min((s for s, _ in toc), key=lambda s: abs(s - size))
        out = []
        for s, at in toc:
            if s == best:
                w, h, x, y, delay = struct.unpack_from('<5I', data, at + 16)
                pixels = data[at + 36:at + 36 + w*h*4]
                if 0 < w <= 512 and 0 < h <= 512 and len(pixels) == w*h*4:
                    out.append((w, h, x, y, delay, pixels))
        return out
    except (OSError, ValueError, struct.error):
        return []


def write(folder):
    """Every theme below the folder. Each is built aside and then takes the old one's place."""
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    for style, (name, about, colour, lit) in STYLES.items():
        own = ('default', 'progress', *BADGES)  # shapes made of the style's own arrow
        target = folder / (PREFIX + style)
        if target.exists() and not (target / MARK).is_file():
            raise SystemExit(f'{target} is not ours; left alone')
        with tempfile.TemporaryDirectory(dir=folder, prefix='.new-') as tmp:
            new = Path(tmp) / 'theme'
            (new / 'cursors').mkdir(parents=True)
            (new / MARK).touch()
            (new / 'index.theme').write_text(f'[Icon Theme]\nName=AsciiWm {name}\nComment={about}\n')
            for shape in ('default', *SHAPES, *BADGES, 'wait', 'progress'):
                images = [(size, delay, draw(rows, hot, size, colour, lit, style in FULL and shape in own,
                                           TINTS.get(style, {}) if shape in own else {}))
                          for size in SIZES for rows, hot, delay in frames(style, shape)]
                (new / 'cursors' / shape).write_bytes(pack(images))
                for other in NAMES.get(shape, '').split():
                    (new / 'cursors' / other).symlink_to(shape)
            if target.exists():
                target.rename(Path(tmp) / 'old')
            new.rename(target)


# ---- what is installed
def search_path(root=None):
    """Where themes are looked for, ours first. The same places the compositor uses."""
    given = os.environ.get('XCURSOR_PATH')
    if given:
        found = [Path(p).expanduser() for p in given.split(':') if p]
    else:
        data = os.environ.get('XDG_DATA_HOME') or '~/.local/share'
        found = [Path(p).expanduser() for p in (data + '/icons', '~/.icons', '/usr/share/icons', '/usr/share/pixmaps')]
    return ([Path(root) / 'icons'] if root else []) + found


def find(theme, shape, root=None):
    """The file of one shape, also from the themes this one builds on. None if there is none."""
    names, queue, seen = [shape, *NAMES.get(shape, '').split()], [theme], set()
    while queue and len(seen) < 12:
        name = queue.pop(0)
        if name in seen:
            continue
        seen.add(name)
        folders = [p / name for p in search_path(root) if (p / name).is_dir()]
        for folder in folders:
            for n in names:
                if (folder/'cursors'/n).is_file():
                    return folder/'cursors'/n
        for folder in folders:
            try:
                lines = (folder/'index.theme').read_text(errors='replace').splitlines()
            except OSError:
                continue
            queue += [n.strip() for s in lines if s.startswith('Inherits=') for n in s[9:].split(',') if n.strip()]
    return None


def themes(root=None):
    """{folder name: name to show}, ours first and then by name."""
    ours, others = {}, {}
    for place in search_path(root):
        try:
            folders = sorted(place.iterdir())
        except OSError:
            continue
        for folder in folders:
            if not any((folder/'cursors'/n).is_file() for n in ('default', 'left_ptr')) or folder.name in ours or folder.name in others or folder.name == 'default':
                continue
            name = folder.name
            try:
                lines = (folder/'index.theme').read_text(errors='replace').splitlines()
                name = next((s.partition('=')[2].strip() for s in lines if s.startswith('Name=')), name) or name
            except OSError:
                pass
            style = folder.name.removeprefix(PREFIX)
            if folder.name.startswith(PREFIX) and style in STYLES:
                ours[folder.name] = STYLES[style][0]
            else:
                others[folder.name] = name
    order = [PREFIX + s for s in STYLES]
    return {**{n: ours[n] for n in order if n in ours},
            **dict(sorted(others.items(), key=lambda kv: kv[1].lower()))}


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    if shutil.which('fc-list') is None:
        print('fontconfig is missing: the pointers use whatever font there is', file=sys.stderr)
    write(sys.argv[1])
