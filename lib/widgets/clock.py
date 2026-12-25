#!/usr/bin/python3
"""Clock and date, as a quiet canvas desktop widget."""
import time
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import Card, dl, figure, label, row, MUTED  # noqa: E402
import lang
from gi.repository import GLib, Gtk  # noqa: E402


def main():
    card = Card('clock', 'AWM   /   CLOCK', 'Local time', (286, 214))
    time_l = figure('--:--')
    right = row(spacing=4)
    right.set_valign(Gtk.Align.END)
    sec_l = label(':--', 'mid', markup=False)
    sec_l.add_css_class('dim')
    right.append(sec_l)
    top = row(spacing=8)
    top.append(time_l)
    top.append(right)
    card.body.append(top)

    date_l = label('', 'small')
    card.body.append(date_l)

    sep = row()
    hour = row(spacing=8)
    hour.append(label('UTC', 'tiny'))
    utc_l = label('', 'small')
    utc_l.set_hexpand(True)
    utc_l.set_xalign(0)
    hour.append(utc_l)
    card.body.append(hour)

    zone = row(spacing=8)
    zone.append(label('ZONE', 'tiny'))
    zone_l = label('', 'small')
    zone_l.set_hexpand(True)
    zone_l.set_xalign(0)
    zone.append(zone_l)
    card.body.append(zone)

    def tick():
        now = time.localtime()
        time_l.set_text(dl.clock_text(now, half=False))
        sec_l.set_text((time.strftime(':%S', now) + ' ' + dl.clock_half(now)).strip())
        date_l.set_text(lang.strftime('%A %d %B %Y', now))
        utc_l.set_text(dl.clock_text(time.gmtime()) + lang.strftime('  %a %d %b', time.gmtime()))
        zone_l.set_text(time.strftime('%Z', now) + time.strftime('  ·  week %V', now))
        return True

    tick()
    GLib.timeout_add(1000, tick)
    loop = GLib.MainLoop()
    card.present(loop)


if __name__ == '__main__':
    main()
