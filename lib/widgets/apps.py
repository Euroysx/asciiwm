#!/usr/bin/python3
"""Light mode for the apps of this login: the preference they ask for, their theme and its colours, all put back later."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / 'widgets')]
import awmlib as dl  # noqa: E402

SCHEMA = 'org.gnome.desktop.interface'
SHEETS = 'gtk-3.0/gtk.css', 'gtk-4.0/gtk.css'
SETTINGS = 'gtk-3.0/settings.ini', 'gtk-4.0/settings.ini'
KDE = 'kdeglobals'
HEX = re.compile('#[0-9a-fA-F]{6}')
TRIPLE = re.compile(r'\d{1,3},\d{1,3},\d{1,3}')


def config():
    return Path(os.environ.get('XDG_CONFIG_HOME') or Path.home() / '.config')


def notes():
    return dl.awm_state() / 'light-apps.json'


def themes():
    data = os.environ.get('XDG_DATA_HOME') or Path.home() / '.local/share'
    shared = (os.environ.get('XDG_DATA_DIRS') or '/usr/local/share:/usr/share').split(':')
    return [Path.home() / '.themes', *(Path(folder) / 'themes' for folder in (data, *shared) if folder)]


def partner(theme):
    """The light sister of a dark GTK theme, or the theme itself when it has none."""
    for light in ('', '-light', '-Light'):
        name = re.sub('[-_:][Dd]ark(?=$|[-_])', light, theme)
        if name != theme and (name == 'Adwaita' or any((folder / name).is_dir() for folder in themes())):
            return name
    return theme


def hexed(value):
    if HEX.fullmatch(value):
        return value.lower()
    if TRIPLE.fullmatch(value) and all(int(v) < 256 for v in value.split(',')):
        return '#%02x%02x%02x' % tuple(map(int, value.split(',')))
    return None


def turned(value):
    """A colour of a KDE scheme in light mode, written the way it was."""
    out = dl.paler(hexed(value))
    return out if value.startswith('#') else ','.join(map(str, bytes.fromhex(out[1:])))


def rows(text):
    group = ''
    for at, line in enumerate(text.splitlines(keepends=True)):
        if line.lstrip().startswith('['):
            group = line.strip()[1:-1]
        elif '=' in line and line.lstrip()[:1] not in ('#', ';'):
            key, _, value = line.partition('=')
            yield at, group, key.strip(), value.strip()


def lines(file, text):
    """[group, key, old, new] for each line that keeps apps dark."""
    found = list(rows(text))
    if file == KDE:
        ground = next((v for _, g, k, v in found if (g, k) == ('Colors:Window', 'BackgroundNormal')), '')
        if not hexed(ground) or dl.brightness(hexed(ground)) > .2:
            return []
        return [[g, k, v, turned(v)] for _, g, k, v in found if g.startswith(('Colors:', 'ColorEffects:', 'WM')) and hexed(v)]
    out = [[g, k, v, partner(v)] for _, g, k, v in found if k == 'gtk-theme-name']
    out += [[g, k, v, '0'] for _, g, k, v in found if k == 'gtk-application-prefer-dark-theme' and v.lower() in ('1', 'true')]
    return [row for row in out if row[2] != row[3]]


def exchange(text, changes):
    """Replace the values that still are what the first of each pair says."""
    wanted, out = {(g, k, old): new for g, k, old, new in changes}, text.splitlines(keepends=True)
    for at, group, key, value in list(rows(text)):
        if (group, key, value) in wanted:
            head, _, tail = out[at].partition('=')
            out[at] = head + '=' + tail.replace(value, wanted[group, key, value], 1)
    return ''.join(out)


def is_dark(sheet):
    ground = re.search(r'@define-color\s+(?:window_bg_color|theme_bg_color)\s+(#[0-9a-fA-F]{6})\s*;', sheet)
    return bool(ground) and dl.brightness(ground[1]) < .2


def read(file):
    """The text of a file we may change: not a link into somebody's dotfiles or a read-only system."""
    path = config() / file
    try:
        return None if path.is_symlink() or not os.access(path, os.W_OK) else path.read_bytes().decode()
    except (OSError, UnicodeDecodeError):
        return None


def write(file, text):
    path = config() / file
    fresh = path.with_name(f'.{path.name}.awm')
    fresh.write_bytes(text.encode())
    fresh.chmod(path.stat().st_mode & 0o777)
    fresh.replace(path)


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def desktop():
    from gi.repository import Gio
    source = Gio.SettingsSchemaSource.get_default()
    entry = source and source.lookup(SCHEMA, True)
    if not entry:
        return None
    settings = Gio.Settings.new(SCHEMA)
    return settings if entry.has_key('color-scheme') and settings.is_writable('color-scheme') else None


def tell():
    """Qt and KDE apps that are open read their colours again."""
    from gi.repository import Gio, GLib
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        bus.emit_signal(None, '/KGlobalSettings', 'org.kde.KGlobalSettings', 'notifyChange', GLib.Variant('(ii)', (0, 0)))
        bus.flush_sync(None)
    except GLib.Error:
        pass


def turn_light(saved):
    from gi.repository import Gio
    kept = {key: dict(saved.get(key) or {}) for key in ('desktop', 'lines', 'sheets')}
    fresh, settings = {}, desktop()
    if settings:
        for key, new in (('color-scheme', 'prefer-light'), ('gtk-theme', partner(settings.get_string('gtk-theme')))):
            if settings.get_string(key) != new:
                old = settings.get_user_value(key)
                kept['desktop'][key] = [old.get_string() if old else None, new]
    for file in (*SETTINGS, KDE):
        text = read(file)
        changes = lines(file, text) if text else []
        if changes:
            mine = {(g, k) for g, k, *_ in changes}
            kept['lines'][file] = [row for row in kept['lines'].get(file, []) if tuple(row[:2]) not in mine] + changes
            fresh[file] = exchange(text, changes)
    for file in SHEETS:
        text = read(file)
        if text and is_dark(text):
            fresh[file] = dl.shade(text)
            kept['sheets'][file] = [text, digest(fresh[file])]
    dl.write_json(notes(), kept)
    for file, text in fresh.items():
        write(file, text)
    if settings:
        for key, (_, new) in kept['desktop'].items():
            settings.set_string(key, new)
        Gio.Settings.sync()


def turn_back(saved):
    from gi.repository import Gio
    for file, changes in saved.get('lines', {}).items():
        text = read(file)
        if text is not None:
            write(file, exchange(text, [[g, k, new, old] for g, k, old, new in changes]))
    for file, (old, mark) in saved.get('sheets', {}).items():
        text = read(file)
        if text is not None and digest(text) == mark:
            write(file, old)
    settings = desktop()
    for key, (old, new) in saved.get('desktop', {}).items() if settings else ():
        if settings.get_string(key) == new:
            settings.reset(key) if old is None else settings.set_string(key, old)
    Gio.Settings.sync()
    notes().unlink(missing_ok=True)


def switch(wanted):
    dl.awm_state().mkdir(parents=True, exist_ok=True)
    with notes().with_suffix('.lock').open('a') as guard:
        fcntl.flock(guard, fcntl.LOCK_EX)
        try:
            saved = json.loads(notes().read_text())
        except (OSError, ValueError):
            saved = None
        if wanted():
            turn_light(saved or {})
        elif saved:
            turn_back(saved)
        else:
            return
    tell()


if __name__ == '__main__':
    switch(lambda: sys.argv[1:] != ['leave'] and dl.light(True) and dl.is_session())
