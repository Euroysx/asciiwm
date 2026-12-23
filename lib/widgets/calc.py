#!/usr/bin/python3
"""Keyboard or keypad calculator. No eval, shell or network."""
from kit import Card, GLib, Gtk, Pango, dl, label
from extra_models import calculate

card = Card('calc', 'CASTLE   /   NUMBERS', 'Calculator', dl.WIDGET_SIZES['calc'], close_escape=True)
entry = Gtk.Entry(max_length=120, placeholder_text='(120 + 30) × 15%', xalign=1.0)
card.body.append(entry)
answer = label('0', 'mid', xalign=1)
answer.set_ellipsize(Pango.EllipsizeMode.START)
answer.set_selectable(True)
card.body.append(answer)
status = label('Enter to solve    ·    15% = 0.15', 'small', xalign=1)
status.set_ellipsize(Pango.EllipsizeMode.START)
card.body.append(status)


def preview(*_):
    try:
        result = calculate(entry.get_text() or '0')
    except ValueError as error:
        answer.set_text('—')
        status.set_text(str(error))
        return None
    answer.set_text(result)
    status.set_text('Enter to solve    ·    15% = 0.15')
    return result


def press(key):
    text = entry.get_text()
    selected = entry.get_selection_bounds()
    a, b = selected or (entry.get_position(),) * 2
    if key == '=':
        result = preview()
        if result is not None:
            entry.set_text(result)
            entry.set_position(-1)
            status.set_text(text + ' =' if text else '')
    elif key == 'AC':
        entry.set_text('')
    else:
        if key == '⌫':
            if a == b:
                a = max(a - 1, 0)
            key = ''
        entry.set_text(text[:a] + key + text[b:])
        entry.set_position(a + len(key))
    entry.grab_focus_without_selecting()


entry.connect('changed', preview)
entry.connect('activate', lambda *_: press('='))
grid = Gtk.Grid(column_spacing=6, row_spacing=6, column_homogeneous=True, row_homogeneous=True, vexpand=True)
card.body.append(grid)
for y, keys in enumerate([['AC', '(', ')', '⌫'], '789÷', '456×', '123−', '0.%+']):
    for x, key in enumerate(keys):
        button = Gtk.Button(label=key, focusable=False)
        button.connect('clicked', lambda _, k=key: press(k))
        grid.attach(button, x, y, 1, 1)
solve = Gtk.Button(label='=', css_classes=['primary'], focusable=False)
solve.connect('clicked', lambda *_: press('='))
grid.attach(solve, 0, 5, 4, 1)
entry.grab_focus()
card.present(GLib.MainLoop())
