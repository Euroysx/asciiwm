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

from file_art import ART, PLACES, draw, luminance

NAME = 'AsciiWm-Files'
LIGHT = NAME+'-Light'
EDITION = '2'
DATA = Path(os.environ.get('XDG_DATA_HOME') or Path.home()/'.local/share')
CONFIG = Path(os.environ.get('XDG_CONFIG_HOME') or Path.home()/'.config')
STATE = Path(os.environ.get('XDG_STATE_HOME') or Path.home()/'.local/state')/'awm'
SAVE = STATE/'file-icons.json'
THEME = DATA/'icons'/NAME
SIZES = (16, 22, 24, 32, 48, 64, 96, 128, 256, 512)
TYPES = {
    'text/x-mql5': ('MQL5 source code', '*.mq5'),
    'text/x-mql4': ('MQL4 source code', '*.mq4'),
    'text/x-mql-header': ('MQL header', '*.mqh'),
    'application/x-mt5-program': ('MetaTrader program', '*.ex5 *.ex4'),
    'application/x-mt5-chart': ('MetaTrader chart', '*.chr'),
    'application/x-mt5-settings': ('MetaTrader settings', '*.set'),
    'application/x-mt5-template': ('Chart template', '*.tpl'),
    'text/x-typescript': ('TypeScript module', '*.mts *.cts'),
    'text/x-jsx': ('JavaScript with markup', '*.jsx'),
    'text/x-vue': ('Web component', '*.vue *.svelte'),
    'text/x-swift': ('Swift source code', '*.swift'),
    'text/x-zig': ('Zig source code', '*.zig'),
    'text/x-glsl': ('Shader', '*.glsl *.vert *.frag *.wgsl *.hlsl'),
    'text/x-ini': ('Settings', '*.ini *.cfg *.conf'),
    'text/x-env': ('Environment settings', '*.env .env.*'),
    'text/x-lock': ('Lock file', '*.lock'),
    'text/x-gitignore': ('Git settings', '.gitignore .gitattributes .gitmodules .gitkeep'),
    'text/x-license': ('Licence', 'LICENSE LICENSE.* LICENCE LICENCE.*'),
    'text/x-jsonl': ('JSON lines', '*.jsonl *.ndjson'),
    'application/x-sourcemap': ('Source map', '*.js.map *.css.map *.ts.map *.mjs.map'),
    'application/x-safetensors': ('Model weights', '*.safetensors'),
    'application/x-gguf': ('Language model', '*.gguf *.ggml'),
    'application/x-onnx': ('Neural network', '*.onnx'),
    'application/x-numpy': ('NumPy data', '*.npy *.npz'),
    'application/x-pickle': ('Python data', '*.pkl *.pickle'),
    'application/x-ms-evtx': ('Windows event log', '*.evtx'),
    'application/x-registry-hive': ('Windows registry hive', '*.hive *.hve'),
    'application/x-drawio': ('Diagram', '*.drawio'),
}
BINARY = {'application/x-mt5-program', 'application/x-safetensors', 'application/x-gguf', 'application/x-onnx',
          'application/x-numpy', 'application/x-pickle', 'application/x-ms-evtx', 'application/x-registry-hive'}


def roots():
    return [DATA] + [Path(p) for p in os.getenv('XDG_DATA_DIRS', '/usr/local/share:/usr/share').split(':') if p]


def teach(on):
    """File types the system has no name for. A pattern that somebody else already uses stays theirs."""
    mime = DATA/'mime'
    path = mime/'packages/awm-files.xml'
    if not on and not path.exists():
        return
    path.unlink(missing_ok=True)
    update = shutil.which('update-mime-database')
    if not update:
        return
    if mime.is_dir():
        sp.run([update, str(mime)], capture_output=True, timeout=60)
    if not on:
        return
    taken = set()
    for root in roots():
        try:
            taken |= {line.split(':')[2]
                      for line in (root/'mime/globs2').read_text().splitlines()
                      if line.count(':') >= 2 and line.split(':')[1] != 'text/plain'}
        except (OSError, UnicodeError):
            continue
    rows = []
    for name, (comment, globs) in TYPES.items():
        free = [g for g in globs.split() if g not in taken]
        if free:
            kind = 'application/octet-stream' if name in BINARY else 'text/plain'
            rows.append(f'<mime-type type="{name}"><comment>{comment}</comment><sub-class-of type="{kind}"/>'
                        + ''.join(f'<glob weight="60" pattern="{g}"/>' for g in free) + '</mime-type>')
    path.parent.mkdir(parents=True, exist_ok=True)
    write(path, '<?xml version="1.0" encoding="UTF-8"?>\n<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">\n'
          + '\n'.join(rows) + '\n</mime-info>\n')
    sp.run([update, str(mime)], capture_output=True, timeout=60)


def names():
    """Cover local shared-mime-info types and aliases, without using them as paths unchecked."""
    mapping = {}
    for key, (*_, aliases) in ART.items():
        for alias in [key, *aliases.split()]:
            mapping[alias] = key
    generic, types, aliases = {}, set(), {}
    for root in reversed(roots()):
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


def pale(theme):
    """The light sister of a dark icon theme, or the theme itself when it has none."""
    name = re.sub('[-_ ][Dd]ark(?=$|[-_ ])', '', theme)
    return name if any((root/'icons'/name/'index.theme').is_file() for root in roots()) else theme


def install(inherits):
    folder = THEME.parent
    folder.mkdir(parents=True, exist_ok=True)
    themes = (THEME, False), (THEME.with_name(LIGHT), True)
    for theme, _ in themes:
        if theme.is_symlink() or (theme.exists() and not (theme/'.awm-generated').is_file()):
            raise ValueError(f'Not an AsciiWm theme: {theme}')
    mapping = names()
    for theme, light in themes:
        build(theme, light, [pale(n) for n in inherits if n] if light else inherits, mapping)
    return len(mapping)


def build(theme, light, inherits, mapping):
    parents = [n for n in dict.fromkeys([*inherits, 'Adwaita', 'breeze' if light else 'breeze-dark', 'breeze', 'hicolor'])
               if n and n not in (NAME, LIGHT) and re.fullmatch(r'[\w .+-]+', n) and n not in ('.', '..')]
    with tempfile.TemporaryDirectory(dir=theme.parent, prefix='.awm-files-') as tmp:
        new = Path(tmp)/theme.name
        new.mkdir()
        sections = {}
        for size in SIZES:
            sub = f'{size}x{size}'
            dest = new/sub
            dest.mkdir()
            sections[sub] = f'[{sub}]\nSize={size}\nType=Fixed\n'
            for key in set(mapping.values()):
                draw(key, size, light).write_to_png(str(dest/(key+'.png')))
            for alias, key in mapping.items():
                if alias != key:
                    try:
                        (dest/(alias+'.png')).hardlink_to(dest/(key+'.png'))
                    except OSError:
                        (dest/(alias+'.png')).symlink_to(key+'.png')
        (new/'.awm-generated').write_text(EDITION)
        (new/'index.theme').write_text(f'[Icon Theme]\nName=AsciiWm Files{" Light" if light else ""}\n'
            + 'Comment=Terminal folders and file types\nFollowsColorScheme=true\n'
            + 'Inherits='+','.join(parents)+'\nDirectories='+','.join(sections)+'\n\n'+'\n'.join(sections.values()))
        old = Path(tmp)/'old'
        if theme.exists():
            theme.rename(old)
        try:
            new.rename(theme)
        except OSError:
            if old.exists():
                old.rename(theme)
            raise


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


def setting(file, value=..., name=NAME):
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
        row = key+'='+name+'\n'
        if at is None:
            lines.insert(stop or len(lines), row)
        else:
            lines[at] = row
    else:
        if at is None or lines[at].partition('=')[2].strip() not in (NAME, LIGHT):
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


def apply(saved, on, name=NAME):
    from gi.repository import Gio
    for file, original in saved['files'].items():
        setting(file, None if on else original, name)
    schemas = dict(desktops())
    for schema, original in saved['desktop'].items():
        if schema not in schemas:
            raise RuntimeError('Cannot restore '+schema)
        s = schemas[schema]
        if not on and s.get_string('icon-theme') not in (NAME, LIGHT):
            continue
        if not on and original is None:
            s.reset('icon-theme')
        elif not s.set_string('icon-theme', name if on else original):
            raise RuntimeError('Cannot update '+schema)
    Gio.Settings.sync()
    if 'xfce' in saved and (on or xfce().stdout.strip() in (NAME, LIGHT)):
        xfce('-s', name if on else saved['xfce']).check_returncode()
    tell()


def tell():
    """Open Qt and KDE apps load their icons again."""
    if not os.environ.get('DBUS_SESSION_BUS_ADDRESS'):
        return
    from gi.repository import Gio, GLib
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        bus.emit_signal(None, '/KGlobalSettings', 'org.kde.KGlobalSettings', 'notifyChange', GLib.Variant('(ii)', (4, 0)))
        for group in range(6):
            bus.emit_signal(None, '/KIconLoader', 'org.kde.KIconLoader', 'iconChanged', GLib.Variant('(i)', (group,)))
        bus.flush_sync(None)
    except GLib.Error:
        pass


def bright():
    """Do the apps of this desktop have a light ground now?"""
    sys.path.append(str(Path(__file__).resolve().parents[1]))
    try:
        import awmlib as dl
        if dl.is_session():
            return dl.light(True) or paper()
    except (ImportError, AttributeError, OSError):
        pass
    finally:
        sys.path.pop()
    return paper()


def paper():
    try:
        text = (CONFIG/'kdeglobals').read_text()
    except (OSError, UnicodeError):
        return False
    found = re.search(r'(?m)^\[Colors:Window\]\n(?:(?!\[).*\n)*?BackgroundNormal=(.+)$', text)
    value = found[1].strip() if found else ''
    if re.fullmatch('#[0-9a-fA-F]{6}', value):
        return luminance(bytes.fromhex(value[1:])) > .4
    parts = value.split(',')
    return len(parts) == 3 and all(p.isdecimal() and int(p) < 256 for p in parts) and luminance(tuple(map(int, parts))) > .4


def parents(saved):
    return [*saved['desktop'].values(), *((v['line'] or '').partition('=')[2].strip() for v in saved['files'].values())]


def current():
    try:
        return all((THEME.with_name(name)/'.awm-generated').read_text() == EDITION for name in (NAME, LIGHT))
    except OSError:
        return False


def follow(light):
    """The icons for a light or a dark ground, when ours are in use."""
    if not enabled():
        return
    with (STATE/'file-icons.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if enabled():
            saved = json.loads(SAVE.read_text())
            if not current():
                teach(True)
                install(parents(saved))
            apply(saved, True, LIGHT if light else NAME)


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
            teach(False)
        if action == 'on':
            existing = enabled()
            saved = json.loads(SAVE.read_text()) if existing else snapshot()
            teach(True)
            install(parents(saved))
            if not existing:
                write(SAVE, json.dumps(saved))
            try:
                apply(saved, True, LIGHT if bright() else NAME)
            except Exception:
                if not existing:
                    apply(saved, False)
                    SAVE.unlink()
                    teach(False)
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
        (Path(__file__).resolve().parents[1]/'.file-icons-pending').unlink(missing_ok=True)
        print('Reopen file managers that cache their theme. Previews and custom icons take precedence.')


if __name__ == '__main__':
    main(sys.argv[1:])