#!/usr/bin/python3
from kit import Card, GLib, Gtk, buttons, clipped, dl, task, region_image
from gadgets import copy, recognize

card = Card('ocr', 'CASTLE   /   OFFLINE', 'Screen text · OCR', dl.WIDGET_SIZES['ocr'], close_escape=True)
status = clipped('Select a region, check the text, then copy.', 'small')
card.body.append(status)
text = Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD_CHAR, left_margin=8, right_margin=8,
                    top_margin=8, bottom_margin=8)
scroll = Gtk.ScrolledWindow(vexpand=True)
scroll.set_child(text)
card.body.append(scroll)
buffer = text.get_buffer()


def ready(message):
    status.set_text(message)
    controls.set_sensitive(True)
    text.set_editable(True)


def recognized(result):
    if result is None:
        ready('Check Tesseract and English language data')
    elif not result:
        ready('No text detected · zoom in and try again')
    else:
        buffer.set_text(result)
        ready('English · review numbers before copying')


def selected(data):
    if not data:
        ready('Selection cancelled' if data == b'' else 'Could not capture this region')
        return
    status.set_text('Reading locally…')
    task(lambda: recognize(data), recognized)


def start():
    controls.set_sensitive(False)
    text.set_editable(False)
    status.set_text('Drag to select · Escape cancels')
    region_image(card, selected)


def copy_text():
    data = buffer.get_text(*buffer.get_bounds(), True).encode()
    if not data:
        return
    task(lambda: copy(('text/plain;charset=utf-8', data)),
         lambda ok: ready('Copied to Castle' if ok else 'Copy failed'))


controls, actions = buttons(('Select region', start), ('Copy text', copy_text))
actions[0].add_css_class('primary')
actions[1].set_sensitive(False)
buffer.connect('changed', lambda b: actions[1].set_sensitive(bool(b.get_char_count())))
card.body.append(controls)
card.present(GLib.MainLoop())
