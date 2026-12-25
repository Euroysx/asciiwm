#!/usr/bin/python3
"""Notes: a small persistent notebook on the canvas."""
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import Card, label  # noqa: E402
import lang
from gi.repository import GLib, Gtk, Gdk, Pango  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import awmlib as dl  # noqa: E402


def called(note):
    """The name of a note: the user's own, or our word for none."""
    title = note.get('title') or 'Untitled'
    return title if title == 'Untitled' else lang.own(title)


class Notes:
    def __init__(self):
        self.card = Card('notes', 'AWM   /   NOTES', 'Notebook', (640, 430), resizable=True)
        new_b = Gtk.Button(label='+', css_classes=['ghost'], tooltip_text='New note (Ctrl+N)')
        new_b.connect('clicked', lambda *_: self.new_note())
        self.card.action(new_b)
        del_b = Gtk.Button(label='−', css_classes=['ghost'], tooltip_text='Delete this note')
        del_b.connect('clicked', lambda *_: self.delete_note())
        self.card.action(del_b)

        self.status = label('', 'tiny')
        self.status.set_valign(Gtk.Align.CENTER)
        self.status.set_margin_end(6)
        self.card.actions.prepend(self.status)

        body = Gtk.Box(spacing=10)
        self.card.body.append(body)

        self.list = Gtk.ListBox()
        self.list.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.list.add_css_class('notes-list')
        sw = Gtk.ScrolledWindow()
        sw.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        sw.set_size_request(178, -1)
        sw.set_child(self.list)
        body.append(sw)

        self.text = Gtk.TextView()
        self.text.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.text.set_left_margin(12)
        self.text.set_right_margin(12)
        self.text.set_top_margin(10)
        self.text.set_bottom_margin(10)
        self.text.set_pixels_above_lines(2)
        self.text.set_pixels_below_lines(2)
        sw2 = Gtk.ScrolledWindow()
        sw2.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        sw2.set_hexpand(True)
        sw2.set_child(self.text)
        holder = Gtk.Overlay()
        holder.set_hexpand(True)
        holder.set_child(sw2)
        self.placeholder = label('Start typing…', 'small')
        self.placeholder.set_margin_top(12)
        self.placeholder.set_margin_start(14)
        self.placeholder.set_halign(Gtk.Align.START)
        self.placeholder.set_valign(Gtk.Align.START)
        self.placeholder.set_can_target(False)
        holder.add_overlay(self.placeholder)
        body.append(holder)

        self.notes = dl.load_notes()
        self.seen = {n.get('id') for n in self.notes}
        self.current = None
        self.loading = False
        self.dirty = False
        self.save_id = 0
        self.mtime = self._mtime()

        self.list.connect('row-selected', self.on_select)
        self.text.get_buffer().connect('changed', self.on_changed)
        self.card.win.connect('close-request', self.on_close)
        key = Gtk.EventControllerKey()
        key.connect('key-pressed', self.on_key)
        self.card.win.add_controller(key)

        if not self.notes:
            self.notes = [self._new_dict()]
            self._save()
        self.rebuild(select=self.notes[0]['id'])
        GLib.timeout_add_seconds(2, self.external_check)

    def _mtime(self):
        try:
            return dl.notes_path().stat().st_mtime
        except OSError:
            return 0.0

    def _save(self):
        """Keeps what was added from outside since the last look, instead of writing over it."""
        fresh = [n for n in dl.load_notes() if n.get('id') not in self.seen | {o.get('id') for o in self.notes}]
        self.notes += fresh
        self.seen |= {n.get('id') for n in self.notes}
        dl.save_notes(self.notes)
        self.mtime = 0 if fresh else self._mtime()  # 0: external_check shows them

    def _new_dict(self):
        now = time.time()
        return {'id': int(now * 1000), 'title': 'Untitled', 'body': '', 'updated': now}

    def _rows(self):
        return {getattr(row, 'note_id', None): row for row in self._all_rows()}

    def _all_rows(self):
        rows = []
        child = self.list.get_first_child()
        while child:
            rows.append(child)
            child = child.get_next_sibling()
        return rows

    def rebuild(self, select=None):
        self.loading = True
        while True:
            row = self.list.get_row_at_index(0)
            if row is None:
                break
            self.list.remove(row)
        self.row_labels = {}
        for n in self.notes:
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
            box.set_margin_top(3)
            box.set_margin_bottom(3)
            title = label(called(n), None)
            title.set_ellipsize(Pango.EllipsizeMode.END)
            title.set_xalign(0)
            title.set_size_request(150, -1)
            date = label(lang.strftime('%d %b %H:%M', time.localtime(n.get('updated', 0))), 'tiny')
            date.set_xalign(0)
            box.append(title)
            box.append(date)
            row = Gtk.ListBoxRow()
            row.set_child(box)
            row.note_id = n['id']
            self.list.append(row)
            self.row_labels[n['id']] = (title, date)
        self.loading = False
        target = select or self.current or (self.notes[0]['id'] if self.notes else None)
        if target is not None:
            for row in self._all_rows():
                if getattr(row, 'note_id', None) == target:
                    self.list.select_row(row)
                    break
        self.mtime = self._mtime()

    def note_by_id(self, nid):
        return next((n for n in self.notes if n.get('id') == nid), None)

    def on_select(self, _lb, row):
        if self.loading or row is None:
            return
        nid = getattr(row, 'note_id', None)
        n = self.note_by_id(nid)
        if not n:
            return
        self.flush()
        self.current = nid
        self.loading = True
        self.text.get_buffer().set_text(n.get('body') or '')
        self.loading = False
        self.update_placeholder()
        self.status.set_text('')
        self.text.grab_focus()

    def update_placeholder(self):
        self.placeholder.set_visible(self.text.get_buffer().get_char_count() == 0)

    def on_changed(self, _buf):
        if self.loading:
            return
        self.update_placeholder()
        self.dirty = True
        self.status.set_text('…')
        if not self.save_id:
            self.save_id = GLib.timeout_add(650, self.flush)

    def flush(self):
        self.save_id = 0
        if not self.dirty or self.current is None:
            return False
        n = self.note_by_id(self.current)
        if n:
            buf = self.text.get_buffer()
            body = buf.get_text(buf.get_start_iter(), buf.get_end_iter(), True)
            n['body'] = body
            n['title'] = dl.note_title(body)
            n['updated'] = time.time()
            self._save()
            row = self.row_labels.get(self.current)
            if row:
                row[0].set_text(called(n))
                row[1].set_text(lang.strftime('%d %b %H:%M', time.localtime(n['updated'])))
            self.status.set_text('saved')
        self.dirty = False
        return False

    def new_note(self):
        self.flush()
        n = self._new_dict()
        self.notes.insert(0, n)
        self._save()
        self.rebuild(select=n['id'])
        self.current = n['id']
        self.loading = True
        self.text.get_buffer().set_text('')
        self.loading = False
        self.update_placeholder()
        self.text.grab_focus()

    def delete_note(self):
        if self.current is None:
            return
        self.flush()
        self.notes = [n for n in self.notes if n.get('id') != self.current]
        if not self.notes:
            self.notes = [self._new_dict()]
        self._save()
        self.current = None
        self.rebuild(select=self.notes[0]['id'])
        self.status.set_text('deleted')

    def on_key(self, _c, keyval, _code, state):
        if keyval in (Gdk.KEY_n, Gdk.KEY_N) and state & Gdk.ModifierType.CONTROL_MASK:
            self.new_note()
            return True
        return False

    def external_check(self):
        mt = self._mtime()
        if mt != self.mtime and not self.dirty:
            self.notes = dl.load_notes()
            self.seen |= {n.get('id') for n in self.notes}
            self.rebuild(select=self.current)
        return True

    def on_close(self, *_):
        self.flush()
        return False


def main():
    n = Notes()
    loop = GLib.MainLoop()
    n.card.present(loop)


if __name__ == '__main__':
    main()
