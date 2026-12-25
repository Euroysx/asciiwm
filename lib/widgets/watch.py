#!/usr/bin/python3
"""Output of your own status commands, refreshed on a timer. Commands come from watch.json."""
import json
import time

from kit import Card, GLib, Gtk, buttons, clipped, dl, empty, task
import lang
from gadgets import WATCH_SAMPLE, run_watch, watch_file, watches

card = Card('watch', 'AWM   /   YOUR COMMANDS', 'Watch', dl.WIDGET_SIZES['watch'], resizable=True, close_escape=True)
entries, current, stamp, due, busy = [], 0, None, 0, False
tabs = Gtk.Box()
card.body.append(tabs)
view = Gtk.TextView(editable=False, cursor_visible=False, monospace=True, left_margin=10, right_margin=10,
                    top_margin=8, bottom_margin=8)
warn = view.get_buffer().create_tag('warn', foreground='#ffc27a')
panel = Gtk.ScrolledWindow(child=view, vexpand=True)
card.body.append(panel)
status = clipped('', 'small')
card.body.append(status)
create = Gtk.Button(label='Create a sample list', css_classes=['primary'], visible=False)
card.body.append(create)


def show(text):
    where = panel.get_vadjustment().get_value()
    buf = view.get_buffer()
    buf.set_text('')
    for line in text.splitlines():
        # "!!" is a common way for a status script to flag a problem.
        tags = [warn] if '!!' in line or 'ALERT' in line else []
        buf.insert_with_tags(buf.get_end_iter(), line + '\n', *tags)
    GLib.idle_add(lambda: panel.get_vadjustment().set_value(where) and False)


def select(i):
    global current, due
    current, due = i, 0
    for n, tab in enumerate(tab_buttons):
        (tab.add_css_class if n == i else tab.remove_css_class)('primary')
    view.get_buffer().set_text('')
    tick()


def reload():
    """Read watch.json again when it changes."""
    global entries, stamp, tab_buttons
    path = watch_file()
    try:
        now = path.stat().st_mtime_ns
    except OSError:
        now = 0
    if now == stamp:
        return
    stamp = now
    empty(tabs)
    entries, tab_buttons = [], []
    create.set_visible(not now)
    if not now:
        show(lang.t(f'Nothing to watch yet.\n\nList your commands in {path}'))
        status.set_text('Each one gets its own tab')
        return
    try:
        entries = watches(path.read_text())
    except (OSError, ValueError, KeyError, TypeError) as exc:
        show(lang.t(f'{path}\n\nCould not read this file: {exc}'))
        status.set_text('Fix the file and it reloads by itself')
        return
    bar, tab_buttons = buttons(*[(lang.own(name), lambda i=i: select(i)) for i, (name, _, _) in enumerate(entries)])
    bar.set_hexpand(True)
    tabs.append(bar)
    if entries:
        select(0)


def tick():
    global busy, due
    reload()
    if not entries or busy or time.monotonic() < due:
        return True
    i, version = current, stamp
    name, argv, every = entries[i]
    busy = True

    def done(result):
        global busy, due
        busy = False
        if (i, version) != (current, stamp):
            due = 0
            tick()
            return False
        due = time.monotonic() + every
        ok, text = result or (False, 'Could not run this command')
        show(text)
        status.set_text(time.strftime('%H:%M:%S') + ('' if ok else ' · the command reported an error') + f' · every {every:g} s')
        return False
    task(lambda: run_watch(argv), done)
    return True


def sample(_):
    path = watch_file()
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        path.write_text(json.dumps(WATCH_SAMPLE, indent=2) + '\n')
    tick()


tab_buttons = []
create.connect('clicked', sample)
tick()
GLib.timeout_add_seconds(1, tick)
card.present(GLib.MainLoop())
