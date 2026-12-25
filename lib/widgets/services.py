#!/usr/bin/python3
from kit import Card, GLib, Gtk, Poll, buttons, clipped, label, row, dl, scrolling, empty
import lang
from gadgets import services

card = Card('services', 'AWM   /   READ ONLY', 'Services', dl.WIDGET_SIZES['services'], close_escape=True)
mode = 'User'
current = None


def switch(name):
    global mode, current
    mode, current = name, None
    empty(items)
    status.set_text('Checking…')
    for btn in tabs:
        if btn.get_label() == mode:
            btn.add_css_class('primary')
        else:
            btn.remove_css_class('primary')
    poll.tick()


bar, tabs = buttons(*[(s, lambda name=s: switch(name)) for s in ('User', 'System', 'Docker')])
card.body.append(bar)
search = Gtk.Entry(placeholder_text='Filter by name or state')
card.body.append(search)
items = scrolling(card)
status = clipped('Checking…', 'small')
card.body.append(status)


def render(*_):
    empty(items)
    if current is None:
        status.set_text('Local Docker unavailable' if mode == 'Docker' else 'systemd unavailable')
        return
    query = search.get_text().casefold().strip()
    hits = [r for r in current if query in ' '.join(r[:2]).casefold()]
    for name, state, failed in hits[:80]:
        line = row(6)
        title = clipped(lang.own(name))
        title.set_tooltip_text(lang.own(name))
        line.append(title)
        pill = label(state[:22], 'pill')
        pill.set_tooltip_text(state)
        pill.add_css_class('warn' if failed else 'open' if state.startswith(('running','Up')) else 'closed')
        line.append(pill)
        items.append(line)
    status.set_text(f'{min(len(hits),80)} of {len(hits)}  ·  {sum(r[2] for r in current)} flagged overall  ·  Read only')


def read():
    selected = mode
    return selected, services(selected)


def draw(data, _):
    global current
    if data[0] != mode:
        poll.tick()
        return
    if data[1] != current or current is None:
        current = data[1]
        render()


tabs[0].add_css_class('primary')
search.connect('changed', render)
poll = Poll(5, read, draw)
card.present(GLib.MainLoop())
