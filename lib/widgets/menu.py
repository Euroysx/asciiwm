#!/usr/bin/python3
"""The app menu (Alt+D), drawn from characters that follow the pointer.

Type to search, Enter to open. What you open often comes first. Once you type, it also finds
open windows, cards, scenes and every shortcut, and works out sums. Every app starts through
ROOT/launch, like from fuzzel, which still takes over where the characters are switched off
or cannot be drawn. A second Alt+D closes the menu.

menu.py --list shows any other list: see awmlib.choose().
"""
from concurrent.futures import ThreadPoolExecutor
import fcntl
import json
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
from extra_models import calculate
import lang
import tint

WIDTH, ROWS, ROW = 600, 10, 36
MONTH = 30 * 86400


def plain(text):
    """Lower case without accents, so "cafe" finds "Café"."""
    return ''.join(c for c in unicodedata.normalize('NFKD', text or '') if not unicodedata.combining(c)).casefold()


def rate(word, name, more):
    """How well one typed word fits an app. 0: not at all."""
    if name == word:
        return 100
    if name.startswith(word):
        return 90 - min(9, (len(name) - len(word)) / 4)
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
    Settings pages of other desktops go last. What is no app (it has 'less') waits until
    something is typed, has to fit well, and gives way to an app that fits as well."""
    words, found = plain(text).split(), []
    for app in apps:
        less = app.get('less', 0)
        rates = [rate(word, app['plain'], app['more']) for word in words]
        if less and (not words or min(rates) < 40) or not all(rates):
            continue
        found.append((less * len(words) - sum(rates), -habit(used.get(app['id']), now), app.get('foreign', False),
                      app.get('order', 0), app['plain'], app['id'], app))
    real = [hit for hit in found if all(rate(word, hit[-1]['plain'], hit[-1]['more']) > 10 for word in words)]
    return [hit[-1] for hit in sorted(real or found, key=lambda hit: hit[:-1])]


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


def entry(kind, key, name, about='', mark='', more='', **kw):
    said = lang.t(name) if kind in ('card', 'key', 'setting') else name
    return {'id': f'{kind}:{key}', 'name': name, 'about': about, 'mark': mark, 'plain': plain(said),
            'more': plain(f'{about} {more}' + (f' {name}' if said != name else '')), **kw}


def total(text):
    """The answer, when a sum was typed."""
    if not re.search(r'\d\s*%?\s*[-+*/×÷−%]|\(', text) or not re.search(r'\d', text):
        return []
    try:
        answer = calculate(text.strip().rstrip('='))
    except ValueError:
        return []
    return [entry('sum', '', answer, 'Enter copies it', '=', copy=answer)]


def everything(st):
    """What Alt+D finds besides apps: windows, cards, scenes and the shortcuts, each with its key."""
    import keysheet
    import widget_tools
    session = dl.is_session()
    found, tools, commands = [], str(dl.root()/'awmw'), str(dl.root()/'awm')
    for w in st.get('windows', []):
        app = w.get('app_id') or ''
        if not w.get('is_widget') and not app.startswith('awm-'):
            title = ' '.join((w.get('title') or app or 'Window').split())
            found.append(entry('window', w['id'], title, 'go to window', '[]', app, less=2, window=w['id']))
    for name, title in widget_tools.WIDGET_TITLES.items():
        title, _, about = title.partition(' · ')
        is_open = widget_tools.is_open(name, st)
        found.append(entry('card', name, title, 'close card' if is_open else 'open card',
                           '[x]' if is_open else '[ ]', f'{name} {about} widget', less=4,
                           action=f'exec {tools} toggle {name}'))
    for name in dl.BACKDROPS:
        found.append(entry('scene', name, name.capitalize(), 'show scene', '~', 'background', less=6,
                           action=f'exec {commands} bg set {name}'))
    found.append(entry('setting', 'light', 'Dark mode' if dl.light(True) else 'Light mode', 'switch colours', '*',
                       'theme light dark bright', less=6, action=f'exec {commands} light toggle'))
    found.append(entry('setting', 'news', "What's new", 'after updates', '*', 'news changelog version', less=6,
                       action=f'exec {commands} news'))
    seen = set()
    for key, _scope, action in keysheet.read_bindings().get('keys', []):
        group, text = keysheet.describe(action)
        if group == 'system' and (not session or key.lower().startswith('xf86')):
            continue
        if action in seen or action.endswith('/launch alt+d') or text.startswith('Run: '):
            continue
        seen.add(action)
        name, _, about = text.partition(' · ')
        found.append(entry('key', action, name, keysheet.key_text(key), '>', about, less=8, action=action))
    return found


def listed(rows):
    """The rows of awmlib.choose(), in the order they came."""
    return [entry('row', n, r['name'], r.get('about', ''), r.get('mark', ''), order=n, number=n)
            for n, r in enumerate(rows)]


def history():
    return dl.awm_state() / 'menu.json'


def remember(app):
    used = dl.read_json(history(), {})
    used = used if isinstance(used, dict) else {}
    now = time.time()
    used[app['id']] = [round(habit(used.get(app['id']), now) + 1, 3), int(now)]
    dl.write_json(history(), used)


def open_app(app, env):
    if 'copy' in app:
        sp.run(['wl-copy', '--', app['copy']], env=env, stdout=sp.DEVNULL, stderr=sp.DEVNULL, timeout=4)
        return
    if 'window' in app:
        if env.get('AWM_FLY') == '1':
            sp.run([str(dl.root()/'awm'), 'center', '--id', str(app['window'])], env=env, timeout=12)
        else:
            dl.focus_window(app['window'])
        return
    if 'action' in app:
        time.sleep(.12)
        words = app['action'].split(' ')
        if env.get('AWM_FLY') == '1' and words[0] == 'exec' and words[1:] and Path(words[1]).name in ('awmw', 'launch'):
            words[1:1] = ['/usr/bin/env', 'AWM_FLY=1']
        dl.canvas_msg('action', *words)
        return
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


def css(p, accent):
    return f"""
window {{ background: transparent; }}
.menu {{ padding: 14px 18px 12px; }}
.menu label, .menu entry {{ color: {p['text']}; font-family: {chars.MONO}; font-size: 13px; }}
.menu .dim, .menu .about {{ color: {p['dim']}; font-size: 11px; }}
.menu .prompt, .menu .mark {{ color: {accent}; font-weight: 700; }}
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
    def __init__(self, lib, sock, spec=None):
        self.loop, self.chosen = GLib.MainLoop(), None
        self.spec, self.others = spec, []
        self.name = (spec or {}).get('title', 'APPS')
        self.asks = bool(spec) and not spec.get('rows')
        self.used = dl.read_json(history(), {})
        self.used = self.used if isinstance(self.used, dict) else {}
        self.apps, self.found, self.at, self.top, self.mouse = [], [], 0, 0, None
        st = self.state = dl.state() or {}
        wide, high = dl.viewport(st)
        colours = dl.shell_palette()
        self.ascii_icons = dl.prefs().get('ascii_icons', True) is not False
        self.ink = colours['text']
        self.accent = next((accent for layer, accent in dl.BACKDROPS.values() if layer in st.get('layers', [])),
                           dl.STILL_ACCENT)
        self.count = max(3, min(ROWS, int((high - 170) // ROW)))
        if spec:
            self.count = min(self.count, len(spec.get('rows') or []))

        win = self.win = Gtk.Window(title=self.name.capitalize(), decorated=False, resizable=False)
        Gtk.Settings.get_default().set_property('gtk-cursor-blink', False)
        LS.init_for_window(win)
        LS.set_namespace(win, 'launcher')
        LS.set_layer(win, LS.Layer.OVERLAY)
        LS.set_exclusive_zone(win, -1)
        LS.set_keyboard_mode(win, LS.KeyboardMode.EXCLUSIVE)
        style = Gtk.CssProvider()
        tint.css(style, css(colours, self.accent))
        Gtk.StyleContext.add_provider_for_display(win.get_display(), style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)

        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0, css_classes=['menu'])
        self.box.set_size_request(min(WIDTH, int(wide - 24)), -1)
        head = Gtk.Box(spacing=8, margin_bottom=8)
        self.title = chars.heading(self.name, lib, colours['text'])
        head.append(self.title)
        self.counter = label('', 'dim', xalign=1, hexpand=True)
        head.append(self.counter)
        self.box.append(head)
        self.line = Gtk.Box(spacing=9, margin_bottom=8)
        self.line.append(label('>', 'prompt', margin_start=12))
        self.entry = Gtk.Entry(placeholder_text=spec['prompt'] if spec else 'Apps, windows, cards, scenes, shortcuts, sums', hexpand=True, has_frame=False, margin_end=10)
        self.entry.connect('changed', self.typed)
        self.line.append(self.entry)
        self.box.append(self.line)
        self.rows = [self.row(n) for n in range(self.count)]
        self.hint = label('Enter save   Esc close' if self.asks else '↑ ↓ choose   Enter open   Esc close', 'dim', margin_top=8, xalign=.5)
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
        icon = Gtk.Stack(hhomogeneous=True)
        icon.set_size_request(26, -1)
        b = Gtk.Button(focusable=False, focus_on_click=False)
        icon.add_named(app_icons.Icon(b, 24) if self.ascii_icons else Gtk.Image(pixel_size=24), 'picture')
        icon.add_named(label('', 'mark', xalign=.5), 'mark')
        name = label('', 'name', ellipsize=Pango.EllipsizeMode.END)
        about = label('', 'about', xalign=1, hexpand=True, ellipsize=Pango.EllipsizeMode.END)
        line = Gtk.Box(spacing=12)
        for part in (icon, name, about):
            line.append(part)
        b.set_child(line)
        b.connect('clicked', lambda *_: self.open(self.top + n))
        b.parts = icon, name, about
        self.box.append(b)
        return b

    def layout_items(self, area):
        Item, found = skin.Item, [skin.Item(skin.PANEL, 0, 0, 0, area.get_width(), area.get_height())]

        def bounds(w):
            _ok, b = w.compute_bounds(area)
            return b.get_x(), b.get_y(), b.get_width(), b.get_height()
        if self.title.dots:
            found.append(Item(skin.WORD, 0, *bounds(self.title), 0, skin.rgb(self.ink), self.name.encode()[:8]))
        x, y, w, h = bounds(self.line)
        found += [Item(skin.QUIET, 0, x, y, w, h, .12), Item(skin.BUTTON, 0, x, y, w, h)]
        for n, b in enumerate(self.rows):
            if self.top + n >= len(self.found):
                break
            box = bounds(b)
            found.append(Item(skin.QUIET, 0, *box, .55))
            found.append(Item(skin.BUTTON, skin.LIT | skin.HELD if self.top + n == self.at else skin.FLAT, *box))
            self.calm(found, bounds, b.parts[0], 26)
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
        left = x + (wide - words) * (skin.side(w) if isinstance(w, Gtk.Label) else .5)
        if words > 0:
            found.append(skin.Item(skin.QUIET, 0, left, y, words, high, .08))

    def fill(self, apps):
        self.apps = apps
        self.typed()

    def more(self, future):
        """The rest is found while the apps already show."""
        try:
            self.others = future.result()
        except Exception as error:
            print('App menu:', error, file=sys.stderr)
        if self.entry.get_text().strip() and not self.at:
            self.typed()

    def typed(self, *_):
        text = self.entry.get_text()
        self.found = search(self.apps + self.others, text, self.used, time.time())
        if not self.spec:
            self.found = total(text) + self.found
        self.at = self.top = 0
        self.show()

    def mark(self):
        for n, b in enumerate(self.rows):
            here = self.top + n == self.at and self.at < len(self.found)
            (b.add_css_class if here else b.remove_css_class)('lit')
        if self.apps or self.spec and not self.asks:
            self.counter.set_text(f'{self.at + 1} / {len(self.found)}' if self.found else 'nothing found')
        self.skin.touch(.1)

    def show(self):
        for n, b in enumerate(self.rows):
            app = self.found[self.top + n] if self.top + n < len(self.found) else None
            b.set_opacity(1 if app else 0)
            b.set_sensitive(bool(app))
            icon, name, about = b.parts
            if app:
                gicon = app['info'].get_icon() if 'info' in app else None
                icon.set_visible('info' in app or bool(app['mark']))
                icon.set_visible_child_name('picture' if 'info' in app else 'mark')
                if 'info' in app:
                    picture = icon.get_child_by_name('picture')
                    source = picture.original if self.ascii_icons else picture
                    source.set_from_gicon(gicon or Gio.ThemedIcon.new('application-x-executable'))
                    if self.ascii_icons:
                        picture.refresh(app['name'], missing=not gicon)
                else:
                    icon.get_child_by_name('mark').set_text(app['mark'])
                mine = 'info' in app or 'window' in app or self.name == 'WINDOWS'
                name.set_text(lang.own(app['name']) if mine else app['name'])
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
        if self.asks:
            self.chosen = self.entry.get_text().strip() or None
            self.quit()
        elif at < len(self.found):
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

    def run(self, infos=None, pool=None):
        try:
            from gi.repository import GLibUnix
            watch = GLibUnix.signal_add
        except (ImportError, AttributeError):
            watch = GLib.unix_signal_add
        watch(GLib.PRIORITY_HIGH, signal.SIGTERM, self.quit)
        if self.spec:
            self.fill(listed(self.spec.get('rows') or []))
        else:
            self.fill(installed(infos.result()))
            pool.submit(everything, self.state).add_done_callback(lambda f: GLib.idle_add(lambda: self.more(f)))
        self.win.present()
        self.entry.grab_focus()
        self.loop.run()
        self.win.destroy()
        self.win.get_display().sync()
        return self.chosen


def fuzzel(env):
    os.execvpe('fuzzel', ['fuzzel', '--config=' + str(dl.root()/'fuzzel.ini')], env)


def take_turn(lock, title):
    """Only one menu at a time. The same key again closes it, another one takes its place."""
    mode = dl.widget_pid_path('menu').with_suffix('.mode')
    for tries in range(60):
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            if tries == 0:
                old = dl.read_pid('menu')
                same = mode.is_file() and mode.read_text() == title
                if dl.pid_alive(old):
                    os.kill(old, signal.SIGTERM)
                if same:
                    return False
            time.sleep(.03)
            continue
        mode.write_text(title)
        dl.write_pid('menu', os.getpid())
        return True
    return False


if __name__ == '__main__':
    LIB = 'libgtk4-layer-shell.so.0'
    preload = os.environ.get('LD_PRELOAD', '')
    asked = sys.argv[1:] == ['--list']
    if (asked or dl.menu_ascii()) and 'libgtk4-layer-shell' not in preload:
        os.execve(sys.executable, [sys.executable, *sys.argv],
                  dict(os.environ, LD_PRELOAD=LIB + (':' + preload if preload else '')))
    for name in ('AWM_NO_CASCADE', 'LD_PRELOAD'):
        os.environ.pop(name, None)
    rest = ':'.join(p for p in preload.split(':') if p and 'libgtk4-layer-shell' not in p)
    if rest:
        os.environ['LD_PRELOAD'] = rest
    spec = json.load(sys.stdin) if asked else None
    if not asked and not dl.menu_ascii():
        fuzzel(os.environ)
    CHILD_ENV = dict(os.environ)
    os.environ.setdefault('GTK_A11Y', 'none')
    os.environ.setdefault('GSK_RENDERER', 'cairo')

    picked, ready = None, False
    with dl.widget_pid_path('menu').with_suffix('.lock').open('a') as lock:
        if not take_turn(lock, spec['title'] if spec else 'APPS'):
            sys.exit(2)
        try:
            sock = dl.ipc_socket()
            pool = ThreadPoolExecutor(1)
            try:
                import gi
                gi.require_version('Gtk', '4.0')
                gi.require_version('Gtk4LayerShell', '1.0')
                from gi.repository import Gio
                infos = None if spec else pool.submit(Gio.AppInfo.get_all)
                from gi.repository import Gtk4LayerShell as LS, Gtk, Gdk, GLib, Pango
                import bar_skin as skin
                import chars
                import app_icons
                painter = skin.load(dl.root()/'bar-strip.so')
                GLib.set_prgname('awm-menu')
                ready = bool(painter and sock and Gtk.init_check() and LS.is_supported())
            except (ImportError, ValueError):
                pass
            if ready:
                lang.follow()
                picked = Menu(painter, sock, spec).run(infos, pool)
        finally:
            if dl.read_pid('menu') == os.getpid():
                dl.clear_pid('menu')
    if asked:
        if picked:
            print(picked if isinstance(picked, str) else picked['number'])
        sys.exit(0 if picked else 2 if ready else 3)
    if not ready:
        fuzzel(CHILD_ENV)
    if picked:
        if 'copy' not in picked and 'window' not in picked:
            remember(picked)
        open_app(picked, CHILD_ENV)
