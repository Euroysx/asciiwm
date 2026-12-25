#!/usr/bin/python3
"""Shared GTK4 card for the AsciiWm canvas widgets.

One visual language: dark navy card, teal brand line, rounded 18px corners,
Google Sans Flex where available. Every widget is an undecorated toplevel so
asciiwm can treat it as a canvas object.
"""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

import gi  # noqa: E402

gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk, GLib, Pango  # noqa: E402

import awmlib as dl  # noqa: E402
import chars  # noqa: E402
import lang  # noqa: E402

ASCII = dl.cards_ascii()

BG = '#141b2a'
BORDER = '#35435a'
TEXT = '#edf2ff'
MUTED = '#93a2bd'
TEAL = '#86e0d1'
TEAL_DARK = '#0c3136'
ORANGE = '#ffc27a'
RED = '#ff8fa3'
BLUE = '#8fb8ff'

CSS = """
window { background: transparent; }
.card { background: #141b2a; border: 1px solid #35435a; border-radius: 18px; }
.head { padding: 14px 14px 0 18px; }
.brand { color: #86e0d1; letter-spacing: 2.4px; font-size: 9px; font-weight: 750; }
.title { color: #edf2ff; font-size: 18px; font-weight: 700; letter-spacing: -.3px; }
.close { background: transparent; color: #93a2bd; border-radius: 9px;
         min-width: 25px; min-height: 25px; padding: 0; font-size: 15px; }
.close:hover { background: #263449; color: #ffffff; }
.body { padding: 8px 18px 16px; }
.tiny { font-size: 9px; letter-spacing: 1.2px; color: #8fa0bb; font-weight: 700; }
.small { font-size: 11px; color: #93a2bd; }
.dim { color: #93a2bd; }
.mono { font-family: 'Noto Sans Mono', monospace; }
.big { font-size: 46px; font-weight: 700; letter-spacing: -1.5px; color: #edf2ff; }
.mid { font-size: 26px; font-weight: 700; letter-spacing: -.6px; color: #edf2ff; }
.pill { border-radius: 99px; padding: 1px 8px; font-size: 9px; font-weight: 750; letter-spacing: .7px; }
.pill.open { background: rgba(134,224,209,.16); color: #9ff0e2; }
.pill.closed { background: rgba(147,162,189,.14); color: #8b9ab5; }
.pill.warn { background: rgba(255,194,122,.16); color: #ffc27a; }
button { background: #1f2c3e; color: #e8eeff; border: 0; border-radius: 10px;
         min-height: 28px; padding: 1px 12px; font-weight: 600; font-size: 12px; }
button:hover { background: #2f4058; }
button.primary { background: #95e5d7; color: #0c3136; }
button.primary:hover { background: #b4f4e8; }
button.primary label { color: #0c3136; }
button.ghost { background: transparent; color: #93a2bd; min-width: 26px; padding: 1px 6px; }
button.ghost:hover { background: #263449; color: #ffffff; }
switch { background: #35435a; border: 0; border-radius: 12px; min-height: 20px; min-width: 36px; }
switch:checked { background: #86e0d1; }
switch slider { background: #edf2ff; border: 0; box-shadow: none; border-radius: 10px;
                min-width: 14px; min-height: 14px; margin: 3px; }
switch:checked slider { background: #0c3136; }
levelbar block { border: 0; min-height: 5px; border-radius: 3px; }
levelbar block.empty { background: #35435a; }
levelbar block.filled { background: #86e0d1; }
button.primary levelbar block.filled { background: #0c3136; }
button.primary levelbar block.empty { background: #6cb9ad; }
label.warn { color: #ffc27a; }
passwordentry { background: #0f1624; color: #e9eeff; border: 1px solid #2c384d; border-radius: 10px; padding: 5px 9px; }
button.swatch { padding: 0; background: transparent; }
button.swatch:hover { background: #ffffff; }
entry { background: #0f1624; color: #e9eeff; border: 1px solid #2c384d;
        border-radius: 10px; padding: 5px 9px; }
entry:focus { border-color: #3f6f68; }
textview { background: #0f1624; color: #e9eeff; }
textview text { background: #0f1624; color: #e9eeff; }
separator { background: #2c384d; }
progressbar trough { background: #0f1624; border-radius: 99px; min-height: 5px; }
progressbar progress { background: #86e0d1; border-radius: 99px; min-height: 5px; }
list { background: transparent; }
listbox { background: transparent; }
row { background: transparent; }
row:selected { background: #22314a; }
label { color: #edf2ff; }
"""

_provider = None


def _init_css():
    global _provider
    if _provider is None:
        _provider = Gtk.CssProvider()
        _provider.load_from_string(CSS + (chars.CARD if ASCII else ''))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), _provider, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)


def guard(name: str):
    """A widget is only meaningful inside the nested compositor."""
    if os.environ.get('XDG_CURRENT_DESKTOP') != 'asciiwm' and not os.environ.get('AWM_WIDGET_ALLOW_HOST'):
        sys.exit(f'awm-{name}: start this inside AsciiWm (awmw open {name})')


class Card:
    def __init__(self, name: str, brand: str, title: str, size=(320, 320),
                 resizable=False, close_escape=False):
        guard(name)
        GLib.set_prgname(f'awm-{name}')
        Gtk.init()
        lang.follow()
        _init_css()
        self.name = name
        self.win = Gtk.Window(title=f'AsciiWm · {title}', decorated=False)
        self.win.set_resizable(resizable)
        self.win.set_default_size(*size)
        self.card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=['card'])
        self.win.set_child(chars.dressed(self.card) if ASCII else self.card)

        self.head = Gtk.Box(spacing=8, css_classes=['head'])
        self.card.append(self.head)
        left = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        left.set_hexpand(True)
        left.append(Gtk.Label(label=brand, xalign=0, css_classes=['brand']))
        left.append(Gtk.Label(label=title, xalign=0, css_classes=['title']))
        self.head.append(left)
        self.actions = Gtk.Box(spacing=4, valign=Gtk.Align.START)
        self.head.append(self.actions)
        close = Gtk.Button(label='[x]' if ASCII else '×', css_classes=['close'], valign=Gtk.Align.START)
        close.connect('clicked', lambda *_: self.win.close())
        self.head.append(close)

        self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, css_classes=['body'])
        self.card.append(self.body)
        self.win.connect('close-request', lambda *_: self._quit())
        self._loop = None
        if close_escape:
            key = Gtk.EventControllerKey()
            key.connect('key-pressed', self._escape)
            self.win.add_controller(key)

    def _escape(self, _c, keyval, _code, _state):
        if keyval == Gdk.KEY_Escape:
            self.win.close()
            return True
        return False

    def _quit(self):
        if self._loop:
            self._loop.quit()
        return False

    def present(self, loop=None):
        self._loop = loop
        self.win.present()
        if loop:
            loop.run()

    def action(self, button):
        self.actions.append(button)


def label(text='', cls=None, xalign=0, wrap=False, markup=False):
    lab = Gtk.Label(xalign=xalign, css_classes=[cls] if cls else [])
    if markup:
        lab.set_markup(text)
    else:
        lab.set_text(text)
    if wrap:
        lab.set_wrap(True)
        lab.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
    return lab


def figure(text='', size=58):
    """The one big number of a card."""
    if ASCII and chars.painter():
        return chars.Big(text, size, TEXT)
    return label(text, 'big')


def clipped(text='', style=None):
    lab = label(text, style)
    lab.set_ellipsize(Pango.EllipsizeMode.END)
    lab.set_hexpand(True)
    lab.set_max_width_chars(24)
    return lab


def buttons(*pairs):
    box = row(6)
    box.set_homogeneous(True)
    items = []
    for text, fn in pairs:
        b = Gtk.Button(label=text)
        b.connect('clicked', lambda _, call=fn: call())
        box.append(b)
        items.append(b)
    return box, items


class Poll:
    """Keep subprocesses off GTK. Serialize button actions with refreshes."""
    def __init__(self, seconds, read, draw):
        from concurrent.futures import ThreadPoolExecutor
        self.pool = ThreadPoolExecutor(max_workers=1)
        self.read, self.draw, self.pending = read, draw, 0
        self.tick()
        GLib.timeout_add_seconds(seconds, self.tick)

    def tick(self, action=None):
        if self.pending and not action or self.pending >= 5:
            return True
        self.pending += 1
        def run():
            ok = action() if action else None
            return self.read(), ok
        self.pool.submit(run).add_done_callback(lambda f: GLib.idle_add(self.done, f))
        return True

    def done(self, f):
        self.pending -= 1
        self.draw(*f.result())
        return False


def row(spacing=8, cls=None):
    return Gtk.Box(spacing=spacing, css_classes=[cls] if cls else [])


def rounded_rect(cr, x, y, w, h, r):
    if r <= 0:
        cr.rectangle(x, y, w, h)
        return
    cr.new_sub_path()
    cr.arc(x + w - r, y + r, r, -1.5708, 0)
    cr.arc(x + w - r, y + h - r, r, 0, 1.5708)
    cr.arc(x + r, y + h - r, r, 1.5708, 3.1416)
    cr.arc(x + r, y + r, r, 3.1416, 4.7124)
    cr.close_path()


def cairo_rgba(hex_color: str, alpha: float = 1.0):
    h = hex_color.lstrip('#')
    return (int(h[0:2], 16) / 255, int(h[2:4], 16) / 255, int(h[4:6], 16) / 255, alpha)


def scrolling(card):
    panel = Gtk.ScrolledWindow(vexpand=True, hscrollbar_policy=Gtk.PolicyType.NEVER)
    items = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
    panel.set_child(items)
    card.body.append(panel)
    return items


def empty(box):
    while (child := box.get_first_child()) is not None:
        box.remove(child)


def task(work, finish):
    # One-off work (OCR, clipboard) must never stall the main loop or log private data.
    import threading
    import subprocess
    def run():
        try:
            result = work()
        except (OSError, ValueError, RuntimeError, subprocess.SubprocessError):
            result = None
        GLib.idle_add(finish, result)
    threading.Thread(target=run, daemon=True).start()


def region_image(card, finish):
    # Pin only our own window so it is omitted from the canvas screenshot.
    # Keep the reference card pinned; restore OCR to its original layer.
    import snip
    import tempfile
    from pathlib import Path
    import subprocess as sp
    def select():
        state = dl.state() or {}
        own = dl.widget_running(card.name, state)
        if not own or own.get('pid') != os.getpid():
            return None
        wid = str(own['id'])
        already = own in state.get('pinned', [])
        if not already and not dl.msg_ok('pin', '--id', wid, 'true'):
            return None
        data = b''
        try:
            with tempfile.TemporaryDirectory(dir=dl.runtime(), prefix='awm-region-') as tmp:
                path = Path(tmp)/'selection.png'
                sp.run([ROOT/'awm', 'snip', '--no-copy', '--quiet', path],
                       check=True, timeout=110, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
                data = snip.read_png(path) if path.exists() else b''
                return data
        finally:
            if not already and (card.name != 'pin' or not data):
                dl.msg_ok('pin', '--id', wid, 'false')
    task(select, finish)
