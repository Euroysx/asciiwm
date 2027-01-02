from gi.repository import Gtk, Pango

import keyboards
import lang


def label(text, cls='', **kw):
    return Gtk.Label(label=text, xalign=kw.pop('xalign', 0), css_classes=cls.split(), **kw)


class List(Gtk.Box):
    def __init__(self, do, changed, session):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.do, self.changed = do, changed
        self.seen, self.layouts, self.controls = None, [], {}
        self.rows = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        self.append(self.rows)
        self.entry = Gtk.Entry(placeholder_text='Add a language or layout', hexpand=True)
        self.entry.connect('changed', lambda *_: self.look())
        self.entry.connect('activate', lambda *_: self.hits and self.entry.get_text().strip() and self.add(self.hits[0]))
        self.append(self.entry)
        self.found = Gtk.Grid(column_spacing=6, row_spacing=4, column_homogeneous=True)
        self.append(self.found)
        self.full = label('Four at most. Remove one to add another.', 'dim')
        self.append(self.full)
        self.keys = Gtk.Box(spacing=6)
        self.keys.append(label('Switch with'))
        for key, text in keyboards.KEYS.items():
            b = self.button('kbd-key-' + key, lang.own(text), lambda k=key: self.do(lambda: keyboards.switch_with(k)))
            b.set_hexpand(True)
            b.set_visible(session or key != 'super+space')
            self.keys.append(b)
        self.append(self.keys)
        self.hits = []

    def button(self, name, text, action, cls='', tip=None):
        b = Gtk.Button(child=label(text, xalign=.5, ellipsize=Pango.EllipsizeMode.END), css_classes=cls.split(), tooltip_text=tip)
        b.connect('clicked', lambda *_: action())
        self.controls[name] = b
        return b

    def add(self, pair):
        self.entry.set_text('')
        self.do(lambda: keyboards.add(pair))

    def look(self):
        while child := self.found.get_first_child():
            self.found.remove(child)
        self.controls = {k: b for k, b in self.controls.items() if not k.startswith('kbd-add-')}
        self.hits = keyboards.search(self.entry.get_text(), self.layouts, lang.now)
        for n, pair in enumerate(self.hits):
            text = keyboards.name(pair, lang.now)
            b = self.button('kbd-add-' + '-'.join(filter(None, pair)), lang.own('+ ' + text), lambda p=pair: self.add(p), tip=lang.own(text))
            b.set_hexpand(True)
            self.found.attach(b, n % 3, n // 3, 1, 1)
        if not self.hits:
            self.found.attach(label('Nothing here has that name', 'dim'), 0, 0, 3, 1)
        self.changed()

    def show(self, now, st):
        if not now:
            return
        layouts = now['layouts']
        using = keyboards.active(layouts, st)
        seen = layouts, using, now['switch'], now['taken'], lang.now
        if seen == self.seen:
            return
        self.seen, self.layouts = seen, layouts
        while child := self.rows.get_first_child():
            self.rows.remove(child)
        self.controls = {k: b for k, b in self.controls.items() if not k.startswith(('kbd-use-', 'kbd-up-', 'kbd-off-'))}
        letters = [keyboards.latin(*pair) for pair in layouts]
        for n, pair in enumerate(layouts):
            row = Gtk.Box(spacing=6)
            b = self.button(f'kbd-use-{n}', lang.own(keyboards.name(pair, lang.now)), lambda n=n: self.do(lambda: keyboards.use(n)),
                            'lit' if n == using else '', 'Type with this keyboard')
            b.set_hexpand(True)
            row.append(b)
            if len(layouts) > 1:
                up = self.button(f'kbd-up-{n}', '↑', lambda p=pair: self.do(lambda: keyboards.raise_up(p)), 'quiet',
                                 'Move up. The first one is used when you log in.')
                up.set_sensitive(n > 0)
                last = letters[n] and sum(letters) == 1
                off = self.button(f'kbd-off-{n}', '×', lambda p=pair: self.do(lambda: keyboards.remove(p)), 'quiet',
                                  'Shortcuts need one keyboard with Latin letters' if last else 'Remove')
                off.set_sensitive(not last)
                for b in (up, off):
                    b.set_size_request(34, -1)
                    row.append(b)
            self.rows.append(row)
        room = len(layouts) < keyboards.MOST
        self.entry.set_visible(room)
        self.found.set_visible(room)
        self.full.set_visible(not room)
        self.keys.set_visible(len(layouts) > 1)
        for key in keyboards.KEYS:
            b = self.controls['kbd-key-' + key]
            (b.add_css_class if key == now['switch'] else b.remove_css_class)('lit')
            b.set_sensitive(key not in now['taken'])
            b.set_tooltip_text('Another shortcut uses these keys' if key in now['taken'] else None)
        self.look()
