#!/usr/bin/python3
"""Pending packages. Read-only: installing happens in a terminal you can read first."""
import time

from kit import Card, GLib, Gtk, buttons, clipped, dl, empty, label, row, scrolling, task, ROOT
import lang
from gadgets import RESTART, updates

card = Card('updates', 'AWM   /   SYSTEM', 'Updates', dl.WIDGET_SIZES['updates'], close_escape=True)
STORE = dl.awm_state() / 'updates.json'
search = Gtk.Entry(placeholder_text='Filter by name')
card.body.append(search)
items = scrolling(card)
status = clipped('', 'small')


def render(*_):
    empty(items)
    known = dl.read_json(STORE, {}) or {}
    rows = [r for r in known.get('rows', []) if isinstance(r, list) and len(r) == 4]
    query = search.get_text().casefold().strip()
    for name, old, new, source in [r for r in rows if query in r[0].casefold()][:120]:
        line = row(8)
        title = clipped(lang.own(name))
        title.set_tooltip_text(lang.own(f'{name}\n{old} → {new}\n{source}'))
        line.append(title)
        version = clipped(new, 'small')
        version.set_xalign(1)
        version.set_max_width_chars(16)
        line.append(version)
        if RESTART.match(name):
            pill = label('restart', 'pill')
            pill.add_css_class('warn')
            pill.set_tooltip_text('Takes effect after you restart the PC or the program using it')
            line.append(pill)
        items.append(line)
    if known.get('time'):
        heavy = sum(bool(RESTART.match(r[0])) for r in rows)
        status.set_text((f'{len(rows)} waiting · {heavy} need a restart' if rows else 'Everything is up to date') +
                        ' · checked ' + lang.strftime('%d %b %H:%M', time.localtime(known['time'])))


def check():
    actions[0].set_sensitive(False)
    status.set_text('Checking the repositories…')

    def done(rows):
        actions[0].set_sensitive(True)
        if rows is None:
            render()
            status.set_text('Could not check: no network, or checkupdates is missing')
            return
        dl.write_json(STORE, {'time': int(time.time()), 'rows': rows})
        render()
    task(updates, done)


def install():
    # yay asks before it changes anything; the window stays open to read the result.
    script = ('if command -v yay >/dev/null; then yay -Syu; elif command -v paru >/dev/null; then paru -Syu; '
              'else sudo pacman -Syu; fi; printf "\\nPress Enter to close"; read -r _')
    dl.canvas_msg('action', 'exec', str(ROOT / 'launch'), 'foot', '-T', 'Updates', 'sh', '-c', "'" + script + "'")
    status.set_text('Opened a terminal. Save your work first if you install restart items.')


bar, actions = buttons(('Check now', check), ('Install in terminal', install))
card.body.append(bar)
card.body.append(status)
search.connect('changed', render)
render()
if time.time() - (dl.read_json(STORE, {}) or {}).get('time', 0) > 6*3600:
    check()
card.present(GLib.MainLoop())
