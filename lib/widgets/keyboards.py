import ctypes
import functools
import gettext
import json
import locale
import os
from pathlib import Path
import subprocess
import tomllib
import unicodedata

import awmlib as dl

MOST = 4
KEYS = {'alt+shift': 'Alt + Shift', 'ctrl+shift': 'Ctrl + Shift', 'super+space': 'Super + Space'}
NEXT = 'switch-layout next'
SHIPPED = ('mod+comma', 'mod+period')
TABLE = 'input.keyboard'
FIELDS = ('layout', 'variant', 'options', 'model')
COMMON = ('us', 'fr', 'es', 'de', 'ara', 'ru', 'gb', 'pt', 'it', 'tr')
PLACES = ('/usr/share/xkeyboard-config-2', '/usr/share/X11/xkb', '/usr/local/share/X11/xkb')


class Names(ctypes.Structure):
    _fields_ = [(name, ctypes.c_char_p) for name in ('rules', 'model', 'layout', 'variant', 'options')]


@functools.lru_cache(1)
def library():
    try:
        lib = ctypes.CDLL('libxkbcommon.so.0')
    except OSError:
        return None
    pointer, number = ctypes.c_void_p, ctypes.c_uint32
    for name, result, takes in (
            ('xkb_context_new', pointer, [ctypes.c_int]), ('xkb_context_unref', None, [pointer]),
            ('xkb_context_num_include_paths', ctypes.c_uint, [pointer]),
            ('xkb_context_include_path_get', ctypes.c_char_p, [pointer, ctypes.c_uint]),
            ('xkb_keymap_new_from_names', pointer, [pointer, ctypes.POINTER(Names), ctypes.c_int]),
            ('xkb_keymap_unref', None, [pointer]),
            ('xkb_keymap_min_keycode', number, [pointer]), ('xkb_keymap_max_keycode', number, [pointer]),
            ('xkb_keymap_key_get_syms_by_level', ctypes.c_int,
             [pointer, number, number, number, ctypes.POINTER(ctypes.POINTER(number))])):
        call = getattr(lib, name)
        call.restype, call.argtypes = result, takes
    return lib


@functools.lru_cache(None)
def latin(code, variant=''):
    lib = library()
    context = lib and lib.xkb_context_new(0)
    if not context:
        return True
    keymap = lib.xkb_keymap_new_from_names(context, Names(None, None, code.encode(), variant.encode(), None), 0)
    found, syms = set(), ctypes.POINTER(ctypes.c_uint32)()
    if keymap:
        for key in range(lib.xkb_keymap_min_keycode(keymap), lib.xkb_keymap_max_keycode(keymap) + 1):
            if lib.xkb_keymap_key_get_syms_by_level(keymap, key, 0, 0, ctypes.byref(syms)) == 1:
                found.add(syms[0])
        lib.xkb_keymap_unref(keymap)
    lib.xkb_context_unref(context)
    return set(map(ord, 'aeqw')) <= found


def folders():
    lib = library()
    context = lib and lib.xkb_context_new(0)
    found = []
    if context:
        found = [os.fsdecode(lib.xkb_context_include_path_get(context, n)) for n in range(lib.xkb_context_num_include_paths(context))]
        lib.xkb_context_unref(context)
    return list(dict.fromkeys([*found, *PLACES]))


def parse(text):
    found, part = {}, ''
    for row in text.splitlines():
        if row.startswith('!'):
            part = row[1:].strip()
            continue
        code, _, name = row.strip().partition(' ')
        if part == 'layout' and name and code != 'custom':
            found[code, ''] = name.strip()
        elif part == 'variant' and ': ' in name:
            layout, _, name = name.strip().partition(': ')
            found[layout, code] = name.strip()
    return found


@functools.lru_cache(1)
def every():
    for folder in folders():
        try:
            found = parse((Path(folder) / 'rules/evdev.lst').read_text(errors='replace'))
        except OSError:
            continue
        if found:
            return found
    return {('us', ''): 'English (US)'}


@functools.lru_cache(None)
def words(tongue):
    return gettext.translation('xkeyboard-config', languages=[{'zh': 'zh_CN'}.get(tongue, tongue)], fallback=True).gettext


def name(pair, tongue='en'):
    text = every().get(pair) or ' '.join(filter(None, pair))
    return text if tongue == 'en' else words(tongue)(text)


def plain(text):
    return ''.join(c for c in unicodedata.normalize('NFD', text.casefold()) if not unicodedata.combining(c))


def search(query, chosen=(), tongue='en', most=6):
    query = ' '.join(plain(query).split())
    if not query:
        country = (locale.getlocale()[0] or '').partition('_')[2].lower()
        return [pair for pair in dict.fromkeys((code, '') for code in (country, *COMMON)) if pair in every() and pair not in chosen][:most]
    found = []
    for n, pair in enumerate(every()):
        if pair in chosen:
            continue
        best = 9
        for text in {plain(name(pair)), plain(name(pair, tongue))}:
            if text.startswith(query):
                best = min(best, 0)
            elif any(word.startswith(query) for word in text.replace('(', ' ').split()):
                best = min(best, 1)
            elif query in text:
                best = min(best, 2)
        if query == pair[0] and not pair[1]:
            best = 0
        if best < 9:
            found.append((best, bool(pair[1]), COMMON.index(pair[0]) if pair[0] in COMMON else len(COMMON), n, pair))
    return [pair for *_, pair in sorted(found)][:most]


@functools.lru_cache(1)
def system():
    try:
        out = subprocess.run(['busctl', '--json=short', '--timeout=2', 'get-property', 'org.freedesktop.locale1', '/org/freedesktop/locale1',
                              'org.freedesktop.locale1', 'X11Layout', 'X11Variant', 'X11Options', 'X11Model'],
                             capture_output=True, text=True, timeout=4)
        found = [json.loads(row)['data'] for row in out.stdout.splitlines()]
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError):
        found = []
    return dict(zip(FIELDS, found)) if len(found) == 4 and found[0] else {}


def pairs(source):
    codes = [c.strip() for c in str(source.get('layout') or 'us').split(',')]
    kinds = [v.strip() for v in str(source.get('variant') or '').split(',')]
    kinds += [''] * (len(codes) - len(kinds))
    return list(dict.fromkeys((code, kind) for code, kind in zip(codes, kinds) if code)) or [('us', '')]


def same_keys(a, b):
    return sorted(a.lower().replace(' ', '').split('+')) == sorted(b.split('+'))


def bound(bindings, key):
    return next((k for k in bindings if same_keys(k, key)), key)


def understand(data, fallback):
    mine = data.get('input', {}).get('keyboard', {})
    own = any(field in mine for field in FIELDS)
    source = mine if own else fallback
    bindings = data.get('keybindings', {})
    options = [o.strip() for o in str(source.get('options') or '').split(',') if o.strip()]
    layouts = pairs(source)
    switch = next((k for k in KEYS if bindings.get(bound(bindings, k)) == NEXT), None)
    if not switch:
        groups = [o for o in options if o.startswith('grp:')]
        for option in groups:
            switch = switch or next((key for key, part in (('alt+shift', 'alt_shift_toggle'), ('alt+shift', 'lalt_lshift'),
                                                           ('ctrl+shift', 'ctrl_shift_toggle'), ('ctrl+shift', 'lctrl_lshift'),
                                                           ('super+space', 'win_space')) if part in option), None)
        if not switch and (groups or any(str(action).startswith('switch-layout') and key not in SHIPPED for key, action in bindings.items())):
            switch = 'other'
        elif not switch and not own and len(layouts) > 1:
            switch = 'alt+shift'
    taken = {k for k in KEYS if bindings.get(bound(bindings, k), 'none') not in (NEXT, 'none')}
    return dict(layouts=layouts, options=options, model=str(source.get('model') or ''), own=own, switch=switch, taken=taken,
                fields=set(mine), bindings=bindings)


def read():
    try:
        data = tomllib.loads((dl.root() / 'config.toml').read_text())
    except (OSError, ValueError):
        return None
    mine = data.get('input', {}).get('keyboard', {})
    return understand(data, {} if any(field in mine for field in FIELDS) else system())


def changes(now, layouts, switch=None):
    switch = switch or now['switch']
    if not switch and len(layouts) > 1:
        switch = next((k for k in KEYS if k not in now['taken']), None)
    options = now['options'] if switch not in KEYS else [o for o in now['options'] if not o.startswith('grp:')]
    kinds = ','.join(kind for _, kind in layouts)
    wanted = {'layout': ','.join(code for code, _ in layouts), 'variant': kinds if kinds.strip(',') else '',
              'options': ','.join(options), 'model': now['model']}
    todo = {(TABLE, field): value for field, value in wanted.items() if value or field in now['fields']}
    if switch in KEYS:
        for key in KEYS:
            text = bound(now['bindings'], key)
            if key == switch and now['bindings'].get(text) != NEXT:
                todo['keybindings', json.dumps(text)] = NEXT
            elif key != switch and now['bindings'].get(text) == NEXT:
                todo['keybindings', json.dumps(text)] = 'none'
    return todo


def active(layouts, st):
    code, title = st.get('layout_short'), st.get('layout')
    fits = [n for n, pair in enumerate(layouts) if pair[0] == code]
    return next((n for n in fits if name(layouts[n]) == title), fits[0] if fits else 0)


def use(n):
    dl.canvas_msg('action', f'switch-layout {n}')


def write(change, switch=None):
    now = read()
    if not now:
        return False
    using = now['layouts'][active(now['layouts'], dl.state() or {})]
    layouts = list(dict.fromkeys(change(list(now['layouts']))))[:MOST]
    if not any(latin(*pair) for pair in layouts) or not dl.tune(changes(now, layouts, switch)):
        return False
    if using in layouts:
        use(layouts.index(using))
    return True


def add(pair):
    return write(lambda layouts: [*layouts, pair] if len(layouts) < MOST else layouts)


def remove(pair):
    return write(lambda layouts: [other for other in layouts if other != pair])


def raise_up(pair):
    def change(layouts):
        n = layouts.index(pair) if pair in layouts else 0
        if n:
            layouts[n-1:n+1] = layouts[n], layouts[n-1]
        return layouts
    return write(change)


def switch_with(key):
    return write(lambda layouts: layouts, key)
