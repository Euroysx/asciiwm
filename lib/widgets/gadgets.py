"""On-demand desktop data for Drift cards. No persistent history or control daemon."""
import ipaddress
import json
import os
from pathlib import Path
import re
import subprocess as sp

if __package__:
    from .desktop_data import cmd
else:
    from desktop_data import cmd


def clipboard_entries():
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


def recognize(data):
    # Upscale small UI labels locally so glyphs survive Tesseract segmentation.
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
    # Distinguish no reply from a missing client/permission/route.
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
        # No remote contexts and no privilege escalation.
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
