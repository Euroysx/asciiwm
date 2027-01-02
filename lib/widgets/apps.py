#!/usr/bin/python3
"""Light mode for the apps of this login: the preference they ask for, their theme and its colours, all put back later."""
import colorsys
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / 'widgets')]
import awmlib as dl  # noqa: E402
import file_icons

SCHEMA = 'org.gnome.desktop.interface'
SHEETS = 'gtk-3.0/gtk.css', 'gtk-4.0/gtk.css'
SETTINGS = 'gtk-3.0/settings.ini', 'gtk-4.0/settings.ini'
KDE = 'kdeglobals'
COSMIC = 'cosmic/com.system76.CosmicFiles/v1/app_theme'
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


def picked(key, value):
    """What is selected gets a clear tint with dark words: some apps keep their own dark words on it."""
    if not key.startswith(('Background', 'Foreground')):
        return turned(value)
    hue, _, strength = colorsys.rgb_to_hls(*(v / 255 for v in bytes.fromhex(hexed(value)[1:])))
    out = '#10161f'
    if key.startswith('Background'):
        out = '#' + ''.join('%02x' % round(v * 255) for v in colorsys.hls_to_rgb(hue, .76 if key.endswith('Normal') else .86, strength))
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
        return [[g, k, v, picked(k, v) if g == 'Colors:Selection' else turned(v)] for _, g, k, v in found if g.startswith(('Colors:', 'ColorEffects:', 'WM')) and hexed(v)]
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


def both(sheet):
    """A sheet with its own part for light mode, and that part light: open apps then follow by themselves."""
    start = re.search(r'@media\s*\(\s*prefers-color-scheme\s*:\s*light\s*\)\s*\{', sheet)
    if not start:
        return None
    end, depth = start.end(), 1
    while end < len(sheet) and depth:
        depth += {'{': 1, '}': -1}.get(sheet[end], 0)
        end += 1
    part = sheet[start.start():end]
    return sheet[:start.start()] + dl.shade(part, True) + sheet[end:] if is_dark(part) else sheet


def sheets(kept, fresh, light):
    for file in SHEETS:
        text = read(file)
        new = both(text) if text else None
        if new is None and light and text and is_dark(text):
            new = dl.shade(text, True)
        if new and new != text:
            fresh[file] = new
            kept['sheets'][file] = [text, digest(new)]


def cosmic(text):
    """COSMIC Files asks no desktop but its own. An empty text takes the choice away again."""
    path = config() / COSMIC
    if path.is_symlink():
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    fresh = path.with_name('.app_theme.awm')
    fresh.write_text(text)
    fresh.replace(path)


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
        found = {}
        for _, group, key, _ in rows(read(KDE) or ''):
            if group.startswith(('Colors:', 'ColorEffects:', 'WM')) and '][' not in group:
                found.setdefault(group, []).append(key.encode())
        bus.emit_signal(None, '/kdeglobals', 'org.kde.kconfig.notify', 'ConfigChanged', GLib.Variant('(a{saay})', (found,)))
        bus.emit_signal(None, '/KGlobalSettings', 'org.kde.KGlobalSettings', 'notifyChange', GLib.Variant('(ii)', (0, 0)))
        bus.flush_sync(None)
    except GLib.Error:
        pass


def turn_light(saved):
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
    sheets(kept, fresh, True)
    theme = read(COSMIC)
    if shutil.which('cosmic-files') and theme != 'Light':
        kept['cosmic'] = theme or 'System'
    elif saved.get('cosmic'):
        kept['cosmic'] = saved['cosmic']
    dl.write_json(notes(), kept)
    if 'cosmic' in kept:
        cosmic('Light')
    for file, text in fresh.items():
        write(file, text)
    if settings:
        for key, (_, new) in kept['desktop'].items():
            settings.set_string(key, new)
        settings.sync()


def turn_back(saved):
    for file, changes in saved.get('lines', {}).items():
        text = read(file)
        if text is not None:
            write(file, exchange(text, [[g, k, new, old] for g, k, old, new in changes]))
    for file, (old, mark) in saved.get('sheets', {}).items():
        text = read(file)
        if text is not None and digest(text) == mark:
            write(file, old)
    if saved.get('cosmic') and read(COSMIC) == 'Light':
        cosmic(saved['cosmic'])
    settings = desktop()
    for key, (old, new) in saved.get('desktop', {}).items() if settings else ():
        if settings.get_string(key) == new:
            settings.reset(key) if old is None else settings.set_string(key, old)
    if settings:
        settings.sync()
    notes().unlink(missing_ok=True)


def stay_dark():
    """Dark apps that are ready for light mode while they are open."""
    kept, fresh = {'desktop': {}, 'lines': {}, 'sheets': {}}, {}
    sheets(kept, fresh, False)
    if fresh:
        dl.write_json(notes(), kept)
        for file, text in fresh.items():
            write(file, text)


def switch(wanted):
    """`wanted` says light, dark, or nothing when the login ends."""
    dl.awm_state().mkdir(parents=True, exist_ok=True)
    with notes().with_suffix('.lock').open('a') as guard:
        fcntl.flock(guard, fcntl.LOCK_EX)
        try:
            saved = json.loads(notes().read_text())
        except (OSError, ValueError):
            saved = None
        mode = wanted()
        if mode == 'light':
            turn_light(saved or {})
        else:
            if saved:
                turn_back(saved)
            if mode == 'dark':
                stay_dark()
    file_icons.follow(mode == 'light' or file_icons.paper())
    if saved or mode == 'light':
        tell()


if __name__ == '__main__':
    switch(lambda: None if sys.argv[1:] == ['leave'] or not dl.is_session() else 'light' if dl.light(True) else 'dark')
