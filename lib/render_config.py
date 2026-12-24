"""Render dotfile paths and carry local tuning through an upgrade."""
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
# The settings panel tunes these live; an install must not quietly undo it.
EFFECTS = re.compile(r'(?ms)^\[effects\][ \t]*\n.*?(?=^\[|\Z)')
KEPT = (('zoom', 'step'), ('', 'mod_key'), ('', 'focus_follows_mouse'), ('navigation.edge_pan', 'cursor_pan'),
        ('decorations', 'bg_color'), ('decorations', 'title_bar_height'), ('decorations', 'corner_radius'),
        ('cursor', 'theme'), ('cursor', 'size'),
        ('decorations', 'opacity'), ('decorations', 'opacity_focused'), ('decorations', 'blur'),
        ('decorations', 'app_background'), ('decorations', 'app_background_strength'),
        ('decorations', 'title_bar_glow'))
CAMERA_SPEED = re.compile(r'(?m)^[ \t]*camera_speed[ \t]*=[^\n]*$')

# Settings younger than the compositor that may still be running. It would refuse the whole
# file, so they wait as comments until upgrade.py starts the new one.
YOUNG = {'app_background': '"ascii"', 'title_bar_glow': '"none"'}
WAITS = '#next '


def let_wait(text, root):
    binary = root / 'asciiwm'
    if not binary.is_file():
        return text
    for key, value in YOUNG.items():
        lines = re.compile(rf'(?m)^(?={key})')
        if not lines.search(text):
            continue
        with tempfile.TemporaryDirectory() as tmp:
            probe = Path(tmp) / 'config.toml'
            probe.write_text(f'[decorations]\n{key} = {value}\n')
            try:
                known = not sp.run([binary, '--config', probe, '--check-config'], capture_output=True, timeout=8).returncode
            except (OSError, sp.SubprocessError):
                known = False
        if not known:
            text = lines.sub(WAITS, text)
    return text


def keep_values(text, old_text):
    """Copy the switches and steps the settings panel owns, when they differ."""
    def value(data, table, key):
        for part in filter(None, table.split('.')):
            data = data.get(part, {})
        return data.get(key)
    try:
        new, old = tomllib.loads(text), tomllib.loads(old_text)
    except tomllib.TOMLDecodeError:
        return text
    for table, key in KEPT:
        was = value(old, table, key)
        if isinstance(was, (bool, int, float, str)) and was != value(new, table, key):
            text = set_config_value(text, table, key, was)
    return text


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
    if source.name == 'asciiwm.toml':  # also the first time, or verify.sh finds a different file
        text = tint_titles(text)
    if source.name == 'asciiwm.toml' and not (root / 'xwayland-satellite').is_file():
        text = text.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    return let_wait(text, root) if source.name == 'asciiwm.toml' else text


if __name__ == '__main__':
    sys.stdout.write(render(Path(sys.argv[1]), Path(sys.argv[2]), '--reset' not in sys.argv[3:]))