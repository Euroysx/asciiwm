#!/usr/bin/python3
"""Stage a validated local compositor; activate only at the next cold start."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess as sp
import sys
import tempfile


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


def checked(path, config):
    mode = path.lstat()
    if mode.st_uid != os.getuid() or not stat.S_ISREG(mode.st_mode) or mode.st_mode & 0o022:
        raise RuntimeError('unsafe update file: ' + str(path))
    sp.run([path, '--config', config, '--check-config'], check=True, timeout=8)


def stage(root, source):
    current = root / 'asciiwm'
    if not current.is_file() or not (root / 'config.toml').is_file():
        raise RuntimeError('stage requires an existing installation')
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        candidate = Path(tmp) / 'asciiwm.next'
        shutil.copyfile(source, candidate)
        candidate.chmod(0o700)
        checked(candidate, root / 'config.toml')
        manifest = Path(tmp) / 'asciiwm.next.sha256'
        manifest.write_text(digest(current) + ' ' + digest(candidate) + '\n')
        candidate.replace(root / candidate.name)
        manifest.replace(root / manifest.name)
    print('AsciiWm update staged for the next cold start; no clients closed.')


def wake_settings(root):
    """Settings only the new compositor knows wait in the config behind '#next ' (render_config.py)."""
    config = root / 'config.toml'
    text = config.read_text()
    awake = re.sub(r'(?m)^#next ', '', text)
    if awake == text:
        return
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        candidate = Path(tmp) / 'config.toml'
        candidate.write_text(awake)
        candidate.chmod(config.stat().st_mode & 0o777)
        if not sp.run([root / 'asciiwm', '--config', candidate, '--check-config'], timeout=8).returncode:
            candidate.replace(config)


def promote(root):
    manifest = root / 'asciiwm.next.sha256'
    if not manifest.exists():
        return False
    current, candidate = root / 'asciiwm', root / 'asciiwm.next'
    if manifest.read_text().split() != [digest(current), digest(candidate)]:
        raise RuntimeError('stale or incomplete update, keeping the current binary')
    checked(candidate, root / 'config.toml')
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        backup = Path(tmp) / 'asciiwm.previous'
        os.link(current, backup)
        backup.replace(root / backup.name)
    candidate.replace(current)
    manifest.unlink(missing_ok=True)
    wake_settings(root)
    return True


if __name__ == '__main__':
    if len(sys.argv) != 3:
        sys.exit('usage: upgrade.py ROOT BUILT_BINARY')
    stage(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
