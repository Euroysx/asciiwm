import fcntl
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
QUESTION = 'Keep your custom AsciiWm configuration?'
DETAIL = ('Both choices update AsciiWm and keep what you chose in Settings. '
          'The new defaults reset shortcuts and your own edits, and save your current config as config.toml.previous.')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def write(path, data, mode=0o600):
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        candidate = Path(tmp) / path.name
        candidate.write_bytes(data)
        candidate.chmod(mode)
        candidate.replace(path)


def replace_config(root, old, fresh):
    path = root / 'config.toml'
    if old == fresh:
        return
    if old is not None:
        if path.read_bytes() != old:
            raise RuntimeError('Configuration changed during update. Try again.')
        write(root / 'config.toml.previous', old)
    write(path, fresh)


def carried(root, old, fresh, base=None):
    """The new defaults with the choices from Settings, or as they are if AsciiWm refuses the mix."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    try:
        import render_config
        new = render_config.carry(fresh.decode(), old.decode(), None if base is None else base.decode()).encode()
        if new != fresh:
            with tempfile.TemporaryDirectory(dir=root) as tmp:
                candidate = Path(tmp) / 'config.toml'
                candidate.write_bytes(new)
                subprocess.run([root / 'asciiwm', '--config', candidate, '--check-config'], check=True, timeout=10,
                               stdout=subprocess.DEVNULL)
        return new
    except (ImportError, OSError, ValueError, subprocess.SubprocessError) as error:
        print('The choices from Settings could not be kept:', error, file=sys.stderr)
        return fresh


def deploy(root, template, build, force):
    path = root / 'config.toml'
    defaults = root / '.package-defaults'
    pending = root / '.config-pending'
    decision = root / '.config-decision'
    before = root / '.config-base'
    base = before.read_bytes() if before.exists() else defaults.read_bytes() if defaults.exists() else None
    old = path.read_bytes() if path.exists() else None
    fresh = template.read_bytes()
    custom = old is not None and old != fresh and (not defaults.exists() or old != defaults.read_bytes())
    action = ''
    if custom and build and decision.is_file():
        token = build + ' ' + digest(old) + ' '
        answer = decision.read_text()
        if answer.startswith(token):
            action = answer[len(token):]
    if force or not custom or action == 'reset':
        replace_config(root, old, carried(root, old, fresh, base) if action == 'reset' and not force else fresh)
        pending.unlink(missing_ok=True)
    elif action == 'keep':
        pending.unlink(missing_ok=True)
    else:
        write(pending, (digest(fresh) + ' ' + os.urandom(8).hex()).encode())
        if base is not None:
            write(before, base)
    if not pending.exists():
        before.unlink(missing_ok=True)
    write(defaults, fresh)
    decision.unlink(missing_ok=True)


def dialog(question, detail, first, second):
    sys.path.insert(0, str(ROOT))
    import lang
    import icon_offer
    lang.load(lang.chosen())
    return icon_offer.dialog(lang.t(question), lang.t(detail), [lang.t(first), lang.t(second)], 'AsciiWm Update')


def choose(mode):
    if mode == 'gui':
        return dialog(QUESTION, DETAIL, 'Keep my config', 'Use new defaults')
    if mode == 'defer' or not (sys.stdin.isatty() and sys.stdout.isatty()):
        return None
    print(DETAIL)
    try:
        return input(QUESTION + ' [Y/n] ').strip().lower() in ('n', 'no')
    except EOFError:
        return None


def restart():
    sys.path.insert(0, str(ROOT))
    import awmlib
    session = getattr(awmlib, 'is_session', lambda: False)()
    question = 'Log out to finish updating AsciiWm?' if session else 'Close AsciiWm to finish updating?'
    detail = 'Save your work first. This closes all apps in AsciiWm.'
    if dialog(question, detail, 'Later', 'Log out' if session else 'Close AsciiWm'):
        awmlib.canvas_msg('action', 'quit')


def upcoming(folder, build):
    path = ROOT / 'config.toml'
    defaults = ROOT / '.package-defaults'
    old = path.read_bytes()
    if (folder / 'package.id').read_text().strip() != build:
        return
    if not defaults.is_file() or old != defaults.read_bytes():
        answer = choose('gui')
        if answer is None or path.read_bytes() != old:
            return
        action = 'reset' if answer else 'keep'
        write(ROOT / '.config-decision', f'{build} {digest(old)} {action}'.encode())
    if (folder / 'package.id').read_text().strip() == build:
        restart()


def finish(mode):
    pending = ROOT / '.config-pending'
    if not pending.is_file():
        return False
    path = ROOT / 'config.toml'
    old = path.read_bytes()
    fresh = (ROOT / '.package-defaults').read_bytes()
    generation = pending.read_text()
    if not generation.startswith(digest(fresh) + ' '):
        return False
    answer = choose(mode)
    if answer is None or not pending.exists() or pending.read_text() != generation or path.read_bytes() != old:
        return False
    before = ROOT / '.config-base'
    if answer:
        subprocess.run([ROOT / 'asciiwm', '--config', ROOT / '.package-defaults', '--check-config'],
                       check=True, timeout=10)
        replace_config(ROOT, old, carried(ROOT, old, fresh, before.read_bytes() if before.exists() else None))
    before.unlink(missing_ok=True)
    pending.unlink()
    return answer


def run(mode, *args):
    if mode == 'defer' or os.geteuid() == 0:
        return False
    with (ROOT / '.config-choice.lock').open('a') as guard:
        try:
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return False
        if mode == 'update':
            upcoming(Path(args[0]), args[1])
            return False
        return finish(mode)


if __name__ == '__main__':
    if sys.argv[1] == 'logout':
        sys.path.insert(0, str(ROOT))
        import awmlib
        if not awmlib.is_session() or awmlib.canvas_msg('action', 'quit') is None:
            sys.exit(1)
    elif sys.argv[1] == 'deploy':
        deploy(Path(sys.argv[2]), Path(sys.argv[3]), sys.argv[4], sys.argv[5] == '--force')
    else:
        run(*sys.argv[1:])
