#!/usr/bin/python3
"""Freeze the nested viewport once. Select and crop in output pixels, not world coordinates."""
import argparse
import datetime
import fcntl
import io
import math
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile

import awmlib as dl
sys.path.append(str(Path(dl.__file__).resolve().parent/'widgets'))
import lang  # noqa: E402

ROOT = Path(__file__).resolve().parent


def bounds(a, b, allocation, pixels):
    def point(p):
        return tuple(max(0, min(n, round(x*n/w))) for x, w, n in zip(p, allocation, pixels))
    x, y = point(a)
    u, v = point(b)
    return min(x, u), min(y, v), abs(x-u), abs(y-v)


def region(spec, size):
    m = re.fullmatch(r'(\d+),(\d+) (\d+)x(\d+)', spec)
    if not m:
        raise ValueError('expected a region like "120,90 640x360"')
    x, y, w, h = map(int, m.groups())
    if not w or not h or x+w > size[0] or y+h > size[1]:
        raise ValueError('selection outside the %dx%d viewport' % size)
    return x, y, w, h


def picker(data):
    import gi
    import cairo
    gi.require_version('Gtk4LayerShell', '1.0')
    from gi.repository import Gtk4LayerShell as LS
    gi.require_version('Gtk', '4.0')
    from gi.repository import Gtk, Gdk, GLib
    Gtk.init()
    if not LS.is_supported():
        raise RuntimeError('layer shell unavailable on this display')
    frame = cairo.ImageSurface.create_from_png(io.BytesIO(data))
    size = frame.get_width(), frame.get_height()
    loop = GLib.MainLoop()
    win = Gtk.Window(decorated=False, title='AsciiWm snip')
    LS.init_for_window(win)
    LS.set_namespace(win, 'awm-snip')
    LS.set_layer(win, LS.Layer.OVERLAY)
    LS.set_exclusive_zone(win, -1)
    for edge in (LS.Edge.LEFT, LS.Edge.RIGHT, LS.Edge.TOP, LS.Edge.BOTTOM):
        LS.set_anchor(win, edge, True)
    LS.set_keyboard_mode(win, LS.KeyboardMode.EXCLUSIVE)
    sys.path.insert(0, str(ROOT/'widgets'))
    import chars
    fancy = dl.cards_ascii()
    area = Gtk.DrawingArea(hexpand=True, vexpand=True)
    win.set_child(area)
    area.set_cursor_from_name('crosshair')
    start = end = None

    def selection():
        return bounds(start, end, (area.get_width(), area.get_height()), size)

    def draw(_, cr, width, height):
        cr.save()
        cr.scale(width/size[0], height/size[1])
        cr.set_source_surface(frame)
        cr.paint()
        cr.restore()
        cr.rectangle(0, 0, width, height)
        label = '[ drag to snip ]   [ Esc cancels ]' if fancy else 'Drag to snip    •    Esc cancels'
        if start:
            x, y, w, h = selection()
            label = f'[ {w} x {h} px ]' if fancy else f'{w} × {h} px'
            x, y, w, h = bounds(start, end, (width, height), (width, height))
            cr.rectangle(x, y, w, h)
            cr.set_fill_rule(cairo.FILL_RULE_EVEN_ODD)
        cr.set_source_rgba(.02, .04, .1, .44)
        cr.fill()
        if start:
            if fancy:
                chars.outline(cr, x, y, w, h)
        if start and not fancy:
            cr.set_source_rgb(.52, .98, .88)
            cr.set_line_width(2)
            cr.rectangle(x-1, y-1, w+2, h+2)
            cr.stroke()
        cr.select_font_face(chars.FACE if fancy else 'sans-serif', 0, 1)
        cr.set_font_size(14)
        tw = lang.advance(cr, label)
        left = (width-tw)/2
        top = height-54 if start and min(start[1], end[1]) < 60 else 18
        cr.set_source_rgba(.05, .09, .15, .97)
        cr.rectangle(left-18, top, tw+36, 36)
        cr.fill()
        cr.move_to(left, top+23)
        cr.set_source_rgb(.7, 1, .94)
        lang.show_text(cr, label)

    def begin(_, x, y):
        nonlocal start, end
        start = end = (x, y)
        area.queue_draw()

    def update(_, dx, dy):
        nonlocal end
        end = start[0]+dx, start[1]+dy
        area.queue_draw()

    def finish(g, dx, dy):
        update(g, dx, dy)
        box = selection()
        if box[2] and box[3]:
            print('%d,%d %dx%d' % box, flush=True)
        loop.quit()

    drag = Gtk.GestureDrag(button=1)
    drag.connect('drag-begin', begin)
    drag.connect('drag-update', update)
    drag.connect('drag-end', finish)
    area.add_controller(drag)
    cancel = Gtk.GestureClick(button=3)
    cancel.connect('pressed', lambda *_: loop.quit())
    area.add_controller(cancel)
    keys = Gtk.EventControllerKey()
    keys.connect('key-pressed', lambda _, key, *_args: key == Gdk.KEY_Escape and (loop.quit() or True))
    win.add_controller(keys)
    win.connect('close-request', lambda *_: loop.quit())
    area.set_draw_func(draw)
    GLib.timeout_add_seconds(90, loop.quit)
    win.present()
    loop.run()
    win.destroy()


def display_env(display):
    env = dict(os.environ, WAYLAND_DISPLAY=display, GDK_BACKEND='wayland')
    for key in ('WAYLAND_SOCKET', 'DISPLAY', 'LD_PRELOAD'):
        env.pop(key, None)
    return env


def parent_display(pid):
    try:
        for entry in Path(f'/proc/{pid}/environ').read_bytes().split(b'\0'):
            if entry.startswith(b'WAYLAND_DISPLAY='):
                return os.fsdecode(entry.split(b'=', 1)[1])
    except OSError:
        pass
    return None


def recent():
    """Only default AsciiWm filenames, never clipboard history or arbitrary pictures."""
    import heapq
    directory = dl.pictures_dir() / 'Screenshots'
    paths = (p for p in directory.glob('awm-*.png')
             if re.fullmatch(r'awm-\d{8}-\d{6}-\d{6}\.png', p.name)
             and not p.is_symlink() and p.is_file())
    return heapq.nlargest(5, paths)


def read_png(path):
    # Do not follow a replacement symlink between opening the panel and copying.
    import stat
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as f:
        st = os.fstat(f.fileno())
        if not stat.S_ISREG(st.st_mode) or st.st_uid != os.getuid() or st.st_size > 96 * 1024**2:
            raise ValueError('not a local AsciiWm capture')
        data = f.read(st.st_size)
    if not data.startswith(b'\x89PNG\r\n\x1a\n') or not data.endswith(b'IEND\xaeB`\x82'):
        raise ValueError('incomplete PNG')
    return data


def gallery(paths):
    import gi
    gi.require_version('Gtk4LayerShell', '1.0')
    from gi.repository import Gtk4LayerShell as LS
    gi.require_version('Gtk', '4.0')
    gi.require_version('GdkPixbuf', '2.0')
    from gi.repository import Gtk, Gdk, GLib, GdkPixbuf
    Gtk.init()
    if not LS.is_supported():
        raise RuntimeError('layer shell unavailable on this display')
    loop = GLib.MainLoop()
    lang.follow()
    win = Gtk.Window(decorated=False, title='AsciiWm captures', resizable=False)
    LS.init_for_window(win)
    LS.set_namespace(win, 'awm-captures')
    LS.set_layer(win, LS.Layer.OVERLAY)
    LS.set_exclusive_zone(win, -1)
    LS.set_keyboard_mode(win, LS.KeyboardMode.EXCLUSIVE)
    css = Gtk.CssProvider()
    css.load_from_string("""
        window { background: transparent; }
        .panel { background: #111c2c; color: #e1ebf9; padding: 20px;
                 border: 1px solid #40516a; border-radius: 18px; }
        button { color: #e1ebf9; background: #1b2a40; border: 1px solid #2a3c56;
                 padding: 8px 14px; border-radius: 10px; }
        button:focus, button:hover { background: #213f49; border-color: #7fe6cc; }
        .mint { color: #91f3d9; font-weight: bold; }
        .note { color: #aec1dc; font-size: 13px; }
    """)
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                              Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=9, css_classes=['panel'])
    sys.path.insert(0, str(ROOT/'widgets'))
    import chars
    lib = chars.painter() if dl.cards_ascii() else None
    heading = Gtk.Box(spacing=16)
    if lib:
        import bar_skin
        import cairo
        word = chars.heading('SNIPS', lib), 'SNIPS'
        heading.append(word[0])
        heading.append(Gtk.Box(hexpand=True))
        win.set_child(chars.dressed(box, word=word, lib=lib))
    else:
        heading.append(Gtk.Label(label='RECENT CAPTURES', css_classes=['mint'], hexpand=True, xalign=0))
        win.set_child(box)
    close = Gtk.Button(label='[x]' if lib else 'Esc  ×', css_classes=['close'] if lib else [])
    close.connect('clicked', lambda *_: loop.quit())
    heading.append(close)
    box.append(heading)
    box.append(Gtk.Label(label='Choose a snip to copy to AsciiWm and the desktop.', xalign=0,
                         css_classes=['note']))
    valid = set()

    def select(index):
        if index in valid:
            print(index, flush=True)
            loop.quit()
            return True
        return False

    for i, path in enumerate(paths, 1):
        try:
            data = read_png(path)
            loader = GdkPixbuf.PixbufLoader.new_with_type('png')
            dimensions = []

            def prepare(obj, w, h):
                dimensions.append(f'{w} × {h} px')
                scale = min(110/w, 56/h)
                obj.set_size(max(1, round(w*scale)), max(1, round(h*scale)))

            loader.connect('size-prepared', prepare)
            loader.write(data)
            loader.close()
            thumb = Gdk.Texture.new_for_pixbuf(loader.get_pixbuf())
            stamp = datetime.datetime.strptime(path.name, 'awm-%Y%m%d-%H%M%S-%f.png')
        except (OSError, ValueError, GLib.Error, TypeError):
            continue
        valid.add(i)
        row = Gtk.Box(spacing=16)
        row.append(Gtk.Label(label=str(i), css_classes=['mint']))
        if lib:
            pic = bar_skin.Picture(lib, chars.COLOURS[4])
            pic.set_hexpand(False)
            pic.put(cairo.ImageSurface.create_from_png(io.BytesIO(data)))
        else:
            pic = Gtk.Picture.new_for_paintable(thumb)
        pic.set_size_request(130 if lib else 110, 56)
        row.append(pic)
        info = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER, spacing=4)
        info.append(Gtk.Label(label=lang.strftime('%b %d   %H:%M:%S', stamp), xalign=0))
        info.append(Gtk.Label(label=dimensions[0], xalign=0, css_classes=['note']))
        row.append(info)
        row.append(Gtk.Label(label='Copy', hexpand=True, xalign=1, css_classes=['mint']))
        button = Gtk.Button(child=row)
        button.connect('clicked', lambda _, n=i: select(n))
        box.append(button)
    if not valid:
        box.append(Gtk.Label(label=dl.keys('No saved captures yet. Try Alt + Shift + S.'), margin_top=18))

    def press(_, key, *_args):
        if key == Gdk.KEY_Escape:
            loop.quit()
            return True
        return select(key - Gdk.KEY_0)

    keys = Gtk.EventControllerKey()
    keys.connect('key-pressed', press)
    win.add_controller(keys)
    win.connect('close-request', lambda *_: loop.quit())
    GLib.timeout_add_seconds(60, loop.quit)
    win.present()
    loop.run()
    win.destroy()


def choose(data, display, paths=None):
    env = display_env(display)
    env.update(LD_PRELOAD='libgtk4-layer-shell.so.0', GTK_A11Y='none', GSK_RENDERER='cairo')
    mode = ['--picker'] if paths is None else ['--gallery', *paths]
    p = sp.run([sys.executable, __file__, *mode], input=data, stdout=sp.PIPE,
               env=env, timeout=95)
    if p.returncode:
        raise RuntimeError('picker failed: check gtk4-layer-shell, python-gobject and python-cairo')
    return p.stdout.decode().strip()


def whole(data):
    return data.startswith(b'\x89PNG\r\n\x1a\n') and data.endswith(b'IEND\xaeB`\x82')


def screen(display):
    """The view as you see it, with the bar, cards, dock and blur. None when that is not possible."""
    try:
        p = sp.run(['grim', *dl.one_screen(), '-'], env=display_env(display), capture_output=True, timeout=3)
    except (OSError, sp.TimeoutExpired):  # no grim, or a hidden canvas that draws no frames
        return None
    return p.stdout if p.returncode == 0 and whole(p.stdout) else None


def capture(sock, window, display=None):
    seen = None if window or not display else screen(display)
    if seen:
        return seen

    def msg(*args):
        p = sp.run([ROOT/'asciiwm', 'msg', *args], env=dict(os.environ, ASCIIWM_SOCKET=sock),
                   capture_output=True, timeout=10)
        if p.returncode:
            raise RuntimeError(p.stderr.decode(errors='replace').strip() or 'capture failed')
        return p.stdout
    if window:
        data = msg('screenshot', 'window', '-o', '-')
    else:
        zoom = float(msg('zoom').split()[0])
        if not math.isfinite(zoom) or zoom <= 0:
            raise ValueError('invalid canvas zoom')
        data = msg('screenshot', '--scale', str(zoom), '-o', '-')
    if not whole(data):
        raise RuntimeError('incomplete PNG from compositor')
    return data


def crop(data, spec):
    import cairo
    src = cairo.ImageSurface.create_from_png(io.BytesIO(data))
    x, y, w, h = region(spec, (src.get_width(), src.get_height()))
    dst = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    ctx = cairo.Context(dst)
    ctx.set_source_surface(src, -x, -y)
    ctx.paint()
    out = io.BytesIO()
    dst.write_to_png(out)
    return out.getvalue()


def save(data, out):
    out.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    tmp = tempfile.NamedTemporaryFile(dir=out.parent, delete=False)
    try:
        with tmp:
            tmp.write(data)
        os.replace(tmp.name, out)
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def copy(data, display):
    if not display:
        return False
    try:
        return sp.run(['wl-copy', '--type', 'image/png'], input=data, env=display_env(display),
                      stdout=sp.DEVNULL, stderr=sp.DEVNULL, timeout=4).returncode == 0
    except (OSError, sp.TimeoutExpired):
        return False


def notify(text):
    try:
        sp.run(['notify-send', '-t', '3000', lang.t('AsciiWm capture'), lang.t(text)], timeout=2,
               stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    except (OSError, sp.TimeoutExpired):
        pass


def main(argv):
    snip = argv[0] == 'snip'
    parser = argparse.ArgumentParser(prog='awm '+argv[0])
    history = argv[0] == 'captures'
    if history:
        parser.add_argument('action', choices=['list', 'copy'], nargs='?')
        parser.add_argument('number', type=int, nargs='?', choices=range(1, 6))
    else:
        parser.add_argument('file', nargs='?', type=Path)
    parser.add_argument('--quiet', action='store_true')
    if history:
        parser.set_defaults(copy=True)
    elif snip:
        parser.add_argument('--region', metavar='"X,Y WxH"')
        parser.add_argument('--no-copy', dest='copy', action='store_false')
    else:
        parser.add_argument('--window', action='store_true')
        parser.add_argument('--copy', action='store_true')
    args = parser.parse_args(argv[1:])
    if history:
        paths = recent()
        if (args.action == 'copy') != (args.number is not None):
            parser.error('use awm captures copy NUMBER')
        if args.action == 'list':
            for i, path in enumerate(paths, 1):
                print(i, path)
            return 0
    sock = dl.ipc_socket()
    inner = dl.display_name() if sock else None
    if not sock or not inner:
        raise RuntimeError('start AsciiWm first')
    pid = dl._peer_pid(Path(sock))
    if Path(f'/proc/{pid}/exe').resolve() != ROOT/'asciiwm':
        raise RuntimeError('wrong compositor for this installation')
    with (dl.runtime()/f'awm-snip-{pid}.lock').open('a') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise RuntimeError('a capture is already in progress') from None
        if history:
            number = args.number or choose(b'', inner, paths)
            if not number:
                return 0
            if not 1 <= int(number) <= len(paths):
                raise ValueError('capture not found; use awm captures list')
            path = paths[int(number)-1]
            data = read_png(path)
        else:
            data = capture(sock, not snip and args.window, inner)
            if snip:
                spec = args.region if args.region is not None else choose(data, inner)
                if not spec:
                    return 0
                data = crop(data, spec)
            name = datetime.datetime.now().strftime('awm-%Y%m%d-%H%M%S-%f.png')
            path = args.file.expanduser() if args.file else dl.pictures_dir()/'Screenshots'/name
            save(data, path)
        print(path, flush=True)
        if args.copy:
            failed = [label for label, display in [('AsciiWm', inner)] + ([] if dl.is_session(pid) else [('host', parent_display(pid))])
                      if not copy(data, display)]
            message = 'Copied' if history else 'Saved and copied'
            if failed:
                message = ('' if history else 'Saved; ') + 'clipboard failed: '+', '.join(failed)
            if failed:
                print(message, file=sys.stderr)
            if not args.quiet:
                notify(f'{message}\n{path}')
            return int(bool(failed))
    return 0


if __name__ == '__main__':
    if sys.argv[1:] == ['--picker']:
        picker(sys.stdin.buffer.read())
    elif sys.argv[1:2] == ['--gallery']:
        gallery([Path(p) for p in sys.argv[2:]])
    else:
        try:
            sys.exit(main(sys.argv[1:]))
        except (ImportError, OSError, ValueError, RuntimeError, sp.TimeoutExpired) as exc:
            if '--quiet' not in sys.argv:
                notify(str(exc))
            sys.exit('AsciiWm capture: '+str(exc))