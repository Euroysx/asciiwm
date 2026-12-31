#!/usr/bin/python3
"""How much of the Claude plan is used, and when each limit starts over."""
import threading
import time

from kit import Card, GLib, Gtk, dl, empty, label, row
import lang
import senses

card = Card('claude', 'AWM   /   CLAUDE', 'Claude limits', dl.WIDGET_SIZES['claude'], close_escape=True)
rows = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7)
card.body.append(rows)
status = label('', 'small', wrap=True)
card.body.append(status)
WORDS = {'login': 'Open Claude Code once to refresh the login', 'offline': 'Claude cannot be reached now', 'busy': 'Claude asks to wait before the next look'}


def left(seconds):
    minutes = max(1, int(seconds // 60))
    if minutes >= 1440:
        return f'starts over in {minutes // 1440} d {minutes % 1440 // 60} h'
    return f'starts over in {minutes // 60} h {minutes % 60} min' if minutes >= 60 else f'starts over in {minutes} min'


def draw():
    known, now = senses.claude_known(), time.time()
    empty(rows)
    for name, used, again in known.get('limits') or []:
        head = row()
        head.append(name_of(name))
        head.append(label(f'{used:.0f}%', 'warn' if used >= 90 else 'title', 1))
        rows.append(head)
        rows.append(Gtk.ProgressBar(fraction=min(1, used / 100)))
        rows.append(label(left(again - now) if again > now else 'not started yet', 'tiny'))
    seen = known.get('time')
    if not dl.claude_meter():
        status.set_text('Turn it on in Settings, Bar')
    elif known.get('problem') in WORDS:
        status.set_text(WORDS[known['problem']])
    elif seen:
        minutes = int(now - seen) // 60
        status.set_text(f'Seen {minutes} min ago' if minutes else 'Seen just now')
    else:
        status.set_text('Asking Claude')
    return True


def name_of(name):
    text = label(name if name in senses.NAMES.values() else lang.own(name))
    text.set_hexpand(True)
    return text


def ask():
    if dl.claude_meter():
        senses.claude_ask()
        GLib.idle_add(lambda: draw() and False)


draw()
threading.Thread(target=ask, daemon=True).start()
GLib.timeout_add_seconds(15, draw)
card.present(GLib.MainLoop())
