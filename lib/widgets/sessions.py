#!/usr/bin/python3
"""Forex session clock: four cities, open/closed, countdown and overlap."""
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import Card, label, row  # noqa: E402
import lang
from gi.repository import GLib, Gtk  # noqa: E402

SESSIONS = [
    ('SYDNEY', 'Australia/Sydney', 7, 16),
    ('TOKYO', 'Asia/Tokyo', 9, 18),
    ('LONDON', 'Europe/London', 8, 17),
    ('NEW YORK', 'America/New_York', 8, 17),
]


def fmt_delta(delta: timedelta) -> str:
    secs = max(0, int(delta.total_seconds()))
    days, rem = divmod(secs, 86400)
    h, rem = divmod(rem, 3600)
    m = rem // 60
    if days:
        return f'{days}d {h}h'
    if h:
        return f'{h}h {m:02d}m'
    return f'{m}m'


def session_now(tz_name: str, start_h: int, end_h: int):
    now = datetime.now(ZoneInfo(tz_name))
    start = now.replace(hour=start_h, minute=0, second=0, microsecond=0)
    end = now.replace(hour=end_h, minute=0, second=0, microsecond=0)
    weekday = now.weekday() < 5
    if weekday and start <= now < end:
        frac = (now - start).total_seconds() / max(1, (end - start).total_seconds())
        return True, now, end, frac
    candidate = start if (weekday and now < start) else start + timedelta(days=1)
    while candidate.weekday() >= 5:
        candidate += timedelta(days=1)
    return False, now, candidate, 0.0


class SessionRow:
    def __init__(self, city: str, tz_name: str, start_h: int, end_h: int):
        self.city, self.tz, self.start_h, self.end_h = city, tz_name, start_h, end_h
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
        self.top = row(spacing=6)
        self.box.append(self.top)
        self.city_l = label(city, None)
        self.city_l.add_css_class('tiny')
        self.city_l.set_hexpand(False)
        self.top.append(self.city_l)
        self.time_l = label('', 'small')
        self.time_l.set_hexpand(True)
        self.time_l.set_xalign(0)
        self.top.append(self.time_l)
        self.pill = label('CLOSED', 'pill')
        self.pill.add_css_class('closed')
        self.top.append(self.pill)

        bottom = row(spacing=8)
        self.box.append(bottom)
        self.bar = Gtk.ProgressBar()
        self.bar.set_show_text(False)
        self.bar.set_size_request(-1, 4)
        self.bar.set_hexpand(True)
        self.bar.set_valign(Gtk.Align.CENTER)
        bottom.append(self.bar)
        self.count = label('', 'small')
        self.count.set_xalign(1)
        self.count.set_size_request(94, -1)
        bottom.append(self.count)

    def update(self):
        try:
            open_, now, edge, frac = session_now(self.tz, self.start_h, self.end_h)
        except ZoneInfoNotFoundError:
            self.time_l.set_text('install tzdata')
            return False
        self.time_l.set_text(now.strftime('%H:%M') + '  ' + (now.tzname() or ''))
        if open_:
            self.pill.set_text('OPEN')
            self.pill.remove_css_class('closed')
            self.pill.add_css_class('open')
            self.count.set_text('closes ' + fmt_delta(edge - now))
            self.bar.set_fraction(min(1.0, frac))
        else:
            self.pill.set_text('CLOSED')
            self.pill.remove_css_class('open')
            self.pill.add_css_class('closed')
            self.count.set_text('opens ' + fmt_delta(edge - now))
            self.bar.set_fraction(0.0)
        return open_


def main():
    card = Card('sessions', 'AWM   /   SESSIONS', 'Market clock', (330, 300))
    status = row(spacing=8)
    card.body.append(status)
    pill = label('CHECKING', 'pill')
    pill.add_css_class('closed')
    status.append(pill)
    utc = label('', 'small')
    utc.set_hexpand(True)
    utc.set_xalign(1)
    status.append(utc)

    rows = []
    for city, tz, sh, eh in SESSIONS:
        r = SessionRow(city, tz, sh, eh)
        rows.append(r)
        card.body.append(r.box)

    foot = label('', 'small')
    foot.set_xalign(0)
    card.body.append(foot)

    def tick():
        opens = [r.update() for r in rows]
        any_open = any(opens)
        pill.set_text('FOREX OPEN' if any_open else 'FOREX CLOSED')
        pill.remove_css_class('open' if not any_open else 'closed')
        pill.add_css_class('open' if any_open else 'closed')
        now_utc = datetime.now(timezone.utc)
        utc.set_text(lang.strftime('%H:%M UTC  %a %d %b', now_utc))
        bits = []
        if opens[2] and opens[3]:
            bits.append('London × New York overlap')
        elif opens[1] and opens[2]:
            bits.append('Tokyo × London overlap')
        bits.append('local ' + time.strftime('%H:%M'))
        foot.set_text('   ·   '.join(bits))
        return True

    import time
    tick()
    GLib.timeout_add_seconds(15, tick)
    loop = GLib.MainLoop()
    card.present(loop)


if __name__ == '__main__':
    main()
