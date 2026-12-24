#!/usr/bin/python3
from collections import deque
from kit import ASCII, Card, chars, GLib, Gtk, Poll, buttons, label, dl, row, cairo_rgba, RED, TEAL, BORDER
from gadgets import gateway, ping, loss

card = Card('network', 'AWM   /   CONNECTIVITY', 'Network stability', dl.WIDGET_SIZES['network'], close_escape=True)
samples = deque(maxlen=60)
mode = 'Pause'
version = 0


def select(name):
    global mode, version
    mode = name
    version += 1
    for b in tabs:
        if b.get_label() == name:
            b.add_css_class('primary')
        else:
            b.remove_css_class('primary')
    if name != 'Pause':
        samples.clear()
        chart.queue_draw()
        value.set_text('…')
        summary.set_text('Waiting for the first sample')
        footer.set_text('Gateway · local router' if name == 'Router' else 'Internet · Cloudflare 1.1.1.1')
        poll.tick()
    else:
        footer.set_text('Paused · choose Router or Internet (1.1.1.1)')


bar, tabs = buttons(*[(s, lambda name=s: select(name)) for s in ('Router', 'Internet', 'Pause')])
card.body.append(bar)
value = label('—', 'mid')
card.body.append(value)
chart = Gtk.DrawingArea(content_height=78, hexpand=True, vexpand=True)
card.body.append(chart)
summary = label('Last 60 probes  ·  one every 2 seconds', 'small')
footer = label('Choose Router or Internet (Cloudflare 1.1.1.1)', 'small')
card.body.append(summary)
card.body.append(footer)


def plot(_, cr, w, h):
    if ASCII:
        chars.plot(cr, w, h, samples, TEAL, max([10]+[v for v in samples if v is not None]), RED)
        return
    cr.set_source_rgba(*cairo_rgba(BORDER, .45))
    for i in range(4):
        cr.rectangle(0, i*(h-1)/3, w, 1)
    cr.fill()
    scale = max([10]+[v for v in samples if v is not None])
    for i, v in enumerate(samples):
        height = h if v is None else max(3, h*v/scale)
        cr.set_source_rgba(*cairo_rgba(RED if v is None else TEAL))
        cr.rectangle((60-len(samples)+i)*w/60, h-height, max(1,w/60-2), height)
        cr.fill()


def probe():
    generation, route = version, mode
    if route == 'Pause':
        return generation, None
    target = gateway() if route == 'Router' else '1.1.1.1'
    return generation, ping(target) if target else 'unavailable'


def draw(data, _):
    generation, sample = data
    if mode == 'Pause' or generation != version:
        return
    if sample == 'unavailable':
        value.set_text('No probe')
        summary.set_text('Check the route and ping permissions')
        return
    samples.append(sample)
    value.set_text('No reply' if sample is None else f'{sample:.1f} ms')
    valid = [v for v in samples if v is not None]
    avg = f'{sum(valid)/len(valid):.1f} ms' if valid else '—'
    summary.set_text(f'Avg {avg}   ·   {loss(samples):.1f}% loss   ·   {len(samples)} probes')
    chart.queue_draw()


chart.set_draw_func(plot)
poll = Poll(2, probe, draw)
card.present(GLib.MainLoop())
