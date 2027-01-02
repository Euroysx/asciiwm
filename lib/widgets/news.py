#!/usr/bin/python3
"""What is new, on one small card. It takes the place of the guide once after an update."""
import fcntl
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / 'widgets')]
import awmlib as dl  # noqa: E402

CHANGES = 'https://github.com/Euroysx/asciiwm/blob/main/CHANGELOG.md'
MOST = 5
NEWS = (
    ('1.12.1', (('Music styles', 'Settings → Bar → Music'),
                ('Flower rings and clock', 'Settings → Bar'),
                ('Keyboard languages', 'Settings → System → Keyboard'),
                ('Network controls', 'Wi-Fi → VPN, DNS or hotspot'),
                ('Hardware controls', 'Fans, power and keyboard light'))),
    ('1.12.0', (('Arrange windows', 'Alt+Shift+A to preview layouts'),
                ('Return to layout', 'Alt+W keeps manual resizes'),
                ('Sound and microphone', 'Right-click either icon on the bar'))),
    ('1.11.0', (('Lyrics', 'Click them on the bar for a big window'),
                ('Your bar, your order', 'Settings → Bar → Arrange'),
                ('Living island', 'Volume, songs and messages on the bar'),
                ('Eight new backgrounds', 'Settings → Look → Illusions'))),
    ('1.10.0', (('Fifteen new backgrounds', 'Settings → Look → Machines or Magic'),
                ('Auto-change', 'A new background every few minutes'),
                ('Settings window', 'Drag it by its title'))),
    ('1.9.5', (('Login screen', 'F4 there changes the background'),)),
    ('1.9.4', (('Light mode', 'Click the sun on the bar'),
               ('Games and videos', 'Older games and VLC open again'))),
    ('1.9.3', (('Fullscreen canvas', 'Alt+F11 when AsciiWm runs in a window', 'window'),)),
    ('1.9.2', (('App icons', 'Hover to see the original'),)),
    ('1.9.1', (('Calm background', 'Settings → Look → Animate'),)),
    ('1.9.0', (('A scene for every screen', 'Settings → Look'),)),
    ('1.8.4', (('ASCII files', 'Settings → Look'),)),
)


def number(version):
    return tuple(int(part) for part in str(version).split('.') if part.isdigit())


def told(now):
    """Every version up to this one, with the lines that count for how AsciiWm runs here."""
    window = not dl.is_session()
    known = [(version, [row[:2] for row in rows if window or 'window' not in row[2:]])
             for version, rows in NEWS if number(version) <= number(now)]
    return [(version, rows) for version, rows in known if rows]


def fresh(seen, now):
    """The lines between two versions, newest first. Without the old one: only the newest that has any."""
    known = told(now)
    if seen:
        known = [(version, rows) for version, rows in known if number(version) > number(seen)]
    else:
        known = known[:1]
    return [row for _, rows in known for row in rows][:MOST]


def version():
    try:
        said = subprocess.run([ROOT / 'asciiwm', '--version'], capture_output=True, text=True, timeout=5).stdout.split()
    except (OSError, subprocess.SubprocessError):
        return ''
    return said[1] if len(said) > 1 and number(said[1]) else ''


def take(now, claim=True):
    """What this user has not seen yet. Asking takes it, so it comes once."""
    path = dl.awm_state() / 'news.json'
    with path.with_suffix('.lock').open('a') as guard:
        fcntl.flock(guard, fcntl.LOCK_EX)
        kept = dl.read_json(path, None)
        kept = kept if isinstance(kept, dict) else None
        if not now or kept and kept.get('seen') == now and not kept.get('again'):
            return []
        if kept and kept.get('again'):
            rows = [row for _, rows in told(now) for row in rows][:MOST]
        elif kept or (ROOT / '.updated').is_file():
            rows = fresh((kept or {}).get('seen'), now)
        else:
            rows = []
        if claim or not rows:
            dl.write_json(path, {'seen': now})
        return rows


def again():
    path = dl.awm_state() / 'news.json'
    kept = dl.read_json(path, None)
    dl.write_json(path, {**(kept if isinstance(kept, dict) else {}), 'again': True})


CSS = """
window { background: #141b2a; color: #edf2ff; font-family: 'Google Sans Flex',sans-serif; border-radius: 18px; }
.main { padding: 26px 30px 25px; border: 1px solid #35435a; border-radius: 18px; }
.brand { color: #86e0d1; letter-spacing: 3px; font-size: 12px; font-weight: 750; }
.number { font-size: 40px; font-weight: 750; color: #86e0d1; }
.mark { color: #86e0d1; font-size: 13px; font-weight: 700; }
.what { color: #edf2ff; font-size: 13px; font-weight: 700; }
.where { color: #adbad3; font-size: 12px; }
button { background: #263449; color: #e8edff; border: 0; border-radius: 12px; min-height: 32px; padding: 3px 14px;
         box-shadow: none; font-weight: 600; font-size: 12px; }
button:hover { background: #374961; }
button.primary { background: #95e5d7; color: #0c3136; }
button.close { padding: 0; min-width: 30px; min-height: 30px; }
"""


def show(rows, now):
    os.environ.pop('AWM_NO_CASCADE', None)
    child = dict(os.environ)
    os.environ.setdefault('GSK_RENDERER', 'cairo')
    import gi
    gi.require_version('Gtk', '4.0')
    from gi.repository import Gdk, GLib, Gtk
    import chars
    import lang
    import tint
    GLib.set_prgname('awm-guide')
    Gtk.init()
    lang.follow()
    loop = GLib.MainLoop()
    lib = chars.painter() if dl.cards_ascii() else None
    style = Gtk.CssProvider()
    tint.css(style, CSS)
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
    win = Gtk.Window(title="AsciiWm · What's new", decorated=False, resizable=False)
    win.connect('close-request', lambda *_: loop.quit())
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, css_classes=['main'])

    def launch(*words):
        subprocess.Popen([ROOT / 'launch', *words], env=child, start_new_session=True)
        win.close()

    def button(text, look, act):
        b = Gtk.Button(label=text, css_classes=[look], hexpand=look != 'close')
        b.connect('clicked', lambda *_: act())
        return b

    head = Gtk.Box(spacing=14)
    word = (chars.heading('NEWS', lib), 'NEWS') if lib else None
    head.append(word[0] if word else Gtk.Label(label="WHAT'S NEW", css_classes=['brand']))
    head.append(Gtk.Box(hexpand=True))
    head.append(button('[x]' if lib else '×', 'close', win.close))
    box.append(head)
    box.append(chars.Big(now, 40, '#86e0d1') if lib else Gtk.Label(label=lang.own(now), xalign=0, css_classes=['number']))
    box.append(Gtk.Separator())
    grid = Gtk.Grid(column_spacing=14, row_spacing=10)
    for at, (what, where) in enumerate(rows):
        for column, (text, look) in enumerate((('[+]', 'mark'), (what, 'what'), (dl.keys(where), 'where'))):
            grid.attach(Gtk.Label(label=text, xalign=0, css_classes=[look]), column, at, 1, 1)
    box.append(grid)
    box.append(Gtk.Separator())
    foot = Gtk.Box(spacing=10, homogeneous=True)
    done = button('OK', 'primary', win.close)
    for b in (done, button('Guide', 'secondary', lambda: launch('--welcome')),
              button('All changes', 'secondary', lambda: launch('alt+b', CHANGES))):
        foot.append(b)
    box.append(foot)
    win.set_child(chars.dressed(box, word=word, lib=lib) if lib else box)
    keys = Gtk.EventControllerKey()
    keys.connect('key-pressed', lambda _c, key, *_: key == Gdk.KEY_Escape and (win.close() or True))
    win.add_controller(keys)
    win.present()
    done.grab_focus()
    loop.run()


def instead():
    """Called by the guide: show the news in its place when there are any."""
    now = version()
    rows = take(now)
    if rows:
        show(rows, now)
    return bool(rows)


if __name__ == '__main__':
    instead()
