"""On-demand Linux desktop integrations. No shell, no stored window titles or metadata."""
import os
from pathlib import Path
import re
import shutil
import subprocess as sp
import time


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
        now, percent = raw.splitlines()[0].split(',')[2:4]
        return 0 if now == '1' else int(percent.rstrip('%'))
    except (IndexError, ValueError):
        return None


def screen_level(hardware=None):
    """0 to 100 is the backlight; below that the picture itself gets darker, down to -75 (gamma 25%)."""
    import awmlib as dl
    hardware = backlight() if hardware is None else hardware
    if hardware is None:
        return None
    gain = dl.night_gain()
    return gain - 100 if gain < 100 else hardware


def screen_percent(level):
    return level + 100 if level < 0 else level


def screen_text(level):
    return ('γ ' if level < 0 else '') + f'{screen_percent(level):.0f}%'


def adjust_screen(step=0, target=None):
    import awmlib as dl
    import fcntl
    folder = dl.runtime() / 'awm'
    folder.mkdir(parents=True, exist_ok=True)
    with (folder / 'brightness.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        hardware = backlight()
        if hardware is None:
            return False
        gain = dl.night_gain()
        if target is None:
            if gain < 100:
                return dl.start_night(gain + step)
            if hardware == 0 and step < 0:
                return dl.start_night(100 + step)
            target = max(0, hardware + step)
        target = max(-75, min(100, round(target)))
        if target >= 0 and gain < 100 and not dl.start_night(100):
            return False
        panel = max(0, target)
        if panel != hardware and cmd('brightnessctl', '-c', 'backlight', 'set', f'{panel}%' if panel else '1') is None:
            return False
        return target >= 0 or dl.start_night(100 + target)


def controls():
    return audio(SINK), audio(MIC), screen_level()


def change(key, mute=None):
    if key in ('speaker', 'mic') and isinstance(mute, bool):
        return cmd('wpctl', 'set-mute', MIC if key == 'mic' else SINK, str(int(mute))) is not None
    if key in ('louder', 'quieter', 'mic-louder', 'mic-quieter'):
        target = MIC if key.startswith('mic-') else SINK
        step = '5%+' if key.endswith('louder') else '5%-'
        return cmd('wpctl', 'set-volume', '-l', '1.0', target, step) is not None
    if key in ('brighter', 'dimmer'):
        return adjust_screen(step=5 if key == 'brighter' else -5)
    return False


def level(key, percent):
    """Set the volume or the screen; the backlight keeps its lowest step, so it is never switched off."""
    if key == 'brightness':
        return adjust_screen(target=percent)
    percent = round(max(0, min(100, percent)))
    if key == 'volume':
        return cmd('wpctl', 'set-volume', '-l', '1.0', SINK, f'{percent/100:.2f}') is not None
    return False


def keyboard_lights(root=Path('/sys/class/leds')):
    return [(p.name, top) for p in sorted(root.glob('*kbd_backlight*')) if (top := number(p/'max_brightness'))]


def keyboard_light(root=Path('/sys/class/leds')):
    found = [(number(root/name/'brightness'), top) for name, top in keyboard_lights(root)]
    found = [(now, top) for now, top in found if now is not None]
    return (max(round(100*now/top) for now, top in found), min(top for _, top in found)) if found else None


def set_keyboard_light(percent, root=Path('/sys/class/leds')):
    percent = max(0, min(100, percent))
    done = [cmd('brightnessctl', '-c', 'leds', '-d', name, 'set', str(round(top*percent/100))) is not None
            for name, top in keyboard_lights(root)]
    return bool(done) and all(done)


CPU_PACKAGE = Path('/sys/class/powercap/intel-rapl:0')
CPU_FIRMWARE = Path('/sys/class/powercap/intel-rapl-mmio:0')
CPU_LIMIT = 'constraint_0_power_limit_uw'


def _sustained(zone):
    if ((zone / 'name').read_text().strip() != 'package-0' or
            (zone / 'enabled').read_text().strip() != '1' or
            (zone / 'constraint_0_name').read_text().strip() != 'long_term'):
        raise ValueError
    return int((zone / CPU_LIMIT).read_text())


def _cap_record():
    return Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}')) / 'awm-cpu-limit'


def cpu_power():
    try:
        actual = _sustained(CPU_PACKAGE)
        firmware = _sustained(CPU_FIRMWARE)
    except (OSError, ValueError):
        return None
    if not 5_000_000 <= actual <= firmware <= 500_000_000:
        return None
    ceiling = actual
    try:
        before, applied, previous = map(int, _cap_record().read_text().split())
        if applied == actual and actual <= before <= previous:
            ceiling = min(before, firmware)
    except (OSError, ValueError):
        pass
    if ceiling < 6_000_000:
        return None
    return actual, ceiling, firmware


def cpu_floor(ceiling):
    return max(20, (500_000_000 + ceiling - 1) // ceiling)


def cpu_target(ceiling, percent):
    if percent == 100:
        return ceiling
    return min(ceiling, max(5_000_000, round(ceiling * percent / 12_500_000) * 125_000))


def _write_cap(target):
    path = CPU_PACKAGE / CPU_LIMIT
    try:
        if os.access(path, os.W_OK):
            path.write_text(f'{target}\n')
            return True
        if path != Path('/sys/class/powercap/intel-rapl:0/constraint_0_power_limit_uw'):
            return False
        if Path('/usr/bin/sudo').is_file():
            proc = sp.run(['/usr/bin/sudo', '-n', '/usr/bin/tee', str(path)], input=f'{target}\n',
                          text=True, stdout=sp.DEVNULL, stderr=sp.DEVNULL, timeout=4)
            return proc.returncode == 0
    except (OSError, sp.SubprocessError):
        pass
    return False


def set_cpu_power(percent, expected):
    if not expected or type(percent) is not int or not cpu_floor(expected[1]) <= percent <= 100:
        return False
    if cpu_power() != expected:
        return False
    actual, ceiling, firmware = expected
    target = cpu_target(ceiling, percent)
    if target == actual:
        return True
    record = _cap_record()
    try:
        import tempfile
        with tempfile.NamedTemporaryFile('w', dir=record.parent, delete=False) as pending:
            pending.write(f'{ceiling} {target} {firmware}\n')
        try:
            if cpu_power() != expected or not _write_cap(target):
                return False
            applied = _sustained(CPU_PACKAGE)
            if applied != actual and abs(applied - target) <= 125_000:
                if applied != target:
                    Path(pending.name).write_text(f'{ceiling} {applied} {firmware}\n')
                if applied == ceiling:
                    record.unlink(missing_ok=True)
                else:
                    os.replace(pending.name, record)
                return True
        finally:
            Path(pending.name).unlink(missing_ok=True)
    except (OSError, ValueError):
        pass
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
    rt = Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))
    buses = []
    for path in [rt/'bus', *rt.glob('asciiwm-canvas-*.bus')]:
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
    for p in batteries():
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


def batteries(root=Path('/sys/class/power_supply')):
    """The computer's own batteries, whatever the kernel calls them, not those of a mouse or headset."""
    return [p for p in sorted(root.glob('*')) if read(p/'scope') != 'Device' and
            (read(p/'type') == 'Battery' or p.name.startswith('BAT'))]


def battery(root=Path('/sys/class/power_supply')):
    for p in batteries(root):
        pct = number(p/'capacity')
        if pct is not None:
            return pct, read(p/'status') in ('Charging', 'Full', 'Not charging')
    return None


MAKERS = {'0x10de': 'NVIDIA', '0x1002': 'AMD', '0x8086': 'Intel', '0x1af4': 'Virtual', '0x15ad': 'VMware', '0x1a03': 'ASPEED'}
CHIPS = {'v3d': 'VideoCore', 'msm': 'Adreno', 'adreno': 'Adreno', 'panfrost': 'Mali', 'panthor': 'Mali', 'lima': 'Mali',
         'etnaviv': 'Vivante', 'asahi': 'Apple GPU', 'powervr': 'PowerVR', 'tegra-gr3d': 'Tegra'}
NOT_CARDS = {'', 'vgem', 'vkms', 'evdi', 'vfio-pci', 'pci-stub', 'virtio-pci', 'faux_driver'}


def graphics_devices(drm, pci):
    found = {p.resolve() for p in drm.glob('renderD[0-9]*/device')}
    found.update(p.resolve() for p in pci.glob('*') if read(p/'class').startswith('0x03'))
    for dev in sorted(found):
        driver = (dev/'driver').resolve().name if (dev/'driver').exists() else ''
        if driver not in NOT_CARDS and 'vfio' not in driver:
            yield dev, driver


def card_name(dev, ids=('/usr/share/hwdata/pci.ids', '/usr/share/misc/pci.ids')):
    """What people call this graphics card, from the list of PCI names every distribution has."""
    vendor, device, driver = read(dev/'vendor'), read(dev/'device'), (dev/'driver').resolve().name
    maker = MAKERS.get(vendor)
    if not vendor:
        return next((name for key, name in CHIPS.items() if driver.startswith(key)), driver)
    for path in ids:
        try:
            with open(path, encoding='utf-8', errors='replace') as lines:
                mine = False
                for line in lines:
                    if line[0] not in '\t#\n':
                        if mine:
                            break
                        mine = line.startswith(vendor[2:] + ' ')
                    elif mine and line.startswith('\t' + device[2:] + ' '):
                        full = line.split(None, 1)[1].strip()
                        name = re.sub(r'.*\[(.+)\].*', r'\1', full)
                        name = re.sub(r'^GeForce | (Max-Q|Mobile|Laptop GPU|Series)\b.*$|(?<=\dM) Graphics$', '', name).strip()
                        if len(name) > 28:
                            name = name[:27].rpartition('/')[0].strip() + '/…' if '/' in name[:27] else name[:27] + '…'
                        return name if '[' in full else f'{maker or ""} {name}'.strip()
        except OSError:
            continue
    return f'{maker} graphics' if maker else driver


def ask_nvidia(slots):
    """{slot: reading} from NVIDIA's own tool. What an old card cannot tell is None."""
    def value(text):
        try:
            return float(text)
        except ValueError:
            return None
    raw = cmd('nvidia-smi', '-i', ','.join(slots), '--format=csv,noheader,nounits', '--query-gpu='
              'pci.bus_id,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw', timeout=4)
    got = {}
    for line in (raw or '').splitlines():
        cells = line.split(', ')
        if len(cells) == 6:
            busy, used, total, heat, watts = map(value, cells[1:])
            got[cells[0].lower()[-12:]] = {'busy': busy if busy is None else busy/100, 'heat': heat, 'watts': watts,
                                           'vram': (used, total) if used is not None and total else None}
    return got


def engine_use(text):
    """(client, {engine: (busy, out of or None for nanoseconds, how many)}) from one DRM fdinfo file."""
    got = dict(re.findall(r'^(drm-[^:\s]+):\s*(\S+)', text, re.M))
    engines = {}
    for key, raw in got.items():
        kind, _, name = key[4:].partition('-')
        if kind == 'cycles' and f'drm-total-cycles-{name}' in got:
            whole = got[f'drm-total-cycles-{name}']
        elif kind == 'engine' and not name.startswith('capacity-'):
            whole = None
        else:
            continue
        many = got.get(f'drm-engine-capacity-{name}', '1')
        if raw.isdigit() and many.isdigit() and (whole is None or whole.isdigit()):
            engines[name] = int(raw), whole and int(whole), max(1, int(many))
    return got.get('drm-client-id'), engines


class Graphics:
    """Every graphics card in the computer, whoever made it, without keeping a laptop's card awake.

    NVIDIA's driver only answers its own tool, and answering wakes the card: one that sleeps is left
    alone and an idle one is asked rarely. AMD has a file for the whole card. For all others the kernel
    counts, for each program, the time it kept the card busy; Intel can also tell how long it rested."""
    REST = 20
    RESCAN = 60

    def __init__(self, drm='/sys/class/drm', pci='/sys/bus/pci/devices', proc='/proc', ask=ask_nvidia):
        self.drm, self.pci, self.proc, self.ask = Path(drm), Path(pci), Path(proc), ask
        self.cards, self.scanned, self.names, self.models = {}, None, {}, {}
        self.nvidia, self.due = {}, {}
        self.clients, self.counted, self.rested, self.at = {}, set(), {}, None

    def scan(self):
        self.cards = {}
        for dev, driver in graphics_devices(self.drm, self.pci):
            self.cards[dev] = driver, {p.name for p in dev.glob('drm/*')}
            model = driver, read(dev/'vendor'), read(dev/'device')
            if self.models.get(dev) != model:
                self.models[dev], self.names[dev] = model, card_name(dev)

    def programs(self, cards):
        """{card: how busy its busiest engine is, 0-1} by adding up the programs we may look at."""
        owner = {node: dev for dev in cards for node in self.cards[dev][1]}
        now, fresh, spent, seen = time.monotonic_ns(), {}, {}, set()
        root = str(self.proc)
        for folder in (f'{root}/{pid}' for pid in os.listdir(root) if pid.isdigit()):
            try:
                files = os.listdir(folder + '/fd')
            except OSError:
                continue
            for fd in files:
                try:
                    path = os.readlink(f'{folder}/fd/{fd}')
                except OSError:
                    continue
                dev = owner.get(path[9:]) if path.startswith('/dev/dri/') else None
                if not dev:
                    continue
                client, engines = engine_use(read(Path(folder, 'fdinfo', fd)))
                if not client or not engines or (dev, client) in fresh:
                    continue
                seen.add(dev)
                was = self.clients.get((dev, client), {})
                fresh[dev, client] = {}
                for name, (busy, whole, many) in engines.items():
                    before = was.get(name)
                    if not was and whole is None and dev in self.counted:
                        before = 0, None
                    if before:
                        busy = max(busy, before[0])
                        run, out_of = spent.get((dev, name), (0, 0))
                        span = (whole - before[1] if whole is not None and before[1] is not None else now - self.at) * many
                        spent[dev, name] = run + busy - before[0], max(out_of, span)
                    fresh[dev, client][name] = busy, whole
        first, self.clients, self.counted, self.at = self.at is None, fresh, seen, now
        if first:
            return {}
        use = dict.fromkeys(seen, 0.0)
        for (dev, _), (run, out_of) in spent.items():
            if out_of > 0:
                use[dev] = max(use[dev], min(1.0, run/out_of))
        return use

    def resting(self, dev, now):
        """How busy an Intel card is by the time it did not rest, for kernels that do not count programs."""
        files = [*dev.glob('drm/card*/gt/gt*/rc6_residency_ms'), *dev.glob('tile*/gt*/gtidle/idle_residency_ms')]
        idle = [v for v in map(number, files or dev.glob('drm/card*/power/rc6_residency_ms')) if v is not None]
        was, self.rested[dev] = self.rested.get(dev), (now, idle)
        if not idle or not was or len(was[1]) != len(idle) or now <= was[0]:
            return None
        return max(0.0, min(1.0, 1 - min(b - a for a, b in zip(was[1], idle)) / (now - was[0]) / 1000))

    def look(self, now, patient=True):
        """One dict for each card: name, asleep, busy 0-1, vram (used, all) in MB, heat in degrees, watts.
        What a card does not tell is None. busy is also None the first time for cards that only count."""
        if self.scanned is None or now - self.scanned >= self.RESCAN:
            self.scan()
            self.scanned = now
        cards = []
        for dev, (driver, _) in self.cards.items():
            cards.append((dev, driver, dict(name=self.names[dev], asleep=read(dev/'power/runtime_status') == 'suspended',
                                            busy=None, vram=None, heat=None, watts=None)))
        awake = [(dev, driver, card) for dev, driver, card in cards if not card['asleep']]
        for dev, _, card in cards:
            if card['asleep']:
                self.due.pop(dev, None)
                self.nvidia.pop(dev, None)
                self.rested.pop(dev, None)
        ask = [dev for dev, driver, _ in awake if driver == 'nvidia' and (not patient or now >= self.due.get(dev, 0))]
        if ask:
            got = self.ask([dev.name for dev in ask])
            for dev in ask:
                self.nvidia[dev] = got.get(dev.name, {})
                self.due[dev] = now + (0 if (self.nvidia[dev].get('busy') or 0) > .05 else self.REST)
        count = []
        for dev, driver, card in awake:
            if driver == 'nvidia':
                card.update(self.nvidia.get(dev, {}))
                continue
            busy = number(dev/'gpu_busy_percent')
            card['busy'] = None if busy is None else min(1.0, busy/100)
            if busy is None and read(dev/'profiling') != '0':
                count.append((dev, card))
            used, total = (number(dev/f'mem_info_vram_{n}') for n in ('used', 'total'))
            card['vram'] = (used/2**20, total/2**20) if used is not None and total else None
            heat = next((v for v in map(number, sorted(dev.glob('hwmon/hwmon*/temp*_input'))) if v is not None), None)
            watts = next((v for n in ('average', 'input') for v in map(number, dev.glob(f'hwmon/hwmon*/power1_{n}'))
                          if v is not None), None)
            card['heat'], card['watts'] = heat and heat/1000, watts and watts/1e6
        use = self.programs([dev for dev, _ in count]) if count else {}
        for dev, card in count:
            rest = self.resting(dev, now)
            card['busy'] = use.get(dev, rest)
        return [card for _, _, card in cards]


def gpu_text(card):
    """One line about a card."""
    if card['asleep']:
        return f"{card['name']} · asleep to save power"
    busy, vram, heat, watts = (card[k] for k in ('busy', 'vram', 'heat', 'watts'))
    return ' · '.join(filter(None, (
        card['name'], 'load unknown' if busy is None else f'{busy*100:.0f}%',
        vram and f'video memory {vram[0]/1024:.1f} of {vram[1]/1024:.0f} GB', heat and f'{heat:.0f}°C',
        watts and f'{watts:.0f} W')))


def matches(windows, query):
    q = query.casefold().strip()
    return [w for w in sorted(windows, key=lambda w: w['id'])
            if w.get('app_id') != 'awm-radar' and not w.get('is_widget') and
            q in f"{w.get('app_id','')} {w.get('title','')} #{w['id']}".casefold()]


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
    if ssid not in before and ssid in known_networks():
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
    import bt_charge
    if not any(Path('/sys/class/bluetooth').glob('hci*')):
        return None
    info = cmd('bluetoothctl', 'show') or ''
    if 'Powered:' not in info:
        return None
    live = {d['mac']: d for d in bt_devices('Connected')}
    found = []
    paired = {d['mac']: d for d in bt_devices('Paired')}
    for d in (paired | live).values():
        d.update(connected=d['mac'] in live, battery=None)
        if d['connected']:
            m = re.search(r'Battery Percentage: \S+ \((\d+)\)', cmd('bluetoothctl', 'info', d['mac']) or '')
            d['battery'] = int(m[1]) if m and len(m[1]) <= 3 and int(m[1]) <= 100 else None
        found.append(d)
    bt_charge.apply(found)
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


AWAKE = ('systemd-inhibit' if shutil.which('systemd-inhibit') else 'elogind-inhibit', '--what=idle:sleep', '--who=AsciiWm', '--why=Keep awake')
AWAKE_LID = (AWAKE[0], '--no-ask-password', '--what=idle:sleep:handle-lid-switch', '--who=AsciiWm', '--why=Keep awake')


def awake_file():
    return Path(os.environ.get('XDG_RUNTIME_DIR', '/nonexistent'))/'awm'/'awake.pid'


def awake_wish():
    """There while Keep awake is switched on, so it comes back after a restart or a new login."""
    import awmlib
    return awmlib.awm_state()/'awake'


def awake_pid():
    """The running inhibitor, checked against its command so a reused pid is never trusted."""
    pid = number(awake_file())
    try:
        argv = (Path('/proc')/str(pid)/'cmdline').read_bytes().decode(errors='replace').split('\0')
    except OSError:
        return None
    return pid if pid and '--who=AsciiWm' in argv else None


def has_lid(devices=Path('/proc/bus/input/devices')):
    """Bit 0 of a device's switches is the lid (SW_LID)."""
    return any(int(word, 16) & 1 for word in re.findall(r'^B: SW=.*?([0-9a-f]+)$', read(devices) or '', re.M))


def awake_lid():
    """Should Keep awake cover a closed lid too? Off unless switched on."""
    import awmlib
    return awmlib.prefs().get('awake_lid') is True


def awake_hold(owner=None):
    """Start a hold and remember it. Returns its pid, or None when it was refused."""
    wait = ('tail', f'--pid={owner}', '-f', '/dev/null') if owner else ('sleep', 'infinity')
    for hold in ((AWAKE_LID, AWAKE) if awake_lid() else (AWAKE,)):
        try:
            p = sp.Popen([*hold, *wait], stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL, start_new_session=True)
        except OSError:
            return None
        try:
            p.wait(.4)
        except sp.TimeoutExpired:
            awake_file().parent.mkdir(parents=True, exist_ok=True)
            awake_file().write_text(str(p.pid))
            return p.pid
    return None


def awake_drop(pid):
    import signal
    try:
        os.kill(pid, signal.SIGTERM)
        os.waitpid(pid, 0)
    except (OSError, ChildProcessError):
        pass


def keep_awake(on, owner=None):
    """Hold off the idle lock, screen-off and suspend until switched off.

    The hold itself ends with `owner` (AsciiWm's pid); the next bar takes it again, see awake_again."""
    pid = awake_pid()
    if on and not pid:
        if not awake_hold(owner):
            return False
        awake_wish().touch()
    elif not on:
        awake_wish().unlink(missing_ok=True)
        if pid:
            awake_drop(pid)
        awake_file().unlink(missing_ok=True)
    return True


def set_awake_lid(on, owner=None):
    """Cover a closed lid or not. A running hold is swapped, the new one first, so there is no gap."""
    import awmlib
    awmlib.set_pref('awake_lid', bool(on))
    old = awake_pid()
    if not old:
        return True
    new = awake_hold(owner)
    if new:
        awake_drop(old)
    if on and not (new and b'handle-lid-switch' in (Path('/proc')/str(new)/'cmdline').read_bytes()):
        awmlib.set_pref('awake_lid', False)
        return False
    return bool(new)


def awake_again(owner=None):
    """Take the hold again when it was left switched on but nothing holds it any more."""
    return awake_wish().exists() and not awake_pid() and keep_awake(True, owner)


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
    """Lock, log out, sleep, restart or shut down the whole PC."""
    awm = str(Path(__file__).resolve().parent.parent/'awm')
    power = 'systemctl' if shutil.which('systemctl') else 'loginctl'
    return cmd(*{'lock': (awm, 'lock'), 'logout': (awm, 'logout'), 'sleep': (power, 'suspend'),
                 'restart': (power, 'reboot'), 'off': (power, 'poweroff')}[how], timeout=10) is not None


if __name__ == '__main__':
    import sys
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
    if len(sys.argv) != 2 or sys.argv[1] not in ('dimmer', 'brighter'):
        raise SystemExit(2)
    raise SystemExit(0 if change(sys.argv[1]) else 1)
