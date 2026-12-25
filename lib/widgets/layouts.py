#!/usr/bin/python3
"""Places (camera and zoom) and layouts (where your windows are), saved by name."""
import subprocess
import time

from kit import Card, GLib, Gtk, ROOT, buttons, clipped, dl, empty, label, row, scrolling, task
import lang

card = Card('layouts', 'AWM   /   CANVAS', 'Places and layouts', dl.WIDGET_SIZES['layouts'], close_escape=True)
FOLDER = ROOT / 'layouts'
armed = None
name = Gtk.Entry(placeholder_text='Name, or leave empty', max_length=32)
card.body.append(name)


def awm(*args):
    return subprocess.run([str(ROOT / 'awm'), 'layout', *args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, timeout=120)


def chosen(kind, taken):
    typed = ' '.join(name.get_text().split())
    name.set_text('')
    return typed or next(f'{kind} {i}' for i in range(1, 999) if f'{kind} {i}' not in taken)


def save_view():
    st, items = dl.state(), dl.places()
    if not st:
        status.set_text('AsciiWm did not answer')
        return
    title = chosen('View', items)
    items[title] = {'camera': [round(v) for v in dl.camera(st)], 'zoom': round(dl.zoom(st), 4)}
    dl.save_places(items)
    status.set_text(f'Saved the view as {title}')
    render()


def save_windows():
    title = chosen('Layout', {p.stem.replace('-', ' ') for p in FOLDER.glob('*.json')})

    def done(result):
        ok = result and not result.returncode
        status.set_text(f'Saved your windows as {title}' if ok else 'Could not save the layout')
        render()
    task(lambda: awm('save', title), done)


def go(place):
    x, y = place['camera']
    dl.canvas_msg('camera', str(x), str(y))
    dl.canvas_msg('zoom', str(place['zoom']))


def load(path):
    status.set_text('Placing your windows…')

    def done(result):
        text = result.stdout if result else ''
        end = [line for line in text.splitlines() if line.startswith('loaded')]
        kept = text.count('left alone')
        status.set_text((end[0].split(': ')[-1].capitalize() if end else 'Could not load the layout') +
                        (f' · {kept} left alone' if kept else ''))
    task(lambda: awm('load', path.stem), done)


def remove(key, action):
    global armed
    if armed and armed[0] == key and time.monotonic() < armed[1]:
        armed = None
        action()
        status.set_text('Deleted')
    else:
        armed = key, time.monotonic() + 4
        status.set_text('Click ✕ again to delete it')
    render()


def forget(title):
    items = dl.places()
    items.pop(title, None)
    dl.save_places(items)


def entry(title, note, verb, action, key, delete):
    line = row(8)
    text = clipped(lang.own(title))
    text.set_tooltip_text(lang.own(title))
    line.append(text)
    line.append(label(note, 'small', 1))
    b = Gtk.Button(label=verb)
    b.connect('clicked', lambda _: action())
    line.append(b)
    x = Gtk.Button(label='✕', css_classes=['primary' if armed and armed[0] == key else 'ghost'], tooltip_text='Delete')
    x.connect('clicked', lambda _: remove(key, delete))
    line.append(x)
    items.append(line)


def render():
    empty(items)
    views = dl.places()
    for title, place in views.items():
        entry(title, f'{place["zoom"]*100:.0f}%', 'Go', lambda p=place: go(p), ('view', title),
              lambda t=title: forget(t))
    files = sorted(FOLDER.glob('*.json')) if FOLDER.is_dir() else []
    for path in files:
        doc = dl.read_json(path, {}) or {}
        n = len([w for w in doc.get('windows', []) if dl.is_app(w)])
        entry(path.stem.replace('-', ' '), f'{n} window' + 's'*(n != 1), 'Restore', lambda p=path: load(p),
              ('layout', path.stem), lambda p=path: p.unlink(missing_ok=True))
    if not views and not files:
        items.append(label('A view remembers where you are looking.\nA layout remembers where your windows are.', 'dim', wrap=True))


bar, _ = buttons(('Save this view', save_view), ('Save my windows', save_windows))
card.body.append(bar)
items = scrolling(card)
status = clipped('Windows programs (.exe) are never moved', 'small')
card.body.append(status)
name.connect('activate', lambda _: save_view())
render()
card.present(GLib.MainLoop())
