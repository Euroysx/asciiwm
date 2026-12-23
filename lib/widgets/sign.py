#!/usr/bin/python3
"""Signs: big names on the canvas floor, readable from far out like towns on a map.

One process shows every sign in signs.json and follows the file, so
`awm sign` only edits it. Drag a sign with Alt + left button; click it to fly
to the windows around it.
"""
import fcntl
import os
from pathlib import Path
import signal
import subprocess as sp
import sys

from kit import ASCII, Gdk, GLib, Gtk, ROOT, chars, dl, guard

guard('sign')
lock = (dl.runtime() / 'awm' / 'sign.lock')
lock.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
held = lock.open('a+')
try:
    fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
except OSError:
    sys.exit(0)  # the running one follows the file

GLib.set_prgname('awm-sign')
Gtk.init()
css = Gtk.CssProvider()
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
loop = GLib.MainLoop()
shown = {}      # id -> window
placed = set()  # ids the compositor has put where the file says
stamp = None


def style(signs):
    rules = ['window { background: transparent; }',
             '.sign { font-weight: 800; letter-spacing: .06em; padding: 0 .2em; }',
             '.bar { border-radius: 99px; }']
    for s in signs:
        rules.append(f".s{s['id']} {{ color: {s['color']}; font-size: {s['size']}px; }}"
                     f".b{s['id']} {{ background: {s['color']}; min-height: {max(4, s['size'] // 16)}px; }}")
    css.load_from_string('\n'.join(rules))


def make(s):
    win = Gtk.Window(title='AsciiWm sign · ' + s['text'], decorated=False, resizable=False)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    if ASCII:
        box.append(chars.Sign(s['text'], s['size'], s['color']))
    else:
        box.append(Gtk.Label(label=s['text'], css_classes=['sign', f"s{s['id']}"]))
        box.append(Gtk.Box(css_classes=['bar', f"b{s['id']}"], margin_start=s['size'] // 5, margin_end=s['size'] // 5))
    click = Gtk.GestureClick()
    click.connect('released', lambda *_: sp.Popen([str(ROOT / 'awm'), 'sign', 'go', str(s['id'])],
                                                  stdin=sp.DEVNULL, stdout=sp.DEVNULL, start_new_session=True))
    box.add_controller(click)
    win.set_child(box)
    win.set_cursor_from_name('pointer')
    win.present()
    return win


def on_canvas():
    """Our windows by sign id. Two signs may share a text, so pair them in the order they opened."""
    mine = sorted((w for w in dl.windows() if w.get('app_id') == 'awm-sign' and w.get('pid') == os.getpid()),
                  key=lambda w: w['id'])
    out = {}
    for sid, win in shown.items():
        match = next((w for w in mine if w.get('title') == win.get_title()), None)
        if match:
            mine.remove(match)
            out[sid] = match
    return out


def follow():
    """Apply edits of the file, and write back where a sign was dragged to."""
    global stamp
    path = dl.signs_path()
    now = path.stat().st_mtime_ns if path.exists() else 0
    signs = {s['id']: s for s in dl.signs()}
    if now != stamp:
        stamp = now
        style(signs.values())
        for sid in [i for i in shown if i not in signs or shown[i].get_title() != 'AsciiWm sign · ' + signs[i]['text']]:
            shown.pop(sid).destroy()
            placed.discard(sid)
        for sid, s in signs.items():
            if sid not in shown:
                shown[sid] = make(s)
        if not shown:
            loop.quit()
            return False
    live = on_canvas()
    moved = False
    for sid, w in live.items():
        s = signs.get(sid)
        if not s:
            continue
        x, y = map(round, w['position'])
        if sid not in placed:
            if [x, y] == [s['x'], s['y']]:
                placed.add(sid)
            else:
                dl.canvas_msg('move', '--id', str(w['id']), str(s['x']), str(s['y']))
        elif abs(x - s['x']) > 1 or abs(y - s['y']) > 1:
            s['x'], s['y'] = x, y
            moved = True
    if moved:
        dl.save_signs(list(signs.values()))
        stamp = path.stat().st_mtime_ns
    GLib.timeout_add(1500 if len(placed) == len(shown) else 120, follow)
    return False


signal.signal(signal.SIGTERM, lambda *_: loop.quit())
follow()
if shown:
    loop.run()
