#!/usr/bin/python3
"""Runs one card and keeps telling where everything on it is: card_view.py CARD OUT. DNS servers and files are made up."""
import json
import os
import runpy
import sys

script, out = sys.argv[1:3]
sys.path.insert(0, os.path.dirname(script))
import gi

gi.require_version('Gtk', '4.0')
from gi.repository import GLib, Gtk

if not os.environ.get('AWM_REAL_NETWORK'):
    import net_data

    net_data.ask = lambda server, name='', wait=0: None if server.startswith('8.8') else 5 + sum(map(ord, server)) % 40
    net_data.private = lambda server, name, wait=0: bool(name)
    net_data.resolved = lambda conf=None: True


def chosen(_card, act):
    act(open(os.environ['FAKE'] + '/file').read())


def walk(w):
    yield w
    c = w.get_first_child()
    while c:
        yield from walk(c)
        c = c.get_next_sibling()


def words(w):
    return next((x.get_text() for x in walk(w) if isinstance(x, Gtk.Label) and x.get_text()), '')


def tell():
    spots, texts, panel, slide, size = [], [], [0, 0, 0, 0], None, [0, 0]
    for win in Gtk.Window.get_toplevels():
        size = [win.get_width(), win.get_height()]
        for w in walk(win):
            ok, r = w.compute_bounds(win) if w.get_mapped() else (False, None)
            if not ok:
                continue
            x, y, wide, high = r.get_x(), r.get_y(), r.get_width(), r.get_height()
            at = [x + wide/2, y + high/2, y, wide]
            if isinstance(w, Gtk.Button):
                spots.append(['button', w.get_label() or words(w), words(w.get_parent()), *at, w.has_css_class('primary'), w.is_sensitive()])
            elif isinstance(w, Gtk.Switch):
                spots.append(['switch', words(w.get_parent()), '', *at, w.get_active(), w.is_sensitive()])
            elif isinstance(w, (Gtk.Entry, Gtk.PasswordEntry)):
                spots.append(['entry', w.get_property('placeholder-text') or '', w.get_text(), *at, False, w.is_sensitive()])
            elif isinstance(w, Gtk.Label):
                texts.append(w.get_text())
            elif isinstance(w, Gtk.ScrolledWindow):
                slide = w.get_vadjustment()
                panel = [y, y + high, slide.get_value(), slide.get_upper() - slide.get_page_size()]
    try:
        with open(out + '.scroll') as f:
            want = json.load(f)
        os.unlink(out + '.scroll')
        slide.set_value(want)
    except (OSError, ValueError, AttributeError):
        pass
    with open(out + '.new', 'w') as f:
        json.dump([spots, texts, panel, size], f)
    os.replace(out + '.new', out)
    return True


import pages

pages.choose_file = chosen
GLib.timeout_add(120, tell)
sys.argv = [script]
runpy.run_path(script, run_name='__main__')
