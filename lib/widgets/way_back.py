"""Where you were before the bar took you to a window, and the way back once that window closes.

The bar tells when something is clicked and passes on every state. `awm center --id` writes down which window
it flew to. Nothing here polls, and the view stays put when you have moved on by yourself meanwhile."""
import json
import os
import time
from pathlib import Path

import awmlib as dl

CLICK, FLIGHT, NEAR = 90, 3, 80


def note():
    return Path(os.environ.get('XDG_RUNTIME_DIR') or f'/run/user/{os.getuid()}') / 'awm' / 'flown.json'


def flown(wid):
    """Called for every flight of the bar, before it starts."""
    rows = dl.read_json(note(), [])
    rows = rows if isinstance(rows, list) else []
    note().parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    dl.write_json(note(), [*rows[-7:], [int(wid), time.time()]])


def spot(st):
    """The view as it is, and the window in use if it can be seen."""
    used = next((w for w in st.get('windows', []) if w.get('is_focused')), None)
    return dict(camera=list(dl.camera(st)), zoom=dl.zoom(st), window=used['id'] if used and seen(used, st) else None)


def seen(win, st):
    (wide, high), (cx, cy), z = dl.viewport(st), dl.camera(st), dl.zoom(st)
    x, y = win['position']
    return abs(x - cx) < wide / 2 / z and abs(y - cy) < high / 2 / z


class Way:
    def __init__(self):
        self.clicks, self.trips, self.read, self.home, self.st = [], {}, time.time(), None, {}

    def leave(self):
        """Something on the bar was clicked that may open a window."""
        now = time.time()
        place = spot(self.st)
        if self.home and now - self.home[1] < 1.2:
            place = self.home[0]
        over = next((wid for wid, t in reversed(self.trips.items()) if t['there']), None)
        self.clicks = [c for c in self.clicks if now - c['time'] < CLICK][-7:] + [dict(time=now, place=place, over=over)]

    def arrivals(self, now):
        self.clicks = [c for c in self.clicks if now - c['time'] < CLICK]
        if not self.clicks:
            return
        rows = dl.read_json(note(), [])
        for row in rows if isinstance(rows, list) else []:
            if not (isinstance(row, list) and len(row) == 2) or row[1] <= self.read:
                continue
            wid, self.read = row
            click = next((c for c in reversed(self.clicks) if c['time'] <= self.read), None)
            if not click:
                continue
            self.clicks.remove(click)
            if click['over'] == wid and wid in self.trips:
                continue
            self.trips.pop(wid, None)
            self.trips[wid] = dict(place=click['place'], over=click['over'], start=now, zoom=0, there=True, met=False)

    def look(self, st):
        """Takes a new state. Returns the place to go back to when a window you were taken to has closed."""
        now, self.st = time.time(), st
        self.arrivals(now)
        if not self.trips:
            return None
        windows = {w['id']: w for w in st.get('windows', [])}
        aside = {w['id'] for w in (st.get('pinned') or []) + (st.get('fullscreen') or [])}
        back = None
        for wid in list(self.trips):
            trip, win = self.trips[wid], windows.get(wid)
            if win:
                trip['met'] = True
                self.watch(trip, win, st, now)
            elif wid not in aside and (trip['met'] or now - trip['start'] > FLIGHT):
                del self.trips[wid]
                for other in (*self.trips.values(), *self.clicks):
                    if other['over'] == wid:
                        other['place'], other['over'] = trip['place'], trip['over']
                if trip['there'] and trip['met']:
                    back = trip['place']
        if back:
            self.home = back, now
        return back

    @staticmethod
    def watch(trip, win, st, now):
        """Are you still at the window? Until the flight has landed the answer is yes."""
        (cx, cy), z, (x, y) = dl.camera(st), dl.zoom(st), win['position']
        if not trip['zoom']:
            if abs(x - cx) * z < NEAR and abs(y - cy) * z < NEAR and z > .2:
                trip['zoom'] = min(z, 1)
            elif now - trip['start'] < FLIGHT:
                return
            else:
                trip['zoom'] = 1
        trip['zoom'] = max(trip['zoom'], min(z, 1)) if seen(win, st) else trip['zoom']
        trip['there'] = seen(win, st) and z >= trip['zoom'] / 2


def go(place, st):
    """One flight back: the last camera request wins, and the window you used gets the keyboard again."""
    used = place['window'] if any(w['id'] == place['window'] for w in st.get('windows', [])) else None
    if used is not None:
        dl.canvas_msg('focus', '--id', str(used))
    dl.canvas_msg('zoom', f"{place['zoom']:.4f}")
    dl.canvas_msg('camera', *(f'{v:.2f}' for v in place['camera']))
    if used is not None:
        dl.canvas_msg('focus', '--id', str(used))
