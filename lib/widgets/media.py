#!/usr/bin/python3
"""Now playing: the bar's player and clock, with room for the surrounding lines."""
import shutil

from kit import Card, GLib, Gtk, Pango, buttons, clipped, dl, label, row, task
from gi.repository import Gio
import lang
import tint
from desktop_data import playback
from pulse_track import Tracker


CSS = """
.card label.verse, .card label.current {
    font-family: 'Inter', 'Noto Sans', sans-serif; font-size: 14px;
}
.card label.current { font-size: 18px; font-weight: 700; color: #9ff0e2; }
.card label.time { font-feature-settings: 'tnum'; font-size: 12px; }
"""


def stamp(seconds):
    minutes, seconds = divmod(max(0, int(seconds)), 60)
    return f'{minutes}:{seconds:02d}'


def stanza(stack):
    """Reserve two lines in the middle so wrapping never moves a button."""
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, valign=Gtk.Align.CENTER)
    lines = [clipped('', 'dim'), clipped('', 'current'), clipped('', 'dim')]
    for line in lines:
        line.set_xalign(.5)
        line.add_css_class('verse')
        box.append(line)
    lines[1].set_justify(Gtk.Justification.CENTER)
    lines[1].set_wrap(True)
    lines[1].set_wrap_mode(Pango.WrapMode.WORD_CHAR)
    lines[1].set_lines(2)
    lines[1].set_size_request(-1, 54)
    stack.add_child(box)
    return box, lines


class NowPlaying:
    def __init__(self):
        self.card = Card('media', 'AWM   /   AUDIO', 'Now playing', dl.WIDGET_SIZES['media'], close_escape=True)
        style = Gtk.CssProvider()
        tint.css(style, CSS)
        Gtk.StyleContext.add_provider_for_display(self.card.win.get_display(), style,
                                                  Gtk.STYLE_PROVIDER_PRIORITY_USER + 21)
        self.choice, self.options = None, ()
        self.metadata = self.words = self.prefs = None
        self.error = self.busy = False
        self.has_control = bool(shutil.which('playerctl'))

        # Keep the source name literal, even when it happens to be a translated word.
        source = row()
        self.name = clipped('Looking for players…')
        self.switch = label('Switch player', 'dim')
        self.switch.set_visible(False)
        source.append(self.name)
        source.append(self.switch)
        self.player = Gtk.Button(child=source, sensitive=False)
        self.player.connect('clicked', self.choose)
        self.title, self.artist = clipped('Waiting for music', 'title'), clipped('', 'dim')
        self.bar = Gtk.ProgressBar()
        clock = row()
        self.status, self.elapsed = clipped('', 'tiny'), label('', 'time', 1)
        self.elapsed.set_direction(Gtk.TextDirection.LTR)
        clock.append(self.status)
        clock.append(self.elapsed)

        self.stage = Gtk.Stack(vexpand=True, transition_type=Gtk.StackTransitionType.CROSSFADE)
        self.message = label('', 'dim', .5, wrap=True)
        self.message.set_justify(Gtk.Justification.CENTER)
        self.stage.add_child(self.message)
        self.pages = [stanza(self.stage), stanza(self.stage)]
        self.plain = label('', 'verse', .5, wrap=True)
        self.plain.set_max_width_chars(36)
        self.plain.set_justify(Gtk.Justification.CENTER)
        self.plain.set_valign(Gtk.Align.START)
        self.scroll = Gtk.ScrolledWindow(child=self.plain, hscrollbar_policy=Gtk.PolicyType.NEVER)
        self.stage.add_child(self.scroll)

        self.timing = row(6)
        self.timing.append(clipped('Lyric timing', 'dim'))
        self.offset = label('', 'time', .5)
        self.offset.set_width_chars(11)
        self.offset.set_direction(Gtk.TextDirection.LTR)
        self.minus = Gtk.Button(label='−', tooltip_text='Show lyrics 100 ms later')
        self.plus = Gtk.Button(label='+', tooltip_text='Show lyrics 100 ms earlier')
        reset = Gtk.Button(label='Reset', css_classes=['ghost'])
        for button, step in ((self.minus, -100), (self.plus, 100), (reset, 0)):
            button.connect('clicked', lambda _, n=step: self.adjust(n))
        for w in (self.minus, self.offset, self.plus, reset):
            self.timing.append(w)

        self.transport, self.keys = buttons(('Previous', lambda: self.control('previous')),
                                            ('Play', lambda: self.control('play-pause')),
                                            ('Next', lambda: self.control('next')))
        self.keys[1].add_css_class('primary')
        self.transport.set_sensitive(False)
        for w in (self.player, self.title, self.artist, self.bar, clock, self.stage, self.timing, self.transport):
            self.card.body.append(w)
        self.tracker = Tracker(self.draw)
        self.watch = Gio.File.new_for_path(str(dl.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.watch.connect('changed', self.configure)
        self.configure()

    def configure(self, *_):
        p = dl.pulse_prefs()
        if self.prefs == p:
            return
        old, self.prefs = self.prefs, p
        offset, source = p['pulse_offset'], p['pulse_lyrics']
        self.offset.set_text(f'{offset:+d} ms' if offset else '0 ms')
        self.minus.set_sensitive(offset > -dl.PULSE_LIMIT)
        self.plus.set_sensitive(offset < dl.PULSE_LIMIT)
        self.timing.set_sensitive(source != 'off')
        self.fade = not p['pulse_reduce']
        if not old or source != old['pulse_lyrics'] or p['pulse_timing'] != old['pulse_timing']:
            if source == 'off':
                self.show_words({}, False)
            self.tracker.configure(lyrics=source, offset=p['pulse_timing'])

    def adjust(self, step):
        value = self.prefs['pulse_offset'] + step if step else 0
        value = max(-dl.PULSE_LIMIT, min(dl.PULSE_LIMIT, value))
        self.timing.set_sensitive(False)

        def saved(_):
            self.configure()
            self.timing.set_sensitive(self.prefs['pulse_lyrics'] != 'off')
        task(lambda: dl.set_pref('pulse_offset', value), saved)

    def choose(self, _):
        if self.choice in self.options and len(self.options) > 1:
            index = (self.options.index(self.choice) + 1) % len(self.options)
            self.tracker.select(self.options[index])  # same name on two buses is still two players

    def control(self, action):
        selected = self.choice
        if self.busy or not selected:
            return
        self.busy = True
        self.transport.set_sensitive(False)

        def done(ok):
            self.busy = False
            self.transport.set_sensitive(self.choice is not None and self.has_control)
            if not ok and selected == self.choice:
                self.status.set_text('CONTROL UNAVAILABLE')
                if self.error:
                    GLib.source_remove(self.error)
                self.error = GLib.timeout_add(2000, self.clear_error)
            self.tracker.refresh()
        task(lambda: playback(selected, action), done)

    def clear_error(self):
        self.error = False
        self.status.set_text(self.state)
        return False

    def show_words(self, data, playing):
        off = self.prefs['pulse_lyrics'] == 'off'
        if off or not playing:
            data = {}
        lines = tuple(data.get(key) or '' for key in ('previous', 'line', 'next'))
        plain = data.get('plain') or ''
        words = lines, plain, off, playing
        if words == self.words:
            return
        self.words = words
        old = self.stage.get_visible_child()
        if any(lines):
            # Fill the hidden page first; GTK can then blend both stanzas in place.
            page, labels = self.pages[1] if old == self.pages[0][0] else self.pages[0]
            for index, (lab, text) in enumerate(zip(labels, lines)):
                lab.set_text(lang.own(text or ('· · ·' if index == 1 else '')))
        elif plain:
            page = self.scroll
            self.plain.set_text(lang.own(plain))
            page.get_vadjustment().set_value(0)
        else:
            page = self.message
            page.set_text('Lyrics off' if off else 'No lyrics available' if playing else 'Waiting for music')
        self.stage.set_transition_duration(140 if self.fade and any(lines) and old != self.message else 0)
        self.stage.set_visible_child(page)

    def draw(self, data):
        choice, options = data['player'], tuple(data['players'])
        state = data['status'] if choice else 'Idle'
        meta = choice, options, state, data['title'], data['artist']
        if meta != self.metadata:
            if self.error and choice != self.choice:
                GLib.source_remove(self.error)
                self.error = False
            self.metadata, self.choice, self.options = meta, choice, options
            many = choice in options and len(options) > 1
            self.player.set_sensitive(many)
            self.switch.set_visible(many)
            prefix = f'{options.index(choice) + 1}/{len(options)}  ' if many else ''
            self.name.set_text(lang.own(prefix + choice[0]) if choice else 'No player detected')
            self.title.set_text(lang.own(' '.join(data['title'].split())) or
                                ('No track information' if choice else 'Start music in Spotify or a browser'))
            self.artist.set_text(lang.own(' '.join(data['artist'].split())) if self.has_control else
                                 'Install playerctl for playback controls')
            self.keys[1].set_label('Pause' if state == 'Playing' else 'Play')
            self.transport.set_sensitive(bool(choice) and self.has_control and not self.busy)
            self.state = state.upper()
            if not self.error:
                self.status.set_text(self.state)
        pos, total = data['position'], data['length']
        self.bar.set_fraction(max(0, min(1, (pos or 0) / total)) if total else 0)
        elapsed = stamp(pos) if pos is not None and choice else ''
        if total and elapsed:
            elapsed += '  /  ' + stamp(total)
        if elapsed != self.elapsed.get_text():
            self.elapsed.set_text(elapsed)
        self.show_words(data, state in ('Playing', 'Paused'))

    def run(self):
        self.tracker.start()
        try:
            self.card.present(GLib.MainLoop())
        finally:
            self.watch.cancel()
            self.tracker.stop()


if __name__ == '__main__':
    NowPlaying().run()
