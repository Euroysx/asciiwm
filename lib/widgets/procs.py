#!/usr/bin/python3
"""Busiest processes. Asks a process to quit after a second click; never forces it."""
import time

from kit import Card, GLib, Gtk, Poll, buttons, clipped, dl, empty, label, row, scrolling
import lang
from gadgets import busiest, end_process, processes

card = Card('procs', 'AWM   /   SYSTEM', 'Processes', dl.WIDGET_SIZES['procs'], close_escape=True)
mode, armed, last, rows = 'cpu', None, (0, {}), []


def switch(name):
    global mode
    mode = name
    for tab, key in zip(tabs, ('cpu', 'memory')):
        (tab.add_css_class if key == mode else tab.remove_css_class)('primary')
    poll.tick(lambda: True)


bar, tabs = buttons(('By CPU', lambda: switch('cpu')), ('By memory', lambda: switch('memory')))
card.body.append(bar)
search = Gtk.Entry(placeholder_text='Filter by name')
card.body.append(search)
items = scrolling(card)
status = clipped('Measuring…', 'small')
card.body.append(status)


def end(key, name):
    global armed
    if not armed or armed[0] != key or time.monotonic() > armed[1]:
        armed = key, time.monotonic() + 4
        status.set_text(f'Click again to end {name}. Unsaved work in it is lost.')
        render()
        return
    armed = None

    def finish(ok):
        status.set_text(f'Asked {name} to quit' if ok else f'{name} could not be ended')
    poll.tick(lambda: GLib.idle_add(finish, end_process(key)) and True)


def size(n):
    return f'{n/2**30:.1f} GB' if n >= 2**30 else f'{n/2**20:.0f} MB'


def render(*_):
    empty(items)
    query = search.get_text().casefold().strip()
    for key, name, cpu, mem, safe in [r for r in rows if query in r[1].casefold()][:16]:
        line = row(8)
        line.set_size_request(-1, 30)
        title = clipped(lang.own(name))
        title.set_tooltip_text(f'{name} · pid {key[0]}')
        line.append(title)
        for text, width in ((f'{cpu:.0f}%', 5), (size(mem), 7)):
            value = label(text, 'small', 1)
            value.set_width_chars(width)
            line.append(value)
        if safe:
            pill = label('kept', 'pill', .5)
            pill.add_css_class('closed')
            pill.set_tooltip_text('Part of the desktop or a Windows program, so it cannot be ended here')
            pill.set_size_request(54, -1)
            line.append(pill)
        else:
            sure = armed and armed[0] == key and time.monotonic() < armed[1]
            b = Gtk.Button(label='Sure?' if sure else 'End', css_classes=['primary'] if sure else [])
            b.set_size_request(54, -1)
            b.connect('clicked', lambda _, k=key, n=name: end(k, n))
            line.append(b)
        items.append(line)


def read():
    global last
    then, before = last
    now, found = time.monotonic(), processes()
    last = now, found
    return busiest(before, found, now - then if before else 0, mode)


def draw(data, asked):
    global rows
    waiting = armed and time.monotonic() < armed[1]
    # Rows must not move under the pointer: the next click could hit another process.
    if rows and not asked and (waiting or hover.contains_pointer()):
        if not waiting:
            status.set_text('Paused while the pointer is over the list')
        return
    rows = data
    if not waiting and not asked:
        status.set_text(f'{len(rows)} of your processes · 100% is one core')
    render()


hover = Gtk.EventControllerMotion()
items.get_ancestor(Gtk.ScrolledWindow).add_controller(hover)
tabs[0].add_css_class('primary')
search.connect('changed', render)
poll = Poll(2, read, draw)
card.present(GLib.MainLoop())
