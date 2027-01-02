#!/usr/bin/python3
import threading
import time

from kit import Card, GLib, Gtk, dl, empty, label, row
import codex_usage as usage

card = Card('codex', 'AWM   /   CODEX', 'OpenAI limits', dl.WIDGET_SIZES['codex'], close_escape=True)
rows = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7)
card.body.append(rows)
status = label('', 'small', wrap=True)
card.body.append(status)


def left(seconds):
    minutes = max(1, int(seconds // 60))
    if minutes >= 1440:
        return f'starts over in {minutes // 1440} d {minutes % 1440 // 60} h'
    return f'starts over in {minutes // 60} h {minutes % 60} min' if minutes >= 60 else f'starts over in {minutes} min'


def draw():
    now = time.time()
    empty(rows)
    if not dl.codex_meter():
        status.set_text('Turn it on in Settings, Bar')
        return True
    known = usage.known(now)
    for name, used, again in known.get('limits', []):
        head = row()
        title = label(name)
        title.set_hexpand(True)
        head.append(title)
        head.append(label(f'{used:.0f}%', 'warn' if used >= 90 else 'title', 1))
        rows.append(head)
        rows.append(Gtk.ProgressBar(fraction=used / 100))
        rows.append(label(left(again - now) if again > now else 'not started yet', 'tiny'))
    if known.get('problem') in usage.MESSAGES:
        status.set_text(usage.MESSAGES[known['problem']])
    elif known.get('time'):
        minutes = max(0, int(now - known['time']) // 60)
        status.set_text(f'Seen {minutes} min ago' if minutes else 'Seen just now')
    else:
        status.set_text('Asking OpenAI')
    return True


def refresh():
    if dl.codex_meter():
        usage.ask()
        GLib.idle_add(lambda: draw() and False)


def update():
    draw()
    threading.Thread(target=refresh, daemon=True).start()
    return True


update()
GLib.timeout_add_seconds(30, update)
card.present(GLib.MainLoop())
