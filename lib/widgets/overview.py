"""The arrangement chosen with Alt+Shift+A stays known, so Alt+W can bring it back.

Alt+C twice, maximizing and filling only borrow a window: their sizes are written down as `given`. Any other size
was chosen by hand, and then the window keeps the place and size it has.
"""
from contextlib import contextmanager
import fcntl
from pathlib import Path
import sys
import time
import tomllib

import awmlib as dl

SLACK = 40


def note():
    return dl.runtime() / 'awm/formed.json'


@contextmanager
def memory():
    """What is known, or None. What is left in it is kept."""
    note().parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with open(note().with_suffix('.lock'), 'a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        kept = dl.read_json(note(), None)
        kept = kept if isinstance(kept, dict) and kept.get('windows') else None
        yield kept
        if kept:
            dl.write_json(note(), kept)


def forget():
    note().unlink(missing_ok=True)


def formed(wins, view):
    """The windows as they stand now are the arrangement, seen best from this view: x, y, zoom."""
    dl.write_json(note(), {'view': list(view), 'back': None, 'windows': [
        {**{k: w.get(k) for k in ('id', 'pid', 'app_id', 'position', 'size')}, 'given': [], 'hand': False} for w in wins]})


def near(a, b, by=2):
    return all(abs(x - y) <= by for x, y in zip(a, b))


def entry_of(kept, win):
    return next((e for e in (kept or {}).get('windows', []) if all(e.get(k) == win.get(k) for k in ('id', 'pid', 'app_id'))), None)


def judge(entry, win):
    """Whether the window only has a borrowed size. One resized by hand gets its new place written down."""
    size = win['size']
    if near(size, entry['size']):
        if entry['hand']:
            entry['position'] = win['position']
        return False
    if win.get('mode', 'Normal') != 'Normal':
        return True
    asked = entry.get('asked')
    if any(near(size, g) for g in entry['given']) or asked and all(-2 <= b - a <= SLACK for a, b in zip(size, asked)):
        return True
    entry.update(position=win['position'], size=size, hand=True, given=[], asked=None)
    return False


def borrowed(kept, entry, win):
    """The same, and a size made by hand also replaces the one the next Alt+W would have gone back to."""
    before = entry['size']
    loose = judge(entry, win)
    if entry['size'] != before and kept.get('back'):
        kept['back']['windows'] = [b for b in kept['back']['windows'] if b[0] != entry['id']]
    return loose


def lend(entry, size):
    entry['given'] = [*(g for g in entry['given'] if g != list(size)), list(size)][-6:]


def give(win, size):
    """A shortcut is about to give this window a size that is not its own."""
    if not note().is_file():
        return
    with memory() as kept:
        entry = entry_of(kept, win)
        if entry:
            borrowed(kept, entry, win)
            if not near(size, entry['size']):
                lend(entry, size)
                entry['asked'] = list(size)


def got(wid, size):
    """The size the app really took."""
    if not note().is_file():
        return
    with memory() as kept:
        for entry in (kept or {}).get('windows', []):
            if str(entry['id']) == str(wid) and entry.get('asked'):
                entry['asked'] = None
                if not near(size, entry['size']):
                    lend(entry, size)


def view_of(boxes, formation, view, bar, pad, least):
    """(x, y, zoom) that shows every (x, y, width, height): the arrangement's own view if all are in it."""
    left, top, right, bottom = bar
    (wide, high), (x, y, z) = view, formation
    if all(bx - w/2 >= x - (wide/2 - left)/z - SLACK and bx + w/2 <= x + (wide/2 - right)/z + SLACK and
           by - h/2 >= y - (high/2 - bottom)/z - SLACK and by + h/2 <= y + (high/2 - top)/z + SLACK for bx, by, w, h in boxes):
        return x, y, z
    x0, x1 = min(b[0] - b[2]/2 for b in boxes), max(b[0] + b[2]/2 for b in boxes)
    y0, y1 = min(b[1] - b[3]/2 for b in boxes), max(b[1] + b[3]/2 for b in boxes)
    z = max(least, min(1, (wide - left - right - 2*pad) / (x1 - x0), (high - top - bottom - 2*pad) / (y1 - y0)))
    return (x0 + x1)/2 + (right - left)/2/z, (y0 + y1)/2 + (top - bottom)/2/z, z


def zoom_rules():
    try:
        rules = tomllib.loads((dl.root() / 'config.toml').read_text()).get('zoom', {})
    except (OSError, ValueError):
        rules = {}
    low = rules.get('min')
    return float(rules.get('fit_padding', 60)), float(low) if isinstance(low, (int, float)) else .001


def travel(line, goals, now, goal, used, stop):
    """Bring windows to their places and sizes while the view flies to its own. The window in use stays in use,
    or the one that slides under a resting mouse would take the next shortcut."""
    from arrange import fly, glide, move, resize
    x, y, zoom = goal
    line.ask(*(resize(wid, *size) for wid, (_, size) in goals.items()))
    fly(line, zoom, x, y)
    if used:
        line.ask({'Focus': used})
        fly(line, zoom, x, y)
        line.ask({'Focus': used})
    glide(line, {wid: now[wid]['position'] for wid in goals}, {wid: spot for wid, (spot, _) in goals.items()})
    for _ in range(12):
        live = {w['id']: w for w in line.state()['windows']}
        if all(wid not in live or near(live[wid]['size'], size) for wid, (_, size) in goals.items()):
            break
        time.sleep(.03)
    line.ask(*(move(wid, *spot) for wid, (spot, _) in goals.items() if wid in live))
    if not stop():
        at = line.ask('Landing')[0]['Ok']['Landing']
        if not (near((at['x'], at['y']), (x, y)) and abs(at['zoom'] - zoom) < .003):
            fly(line, zoom, x, y)


def show_all(stop=lambda: False):
    """Alt+W. True when there was an arrangement to go by: it is back, or the view before it is."""
    if not note().is_file():
        return False
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from arrange import Line, targets
    with memory() as kept:
        if not kept:
            return False
        line = Line(dl.ipc_socket())
        st = line.state()
        if st.get('fullscreen'):
            line.ask({'Camera': list(dl.camera(st))})
            time.sleep(.2)
            st = line.state()
        live = [(w, e) for w in targets(st)[0] if (e := entry_of(kept, w))]
        if not live:
            kept.clear()
            forget()
            return False
        loose = {w['id'] for w, e in live if borrowed(kept, e, w)}
        now = {w['id']: w for w in st['windows']}
        home = {w['id']: (e['position'], e['size']) for w, e in live}
        boxes = [(*home[i][0], *home[i][1]) if i in home else (*w['position'], *w['size'])
                 for i, w in now.items() if not w.get('is_widget')]
        goal = view_of(boxes, kept['view'], dl.viewport(st), dl.bar_room(st), *zoom_rules())
        at = line.ask('Landing')[0]['Ok']['Landing']
        here = near((at['x'], at['y']), goal[:2], 2 / goal[2]) and abs(at['zoom'] - goal[2]) < .005
        used = next((w['id'] for w in st['windows'] if w.get('is_focused')), None)
        astray = {i: home[i] for i in home if i in loose or not near(now[i]['position'], home[i][0])}
        back = kept.get('back')
        if here and not astray:
            kept['back'] = None
            if not back:
                return True
            goal, goals = back['view'], {i: (p, s) for i, p, s in back['windows'] if i in home}
            used = back['used'] if back['used'] in now else used
        else:
            goals = astray
            if not here:
                kept['back'] = {'view': [at['x'], at['y'], at['zoom']], 'used': used,
                                'windows': [[i, now[i]['position'], now[i]['size']] for i in astray if i in loose]}
            for w, e in live:
                if w['id'] in loose:
                    lend(e, w['size'])
    travel(line, goals, now, goal, used, stop)
    st = line.state()
    if used and not stop() and not any(w['id'] == used and w.get('is_focused') for w in st['windows']):
        line.ask({'Focus': used})
        at = line.ask('Landing')[0]['Ok']['Landing']
        if abs(at['zoom'] - goal[2]) > .003 or not near((at['x'], at['y']), goal[:2]):
            line.ask({'Zoom': round(goal[2], 4)}, {'Camera': list(goal[:2])})
    return True


if __name__ == '__main__':
    sys.exit('Run awm fit --all')
