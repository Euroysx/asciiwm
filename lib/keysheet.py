#!/usr/bin/python3
"""AsciiWm keyboard reference. Generated from the live compositor, never hand-typed."""
import os, subprocess, sys, shutil
from pathlib import Path
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk, GLib, Pango

root = Path(__file__).resolve().parent

def ipc_socket():
    if (root/'.standalone').is_file():
        import awmlib
        return awmlib.ipc_socket()
    rt = os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}')
    wl = os.environ.get('WAYLAND_DISPLAY', '')
    if not wl:
        return None
    p = Path(rt) / 'asciiwm' / f'ipc-{wl}.sock'
    if p.is_socket():
        return str(p)
    socks = sorted((Path(rt) / 'asciiwm').glob('ipc-wayland-*.sock'))
    ours = [s for s in socks if s.is_socket() and s.stat().st_uid == os.getuid()]
    return str(ours[0]) if len(ours) == 1 else None

def parse(text):
    sect, data = None, {}
    for line in text.splitlines():
        if not line.strip():
            continue
        if not line.startswith(' '):
            sect = line.strip()
            data.setdefault(sect, [])
            continue
        if sect in (None, 'mod') or ' = ' not in line:
            continue
        key, action = line.strip().split(' = ', 1)
        scope = ''
        if key.endswith(']') and ' [' in key:
            key, scope = key[:-1].split(' [', 1)
        data[sect].append((key.strip(), scope.strip(), action.strip()))
    return data

def parse_config():
    import tomllib
    try:
        cfg = tomllib.loads((root / 'config.toml').read_text())
    except Exception:
        return {}
    out = {'keys': [], 'mouse': [], 'gestures': []}
    mod = cfg.get('mod_key', 'alt') + '+'
    def real(k):
        return mod + k[4:] if k.startswith('mod+') else k
    for k, v in cfg.get('keybindings', {}).items():
        out['keys'].append((real(k), '', str(v)))
    for scope, binds in cfg.get('mouse', {}).items():
        for k, v in binds.items():
            out['mouse'].append((real(k), scope, str(v)))
    for scope, binds in cfg.get('gestures', {}).items():
        for k, v in binds.items():
            out['gestures'].append((real(k), scope, str(v)))
    return out

def is_session():
    try:
        import awmlib
        return awmlib.is_session()
    except ImportError:
        return False

def read_bindings():
    sock = ipc_socket()
    if sock:
        try:
            out = subprocess.check_output(
                [str(root / 'asciiwm'), 'msg', 'bindings'],
                env=dict(os.environ, ASCIIWM_SOCKET=sock), timeout=4, text=True)
            return parse(out)
        except Exception:
            pass
    return parse_config()

LAUNCH = {
    'alt+d': 'App launcher',
    'alt+return': 'Terminal (foot)',
    'alt+e': 'File manager (Dolphin)',
    'alt+b': 'Browser (Firefox)',
    'alt+v': 'Code editor (VS Code)',
    'alt+m': 'Text editor',
    'alt+slash': 'This key sheet',
    '--welcome': 'Quick guide',
}

ACTIONS = {
    'zoom-reset': ('canvas', 'Reset zoom to 100%'),
    'zoom-in': ('canvas', 'Zoom in'),
    'zoom-out': ('canvas', 'Zoom out'),
    'zoom-to-fit': ('canvas', 'Fit every window on screen'),
    'zoom-to-fit-snapped': ('canvas', 'Fit the focused cluster'),
    'home-toggle': ('canvas', 'Jump home, again to return'),
    'toggle-cursor-pan': ('canvas', 'Pan when the cursor hits the edge'),
    'pan-viewport left': ('canvas', 'Pan view left'),
    'pan-viewport right': ('canvas', 'Pan view right'),
    'pan-viewport up': ('canvas', 'Pan view up'),
    'pan-viewport down': ('canvas', 'Pan view down'),
    'switch-layout prev': ('canvas', 'Previous keyboard layout'),
    'switch-layout next': ('canvas', 'Next keyboard layout'),
    'reload-config': ('canvas', 'Reload the AsciiWm config'),
    'close-window': ('window', 'Close the focused window'),
    'suspend-window': ('window', 'Suspend window, keeps its place'),
    'maximize-window': ('window', 'Maximize the window'),
    'maximize-window-snapped': ('window', 'Maximize with snapped neighbours'),
    'fill-window': ('window', 'Fill the free space around it'),
    'toggle-fullscreen': ('window', 'Fullscreen the window'),
    'toggle-canvas-fullscreen': ('canvas', 'Toggle fullscreen for the whole canvas'),
    'center-window': ('window', 'Center on screen'),
    'toggle-pin-to-screen': ('window', 'Pin to screen, ignores pan/zoom'),
    'cycle-windows forward': ('window', 'Next window'),
    'cycle-windows backward': ('window', 'Previous window'),
    'focus-nearest left': ('window', 'Focus window to the left'),
    'focus-nearest right': ('window', 'Focus window to the right'),
    'focus-nearest up': ('window', 'Focus window above'),
    'focus-nearest down': ('window', 'Focus window below'),
}

POINTER_ACTIONS = {
    'move-window': 'Move the window',
    'resize-window': 'Resize the window',
    'resize-window-snapped': 'Resize with snapped neighbours',
    'move-snapped-windows': 'Move the whole snapped group',
    'maximize-window': 'Maximize the window',
    'maximize-window-snapped': 'Maximize with snapped neighbours',
    'fill-window': 'Fill the free space around it',
    'zoom': 'Zoom the canvas',
    'pan-viewport': 'Pan the canvas',
    'focus-nearest': 'Focus the window under the drag',
    'focus-center': 'Focus and centre what is under the pointer',
    'toggle-fullscreen': 'Fullscreen the window',
    'toggle-pin-to-screen': 'Pin the window to the screen',
    'home-toggle': 'Jump to the home view',
    'center-window': 'Centre the window',
    'center-nearest': 'Centre the nearest window',
    'toggle-cursor-pan': 'Toggle edge panning',
    'toggle-decoration': 'Cycle the decoration style',
    'suspend-window': 'Suspend the window',
}

MOUSE = {
    'left': 'Drag', 'right': 'Right drag', 'middle': 'Middle drag',
    'wheel-scroll': 'Wheel', 'trackpad-scroll': 'Two-finger scroll',
    'alt+left': 'Alt + drag', 'alt+right': 'Alt + right drag',
    'alt+middle': 'Alt + middle click',
    'alt+shift+left': 'Alt + Shift + drag', 'alt+shift+right': 'Alt + Shift + right drag',
    'alt+shift+middle': 'Alt + Shift + middle click', 'alt+wheel-scroll': 'Alt + wheel',
    'alt+trackpad-scroll': 'Alt + two-finger scroll',
    'ctrl+alt+left': 'Ctrl + Alt + drag', 'super+left': 'Super + drag',
    'super+ctrl+left': 'Super + Ctrl + drag', 'super+middle': 'Super + middle click',
    'super+wheel-scroll': 'Super + wheel',
    'super+trackpad-scroll': 'Super + two-finger scroll',
}

KEYS = {'xf86audioraisevolume': 'Volume up', 'xf86audiolowervolume': 'Volume down', 'xf86audiomute': 'Mute',
        'xf86audiomicmute': 'Mic mute', 'xf86monbrightnessup': 'Brightness up', 'xf86monbrightnessdown': 'Brightness down',
        'xf86audioplay': 'Play', 'xf86audiopause': 'Pause', 'xf86audionext': 'Next', 'xf86audioprev': 'Previous',
        'xf86audiostop': 'Stop', 'grave': '`', 'return': 'Enter', 'equal': '=', 'minus': '-', 'slash': '/', 'space': 'Space',
        'tab': 'Tab', 'comma': ',', 'period': '.', 'backslash': '\\'}

FINGER = {'1': 'One-finger', '2': 'Two-finger', '3': 'Three-finger',
          '4': 'Four-finger', '5': 'Five-finger'}

def has_touch():
    try:
        out = subprocess.check_output(['hyprctl', '-j', 'devices'], timeout=3, text=True)
        return bool(__import__('json').loads(out).get('touch'))
    except Exception:
        return False

def key_text(k):
    return ' + '.join(KEYS.get(t.lower(), t[:1].upper() + t[1:]) for t in k.split('+'))

def mouse_text(k):
    mod, _, rest = k.partition('+')
    if mod in ('super', 'mod3') and 'alt+' + rest in MOUSE:
        return MOUSE['alt+' + rest].replace('Alt', mod.capitalize())
    return MOUSE.get(k) or key_text(k)

def gesture_text(k):
    parts = k.split('+')
    out = []
    for p in parts:
        if p in ('alt', 'super', 'ctrl', 'shift'):
            out.append(p[:1].upper() + p[1:])
        elif p[:1] in FINGER and p[1:2] == '-':
            n, rest = p.split('-', 1)
            if rest.startswith('finger'):
                rest = rest[len('finger'):].lstrip('-')
            out.append(FINGER[n] + ' ' + rest.replace('-', ' '))
        else:
            out.append(p.replace('-', ' '))
    return ' + '.join(out)

DEVICE = {'wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+': 'Louder', 'wpctl set-volume': 'Quieter',
          'wpctl set-mute @DEFAULT_AUDIO_SINK@': 'Sound off or on', 'wpctl set-mute @DEFAULT_AUDIO_SOURCE@': 'Microphone off or on',
          'brightnessctl set 5%+': 'Screen brighter', 'brightnessctl set': 'Screen darker',
          'playerctl play-pause': 'Play or pause', 'playerctl next': 'Next track', 'playerctl previous': 'Previous track',
          'playerctl stop': 'Stop the music'}

def describe(action):
    a = action.strip()
    for command, text in DEVICE.items():
        if a.startswith('spawn-locked ' + command):
            return ('system', text)
    if a.endswith('/widgets/desktop_data.py brighter'):
        return ('system', 'Screen brighter')
    if a.endswith('/widgets/desktop_data.py dimmer'):
        return ('system', 'Screen darker')
    if a.endswith('/awm lock'):
        return ('system', 'Lock the screen')
    if a.endswith('/awm sleep'):
        return ('system', 'Sleep screen · a key or a click ends it')
    if a.endswith('/awmw toggle power'):
        return ('system', 'Log out, sleep, restart or shut down')
    if a.endswith('/awmw pick'):
        return ('window', 'Widget picker · open or close a card')
    if a.endswith('/awm widgets toggle bar'):
        return ('window', 'Show or hide the status bar')
    if a.endswith('/awm widgets toggle'):
        return ('window', 'Show or hide the pinned widgets')
    if a.endswith('/awmw toggle mission'):
        return ('window', 'Mission Control · all windows with previews, Esc to cancel')
    if a.endswith('/awmw toggle arrange'):
        return ('window', 'Arrange windows · pick a layout from pictures, U puts them back')
    if '/awm scratchpad ' in a:
        return ('window', 'Scratchpad · ' + a.rsplit(' ', 1)[-1] + ' (summon or hide)')
    if a.endswith('/awmw toggle jump'):
        return ('window', 'Window Jump · letter or click to fit, Esc to cancel')
    if a.endswith('/awm tour'):
        return ('canvas', 'Tour · fly through places, signs or windows')
    if a.endswith('/awm record'):
        return ('canvas', 'Film the canvas · press again to save')
    if a.endswith('/awm sign --ask'):
        return ('canvas', 'Name this place · a sign you can read from far out')
    if a.endswith('/awm center'):
        return ('window', 'Center it clear of the status bar · Tap twice: maximize, and back')
    if a.endswith('/awm fit --all'):
        return ('canvas', 'Every window on screen, arranged as you chose · again: back')
    if a.endswith('/awm fit'):
        return ('window', 'Fly the view onto this window in one animation')
    if a.endswith('/awm pan toggle'):
        return ('canvas', 'Toggle edge panning')
    if a.endswith('/awm bg cycle'):
        return ('canvas', 'Next background preset')
    if a.endswith('/awm captures'):
        return ('canvas', 'Recent captures · choose to copy again')
    if a.endswith('/awm snip'):
        return ('canvas', 'Snip region · drag to copy, Esc cancels')
    if a.endswith('/awm shot --copy'):
        return ('canvas', 'Save and copy viewport')
    if a.startswith('go-to-bookmark '):
        return ('canvas', 'Bookmark ' + a.rsplit(' ', 1)[-1])
    if a.startswith('set-bookmark '):
        return ('canvas', 'Save view as bookmark ' + a.rsplit(' ', 1)[-1])
    if a.startswith(('spawn ', 'spawn-locked ')):
        tail = ' '.join(a.split()[1:])
        if ' msg zoom ' in tail:
            return ('canvas', f"Zoom preset {tail.rsplit(' ', 1)[-1]}x")
        return ('canvas', 'Run: ' + tail)
    if a.startswith('exec ') and '/launch' in a:
        token = a.rsplit(' ', 1)[-1]
        return ('apps', LAUNCH.get(token, token))
    if a.startswith('exec '):
        cmd = a[5:].strip()
        return ('apps', Path(cmd.split()[0]).name or cmd)
    if a in ACTIONS:
        return ACTIONS[a]
    for name, val in ACTIONS.items():
        if a.startswith(name + ' '):
            label = val[1]
            if name.startswith('go-to-bookmark'):
                label = 'Bookmark ' + a.rsplit(' ', 1)[-1]
            elif name.startswith('set-bookmark'):
                label = 'Save view as bookmark ' + a.rsplit(' ', 1)[-1]
            return (val[0], label)
    return ('canvas', a.replace('-', ' '))

SCOPE_RANK = {'on-window': 3, '': 2, 'anywhere': 2, 'on-canvas': 1}

def clean(rows):
    """Collapse the same binding seen on several scopes into one row."""
    best = {}
    order = []
    for key, scope, text in rows:
        k = (key, text.replace(' (window)', '').replace(' (canvas)', ''))
        rank = SCOPE_RANK.get(scope, 2)
        if k not in best:
            order.append(k)
            best[k] = rank
        else:
            best[k] = max(best[k], rank)
    return [(k[0], k[1]) for k in order]

def build(data):
    g = {'apps': [], 'canvas': [], 'window': [], 'mouse': [], 'gestures': [], 'system': []}
    for key, scope, action in data.get('keys', []):
        grp, text = describe(action)
        rows = g[grp if grp in g else 'canvas']
        if action.endswith('/awm center'):
            text, twice = text.split(' · ')
            rows += [(key_text(key), text), (key_text(key) + ' ' + key_text(key.split('+')[-1]), twice)]
            continue
        rows.append((key_text(key), text))
    if not is_session():
        g['system'] = []
    mrows = [(key, scope) for key, scope, _ in data.get('mouse', [])]
    acts = {key: action for key, _, action in data.get('mouse', [])}
    scopes = {}
    for key, scope in mrows:
        scopes.setdefault(key, set()).add(scope)
    for key in list(dict.fromkeys(key for key, _ in mrows)):
        text = POINTER_ACTIONS.get(acts[key]) or describe(acts[key])[1]
        where = 'window' if 'on-window' in scopes[key] else ('canvas' if 'on-canvas' in scopes[key] else '')
        if key.startswith(('super+', 'ctrl+', 'alt+')) and where:
            text = f'{text} — {where}'
        g['mouse'].append((mouse_text(key), text))
    for key, scope, action in data.get('gestures', []):
        text = POINTER_ACTIONS.get(action) or describe(action)[1]
        where = 'window' if scope == 'on-window' else ''
        g['gestures'].append((gesture_text(key), text + (f' — {where}' if where else '')))
    if has_touch():
        for key, scope, action in data.get('touch', []):
            text = POINTER_ACTIONS.get(action) or describe(action)[1]
            where = 'window' if scope == 'on-window' else ''
            g['gestures'].append((gesture_text(key), text + (f' — {where}' if where else '')))
    seen = set()
    for name, rows in g.items():
        out = []
        for key, text in rows:
            if (key, text) in seen:
                continue
            seen.add((key, text))
            out.append((key, text))
        g[name] = out
    return g

CSS = """
window { background:#0d131d; color:#eef3ff; font-family:'Google Sans Flex',sans-serif; font-size:13px; border-radius:16px; }
.sheet { padding:18px 20px 15px; border:1px solid #33415a; border-radius:16px; }
.brand { color:#86e0d1; letter-spacing:3px; font-size:10px; font-weight:750; }
.title { font-weight:700; font-size:22px; letter-spacing:-.4px; }
.sub { color:#8fa0bb; font-size:11.5px; }
.head { color:#8fe3d4; font-size:10.5px; font-weight:750; letter-spacing:1.5px; }
.key { font-family:'Noto Sans Mono',monospace; font-size:11.5px; color:#dbe5ff; }
.desc { color:#b6c3db; font-size:12px; }
.host { color:#9fb0ca; font-size:11px; }
button { background:#1f2c3e; color:#e8eeff; border:0; border-radius:9px; min-height:24px; padding:1px 10px; font-weight:600; font-size:11px; }
button:hover { background:#2f4058; }
entry { background:#121b29; color:#eef3ff; border:1px solid #33415a; border-radius:9px; min-height:26px; font-size:12px; }
.off { opacity:.16; }
"""

ASCII = """
window, .sheet { border-radius:0; border-color:transparent; }
.sheet { padding:22px 24px 19px; }
.brand, .title, .head, button, entry { font-family:'JetBrains Mono','DejaVu Sans Mono',monospace; }
.title { font-size:18px; letter-spacing:0; }
button, entry { border-radius:0; }
.key, .desc { font-size:10.5px; }
.host { font-size:10px; }
"""


def balance(sections, count):
    """The sections over so many columns, about equally long. A long one goes on in the next column."""
    whole = sum(len(rows) + 2 for _title, rows in sections if rows)
    high, columns = -(-whole // count) + 1, [[]]
    left = high
    for title, rows in sections:
        rows = list(rows)
        while rows:
            if left < 5 and len(columns) < count:
                columns.append([])
                left = high
            take = len(rows) if len(columns) == count or len(rows) + 2 <= left + 2 else left - 2
            columns[-1].append((title, rows[:take]))
            left -= take + 2
            rows, title = rows[take:], title.removesuffix(' …') + ' …'
    return columns


def fits(words, key, text):
    """Every typed word is in the shortcut or in what it does. "alt+x" and "alt x" both work."""
    have = f'{key} {text}'.lower()
    return all(w in have for w in words.lower().replace('+', ' ').split())

def main():
    GLib.set_prgname('awm-keysheet')
    os.environ.setdefault('GSK_RENDERER', 'cairo')
    Gtk.init()
    prov = Gtk.CssProvider()
    ascii_look, lib, view, lang = False, None, (1920, 1036), None
    try:
        sys.path[:0] = [str(root), str(root/'widgets')]
        import awmlib
        import chars
        import lang
        lang.follow()
        ascii_look = awmlib.cards_ascii()
        lib = chars.painter() if ascii_look else None
        view = awmlib.viewport()
    except ImportError:
        pass
    if lang:
        import tint
        tint.wear()
        tint.css(prov, CSS + (ASCII if ascii_look else ''))
    else:
        prov.load_from_string(CSS)
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), prov,
                                              Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
    loop = GLib.MainLoop()
    win = Gtk.Window(title='AsciiWm · Keyboard', decorated=False, resizable=False)
    win.connect('close-request', lambda *_: loop.quit())
    esc = Gtk.EventControllerKey()

    def on_key(_c, keyval, _code, _state):
        if keyval == Gdk.KEY_Escape:
            if search.get_text():
                search.set_text('')
            else:
                win.close()
            return True
        return False

    esc.connect('key-pressed', on_key)
    win.add_controller(esc)

    outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, css_classes=['sheet'])

    head = Gtk.Box(spacing=10)
    outer.append(head)
    left = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
    if lib:
        word = chars.heading('KEYS', lib), 'KEYS'
        word[0].set_halign(Gtk.Align.START)
        left.append(word[0])
        win.set_child(chars.dressed(outer, word=word, lib=lib))
    else:
        left.append(Gtk.Label(label='AWM   /   KEYBOARD', xalign=0, css_classes=['brand']))
        left.append(Gtk.Label(label='Every binding, live', xalign=0, css_classes=['title']))
        win.set_child(chars.framed(outer) if ascii_look else outer)
    left.set_hexpand(True)
    head.append(left)
    search = Gtk.Entry(placeholder_text='Find a key or what it does', width_chars=30, valign=Gtk.Align.START)
    head.append(search)
    btn = Gtk.Button(label='[x]' if ascii_look else 'Esc', valign=Gtk.Align.START, css_classes=['close'] if lib else [])
    btn.connect('clicked', lambda *_: win.close())
    head.append(btn)

    data = build(read_bindings())

    shown = []
    many = 3 if view[0] >= 1400 else 2
    room = max(24, int((view[0] - 190) / many - 200) // 7)

    def section(title, rows, parent):
        if not rows:
            return
        parent.append(Gtk.Label(label=title.upper(), xalign=0, css_classes=['head']))
        grid = Gtk.Grid(column_spacing=12, row_spacing=3)
        grid.set_margin_bottom(9)
        for i, (key, text) in enumerate(rows):
            english = f'{key} {text}'
            if lang:
                key = lang.own(key) if key.split(' + ')[-1] in ('Left', 'Right') else lang.t(key)
                text = lang.t(text)
            k = Gtk.Label(label=key, xalign=0, css_classes=['key'])
            k.set_size_request(118, -1)
            d = Gtk.Label(label=text, xalign=0, css_classes=['desc'])
            if ascii_look:
                wide = len(text) + sum(ord(c) > 0x2e7f for c in text)
                d.set_width_chars(min(wide, room))
                if wide > room:
                    d.set_wrap(True)
                    d.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
                    d.set_lines(2)
                    k.set_valign(Gtk.Align.START)
                d.set_ellipsize(Pango.EllipsizeMode.END)
                d.set_tooltip_text(text if len(text) * (1 if text.isascii() else 2) > room else None)
            grid.attach(k, 0, i, 1, 1)
            grid.attach(d, 1, i, 1, 1)
            shown.append((key, f'{text} {english}', k, d))
        parent.append(grid)

    cols = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=22)
    outer.append(Gtk.ScrolledWindow(child=cols, propagate_natural_height=True, propagate_natural_width=True,
                                    max_content_height=max(200, int(view[1]) - 230), max_content_width=int(view[0]) - 90))
    sections = [(title, data[name]) for title, name in (
        ('Apps', 'apps'), ('Canvas', 'canvas'), ('Windows', 'window'), ('Mouse', 'mouse'), ('Trackpad', 'gestures'), ('System', 'system'))]
    for column in balance(sections, many):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1)
        cols.append(box)
        for title, rows in column:
            section(title, rows, box)

    outer.append(Gtk.Separator())
    host = Gtk.Label(xalign=0, css_classes=['host'], wrap=True, max_width_chars=150)
    host.set_markup(
        '<b>Outside AsciiWm:</b> Ctrl + Super + D shows or hides the canvas; the bar, workspaces and system keys stay with Hyprland.    '
        '<b>On this canvas:</b> Super shortcuts route into AsciiWm — Super+Enter terminal, Super+E files, Super+W browser, '
        'Super+C code, Super+X editor, Super+Q close, Super+Shift+S snip, Super+/ this sheet; tap Super for the launcher.')
    if (root/'.standalone').is_file():
        host.set_markup(awmlib.keys(
            '<b>AsciiWm is your window manager:</b> Alt+Enter opens a terminal, Alt+D finds everything, '
            'Super+L locks, Super+Shift+E logs out.' if awmlib.is_session() else
            '<b>In a window:</b> Alt+Enter opens a terminal, Alt+D opens the launcher, Alt+Shift+S snips. '
            'Your desktop keeps its own Super shortcuts.'))
    outer.append(host)
    mod = awmlib.mod_name().lower()
    tools = Gtk.Label(xalign=0, css_classes=['host'], wrap=True, max_width_chars=150)
    tools.set_markup(
        '<b>Canvas tools:</b> <tt>awm layout save|load NAME</tt> positions  ·  <tt>awm arrange</tt> tidies the grid  ·  '
        '<tt>awm find &lt;name&gt;</tt> jumps to a window  ·  <tt>' + key_text(mod + '+shift+b') + '  ·  awm bg list</tt> changes the backdrop  ·  '
        '<tt>awm widgets on|off</tt> shows the clock and the dock')
    outer.append(tools)

    def filtered(*_):
        words = search.get_text().strip()
        for key, text, *labels in shown:
            for w in labels:
                (w.remove_css_class if not words or fits(words, key, text) else w.add_css_class)('off')

    search.connect('changed', filtered)
    win.present()
    search.grab_focus()
    loop.run()

if __name__ == '__main__':
    main()
