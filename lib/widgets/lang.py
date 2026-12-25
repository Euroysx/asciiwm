"""The language of AsciiWm's own words, chosen in Settings, System.

The cards hand GTK their English words, as always. follow() stands in between: a text that is in lang_XX.py
is shown in that language and everything else as it is, so a sentence without a translation stays English.
A new choice changes open windows at once, without starting them again.

What belongs to the user (names of windows, networks and files, notes) goes through own() and is never changed.

A key of WORDS is the English text. Parts that vary are {0}, {1}...: {#0} only fits a number, {@0} is itself
translated, {0} is anything and stays as it is.
"""
import importlib
import re
import time
import unicodedata

import awmlib as dl

LANGUAGES = {'en': 'English', 'fr': 'Français', 'ru': 'Русский', 'ar': 'العربية', 'zh': '中文', 'ja': '日本語'}
SHORT = {'en': 'EN', 'fr': 'FR', 'ru': 'RU', 'ar': 'ع', 'zh': '中', 'ja': '日'}
SCRIPTS = {'zh': 'zh-cn', 'ja': 'ja', 'ar': 'ar'}  # Chinese and Japanese share characters but not their shapes
HOLE = re.compile(r'\{([#@]?)(\d)\}')
BREAK = re.compile(r'(\s+·\s+|\n+|\s{3,})')
LETTER = re.compile(r'[^\W\d_]')

now = 'en'
exact, folded, shapes, dates, cache = {}, {}, [], {}, {}
gtk = None  # filled by follow()
callers = []


class Own(str):
    """A text of the user's, or one that is already as it should be."""


class Said(Own):
    """A translated text that still knows its English."""
    source = ''


def own(text):
    return Own(text or '')


def chosen():
    code = dl.prefs().get('language')
    return code if isinstance(code, str) and code in LANGUAGES else 'en'


# ---------------------------------------------------------------- finding a text
def shape(key):
    """A pattern for a key with holes, and how it opens each of them."""
    kinds, out, at = {}, '', 0
    for m in HOLE.finditer(key):
        kinds[m[2]] = m[1]
        out += re.escape(key[at:m.start()]) + f'(?P<n{m[2]}>' + (r'[-+−]?[\d.,]+' if m[1] == '#' else '.+?') + ')'
        at = m.end()
    return re.compile(out + re.escape(key[at:]), re.S), kinds


def load(code):
    """Use this language from now on, in this process."""
    global now, dates
    words = {}
    if code != 'en':
        try:
            module = importlib.import_module('lang_' + code)
            words, dates = {'[ {@0} ]': '[ {@0} ]', **module.WORDS}, module.DATES
        except ImportError:  # an incomplete install still shows its words
            code = 'en'
    now = code
    for store in (exact, folded, cache):
        store.clear()
    shapes.clear()
    if words and getattr(dl, 'mod_name', lambda: 'Alt')() != 'Alt':  # texts name the key that works here
        words = {**words, **{dl.keys(k): dl.keys(v) for k, v in words.items() if 'Alt' in k}}
    for key, text in words.items():
        if HOLE.search(key):
            shapes.append((*shape(key), text, len(HOLE.sub('', key))))
        else:
            exact[key] = text
            folded.setdefault(key.casefold(), text)
    shapes.sort(key=lambda s: -s[3])  # the one that says most comes first


def look(text):
    if text in exact:
        return exact[text]
    if not LETTER.search(text):
        return None
    core = text.strip()
    if core != text:
        got = look(core) if core else None
        return got and text.replace(core, got)
    for pattern, kinds, into, _ in shapes:
        m = pattern.fullmatch(text)
        if m:
            def fill(hole):
                part = m['n' + hole[2]]
                return (look(part) or part) if kinds.get(hole[2]) == '@' else part
            return HOLE.sub(fill, into)
    got = folded.get(text.casefold())
    if got:  # the same words with other capitals
        return got.upper() if text.isupper() else (got[:1].upper() if text[:1].isupper() else got[:1].lower()) + got[1:]
    parts = BREAK.split(text)
    if len(parts) > 1:
        said = [part if i % 2 else look(part) or part for i, part in enumerate(parts)]
        if said != parts:
            return ''.join(said)
    return None


def find(text):
    """The text in the chosen language, or None where it stays as it is."""
    if now == 'en' or not text or isinstance(text, Own):
        return None
    if text not in cache:
        if len(cache) > 3000:
            cache.clear()
        cache[text] = look(text)
    return cache[text]


def t(text):
    """For words that do not go to a GTK widget as they are."""
    got = find(text)
    if got is None:
        return text
    said = Said(got)
    said.source = str(text)
    return said


def strftime(fmt, when=None):
    """A date with the names and the order of the chosen language. when: struct_time or datetime."""
    when = when or time.localtime()
    if now == 'en':
        return when.strftime(fmt) if hasattr(when, 'strftime') else time.strftime(fmt, when)
    month, day = (when.month, when.weekday()) if hasattr(when, 'strftime') else (when.tm_mon, when.tm_wday)
    for theirs, ours in dates.get('order', {}).items():
        if theirs in fmt:
            fmt = fmt.replace(theirs, ours)
            break
    with_day = ('%d' in fmt or '%e' in fmt) and 'months_of' in dates
    names = {'%a': dates['days'][day], '%A': dates['weekdays'][day], '%b': dates['short'][month - 1],
             '%B': dates['months_of' if with_day else 'months'][month - 1]}
    for code, name in names.items():
        fmt = fmt.replace(code, name)
    return Own(when.strftime(fmt) if hasattr(when, 'strftime') else time.strftime(fmt, when))


LOCK = ('type your password', 'a key or a click wakes it', 'checking', 'Caps Lock is on', 'That is not it',
        'That is not it ({#0} tries)')


def lock_words():
    """For lib/eye/lock.c, one to a line: its sentences, the order of a date, the days from Monday, the months."""
    order = dates.get('order', {}).get('%A, %e %B', '%A, %e %B')
    return '\n'.join([*(exact.get(k) or next(into for p, _, into, _ in shapes if p.fullmatch(k.replace('{#0}', '2'))) for k in LOCK),
                      order, *dates['weekdays'], *dates.get('months_of', dates['months'])])


def bare(text):
    """Without accents, for the letters the bar can draw."""
    return ''.join(c for c in unicodedata.normalize('NFKD', text) if not unicodedata.combining(c))


# ---------------------------------------------------------------- GTK
def script(code):
    """What a label needs so that its characters get the shapes and the size of this language."""
    from gi.repository import Pango
    attrs = Pango.AttrList()
    if code in SCRIPTS:
        attrs.insert(Pango.attr_language_new(Pango.Language.from_string(SCRIPTS[code])))
    if code == 'ar':
        attrs.insert(Pango.attr_scale_new(1.12))  # its letters are small for their size
    return attrs


def symbol(widget):
    """A label whose text is the name of an icon, or a word drawn as one."""
    return widget.has_css_class('glyph') or widget.has_css_class('word')


def facing(text):
    """An Arabic sentence that begins with a Latin word still runs from right to left."""
    if now == 'ar':
        for c in text:
            kind = unicodedata.bidirectional(c)
            if kind in ('R', 'AL'):
                break
            if kind == 'L' and re.search('[\u0600-\u06ff]', text):
                return '\u200f' + text
    return text


def put(widget, slot, text):
    """Show a text on a widget and remember its English."""
    if slot == 'label' and symbol(widget):
        text = own(text)
    got = text if isinstance(text, Own) else find(text)
    said = widget.__dict__.get('said')
    if got is None:
        if said:
            said.pop(slot, None)
        got = text
    else:
        if said is None:
            said = widget.said = {}
        said[slot] = text
        if slot != 'markup':
            got = facing(got)
    gtk[slot, isinstance(widget, gtk['Button'])](widget, got)
    if slot == 'label' and (now in SCRIPTS or 'script' in widget.__dict__):
        child = widget.get_child() if isinstance(widget, gtk['Button']) else widget
        if isinstance(child, gtk['Label']):
            widget.script = now
            child.set_attributes(script(now) if now in SCRIPTS else None)


def again(widget):
    """Show every text below this widget in the language of now."""
    said = widget.__dict__.get('said') or {}
    if isinstance(widget, (gtk['Label'], gtk['Button'])) and not symbol(widget):
        button = isinstance(widget, gtk['Button'])
        slot = 'markup' if not button and widget.get_use_markup() else 'label'
        text = said.get(slot) or (widget.get_label() if slot == 'markup' else gtk['read', button](widget))
        if text:
            put(widget, slot, getattr(text, 'source', text))
    entry = isinstance(widget, gtk['Entry'])
    for slot, read in (('tooltip_text', 'get_tooltip_text'), *([('placeholder_text', 'get_placeholder_text')] if entry else [])):
        text = said.get(slot) or getattr(widget, read)()
        if text:
            put(widget, slot, getattr(text, 'source', text))
    if entry or isinstance(widget, gtk['Closed']) or isinstance(widget, gtk['Button']) and gtk['read', True](widget) is not None:
        return  # what is inside belongs to GTK or to the user
    if isinstance(widget, gtk['DrawingArea']):
        widget.queue_draw()
    child = widget.get_first_child()
    while child:
        again(child)
        child = child.get_next_sibling()


def use(code):
    """Change the language of every open window of this process."""
    if code == now:
        return
    load(code)
    if gtk:
        gtk['turn']()
        for top in list(gtk['Window'].get_toplevels()):
            again(top)
    for call in list(callers):
        call()


def changed(call):
    """call() after every change: for what is drawn, or made from parts."""
    callers.append(call)


def follow(mirror=True, watch=True):
    """Stand between this process and GTK. Before its first widget.

    mirror: a language written from right to left turns the window around.
    watch: change along when another process makes the choice."""
    global gtk
    if gtk:
        return
    from gi.repository import Gio, Gtk
    LTR, RTL = Gtk.TextDirection.LTR, Gtk.TextDirection.RTL
    Label, Button, Widget, Entry = Gtk.Label, Gtk.Button, Gtk.Widget, Gtk.Entry
    set_label = Label.set_label
    gtk = {'Label': Label, 'Button': Button, 'Window': Gtk.Window, 'DrawingArea': Gtk.DrawingArea,
           'Entry': Entry, 'Closed': (Gtk.PasswordEntry, Gtk.TextView, Gtk.Switch, Gtk.Scale),
           ('label', False): Label.set_text, ('label', True): Button.set_label, ('markup', False): Label.set_markup,
           ('read', False): Label.get_text, ('read', True): Button.get_label,
           'turn': lambda: Widget.set_default_direction(RTL if mirror and now == 'ar' else LTR)}
    for button in (False, True):
        gtk['tooltip_text', button] = Widget.set_tooltip_text
    gtk['placeholder_text', False] = Entry.set_placeholder_text
    read_button = Button.get_label

    Label.set_text = lambda w, text: put(w, 'label', text)
    Label.set_label = lambda w, text: set_label(w, text) if w.get_use_markup() else put(w, 'label', text)
    Label.set_markup = lambda w, text: put(w, 'markup', text)
    Button.set_label = lambda w, text: put(w, 'label', text)
    # Cards compare the label of a button with the word they gave it.
    Button.get_label = lambda w: str(getattr(w.__dict__.get('said', {}).get('label'), 'source',
                                             w.__dict__.get('said', {}).get('label')) or '') or read_button(w)
    Widget.set_tooltip_text = lambda w, text: put(w, 'tooltip_text', text)
    Entry.set_placeholder_text = lambda w, text: put(w, 'placeholder_text', text)

    fixed = Gtk.Scale, Gtk.ProgressBar, Gtk.LevelBar, Gtk.Switch  # the painter fills these from the left

    def between(cls):
        plain = cls.__init__

        def init(self, *args, **kw):
            late = {k: kw.pop(k) for k in ('label', 'tooltip_text', 'placeholder_text')
                    if k in kw and hasattr(self, 'set_' + k)}
            plain(self, *args, **kw)
            for k, text in late.items():
                if text is not None:
                    getattr(self, 'set_' + k)(text)
            if isinstance(self, fixed):
                self.set_direction(LTR)
        cls.__init__ = init
    made = [c for c in (Label, Button, Entry, Gtk.Box, Gtk.Window, Gtk.CheckButton, Gtk.Switch, Gtk.DrawingArea,
                        Gtk.Overlay, Gtk.Grid, Gtk.Picture) if '__init__' in vars(c)]
    for cls in (Widget, *made):
        between(cls)

    load(chosen())
    gtk['turn']()
    if watch:
        def look_again(*_):
            use(chosen())
        gtk['watch'] = Gio.File.new_for_path(str(dl.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
        gtk['watch'].connect('changed', look_again)


# ---------------------------------------------------------------- text drawn by hand
def drawn(cr, text):
    """A Pango layout in the font the context has now: its simple text calls know neither Arabic nor Chinese."""
    import gi
    gi.require_version('PangoCairo', '1.0')
    from gi.repository import Pango, PangoCairo
    layout = PangoCairo.create_layout(cr)
    font, face = Pango.FontDescription(), cr.get_font_face()
    font.set_family(getattr(face, 'get_family', lambda: 'sans')())
    font.set_absolute_size(cr.get_font_matrix().xx * Pango.SCALE)
    if getattr(face, 'get_weight', lambda: 0)():
        font.set_weight(Pango.Weight.BOLD)
    layout.set_font_description(font)
    layout.set_attributes(script(now))
    layout.set_text(facing(text), -1)
    return layout


def advance(cr, text):
    """How wide show_text() will be."""
    return cr.text_extents(text).x_advance if text.isascii() else drawn(cr, text).get_pixel_size()[0]


def show_text(cr, text):
    """Like cr.show_text(), for every script."""
    if text.isascii():
        cr.show_text(text)
        return
    from gi.repository import PangoCairo
    layout = drawn(cr, text)
    x, y = cr.get_current_point()
    cr.move_to(x, y - layout.get_baseline() / 1024)
    PangoCairo.show_layout(cr, layout)
