from gi.repository import Gtk

import awmlib as dl
import lang

NEAR = 6


def label(text, cls=''):
    return Gtk.Label(label=text, css_classes=cls.split())


class Board(Gtk.Overlay):
    def __init__(self, store, changed, choices=()):
        super().__init__()
        self.store, self.changed = store, changed
        self.chosen = self.held = self.goal = self.seen = None
        self.chips, self.places, self.hidden, self.absent = {}, [], set(), set()
        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        self.set_child(body)
        top = Gtk.Box(spacing=6)
        top.append(Gtk.Label(label='Drag a tool to its place. Or click it, then click the place.', xalign=0, hexpand=True, wrap=True,
                             css_classes=['dim']))
        for b in choices:
            top.append(b)
        body.append(top)
        row = Gtk.Box(spacing=8, homogeneous=True)
        row.set_direction(Gtk.TextDirection.LTR)
        self.heads, self.columns = [], []
        for n in range(len(dl.BAR_HOMES)):
            column = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, css_classes=['place'])
            head = self.button('', lambda n=n: self.send(n), 'quiet')
            chips = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3, vexpand=True)
            column.append(head)
            column.append(chips)
            self.heads.append(head)
            self.columns.append(chips)
            row.append(column)
        self.row = row
        body.append(row)
        self.off = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, css_classes=['place'])
        self.off_head = self.button('Not on the bar', self.drop_off, 'quiet')
        self.off.append(self.off_head)
        self.spare = Gtk.Grid(column_spacing=6, row_spacing=3, column_homogeneous=True)
        self.off.append(self.spare)
        self.nothing = label('Every tool is on the bar', 'dim')
        self.off.append(self.nothing)
        body.append(self.off)
        steps = Gtk.Box(spacing=6, homogeneous=True)
        steps.set_direction(Gtk.TextDirection.LTR)
        self.back = self.button('', lambda: self.step(-1))
        self.on = self.button('', lambda: self.step(1))
        self.switch = self.button('Take off the bar', self.flip)
        self.reset = self.button('Original places', lambda: self.keep([list(names) for names in dl.BAR_HOMES], self.hidden))
        for b in (self.back, self.on, self.switch, self.reset):
            steps.append(b)
        body.append(steps)
        self.marker = Gtk.Box(css_classes=['marker'])
        self.ghost = label('', 'ghost')
        self.ghost.set_halign(Gtk.Align.START)
        self.ghost.set_valign(Gtk.Align.START)
        self.ghost.set_can_target(False)
        self.ghost.set_visible(False)
        self.add_overlay(self.ghost)
        drag = Gtk.GestureDrag(button=1, propagation_phase=Gtk.PropagationPhase.CAPTURE)
        drag.connect('drag-begin', self.press)
        drag.connect('drag-update', self.carry)
        drag.connect('drag-end', self.release)
        drag.connect('cancel', lambda *_: self.let_go())
        self.add_controller(drag)

    @staticmethod
    def button(text, action, cls=''):
        b = Gtk.Button(label=text, css_classes=cls.split())
        b.connect('clicked', lambda *_: action())
        return b

    def show(self, places, hidden, tall, absent=()):
        now = places, hidden, tall, set(absent)
        if self.held or now == self.seen:
            return
        self.seen, self.places, self.hidden, self.absent = now, places, set(hidden), set(absent)
        for head, text in zip(self.heads, dl.BAR_FLOORS if tall else dl.BAR_PLACES):
            head.set_label(text)
        self.back.set_label('↑' if tall else '←')
        self.on.set_label('↓' if tall else '→')
        self.back.set_tooltip_text('One step up' if tall else 'One step to the left')
        self.on.set_tooltip_text('One step down' if tall else 'One step to the right')
        for box in (*self.columns, self.spare):
            while child := box.get_first_child():
                box.remove(child)
        self.chips = {}
        words = {**dl.BAR_PARTS, **dl.BAR_FIXED}
        spare = 0
        for column, names in zip(self.columns, places):
            for name in names:
                if name in self.absent:
                    continue
                chip = self.chips[name] = self.button(words[name], lambda n=name: self.choose(n), 'chip')
                chip.set_cursor_from_name('grab')
                if name in self.hidden:
                    chip.set_hexpand(True)
                    self.spare.attach(chip, spare % 6, spare // 6, 1, 1)
                    spare += 1
                else:
                    column.append(chip)
        self.nothing.set_visible(not spare)
        self.spare.set_visible(bool(spare))
        if self.chosen not in self.chips:
            self.chosen = None
        self.mark()

    def mark(self):
        for name, chip in self.chips.items():
            (chip.add_css_class if name == self.chosen else chip.remove_css_class)('lit')
        on = bool(self.chosen) and self.chosen not in self.hidden
        for b in (self.back, self.on):
            b.set_sensitive(on)
        self.switch.set_label('Take off the bar' if on or not self.chosen else 'Put on the bar')
        self.switch.set_sensitive(bool(self.chosen) and self.chosen not in dl.BAR_FIXED)
        self.reset.set_sensitive([tuple(names) for names in self.places] != list(dl.BAR_HOMES))
        self.changed()

    def choose(self, name):
        self.chosen = None if name == self.chosen else name
        self.mark()

    def keep(self, places, hidden):
        tall = self.seen[2]
        self.store(places, sorted(hidden))
        self.show(places, set(hidden), tall, self.absent)

    def only(self, hidden):
        if self.seen:
            self.keep(self.places, set(hidden))

    def send(self, place):
        if self.chosen:
            self.keep(dl.bar_moved(self.places, self.chosen, place), self.hidden - {self.chosen})

    def drop_off(self):
        if self.chosen and self.chosen not in dl.BAR_FIXED:
            self.keep(self.places, self.hidden | {self.chosen})

    def flip(self):
        if self.chosen and self.chosen not in dl.BAR_FIXED:
            self.keep(self.places, self.hidden ^ {self.chosen})

    def step(self, by):
        if self.chosen:
            self.keep(dl.bar_step(self.places, self.chosen, by, self.hidden | self.absent), self.hidden)

    def box(self, w):
        ok, b = w.compute_bounds(self)
        return (b.get_x(), b.get_y(), b.get_width(), b.get_height()) if ok and w.get_mapped() else None

    def press(self, gesture, x, y):
        self.start, self.moving = (x, y), False
        self.held = None
        for name, chip in self.chips.items():
            b = self.box(chip)
            if b and b[0] <= x < b[0] + b[2] and b[1] <= y < b[1] + b[3]:
                self.held = name

    def carry(self, gesture, dx, dy):
        if not self.held or not self.moving and abs(dx) + abs(dy) < NEAR:
            return
        if not self.moving:
            self.moving, self.chosen = True, self.held
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            self.ghost.set_text(self.chips[self.held].get_label())
            self.ghost.set_visible(True)
            self.mark()
        x, y = self.start[0] + dx, self.start[1] + dy
        self.ghost.set_margin_start(max(0, round(x) + 10))
        self.ghost.set_margin_top(max(0, round(y) + 8))
        self.aim(x, y)
        self.changed()

    def aim(self, x, y):
        self.goal = None
        off, row = self.box(self.off), self.box(self.row)
        if off and y >= off[1] - 4:
            if self.held not in dl.BAR_FIXED:
                self.goal = 'off', None
        elif row:
            place = max(0, min(len(self.columns) - 1, int((x - row[0]) / max(1, row[2]) * len(self.columns))))
            before = None
            for name in self.places[place]:
                b = name != self.held and name not in self.hidden and name in self.chips and self.box(self.chips[name])
                if b and y < b[1] + b[3] / 2:
                    before = name
                    break
            self.goal = place, before
        self.point()

    def point(self):
        old = self.marker.get_parent()
        if old:
            old.remove(self.marker)
        (self.off.add_css_class if self.goal and self.goal[0] == 'off' else self.off.remove_css_class)('goal')
        if not self.goal or self.goal[0] == 'off':
            return
        place, before = self.goal
        column = self.columns[place]
        if before:
            column.insert_child_after(self.marker, self.chips[before].get_prev_sibling())
        else:
            column.append(self.marker)

    def let_go(self):
        self.goal, self.held, self.moving = None, None, False
        self.ghost.set_visible(False)
        self.point()
        self.changed()

    def release(self, gesture, dx, dy):
        name, goal, moved = self.held, self.goal, self.moving if self.held else False
        self.let_go()
        if not moved or not goal:
            return
        if goal[0] == 'off':
            self.keep(self.places, self.hidden | {name})
        else:
            self.keep(dl.bar_moved(self.places, name, *goal), self.hidden - {name})
