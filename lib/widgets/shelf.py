#!/usr/bin/python3
from pathlib import Path
from gi.repository import Gio
from kit import Card, Gtk, Gdk, GLib, clipped, row, dl, scrolling, empty, task
import lang
from gadgets import copy

card = Card('shelf', 'AWM   /   TEMPORARY', 'File shelf', dl.WIDGET_SIZES['shelf'], close_escape=True)
entry = Gtk.Entry(placeholder_text='Drop files here or enter a local path')
card.body.append(entry)
items = scrolling(card)
status = clipped('', 'small')
card.body.append(status)
paths = {}


def add(files):
    added = False
    for f in files:
        p = f.get_path()
        if p and Path(p).exists() and len(paths)<50:
            paths[p] = f
            added = True
    draw()
    if not added:
        status.set_text('Use an existing local file or folder · limit 50')
    return added


def typed(_):
    try:
        p = Path(entry.get_text()).expanduser()
        if entry.get_text() and p.is_absolute() and add([Gio.File.new_for_path(str(p))]):
            entry.set_text('')
        else:
            status.set_text('Use a full path or ~/… · limit 50')
    except (ValueError, RuntimeError, OSError):
        status.set_text('Invalid path')


def remove(path):
    paths.pop(path, None)
    draw()


def copy_path(p):
    task(lambda: copy(('text/plain;charset=utf-8', p.encode())),
         lambda ok: status.set_text('Path copied' if ok else 'Could not copy path'))


def draw():
    empty(items)
    for p, f in paths.items():
        line = row(4)
        name = clipped(lang.own(Path(p).name or '/'))
        name.set_tooltip_text(lang.own(p))
        source = Gtk.DragSource(actions=Gdk.DragAction.COPY)
        source.set_content(Gdk.ContentProvider.new_for_value(Gdk.FileList.new_from_list([f])))
        name.add_controller(source)
        name.set_cursor_from_name('grab')
        line.append(name)
        for title, action in [('Path', copy_path), ('×', remove)]:
            b = Gtk.Button(label=title)
            b.connect('clicked', lambda _, key=p, fn=action: fn(key))
            line.append(b)
        items.append(line)
    if not paths:
        items.append(clipped('Drop files from your file manager', 'dim'))
        items.append(clipped('Drag a name back out to use it.', 'small'))
    status.set_text(f'{len(paths)} / 50  ·  Closing clears the list, not the files')


entry.connect('activate', typed)
drop = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
drop.connect('drop', lambda _, files, x, y: add(files.get_files()))
drop.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
card.win.add_controller(drop)
draw()
entry.grab_focus()
card.present(GLib.MainLoop())
