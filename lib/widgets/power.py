#!/usr/bin/python3
"""Lock, log out, sleep, restart or shut down. Everything but the lock needs a second click."""
import time

from kit import Card, GLib, Gtk, Poll, dl, label
from desktop_data import leave, terminal_running

SESSION = dl.is_session()  # only then is there a login to end
card = Card('power', 'AWM   /   SESSION', 'Power', dl.WIDGET_SIZES['power'], close_escape=True)
CHOICES = (('lock', 'Lock the screen'), *([('logout', 'Log out')] if SESSION else []), ('sleep', 'Sleep'), ('restart', 'Restart the PC'), ('off', 'Shut down'))
armed, shown = None, {}
note = label('', 'small', wrap=True)


def show():
    for key, text in CHOICES:
        sure = armed and armed[0] == key and time.monotonic() < armed[1]
        shown[key].set_label(f'Click again: {text}' if sure else text)
        (shown[key].add_css_class if sure else shown[key].remove_css_class)('primary')


def press(key):
    global armed
    if key != 'lock' and not (armed and armed[0] == key and time.monotonic() < armed[1]):
        armed = key, time.monotonic() + 5
        show()
        return
    armed = None
    show()
    poll.tick(lambda: leave(key))


for key, text in CHOICES:
    shown[key] = Gtk.Button(label=text)
    shown[key].connect('clicked', lambda _, k=key: press(k))
    card.body.append(shown[key])
card.body.append(note)


def draw(running, done):
    if done is False:
        note.set_text('The system refused.' if SESSION else 'The system refused. Try it from your desktop menu.')
    else:
        note.set_text('MT5 is running. Sleep, restart and shut down all stop your EA.' if running else
                      'Save your work first.' if SESSION else 'Applies to the whole PC, not only AsciiWm. Save your work first.')
    (note.add_css_class if running or done is False else note.remove_css_class)('warn')
    show()


poll = Poll(3, lambda: terminal_running(dl.prefs().get('mt5_prefix')), draw)
card.present(GLib.MainLoop())
