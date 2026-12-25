#!/usr/bin/python3
"""Monday-first calendar with a distance-to-date readout."""
import calendar
from datetime import date
from kit import Card, GLib, Gtk, dl, label, row
import lang

card = Card('calendar', 'AWM   /   DATES', 'Calendar', dl.WIDGET_SIZES['calendar'], close_escape=True)
today = selected = date.today()
heading = row()
month = label('', 'title')
month.set_hexpand(True)
heading.append(month)
card.body.append(heading)
grid = Gtk.Grid(column_homogeneous=True, column_spacing=3, row_spacing=3, row_homogeneous=True, vexpand=True)
card.body.append(grid)
for x, day in enumerate('Mo Tu We Th Fr Sa Su'.split()):
    grid.attach(label(day, 'tiny', .5), x, 0, 1, 1)
footer = label('', 'small', .5)
card.body.append(footer)
buttons = []


def render():
    month.set_text(lang.strftime('%B %Y', selected))
    first, count = calendar.monthrange(selected.year, selected.month)
    for i, button in enumerate(buttons):
        day = i - first + 1
        active = 1 <= day <= count
        button.set_sensitive(active)
        button.set_opacity(1 if active else 0)
        button.set_label(str(day) if active else '')
        button.set_css_classes(['primary'] if day == selected.day else (['ghost'] if i % 7 >= 5 else []))
    diff = (selected - today).days
    span = f'{abs(diff)} day' + ('s' if abs(diff) != 1 else '')
    when = ('In ' + span if diff > 0 else span + ' ago') if diff else 'Today'
    footer.set_text(f'{lang.strftime("%a, %d %b", selected)}   ·   {when}   ·   W{selected:%V}')


def change(delta=0, day=None):
    global selected
    if day is not None:
        selected = selected.replace(day=day)
    elif not delta:
        selected = date.today()
    else:
        year, m = divmod(selected.year * 12 + selected.month - 1 + delta, 12)
        if not 1 <= year <= 9999:
            return
        selected = date(year, m + 1, min(selected.day, calendar.monthrange(year, m + 1)[1]))
    render()


def tick():
    global today
    if today != date.today():
        follow = selected == today
        today = date.today()
        change() if follow else render()
    return True


for i in range(42):
    b = Gtk.Button()
    b.connect('clicked', lambda button: change(day=int(button.get_label())))
    buttons.append(b)
    grid.attach(b, i % 7, 1 + i // 7, 1, 1)
for text, delta in [('‹', -1), ('›', 1), ('Today', 0)]:
    b = Gtk.Button(label=text)
    b.connect('clicked', lambda _, d=delta: change(d))
    (heading if delta else card.actions).append(b)
render()
GLib.timeout_add_seconds(30, tick)
lang.changed(render)
card.present(GLib.MainLoop())
