import cairo
from functools import lru_cache

MICRO = {
    '<': (1, 2, 1),
    'V': (5, 5, 2),
    '&': (6, 3, 7),
    '8': (7, 7, 7),
    'X': (5, 2, 5),
    '@': (7, 5, 7),
    '#': (7, 5, 7),
    'M': (5, 7, 5),
    'O': (2, 5, 2),
    'o': (0, 5, 2),
    'x': (5, 2, 5),
    '/': (1, 2, 4),
    '\\': (4, 2, 1),
    '|': (2, 2, 2),
    '=': (7, 0, 7),
    '-': (0, 7, 0),
    '.': (0, 0, 2),
    '_': (0, 0, 7),
    '+': (2, 7, 2),
    '*': (5, 7, 5),
    ':': (2, 0, 2),
    '>': (4, 2, 4),
    '%': (5, 2, 5),
}
MARKS = {
    'foot': ('81e8ff', 'eff9ff', ['+----+', '|    |', '| >_ |', '|    |', '+----+']),
    'discord': ('949bff', 'd9e1ff', [' /  \\ ', '/####\\', '#O##O#', '@/==\\@', '\\/  \\/']),
    'telegram': ('39c7ff', 'deffff', ['    ./', ' .+#@/', '<@#// ', '  /@/ ', '  V \\ ']),
    'spotify': ('44f18c', '32c36e', [' /==\\ ', '/----\\', ' ==== ', ' ---- ', ' \\__/ ']),
    'firefox': ('ff962d', 'b783ff', ['   \\  ', '/\\  \\ ', '# OOO#', '#/oo/#', ' \\==/ ']),
    'chromium': ('72c5ff', 'f1faff', [' /==\\ ', '/\\__/#', '#|OO|#', '#/--\\/', ' \\=/  ']),
    'brave-browser': ('ff7134', 'fff6d7', ['/#==#\\', '@x  x@', '\\ /\\ /', ' |oo| ', '  \\/  ']),
    'code': ('38b6ff', '9bdeff', ['    /#', '\\  / #', ' ><  #', '/  \\ #', '    \\#']),
    'blender': ('ffab42', '54ceff', ['  \\   ', '====\\ ', ' /--\\\\', '/#OO|/', ' \\==/ ']),
    'vlc': ('ff951b', 'fffbdf', ['  /\\  ', '  ==  ', ' /##\\ ', '/====\\', '######']),
    'steam': ('609bff', 'ecfaff', ['  /--\\', '  |OO|', '\\ /--/', ' Oo/  ', ' \\/   ']),
    'whatsapp': ('43e291', 'effff3', [' /==\\ ', '/o   \\', '| o  |', '|  oo/', '/===/ ']),
    'youtube': ('ff425f', 'ffffff', [' ____ ', '/#>  \\', '##>>##', '\\#>  /', ' ---- ']),
}


def mark(name):
    a, b, rows = MARKS[name]
    q = Grid(6, 5)
    for y, row in enumerate(rows):
        for x, s in enumerate(row):
            q.put(
                x,
                y,
                s,
                rgb(
                    b
                    if s in 'oOx><' or (s == '=' and name == 'vlc') or (s in '/V' and name == 'telegram')
                    else a
                ),
            )
    return q


@lru_cache(maxsize=256)
def rgb(h):
    return tuple(int(h[i : i + 2], 16) for i in (0, 2, 4))


def blend(a, b, k):
    return tuple(round(x * (1 - k) + y * k) for x, y in zip(a, b))


WHITE = (239, 249, 255)


class Grid:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.cells = {}

    def put(self, x, y, s, c):
        assert all(32 <= ord(g) <= 126 for g in s)
        for i, g in enumerate(s, x):
            if 0 <= i < self.w and 0 <= y < self.h:
                if g == ' ':
                    self.cells.pop((i, y), None)
                else:
                    self.cells[i, y] = g, c

    def center(self, y, s, c):
        self.put((self.w - len(s)) // 2, y, s, c)

    def text(self):
        return (
            '\n'.join(
                ''.join(self.cells.get((x, y), (' ', None))[0] for x in range(self.w)) for y in range(self.h)
            )
            + '\n'
        )

    def render(self, size):
        canvas = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
        ctx = cairo.Context(canvas)
        if self.w >= 5 and size <= 32 and self.w * 3 <= size and self.h * 3 <= size:
            sx = (size - self.w * 3) // 2
            sy = max(0, (size - self.h * 4 + 1) // 2)
            for (x, y), (s, c) in self.cells.items():
                ctx.set_source_rgb(*(v / 255 for v in c))
                for j, row in enumerate(MICRO.get(s, (7, 5, 7))):
                    for i in range(3):
                        if row & (4 >> i):
                            ctx.rectangle(
                                sx + x * 3 + i,
                                sy + round(y * min(4, (size - 3) / max(1, self.h - 1))) + j,
                                1,
                                1,
                            )
                ctx.fill()
            canvas.flush()
            return canvas
        options = cairo.FontOptions()
        options.set_hint_style(cairo.HINT_STYLE_NONE)
        options.set_hint_metrics(cairo.HINT_METRICS_OFF)
        options.set_antialias(cairo.ANTIALIAS_GRAY)
        ctx.set_font_options(options)
        ctx.select_font_face('DejaVu Sans Mono', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        cw = min(size / (self.w + 0.35), size / (self.h + 0.25) / 1.49)
        ch = cw * 1.49
        ctx.set_font_size(cw * 1.65)
        x0 = (size - self.w * cw) * 0.5
        y0 = (size - self.h * ch) * 0.5 + ch * 0.89
        for (x, y), (s, c) in self.cells.items():
            ctx.set_source_rgb(*(v / 255 for v in c))
            ctx.move_to(x0 + cw * x, y0 + ch * y)
            ctx.show_text(s)
        canvas.flush()
        return canvas


def app(pix, size, name=''):
    if 18 <= size <= 24 and name.lower() in MARKS:
        return mark(name.lower())
    from gi.repository import GdkPixbuf

    n = (
        32
        if size >= 192
        else 24
        if size >= 128
        else 19
        if size >= 88
        else 15
        if size >= 64
        else 11
        if size >= 40
        else max(3, size // 3)
    )
    m = round(n / 1.49) if size > 32 else max(3, size // 4)
    q = Grid(n, m)
    scale = min(n / pix.get_width(), m * 1.49 / pix.get_height())
    w, h = max(1, round(pix.get_width() * scale)), max(1, round(pix.get_height() * scale / 1.49))
    src = pix.scale_simple(w * 3, h * 3, GdkPixbuf.InterpType.BILINEAR)
    if not src.get_has_alpha():
        src = src.add_alpha(False, 0, 0, 0)
    data = src.get_pixels()
    stride = src.get_rowstride()
    dark = not any(
        max(data[i : i + 3]) >= 55 and data[i + 3] > 120
        for row in range(0, h * 3 * stride, stride)
        for i in range(row, row + w * 12, 4)
    )
    for y in range(h):
        for x in range(w):
            idx = (3 * y) * stride + 12 * x
            tile = [data[k : k + 4] for k in (idx + i * 4 + j * stride for i in range(3) for j in range(3))]
            a = sum(t[3] for t in tile)
            if a < 390:
                continue
            avg = tuple(sum(t[i] * t[3] for t in tile) // a for i in range(3))
            mid = tile[4]
            c = blend(avg, mid, 0.42) if mid[3] > 175 else avg
            if dark:
                c = WHITE
            lum = (c[0] * 3 + c[1] * 6 + c[2]) / 10
            p = (x * 47 + y * 19 + x * y * 13) % 23
            light = max(c)
            if light < 52 and lum < 38:
                continue
            k = (0.48 * lum + 0.52 * light) / 255
            if a < 1300:
                g = (
                    '.'
                    if a < 740
                    else ('/' if tile[6][3] + tile[2][3] > tile[0][3] + tile[8][3] else chr(92))
                )
            elif k < 0.28:
                g = ':.-+'[p % 4]
            elif k < 0.47:
                g = 'o+x=*'[p % 5]
            elif k < 0.70:
                g = 'x%*XO+'[p % 6]
            elif k < 0.89:
                g = '#M%&8'[p % 5]
            else:
                g = '@#MW'[p % 4]
            if n <= 11 and a >= 1100:
                g = 'M#@'[p % 3] if lum > 62 else 'x'
            color = tuple(min(255, int((v * 1.22 + 16) * (1 if a > 1450 else 0.9))) for v in c)
            if a >= 1150 and n >= 11:
                if max(c) - min(c) < 42 and lum > 180:
                    g = '@M#'[p % 3]
                    color = WHITE
                elif lum < 52 and max(c) < 110:
                    continue
                elif max(c) - min(c) > 52:
                    if c[2] > c[0] and c[2] > c[1] and c[1] > 55:
                        g = ':+=x*'[p % 5]
                        color = tuple(min(255, round(v * 1.10)) for v in c)
                    elif c[0] > c[1] * 1.55:
                        g = '*+x#'[p % 4]
                        color = (255, min(c[1] + 8, 170), min(c[2] + 20, 130))
                    elif c[1] > c[0] * 1.3 and c[1] > c[2]:
                        g = 'x+#%'[p % 4] if lum >= 110 else ':'
                        if name == 'whatsapp':
                            g = '+=*:'[p % 4]
            if name == 'spotify' and lum < 102 and a >= 1300:
                continue
            if name == 'code' and lum > 50 and a > 1300:
                g = '*#%M'[p % 4]
                color = tuple(min(255, int(v * 1.22 + 12)) for v in color)
            q.put(x + (n - w) // 2, y + (m - h) // 2, g, color)
    if not q.cells:
        raise ValueError('empty icon')
    return q


SIGNS = {
    'folder': ['>>       ', '  >>     ', '    >>   ', '  >>     ', '>>  _____'],
    'folder-download': ['   |#|   ', '   |#|   ', ' \\ |#| / ', '  \\ V /  ', '   \\_/   '],
    'folder-pictures': ['      (*)', '   /\\    ', '  /##\\ /\\', ' /####V##', '/________'],
    'folder-music': ['    /==##', '   |   ||', '   |  (##', ' (##)    ', '  ~~     '],
    'folder-videos': ['  |\\     ', '  |##\\   ', '  |####> ', '  |##/   ', '  |/     '],
    'folder-documents': ['+-------+', '| ===== |', '| ===   |', '| ===== |', '+-------+'],
    'folder-locked': ['   /-\\   ', '  |   |  ', ' /#####\\ ', ' |##o##| ', ' +=====+ '],
    'folder-favorites': ['    *    ', ' --/#\\-- ', '  \\###/  ', '  /#^#\\  ', '  `   `  '],
    'user-home': ['    ^    ', '  /###\\  ', ' /=====\\ ', ' |#| |#| ', ' +=====+ '],
    'folder-templates': ['  /  /  \\', ' /  /    >', '<  /    /', ' \\/    / '],
    'user-trash': ['   ___   ', ' ======= ', ' |/|/|/| ', ' |/|/|/| ', '  -----  '],
    'folder-open': ['         ', '   ../   '],
    'user-desktop': ['+-------+', '|  >_   |', '+-------+', '   | |   ', '  =====  '],
}

TYPE = {
    'A': '27255',
    'B': '65656',
    'C': '34443',
    'D': '65556',
    'E': '74647',
    'F': '74644',
    'G': '34553',
    'H': '55755',
    'I': '72227',
    'J': '71152',
    'K': '55655',
    'L': '44447',
    'M': '57755',
    'N': '57775',
    'O': '25552',
    'P': '65644',
    'Q': '25573',
    'R': '65655',
    'S': '34216',
    'T': '72222',
    'U': '55557',
    'V': '55552',
    'W': '55775',
    'X': '55255',
    'Y': '55222',
    'Z': '71247',
    '3': '71216',
    '4': '55711',
    '>': '42124',
    '<': '12421',
    '/': '11244',
    '_': '00007',
    '|': '22222',
    '{': '32423',
    '}': '62126',
    ':': '02020',
    '.': '00002',
    '~': '00360',
    '(': '24442',
    ')': '21112',
    '@': '25743',
    '-': '00700',
    '?': '61202',
}

TYPE.update({'^': '25000', '[': '64446', ']': '31113', '*': '05250', '#': '57575', '=': '07070'})
MICRO.update({'a': (3, 7, 5), 'v': (5, 5, 2), '^': (2, 5, 0), '[': (6, 4, 6), ']': (3, 1, 3)})
for symbol, rows in TYPE.items():
    MICRO.setdefault(symbol, tuple(int(rows[y]) for y in (0, 2, 4)))


def wordmark(q, word, y, c):
    if len(word) <= 3 and word.isalnum():
        for j in range(5):
            bits = []
            for ch in word.upper():
                r = int(TYPE.get(ch, '61202')[j])
                row = ''.join(('#' if j in (0, 4) else 'M') if r & bit else ' ' for bit in (4, 2, 1))
                if ch == 'M':
                    row = ['#   #', 'MM MM', 'M M M', 'M   M', '#   #'][j]
                elif ch == 'N':
                    row = ['#   #', 'MM  M', 'M M M', 'M  MM', '#   #'][j]
                else:
                    row = row[0] + row[1] * 3 + row[2]
                if ch == 'I':
                    row = ['#####', '  M  ', '  M  ', '  M  ', '#####'][j]
                if ch == 'Z':
                    row = ['#####', '   M ', '  M  ', ' M   ', '#####'][j]
                if ch == 'Y':
                    row = ['#   #', ' M M ', '  M  ', '  M  ', '  #  '][j]
                if ch in ('P', 'D', 'G', '3', 'F', '4'):
                    row = row.replace('MMM', '###')
                bits.append(row)
            q.center(y + j, ' '.join(bits), blend(c, WHITE, 0.76 - 0.07 * j))
        return
    for j in range(5):
        s = ' '.join(
            ''.join(
                ('#' if j in (0, 4) else 'M') if int(TYPE.get(g, '61202')[j]) & bit else ' '
                for bit in (4, 2, 1)
            )
            for g in word.upper()
        )
        q.center(y + j, s, blend(c, WHITE, 0.76 - 0.07 * j))


def file_grid(name, colour, word, folder, size):
    c = rgb(colour)
    hi = blend(c, WHITE, 0.50)
    dim = blend(c, (14, 20, 34), 0.58)
    if size < 33:
        w, h = size // 3, size // 4
        q = Grid(w, h)
        q.center(0, '/=' + '_' * (w - 2) if folder else '+' + '-' * (w - 2) + chr(92), hi)
        for j in range(1, h - 1):
            q.center(j, '|' + ' ' * (w - 2) + '|', c)
        q.center(h - 1, '+' + '=' * (w - 2) + '+', c)
        q.center(h // 2, word[: w - 2], WHITE)
        return q
    if size < 88:
        q = Grid(11, 7)
        if folder:
            q.put(0, 0, ' ___', hi)
            q.put(0, 1, '/   |_____', c)
            q.put(0, 2, '|/=======/', hi)
            for i in range(3, 6):
                q.put(0, i, '|        |', c)
            q.put(0, 6, '+========+', c)
        else:
            q.put(1, 0, '+=====\\', hi)
            q.put(1, 1, '|     |_\\', c)
            for i in range(2, 6):
                q.put(1, i, '|       |', c)
            q.put(1, 6, '+=======+', c)
        q.center(4 if folder else 3, word, WHITE)
        return q
    q = Grid(27, 17)
    if folder:
        q.put(1, 1, '.--------.', hi)
        q.put(0, 2, '/##########\\____________', c)
        q.put(0, 3, '|%%:::::::::::::::::::::|', dim)
        q.put(0, 4, '|%   ____________________', hi)
        q.put(0, 5, '|% /######################/', c)
        for y in range(6, 15):
            d = (y - 6) // 3
            q.put(0, y, '|', dim)
            q.put(3 - d, y, '/' if (y - 6) % 3 == 0 else '|', hi)
            q.put(25 - d, y, '/' if (y - 6) % 3 == 0 else '|', c)
            q.put(4 - d, y, ':', dim)
            q.put(24 - d, y, ':', dim)
        q.put(0, 15, '+======================/', c)
        q.put(1, 16, '.....................', dim)
        if name in SIGNS:
            for j, s in enumerate(SIGNS[name]):
                q.center(8 + j, s, blend(c, WHITE, 0.75 - j * 0.07))
        else:
            wordmark(q, word, 8, c)
    else:
        q.put(3, 0, '.==============.', hi)
        for y in range(1, 16):
            q.put(3, y, '|', c)
            q.put(4, y, ':', dim)
            if y > 3:
                q.put(23, y, '|', c)
        for i in range(4):
            q.put(18, 1 + i, '|' + ':' * i + chr(92), hi)
        q.put(18, 4, '+===\\', hi)
        q.put(6, 2, '+-----', c)
        q.put(6, 3, ':::::::', dim)
        q.put(6, 5, '---------------', dim)
        wordmark(q, word, 7, c)
        q.put(6, 13, '===============', dim)
        q.put(6, 14, '####  ==  ::', c)
        q.put(3, 16, '+===================+', hi)
    return q
