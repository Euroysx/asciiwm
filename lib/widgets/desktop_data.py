"""On-demand Linux desktop integrations. No shell, no stored window titles or metadata."""
import os
from pathlib import Path
import re
import subprocess as sp


def cmd(*args, bus=None, timeout=1.5):
    env = dict(os.environ, LC_ALL='C.UTF-8')
    if bus:
        env['DBUS_SESSION_BUS_ADDRESS'] = bus
    try:
        p = sp.run(args, env=env, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL,
                   timeout=timeout, text=True, errors='replace')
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
    for path in [rt/'bus', *rt.glob('*-awm-*.bus')]:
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


class Gauge:
    """The graphics card for the bar, without keeping a laptop's card awake.

    Asking an NVIDIA card anything wakes it, so a sleeping one is left alone and an idle
    one is asked rarely, which gives it time to fall asleep. AMD tells through a file."""
    REST = 20  # seconds between looks at an idle card

    def __init__(self, root=Path('/sys/bus/pci/devices'), ask=gpu):
        cards = [p for p in sorted(root.glob('*')) if read(p/'class').startswith('0x03')]
        self.nvidia = [p for p in cards if read(p/'vendor') == '0x10de']
        self.amd = next((p for p in cards if (p/'gpu_busy_percent').exists()), None)
        self.ask, self.last, self.next = ask, None, 0

    def look(self, now):
        """(name, busy 0-1, VRAM used and total in MB or None, degrees or None), or None without a gauge.
        busy is None while the card sleeps."""
        if self.nvidia:
            if all(read(p/'power/runtime_status') == 'suspended' for p in self.nvidia):
                self.last, self.next = (self.last[0] if self.last else 'GPU', None, None, None), 0
            elif now >= self.next:
                name, got = self.ask()
                self.last = got and (name, got[0]/100, (got[1], got[2]), got[3])
                self.next = now + (self.REST if not got or got[0] <= 5 else 0)
            if self.last:
                return self.last
        busy = number(self.amd/'gpu_busy_percent') if self.amd else None
        if busy is None:
            return None
        used, total = (number(self.amd/f'mem_info_vram_{n}') for n in ('used', 'total'))
        return 'Radeon', busy/100, (used/2**20, total/2**20) if used is not None and total else None, None


def matches(windows, query):
    q = query.casefold().strip()
    return [w for w in sorted(windows, key=lambda w: w['id'])
            if w.get('app_id') != 'awm-radar' and not w.get('is_widget') and
            q in f"{w.get('app_id','')} {w.get('title','')} #{w['id']}".casefold()]


# ------------------------------------------------------------------ connections
def fields(line):
    """One line of `nmcli -t`: colon separated, with colons in names escaped."""
    return [re.sub(r'\\(.)', r'\1', part) for part in re.split(r'(?<!\\):', line)]


def wired():
    """A cable is plugged in and carries a link."""
    for p in Path('/sys/class/net').glob('*'):
        if (p/'device').exists() and not (p/'wireless').exists() and read(p/'carrier') == '1':
            return True
    return False


def wifi(rescan=False):
    """{'on', 'networks': [{'ssid', 'signal', 'secure', 'enterprise', 'active'}]}, or None without NetworkManager."""
    radio = cmd('nmcli', '-t', '-f', 'WIFI-HW,WIFI', 'general')
    if not radio or fields(radio)[0] == 'missing':
        return None
    on, best = fields(radio)[-1] == 'enabled', {}
    if on:
        text = cmd('nmcli', '-t', '-f', 'IN-USE,SIGNAL,SECURITY,SSID', 'device', 'wifi', 'list', '--rescan',
                   'yes' if rescan else 'no', timeout=15 if rescan else 3) or ''
        for line in text.splitlines():
            got = fields(line)
            if len(got) != 4 or not got[3] or not got[1].isdigit():
                continue
            row = {'ssid': got[3], 'signal': int(got[1]), 'secure': got[2] not in ('', '--'),
                   'enterprise': '802.1X' in got[2], 'active': got[0] == '*'}
            old = best.get(row['ssid'])
            if not old or (row['active'], row['signal']) > (old['active'], old['signal']):
                best[row['ssid']] = row
    return {'on': on, 'networks': sorted(best.values(), key=lambda n: (not n['active'], -n['signal']))}


def wifi_power(on):
    return cmd('nmcli', 'radio', 'wifi', 'on' if on else 'off', timeout=8) is not None


def known_networks():
    text = cmd('nmcli', '-t', '-f', 'TYPE,NAME', 'connection', 'show', timeout=3) or ''
    return {f[1] for f in map(fields, text.splitlines()) if len(f) == 2 and f[0] == '802-11-wireless'}


def wifi_join(ssid, password=None):
    """None when connected, else a short reason. The password goes through a pipe, never the command line."""
    before = known_networks()
    try:
        p = sp.run(['nmcli', *(['--ask'] if password else []), 'device', 'wifi', 'connect', ssid],
                   input=password + '\n' if password else '', stdout=sp.PIPE, stderr=sp.STDOUT, text=True,
                   errors='replace', timeout=50, env=dict(os.environ, LC_ALL='C.UTF-8'))
    except (OSError, sp.TimeoutExpired):
        return 'No answer from the network'
    if not p.returncode:
        return None
    if ssid not in before and ssid in known_networks():  # do not keep a profile with a wrong password
        cmd('nmcli', 'connection', 'delete', 'id', ssid, timeout=5)
    text = p.stdout.lower()
    if 'secrets were required' in text or 'password' in text or 'property is invalid' in text:
        return 'password'
    return 'That network is out of range' if 'no network with ssid' in text else 'Could not connect'


def wifi_leave():
    for line in (cmd('nmcli', '-t', '-f', 'DEVICE,TYPE,STATE', 'device', timeout=3) or '').splitlines():
        got = fields(line)
        if got[1:] == ['wifi', 'connected']:
            return cmd('nmcli', 'device', 'disconnect', got[0], timeout=10) is not None
    return False


def address():
    """The local address and the interface that reaches the internet."""
    m = re.search(r'dev (\S+).*?src (\S+)', cmd('ip', '-4', 'route', 'get', '1.1.1.1') or '')
    return (m[2], m[1]) if m else None


def traffic(root=Path('/sys/class/net')):
    """(received, sent) bytes over real network cards; tunnels would count twice."""
    total = [0, 0]
    for p in root.glob('*'):
        if (p/'device').exists():
            for i, name in enumerate(('rx_bytes', 'tx_bytes')):
                total[i] += number(p/'statistics'/name) or 0
    return tuple(total)


def rate(value):
    """Bytes per second in at most four characters."""
    for unit in 'BKMG':
        if value < 999.5 or unit == 'G':
            return f'{value:.1f}{unit}' if unit in 'MG' and value < 9.95 else f'{value:.0f}{unit}'
        value /= 1024


MAC = re.compile(r'([0-9A-F]{2}:){5}[0-9A-F]{2}')


def bluetooth():
    """{'on', 'devices': [{'mac', 'name', 'connected', 'battery'}]}, or None without an adapter."""
    if not any(Path('/sys/class/bluetooth').glob('hci*')):
        return None
    info = cmd('bluetoothctl', 'show') or ''
    if 'Powered:' not in info:
        return None
    live = {d['mac'] for d in bt_devices('Connected')}
    found = []
    for d in bt_devices('Paired'):
        d.update(connected=d['mac'] in live, battery=None)
        if d['connected']:
            m = re.search(r'Battery Percentage: \S+ \((\d+)\)', cmd('bluetoothctl', 'info', d['mac']) or '')
            d['battery'] = int(m[1]) if m else None
        found.append(d)
    return {'on': 'Powered: yes' in info, 'devices': sorted(found, key=lambda d: (not d['connected'], d['name'].lower()))}


def bt_devices(kind=None):
    rows = (line.split(' ', 2) for line in (cmd('bluetoothctl', 'devices', *([kind] if kind else [])) or '').splitlines())
    return [{'mac': r[1], 'name': r[2]} for r in rows if len(r) == 3 and r[0] == 'Device' and MAC.fullmatch(r[1])]


def bt_power(on):
    if on:
        cmd('rfkill', 'unblock', 'bluetooth')
    return cmd('bluetoothctl', 'power', 'on' if on else 'off', timeout=8) is not None


def bt_connect(mac, on=True):
    return bool(MAC.fullmatch(mac)) and cmd('bluetoothctl', 'connect' if on else 'disconnect', mac, timeout=20) is not None


def bt_scan(seconds=8):
    """New devices nearby that announce a name."""
    cmd('bluetoothctl', '--timeout', str(seconds), 'scan', 'on', timeout=seconds + 5)
    paired = {d['mac'] for d in bt_devices('Paired')}
    return [d for d in bt_devices() if d['mac'] not in paired and not MAC.fullmatch(d['name'].replace('-', ':').upper())]


def bt_pair(mac):
    if not MAC.fullmatch(mac) or cmd('bluetoothctl', '--timeout', '30', 'pair', mac, timeout=35) is None:
        return False
    if mac not in {d['mac'] for d in bt_devices('Paired')}:
        return False
    cmd('bluetoothctl', 'trust', mac, timeout=5)
    bt_connect(mac)
    return True


# ------------------------------------------------------------------ keep awake
AWAKE = ('systemd-inhibit', '--what=idle:sleep', '--who=AsciiWm', '--why=Keep awake')


def awake_file():
    return Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))/'awm'/'awake.pid'


def awake_pid():
    """The running inhibitor, checked against its command so a reused pid is never trusted."""
    pid = number(awake_file())
    try:
        argv = (Path('/proc')/str(pid)/'cmdline').read_bytes().decode(errors='replace').split('\0')
    except OSError:
        return None
    return pid if pid and '--who=AsciiWm' in argv else None


def keep_awake(on, owner=None):
    """Hold off the idle lock, screen-off and suspend until switched off or `owner` (AsciiWm's pid) ends."""
    import signal
    pid = awake_pid()
    if on and not pid:
        try:
            wait = ('tail', f'--pid={owner}', '-f', '/dev/null') if owner else ('sleep', 'infinity')
            p = sp.Popen([*AWAKE, *wait], stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL, start_new_session=True)
        except OSError:
            return False
        try:
            p.wait(.4)
            return False  # refused at once
        except sp.TimeoutExpired:
            awake_file().parent.mkdir(parents=True, exist_ok=True)
            awake_file().write_text(str(p.pid))
    elif not on:
        if pid:
            try:
                os.kill(pid, signal.SIGTERM)
                os.waitpid(pid, 0)
            except (OSError, ChildProcessError):
                pass
        awake_file().unlink(missing_ok=True)
    return True


# ------------------------------------------------------------------ weather (open-meteo.com, no account)
SKY = [((0,), 'Clear', 'clear_day'), ((1, 2), 'Partly cloudy', 'partly_cloudy_day'), ((3,), 'Cloudy', 'cloud'),
       ((45, 48), 'Fog', 'foggy'), (range(51, 58), 'Drizzle', 'rainy'), (range(61, 68), 'Rain', 'rainy'),
       (range(71, 78), 'Snow', 'weather_snowy'), (range(80, 83), 'Showers', 'rainy'),
       ((85, 86), 'Snow showers', 'weather_snowy'), (range(95, 100), 'Thunderstorm', 'thunderstorm')]


def sky(code, day=True):
    text, glyph = next(((t, g) for codes, t, g in SKY if code in codes), ('Unknown', 'cloud'))
    return text, glyph if day else {'clear_day': 'bedtime', 'partly_cloudy_day': 'partly_cloudy_night'}.get(glyph, glyph)


def ask_json(url, **query):
    import json
    args = [a for k, v in query.items() for a in ('--data-urlencode', f'{k}={v}')]
    try:
        return json.loads(cmd('curl', '-sf', '--max-time', '8', '--get', url, *args, timeout=10) or '')
    except ValueError:
        return None


def find_city(name):
    got = ask_json('https://geocoding-api.open-meteo.com/v1/search', name=name, count=1, language='en') or {}
    hit = next(iter(got.get('results') or []), None)
    return hit and {'name': ', '.join(filter(None, [hit['name'], hit.get('admin1') or hit.get('country')])),
                    'at': [hit['latitude'], hit['longitude']]}


def forecast(place):
    """{'now': {...}, 'days': [...]} in Celsius and km/h, or None."""
    got = ask_json('https://api.open-meteo.com/v1/forecast', latitude=place['at'][0], longitude=place['at'][1],
                   timezone='auto', forecast_days=5,
                   current='temperature_2m,apparent_temperature,weather_code,wind_speed_10m,relative_humidity_2m,is_day',
                   daily='weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max')
    try:
        now, daily = got['current'], got['daily']
        return {'now': {'temp': now['temperature_2m'], 'feels': now['apparent_temperature'], 'code': now['weather_code'],
                        'wind': now['wind_speed_10m'], 'humid': now['relative_humidity_2m'], 'day': bool(now['is_day'])},
                'days': [dict(zip(('date', 'code', 'high', 'low', 'rain'), row)) for row in
                         zip(daily['time'], daily['weather_code'], daily['temperature_2m_max'],
                             daily['temperature_2m_min'], daily['precipitation_probability_max'])]}
    except (KeyError, TypeError):
        return None


def degrees(celsius, unit='C'):
    return f'{celsius*9/5+32 if unit == "F" else celsius:.0f}°'


# ------------------------------------------------------------------ trading terminal
def terminal_running(prefix=None, proc=Path('/proc')):
    """Is MetaTrader 5 running, and in this Wine prefix if one is named? Only looks, never touches it."""
    want = Path(prefix).expanduser().resolve() if prefix else None
    for d in proc.glob('[0-9]*'):
        try:
            argv = (d/'cmdline').read_bytes().split(b'\0')
            if not any(re.split(rb'[\\/]', a)[-1].lower() == b'terminal64.exe' for a in argv[:2]):
                continue
            if want is None:
                return True
            env = dict(v.partition(b'=')[::2] for v in (d/'environ').read_bytes().split(b'\0'))
            if Path(os.fsdecode(env.get(b'WINEPREFIX') or bytes(Path.home()/'.wine'))).resolve() == want:
                return True
        except OSError:
            continue
    return False


def recording():
    """Is `awm record` filming? Read only: taking its lock could look like a second start."""
    pid = number(Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))/'awm/record.lock')
    try:
        return bool(pid) and b'record.py' in (Path('/proc')/str(pid)/'cmdline').read_bytes()
    except OSError:
        return False


def leave(how):
    """Lock, sleep, restart or shut down the whole PC."""
    session = os.environ.get('XDG_SESSION_ID')
    return cmd(*{'lock': ('loginctl', 'lock-session', *([session] if session else [])), 'sleep': ('systemctl', 'suspend'),
                 'restart': ('systemctl', 'reboot'), 'off': ('systemctl', 'poweroff')}[how], timeout=10) is not None
