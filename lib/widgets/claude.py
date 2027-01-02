#!/usr/bin/python3
import threading
import time

from kit import Card, GLib, Gtk, dl, empty, label, row
import codex_usage
import lang
import senses

card = Card('claude', 'AWM   /   AI', 'AI limits', dl.WIDGET_SIZES['claude'], close_escape=True)
rows = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
card.body.append(rows)
providers = [('Claude', dl.claude_meter, senses.claude_ask, senses.claude_known),
             ('OpenAI · Codex', dl.codex_meter, codex_usage.ask, codex_usage.known)]


def draw():
    empty(rows)
    now = time.time()
    for title, enabled, _, known in providers:
        if not enabled():
            continue
        data = known()
        head = row()
        brand = label(lang.own(title), 'title')
        brand.set_hexpand(True)
        head.append(brand)
        if data.get('time'):
            minutes = max(0, int(now - data['time']) // 60)
            head.append(label(f'Seen {minutes} min ago' if minutes else 'Seen just now', 'tiny', 1))
        rows.append(head)
        limits = data.get('limits') or []
        for text, (_, used, _) in zip(codex_usage.describe(limits, lang.t), limits):
            rows.append(label(lang.own(text), 'warn' if used >= 90 else 'small', wrap=True))
            rows.append(Gtk.ProgressBar(fraction=max(0, min(1, used / 100))))
        if data.get('problem') or not limits:
            rows.append(label(codex_usage.message(title, data), 'tiny', wrap=True))
    if rows.get_first_child() is None:
        rows.append(label('Turn it on in Settings, Bar', 'small'))
    return False


def refresh(ask):
    try:
        ask()
    finally:
        GLib.idle_add(draw)


def update():
    draw()
    for _, enabled, ask, _ in providers:
        if enabled():
            threading.Thread(target=refresh, args=(ask,), daemon=True).start()
    return True


update()
GLib.timeout_add_seconds(60, update)
card.present(GLib.MainLoop())
