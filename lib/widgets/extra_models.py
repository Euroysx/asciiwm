"""Offline data models, independent of GTK."""
import re
from datetime import timedelta, timezone
from decimal import Decimal, DecimalException, localcontext
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError


def calculate(text):
    """Decimal arithmetic with precedence; % divides the preceding value by 100."""
    if not text or len(text) > 120:
        raise ValueError('Enter a shorter expression')
    text = text.translate(str.maketrans('×÷−', '*/-'))
    tokens = re.findall(r'[0-9]+(?:\.[0-9]*)?|\.[0-9]+|\S', text)
    pos = 0

    def take(token):
        nonlocal pos
        if pos < len(tokens) and tokens[pos] == token:
            pos += 1
            return True
        return False

    def factor():
        nonlocal pos
        if take('-'):
            return -factor()
        if take('+'):
            return factor()
        if take('('):
            x = add()
            if not take(')'):
                raise ValueError('Missing )')
        elif pos < len(tokens) and tokens[pos][0] in '.0123456789':
            x = Decimal(tokens[pos])
            pos += 1
        else:
            raise ValueError('Expected a number')
        return x / 100 if take('%') else x

    def product():
        x = factor()
        while True:
            if take('*'):
                x *= factor()
            elif take('/'):
                y = factor()
                if y == 0:
                    raise ValueError('Cannot divide by zero')
                x /= y
            else:
                return x

    def add():
        x = product()
        while True:
            if take('+'):
                x += product()
            elif take('-'):
                x -= product()
            else:
                return x

    with localcontext() as ctx:
        ctx.prec = 20
        try:
            result = add()
        except DecimalException as exc:
            raise ValueError('Check the expression') from exc
        if pos != len(tokens):
            raise ValueError('Check the expression')
        if result and abs(result.adjusted()) > 45:
            raise ValueError('Outside display range')
        return format(result.normalize(), 'f') if result else '0'


CITIES = [('UTC', 'UTC'), ('New York', 'America/New_York'), ('London', 'Europe/London'),
          ('Dubai', 'Asia/Dubai'), ('Tokyo', 'Asia/Tokyo'), ('Sydney', 'Australia/Sydney')]


def city_times(now, hours):
    instant = now.astimezone(timezone.utc) + timedelta(hours=hours)
    for city, key in CITIES:
        try:
            zone = timezone.utc if key == 'UTC' else ZoneInfo(key)
        except ZoneInfoNotFoundError:
            yield city, None
        else:
            yield city, instant.astimezone(zone)


def elapsed_text(ms):
    minutes, rest = divmod(ms // 10, 6000)
    return f'{minutes:02d}:{rest // 100:02d}.{rest % 100:02d}'


class Watch:
    """Persist only transitions. Monotonic timestamps are valid for one boot."""
    def __init__(self, saved, boot, now):
        self.boot = boot
        if not isinstance(saved, dict):
            saved = {}
        self.base = saved.get('base', 0)
        if type(self.base) is not int or self.base < 0:
            self.base = 0
        self.start = saved.get('start') if boot and saved.get('boot') == boot else None
        self.laps = saved.get('laps', [])
        if not isinstance(self.laps, list) or not all(
                type(t) is int and 0 <= t <= self.base for t in self.laps):
            self.laps = []
        if type(self.start) is not int or not 0 <= self.start <= now:
            self.start = None

    def elapsed(self, now):
        return self.base + (now - self.start if self.start is not None else 0)

    def toggle(self, now):
        if self.start is None:
            self.start = now
        else:
            self.base = self.elapsed(now)
            self.start = None

    def lap(self, now):
        if self.start is not None:
            self.base = self.elapsed(now)
            self.start = now
            self.laps.append(self.base)

    def snapshot(self):
        return dict(boot=self.boot, base=self.base, start=self.start, laps=self.laps)


def lot_size(balance, risk, stop, value, minimum, step):
    """(lots, money at risk, too_small). Rounds down to the lot step, so the risk is never exceeded.

    `value` is what one point is worth for one lot."""
    if min(balance, risk, stop, value, minimum, step) <= 0 or risk > 100:
        raise ValueError('Every number has to be above zero')
    money = balance*risk/100
    lots = (money/(stop*value)/step).to_integral_value(rounding='ROUND_FLOOR')*step
    small = lots < minimum
    lots = minimum if small else lots
    return lots, lots*stop*value, small
