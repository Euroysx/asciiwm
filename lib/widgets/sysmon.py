#!/usr/bin/python3
"""Small system monitor: CPU, memory, network, battery and disk."""
import shutil
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import ASCII, Card, chars, figure, label, row, rounded_rect, cairo_rgba, TEAL, ORANGE, BLUE  # noqa: E402
from desktop_data import batteries  # noqa: E402
from gi.repository import GLib, Gtk  # noqa: E402

HOME = Path.home()


def read_cpu():
    try:
        parts = [float(x) for x in Path('/proc/stat').read_text().splitlines()[0].split()[1:]]
        idle = parts[3] + parts[4]
        return idle, sum(parts)
    except (OSError, ValueError, IndexError):
        return None


def read_mem():
    try:
        info = {}
        for line in Path('/proc/meminfo').read_text().splitlines():
            k, v = line.split(':', 1)
            info[k] = float(v.split()[0])
        return info['MemTotal'], info['MemAvailable']
    except (OSError, ValueError, KeyError):
        return None


def read_net():
    total = 0
    try:
        lines = Path('/proc/net/dev').read_text().splitlines()[2:]
        for line in lines:
            parts = line.split()
            total += int(parts[1]) + int(parts[9])
    except (OSError, ValueError, IndexError):
        return None
    return total


def read_battery():
    try:
        for p in batteries():
            pct = (p / 'capacity').read_text().strip()
            status = (p / 'status').read_text().strip()
            return pct, status
    except OSError:
        pass
    return None


def fmt_rate(bps: float) -> str:
    if bps >= 1e6:
        return f'{bps / 1e6:.1f} MB/s'
    if bps >= 1e3:
        return f'{bps / 1e3:.0f} kB/s'
    return f'{bps:.0f} B/s'


def spark(cr, w, h, values, color, peak=None):
    if ASCII:
        chars.plot(cr, w, h, values, color, peak)
        return
    cr.set_source_rgba(*cairo_rgba(color, 0.10))
    cr.rectangle(0, 0, w, h)
    cr.fill()
    if len(values) < 2:
        return
    peak = peak or max(max(values), 1e-9)
    step = w / max(1, len(values) - 1)
    cr.move_to(0, h - (values[0] / peak) * (h - 2))
    for i, v in enumerate(values[1:], 1):
        cr.line_to(i * step, h - (v / peak) * (h - 2))
    cr.set_source_rgba(*cairo_rgba(color, 1))
    cr.set_line_width(1.5)
    cr.stroke()
    cr.line_to(w, h)
    cr.line_to(0, h)
    cr.close_path()
    cr.set_source_rgba(*cairo_rgba(color, 0.13))
    cr.fill()


def main():
    card = Card('sysmon', 'AWM   /   SYSTEM', 'System monitor', (320, 312))

    cpu_line = row(spacing=8)
    card.body.append(cpu_line)
    cpu_v = figure('—', 50)
    cpu_line.append(cpu_v)
    cpu_tag = label('CPU', 'tiny')
    cpu_tag.set_valign(Gtk.Align.END)
    cpu_tag.set_margin_bottom(9)
    cpu_tag.set_hexpand(True)
    cpu_tag.set_xalign(1)
    cpu_line.append(cpu_tag)

    cpu_area = Gtk.DrawingArea()
    cpu_area.set_content_height(44)
    cpu_area.set_hexpand(True)
    card.body.append(cpu_area)

    mem_head = row(spacing=8)
    card.body.append(mem_head)
    mem_tag = label('MEM', 'tiny')
    mem_tag.set_size_request(34, -1)
    mem_head.append(mem_tag)
    mem_l = label('', 'small')
    mem_l.set_hexpand(True)
    mem_l.set_xalign(0)
    mem_head.append(mem_l)
    mem_pct = label('', 'small')
    mem_head.append(mem_pct)
    mem_bar = Gtk.ProgressBar()
    mem_bar.set_show_text(False)
    mem_bar.set_size_request(-1, 5)
    card.body.append(mem_bar)

    net_head = row(spacing=8)
    card.body.append(net_head)
    net_tag = label('NET', 'tiny')
    net_tag.set_size_request(34, -1)
    net_head.append(net_tag)
    net_l = label('', 'small')
    net_l.set_hexpand(True)
    net_l.set_xalign(0)
    net_head.append(net_l)

    net_area = Gtk.DrawingArea()
    net_area.set_content_height(38)
    net_area.set_hexpand(True)
    card.body.append(net_area)

    foot = label('', 'small')
    foot.set_xalign(0)
    card.body.append(foot)

    state = {'cpu': None, 'net': None, 't': time.time(), 'cpu_hist': [0.0] * 60,
             'net_hist': [0.0] * 60, 'down': 0.0, 'up': 0.0}

    def draw_cpu(area, cr, w, h):
        spark(cr, w, h, state['cpu_hist'], TEAL, peak=100)

    def draw_net(area, cr, w, h):
        spark(cr, w, h, state['net_hist'], ORANGE)

    cpu_area.set_draw_func(draw_cpu)
    net_area.set_draw_func(draw_net)

    def tick():
        cpu = read_cpu()
        if cpu and state['cpu']:
            didle = cpu[0] - state['cpu'][0]
            dtotal = cpu[1] - state['cpu'][1]
            pct = max(0.0, min(100.0, 100 * (1 - didle / dtotal))) if dtotal else 0.0
            state['cpu_hist'] = state['cpu_hist'][1:] + [pct]
            cpu_v.set_text(f'{pct:.0f}%')
        state['cpu'] = cpu
        mem = read_mem()
        if mem:
            total, avail = mem
            used = total - avail
            frac = used / total if total else 0
            mem_l.set_text(f'{used / 1048576:.1f} / {total / 1048576:.1f} GB')
            mem_pct.set_text(f'{frac * 100:.0f}%')
            mem_bar.set_fraction(frac)
        net = read_net()
        now = time.time()
        dt = max(0.2, now - state['t'])
        if net is not None and state['net'] is not None:
            delta = max(0, net - state['net'])
            bps = delta / dt
            state['net_hist'] = state['net_hist'][1:] + [bps]
            state['down'] = bps
            net_l.set_text('≈ ' + fmt_rate(bps))
        state['net'] = net
        state['t'] = now
        bat = read_battery()
        bits = []
        if bat:
            pct, status = bat
            bits.append(f'BAT {pct}%' + (' · charging' if status.lower().startswith('charg') else ''))
        try:
            du = shutil.disk_usage(str(HOME))
            bits.append(f'disk free {du.free / 1073741824:.0f} GB')
        except OSError:
            pass
        foot.set_text('   ·   '.join(bits) or '—')
        cpu_area.queue_draw()
        net_area.queue_draw()
        return True

    tick()
    GLib.timeout_add(1000, tick)
    loop = GLib.MainLoop()
    card.present(loop)


if __name__ == '__main__':
    main()
