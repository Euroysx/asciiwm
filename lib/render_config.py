"""Render dotfile paths and carry local tuning through an upgrade."""
import json
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
from awmlib import set_config_value, tint_titles  # noqa: E402

BACKGROUND = re.compile(r'(?ms)^\[background\][ \t]*\n.*?(?=^\[|\Z)')
EFFECTS = re.compile(r'(?ms)^\[effects\][ \t]*\n.*?(?=^\[|\Z)')
KEPT = (('zoom', 'step'), ('', 'mod_key'), ('', 'focus_follows_mouse'), ('navigation.edge_pan', 'cursor_pan'),
        ('decorations', 'bg_color'), ('decorations', 'fg_color'), ('decorations', 'title_bar_height'), ('decorations', 'corner_radius'),
        *(('input.keyboard', key) for key in ('layout', 'variant', 'options', 'model')),
        ('cursor', 'theme'), ('cursor', 'size'),
        ('decorations', 'opacity'), ('decorations', 'opacity_focused'), ('decorations', 'blur'),
        ('decorations', 'app_background'), ('decorations', 'app_background_strength'),
        ('decorations', 'title_bar_glow'), ('session', 'restore_windows'))
CAMERA_SPEED = re.compile(r'(?m)^[ \t]*camera_speed[ \t]*=[^\n]*$')

YOUNG = {'app_background': '"ascii"', 'title_bar_glow': '"none"'}
WAITS = '#next '


def let_wait(text, root):
    binary = root / 'asciiwm'
    if not binary.is_file():
        return text
    probes = [(rf'(?m)^(?={key})', f'[decorations]\n{key} = {value}\n') for key, value in YOUNG.items()]
    probes.append((r'(?m)^(?=[^#\n]*=\s*"toggle-canvas-fullscreen")',
                   '[keybindings]\n"mod+F11" = "toggle-canvas-fullscreen"\n'))
    for pattern, sample in probes:
        lines = re.compile(pattern)
        if not lines.search(text):
            continue
        with tempfile.TemporaryDirectory() as tmp:
            probe = Path(tmp) / 'config.toml'
            probe.write_text(sample)
            try:
                result = sp.run([binary, '--config', probe, '--check-config'], capture_output=True, timeout=8)
                known = not result.returncode and b'warning(s)' not in result.stdout
            except (OSError, sp.SubprocessError):
                known = False
        if not known:
            text = lines.sub(WAITS, text)
    return text


def keep_values(text, old_text, base_text=None, keys=KEPT):
    """Copy the switches and steps the settings panel owns, when they differ. With the defaults of
    the release before, a value nobody touched follows the new release."""
    def value(data, table, key):
        for part in filter(None, table.split('.')):
            data = data.get(part, {})
        return data.get(key)
    try:
        new, old = tomllib.loads(text), tomllib.loads(old_text)
        base = None if base_text is None else tomllib.loads(base_text)
    except tomllib.TOMLDecodeError:
        return text
    for table, key in keys:
        was = value(old, table, key)
        if base is not None and was == value(base, table, key):
            continue
        if isinstance(was, (bool, int, float, str)) and was != value(new, table, key):
            text = set_config_value(text, table, key, was)
    for key, action in old.get('keybindings', {}).items():
        if action == 'switch-layout next' and key not in new.get('keybindings', {}):
            text = set_config_value(text, 'keybindings', json.dumps(key), action)
    return text


def carry(text, old_text, base_text=None):
    """New defaults with everything that was chosen in Settings put back in."""
    def section(source):
        found = BACKGROUND.search(source or '')
        return found.group().strip() if found else None
    chosen = section(old_text)
    if chosen and chosen != section(base_text) and BACKGROUND.search(text):
        picture = re.search(r'(?m)^path[ \t]*=[ \t]*"([^"\n]*)"', chosen)
        if not picture or Path(picture[1]).is_file():
            text = BACKGROUND.sub(lambda _: chosen + '\n\n', text, count=1)
    return keep_values(text, old_text, base_text, (*KEPT, ('navigation', 'camera_speed'), ('effects', 'animation_speed')))


def keep_shortcuts(text, old_text, root):
    defaults = root / '.package-defaults'
    fresh = tomllib.loads(text)
    try:
        old = tomllib.loads(old_text)
        base = tomllib.loads(defaults.read_text()) if defaults.is_file() else fresh
    except tomllib.TOMLDecodeError:
        return text
    sections = re.compile(r'(?ms)^\[(keybindings|(?:mouse|gestures)\.[\w-]+)\][ \t]*\n(.*?)(?=^\[|\Z)')

    def group(data, name):
        for key in name.split('.'):
            data = data.get(key, {})
        return data

    def merge(match):
        name, body = match.groups()
        before, current = group(base, name), group(old, name)
        changed = {k for k, v in current.items() if before.get(k) != v and isinstance(v, str)}
        if defaults.is_file():
            changed.update(before.keys() - current.keys())
        if not changed:
            return match.group()
        result = [f'[{name}]\n']
        for line in body.splitlines(keepends=True):
            if not changed.intersection(tomllib.loads(line)):
                result.append(line)
        for key, value in current.items():
            if key in changed:
                result.append(f'{json.dumps(key, ensure_ascii=False)} = {json.dumps(value, ensure_ascii=False)}\n')
        return ''.join(result) + '\n'

    return sections.sub(merge, text)


def render(source, root, keep=True):
    cache = Path(os.environ.get('XDG_CACHE_HOME', Path.home()/'.cache')) / 'awm'
    text = source.read_text().replace('__AWM_ROOT__', str(root)).replace('__AWM_CACHE__', str(cache))
    current = root / 'config.toml'
    if keep and source.name == 'asciiwm.toml' and current.is_file():
        old_text = current.read_text()
        for pattern in (BACKGROUND, EFFECTS):
            old = pattern.search(old_text)
            if old:
                text = pattern.sub(lambda _: old.group(), text, count=1)
        old_speed = CAMERA_SPEED.search(old_text)
        if old_speed and CAMERA_SPEED.search(text):
            text = CAMERA_SPEED.sub(lambda _: old_speed.group(), text, count=1)
        text = keep_values(text, old_text)
        if os.environ.get('AWM_PACKAGE_DEPLOY') == '1':
            text = keep_shortcuts(text, old_text, root)
    if source.name == 'asciiwm.toml':
        text = tint_titles(text)
    if source.name == 'asciiwm.toml' and not (root / 'xwayland-satellite').is_file():
        text = text.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    return let_wait(text, root) if source.name == 'asciiwm.toml' else text


if __name__ == '__main__':
    sys.stdout.write(render(Path(sys.argv[1]), Path(sys.argv[2]), '--reset' not in sys.argv[3:]))