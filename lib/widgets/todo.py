#!/usr/bin/python3
"""Todo list: persistent, keyboard-first, on the canvas."""
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import Card, label, row  # noqa: E402
import lang
from gi.repository import GLib, Gtk, Pango  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import awmlib as dl  # noqa: E402


def key(item):
    return item.get('id'), item.get('created'), item.get('text')


class Todo:
    def __init__(self):
        self.card = Card('todo', 'AWM   /   TODO', 'Today', (350, 420), resizable=True)
        self.items = dl.load_todo()
        self.seen = {key(i) for i in self.items}
        self.mtime = self._mtime()

        entry_row = row(spacing=6)
        self.card.body.append(entry_row)
        self.entry = Gtk.Entry(placeholder_text='Add an item…', hexpand=True)
        self.entry.connect('activate', lambda *_: self.add())
        entry_row.append(self.entry)
        add_b = Gtk.Button(label='Add', css_classes=['primary'])
        add_b.connect('clicked', lambda *_: self.add())
        entry_row.append(add_b)

        self.list = Gtk.ListBox()
        self.list.set_selection_mode(Gtk.SelectionMode.NONE)
        sw = Gtk.ScrolledWindow()
        sw.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        sw.set_vexpand(True)
        sw.set_child(self.list)
        self.card.body.append(sw)

        foot = row(spacing=8)
        self.card.body.append(foot)
        self.count = label('', 'small')
        self.count.set_hexpand(True)
        self.count.set_xalign(0)
        foot.append(self.count)
        clear_b = Gtk.Button(label='Clear done', css_classes=['ghost'])
        clear_b.connect('clicked', lambda *_: self.clear())
        foot.append(clear_b)

        self.rebuild()
        GLib.timeout_add_seconds(2, self.external_check)

    def _mtime(self):
        try:
            return dl.todo_path().stat().st_mtime
        except OSError:
            return 0.0

    def _save(self):
        # Keep what was added from outside since the last look, instead of writing over it.
        fresh = [i for i in dl.load_todo() if key(i) not in self.seen | {key(o) for o in self.items}]
        self.items += fresh
        self.seen |= {key(i) for i in self.items}
        dl.save_todo(self.items)
        self.mtime = 0 if fresh else self._mtime()  # 0: external_check shows them

    def rebuild(self):
        while True:
            row_ = self.list.get_row_at_index(0)
            if row_ is None:
                break
            self.list.remove(row_)
        for it in self.items:
            box = Gtk.Box(spacing=8)
            box.set_margin_top(3)
            box.set_margin_bottom(3)
            check = Gtk.CheckButton(active=bool(it.get('done')))
            box.append(check)
            text = GLib.markup_escape_text(it.get('text') or '')
            lab = label(lang.own(f'<s>{text}</s>' if it.get('done') else text), None, markup=True)
            lab.set_hexpand(True)
            lab.set_xalign(0)
            lab.set_wrap(True)
            lab.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
            box.append(lab)
            check.connect('toggled', self.toggle, it, lab)
            del_b = Gtk.Button(label='×', css_classes=['ghost'])
            del_b.set_valign(Gtk.Align.CENTER)
            del_b.connect('clicked', lambda _b, item=it: self.delete(item))
            box.append(del_b)
            row_ = Gtk.ListBoxRow()
            row_.set_child(box)
            self.list.append(row_)
        done = sum(1 for it in self.items if it.get('done'))
        self.count.set_text(f'{done} of {len(self.items)} done' if self.items else 'Nothing yet')

    def add(self):
        text = self.entry.get_text().strip()
        if not text:
            return
        self.items.append({'text': text, 'done': False, 'created': time.time()})
        self.entry.set_text('')
        self._save()
        self.rebuild()

    def toggle(self, check, it, lab=None):
        it['done'] = check.get_active()
        if lab is not None:
            text = GLib.markup_escape_text(it.get('text') or '')
            lab.set_markup(lang.own(f'<s>{text}</s>' if it['done'] else text))
        self._save()
        done = sum(1 for x in self.items if x.get('done'))
        self.count.set_text(f'{done} of {len(self.items)} done' if self.items else 'Nothing yet')

    def delete(self, it):
        self.items = [x for x in self.items if x is not it]
        self._save()
        self.rebuild()

    def clear(self):
        self.items = [x for x in self.items if not x.get('done')]
        self._save()
        self.rebuild()

    def external_check(self):
        if self._mtime() != self.mtime and not self.entry.has_focus():
            self.items = dl.load_todo()
            self.seen |= {key(i) for i in self.items}
            self.rebuild()
            self.mtime = self._mtime()
        return True


def main():
    t = Todo()
    loop = GLib.MainLoop()
    t.card.present(loop)


if __name__ == '__main__':
    main()
