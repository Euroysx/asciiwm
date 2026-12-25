#!/usr/bin/python3
from kit import Card, Gtk, GLib, label, clipped, row, dl, scrolling, empty, task
import lang
from gadgets import clipboard_entries, copy, decode, picture_box, picture_info, thumbnail

card = Card('clipboard', 'AWM   /   RECENT', 'Clipboard', dl.WIDGET_SIZES['clipboard'], close_escape=True)
search = Gtk.Entry(placeholder_text='Filter recent text, links or images')
card.body.append(search)
items = scrolling(card)
panel = items.get_ancestor(Gtk.ScrolledWindow)
status = clipped('Reading cliphist…', 'small')
card.body.append(status)
entries, favorites = {}, {}
thumbs, shown = {}, []  # pictures by (index, preview); the ones in the list now
waiting, loading = 0, False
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
            status.set_text('Copied to AsciiWm')
    task(work, finish)


class Thumb(Gtk.DrawingArea):
    """One picture from the history, in its own colours: you have to recognise it at a glance."""
    def __init__(self, key, box):
        super().__init__(halign=Gtk.Align.START, valign=Gtk.Align.CENTER)
        self.key, self.box = key, box
        self.set_size_request(*box[:2])
        self.set_draw_func(self.paint)

    def paint(self, _a, cr, w, h):
        surface = thumbs.get(self.key)
        if surface:
            cr.save()
            cr.scale(w/surface.get_width(), h/surface.get_height())
            cr.set_source_surface(surface, 0, 0)
            cr.paint()
            cr.restore()
        cr.set_source_rgba(.53, .88, .82, .35)
        cr.set_line_width(1)
        cr.rectangle(.5, .5, w - 1, h - 1)
        cr.stroke()


def soon(*_):
    """Look for missing pictures once the list has its new place."""
    global waiting
    if not waiting:
        waiting = GLib.timeout_add(40, fill)


def fill():
    """Load the pictures in view, one at a time. The rest waits until you scroll to it."""
    global waiting, loading
    waiting = 0
    if loading:
        return False
    if shown and not shown[0].get_width():
        soon()
        return False
    high = panel.get_height()
    for thumb in shown:
        ok, b = thumb.compute_bounds(panel)
        if thumb.key not in thumbs and ok and b.get_y() < high + 150 and b.get_y() + b.get_height() > -150:
            break
    else:
        return False
    loading, key, box, k = True, thumb.key, thumb.box, thumb.get_scale_factor()
    saved = favorites.get(key[0])
    def work():
        return thumbnail(saved[1] if saved else decode(key[0]), box, k)
    def finish(surface):
        global loading
        loading = False
        thumbs[key] = surface
        for thumb in shown:
            if thumb.key == key:
                thumb.set_visible(bool(surface))
                thumb.queue_draw()
        soon()
    task(work, finish)
    return False


def content(index, preview):
    """What a row shows: the words, or the picture with its size."""
    info = picture_info(preview)
    if not info:
        return clipped(lang.own(preview or '…'))
    size, kind, w, h = info
    box, key = picture_box(w, h), (index, preview)
    beside = box[0] <= 190
    line = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL if beside else Gtk.Orientation.VERTICAL,
                   spacing=10 if beside else 4, margin_top=7, margin_bottom=7)
    thumb = Thumb(key, box)
    thumb.set_visible(thumbs.get(key, True) is not None)
    shown.append(thumb)
    line.append(thumb)
    facts = [f'{w}×{h}', kind.upper(), size]
    line.append(label('\n'.join(facts) if beside else '  ·  '.join(facts), 'small'))
    return line


def draw(*_):
    empty(items)
    shown.clear()
    query = search.get_text().casefold().strip()
    choices = {k:v[0] for k,v in favorites.items()}
    choices.update(entries)
    hits = [(k, v) for k,v in choices.items() if query in (v + ' image picture' if picture_info(v) else v).casefold()]
    for k, v in hits[:80]:
        line = row(4)
        b = Gtk.Button(child=content(k, v), hexpand=True)
        b.connect('clicked', lambda _, i=k: select(i, False))
        star = Gtk.Button(label='★' if k in favorites else '☆')
        star.connect('clicked', lambda _, i=k: select(i, True))
        line.append(b)
        line.append(star)
        items.append(line)
    status.set_text(f'{min(len(hits),80)} of {len(hits)}  ·  Stars last until closed')
    if not hits:
        items.append(label('No matches' if choices else 'No cliphist entries yet.', 'dim'))
    soon()


def reload(*_):
    refresh.set_sensitive(False)
    def loaded(result):
        refresh.set_sensitive(True)
        entries.clear()
        entries.update(result or {})
        for key in [k for k in thumbs if entries.get(k[0]) != k[1] and k[0] not in favorites]:
            del thumbs[key]
        draw()
        if result is None:
            status.set_text('Check cliphist and its history database')
    task(clipboard_entries, loaded)


refresh.connect('clicked', reload)
panel.get_vadjustment().connect('value-changed', soon)
search.connect('changed', draw)
search.connect('activate', lambda *_: items.get_first_child().get_first_child().emit('clicked')
               if isinstance(items.get_first_child(), Gtk.Box) else None)
reload()
search.grab_focus()
card.present(GLib.MainLoop())
