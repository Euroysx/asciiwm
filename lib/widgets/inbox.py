#!/usr/bin/python3
"""What notified you since you logged in, and the switch that keeps it quiet."""
import time

from kit import Card, GLib, Gtk, Pango, clipped, dl, empty, label, row, scrolling
import bell
import lang

card = Card('inbox', 'AWM   /   INBOX', 'Notifications', dl.WIDGET_SIZES['inbox'], close_escape=True)
top = row(8)
hush = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, hexpand=True)
hush.append(label('Do not disturb'))
hush.append(label('Only urgent ones show. The rest waits here.', 'small'))
top.append(hush)
quiet = Gtk.Switch(valign=Gtk.Align.CENTER)
top.append(quiet)
card.body.append(top)
card.body.append(Gtk.Separator())
items = scrolling(card)
status = clipped('', 'small')
card.body.append(status)
clear = Gtk.Button(label='Clear all')
card.action(clear)
shown = {'keys': None, 'syncing': False}


def ago(when):
    minutes = int(time.time() - when) // 60
    return 'now' if minutes < 1 else f'{minutes} min' if minutes < 60 else f'{minutes // 60} h' if minutes < 1440 else f'{minutes // 1440} d'


def words(text, lines, style=None):
    lab = label(lang.own(text), style, wrap=True)
    lab.set_lines(lines)
    lab.set_ellipsize(Pango.EllipsizeMode.END)
    lab.set_max_width_chars(38)
    return lab


def one(entry):
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
    head = row(8)
    name = clipped(('● ' if entry['new'] else '') + (lang.own(entry['app'].upper()) if entry['app'] else 'NOTICE'),
                   'brand')
    head.append(name)
    head.append(label(ago(entry['when']), 'tiny'))
    gone = Gtk.Button(label='[x]', css_classes=['close'])
    gone.connect('clicked', lambda *_: line.ask('Drop', entry['key']))
    head.append(gone)
    box.append(head)
    text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
    if entry['title']:
        text.append(words(entry['title'], 2, 'warn' if entry['level'] == 2 else None))
    if entry['body']:
        text.append(words(entry['body'], 4, 'small'))
    text.set_cursor_from_name('pointer')
    click = Gtk.GestureClick(button=1)
    click.connect('released', lambda *_: (line.ask('Open', entry['key']), card.win.close()))
    text.add_controller(click)
    box.append(text)
    return box


def draw(entries):
    if entries is None:
        status.set_text('Another program shows your notifications')
        quiet.set_sensitive(False)
        clear.set_sensitive(False)
        return False
    keys = [(e['key'], e['new'], ago(e['when'])) for e in entries]
    if keys != shown['keys']:
        shown['keys'] = keys
        empty(items)
        for n, entry in enumerate(entries):
            if n:
                items.append(Gtk.Separator())
            items.append(one(entry))
    quiet.set_sensitive(True)
    clear.set_sensitive(bool(entries))
    status.set_text(f'{len(entries)} since you logged in' if entries else 'Nothing has come in yet')
    return False


def changed(count, now):
    if count is None:
        draw(None)
        return
    shown['syncing'] = True
    dl.show_switch(quiet, now)
    shown['syncing'] = False
    line.list(draw)


def look():
    line.list(draw)
    return True


quiet.connect('notify::active', lambda w, _: shown['syncing'] or line.ask('Quiet', w.get_active()))
clear.connect('clicked', lambda *_: line.ask('Drop', 0))
dl.show_switch(quiet, dl.quiet())
line = bell.Line(changed)
GLib.timeout_add_seconds(30, look)
GLib.timeout_add(1500, lambda: line.ask('Seen') and False)
card.present(GLib.MainLoop())
