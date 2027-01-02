#!/usr/bin/python3
"""Notifications drawn with characters, when AsciiWm is the window manager.

This is the notification service of the login (org.freedesktop.Notifications), so every
app that notifies ends up here. All notices share one window, because the painter of the
characters keeps one picture per program.
"""
import atexit
import html
import io
import json
import os
from pathlib import Path
import pickle
import re
import signal
import subprocess
import sys
import threading
import time
from urllib.parse import unquote, urlparse

sys.path.insert(1, str(Path(__file__).resolve().parent.parent))
from awmlib import clock_text  # noqa: E402

LIB = 'libgtk4-layer-shell.so.0'
if __name__ == '__main__' and '--window' in sys.argv and 'libgtk4-layer-shell' not in os.environ.get('LD_PRELOAD', ''):
    env = dict(os.environ, LD_PRELOAD=LIB + (':' + os.environ['LD_PRELOAD'] if os.environ.get('LD_PRELOAD') else ''))
    os.execve(sys.executable, [sys.executable] + sys.argv, env)

WIDE, SHOWN = 380, 4
REACH, SLIDE = 18, .28
STAY = {0: 4.0, 1: 7.0, 2: 0.0}
EXPIRED, DISMISSED, CLOSED = 1, 2, 3
NAME, PATH = 'org.freedesktop.Notifications', '/org/freedesktop/Notifications'
XML = """<node><interface name="org.freedesktop.Notifications">
<method name="GetCapabilities"><arg type="as" direction="out"/></method>
<method name="GetServerInformation"><arg type="s" direction="out"/><arg type="s" direction="out"/>
 <arg type="s" direction="out"/><arg type="s" direction="out"/></method>
<method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
 <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
 <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/></method>
<method name="CloseNotification"><arg type="u" direction="in"/></method>
<signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
<signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
</interface></node>"""
OURS = 'io.github.euroysx.AsciiWm.Notices'
OUR_XML = f"""<node><interface name="{OURS}">
<method name="List"><arg type="s" direction="out"/></method>
<method name="Drop"><arg type="u" direction="in"/></method>
<method name="Open"><arg type="u" direction="in"/></method>
<method name="Seen"/>
<method name="Follow"><arg type="s" direction="in"/></method>
<method name="Quiet"><arg type="b" direction="in"/></method>
<signal name="Changed"><arg type="u"/><arg type="b"/></signal>
<signal name="Came"><arg type="u"/><arg type="s"/><arg type="s"/><arg type="s"/></signal>
</interface></node>"""
KEPT, ISLAND_STAY = 60, 6.0
TAGS = re.compile(r'</?(?:b|i|u|a|p|tt|big|small|span|img)\b[^<>]*>', re.I)
SAME = 'x-canonical-private-synchronous', 'x-dunst-stack-tag'


def plain(text, most=600):
    """The words of a body: apps may send simple markup, and characters need none."""
    text = html.unescape(TAGS.sub('', re.sub(r'<br\s*/?>', '\n', text, flags=re.I)))
    text = ''.join(c for c in text if c == '\n' or c.isprintable())
    text = re.sub(r'\n{2,}', '\n', text).strip()
    return text if len(text) <= most else text[:most - 1] + '…'


class Notice:
    def __init__(self, number, app, icon, title, body, actions, hints, wait, sender=''):
        self.id, self.app, self.icon, self.hints, self.sender = number, plain(app, 40), icon, hints, sender
        self.title, self.body = plain(title, 160).replace('\n', ' '), plain(body)
        self.actions = [(k, plain(v, 40)) for k, v in zip(actions[::2], actions[1::2])]
        level = hints.get('urgency', 1)
        self.level = level if level in STAY else 1
        self.left = wait / 1000 if wait > 0 else 0.0 if wait == 0 else STAY[self.level]
        self.forever = not self.left
        value = hints.get('value')
        self.value = max(0, min(100, value)) if isinstance(value, (int, float)) and not isinstance(value, bool) else None
        self.at = clock_text()

    @property
    def tag(self):
        return next(((self.app, self.hints[k]) for k in SAME if self.hints.get(k)), None)


class Stack:
    """Which notices there are, newest first. Knows nothing of windows, so it can be tested."""
    def __init__(self):
        self.items, self.last = [], 0

    def add(self, replaces, *what):
        old = next((n for n in self.items if n.id == replaces), None) if replaces else None
        if not old:
            fresh = Notice(0, *what)
            old = next((n for n in self.items if fresh.tag and n.tag == fresh.tag), None)
        if old:
            notice = Notice(old.id, *what)
            self.items[self.items.index(old)] = notice
        else:
            self.last = self.last % 0xffffffff + 1
            notice = Notice(self.last, *what)
            self.items.insert(0, notice)
        return notice

    def put(self, number, *what):
        notice = Notice(number, *what)
        at = next((i for i, n in enumerate(self.items) if n.id == number), None)
        if at is None:
            self.items.insert(0, notice)
        else:
            self.items[at] = notice
        return notice

    def shown(self):
        """The newest ones; what needs an answer is not pushed out by what does not."""
        urgent = [n for n in self.items if n.level == 2][:SHOWN]
        others = [n for n in self.items if n.level != 2][:SHOWN - len(urgent)]
        return [n for n in self.items if n in urgent or n in others]

    def pass_time(self, seconds):
        """Only what can be read gets older. Returns the ones that are done."""
        done = []
        for n in self.shown():
            if not n.forever:
                n.left -= seconds
                if n.left <= 0:
                    done.append(n)
        return done

    def take(self, number):
        found = next((n for n in self.items if n.id == number), None)
        if found:
            self.items.remove(found)
        return found


class Past:
    """What came since the login, newest first. Only in memory: it is gone when you log out."""
    def __init__(self):
        self.items, self.last = [], 0

    def add(self, notice, now=None):
        if notice.tag or notice.hints.get('transient') or not (notice.title or notice.body):
            return None
        old = next((e for e in self.items if e['id'] == notice.id and e['live']), None)
        if old:
            self.items.remove(old)
        self.last += 1
        entry = dict(key=self.last, id=notice.id, live=True, app=notice.app, title=notice.title, body=notice.body, at=notice.at,
                     when=time.time() if now is None else now, level=notice.level, new=True, pid=0,
                     entry=str(notice.hints.get('desktop-entry') or '')[:200], acts='default' in dict(notice.actions))
        self.items.insert(0, entry)
        del self.items[KEPT:]
        return entry

    def closed(self, number):
        for e in self.items:
            if e['id'] == number:
                e['live'] = False

    def drop(self, key):
        self.items = [e for e in self.items if key and e['key'] != key]

    def seen(self):
        for e in self.items:
            e['new'] = False

    def find(self, key):
        return next((e for e in self.items if e['key'] == key), None)

    @property
    def unread(self):
        return sum(e['new'] for e in self.items)


def brief(notice):
    """Short enough for the island, with nothing to answer: a card would only be bigger."""
    return (notice.level < 2 and not notice.forever and notice.value is None and '\n' not in notice.body and
            len(notice.title) <= 48 and len(notice.body) <= 60 and all(k == 'default' or not v for k, v in notice.actions))


def below_bell(spot, wide, gap=12, row=52):
    """(distance from the right edge, extra distance from the bar) for a card of this width below the bell, or None.
    spot is what the bar wrote down; messages that hang there already stay readable."""
    try:
        os.kill(spot['pid'], 0)
        left = max(gap, min(spot['wide'] - wide - gap, spot['x'] - wide / 2))
        taken = any(a < left + wide and b > left for a, b in spot['drops'])
        return round(spot['wide'] - wide - left), row if taken else 0
    except (OSError, TypeError, KeyError, ValueError, OverflowError):
        return None


def owner(windows, notice, pid):
    """The window of the app that sent it, to fly there."""
    entry = str(notice.hints.get('desktop-entry') or '').lower().removesuffix('.desktop')
    windows = [w for w in windows if not w.get('is_widget')]
    return (next((w for w in windows if pid and w.get('pid') == pid), None) or
            next((w for w in windows if entry and (w.get('app_id') or '').lower() == entry), None))


def window():
    os.environ.setdefault('GSK_RENDERER', 'cairo')
    sys.path[:0] = [str(Path(__file__).resolve().parent.parent), str(Path(__file__).resolve().parent)]
    import cairo
    import gi
    gi.require_version('Gtk', '4.0')
    gi.require_version('Gtk4LayerShell', '1.0')
    gi.require_version('GdkPixbuf', '2.0')
    from gi.repository import GdkPixbuf, Gio, GLib, Graphene, Gtk, Gtk4LayerShell as LS, Pango
    import awmlib as dl
    import kit
    import chars

    if os.environ.get('XDG_CURRENT_DESKTOP') != 'asciiwm':
        sys.exit('awm-notices: start this inside AsciiWm')
    GLib.set_prgname('awm-notices')
    Gtk.init()
    import lang
    lang.follow()
    kit._init_css()
    lib = chars.painter() if kit.ASCII else None
    stack, loop = Stack(), GLib.MainLoop()
    signal.signal(signal.SIGCHLD, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, lambda *_: GLib.idle_add(loop.quit))
    orders, answers = os.fdopen(os.dup(0), 'rb'), os.fdopen(os.dup(1), 'wb')
    os.dup2(2, 1)

    class Slide(Gtk.Box):
        """The card comes out of the bar and goes back into it. The window ends at the bar, which cuts it off there."""
        out, goal, last, ticking, up = 0., 0, 0., 0, True

        def go(self, goal):
            self.goal = goal
            if not self.ticking:
                self.last, self.ticking = 0., self.add_tick_callback(self.tick)

        def tick(self, _w, _clock):
            now = time.monotonic()
            gap, self.last = min(.05, now - self.last) if self.last else .016, now
            self.out = min(1., self.out + gap/SLIDE) if self.goal else max(0., self.out - gap/SLIDE)
            self.queue_draw()
            if self.out != self.goal:
                return True
            self.ticking = 0
            if not self.goal:
                kit.empty(body)
                win.set_visible(False)
            return False

        def do_snapshot(self, snap):
            w, h = self.get_width(), self.get_height()
            away = round((1 - self.out)**3 * h)
            snap.push_clip(Graphene.Rect().init(0, 0, w, h))
            snap.translate(Graphene.Point().init(0, -away if self.up else away))
            Gtk.Box.do_snapshot(self, snap)
            snap.pop()

    win = Gtk.Window(title='AsciiWm · Notices', decorated=False, resizable=False)
    LS.init_for_window(win)
    LS.set_namespace(win, 'awm-notices')
    LS.set_layer(win, LS.Layer.OVERLAY)
    for edge in (LS.Edge.TOP, LS.Edge.RIGHT):
        LS.set_anchor(win, edge, True)
    LS.set_exclusive_zone(win, -1)
    LS.set_keyboard_mode(win, LS.KeyboardMode.NONE)
    card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=['card'])
    card.set_size_request(WIDE, -1)
    slide, dress = Slide(), chars.dressed(card, lib=lib) if kit.ASCII else card
    slide.append(dress)
    win.set_child(slide)
    body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, margin_top=17, margin_bottom=15,
                   margin_start=17, margin_end=17)
    card.append(body)
    over = Gtk.EventControllerMotion()
    win.add_controller(over)
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    clock = {'timer': 0, 'last': 0}

    def words(text, style=None, lines=1, **more):
        lab = Gtk.Label(label=text, xalign=0, ellipsize=Pango.EllipsizeMode.END, max_width_chars=30, hexpand=True,
                        css_classes=[style] if style else [], **more)
        if lines > 1:
            lab.set_wrap(True)
            lab.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
            lab.set_lines(lines)
        return lab

    def picture(notice):
        """What the app wants to show, as characters. Anything unreadable is simply left out."""
        if not lib:
            return None
        import bar_skin
        hints, px = notice.hints, 56
        try:
            pix, data = None, hints.get('image-data') or hints.get('image_data')
            name = hints.get('image-path') or hints.get('image_path') or notice.icon
            if data:
                w, h, stride, alpha, bits, _n, raw = data
                raw = bytes(raw)
                if bits == 8 and 0 < w <= 2048 and 0 < h <= 2048 and stride >= w*(3 + alpha) and \
                        len(raw) >= stride*(h - 1) + w*(3 + alpha):
                    pix = GdkPixbuf.Pixbuf.new_from_bytes(GLib.Bytes.new(raw), GdkPixbuf.Colorspace.RGB, alpha, 8, w, h, stride)
            elif name:
                path = unquote(urlparse(name).path) if name.startswith('file://') else name
                if not path.startswith('/'):
                    if path.endswith('-symbolic'):
                        return None
                    theme = Gtk.IconTheme.get_for_display(win.get_display())
                    if not theme.has_icon(path):
                        return None
                    file = theme.lookup_icon(path, None, 64, 1, Gtk.TextDirection.NONE, 0).get_file()
                    path = file.get_path() if file else None
                if path and Path(path).is_file() and Path(path).stat().st_size < 8 << 20:
                    pix = GdkPixbuf.Pixbuf.new_from_file_at_size(path, 128, 128)
            if not pix:
                return None
            ok, png = pix.save_to_bufferv('png', [], [])
            shown = bar_skin.Picture(lib, chars.COLOURS[4])
            shown.put(cairo.ImageSurface.create_from_png(io.BytesIO(png)))
            shown.set_size_request(px, px)
            shown.set_hexpand(False)
            shown.set_vexpand(False)
            shown.set_valign(Gtk.Align.START)
            return shown
        except (GLib.Error, OSError, ValueError, TypeError, cairo.Error):
            return None

    def button(text, style, call):
        b = Gtk.Button(label=text, css_classes=[style] if style else [], focusable=False)
        b.connect('clicked', lambda *_: call())
        return b

    def one(notice):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
        head = Gtk.Box(spacing=8)
        name = words(('!! ' if notice.level == 2 else '') + (lang.own(notice.app.upper()) if notice.app else 'NOTICE'), 'brand')
        head.append(name)
        head.append(Gtk.Label(label=notice.at, css_classes=['tiny']))
        head.append(button('[x]' if kit.ASCII else '×', 'close', lambda: end(notice.id, DISMISSED)))
        box.append(head)
        row = Gtk.Box(spacing=12)
        icon = picture(notice)
        if icon:
            row.append(icon)
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3, hexpand=True, valign=Gtk.Align.CENTER)
        if notice.title:
            text.append(words(lang.own(notice.title), 'warn' if notice.level == 2 else None, 2))
        if notice.body:
            text.append(words(lang.own(notice.body), 'small', 5))
        row.append(text)
        box.append(row)
        if notice.value is not None:
            box.append(Gtk.ProgressBar(fraction=notice.value / 100))
        named = [(k, v) for k, v in notice.actions if k != 'default' and v][:3]
        if named:
            line = Gtk.Box(spacing=8, homogeneous=True, margin_top=2)
            for key, label in named:
                b = button(lang.own(label), None, lambda k=key: act(notice.id, k))
                b.get_child().set_ellipsize(Pango.EllipsizeMode.END)
                line.append(b)
            box.append(line)
        for number, call in ((1, lambda: act(notice.id, 'default')), (3, lambda: end(notice.id, DISMISSED))):
            click = Gtk.GestureClick(button=number)
            click.connect('released', lambda _g, _n, _x, _y, c=call: c())
            (row if number == 1 else box).add_controller(click)
        return box

    def place():
        """Below the bell; in the corner when there is none."""
        st = clock['state']
        room = dl.bar_room(st)
        output = next((o.get('name') for o in st.get('outputs') or [] if o.get('active')), None)
        folder = dl.runtime() / 'awm'
        spot = dl.read_json(folder / f'bell-{output}.json', None) or dl.read_json(folder / 'bell-screen.json', None)
        found = below_bell(spot, win.measure(Gtk.Orientation.HORIZONTAL, -1)[1]) if room[1] or room[3] else None
        right, more = found or (room[2] + 12, 0)
        near, far = (LS.Edge.BOTTOM, LS.Edge.TOP) if found and room[3] else (LS.Edge.TOP, LS.Edge.BOTTOM)
        at = near, max(room[1], room[3] if found else 0) + 10 + more, right
        reach = min(REACH, at[1])
        if at != clock.get('at'):
            clock['at'] = at
            LS.set_anchor(win, far, False)
            LS.set_anchor(win, near, True)
            LS.set_margin(win, near, at[1] - reach)
            slide.up = near == LS.Edge.TOP
            dress.set_margin_top(reach if slide.up else 0)
            dress.set_margin_bottom(0 if slide.up else reach)
            LS.set_margin(win, LS.Edge.RIGHT, right)

    def show():
        notices = stack.shown()
        if not notices:

            win.set_can_target(False)
            slide.go(0)
            return
        kit.empty(body)
        for i, notice in enumerate(notices):
            if i:
                body.append(Gtk.Separator())
            body.append(one(notice))
        waiting = len(stack.items) - len(notices)
        if waiting:
            body.append(Gtk.Separator())
            foot = Gtk.Box(spacing=8)
            foot.append(words(f'+{waiting} more', 'small'))
            foot.append(button('Clear all', 'ghost', clear))
            body.append(foot)
        clock['state'] = dl.state() or {'layers': []}
        place()
        win.set_can_target(True)
        win.present()
        slide.go(1)
        if not clock['timer']:
            clock['last'] = time.monotonic()
            clock['timer'] = GLib.timeout_add(250, tick)
        win.queue_resize()

    def tick():
        now = time.monotonic()
        gone, clock['last'] = min(1, now - clock['last']), now
        if not over.contains_pointer():
            done = stack.pass_time(gone)
            for notice in done:
                end(notice.id, EXPIRED, draw=False)
            if done:
                show()
        if stack.items:
            place()
            return True
        clock['timer'] = 0
        return False

    def tell(signal_name, *values):
        try:
            pickle.dump((signal_name, values), answers)
            answers.flush()
        except OSError:
            loop.quit()

    def end(number, why, draw=True):
        if stack.take(number):
            tell('NotificationClosed', number, why)
            if draw:
                show()

    def clear():
        for notice in list(stack.items):
            end(notice.id, DISMISSED, draw=False)
        show()

    def act(number, key):
        notice = next((n for n in stack.items if n.id == number), None)
        if not notice:
            return
        if key in dict(notice.actions):
            tell('ActionInvoked', number, key)
        if key == 'default':
            try:
                pid = bus.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
                                    'GetConnectionUnixProcessID', GLib.Variant('(s)', (notice.sender,)), None, 0, 500, None).unpack()[0]
            except GLib.Error:
                pid = 0
            window = owner((dl.state() or {}).get('windows', []), notice, pid)
            if window:
                dl.focus_window(window)
        if not notice.hints.get('resident'):
            end(number, DISMISSED)

    def listen():
        while True:
            try:
                order = pickle.load(orders)
            except (EOFError, OSError, pickle.UnpicklingError):
                GLib.idle_add(loop.quit)
                return
            GLib.idle_add(follow, order)

    def follow(order):
        if order[0] == 'put':
            stack.put(*order[1:])
        else:
            stack.take(order[1])
        show()
    threading.Thread(target=listen, daemon=True).start()
    loop.run()


REST = 45


class Window:
    """The program that draws. It only runs while there is something to read, and a little longer."""
    def __init__(self, command, heard, lost):
        self.command, self.heard, self.lost, self.program = command, heard, lost, None

    def send(self, *order):
        for _ in range(2):
            if not self.program:
                self.program = subprocess.Popen(self.command, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
                threading.Thread(target=self.read, args=(self.program,), daemon=True).start()
            try:
                pickle.dump(order, self.program.stdin)
                self.program.stdin.flush()
                return
            except OSError:
                self.program = None

    def read(self, program):
        while True:
            try:
                self.heard(*pickle.load(program.stdout))
            except (EOFError, OSError, pickle.UnpicklingError):
                break
        program.wait()
        self.lost(program)

    def close(self):
        program, self.program = self.program, None
        if program:
            try:
                program.stdin.close()
            except OSError:
                pass


def main():
    from gi.repository import Gio, GLib
    import awmlib as dl
    if os.environ.get('XDG_CURRENT_DESKTOP') != 'asciiwm':
        sys.exit('awm-notices: start this inside AsciiWm')
    stack, past, loop, bus, resting, followers, cards, told = Stack(), Past(), GLib.MainLoop(), None, 0, {}, set(), set()
    private = Gio.DBusConnection.new_for_address_sync(
        Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, None),
        Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    private.set_exit_on_close(False)
    signal.signal(signal.SIGTERM, lambda *_: GLib.idle_add(loop.quit))

    def tell(name, values):
        if name == 'NotificationClosed' and not stack.take(values[0]):
            return
        if name == 'NotificationClosed':
            past.closed(values[0])
            cards.discard(values[0])
            told.discard(values[0])
        bus.emit_signal(None, PATH, NAME, name, GLib.Variant('(us)' if name == 'ActionInvoked' else '(uu)', values))
        rest()

    def changed():
        for follower in followers:
            private.emit_signal(follower, PATH, OURS, 'Changed', GLib.Variant('(ub)', (past.unread, dl.quiet())))

    def put_away(number):
        if number in cards:
            window.send('take', number)

    def island(notice):
        """The bar that can tell this now: the one on the screen in use, with nothing over it or in it."""
        able = {output: name for name, (_watch, output) in followers.items() if output}
        if not able or not dl.island() or not brief(notice) or cards or told - {notice.id}:
            return None
        st = dl.state() or {}
        if len(st.get('outputs') or []) > 1:
            return able.get(dl.eyes_on(st))
        return None if st.get('fullscreen') else next(iter(able.values()))

    def expire(notice):
        if notice in stack.items:
            tell('NotificationClosed', (notice.id, EXPIRED))
        return False

    def remember(notice):
        entry = past.add(notice)
        if entry:
            def found(connection, result):
                try:
                    entry['pid'] = connection.call_finish(result).unpack()[0]
                except GLib.Error:
                    pass
            bus.call('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
                     GLib.Variant('(s)', (notice.sender,)), None, Gio.DBusCallFlags.NONE, 500, None, found)
            changed()
        return entry

    def visit(entry):
        if entry['live'] and entry['acts']:
            tell('ActionInvoked', (entry['id'], 'default'))
        if entry['live']:
            put_away(entry['id'])
            tell('NotificationClosed', (entry['id'], DISMISSED))
        entry['new'] = False
        changed()

        def fly():
            sender = Notice(0, '', '', '', '', [], {'desktop-entry': entry['entry']}, -1)
            there = owner((dl.state() or {}).get('windows', []), sender, entry['pid'])
            if there:
                dl.focus_window(there)
        threading.Thread(target=fly, daemon=True).start()

    def asked(_bus, sender, _path, _iface, method, args, call):
        reply = None
        if method == 'List':
            reply = GLib.Variant('(s)', (json.dumps(past.items),))
        elif method == 'Drop':
            past.drop(args.unpack()[0])
            changed()
        elif method == 'Seen':
            past.seen()
            changed()
        elif method == 'Open':
            entry = past.find(args.unpack()[0])
            if entry:
                visit(entry)
        elif method == 'Quiet':
            dl.set_pref('quiet', args.unpack()[0])
            changed()
        elif method == 'Follow':
            left(private, sender)
            watch = Gio.bus_watch_name_on_connection(private, sender, Gio.BusNameWatcherFlags.NONE, None, left)
            followers[sender] = watch, args.unpack()[0][:80]
            changed()
        call.return_value(reply)

    def left(_bus, name):
        watch, _output = followers.pop(name, (0, ''))
        if watch:
            Gio.bus_unwatch_name(watch)

    def rest():
        nonlocal resting
        if resting:
            GLib.source_remove(resting)
        resting = 0 if stack.items else GLib.timeout_add_seconds(REST, asleep)

    def asleep():
        nonlocal resting
        resting = 0
        window.close()
        return False

    def gone(program):
        if window.program is program:
            window.program = None
            for notice in list(stack.items):
                tell('NotificationClosed', (notice.id, CLOSED))
    window = Window([sys.executable, __file__, '--window'], lambda *said: GLib.idle_add(tell, *said),
                    lambda program: GLib.idle_add(gone, program))

    def called(_bus, sender, _path, _iface, method, args, call):
        reply = None
        if method == 'GetCapabilities':
            reply = GLib.Variant('(as)', (['body', 'actions', 'icon-static', 'x-canonical-private-synchronous'],))
        elif method == 'GetServerInformation':
            reply = GLib.Variant('(ssss)', ('AsciiWm', 'AsciiWm', '1.0', '1.2'))
        elif method == 'Notify':
            app, replaces, icon, title, text, actions, hints, wait = args.unpack()
            for key in ('image-data', 'image_data', 'icon_data'):
                if key in hints:
                    hints[key] = (*hints[key][:6], bytes(hints[key][6]))
            what = app, icon, title, text, actions, hints, wait, sender
            notice = stack.add(replaces, *what)
            entry = remember(notice)
            notice.hints = {k: v for k, v in hints.items() if k in SAME}
            hushed = dl.quiet() and notice.level < 2
            there = island(notice) if entry and not hushed else None
            if hushed:
                put_away(notice.id)
                GLib.idle_add(expire, notice)
            elif there:
                told.add(notice.id)
                private.emit_signal(there, PATH, OURS, 'Came', GLib.Variant('(usss)', (entry['key'], notice.app, notice.title, notice.body)))
                GLib.timeout_add(int(ISLAND_STAY * 1000), expire, notice)
            else:
                told.discard(notice.id)
                cards.add(notice.id)
                window.send('put', notice.id, *what)
            rest()
            reply = GLib.Variant('(u)', (notice.id,))
        elif method == 'CloseNotification':
            number = args.unpack()[0]
            if any(n.id == number for n in stack.items):
                put_away(number)
                tell('NotificationClosed', (number, CLOSED))
        call.return_value(reply)

    def got_bus(connection, _name):
        nonlocal bus
        bus = connection
        bus.register_object(PATH, Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], called, None, None)

    def got_name(*_):
        dl.write_pid('notices', os.getpid())
        atexit.register(dl.clear_pid, 'notices')
        private.register_object(PATH, Gio.DBusNodeInfo.new_for_xml(OUR_XML).interfaces[0], asked, None, None)
        Gio.bus_own_name_on_connection(private, OURS, Gio.BusNameOwnerFlags.REPLACE | Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT, None, None)
    Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.REPLACE | Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT,
                     got_bus, got_name, lambda *_: loop.quit())
    loop.run()
    window.close()


if __name__ == '__main__':
    window() if '--window' in sys.argv else main()
