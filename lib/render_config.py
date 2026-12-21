"""Render dotfile paths and carry the local background through an upgrade."""
import os
from pathlib import Path
import re
import sys

BACKGROUND = re.compile(r'(?ms)^\[background\][ \t]*\n.*?(?=^\[|\Z)')


def render(source, root, keep=True):
    cache = Path(os.environ.get('XDG_CACHE_HOME', Path.home()/'.cache')) / 'drift'
    text = source.read_text().replace('__DRIFT_ROOT__', str(root)).replace('__DRIFT_CACHE__', str(cache))
    current = root / 'config.toml'
    if keep and source.name == 'driftwm.toml' and current.is_file():
        old = BACKGROUND.search(current.read_text())
        if old:
            text = BACKGROUND.sub(lambda _: old.group(), text, count=1)
    if source.name == 'driftwm.toml' and not (root / 'xwayland-satellite').is_file():
        text = text.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    return text


if __name__ == '__main__':
    sys.stdout.write(render(Path(sys.argv[1]), Path(sys.argv[2]), '--reset' not in sys.argv[3:]))