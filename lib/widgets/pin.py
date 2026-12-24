#!/usr/bin/python3
from kit import Card, GLib, Gtk, Gdk, buttons, clipped, dl, task, region_image
from gadgets import copy

card = Card('pin', 'AWM   /   REFERENCE', 'Pin screenshot', dl.WIDGET_SIZES['pin'], resizable=True, close_escape=True)
status = clipped('Select a region to keep it above the canvas.', 'small')
card.body.append(status)
image = Gtk.Picture(can_shrink=True, vexpand=True, hexpand=True, content_fit=Gtk.ContentFit.CONTAIN)
card.body.append(image)
png = None


def selected(data):
    global png
    controls.set_sensitive(True)
    if not data:
        status.set_text('Selection cancelled' if data == b'' else 'Could not capture this region')
        return
    texture = Gdk.Texture.new_from_bytes(GLib.Bytes.new(data))
    image.set_paintable(texture)
    png = data
    status.set_text(dl.keys(f'{texture.get_width()} × {texture.get_height()}  ·  Alt+P toggles pin'))
    actions[0].set_label('Replace')
    actions[1].set_sensitive(True)


def start():
    controls.set_sensitive(False)
    status.set_text('Drag to select · Escape cancels')
    region_image(card, selected)


def copy_png():
    data = png
    task(lambda: copy(('image/png', data)), lambda ok: status.set_text('Copied to AsciiWm' if ok else 'Copy failed'))


controls, actions = buttons(('Select region', start), ('Copy image', copy_png))
actions[0].add_css_class('primary')
actions[1].set_sensitive(False)
card.body.append(controls)
card.present(GLib.MainLoop())
