#!/usr/bin/python3
"""Widget runtime and quick tools for the Drift canvas.

Used by ``driftw``. Deliberately separate from ``drift`` so the widget suite
can grow without touching the core CLI: spawn, singleton, placement, map,
notes, todo, window picker, zoom, palette.
"""
from __future__ import annotations

import json
import os
import shlex
import shutil
import signal
import subprocess as sp
import sys
import time
from pathlib import Path

HOME = Path.home()
ROOT = Path(os.environ.get('DRIFT_ROOT', HOME / '.local/share/driftwm-hypr'))
for _p in (ROOT, Path(__file__).resolve().parent):
    if (_p / 'driftlib.py').is_file():
        sys.path.insert(0, str(_p))
        break
import driftlib as dl  # noqa: E402

PY = '/usr/bin/python3'
DIM = '\033[2m' if sys.stdout.isatty() else ''
OFF = '\033[0m' if sys.stdout.isatty() else ''


def _run(*cmd, timeout=8, env=None):
    return sp.run([str(c) for c in cmd], capture_output=True, text=True,
                  timeout=timeout, env=env, check=False)


def in_canvas() -> bool:
    return (os.environ.get('XDG_CURRENT_DESKTOP') == 'driftwm' and
            os.environ.get('WAYLAND_DISPLAY') == dl.display_name())


def hypr_env() -> dict:
    e = dict(os.environ)
    e.setdefault('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}')
    if not e.get('HYPRLAND_INSTANCE_SIGNATURE'):
        r = _run('hyprctl', '-j', 'instances')
        try:
            inst = json.loads(r.stdout or '[]')
        except ValueError:
            inst = []
        if len(inst) == 1:
            e['HYPRLAND_INSTANCE_SIGNATURE'] = inst[0]['instance']
            e['WAYLAND_DISPLAY'] = inst[0]['wl_socket']
    return e


def canvas_shown() -> bool:
    r = _run('hyprctl', '-j', 'monitors', env=hypr_env())
    try:
        mons = json.loads(r.stdout)
    except ValueError:
        return False
    return any((m.get('specialWorkspace') or {}).get('name') == 'special:dcanvas-drift'
               for m in mons)


def ensure_canvas(timeout: float = 8.0) -> bool:
    """Show the canvas if needed; inside the canvas this is a no-op (never toggles off)."""
    if (ROOT / '.standalone').is_file():
        return bool(dl.ipc_socket())
    if in_canvas() and dl.ipc_socket():
        return True
    if canvas_shown() and dl.ipc_socket():
        return True
    if not canvas_shown():
        if not (ROOT / 'toggle').is_file():
            return False
        _run(ROOT / 'toggle')
    end = time.time() + timeout
    while time.time() < end:
        if dl.ipc_socket() and (in_canvas() or canvas_shown()):
            return True
        time.sleep(0.15)
    return False


# ---------------------------------------------------------------- widget runtime
def _log(name: str) -> Path:
    d = dl.drift_state() / 'widgets'
    d.mkdir(parents=True, exist_ok=True)
    return d / f'{name}.log'


def _spawn(name: str) -> int:
    """Start the widget process (call only inside the canvas). Returns its pid."""
    script = ROOT / 'widgets' / f'{name}.py'
    if not script.is_file():
        return 0
    log = _log(name).open('a')
    log.write(f'\n--- {time.strftime("%Y-%m-%d %H:%M:%S")} start {name}\n')
    log.flush()
    env = dict(os.environ)
    env.setdefault('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}')
    p = sp.Popen([PY, str(script)], start_new_session=True, env=env,
                 stdin=sp.DEVNULL, stdout=log, stderr=log, close_fds=True)
    if name == 'map':
        dl.write_pid('map', p.pid)
    return p.pid


def _wait_window(name: str, timeout: float = 6.0) -> dict | None:
    end = time.time() + timeout
    while time.time() < end:
        w = dl.widget_running(name)
        if w:
            return w
        if name == 'map':
            return None
        time.sleep(0.1)
    return None


def _place(name: str, wid: int, st: dict) -> None:
    if name in ('clock', 'sessions', 'sysmon'):
        # display widgets own a fixed left rail; do not scan around the pile
        x, y = dl.widget_target(name, st)
    else:
        live = {**st, 'windows': [w for w in st.get('windows', []) if w.get('id') != wid]}
        x, y = dl.widget_target(name, live)
    dl.canvas_msg('move', '--id', str(wid), str(int(x)), str(int(y)))


def open_widget(name: str) -> int:
    if name not in dl.WIDGET_NAMES:
        print(f'unknown widget: {name} (try: {", ".join(dl.WIDGET_NAMES)})', file=sys.stderr)
        return 2
    st = dl.state() or {}
    if name == 'map':
        pid = dl.read_pid('map')
        if pid and dl.pid_alive(pid):
            print(f'map is already on (pid {pid})')
            return 0
    else:
        w = dl.widget_running(name, st)
        if w:
            if name in dl.INTERACTIVE:
                dl.focus_window(w)
                print(f'{name} is already open — focused #{w["id"]}')
            else:
                print(f'{name} is already open #{w["id"]}')
            return 0
    if in_canvas():
        if not dl.ipc_socket():
            print('canvas IPC unavailable', file=sys.stderr)
            return 1
        pid = _spawn(name)
        if not pid:
            print(f'widget script missing: {name}', file=sys.stderr)
            return 1
        if name == 'map':
            print(f'map on (pid {pid})')
            return 0
        w = _wait_window(name)
        if not w:
            print(f'{name} did not map — see {_log(name)}', file=sys.stderr)
            return 1
        _place(name, w['id'], dl.state() or st)
        print(f'{name} open #{w["id"]}')
        return 0
    if not ensure_canvas():
        print('canvas is not available', file=sys.stderr)
        return 1
    dl.canvas_msg('action', 'exec', str(ROOT / 'driftw'), 'open', name)
    if name == 'map':
        time.sleep(0.6)
        pid = dl.read_pid('map')
        print(f'map on (pid {pid})' if pid else 'map did not start')
        return 0 if pid else 1
    w = _wait_window(name)
    if w:
        print(f'{name} open #{w["id"]}')
        return 0
    print(f'{name} did not map — see {_log(name)}', file=sys.stderr)
    return 1


def close_widget(name: str) -> int:
    if name == 'map':
        return map_cmd(['off'])
    st = dl.state() or {}
    closed = 0
    for w in st.get('windows', []):
        if (w.get('app_id') or '') == f'drift-{name}':
            closed += dl.close_window(w)
    dl.clear_pid(name)
    print(f'closed {name}' if closed else f'{name} is not running')
    return 0


def list_widgets() -> int:
    st = dl.state() or {}
    running = {w.get('app_id') or '': w for w in st.get('windows', [])}
    print(f'{"widget":<10} {"state":<12} {"size":<9} note')
    for name in dl.WIDGET_NAMES:
        size = dl.WIDGET_SIZES.get(name, (0, 0))
        if name == 'map':
            pid = dl.read_pid('map')
            state = f'pid {pid}' if pid and dl.pid_alive(pid) else '—'
            print(f'{name:<10} {state:<12} {size[0]}x{size[1]:<5} layer-shell')
            continue
        w = running.get(f'drift-{name}')
        state = f'#{w["id"]}' if w else '—'
        note = 'display' if name in ('clock', 'sessions', 'sysmon') else 'interactive'
        print(f'{name:<10} {state:<12} {size[0]}x{size[1]:<5} {note}')
    return 0


def map_cmd(argv) -> int:
    sub = argv[0] if argv else 'toggle'
    pid = dl.read_pid('map')
    alive = pid and dl.pid_alive(pid)
    if sub == 'status':
        print(f'map running (pid {pid})' if alive else 'map off')
        return 0
    if sub in ('off', 'close') or (alive and sub == 'toggle'):
        if not alive:
            print('map is not running')
            return 0
        # Do not signal an unrelated process if a PID file survived a crash.
        try:
            fd = os.pidfd_open(pid)
            try:
                args = Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0')
                if os.fsencode(ROOT/'widgets/map.py') not in args[1:3]:
                    print('Not our map process; refusing to signal it', file=sys.stderr)
                    return 1
                signal.pidfd_send_signal(fd, signal.SIGTERM)
            finally:
                os.close(fd)
        except ProcessLookupError:
            pass
        if dl.read_pid('map') == pid:
            dl.clear_pid('map')
        print('map off')
        return 0
    if alive:
        print('map is already on')
        return 0
    return open_widget('map')


# ---------------------------------------------------------------- window picker / zoom
def switch(argv) -> int:
    st = dl.state()
    if not st:
        print('canvas is not running', file=sys.stderr)
        return 1
    if argv:
        w = dl.pick_window(' '.join(argv), st)
        if not w:
            print('no matching window', file=sys.stderr)
            return 1
        dl.focus_window(w)
        print(f'focused #{w["id"]} {w.get("app_id")}')
        return 0
    ws = st.get('windows', [])
    if not ws:
        print('no windows to switch to')
        return 1
    if not ensure_canvas():
        print('canvas is not available', file=sys.stderr)
        return 1
    rows = []
    for w in sorted(ws, key=lambda q: ((q.get('app_id') or '').lower(), q.get('title') or '')):
        title = (w.get('title') or '').replace('\t', ' ').replace('\n', ' ')
        rows.append(f'{w["id"]}\t{w.get("app_id") or "?"}   {title[:90]}')
    pick = dl.runtime() / 'drift' / 'picker-windows.txt'
    pick.parent.mkdir(parents=True, exist_ok=True)
    pick.write_text('\n'.join(rows) + '\n')
    dl.canvas_msg('action', 'exec', str(ROOT / 'picker.py'), 'windows')
    return 0


def zoom(argv) -> int:
    st = dl.state()
    if not st:
        print('canvas is not running', file=sys.stderr)
        return 1
    cur = dl.zoom(st)
    if not argv:
        print(f'{cur * 100:.0f}%  ({cur:.4f})')
        return 0
    a = argv[0].lower()
    if a == 'fit':
        ws = [w for w in st.get('windows', []) if not w.get('is_widget')]
        cam, z = dl.fit_view(ws or st.get('windows', []), dl.viewport(st), padding=60)
        dl.canvas_msg('camera', str(int(cam[0])), str(int(cam[1])))
        dl.canvas_msg('zoom', f'{z:.4f}')
        print(f'fit {z * 100:.0f}% at {int(cam[0])},{int(cam[1])}')
        return 0
    presets = {'overview': 0.25, 'map': 0.10, 'reset': 1.0}
    if a in presets:
        target = presets[a]
    elif a == 'in':
        target = min(4.0, cur * 1.3)
    elif a == 'out':
        target = max(0.001, cur / 1.3)
    else:
        target = dl.parse_zoom(a, cur)
        if target is None:
            print('usage: driftw zoom [LEVEL|in|out|fit|overview|map|reset]', file=sys.stderr)
            return 2
    dl.canvas_msg('zoom', f'{target:.4f}')
    time.sleep(0.2)
    print(f'{cur * 100:.0f}% -> {target * 100:.0f}%')
    return 0


# ---------------------------------------------------------------- palette
def palette(argv) -> int:
    if not ensure_canvas():
        print('canvas is not available', file=sys.stderr)
        return 1
    driftw = str(ROOT / 'driftw')
    rows = [
        (f'{driftw} open clock', 'Widget   Clock and date'),
        (f'{driftw} open sessions', 'Widget   Market sessions'),
        (f'{driftw} open sysmon', 'Widget   System monitor'),
        (f'{driftw} open focus', 'Widget   Focus timer'),
        (f'{driftw} open notes', 'Widget   Notes'),
        (f'{driftw} open todo', 'Widget   Todo'),
        (f'{driftw} map toggle', 'Canvas   Minimap'),
        (f'{driftw} zoom overview', 'Canvas   Overview 25%'),
        (f'{driftw} zoom fit', 'Canvas   Fit every window'),
        (f'{driftw} zoom reset', 'Canvas   Zoom 100%'),
        (f'{driftw} switch', 'Canvas   Switch window'),
    ]
    for s in dl.list_scenes():
        name = Path(s['_path']).stem
        rows.append((f'{driftw} scene {shlex.quote(name)}', f'Layout   Load {name}'))
    pick = dl.runtime() / 'drift' / 'picker-palette.txt'
    pick.parent.mkdir(parents=True, exist_ok=True)
    pick.write_text('\n'.join(f'{cmd}\t{label}' for cmd, label in rows) + '\n')
    dl.canvas_msg('action', 'exec', str(ROOT / 'picker.py'), 'palette')
    return 0


# Scenes via the core CLI's layout store when present (drift layout save NAME).
def scene(argv) -> int:
    name = argv[0] if argv else ''
    if not name:
        print('usage: driftw scene NAME  (loads a saved layout)')
        return 2
    drift = ROOT / 'drift'
    if not drift.is_file():
        print('drift CLI not installed', file=sys.stderr)
        return 1
    return sp.run([str(drift), 'layout', 'load', name]).returncode


# ---------------------------------------------------------------- notes / todo
def note(argv) -> int:
    if not argv or argv[0] in ('open', 'show'):
        return open_widget('notes')
    if argv[0] == '--list':
        notes = dl.load_notes()
        if not notes:
            print('no notes yet — driftw note "text"')
            return 0
        for i, n in enumerate(notes, 1):
            when = time.strftime('%m-%d %H:%M', time.localtime(n.get('updated', 0)))
            print(f'{i:>3}  {when}  {n.get("title") or "Untitled"}')
        return 0
    if argv[0] in ('--delete', 'rm') and len(argv) > 1:
        notes = dl.load_notes()
        try:
            idx = int(argv[1]) - 1
        except ValueError:
            print('usage: driftw note --delete N', file=sys.stderr)
            return 2
        if not 0 <= idx < len(notes):
            print('no such note', file=sys.stderr)
            return 1
        gone = notes.pop(idx)
        dl.save_notes(notes)
        print(f'deleted {gone.get("title") or "note"}')
        return 0
    text = ' '.join(argv).strip()
    if not text:
        print('usage: driftw note "text" | driftw note --list', file=sys.stderr)
        return 2
    n = dl.add_note(text)
    print(f'note saved: {n["title"]}')
    st = dl.state() or {}
    w = dl.widget_running('notes', st)
    if w:
        dl.focus_window(w)
    else:
        open_widget('notes')
    return 0


def todo(argv) -> int:
    if not argv:
        return open_widget('todo')
    sub = argv[0]
    items = dl.load_todo()
    if sub in ('open', 'show'):
        return open_widget('todo')
    if sub == 'list':
        if not items:
            print('nothing on the list — driftw todo add "text"')
            return 0
        for i, it in enumerate(items, 1):
            mark = 'x' if it.get('done') else ' '
            print(f'[{mark}] {i:>3}  {it.get("text")}')
        done = sum(1 for it in items if it.get('done'))
        print(f'{done}/{len(items)} done')
        return 0
    if sub == 'add':
        text = ' '.join(argv[1:]).strip()
        if not text:
            print('usage: driftw todo add "text"', file=sys.stderr)
            return 2
        dl.add_todo(text)
        print(f'added: {text}')
        return 0
    if sub in ('done', 'undone', 'rm') and len(argv) > 1:
        try:
            idx = int(argv[1]) - 1
        except ValueError:
            print(f'usage: driftw todo {sub} N', file=sys.stderr)
            return 2
        if not 0 <= idx < len(items):
            print('no such item', file=sys.stderr)
            return 1
        if sub == 'rm':
            gone = items.pop(idx)
            print(f'removed: {gone.get("text")}')
        else:
            items[idx]['done'] = sub == 'done'
            print(('done: ' if sub == 'done' else 'reopened: ') + str(items[idx].get('text')))
        dl.save_todo(items)
        return 0
    if sub == 'clear':
        keep = [it for it in items if not it.get('done')]
        dl.save_todo(keep)
        print(f'cleared {len(items) - len(keep)} completed items')
        return 0
    print('usage: driftw todo [list|add TEXT|done N|undone N|rm N|clear|open]', file=sys.stderr)
    return 2


# ---------------------------------------------------------------- windows list / completions
def windows(argv) -> int:
    st = dl.state()
    if not st:
        print('canvas is not running', file=sys.stderr)
        return 1
    if '--json' in argv:
        print(json.dumps(st.get('windows', []), indent=1))
        return 0
    ws = st.get('windows', [])
    if not ws:
        print('no windows on the canvas')
        return 0
    print(f'{"id":>3}  {"app":<26} {"size":>11}  {"pos":>15}  flags')
    for w in ws:
        flags = []
        if w.get('is_focused'):
            flags.append('focused')
        if w.get('is_widget'):
            flags.append('widget')
        if w.get('suspended'):
            flags.append('suspended')
        x, y = w.get('position', [0, 0])
        cw, ch = w.get('size', [0, 0])
        print(f'{w["id"]:>3}  {(w.get("app_id") or "")[:26]:<26} {cw:>5.0f}x{ch:<5.0f}  '
              f'{x:>7.0f},{y:<7.0f}  {", ".join(flags)}')
        if w.get('title'):
            print(f'     {DIM}{w["title"][:72]}{OFF}')
    return 0


def completions(argv) -> int:
    shell = argv[0] if argv else 'bash'
    cmds = ('open close restart list map note todo switch zoom palette scene windows completions')
    names = ' '.join(dl.WIDGET_NAMES)
    if shell == 'bash':
        print(f'''_driftw() {{
    local cur prev
    cur="${{COMP_WORDS[COMP_CWORD]}}"
    prev="${{COMP_WORDS[COMP_CWORD-1]}}"
    case "$prev" in
        open|close|restart) COMPREPLY=($(compgen -W "{names}" -- "$cur")); return ;;
        map) COMPREPLY=($(compgen -W "on off toggle status" -- "$cur")); return ;;
        todo) COMPREPLY=($(compgen -W "list add done undone rm clear open" -- "$cur")); return ;;
        zoom) COMPREPLY=($(compgen -W "in out fit overview map reset 25% 10% 50% 100%" -- "$cur")); return ;;
    esac
    COMPREPLY=($(compgen -W "{cmds}" -- "$cur"))
}}
complete -F _driftw driftw''')
        return 0
    if shell == 'zsh':
        print(f'''#compdef driftw
_driftw() {{
    local -a cmds
    cmds=({cmds})
    _arguments '1:command:({cmds})' '*::arg:->args'
    case $words[2] in
        open|close|restart) _values widget {names} ;;
        map) _values action on off toggle status ;;
    esac
}}
_driftw "$@"''')
        return 0
    if shell == 'fish':
        for c in cmds.split():
            print(f'complete -c driftw -n "__fish_use_subcommand" -a {c}')
        for w in names.split():
            print(f'complete -c driftw -n "__fish_seen_subcommand_from open close restart" -a {w}')
        return 0
    print('usage: driftw completions bash|zsh|fish', file=sys.stderr)
    return 2


HELP = '''driftw — canvas widgets and quick tools

  list                     deployed widgets and whether they run
  open NAME                start or focus a widget on the canvas
  close NAME               close one
  restart NAME             close, then start again
  map [on|off|toggle|status]   layer-shell minimap overlay
  note ["text"|--list]     save a note (no text: open the notes widget)
  todo [list|add TEXT|done N|undone N|rm N|clear]
  switch [QUERY]           fuzzel window picker (or focus directly)
  zoom [LEVEL|in|out|fit|overview|map|reset]
  palette                  fuzzel command palette on the canvas
  scene NAME               load a layout saved by `drift layout save`
  windows [--json]         every window with its frame
  completions bash|zsh|fish

widgets: clock, sessions, sysmon, focus, notes, todo, map
'''


def main(argv) -> int:
    if not argv or argv[0] in ('-h', '--help', 'help'):
        print(HELP)
        return 0 if argv else 2
    cmd, args = argv[0], argv[1:]
    if cmd == 'open':
        return open_widget(args[0]) if args else 2
    if cmd == 'close':
        return close_widget(args[0]) if args else 2
    if cmd == 'restart':
        if not args:
            return 2
        close_widget(args[0])
        time.sleep(0.4)
        return open_widget(args[0])
    if cmd == 'list':
        return list_widgets()
    if cmd == 'map':
        return map_cmd(args)
    if cmd == 'note':
        return note(args)
    if cmd == 'todo':
        return todo(args)
    if cmd == 'switch':
        return switch(args)
    if cmd == 'zoom':
        return zoom(args)
    if cmd == 'palette':
        return palette(args)
    if cmd == 'scene':
        return scene(args)
    if cmd == 'windows':
        return windows(args)
    if cmd == 'completions':
        return completions(args)
    print(HELP)
    return 2