"""On-demand desktop data for AsciiWm cards. No persistent history or control daemon."""
import ipaddress
import json
import os
from pathlib import Path
import re
import shutil
import subprocess as sp

if __package__:
    from .desktop_data import cmd
else:
    from desktop_data import cmd


def history_file():
    """Where cliphist keeps what was copied."""
    path = os.environ.get('CLIPHIST_DB_PATH')
    if not path:
        try:
            text = (Path(os.environ.get('XDG_CONFIG_HOME') or Path.home() / '.config') / 'cliphist/config').read_text()
        except OSError:
            text = ''
        found = re.search(r'(?m)^\s*db-path\s+(\S.*?)\s*$', text)
        path = found[1] if found else Path(os.environ.get('XDG_CACHE_HOME') or Path.home() / '.cache') / 'cliphist/db'
    return Path(path)


def recorders():
    """The kinds of copies somebody already saves on this screen: 'text', 'image' or all of them."""
    here, found = os.environ.get('WAYLAND_DISPLAY', '').encode(), set()
    for p in Path('/proc').glob('[0-9]*'):
        try:
            words = (p / 'cmdline').read_bytes().split(b'\0')
            if os.path.basename(words[0]) != b'wl-paste' or not {b'--watch', b'-w'} & set(words) or b'cliphist' not in b' '.join(words):
                continue
            if b'WAYLAND_DISPLAY=' + here not in (p / 'environ').read_bytes().split(b'\0'):
                continue
        except OSError:
            continue
        kind = next((words[n + 1] for n, w in enumerate(words[:-1]) if w in (b'--type', b'-t')), b'')
        found |= {k for k in ('text', 'image') if not kind or kind.startswith(k.encode())}
    return found


def record_copies():
    """Save what is copied in cliphist, unless something does already."""
    if not os.environ.get('WAYLAND_DISPLAY') or not shutil.which('cliphist') or not shutil.which('wl-paste'):
        return False
    for kind in sorted({'text', 'image'} - recorders()):
        sp.Popen(['wl-paste', '--type', kind, '--watch', 'cliphist', 'store'], start_new_session=True,
                 stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    return True


def clear_history():
    """Forget every copy. The file goes too, since a wiped one keeps the old bytes."""
    if sp.run(['cliphist', 'wipe'], stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL, timeout=10).returncode:
        return False
    history_file().unlink(missing_ok=True)
    return True


def clipboard_entries():
    if shutil.which('cliphist') and not history_file().exists():
        return {}
    listing = cmd('cliphist', 'list')
    if listing is None:
        return None
    entries = {}
    for line in listing.split('\n'):
        index, sep, preview = line.partition('\t')
        if sep and index.isascii() and index.isdigit():
            entries[index] = preview[:180]
    return entries


def decode(index):
    if not index.isascii() or not index.isdigit():
        return None
    data = sp.check_output(['cliphist', 'decode'], input=(index+'\t').encode(),
                           stderr=sp.DEVNULL, timeout=4)
    if not data or len(data) > 32*1024**2:
        return None
    for magic, mime in [(b'\x89PNG\r\n\x1a\n', 'image/png'), (b'\xff\xd8\xff', 'image/jpeg'),
                        (b'GIF8', 'image/gif'), (b'BM', 'image/bmp')]:
        if data.startswith(magic) and (magic != b'BM' or b'\0' in data):
            return mime, data
    if data.startswith(b'RIFF') and data[8:12] == b'WEBP':
        return 'image/webp', data
    if b'\0' not in data:
        data.decode('utf-8')
        return 'text/plain;charset=utf-8', data
    return None


def copy(payload):
    if not payload:
        return False
    mime, data = payload
    return sp.run(['wl-copy', '--type', mime], input=data, stdout=sp.DEVNULL,
                  stderr=sp.DEVNULL, timeout=4).returncode == 0


PICTURE = re.compile(r'\[\[ binary data (\S+ \S+) (\w+) (\d+)x(\d+) \]\]')


def picture_info(preview):
    """(size, kind, width, height) of a cliphist picture, or None for anything else."""
    m = PICTURE.fullmatch(preview.strip())
    return (m[1], m[2], int(m[3]), int(m[4])) if m and int(m[3]) and int(m[4]) else None


def picture_box(w, h):
    """(width, height, scale) of a preview. Long strips are cut off instead of shrunk to a line."""
    wide, high = (268, 84) if w > 3*h else (190, 126)
    k = min(1, wide/w, high/h)
    if h*k < 30:
        k = min(1, 30/h)
    if w*k < 40:
        k = min(1, 40/w)
    return max(1, min(wide, round(w*k))), max(1, min(high, round(h*k))), k


def thumbnail(payload, box, density=1):
    """A small cairo picture of a decoded entry, or None when it cannot be read."""
    if not payload or not payload[0].startswith('image/'):
        return None
    import cairo
    import gi
    gi.require_version('Gdk', '4.0')
    from gi.repository import Gdk, GLib
    try:
        texture = Gdk.Texture.new_from_bytes(GLib.Bytes.new(payload[1]))
    except GLib.Error:
        return None
    w, h = texture.get_width(), texture.get_height()
    data, stride = Gdk.TextureDownloader.new(texture).download_bytes()
    source = cairo.ImageSurface.create_for_data(bytearray(data.get_data()), cairo.FORMAT_ARGB32, w, h, stride)
    small = cairo.ImageSurface(cairo.FORMAT_RGB24, box[0]*density, box[1]*density)
    cr = cairo.Context(small)
    cr.set_source_rgb(.24, .29, .37)
    cr.paint()
    cr.scale(box[2]*density, box[2]*density)
    cr.set_source_surface(source, 0, 0)
    cr.get_source().set_filter(cairo.FILTER_GOOD)
    cr.paint()
    return small


def recognize(data):
    import cairo
    import io
    src = cairo.ImageSurface.create_from_png(io.BytesIO(data))
    w, h = src.get_width(), src.get_height()
    if w*h <= 2000000:
        enlarged = cairo.ImageSurface(cairo.FORMAT_RGB24, w*2, h*2)
        ctx = cairo.Context(enlarged)
        ctx.scale(2, 2)
        ctx.set_source_surface(src, 0, 0)
        ctx.get_source().set_extend(cairo.EXTEND_PAD)
        ctx.paint()
        out = io.BytesIO()
        enlarged.write_to_png(out)
        data = out.getvalue()
    return sp.check_output(['tesseract', 'stdin', 'stdout', '-l', 'eng', '--psm', '6'],
                           input=data, stderr=sp.DEVNULL, timeout=20).decode().strip()


def gateway():
    try:
        routes = json.loads(cmd('ip', '-j', '-4', 'route', 'show', 'default') or '[]')
        return next((str(ipaddress.IPv4Address(r['gateway'])) for r in routes if r.get('gateway')), None)
    except (TypeError, ValueError):
        return None


def ping(target):
    try:
        addr = str(ipaddress.ip_address(target))
        result = sp.run(['ping', '-n', '-c', '1', '-W', '1', addr], capture_output=True,
                        text=True, timeout=2, env=dict(os.environ, LC_ALL='C'))
    except (ValueError, OSError, sp.TimeoutExpired):
        return 'unavailable'
    m = re.search(r'time[=<]([\d.]+) ms', result.stdout)
    if m:
        return float(m[1])
    return None if result.returncode == 1 else 'unavailable'


def loss(samples):
    return samples.count(None)*100/len(samples) if samples else 0


def streams():
    raw = cmd('pactl', '-f', 'json', 'list', 'sink-inputs')
    if not raw:
        return None
    result = {}
    try:
        for item in json.loads(raw):
            props = item['properties']
            title = props.get('application.name') or props.get('application.process.binary') or 'Audio'
            level = max((v['value'] for v in item['volume'].values()), default=0)
            key = (int(item['index']), item.get('client'), props.get('application.process.id'), title)
            result[key] = (round(level*100/65536), bool(item['mute']))
    except (KeyError, TypeError, ValueError, AttributeError):
        return None
    return result


def adjust(key, action):
    live = streams() or {}
    if key not in live:
        return False
    level, muted = live[key]
    if action in ('Mute', 'Unmute'):
        verb, value = 'mute', '1' if action == 'Mute' else '0'
    elif action in (-5, 5):
        verb, value = 'volume', str(min(100, max(0, level+action)))+'%'
    else:
        return False
    return cmd('pactl', 'set-sink-input-'+verb, str(key[0]), value) is not None


def services(mode):
    if mode == 'Docker':
        rt = Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))
        sock = next((p for p in (rt/'docker.sock', Path('/var/run/docker.sock')) if p.is_socket()), None)
        if not sock:
            return None
        raw = cmd('docker', '--host', 'unix://'+str(sock), 'ps', '-a', '--format', '{{.Names}}\t{{.Status}}')
        if raw is None:
            return None
        return [(name, status, status.startswith(('Exited', 'Dead', 'Restarting')) or 'unhealthy' in status)
                for name, _, status in (line.partition('\t') for line in raw.splitlines())]
    bus = None
    if mode == 'User':
        socket = Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))/'bus'
        if not socket.is_socket() or socket.stat().st_uid != os.getuid():
            return None
        bus = 'unix:path='+str(socket)
    raw = cmd('systemctl', '--user' if bus else '--system', 'list-units', '--all',
              '--type=service', '--no-pager', '--output=json', bus=bus)
    try:
        rows = [(s['unit'].removesuffix('.service'), s['sub'], s['active']=='failed')
                for s in json.loads(raw) if s['load'] != 'not-found']
        return sorted(rows, key=lambda r: (not r[2], r[1] != 'running', r[0].casefold()))
    except (KeyError, TypeError, ValueError, AttributeError):
        return None


KEEP = ('asciiwm', 'hyprland', 'systemd', 'dbus-', 'quickshell', 'qs', 'xwayland', 'pipewire', 'wireplumber',
        'wine', '(sd-pam)', 'sddm', 'gdm', 'gnome-shell', 'kwin', 'sway')


def kept(comm, argv):
    """Never offer to end the desktop, its sound, or a Windows program such as a trading terminal."""
    low = comm.lower()
    return low.startswith(KEEP) or any(a.lower().endswith('.exe') for a in argv[:2]) or '.ex' in low


def processes(proc=Path('/proc'), uid=None):
    """{(pid, start): (name, cpu ticks, resident bytes, kept)} for this user."""
    uid, page, found = os.getuid() if uid is None else uid, os.sysconf('SC_PAGE_SIZE'), {}
    for d in proc.glob('[0-9]*'):
        try:
            if d.stat().st_uid != uid:
                continue
            comm, _, rest = (d/'stat').read_text(errors='replace').partition('(')[2].rpartition(')')
            f = rest.split()
            argv = (d/'cmdline').read_bytes().decode(errors='replace').split('\0')
        except (OSError, IndexError):
            continue
        if f[0] == 'Z' or not argv[0]:
            continue
        exe = next((a for a in argv[:2] if a.lower().endswith('.exe')), '')
        name = re.split(r'[\\/]', exe)[-1] if exe else comm
        if re.match(r'(python|bash|sh|node|perl)[\d.]*$', comm):
            script = next((a for a in argv[1:] if a and not a.startswith('-')), '') if '-c' not in argv[1:3] else ''
            name = f'{Path(script).name[:24]} · {comm}' if script and len(script) < 300 else comm
        found[int(d.name), int(f[19])] = (name, int(f[11]) + int(f[12]), int(f[21])*page, kept(comm, argv))
    return found


def busiest(before, now, seconds, by='cpu'):
    """Rows of (key, name, percent of one core, bytes, kept), busiest first."""
    tick = os.sysconf('SC_CLK_TCK')
    rows = []
    for key, (name, ticks, size, safe) in now.items():
        spent = ticks - before[key][1] if key in before else 0
        rows.append((key, name, max(0, spent)*100/tick/seconds if seconds > 0 else 0, size, safe))
    return sorted(rows, key=lambda r: (-r[2], -r[3]) if by == 'cpu' else (-r[3],))


def end_process(key):
    """Ask one process to quit. The pidfd plus start time rules out a reused pid."""
    import signal
    pid, start = key
    try:
        fd = os.pidfd_open(pid)
    except OSError:
        return False
    try:
        row = next((v for k, v in processes().items() if k == (pid, start)), None)
        if row is None or row[3] or pid == os.getpid():
            return False
        signal.pidfd_send_signal(fd, signal.SIGTERM)
        return True
    except OSError:
        return False
    finally:
        os.close(fd)


RESTART = re.compile(r'(linux(-(cachyos|lts|zen|hardened|rt)\S*)?|linux-firmware\S*|\S*nvidia\S*|(lib32-)?mesa|(lib32-)?glibc|'
                     r'systemd\S*|wine\S*|hyprland|wayland|xorg-xwayland|pipewire\S*|\S+-dkms)$')


def parse_updates(text, source):
    rows = []
    for line in text.splitlines():
        m = re.match(r'(\S+) (\S+) -> (\S+)', re.sub(r'\x1b\[[\d;]*m', '', line).strip())
        if m:
            rows.append([m[1], m[2], m[3], source])
    return rows


def updates():
    """Pending packages, or None if this is not an Arch system or the check failed."""
    def ask(*args):
        try:
            return sp.run(args, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL, text=True,
                          errors='replace', timeout=120, env=dict(os.environ, LC_ALL='C.UTF-8'))
        except (OSError, sp.TimeoutExpired):
            return None
    repo = ask('checkupdates')
    if repo is None or repo.returncode not in (0, 2):
        return None
    rows = parse_updates(repo.stdout, 'repo')
    aur = next((r for r in (ask('yay', '-Qua'), ask('paru', '-Qua')) if r), None)
    if aur:
        rows += parse_updates(aur.stdout, 'AUR')
    return sorted(rows, key=lambda r: (not RESTART.match(r[0]), r[0]))


def palette(png, count=5):
    """The main colours of an image, most common first, without near duplicates."""
    import cairo
    import io
    src = cairo.ImageSurface.create_from_png(io.BytesIO(png))
    img = cairo.ImageSurface(cairo.FORMAT_RGB24, src.get_width(), src.get_height())
    ctx = cairo.Context(img)
    ctx.set_source_surface(src)
    ctx.paint()
    img.flush()
    data, stride, w, h = bytes(img.get_data()), img.get_stride(), img.get_width(), img.get_height()
    step = max(1, int((w*h/40000)**.5))
    bins = {}
    for y in range(0, h, step):
        for x in range(0, w, step):
            b, g, r = data[y*stride+x*4:y*stride+x*4+3]
            total = bins.setdefault((r >> 4, g >> 4, b >> 4), [0, 0, 0, 0])
            for i, v in enumerate((1, r, g, b)):
                total[i] += v
    chosen = []
    for n, r, g, b in sorted(bins.values(), reverse=True):
        rgb = tuple(round(v/n) for v in (r, g, b))
        if all(sum((p-q)**2 for p, q in zip(rgb, c)) > 900 for c in chosen):
            chosen.append(rgb)
        if len(chosen) == count:
            break
    return ['#%02X%02X%02X' % c for c in chosen]


FORMATS = {'HEX': lambda r, g, b: f'#{r:02X}{g:02X}{b:02X}', 'RGB': lambda r, g, b: f'rgb({r}, {g}, {b})',
           'MQL5': lambda r, g, b: f"C'{r},{g},{b}'"}


def colour_text(value, style):
    return FORMATS[style](*(int(value[i:i+2], 16) for i in (1, 3, 5)))


def watch_file():
    return Path(os.environ.get('XDG_CONFIG_HOME') or Path.home()/'.config')/'awm'/'watch.json'


WATCH_SAMPLE = [{'name': 'Disks', 'command': ['df', '-h', '-x', 'tmpfs', '-x', 'devtmpfs', '-x', 'efivarfs'], 'every': 60},
                {'name': 'Memory', 'command': ['free', '-h'], 'every': 10}]


def watches(text):
    """[(name, argv, seconds)] from watch.json. Commands are argument lists, never a shell line."""
    found = []
    for item in json.loads(text):
        name, argv, every = item['name'], item['command'], item.get('every', 30)
        if (not isinstance(name, str) or not name.strip() or not isinstance(argv, list) or not argv
                or not all(isinstance(a, str) for a in argv) or type(every) not in (int, float)):
            raise ValueError('each entry needs a name and a command list')
        found.append((name.strip()[:18], [os.path.expanduser(argv[0]), *argv[1:]], max(5, every)))
    return found


def run_watch(argv):
    try:
        p = sp.run(argv, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.STDOUT, text=True, errors='replace',
                   timeout=25, cwd=Path.home(), env=dict(os.environ, NO_COLOR='1', TERM='dumb'))
    except sp.TimeoutExpired:
        return False, 'No answer after 25 seconds'
    except OSError as exc:
        return False, f'{argv[0]}: {exc.strerror}'
    return p.returncode == 0, re.sub(r'\x1b\[[\d;?]*[A-Za-z]', '', p.stdout).strip()[:20000] or '(no output)'
