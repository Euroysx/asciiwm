#!/usr/bin/python3
import shutil
from kit import Card, GLib, Gtk, Poll, buttons, dl, label, clipped, row
import lang
from desktop_data import duration, playback, track

card = Card('media', 'AWM   /   AUDIO', 'Now playing', dl.WIDGET_SIZES['media'], close_escape=True)
choice = None
options = []
player = Gtk.Button(label='Looking for players…')
player.set_sensitive(False)
card.body.append(player)
title, artist = clipped('Waiting for music', 'title'), clipped('', 'dim')
bar = Gtk.ProgressBar()
line = row()
status = label('', 'tiny')
status.set_hexpand(True)
elapsed = label('', 'small', 1)
line.append(status)
line.append(elapsed)
for item in (title, artist, bar, line):
    card.body.append(item)


def control(action):
    selected = choice
    poll.tick(lambda: playback(selected, action))


box, keys = buttons(('Previous', lambda: control('previous')), ('Play', lambda: control('play-pause')),
                    ('Next', lambda: control('next')))
keys[1].add_css_class('primary')
card.body.append(box)
box.set_sensitive(False)


def switch(_):
    global choice
    if choice in options:
        choice = options[(options.index(choice)+1) % len(options)]
        poll.tick(lambda: True)


def stamp(seconds):
    return f'{seconds//60}:{seconds%60:02d}'


def draw(data, ok):
    global choice, options
    options, choice, fields = data
    box.set_sensitive(choice is not None)
    player.set_sensitive(len(options) > 1)
    player.set_label((choice[0][:24] + '  ·  Switch player' if len(options) > 1 else lang.own(choice[0][:24])) if choice else 'No player detected')
    state, pos, length, who, song = fields or ('Idle', '', '', '', '')
    title.set_text(lang.own(' '.join(song.split())) or ('No track information' if choice else 'Start music in Spotify or a browser'))
    artist.set_text(lang.own(' '.join(who.split())) or ('Install playerctl for playback controls' if not shutil.which('playerctl') else ''))
    keys[1].set_label('Pause' if state == 'Playing' else 'Play')
    status.set_text('CONTROL UNAVAILABLE' if ok is False else state.upper())
    s, total = duration(pos), duration(length)
    bar.set_fraction(min(1, s/total) if total else 0)
    elapsed.set_text(f'{stamp(s)}  /  {stamp(total)}' if total else '')


player.connect('clicked', switch)
poll = Poll(2, lambda: track(choice), draw)
card.present(GLib.MainLoop())
