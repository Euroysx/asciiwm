#!/usr/bin/python3
"""Colours from any part of the canvas, ready to paste as HEX, RGB or MQL5."""
from kit import ASCII, Card, chars, GLib, Gtk, buttons, cairo_rgba, clipped, dl, label, region_image, rounded_rect, row, task
from gadgets import FORMATS, colour_text, copy, palette

card = Card('colors', 'AWM   /   DESIGN', 'Colours', dl.WIDGET_SIZES['colors'], close_escape=True)
STORE = dl.awm_state() / 'colors.json'
saved = dl.read_json(STORE, {}) or {}
style = saved.get('style') if saved.get('style') in FORMATS else 'HEX'
recent = [c for c in saved.get('recent', []) if isinstance(c, str) and len(c) == 7][:18]


def store():
    dl.write_json(STORE, {'style': style, 'recent': recent})


def swatch(value, height):
    area = Gtk.DrawingArea(content_height=height, hexpand=True)

    def paint(_a, cr, w, h):
        if ASCII:
            chars.block(cr, w, h, value)
            return
        rounded_rect(cr, 0, 0, w, h, 7)
        cr.set_source_rgba(*cairo_rgba(value))
        cr.fill()
    area.set_draw_func(paint)
    b = Gtk.Button(child=area, hexpand=True, css_classes=['swatch'], tooltip_text=colour_text(value, style) + ' · click to copy')
    b.connect('clicked', lambda _: use(value))
    return b


def use(value):
    text = colour_text(value, style)
    if value in recent:
        recent.remove(value)
    recent.insert(0, value)
    del recent[18:]
    store()
    task(lambda: copy(('text/plain;charset=utf-8', text.encode())),
         lambda ok: status.set_text(f'Copied {text}' if ok else 'Copy failed'))
    render()


def grid(values, columns, height):
    g = Gtk.Grid(column_spacing=5, row_spacing=5, column_homogeneous=True)
    for i in range(max(columns, len(values))):
        g.attach(swatch(values[i], height) if i < len(values) else Gtk.Box(), i % columns, i // columns, 1, 1)
    return g


def picked(data):
    controls.set_sensitive(True)
    if not data:
        status.set_text('Cancelled' if data == b'' else 'Could not read that area')
        return
    task(lambda: palette(data), found)


def found(values):
    global main
    main = values or []
    status.set_text('Click a colour to copy it' if main else 'No colour found')
    render()


def pick():
    controls.set_sensitive(False)
    status.set_text('Drag over the colours you want · Esc cancels')
    region_image(card, picked)


def choose(name):
    global style
    style = name
    for tab in tabs:
        (tab.add_css_class if tab.get_label() == name else tab.remove_css_class)('primary')
    store()
    render()


def render():
    for box, values, columns, height in ((top, main, 5, 40), (bottom, recent, 6, 28)):
        if box.get_first_child():
            box.remove(box.get_first_child())
        box.append(grid(values, columns, height))


main = []
controls, _ = buttons(('Pick from the screen', pick))
card.body.append(controls)
top, bottom = row(0), row(0)
card.body.append(top)
bar, tabs = buttons(*[(name, lambda n=name: choose(n)) for name in FORMATS])
card.body.append(bar)
card.body.append(label('Recent', 'small'))
card.body.append(bottom)
status = clipped('Drag over anything on the canvas', 'small')
status.set_vexpand(True)
status.set_valign(Gtk.Align.END)
card.body.append(status)
choose(style)
card.present(GLib.MainLoop())
