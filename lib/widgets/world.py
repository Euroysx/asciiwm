#!/usr/bin/python3
"""World clocks with a ±24 hour meeting planner."""
from datetime import datetime, timezone, timedelta
from kit import Card, GLib, Gtk, dl, label, row
import lang
from extra_models import CITIES, city_times

card = Card('world', 'AWM   /   TIME ZONES', 'World clocks', dl.WIDGET_SIZES['world'], close_escape=True)
local = label('', 'small')
card.body.append(local)
rows = []
for city, _ in CITIES:
    line = row(12)
    name, day, clock = label(city), label('', 'small'), label('', 'title', 1)
    name.set_hexpand(True)
    clock.add_css_class('mono')
    for item in (name, day, clock):
        line.append(item)
    rows.append((day, clock))
    card.body.append(line)
card.body.append(Gtk.Separator())
buttons = row(6)
buttons.set_homogeneous(True)
card.body.append(buttons)
offset = 0
badge = label('LIVE', 'pill', .5)
card.action(badge)


def refresh():
    now = datetime.now(timezone.utc)
    here = (now + timedelta(hours=offset)).astimezone()
    local.set_text(f'Local   {lang.strftime("%a %d %b", here)}   {dl.clock_text(here)}   {here:%Z}')
    badge.set_text(f'{offset:+d} h' if offset else 'LIVE')
    badge.set_css_classes(['pill', 'warn' if offset else 'open'])
    for (day, clock), (_, dt) in zip(rows, city_times(now, offset)):
        day.set_text(lang.strftime('%a %d %b', dt) if dt else 'Install tzdata')
        clock.set_text(dl.clock_text(dt) if dt else '—')
    return True


def shift(hours):
    global offset
    offset = max(-24, min(24, offset + hours)) if hours else 0
    refresh()


for text, hours in [('−1 h', -1), ('Now', 0), ('+1 h', 1)]:
    b = Gtk.Button(label=text, css_classes=[] if hours else ['primary'])
    b.connect('clicked', lambda _, h=hours: shift(h))
    buttons.append(b)
refresh()
GLib.timeout_add_seconds(5, refresh)
card.present(GLib.MainLoop())
