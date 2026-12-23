#!/usr/bin/python3
from kit import Card, Gtk, GLib, label, clipped, row, dl, scrolling, empty, task
from gadgets import clipboard_entries, copy, decode

card = Card('clipboard', 'CASTLE   /   RECENT', 'Clipboard', dl.WIDGET_SIZES['clipboard'], close_escape=True)
search = Gtk.Entry(placeholder_text='Filter recent text, links or images')
card.body.append(search)
items = scrolling(card)
status = clipped('Reading cliphist…', 'small')
card.body.append(status)
entries, favorites = {}, {}
refresh = Gtk.Button(label='Refresh')
card.action(refresh)


def select(index, star):
    if star and index in favorites:
        del favorites[index]
        draw()
        return
    preview = entries.get(index, '')
    saved = favorites.get(index)
    def work():
        payload = saved[1] if saved else decode(index)
        return payload if star else copy(payload)
    def finish(result):
        if not result:
            status.set_text('Unavailable or unsupported · try Refresh')
        elif star:
            if sum(len(v[1][1]) for v in favorites.values()) + len(result[1]) > 32*1024**2:
                status.set_text('Favorites full · remove a star first')
                return
            favorites[index] = (preview, result)
            draw()
        else:
            status.set_text('Copied to Castle')
    task(work, finish)


def draw(*_):
    empty(items)
    query = search.get_text().casefold().strip()
    choices = {k:v[0] for k,v in favorites.items()}
    choices.update(entries)
    hits = [(k, v) for k,v in choices.items() if query in v.casefold()]
    for k, v in hits[:80]:
        line = row(4)
        b = Gtk.Button(child=clipped(v or '…'), hexpand=True)
        b.connect('clicked', lambda _, i=k: select(i, False))
        star = Gtk.Button(label='★' if k in favorites else '☆')
        star.connect('clicked', lambda _, i=k: select(i, True))
        line.append(b)
        line.append(star)
        items.append(line)
    status.set_text(f'{min(len(hits),80)} of {len(hits)}  ·  Stars last until closed')
    if not hits:
        items.append(label('No matches' if choices else 'No cliphist entries yet.', 'dim'))


def reload(*_):
    refresh.set_sensitive(False)
    def loaded(result):
        refresh.set_sensitive(True)
        entries.clear()
        entries.update(result or {})
        draw()
        if result is None:
            status.set_text('Check cliphist and its history database')
    task(clipboard_entries, loaded)


refresh.connect('clicked', reload)
search.connect('changed', draw)
search.connect('activate', lambda *_: items.get_first_child().get_first_child().emit('clicked')
               if isinstance(items.get_first_child(), Gtk.Box) else None)
reload()
search.grab_focus()
card.present(GLib.MainLoop())
