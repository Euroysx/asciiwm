#!/usr/bin/python3
"""Search the live canvas and jump by window ID, even with duplicate app names."""
from kit import Card, GLib, Gtk, Poll, dl, label, clipped
import lang
from desktop_data import matches

card = Card('radar', 'AWM   /   NAVIGATION', 'Window radar', dl.WIDGET_SIZES['radar'], close_escape=True)
search = Gtk.Entry(placeholder_text='Search app, title or #id')
status = label('Reading canvas…', 'small')
scroll = Gtk.ScrolledWindow(vexpand=True, hscrollbar_policy=Gtk.PolicyType.NEVER)
stack = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
scroll.set_child(stack)
for node in (search, status, scroll):
    card.body.append(node)
windows = []
shown = None


def jump(w):
    if not dl.focus_window(w):
        status.set_text('Window no longer available')


def render(*_):
    global shown
    items = matches(windows, search.get_text())
    fingerprint = [(w['id'], w.get('app_id'), w.get('title')) for w in items]
    if fingerprint == shown:
        return
    shown = fingerprint
    while stack.get_first_child():
        stack.remove(stack.get_first_child())
    status.set_text(f'{len(items)} found  ·  Enter jumps to the first' if items else 'No matching windows')
    for w in items:
        app = w.get('app_id') or 'Window'
        content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        content.append(clipped(lang.own(f"#{w['id']}   {app}")))
        content.append(clipped(lang.own(' '.join((w.get('title') or app).split())), 'small'))
        b = Gtk.Button(child=content)
        b.connect('clicked', lambda _, win=w: jump(win))
        stack.append(b)


def draw(st, _):
    global windows, shown
    windows = st.get('windows', []) if st else []
    render()
    if not st:
        shown = None
        status.set_text('Canvas unavailable · retrying')


def enter(_):
    found = matches(windows, search.get_text())
    if found:
        jump(found[0])


search.connect('changed', render)
search.connect('activate', enter)
card.win.set_focus(search)
poll = Poll(2, dl.state, draw)
card.present(GLib.MainLoop())
