"""A card with tabs, pages behind them and one line of news below. Everything slow runs off GTK, one thing at a time."""
import subprocess as sp
import time

from kit import Gdk, GLib, Gtk, Poll, ROOT, buttons, clipped, label, row
import awmlib as dl
import lang


class Pages:
    def __init__(self, card, seconds=5):
        self.card, self.seconds = card, seconds
        self.all, self.tabs, self.hold, self.armed, self.busy, self.poll = {}, {}, 0, None, 0, None
        self.now, self.fresh = None, False
        self.bar = row(6)
        self.bar.set_homogeneous(True)
        card.body.append(self.bar)
        self.stack = Gtk.Stack(vexpand=True)
        card.body.append(self.stack)
        self.status = label('', 'small', wrap=True)
        card.body.append(self.status)
        key = Gtk.EventControllerKey()
        key.connect('key-pressed', self.escape)
        card.win.add_controller(key)

    def page(self, name, tab=None, read=lambda: None, draw=lambda data, done: None, parent=None, scroll=True):
        """(fixed part, scrolled part) of a new page. read runs off GTK, draw gets what it found."""
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        head = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        items = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        box.append(head)
        panel = Gtk.ScrolledWindow(vexpand=True, hscrollbar_policy=Gtk.PolicyType.NEVER, child=items)
        box.append(panel)
        slide = panel.get_vadjustment()
        slide.connect('changed', lambda _: slide.get_upper() > slide.get_page_size() + 1 and items.set_margin_end(12))
        self.stack.add_named(box, name)
        self.all[name] = dict(read=read, draw=draw, parent=parent, panel=panel, items=items)
        if tab:
            b = Gtk.Button(label=tab)
            b.connect('clicked', lambda _: self.go(name))
            b.get_child().set_ellipsize(3)
            self.bar.append(b)
            self.tabs[name] = b
        if parent:
            top = row(6)
            back = Gtk.Button(label='<', css_classes=['ghost'], tooltip_text='Back')
            back.connect('clicked', lambda _: self.go(self.all[name]['parent']))
            top.append(back)
            title = clipped('')
            top.append(title)
            head.append(top)
            self.all[name]['title'] = title
        return head, items

    def go(self, name, title=None):
        self.now, self.armed, self.fresh = name, None, True
        if title is not None:
            self.all[name]['title'].set_text(title)
        self.all[name]['items'].set_margin_end(0)
        self.stack.set_visible_child_name(name)
        lit = name
        while self.all[lit]['parent']:
            lit = self.all[lit]['parent']
        for key, b in self.tabs.items():
            (b.add_css_class if key == lit else b.remove_css_class)('primary')
        if time.monotonic() > self.hold:
            self.status.set_text('')
        if self.poll:
            self.poll.tick(lambda: None)

    def escape(self, _c, key, _code, _state):
        if key != Gdk.KEY_Escape:
            return False
        parent = self.all[self.now]['parent']
        if parent:
            self.go(parent)
        else:
            self.card.win.close()
        return True

    def say(self, text, seconds=9):
        self.hold = time.monotonic() + seconds
        self.status.set_text(text)

    def note(self, text):
        """The usual line of a page. News stay longer than that."""
        if time.monotonic() > self.hold and not self.busy:
            self.status.set_text(text)

    def work(self, job, text='', then=None):
        """job() runs off GTK and returns None or a sentence to show; then(what) runs in GTK."""
        self.busy += 1
        self.stack.set_sensitive(False)
        self.say(text, 90)

        def safe():
            try:
                return job(), then
            except Exception as error:
                print(repr(error), flush=True)
                return 'That did not work', None
        self.poll.tick(safe)

    def sure(self, what, text):
        """True on the second click."""
        if self.armed and self.armed[0] == what and time.monotonic() < self.armed[1]:
            self.armed = None
            return True
        self.armed = what, time.monotonic() + 5
        self.say(text, 5)
        return False

    def look(self):
        name = self.now
        try:
            return name, self.all[name]['read'](), None
        except Exception as error:
            print(repr(error), flush=True)
            return name, None, error

    def drawn(self, data, done):
        if done:
            said, then = done
            self.busy -= 1
            if not self.busy:
                self.stack.set_sensitive(True)
            self.say(said or '', 9 if said else 0)
            if then:
                then(said)
        name, found, error = data
        if name == self.now and not error:
            fresh, self.fresh = self.fresh, False
            self.all[name]['draw'](found, bool(done) or fresh)

    def run(self, first):
        self.go(first)
        self.poll = Poll(self.seconds, self.look, self.drawn)
        self.card.present(GLib.MainLoop())


def swap(row_of, text, act, css=()):
    b = Gtk.Button(label=text, css_classes=list(css))
    b.connect('clicked', lambda _: act())
    row_of.append(b)
    return b


def even(*pairs):
    """buttons() of one width that shorten a long word instead of making the card wider."""
    whole, made = buttons(*pairs)
    for b in made:
        b.get_child().set_ellipsize(3)
    return whole, made


def line(box, text, note='', tip=None):
    """One row: words, and a small remark at the end. Returns the row and the remark."""
    inner = row(8)
    words = clipped(text, 'option')
    if tip:
        words.set_tooltip_text(tip)
    inner.append(words)
    remark = label(note, 'small', 1)
    inner.append(remark)
    box.append(inner)
    return inner, remark


def toggle(box, text, tip, act):
    """A row with a switch. act(on) only runs when somebody moves it."""
    inner, _ = line(box, text, tip=tip)
    s = Gtk.Switch(valign=Gtk.Align.CENTER, tooltip_text=tip)
    s.known = None

    def moved(_, on):
        if s.known is not None and on != s.known:
            act(on)
        return False
    s.connect('state-set', moved)
    inner.append(s)
    s.row = inner
    return s


def set_switch(s, on):
    s.known = bool(on)
    dl.show_switch(s, on)


def back(s):
    """The change did not happen: show what is true."""
    GLib.idle_add(lambda: dl.show_switch(s, s.known) and False)


def pick(box, text, note, act, tip=None, lit=False):
    """A wide button for one choice of many. Returns the button and its remark."""
    inner = row(8)
    inner.append(clipped(text))
    remark = label(note, 'small', 1)
    inner.append(remark)
    b = Gtk.Button(child=inner, css_classes=['primary'] if lit else [], tooltip_text=tip)
    b.connect('clicked', lambda _: act())
    box.append(b)
    return b, remark


def light(b, on):
    (b.add_css_class if on else b.remove_css_class)('primary')


def title(box, text):
    box.append(label(text, 'tiny'))


def field(box, hint, act=None, secret=False):
    e = Gtk.PasswordEntry(show_peek_icon=True, hexpand=True) if secret else Gtk.Entry(hexpand=True)
    if secret:
        e.set_property('placeholder-text', lang.t(hint))
    else:
        e.set_placeholder_text(hint)
    e.add_css_class('field')
    if act:
        e.connect('activate', lambda _: act())
    box.append(e)
    return e


def start(*args):
    """Another program or card, on its own."""
    try:
        sp.Popen([str(ROOT / args[0]), *args[1:]], stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL, start_new_session=True)
    except OSError:
        pass


def choose_file(card, act):
    """The file dialog of the desktop."""
    def got(dialog, result):
        try:
            found = dialog.open_finish(result)
        except GLib.Error:
            return
        if found and found.get_path():
            act(found.get_path())
    dialog = Gtk.FileDialog(title=lang.t('Choose a file'))
    dialog.open(card.win, None, got)
