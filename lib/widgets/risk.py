#!/usr/bin/python3
"""Lot size from balance, risk and stop. Offline arithmetic only: it never reads or places trades."""
from decimal import Decimal, DecimalException

from kit import Card, GLib, Gtk, clipped, dl, label, row, task
from extra_models import lot_size
from gadgets import copy

card = Card('risk', 'CASTLE   /   TRADING', 'Risk calculator', dl.WIDGET_SIZES['risk'], close_escape=True)
STORE = dl.castle_state() / 'risk.json'
ROWS = (('balance', 'Balance', '1000', 'Your account balance'),
        ('risk', 'Risk %', '1', 'How much of the balance this trade may lose'),
        ('stop', 'Stop, points', '100', 'Distance from entry to stop loss'),
        ('value', 'Point value, 1 lot', '1', 'What one point is worth for 1.00 lot. See the symbol specification in MT5.'),
        ('minimum', 'Smallest lot', '0.01', 'Minimum volume of the symbol'),
        ('step', 'Lot step', '0.01', 'Volume step of the symbol'))
saved = dl.read_json(STORE, {}) or {}
entries, lots, timer = {}, None, 0
grid = Gtk.Grid(column_spacing=10, row_spacing=6)
card.body.append(grid)
for i, (key, name, default, tip) in enumerate(ROWS):
    text = label(name)
    text.set_hexpand(True)
    e = Gtk.Entry(text=str(saved.get(key, default)), width_chars=11, max_width_chars=11, xalign=1, tooltip_text=tip,
                  input_purpose=Gtk.InputPurpose.NUMBER, max_length=14)
    entries[key] = e
    grid.attach(text, 0, i, 1, 1)
    grid.attach(e, 1, i, 1, 1)
result = row(10)
size = label('', 'mid')
size.set_hexpand(True)
result.append(size)
take = Gtk.Button(label='Copy lots', css_classes=['primary'], valign=Gtk.Align.CENTER)
result.append(take)
card.body.append(result)
money, targets = clipped('', 'small'), clipped('', 'small')
card.body.append(money)
card.body.append(targets)


def save():
    global timer
    timer = 0
    dl.write_json(STORE, {k: e.get_text() for k, e in entries.items()})
    return False


def update(*_):
    global lots, timer
    lots = None
    try:
        n = {k: Decimal(e.get_text().replace(',', '.').replace(' ', '')) for k, e in entries.items()}
        if not all(v.is_finite() for v in n.values()):
            raise ValueError
        lots, risked, small = lot_size(**n)
    except (DecimalException, ValueError):
        size.set_text('—')
        money.set_text('Every number has to be above zero')
        targets.set_text('')
    else:
        lots = lots.quantize(n['step']) if n['step'] < 1 else lots
        size.set_text(f'{lots} lots')
        share = risked/n['balance']*100
        money.set_text(f'The smallest lot already risks {risked:,.2f} ({share:.2f}%)' if small else
                       f'Loses {risked:,.2f} at the stop ({share:.2f}%)')
        targets.set_text('Target ' + ' · '.join(f'{r}R +{risked*r:,.2f}' for r in (1, 2, 3)))
        if timer:
            GLib.source_remove(timer)
        timer = GLib.timeout_add(600, save)
    for w in (size, money):
        (w.add_css_class if lots is not None and small else w.remove_css_class)('warn')
    take.set_sensitive(lots is not None)


def clip(_):
    text = str(lots)
    task(lambda: copy(('text/plain;charset=utf-8', text.encode())),
         lambda ok: take.set_label('Copied' if ok else 'Copy failed') or GLib.timeout_add(1500, lambda: take.set_label('Copy lots') or False))


for e in entries.values():
    e.connect('changed', update)
take.connect('clicked', clip)
update()
card.present(GLib.MainLoop())
