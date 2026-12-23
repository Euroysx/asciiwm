#!/usr/bin/python3
"""The app menu (Alt+D), drawn from characters that follow the pointer.

Type to search, Enter to open. What you open often comes first. Every app starts through
ROOT/launch, like from fuzzel, which still takes over where the characters are switched off
or cannot be drawn. A second Alt+D closes the menu.
"""
from concurrent.futures import ThreadPoolExecutor
import fcntl
import os
from pathlib import Path
import re
import shlex
import signal
import subprocess as sp
import sys
import time
import unicodedata

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import awmlib as dl

WIDTH, ROWS, ROW = 600, 10, 36
MONTH = 30 * 86400


# ---------------------------------------------------------------- the list, without a window
def plain(text):
    """Lower case without accents, so "cafe" finds "Café"."""
    return ''.join(c for c in unicodedata.normalize('NFKD', text or '') if not unicodedata.combining(c)).casefold()


def rate(word, name, more):
    """How well one typed word fits an app. 0: not at all."""
    if name == word:
        return 100
    if name.startswith(word):
        return 90 - min(9, (len(name) - len(word)) / 4)  # the shorter name is the likelier one
    if re.search(r'(?:^|[^a-z0-9])' + re.escape(word), name):
        return 75
    if word in name:
        return 55
    if re.search(r'(?:^|[^a-z0-9])' + re.escape(word), more):
        return 40
    if word in more:
        return 25
    letters = iter(name)
    return 10 if len(word) > 1 and all(c in letters for c in word) else 0


def habit(used, now):
    """How often something was opened. A month halves it."""
    try:
        count, last = used
        return count * .5 ** (max(0, now - last) / MONTH)
    except (TypeError, ValueError):
        return 0


def search(apps, text, used, now):
    """Apps that fit every typed word: the best fit first, then the most used, then by name.
    Settings pages of other desktops go last."""
    words, found = plain(text).split(), []
    for app in apps:
        rates = [rate(word, app['plain'], app['more']) for word in words]
        if all(rates):
            found.append((-sum(rates), -habit(used.get(app['id']), now), app.get('foreign', False),
                          app['plain'], app['id'], app))
    return [entry[-1] for entry in sorted(found, key=lambda entry: entry[:-1])]


def command(line, name='', icon='', file=''):
    """The arguments of an Exec line. Nothing is opened with it, so the file codes go."""
    try:
        words = shlex.split(line or '')
    except ValueError:
        words = line.split()
    args = []
    for word in words:
        if word == '%i':
            args += ['--icon', icon] if icon else []
        elif not re.fullmatch('%[a-zA-Z]', word) or word in ('%c', '%k'):
            args.append(re.sub('%(.)', lambda m: {'%': '%', 'c': name, 'k': file}.get(m[1], ''), word))
    return args


def installed(infos):
    """Every app with a place in menus, as fuzzel lists them."""
    apps = []
    for info in infos:
        if info.get_nodisplay() or not info.get_commandline():
            continue
        name = info.get_display_name()
        about = info.get_generic_name() or info.get_description() or ''
        more = ' '.join([about, info.get_description() or '', info.get_id() or '', info.get_executable() or '',
                         info.get_categories() or '', *info.get_keywords()])
        apps.append({'id': info.get_id() or name, 'name': name, 'about': ' '.join(about.split()),
                     'plain': plain(name), 'more': plain(more), 'info': info,
                     'foreign': not info.should_show()})
    return apps


def history():
    return dl.awm_state() / 'menu.json'


def remember(app):
    used = dl.read_json(history(), {})
    used = used if isinstance(used, dict) else {}
    now = time.time()
    used[app['id']] = [round(habit(used.get(app['id']), now) + 1, 3), int(now)]
    dl.write_json(history(), used)


def open_app(app, env):
    info = app['info']
    icon = info.get_string('Icon') or ''
    args = command(info.get_commandline(), app['name'], icon, info.get_filename() or '')
    if not args:
        return
    if info.get_boolean('Terminal'):
        args = ['foot', '-e', *args]
    where = info.get_string('Path')
    sp.Popen([str(dl.root()/'launch'), *args], env=env, start_new_session=True, stdin=sp.DEVNULL,
             stdout=sp.DEVNULL, stderr=sp.DEVNULL, cwd=where if where and Path(where).is_dir() else Path.home())


# ---------------------------------------------------------------- the window
def css(p, accent):
    return f"""
window {{ background: transparent; }}
.menu {{ padding: 14px 18px 12px; }}
.menu label, .menu entry {{ color: {p['text']}; font-family: {chars.MONO}; font-size: 13px; }}
.menu .dim, .menu .about {{ color: {p['dim']}; font-size: 11px; }}
.menu .prompt {{ color: {accent}; font-weight: 700; }}
.menu entry, .menu entry:focus-within {{ background: transparent; border: 0; box-shadow: none; outline: none;
    min-height: 30px; padding: 0; caret-color: {accent}; font-size: 14px; }}
.menu entry placeholder {{ color: {p['dim']}; }}
.menu entry selection {{ background: alpha({accent}, .35); }}
.menu button {{ background: transparent; border: 0; box-shadow: none; outline: none; border-radius: 0;
    min-height: {ROW}px; padding: 0 10px; }}
.menu button.lit .name {{ color: mix({accent}, white, .45); font-weight: 700; }}
"""


def label(text='', cls='', **kw):
    return Gtk.Label(label=text, xalign=kw.pop('xalign', 0), css_classes=cls.split(), **kw)


class Menu:
    def __init__(self, lib, sock):
        self.loop, self.chosen = GLib.MainLoop(), None
        self.used = dl.read_json(history(), {})
        self.used = self.used if isinstance(self.used, dict) else {}
        self.apps, self.found, self.at, self.top, self.mouse = [], [], 0, 0, None
        st = dl.state() or {}
        wide, high = dl.viewport(st)
        colours = dl.shell_palette()
        self.ink = skin.rgb(colours['text'])
        self.accent = next((accent for layer, accent in dl.BACKDROPS.values() if layer in st.get('layers', [])),
                           dl.STILL_ACCENT)
        self.count = max(3, min(ROWS, int((high - 170) // ROW)))

        win = self.win = Gtk.Window(title='Apps', decorated=False, resizable=False)
        Gtk.Settings.get_default().set_property('gtk-cursor-blink', False)  # a still menu costs nothing
        LS.init_for_window(win)
        LS.set_namespace(win, 'launcher')
        LS.set_layer(win, LS.Layer.OVERLAY)
        LS.set_exclusive_zone(win, -1)
        LS.set_keyboard_mode(win, LS.KeyboardMode.EXCLUSIVE)
        style = Gtk.CssProvider()
        style.load_from_string(css(colours, self.accent))
        Gtk.StyleContext.add_provider_for_display(win.get_display(), style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0, css_classes=['menu'])
        self.box.set_size_request(min(WIDTH, int(wide - 24)), -1)
        head = Gtk.Box(spacing=8, margin_bottom=8)
        self.title = Gtk.Box(hexpand=False)
        self.title.set_size_request(round(lib.strip_word_width(4)), 34)
        head.append(self.title)
        self.counter = label('', 'dim', xalign=1, hexpand=True)
        head.append(self.counter)
        self.box.append(head)
        self.line = Gtk.Box(spacing=9, margin_bottom=8)
        self.line.append(label('>', 'prompt', margin_start=12))
        self.entry = Gtk.Entry(placeholder_text='Type to search', hexpand=True, has_frame=False, margin_end=10)
        self.entry.connect('changed', self.typed)
        self.line.append(self.entry)
        self.box.append(self.line)
        self.rows = [self.row(n) for n in range(self.count)]
        self.hint = label('↑ ↓ choose   Enter open   Esc close', 'dim', margin_top=8, xalign=.5)
        self.box.append(self.hint)

        self.skin = skin.Skin(lib, sock, self.layout_items, 1/40)
        self.skin.origin = lambda: ((wide - self.skin.get_width()) / 2, (high - self.skin.get_height()) / 2)
        self.skin.colours(self.accent, *(colours[k] for k in ('text', 'dim', 'line', 'bg', 'raised')))
        self.skin.switch(True)
        stack = Gtk.Overlay(child=self.skin)
        stack.add_overlay(self.box)
        stack.set_measure_overlay(self.box, True)
        win.set_child(stack)

        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect('key-pressed', self.key)
        win.add_controller(keys)
        motion = Gtk.EventControllerMotion(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        motion.connect('enter', self.moved)
        motion.connect('motion', self.moved)
        stack.add_controller(motion)
        wheel = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL |
                                          Gtk.EventControllerScrollFlags.DISCRETE)
        wheel.connect('scroll', lambda _c, _x, y: self.scroll(round(y)) or True)
        stack.add_controller(wheel)
        win.connect('close-request', lambda *_: self.quit())
        win.connect('notify::is-active', self.focus_changed)
        self.focused = False

    def row(self, n):
        icon = Gtk.Image(pixel_size=24)
        name = label('', 'name', ellipsize=Pango.EllipsizeMode.END)
        about = label('', 'about', xalign=1, hexpand=True, ellipsize=Pango.EllipsizeMode.END)
        line = Gtk.Box(spacing=12)
        for part in (icon, name, about):
            line.append(part)
        b = Gtk.Button(child=line, focusable=False, focus_on_click=False)
        b.connect('clicked', lambda *_: self.open(self.top + n))
        b.parts = icon, name, about
        self.box.append(b)
        return b

    def layout_items(self, area):
        Item, found = skin.Item, [skin.Item(skin.PANEL, 0, 0, 0, area.get_width(), area.get_height())]

        def bounds(w):
            _ok, b = w.compute_bounds(area)
            return b.get_x(), b.get_y(), b.get_width(), b.get_height()
        found.append(Item(skin.WORD, 0, *bounds(self.title), 0, self.ink, b'APPS'))
        x, y, w, h = bounds(self.line)
        found += [Item(skin.QUIET, 0, x, y, w, h, .12), Item(skin.BUTTON, 0, x, y, w, h)]
        for n, b in enumerate(self.rows):
            if self.top + n >= len(self.found):
                break
            box = bounds(b)
            found.append(Item(skin.QUIET, 0, *box, .55))
            found.append(Item(skin.BUTTON, skin.LIT | skin.HELD if self.top + n == self.at else skin.FLAT, *box))
            self.calm(found, bounds, b.parts[0], 24)
            self.calm(found, bounds, b.parts[1])
            self.calm(found, bounds, b.parts[2])
        self.calm(found, bounds, self.hint)
        self.calm(found, bounds, self.counter)
        return found

    @staticmethod
    def calm(found, bounds, w, words=0):
        """Only the words need a quiet background, not the whole width of their label."""
        x, y, wide, high = bounds(w)
        words = min(wide, words or w.get_layout().get_pixel_size()[0])
        left = x + (wide - words) * (w.get_xalign() if isinstance(w, Gtk.Label) else .5)
        if words > 0:
            found.append(skin.Item(skin.QUIET, 0, left, y, words, high, .08))

    # ------------------------------------------------------------ showing
    def fill(self, apps):
        self.apps = apps
        self.typed()

    def typed(self, *_):
        self.found = search(self.apps, self.entry.get_text(), self.used, time.time())
        self.at = self.top = 0
        self.show()

    def mark(self):
        for n, b in enumerate(self.rows):
            here = self.top + n == self.at and self.at < len(self.found)
            (b.add_css_class if here else b.remove_css_class)('lit')
        if self.apps:
            self.counter.set_text(f'{self.at + 1} / {len(self.found)}' if self.found else 'nothing found')
        self.skin.touch(.1)

    def show(self):
        for n, b in enumerate(self.rows):
            app = self.found[self.top + n] if self.top + n < len(self.found) else None
            # Hidden rows keep their room, so the menu never jumps while you type.
            b.set_opacity(1 if app else 0)
            b.set_sensitive(bool(app))
            icon, name, about = b.parts
            if app:
                gicon = app['info'].get_icon()
                if gicon:
                    icon.set_from_gicon(gicon)
                else:
                    icon.set_from_icon_name('application-x-executable')
                name.set_text(app['name'])
                about.set_text(app['about'] if plain(app['about']) != app['plain'] else '')
        self.mark()

    def choose(self, at):
        if not self.found:
            return
        self.at = max(0, min(len(self.found) - 1, at))
        top, self.top = self.top, max(self.at - self.count + 1, min(self.top, self.at))
        (self.mark if top == self.top else self.show)()

    def scroll(self, step):
        top = max(0, min(len(self.found) - self.count, self.top + step))
        if top != self.top:
            self.at += top - self.top
            self.top = top
            self.show()

    # ------------------------------------------------------------ input
    def moved(self, _c, x, y):
        """The row under the mouse, but only once it moves: it may just happen to lie there."""
        before, self.mouse = self.mouse, (x, y)
        if before is None or before == (x, y):
            return
        for n, b in enumerate(self.rows):
            ok, box = b.compute_bounds(self.skin)
            if ok and box.get_y() <= y < box.get_y() + box.get_height() and self.top + n < len(self.found):
                if self.top + n != self.at:
                    self.choose(self.top + n)
                return

    def key(self, _c, val, _code, state):
        ctrl = state & Gdk.ModifierType.CONTROL_MASK
        if val == Gdk.KEY_Escape or ctrl and val in (Gdk.KEY_g, Gdk.KEY_c, Gdk.KEY_bracketleft):
            self.quit()
        elif val in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) or ctrl and val == Gdk.KEY_y:
            self.open(self.at)
        elif val in (Gdk.KEY_Down, Gdk.KEY_Tab) or ctrl and val == Gdk.KEY_n:
            self.choose(self.at + 1)
        elif val in (Gdk.KEY_Up, Gdk.KEY_ISO_Left_Tab) or ctrl and val == Gdk.KEY_p:
            self.choose(self.at - 1)
        elif val == Gdk.KEY_Page_Down:
            self.choose(self.at + self.count)
        elif val == Gdk.KEY_Page_Up:
            self.choose(self.at - self.count)
        else:
            return False
        return True

    def open(self, at):
        if at < len(self.found):
            self.chosen = self.found[at]
            self.quit()

    def focus_changed(self, *_):
        if self.win.is_active():
            self.focused = True
        elif self.focused:
            self.quit()

    def quit(self):
        self.loop.quit()
        return True

    def run(self, infos):
        try:
            from gi.repository import GLibUnix
            watch = GLibUnix.signal_add
        except (ImportError, AttributeError):
            watch = GLib.unix_signal_add
        watch(GLib.PRIORITY_HIGH, signal.SIGTERM, self.quit)
        self.fill(installed(infos.result()))
        self.win.present()
        self.entry.grab_focus()
        self.loop.run()
        self.win.destroy()  # the keyboard goes back before the app starts
        self.win.get_display().sync()
        return self.chosen


def fuzzel(env):
    os.execvpe('fuzzel', ['fuzzel', '--config=' + str(dl.root()/'fuzzel.ini')], env)


if __name__ == '__main__':
    LIB = '/usr/lib/libgtk4-layer-shell.so'
    preload = os.environ.get('LD_PRELOAD', '')
    if dl.menu_ascii() and Path(LIB).is_file() and LIB not in preload:
        os.execve(sys.executable, [sys.executable, *sys.argv],
                  dict(os.environ, LD_PRELOAD=LIB + (':' + preload if preload else '')))
    # Apps started from here get none of this.
    for name in ('AWM_NO_CASCADE', 'LD_PRELOAD'):
        os.environ.pop(name, None)
    rest = ':'.join(p for p in preload.split(':') if p and p != LIB)
    if rest:
        os.environ['LD_PRELOAD'] = rest
    if not dl.menu_ascii():
        fuzzel(os.environ)
    CHILD_ENV = dict(os.environ)
    os.environ.setdefault('GTK_A11Y', 'none')
    os.environ.setdefault('GSK_RENDERER', 'cairo')

    with dl.widget_pid_path('menu').with_suffix('.lock').open('a') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:  # Alt+D again closes it
            old = dl.read_pid('menu')
            if dl.pid_alive(old):
                os.kill(old, signal.SIGTERM)
            sys.exit(0)
        dl.write_pid('menu', os.getpid())
        picked = None
        try:
            sock = dl.ipc_socket()
            try:
                import gi
                gi.require_version('Gtk', '4.0')
                gi.require_version('Gtk4LayerShell', '1.0')
                from gi.repository import Gio
                infos = ThreadPoolExecutor(1).submit(Gio.AppInfo.get_all)  # reads while GTK loads
                from gi.repository import Gtk4LayerShell as LS, Gtk, Gdk, GLib, Pango
                import bar_skin as skin
                import chars
                painter = skin.load(dl.root()/'bar-strip.so')
                GLib.set_prgname('awm-menu')
                ready = bool(painter and sock and Gtk.init_check() and LS.is_supported())
            except (ImportError, ValueError):
                ready = False
            if ready:
                picked = Menu(painter, sock).run(infos)
        finally:
            if dl.read_pid('menu') == os.getpid():
                dl.clear_pid('menu')
    if not ready:
        fuzzel(CHILD_ENV)
    if picked:
        remember(picked)
        open_app(picked, CHILD_ENV)
