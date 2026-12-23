#!/usr/bin/python3
"""Widget runtime and quick tools for the Castle canvas.

Used by ``castlew``. Deliberately separate from ``castle`` so the widget suite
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
ROOT = Path(os.environ.get('CASTLE_ROOT', HOME / '.local/share/infinitecastlevm-hypr'))
for _p in (ROOT, Path(__file__).resolve().parent):
    if (_p / 'castlelib.py').is_file():
        sys.path.insert(0, str(_p))
        break
import castlelib as dl  # noqa: E402

PY = '/usr/bin/python3'
DIM = '\033[2m' if sys.stdout.isatty() else ''
OFF = '\033[0m' if sys.stdout.isatty() else ''


def _run(*cmd, timeout=8, env=None):
    """Never raises for a program that is not installed: that reads as exit 127, like in a shell."""
    try:
        return sp.run([str(c) for c in cmd], capture_output=True, text=True,
                      timeout=timeout, env=env, check=False)
    except FileNotFoundError as exc:
        return sp.CompletedProcess(cmd, 127, '', str(exc))


def in_canvas() -> bool:
    return (os.environ.get('XDG_CURRENT_DESKTOP') == 'infinitecastlevm' and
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
    return any((m.get('specialWorkspace') or {}).get('name') == 'special:castlevm-canvas'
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
    d = dl.castle_state() / 'widgets'
    d.mkdir(parents=True, exist_ok=True)
    return d / f'{name}.log'


def _spawn(name: str) -> int:
    """Start the widget process (call only inside the canvas). Returns its pid."""
    # Do not shadow Python's calendar module on the widget import path.
    script = ROOT / 'widgets' / dl.WIDGET_SCRIPTS[name]
    if not script.is_file():
        return 0
    log = _log(name).open('a')
    log.write(f'\n--- {time.strftime("%Y-%m-%d %H:%M:%S")} start {name}\n')
    log.flush()
    env = dict(os.environ)
    env.setdefault('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}')
    env['NO_AT_BRIDGE'] = '1'  # skip AT-SPI; avoids a ~2s DBus timeout during GTK init
    p = sp.Popen([PY, str(script)] + (['--mission'] if name == 'mission' else []), start_new_session=True, env=env,
                 stdin=sp.DEVNULL, stdout=log, stderr=log, close_fds=True)
    if name == 'map':  # jump publishes its own PID only after acquiring the lock
        dl.write_pid(name, p.pid)
    return p.pid


def _wait_window(name: str, timeout: float = 6.0) -> dict | None:
    end = time.time() + timeout
    while time.time() < end:
        w = dl.widget_running(name)
        if w:
            return w
        if name in LAYERS:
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


# These are managed by `castle widgets`, not by the normal GTK card launcher.
OVERLAYS = {'hud': 'Small clock · pinned HUD', 'dock': 'Dock · app shortcuts'}
LAYERS = ('map', 'jump', 'mission', 'settings')
ALL_NAMES = (*dl.WIDGET_NAMES, *OVERLAYS)


def _overlay(name, action):
    return sp.run([str(ROOT / 'castle'), 'widgets', action, name], timeout=12).returncode


def wait_layer(name):
    for _ in range(100):  # ~6s: GTK init + layer-shell map can be slow on a busy canvas
        if is_open(name, dl.state() or {}):
            print(f'{name} on')
            return 0
        time.sleep(.06)
    print(f'{name} did not map — see {_log(name)}', file=sys.stderr)
    return 1


def open_widget(name: str) -> int:
    if name in OVERLAYS:
        return _overlay(name, 'on')
    if name not in dl.WIDGET_NAMES:
        print(f'unknown widget: {name} (try: {", ".join(ALL_NAMES)})', file=sys.stderr)
        return 2
    st = dl.state() or {}
    if name in LAYERS:
        pid = dl.read_pid(name)
        if pid and dl.pid_alive(pid) and is_open(name, st):
            print(f'{name} is already on (pid {pid})')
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
        if name in LAYERS:
            return wait_layer(name)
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
    dl.canvas_msg('action', 'exec', str(ROOT / 'castlew'), 'open', name)
    if name in LAYERS:
        return wait_layer(name)
    w = _wait_window(name)
    if w:
        print(f'{name} open #{w["id"]}')
        return 0
    print(f'{name} did not map — see {_log(name)}', file=sys.stderr)
    return 1


def close_widget(name: str) -> int:
    if name in OVERLAYS:
        return _overlay(name, 'off')
    if name in LAYERS:
        return layer_cmd(name, ['off'])
    st = dl.state() or {}
    closed = 0
    for w in st.get('windows', []) + st.get('pinned', []):
        if (w.get('app_id') or '') == f'castle-{name}':
            closed += dl.close_window(w)
    dl.clear_pid(name)
    print(f'closed {name}' if closed else f'{name} is not running')
    return 0


WIDGET_TITLES = {
    'procs': 'Processes · what is using CPU and memory',
    'layouts': 'Places and layouts · save a view or your windows',
    'watch': 'Watch · your own status commands',
    'colors': 'Colours · pick from the screen',
    'updates': 'Updates · pending packages',
    'wifi': 'Wi-Fi · networks nearby',
    'bluetooth': 'Bluetooth · headphones and other devices',
    'weather': 'Weather · now and the next five days',
    'risk': 'Risk calculator · lot size from your stop',
    'power': 'Power · lock, sleep, restart, shut down',
    'clipboard': 'Clipboard · history and favorites',
    'ocr': 'OCR · copy text from screen',
    'pin': 'Pin screenshot · floating reference',
    'shelf': 'File shelf · drag and drop',
    'network': 'Network · ping and packet loss',
    'mixer': 'Mixer · per-app audio',
    'services': 'Services · systemd and Docker',
    'quick': 'Quick controls · volume, mic, brightness',
    'media': 'Media · Spotify and playback',
    'jump': 'Window Jump · overview and previews (Alt+J)',
    'mission': 'Mission Control · all windows with previews (Alt+Shift+J)',
    'settings': 'Settings · canvas, widgets and scratchpads',
    'radar': 'Window radar · search and jump',
    'thermal': 'Thermals · GPU, VRAM, CPU, battery',
    'calendar': 'Calendar · days until a date', 'calc': 'Calculator · arithmetic and percentages',
    'stopwatch': 'Stopwatch · lap splits', 'world': 'World clocks · compare times',
    'clock': 'Clock and date · canvas card', 'sessions': 'Market sessions', 'sysmon': 'System monitor',
    'focus': 'Focus timer', 'notes': 'Notes', 'todo': 'Todo', 'map': 'Minimap',
}


def is_open(name, st):
    if name in LAYERS:
        return 'castle-' + name in st.get('layers', [])
    if name == 'dock' and 'castlevm-dock' in st.get('layers', []):
        return True
    if name in OVERLAYS:
        return any(w.get('app_id') == 'castlevm.' + name for w in st.get('pinned', []))
    return bool(dl.widget_running(name, st))


def picker_rows(st):
    titles = {**OVERLAYS, **WIDGET_TITLES}
    active = {n for n in titles if is_open(n, st)}
    names = sorted(titles, key=lambda n: n not in active)
    rows = [('● OPEN   ' if n in active else '○        ') + titles[n] for n in names]
    return names, rows


def toggle_widget(name):
    if name not in ALL_NAMES:
        print('unknown widget:', name, file=sys.stderr)
        return 2
    if name in OVERLAYS:
        return _overlay(name, 'toggle')
    if name in LAYERS:
        return layer_cmd(name, ['toggle'])
    return close_widget(name) if dl.widget_running(name) else open_widget(name)


def widget_menu():
    """Pick an index in a fixed list, never interpret free-form picker input."""
    if not in_canvas():
        if not ensure_canvas():
            return 1
        return int(dl.canvas_msg('action', 'exec', str(ROOT/'castlew'), 'pick') is None)
    st = dl.state()
    if not st:
        return 1
    names, rows = picker_rows(st)
    try:
        pick = sp.run(['fuzzel', '--dmenu', '--index', '--config=/dev/null', '--prompt=Widgets  ',
                       '--width=54', f'--lines={min(15, len(names))}', '--font=monospace:size=11',
                       '--background-color=141b2aff', '--text-color=edf2ffff', '--selection-color=263c4fff',
                       '--input-color=edf2ffff', '--prompt-color=86e0d1ff', '--selection-text-color=9ff0e2ff', '--border-color=52877fff', '--border-radius=16'],
                      input='\n'.join(rows) + '\n', text=True, stdout=sp.PIPE, timeout=120)
    except (OSError, sp.TimeoutExpired) as exc:
        print('Widget picker:', exc, file=sys.stderr)
        return 1
    if pick.returncode:
        return 0 if pick.returncode == 2 else 1
    index = pick.stdout.strip()
    if index not in {str(i) for i in range(len(names))}:
        return 2
    # Keep the identity from the displayed list; re-check before toggling.
    return toggle_widget(names[int(index)])


def list_widgets() -> int:
    st = dl.state() or {}
    running = {w.get('app_id'): w for w in st.get('windows', []) + st.get('pinned', [])}
    print(f'{"widget":<10} {"state":<16} {"size":<10} note')
    for name in ALL_NAMES:
        app = ('castlevm.' if name in OVERLAYS else 'castle-') + name
        win = running.get(app, {})
        size = win.get('size') or dl.WIDGET_SIZES.get(name)
        dims = f'{size[0]}x{size[1]}' if size else '—'
        status = '—'
        if is_open(name, st):
            status = 'OPEN'
            if 'id' in win:
                status += f' #{win["id"]}'
            elif name in LAYERS and (pid := dl.read_pid(name)):
                status += f' pid {pid}'
        note = ('layer-shell' if name in (*LAYERS, 'dock') else
                'interactive' if name in dl.INTERACTIVE else 'display')
        print(f'{name:<10} {status:<16} {dims:<10} {OVERLAYS.get(name, note)}')
    return 0


def map_cmd(argv) -> int:
    return layer_cmd('map', argv)


def layer_cmd(name, argv) -> int:
    sub = argv[0] if argv else 'toggle'
    pid = dl.read_pid(name)
    alive = pid and dl.pid_alive(pid)
    if alive and name == 'jump' and not is_open(name, dl.state() or {}):
        alive = False
    if sub == 'status':
        print(f'{name} running (pid {pid})' if alive else f'{name} off')
        return 0
    if sub in ('off', 'close') or (alive and sub == 'toggle'):
        if not alive:
            print(f'{name} is not running')
            return 0
        # Do not signal an unrelated process if a PID file survived a crash.
        try:
            fd = os.pidfd_open(pid)
            try:
                args = Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0')
                if os.fsencode(ROOT/'widgets'/dl.WIDGET_SCRIPTS[name]) not in args[1:3]:
                    print(f'Not our {name} process; refusing to signal it', file=sys.stderr)
                    return 1
                signal.pidfd_send_signal(fd, signal.SIGTERM)
            finally:
                os.close(fd)
        except ProcessLookupError:
            pass
        if dl.read_pid(name) == pid:
            dl.clear_pid(name)
        print(f'{name} off')
        return 0
    if alive:
        print(f'{name} is already on')
        return 0
    return open_widget(name)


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
    pick = dl.runtime() / 'castle' / 'picker-windows.txt'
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
            print('usage: castlew zoom [LEVEL|in|out|fit|overview|map|reset]', file=sys.stderr)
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
    castlew = str(ROOT / 'castlew')
    rows = [
        *((f'{castlew} open {name}', 'Widget   ' + WIDGET_TITLES[name])
          for name in WIDGET_TITLES if name in dl.INTERACTIVE and name not in ('notes', 'todo', 'focus')),
        (f'{castlew} open clock', 'Widget   Clock and date'),
        (f'{castlew} open sessions', 'Widget   Market sessions'),
        (f'{castlew} open sysmon', 'Widget   System monitor'),
        (f'{castlew} open focus', 'Widget   Focus timer'),
        (f'{castlew} open notes', 'Widget   Notes'),
        (f'{castlew} open todo', 'Widget   Todo'),
        (f'{castlew} toggle jump', 'Canvas   Window Jump'),
        (f'{castlew} map toggle', 'Canvas   Minimap'),
        (f'{castlew} zoom overview', 'Canvas   Overview 25%'),
        (f'{castlew} zoom fit', 'Canvas   Fit every window'),
        (f'{castlew} zoom reset', 'Canvas   Zoom 100%'),
        (f'{castlew} switch', 'Canvas   Switch window'),
    ]
    for s in dl.list_scenes():
        name = Path(s['_path']).stem
        rows.append((f'{castlew} scene {shlex.quote(name)}', f'Layout   Load {name}'))
    pick = dl.runtime() / 'castle' / 'picker-palette.txt'
    pick.parent.mkdir(parents=True, exist_ok=True)
    pick.write_text('\n'.join(f'{cmd}\t{label}' for cmd, label in rows) + '\n')
    dl.canvas_msg('action', 'exec', str(ROOT / 'picker.py'), 'palette')
    return 0


# Scenes via the core CLI's layout store when present (castle layout save NAME).
def scene(argv) -> int:
    name = argv[0] if argv else ''
    if not name:
        print('usage: castlew scene NAME  (loads a saved layout)')
        return 2
    castle = ROOT / 'castle'
    if not castle.is_file():
        print('castle CLI not installed', file=sys.stderr)
        return 1
    return sp.run([str(castle), 'layout', 'load', name]).returncode


# ---------------------------------------------------------------- notes / todo
def note(argv) -> int:
    if not argv or argv[0] in ('open', 'show'):
        return open_widget('notes')
    if argv[0] == '--list':
        notes = dl.load_notes()
        if not notes:
            print('no notes yet — castlew note "text"')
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
            print('usage: castlew note --delete N', file=sys.stderr)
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
        print('usage: castlew note "text" | castlew note --list', file=sys.stderr)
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
            print('nothing on the list — castlew todo add "text"')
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
            print('usage: castlew todo add "text"', file=sys.stderr)
            return 2
        dl.add_todo(text)
        print(f'added: {text}')
        return 0
    if sub in ('done', 'undone', 'rm') and len(argv) > 1:
        try:
            idx = int(argv[1]) - 1
        except ValueError:
            print(f'usage: castlew todo {sub} N', file=sys.stderr)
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
    print('usage: castlew todo [list|add TEXT|done N|undone N|rm N|clear|open]', file=sys.stderr)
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
    cmds = ('open close restart toggle pick list map note todo switch zoom palette scene windows completions')
    names = ' '.join(ALL_NAMES)
    if shell == 'bash':
        print(f'''_castlew() {{
    local cur prev
    cur="${{COMP_WORDS[COMP_CWORD]}}"
    prev="${{COMP_WORDS[COMP_CWORD-1]}}"
    case "$prev" in
        open|close|restart|toggle) COMPREPLY=($(compgen -W "{names}" -- "$cur")); return ;;
        map) COMPREPLY=($(compgen -W "on off toggle status" -- "$cur")); return ;;
        todo) COMPREPLY=($(compgen -W "list add done undone rm clear open" -- "$cur")); return ;;
        zoom) COMPREPLY=($(compgen -W "in out fit overview map reset 25% 10% 50% 100%" -- "$cur")); return ;;
    esac
    COMPREPLY=($(compgen -W "{cmds}" -- "$cur"))
}}
complete -F _castlew castlew''')
        return 0
    if shell == 'zsh':
        print(f'''#compdef castlew
_castlew() {{
    local -a cmds
    cmds=({cmds})
    _arguments '1:command:({cmds})' '*::arg:->args'
    case $words[2] in
        open|close|restart|toggle) _values widget {names} ;;
        map) _values action on off toggle status ;;
    esac
}}
_castlew "$@"''')
        return 0
    if shell == 'fish':
        for c in cmds.split():
            print(f'complete -c castlew -n "__fish_use_subcommand" -a {c}')
        for w in names.split():
            print(f'complete -c castlew -n "__fish_seen_subcommand_from open close restart toggle" -a {w}')
        return 0
    print('usage: castlew completions bash|zsh|fish', file=sys.stderr)
    return 2


HELP = '''castlew — canvas widgets and quick tools

  list                     deployed widgets and whether they run
  pick                     open the widget picker (Alt+Shift+I)
  toggle NAME              open or close one widget
  open NAME                start or focus a widget on the canvas
  close NAME               close one
  restart NAME             close, then start again
  map [on|off|toggle|status]   layer-shell minimap overlay
  note ["text"|--list]     save a note (no text: open the notes widget)
  todo [list|add TEXT|done N|undone N|rm N|clear]
  switch [QUERY]           fuzzel window picker (or focus directly)
  zoom [LEVEL|in|out|fit|overview|map|reset]
  palette                  fuzzel command palette on the canvas
  scene NAME               load a layout saved by `castle layout save`
  windows [--json]         every window with its frame
  completions bash|zsh|fish

widgets: ''' + ', '.join(ALL_NAMES) + '''
'''


def main(argv) -> int:
    if not argv or argv[0] in ('-h', '--help', 'help'):
        print(HELP)
        return 0 if argv else 2
    cmd, args = argv[0], argv[1:]
    if cmd == 'pick':
        return widget_menu()
    if cmd == 'toggle':
        return toggle_widget(args[0]) if args else 2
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
