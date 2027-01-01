"""Ways to lay out windows: (x, y, width, height) as parts of the room they share, y downwards.

Only numbers, so the view that draws a layout and the code that applies it cannot disagree. The first place
of every layout belongs to the main window.
"""
import math

LEAST = 640, 400
GAP = 14


def rows(counts):
    """One row for each count, every row as wide as the room."""
    high = 1 / len(counts)
    return [(c / n, r * high, 1 / n, high) for r, n in enumerate(counts) for c in range(n)]


def even(n, lines):
    return [n // lines + (i < n % lines) for i in range(lines)]


def best(n, aspect):
    """The rows whose cells come closest to the shape of a window."""
    def strain(lines):
        return max(abs(math.log(aspect * lines / c / 1.6)) for c in even(n, lines))
    return even(n, min(range(1, n + 1), key=strain))


def into(part, rects):
    x, y, w, h = part
    return [(x + a*w, y + b*h, c*w, d*h) for a, b, c, d in rects]


def pattern(counts, n):
    """Fill rows of these lengths in turn. What is left over goes into more blocks of the same kind."""
    room, blocks = sum(counts), []
    for at in range(0, n, room):
        left, lines = min(room, n - at), []
        for count in counts:
            if left:
                lines.append(min(count, left))
                left -= lines[-1]
        blocks.append(rows(lines))
    across = math.ceil(math.sqrt(len(blocks)))
    parts = rows(even(len(blocks), math.ceil(len(blocks) / across)))
    return [r for part, block in zip(parts, blocks) for r in into(part, block)]


def stack(part, n, most=4):
    """n windows on top of each other in a part of the room, in more columns when there are many."""
    counts, out = even(n, math.ceil(n / most)), []
    for c, count in enumerate(counts):
        out += into(part, [(c / len(counts), r / count, 1 / len(counts), 1 / count) for r in range(count)])
    return out


def main_side(n):
    wide = .6 if n < 6 else .5
    return [(0, 0, wide, 1)] + stack((wide, 0, 1 - wide, 1), n - 1)


def stage(n):
    right, left = even(n - 1, 2)
    return [(.25, 0, .5, 1)] + stack((.75, 0, .25, 1), right) + stack((0, 0, .25, 1), left)


def spiral(n):
    x, y, w, h = 0, 0, 1, 1
    out, share = [], .42
    for i in range(n - 1):
        if i % 2:
            part = h * share
            out.append((x, y if i % 4 == 1 else y + h - part, w, part))
            y, h = y + part * (i % 4 == 1), h - part
        else:
            part = w * share
            out.append((x if i % 4 == 0 else x + w - part, y, part, h))
            x, w = x + part * (i % 4 == 0), w - part
    return out + [(x, y, w, h)]


def pyramid(n):
    lines = 1
    while (lines + 1) * (lines + 2) // 2 <= n:
        lines += 1
    counts = list(range(1, lines + 1))
    for i in range(n - sum(counts)):
        counts[-1 - i % lines] += 1
    return rows(counts)


def bricks(n, aspect):
    """Equal windows, each row half a window further in. Nothing when the rows are equally long."""
    counts = best(n, aspect)
    wide, high = 1 / counts[0], 1 / len(counts)
    return [] if counts[0] == counts[-1] else [((1 - k*wide)/2 + c*wide, r*high, wide, high) for r, k in enumerate(counts) for c in range(k)]


def apart(rects):
    return all(a[0] + a[2] <= b[0] + 1e-6 or b[0] + b[2] <= a[0] + 1e-6 or a[1] + a[3] <= b[1] + 1e-6 or b[1] + b[3] <= a[1] + 1e-6
               for i, a in enumerate(rects) for b in rects[:i])


def orbit(n):
    """The main window with the others in a ring around it, as large as they can be without touching."""
    size = .34
    while True:
        reach, spots = (1 - size) / 2, [(.5, .5)]
        for i in range(n - 1):
            turn = 2 * math.pi * i / (n - 1) - math.pi / 2
            spots.append((.5 + reach * math.cos(turn), .5 + reach * math.sin(turn)))
        out = [(x - size/2, y - size/2, size, size) for x, y in spots]
        if apart(out):
            return out
        size -= .004


def options(n, aspect):
    """[(name, places)] for n windows, the best fit first. Layouts that come out the same are listed once."""
    if n < 2:
        return [('Best fit', rows([1]))] * n
    found = [('Columns', rows([n]), n <= 8), ('Rows', rows([1] * n), n <= 5),
             ('2 × 2', pattern([2, 2], n), n > 2), ('3 × 3', pattern([3, 3, 3], n), n > 3),
             ('4 × 4', pattern([4] * 4, n), n > 4), ('4 × 2 × 2', pattern([4, 2, 2], n), n > 4),
             ('Main and side', main_side(n) if n > 1 else [], True), ('Center stage', stage(n) if n > 2 else [], True),
             ('Spiral', spiral(n), 3 < n < 10), ('Pyramid', pyramid(n), 2 < n < 16),
             ('Bricks', bricks(n, aspect), n < 21), ('Orbit', orbit(n) if 3 < n < 10 else [], True)]
    found = [(name, places) for name, places, fits in found if fits and places]
    first, seen, out = rows(best(n, aspect)), set(), []
    found.sort(key=lambda f: alike(f[1]) != alike(first))
    if alike(found[0][1]) != alike(first):
        found.insert(0, ('Best fit', first))
    for name, places in found:
        if alike(places) not in seen:
            seen.add(alike(places))
            out.append((name, places))
    return out


def alike(places):
    return tuple(tuple(round(v, 3) for v in p) for p in places)


def plan(places, view, bar, least=1.0):
    """(zoom, aside, [(dx, dy, width, height)]): where the windows go around the middle of the arrangement, y upwards.

    At 100% a crowd would get tiny windows. The canvas has no edge, so the layout grows until each window has
    LEAST, and the view steps back to show it whole. aside: how far the view aims from the middle, for the bar."""
    left, top, right, bottom = bar
    wide, high = view[0] - left - right, view[1] - top - bottom
    grow = max([least] + [max((LEAST[0]) / (w*wide - GAP), LEAST[1] / (h*high - GAP)) for _, _, w, h in places])
    out = [((x + w/2 - .5) * wide * grow, (.5 - y - h/2) * high * grow,
            round((w*wide - GAP) * grow), round((h*high - GAP) * grow)) for x, y, w, h in places]
    return 1 / grow, ((right - left) / 2 * grow, (top - bottom) / 2 * grow), out
