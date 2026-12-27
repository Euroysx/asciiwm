"""AsciiWm Files: original terminal artwork and a reversible per-user icon theme."""
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import subprocess as sp
import sys
import tempfile

NAME = 'AsciiWm-Files'
DATA = Path(os.environ.get('XDG_DATA_HOME') or Path.home()/'.local/share')
CONFIG = Path(os.environ.get('XDG_CONFIG_HOME') or Path.home()/'.config')
STATE = Path(os.environ.get('XDG_STATE_HOME') or Path.home()/'.local/state')/'awm'
SAVE = STATE/'file-icons.json'
THEME = DATA/'icons'/NAME
SIZES = (16, 22, 24, 32, 48, 64, 96, 128, 256, 512)
CYAN, SKY, MINT, GOLD, RED, LILAC, PINK = '4ce2f5', '72afff', '54ebb0', 'ffca60', 'ff7365', 'b598ff', 'ff89c5'
PLACES = {
    'folder': (CYAN, '>_', 'inode-directory directory folder-new folder-closed system-file-manager'),
    'folder-open': (CYAN, '../', 'folder-visiting folder-drag-accept folder-open-recent'),
    'user-home': (GOLD, '~/', 'folder-home home start-here'),
    'folder-download': (MINT, 'v_', 'folder-downloads user-download'),
    'folder-documents': (SKY, '==', 'folder-document user-documents'),
    'folder-pictures': (PINK, '/^', 'folder-images folder-photos user-pictures'),
    'folder-videos': (LILAC, '|>', 'folder-video folder-movies user-videos'),
    'folder-music': (MINT, '()~', 'folder-sound user-music'),
    'folder-publicshare': (SKY, '@', 'folder-public folder-shared folder-share folder-remote folder-network'),
    'folder-templates': (GOLD, '{}', 'folder-development folder-code'),
    'user-desktop': (CYAN, '[]', 'folder-desktop desktop'),
    'user-trash': (RED, 'XX', 'user-trash-full trash-empty trash-full'),
    'folder-locked': (RED, '##', 'folder-encrypted folder-private folder-locked-open'),
    'folder-favorites': (GOLD, '**', 'user-bookmarks starred favorites'),
    'folder-recent': (LILAC, '..', 'document-open-recent user-recent'),
    'drive-harddisk': (SKY, 'HD', 'drive-harddisk-solidstate drive-removable-media media-removable computer system-filemanager drive-harddisk-root drive-harddisk-usb'),
    'media-flash': (MINT, 'USB', 'drive-removable-media-usb media-flash-sd-mmc media-flash-usb'),
    'network-workgroup': (CYAN, '://', 'network-server network-wired folder-cloud network'),
}
FILES = {
    'unknown': (SKY, '...', 'application-octet-stream application-x-generic application-unknown gnome-fs-regular text-x-generic-template empty application-x-zerosize inode-x-empty'),
    'text-x-generic': (CYAN, 'TXT', 'text-plain text-x-log text-directory'),
    'text-x-script': (MINT, '>_', 'application-x-shellscript text-x-shellscript text-x-command'),
    'text-x-source': (MINT, '</>', 'text-x-csrc text-x-c++src text-x-java text-x-rust text-x-go'),
    'text-x-python': (GOLD, 'PY', 'text-x-python3 application-x-python-code'),
    'text-html': (RED, '<>', 'application-xhtml+xml'),
    'text-css': (SKY, 'CSS', ''), 'text-markdown': (SKY, 'MD', 'text-x-markdown'),
    'application-json': (GOLD, '{:}', 'application-ld+json'), 'application-xml': (MINT, 'XML', 'text-xml'),
    'application-javascript': (GOLD, 'JS', 'text-javascript application-x-javascript'),
    'application-pdf': (RED, 'PDF', 'application-postscript'),
    'application-x-executable': (MINT, './', 'application-x-sharedlib application-x-ms-dos-executable application-x-msdownload application-x-desktop application-vnd.microsoft.portable-executable'),
    'application-x-compressed-tar': (GOLD, 'ZIP', 'package-x-generic application-zip application-x-zip application-x-tar application-x-7z-compressed application-vnd.rar application-x-rar application-gzip'),
    'application-x-package': (RED, 'PKG', 'application-x-rpm application-vnd.debian.binary-package application-vnd.android.package-archive'),
    'application-x-cd-image': (LILAC, 'ISO', 'media-optical application-x-iso9660-image'),
    'application-epub+zip': (GOLD, 'BK', 'application-x-mobipocket-ebook'),
    'audio-x-generic': (MINT, '()~', ''), 'audio-x-wav': (MINT, 'WAV', 'audio-wav'),
    'audio-mpeg': (MINT, 'MP3', 'audio-mp3'),
    'audio-flac': (MINT, 'FLAC', 'audio-x-flac'), 'audio-ogg': (MINT, 'OGG', 'application-ogg'),
    'video-x-generic': (LILAC, '|>', 'video-mpeg video-x-msvideo'), 'video-mp4': (LILAC, 'MP4', ''),
    'video-x-matroska': (LILAC, 'MKV', ''), 'image-x-generic': (PINK, 'IMG', ''),
    'image-jpeg': (PINK, 'JPG', 'image-jpg'), 'image-png': (PINK, 'PNG', ''), 'image-gif': (PINK, 'GIF', ''),
    'image-svg+xml': (PINK, 'SVG', 'image-svg+xml-compressed'), 'image-webp': (PINK, 'WEB', ''),
    'font-x-generic': (GOLD, 'Aa', 'application-x-font-ttf application-x-font-otf'),
    'x-office-document': (SKY, 'DOC', 'application-msword application-rtf'),
    'x-office-spreadsheet': (MINT, 'XLS', 'application-vnd.ms-excel'), 'text-csv': (MINT, 'CSV', ''),
    'x-office-presentation': (RED, 'PPT', 'application-vnd.ms-powerpoint'),
    'x-office-calendar': (GOLD, 'DAY', 'text-calendar'), 'x-office-address-book': (CYAN, '@', 'text-vcard message-rfc822'),
    'application-x-sqlite3': (LILAC, 'DB', 'application-sql application-vnd.sqlite3'),
    'application-pgp-encrypted': (GOLD, 'KEY', 'application-pgp-keys application-pkix-cert'),
    'text-x-config': (CYAN, 'CFG', 'application-toml application-yaml text-yaml application-x-yaml text-x-ini'),
    'inode-symlink': (CYAN, '->', 'emblem-symbolic-link'),
}


def art(path, name, size):
    """A cut corner, a raised tab and a little console, drawn on a 64-unit grid."""
    import cairo
    folder = name in PLACES
    colour, word, _ = (PLACES if folder else FILES)[name]
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    c = cairo.Context(surface)
    c.scale(size/64, size/64)
    c.set_line_join(cairo.LINE_JOIN_ROUND)
    c.select_font_face('DejaVu Sans Mono', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)

    def ink(hexcode, opacity=1):
        c.set_source_rgba(*(int(hexcode[i:i+2], 16)/255 for i in (0, 2, 4)), opacity)

    def plate(points, fill, edge, width=1.8):
        c.new_path()
        for point in points:
            c.line_to(*point)
        c.close_path()
        ink(fill)
        c.fill_preserve()
        ink(edge)
        c.set_line_width(width if size >= 32 else 3)
        c.stroke()

    def type_at(x, y, text, height, opacity=1, center=False):
        c.set_font_size(height)
        left, top, w, h = c.text_extents(text)[:4]
        if center:
            x, y = x-left-w/2, y-top-h/2
        ink(colour, opacity)
        c.move_to(x, y)
        c.show_text(text)

    if folder:
        plate([(4, 10), (24, 10), (30, 16), (58, 16), (58, 53), (4, 53)], '152435', colour)
        if size >= 32:
            type_at(7, 20, '///', 10)
        plate([(3, 24), (55, 24), (61, 19), (58, 54), (54, 57), (6, 57)], '0b1422', colour, 2.3)
        if size >= 48:
            type_at(9, 33, '. : . . : .', 6, .68)
            type_at(42, 54, '///', 7, .65)
        type_at(31, 42 if size >= 48 else 40, word, 22 if len(word)<3 else 19, center=True)
    else:
        plate([(10, 4), (40, 4), (54, 18), (54, 60), (10, 60)], '0b1422', colour, 2.2)
        plate([(40, 5), (53, 18), (40, 18)], '213449', colour, 1.6)
        if size >= 40:
            type_at(14, 17, '#!_', 10)
            type_at(14, 25, '::..::::', 7, .65)
            type_at(15, 55, '---  ++', 8, .72)
        type_at(32, 38 if size >= 40 else 35, word, min(22, 58/len(word)), center=True)
    surface.write_to_png(str(path))


def names():
    """Cover local shared-mime-info types and aliases, without using them as paths unchecked."""
    mapping = {}
    for key, (_, _, aliases) in {**PLACES, **FILES}.items():
        for alias in [key, *aliases.split()]:
            mapping[alias] = key
    roots = [DATA] + [Path(p) for p in os.getenv('XDG_DATA_DIRS', '/usr/local/share:/usr/share').split(':') if p]
    generic, types, aliases = {}, set(), {}
    for root in reversed(roots):
        for name in ('types', 'aliases', 'generic-icons'):
            try:
                lines = (root/'mime'/name).read_text().splitlines()
            except (OSError, UnicodeError):
                continue
            for line in lines:
                if name == 'types':
                    types.add(line)
                elif name == 'generic-icons' and ':' in line:
                    key, value = line.split(':', 1)
                    generic[key] = value
                elif name == 'aliases' and len(line.split()) == 2:
                    key, value = line.split()
                    aliases[key] = value
    for mime in sorted(types | aliases.keys()):
        target = aliases.get(mime, mime)
        if not re.fullmatch(r'[a-z0-9.+_-]+/[a-zA-Z0-9.+_-]{1,180}', mime):
            continue
        group = target.split('/')[0]+'-x-generic'
        default = mapping.get(generic.get(target), mapping.get(group, 'unknown'))
        if target.startswith('text/x-') and default == 'text-x-generic':
            default = 'text-x-source'
        key = mapping.get(target.replace('/', '-'), default)
        mapping.setdefault(mime.replace('/', '-'), key)
    for alias, source in list(mapping.items()):
        if source in PLACES:
            mapping.setdefault(alias+'-symbolic', source)
    return mapping


def install(inherits):
    folder = THEME.parent
    folder.mkdir(parents=True, exist_ok=True)
    if THEME.is_symlink() or (THEME.exists() and not (THEME/'.awm-generated').is_file()):
        raise ValueError(f'Not an AsciiWm theme: {THEME}')
    parents = [n for n in dict.fromkeys([*inherits, 'Adwaita', 'breeze', 'hicolor'])
               if n and n != NAME and re.fullmatch(r'[\w .+-]+', n) and n not in ('.', '..')]
    mapping = names()
    with tempfile.TemporaryDirectory(dir=folder, prefix='.awm-files-') as tmp:
        new = Path(tmp)/NAME
        new.mkdir()
        sections = {}
        for size in SIZES:
            sub = f'{size}x{size}'
            dest = new/sub
            dest.mkdir()
            sections[sub] = f'[{sub}]\nSize={size}\nType=Fixed\n'
            for key in set(mapping.values()):
                art(dest/(key+'.png'), key, size)
            for alias, key in mapping.items():
                if alias != key:
                    try:
                        (dest/(alias+'.png')).hardlink_to(dest/(key+'.png'))
                    except OSError:
                        (dest/(alias+'.png')).symlink_to(key+'.png')
        (new/'.awm-generated').touch()
        (new/'index.theme').write_text('[Icon Theme]\nName=AsciiWm Files\nComment=Terminal folders and file types\n'
            + 'Inherits='+','.join(parents)+'\nDirectories='+','.join(sections)+'\n\n'+'\n'.join(sections.values()))
        old = Path(tmp)/'old'
        if THEME.exists():
            THEME.rename(old)
        try:
            new.rename(THEME)
        except OSError:
            if old.exists():
                old.rename(THEME)
            raise
    return len(mapping)


KEYS = {
    'gtk-3.0/settings.ini': ('Settings', 'gtk-icon-theme-name'),
    'gtk-4.0/settings.ini': ('Settings', 'gtk-icon-theme-name'),
    'kdeglobals': ('Icons', 'Theme'),
    'qt5ct/qt5ct.conf': ('Appearance', 'icon_theme'),
    'qt6ct/qt6ct.conf': ('Appearance', 'icon_theme'),
    'lxqt/lxqt.conf': ('General', 'icon_theme'),
    'pcmanfm-qt/default/settings.conf': ('System', 'FallbackIconThemeName'),
    'pcmanfm-qt/lxqt/settings.conf': ('System', 'FallbackIconThemeName'),
}


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            f.write(content.encode())
            f.flush()
            if path.exists():
                tmp.chmod(path.stat().st_mode & 0o777)
            tmp.replace(path)
        finally:
            tmp.unlink(missing_ok=True)


def setting(file, value=...):
    """Edit one key without rewriting comments, other groups or desktop preferences."""
    path = CONFIG/file
    section, key = KEYS[file]
    if path.is_symlink():
        raise ValueError(f'Will not replace a symlink: {path}')
    old = path.read_bytes().decode() if path.is_file() else ''
    lines = old.splitlines(keepends=True)
    start = stop = at = None
    for i, line in enumerate(lines):
        if line.strip().startswith('['):
            if start is not None:
                stop = i
                break
            if line.strip() == '['+section+']':
                start = i
        elif start is not None and line.partition('=')[0].strip() == key and '=' in line:
            at = i
    if value is ...:
        return {'line': lines[at] if at is not None else None, 'section': start is not None,
                'existed': path.exists(), 'newline': old.endswith('\n')}
    if value is None:
        if start is None:
            lines.append(('' if not old or old.endswith('\n') else '\n')+'['+section+']\n')
        elif at is None and not stop and not old.endswith('\n'):
            lines[-1] += '\n'
        row = key+'='+NAME+'\n'
        if at is None:
            lines.insert(stop or len(lines), row)
        else:
            lines[at] = row
    else:
        if at is None or lines[at].partition('=')[2].strip() != NAME:
            return
        if value['line'] is not None:
            lines[at] = value['line']
            if at+1 < len(lines) and not lines[at].endswith('\n'):
                lines[at] += '\n'
        else:
            was_last = at == len(lines)-1
            del lines[at]
            if not value['section'] and not any(row.strip() for row in lines[start+1:stop-1 if stop else None]):
                del lines[start]
            if was_last and lines and not value['newline']:
                lines[-1] = lines[-1].removesuffix('\n')
    new = ''.join(lines)
    if value and not value['existed'] and not new:
        path.unlink(missing_ok=True)
    elif new != old:
        write(path, new)


def desktops():
    from gi.repository import Gio
    schemas = Gio.SettingsSchemaSource.get_default()
    for schema in ('org.gnome.desktop.interface', 'org.mate.interface', 'org.cinnamon.desktop.interface'):
        entry = schemas and schemas.lookup(schema, True)
        if entry and entry.has_key('icon-theme'):
            settings = Gio.Settings.new(schema)
            if settings.is_writable('icon-theme'):
                yield schema, settings


def xfce(*args):
    return sp.run(['xfconf-query', '-c', 'xsettings', '-p', '/Net/IconThemeName', *args],
                  timeout=5, capture_output=True, text=True)


def snapshot():
    files = {file: setting(file) for file in KEYS if file.startswith(('gtk-', 'kde')) or
             (CONFIG/file).exists() or shutil.which(file.split('/')[0]) or
             (file.startswith(('lxqt/', 'pcmanfm-qt/')) and shutil.which('pcmanfm-qt'))}
    desktop = {}
    for schema, settings in desktops():
        value = settings.get_user_value('icon-theme')
        desktop[schema] = value.get_string() if value is not None else None
    saved = {'files': files, 'desktop': desktop}
    if shutil.which('xfconf-query') and 'xfce' in os.getenv('XDG_CURRENT_DESKTOP', '').lower():
        current = xfce()
        if current.returncode == 0:
            saved['xfce'] = current.stdout.strip()
    return saved


def apply(saved, on):
    from gi.repository import Gio
    for file, original in saved['files'].items():
        setting(file, None if on else original)
    schemas = dict(desktops())
    for schema, original in saved['desktop'].items():
        if schema not in schemas:
            raise RuntimeError('Cannot restore '+schema)
        s = schemas[schema]
        if not on and s.get_string('icon-theme') != NAME:
            continue
        if not on and original is None:
            s.reset('icon-theme')
        elif not s.set_string('icon-theme', NAME if on else original):
            raise RuntimeError('Cannot update '+schema)
    Gio.Settings.sync()
    if 'xfce' in saved and (on or xfce().stdout.strip() == NAME):
        xfce('-s', NAME if on else saved['xfce']).check_returncode()
    if shutil.which('gdbus') and os.environ.get('DBUS_SESSION_BUS_ADDRESS'):
        sp.run(['gdbus', 'emit', '--session', '--object-path', '/KGlobalSettings', '--signal',
                'org.kde.KGlobalSettings.notifyChange', '4', '0'], capture_output=True, timeout=5)


def enabled():
    return SAVE.is_file()


def switch(action):
    STATE.mkdir(parents=True, exist_ok=True)
    with (STATE/'file-icons.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if action == 'toggle':
            action = 'off' if enabled() else 'on'
        if action == 'off' and enabled():
            apply(json.loads(SAVE.read_text()), False)
            SAVE.unlink()
        if action == 'on':
            saved = json.loads(SAVE.read_text()) if enabled() else snapshot()
            parents = [*saved['desktop'].values(), *((v['line'] or '').partition('=')[2].strip()
                                                     for v in saved['files'].values())]
            install(parents)
            write(SAVE, json.dumps(saved))
            try:
                apply(saved, True)
            except Exception:
                apply(saved, False)
                SAVE.unlink()
                raise
        return enabled()


def main(args):
    if len(args) > 1 or args and args[0] not in ('on', 'off', 'toggle', 'status'):
        sys.exit('Usage: awm icons [on|off|toggle|status]')
    try:
        active = switch(args[0] if args else 'status')
    except (OSError, ValueError, RuntimeError, sp.SubprocessError) as exc:
        sys.exit(str(exc))
    print('ASCII file icons:', 'on' if active else 'off')
    if args and args[0] != 'status':
        print('Reopen file managers that cache their theme. Previews and custom icons take precedence.')


if __name__ == '__main__':
    main(sys.argv[1:])
