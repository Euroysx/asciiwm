"""On-demand Linux desktop integrations. No shell, no stored window titles or metadata."""
import os
from pathlib import Path
import re
import subprocess as sp


def cmd(*args, bus=None):
    env = dict(os.environ, LC_ALL='C.UTF-8')
    if bus:
        env['DBUS_SESSION_BUS_ADDRESS'] = bus
    try:
        p = sp.run(args, env=env, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL,
                   timeout=1.5, text=True, errors='replace')
        if not p.returncode:
            return p.stdout.rstrip('\n')
    except (OSError, sp.TimeoutExpired):
        pass
    return None


SINK = '@DEFAULT_AUDIO_SINK@'
MIC = '@DEFAULT_AUDIO_SOURCE@'


def audio(target):
    text = cmd('wpctl', 'get-volume', target) or ''
    m = re.search(r'Volume: ([0-9.]+)', text)
    return (round(float(m[1])*100), 'MUTED' in text) if m else None


def backlight():
    raw = cmd('brightnessctl', '-c', 'backlight', '-m') or ''
    try:
        return int(raw.splitlines()[0].split(',')[3].rstrip('%'))
    except (IndexError, ValueError):
        return None


def controls():
    return audio(SINK), audio(MIC), backlight()


def change(key, mute=None):
    if key in ('speaker', 'mic') and isinstance(mute, bool):
        return cmd('wpctl', 'set-mute', MIC if key == 'mic' else SINK, str(int(mute))) is not None
    if key in ('louder', 'quieter'):
        return cmd('wpctl', 'set-volume', '-l', '1.0', SINK,
                   '5%+' if key == 'louder' else '5%-') is not None
    if key in ('brighter', 'dimmer'):
        old = backlight()
        if old is not None:
            target = max(5, min(100, old + (5 if key == 'brighter' else -5)))
            return cmd('brightnessctl', '-c', 'backlight', 'set', f'{target}%') is not None
    return False


def level(key, percent):
    """Set the volume or the backlight to a percentage; never a black screen."""
    percent = round(max(5 if key == 'brightness' else 0, min(100, percent)))
    if key == 'volume':
        return cmd('wpctl', 'set-volume', '-l', '1.0', SINK, f'{percent/100:.2f}') is not None
    if key == 'brightness':
        return cmd('brightnessctl', '-c', 'backlight', 'set', f'{percent}%') is not None
    return False


def power_profiles():
    """(active, [names]) from power-profiles-daemon, or None."""
    text = cmd('powerprofilesctl', 'list') or ''
    found = re.findall(r'(?m)^([* ]) ([a-z-]+):$', text)
    active = next((name for mark, name in found if mark == '*'), None)
    order = ('power-saver', 'balanced', 'performance')
    return (active, [n for n in order if n in {f[1] for f in found}]) if active else None


def set_power(name):
    return name in ('power-saver', 'balanced', 'performance') and cmd('powerprofilesctl', 'set', name) is not None


def players():
    # The desktop and the nested compositor may use separate activation buses.
    rt = Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))
    buses = []
    for path in [rt/'bus', *rt.glob('*-drift-*.bus')]:
        try:
            if path.is_socket() and path.stat().st_uid == os.getuid():
                buses.append('unix:path=' + str(path))
        except OSError:
            pass
    current = os.environ.get('DBUS_SESSION_BUS_ADDRESS')
    if current and current not in buses:
        buses.append(current)
    found = []
    for bus in buses:
        for name in (cmd('playerctl', '-l', bus=bus) or '').splitlines():
            if re.fullmatch(r'[\w.\-]+', name):
                found.append((name, bus))
    return sorted(found, key=lambda p: not p[0].lower().startswith('spotify'))


def playback(player, action):
    if player is None or action not in ('previous', 'play-pause', 'next'):
        return False
    return cmd('playerctl', '-p', player[0], action, bus=player[1]) is not None


def track(choice):
    options = players()
    if not options:
        return [], None, None
    p = choice if choice in options else options[0]
    fmt = '{{status}}\t{{position}}\t{{mpris:length}}\t{{artist}}\t{{title}}'
    data = cmd('playerctl', '-p', p[0], 'metadata', '--format', fmt, bus=p[1])
    fields = (data or '').split('\t', 4)
    return options, p, fields if len(fields) == 5 else None


def duration(raw):
    return int(raw)//1000000 if raw.isascii() and raw.isdigit() and len(raw) < 18 else 0


def read(path):
    try:
        return path.read_text().strip()
    except OSError:
        return ''


def number(path):
    try:
        return int(read(path))
    except ValueError:
        return None


def sensors():
    result = {}
    for p in Path('/sys/class/hwmon').glob('hwmon*'):
        name = read(p/'name')
        key = {'coretemp':'CPU', 'k10temp':'CPU', 'zenpower':'CPU', 'nvme':'SSD'}.get(name)
        t = number(p/'temp1_input') if key else None
        if t is not None:
            result[key] = max(t / 1000, result.get(key, -273))
    for p in Path('/sys/class/power_supply').glob('BAT*'):
        pct = number(p/'capacity')
        if pct is not None:
            result['battery'] = (pct, read(p/'status'))
            for unit in ('energy', 'charge'):
                full, design = number(p/(unit+'_full')), number(p/(unit+'_full_design'))
                if full and design:
                    result['health'] = round(full*100/design)
                    break
            break
    return result


def cpu_times(text=None):
    """(idle, total) jiffies; the caller compares two readings."""
    try:
        n = [int(v) for v in (read(Path('/proc/stat')) if text is None else text).splitlines()[0].split()[1:9]]
        return n[3] + n[4], sum(n)
    except (IndexError, ValueError):
        return None


def memory(text=None):
    """Used share of RAM, counting reclaimable cache as free."""
    got = dict(re.findall(r'^(MemTotal|MemAvailable):\s+(\d+)', read(Path('/proc/meminfo')) if text is None else text, re.M))
    return 1 - int(got['MemAvailable'])/int(got['MemTotal']) if len(got) == 2 else None


def battery(root=Path('/sys/class/power_supply')):
    for p in sorted(root.glob('BAT*')):
        pct = number(p/'capacity')
        if pct is not None:
            return pct, read(p/'status') in ('Charging', 'Full', 'Not charging')
    return None


def gpu():
    cards = [p for p in Path('/sys/bus/pci/devices').glob('*')
             if read(p/'vendor') == '0x10de' and read(p/'class').startswith('0x03')]
    if cards and all(read(p/'power/runtime_status') == 'suspended' for p in cards):
        return 'Sleeping', None
    fields = 'name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw'
    raw = cmd('nvidia-smi', '--query-gpu='+fields, '--format=csv,noheader,nounits')
    if raw:
        try:
            name, busy, used, total, temp, watts = raw.splitlines()[0].split(', ')
            short = name.replace('NVIDIA GeForce ', '').replace(' Laptop GPU', '')
            return short, (float(busy), float(used), float(total), float(temp), watts)
        except (ValueError, IndexError):
            pass
    return 'NVIDIA unavailable', None


def matches(windows, query):
    q = query.casefold().strip()
    return [w for w in sorted(windows, key=lambda w: w['id'])
            if w.get('app_id') != 'drift-radar' and not w.get('is_widget') and
            q in f"{w.get('app_id','')} {w.get('title','')} #{w['id']}".casefold()]