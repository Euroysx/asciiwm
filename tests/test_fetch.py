#!/usr/bin/python3
"""awmfetch on made-up computers: other CPUs, odd files, hostile names, small windows."""
import fcntl
import os
from pathlib import Path
import pty
import re
import shutil
import struct
import subprocess as sp
import tempfile
import termios
import unittest

SCRIPT = Path(__file__).resolve().parent.parent / 'bin' / 'awmfetch'
SHELLS = [s for s in (['sh'], ['dash'], ['bash'], ['bash', '--posix'], ['busybox', 'sh'], ['ksh'], ['mksh'], ['oksh'], ['yash'], ['zsh'])
          if shutil.which(s[0])]
PI = {
    'etc/os-release': 'PRETTY_NAME="Debian GNU/Linux 13 (trixie)"\nID=debian\nVERSION_ID="13"\n', 'etc/rpi-issue': 'x\n',
    'proc/device-tree/model': 'Raspberry Pi 5 Model B Rev 1.0\0',
    'proc/cpuinfo': ''.join(f'processor\t: {n}\nBogoMIPS\t: 108.00\nCPU implementer\t: 0x41\nCPU part\t: 0xd0b\n\n' for n in range(4)),
    'sys/devices/system/cpu/online': '0-3\n', 'sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq': '2400000\n',
    'proc/meminfo': 'MemTotal: 8245712 kB\nMemFree: 100 kB\nMemAvailable: 4122856 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n',
    'sys/class/drm/card0/device/uevent': 'DRIVER=v3d\nOF_NAME=v3d\n', 'sys/class/drm/card1/device/uevent': 'DRIVER=vc4-drm\n',
    'proc/uptime': '93784.05 1.0\n', 'proc/sys/kernel/hostname': 'pi\n', 'proc/sys/kernel/osrelease': '6.12.1-rpi\n',
}


class Fetch(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / 'root'
        self.root.mkdir()

    def lay(self, files):
        for name, text in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(text if isinstance(text, bytes) else text.encode())

    def env(self, **more):
        return {'PATH': os.environ['PATH'], 'HOME': self.tmp.name, 'AWMFETCH_ROOT': str(self.root), 'TERM': 'xterm-256color', **more}

    def run_it(self, *args, shell=('sh',), **env):
        run = sp.run([*shell, str(SCRIPT), *args], capture_output=True, timeout=30, stdin=sp.DEVNULL, env=self.env(**env))
        self.assertEqual((run.returncode, run.stderr), (0, b''), (shell, args))
        return run.stdout.decode('ascii')

    def rows(self, *args, **more):
        out = {}
        for line in self.run_it('--plain', *args, **more).splitlines():
            key, value = line.split(': ', 1)
            out.setdefault(key, []).append(value)
        return {k: v[0] if len(v) == 1 else v for k, v in out.items()}

    def on_tty(self, lines, columns, *args, **env):
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', lines, columns, 0, 0))
        run = sp.Popen(['sh', str(SCRIPT), *args], stdout=slave, stderr=sp.PIPE, stdin=sp.DEVNULL, env=self.env(**env))
        os.close(slave)
        out = b''
        while True:
            try:
                part = os.read(master, 65536)
            except OSError:
                break
            if not part:
                break
            out += part
        os.close(master)
        self.assertEqual(run.communicate()[1], b'')
        return out.decode('ascii').replace('\r\n', '\n')

    def straight(self, text):
        text = re.sub(r'\x1b\[[0-9;]*m', '', text)
        self.assertNotIn('\x1b', text)
        self.assertEqual(len({len(line) for line in text.splitlines()}), 1, text)
        return len(text.splitlines()[0])

    def test_every_shell_says_the_same(self):
        self.lay(PI)
        want = None
        for shell in SHELLS:
            with self.subTest(shell=shell):
                got = self.rows('--hide', 'shell,terminal,disk,kernel', shell=shell)
                want = want or got
                self.assertEqual(got, want)
                card = self.run_it('--color', 'always', '--hide', 'shell,terminal,disk', shell=shell)
                self.straight(card)
        self.assertEqual(want['os'], 'Raspberry Pi OS 13')
        self.assertEqual(want['host'], 'Raspberry Pi 5 Model B Rev 1.0')
        self.assertEqual(want['cpu'], 'Cortex-A76, 4 threads, 2.4 GHz')
        self.assertEqual(want['gpu'], 'Broadcom VideoCore')
        self.assertEqual(want['memory'], '3.9 of 7.8 GiB')
        self.assertEqual(want['uptime'], '1 day 2 h 3 min')
        self.assertNotIn('swap', want)

    def test_an_empty_computer(self):
        for shell in SHELLS:
            with self.subTest(shell=shell):
                self.assertEqual(self.rows(shell=shell)['os'], 'Linux')
                self.straight(self.run_it(shell=shell))

    def test_cpus(self):
        for want, text in {
            'AMD Ryzen 9 7950X': 'model name\t: AMD Ryzen 9 7950X 16-Core Processor\n\n',
            'AMD Ryzen 7 8845HS': 'model name\t: AMD Ryzen 7 8845HS w/ Radeon 780M Graphics\n\n',
            'Intel Core i7-13620H': 'model name\t: 13th Gen Intel(R) Core(TM) i7-13620H\n\n',
            'Intel Xeon E5-2680 v4': 'model name\t: Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz\n\n',
            'POWER9': 'processor\t: 0\ncpu\t\t: POWER9, altivec supported\nclock\t\t: 2300MHz\n\n',
            'IBM Z': 'vendor_id       : IBM/S390\n# processors    : 2\n',
            'sifive,u74-mc': 'processor\t: 0\nisa\t\t: rv64imafdc_zicntr\nuarch\t\t: sifive,u74-mc\n\n',
            'RISC-V rv64imafdc': 'processor\t: 0\nisa\t\t: rv64imafdc_zicntr\n\n',
            'Loongson-3A6000': 'system type\t\t: generic-loongson-machine\n\nprocessor\t\t: 0\nModel Name\t\t: Loongson-3A6000\n\n',
            'MIPS 24KEc V5.0': 'system type\t\t: MediaTek MT7620A\ncpu model\t\t: MIPS 24KEc V5.0\n\n',
            'Cortex-A55 + Cortex-A76': ''.join(f'CPU implementer\t: 0x41\nCPU part\t: {x}\n\n' for x in ('0xd05', '0xd05', '0xd0b')),
            'Cortex-A7': 'model name\t: ARMv7 Processor rev 5 (v7l)\nCPU implementer\t: 0x41\nCPU part\t: 0xc07\n\nHardware\t: BCM2835\n',
            'Apple Silicon': 'CPU implementer\t: 0x61\nCPU part\t: 0x022\n\n',
        }.items():
            with self.subTest(want):
                self.lay({'proc/cpuinfo': text})
                self.assertEqual(self.rows('--only', 'cpu')['cpu'], want)

    def test_graphics_and_makers(self):
        card = 'sys/bus/pci/devices/0000:01:00.0/'
        self.lay({card + 'class': '0x030000\n', card + 'vendor': '0x10de\n', card + 'device': '0x28e1\n',
                  'sys/class/dmi/id/sys_vendor': 'LENOVO\n', 'sys/class/dmi/id/product_name': '20XW\n',
                  'sys/class/dmi/id/product_version': 'ThinkPad X1 Carbon Gen 9\n'})
        self.assertEqual(self.rows()['gpu'], 'NVIDIA graphics (10de:28e1)')
        self.lay({'usr/share/misc/pci.ids': '1002  AMD\n\t28e1  Wrong\n10de  NVIDIA Corporation\n\t28e1  AD107M [GeForce RTX 4050]\n\t\t1 2  Sub\n'})
        got = self.rows()
        self.assertEqual((got['gpu'], got['host']), ('NVIDIA GeForce RTX 4050', 'Lenovo ThinkPad X1 Carbon Gen 9'))
        self.lay({'sys/class/dmi/id/sys_vendor': 'To Be Filled By O.E.M.\n', 'sys/class/dmi/id/product_name': 'System Product Name\n',
                  'sys/class/dmi/id/board_vendor': 'ASUSTeK COMPUTER INC.\n', 'sys/class/dmi/id/board_name': 'PRIME B650\n'})
        self.assertEqual(self.rows()['host'], 'ASUS PRIME B650')

    def test_battery_of_a_mouse_is_not_ours(self):
        base = 'sys/class/power_supply/'
        self.lay({base + 'hid/type': 'Battery\n', base + 'hid/scope': 'Device\n', base + 'hid/capacity': '12\n'})
        self.assertNotIn('battery', self.rows())
        self.lay({base + 'BAT0/type': 'Battery\n', base + 'BAT0/capacity': '08\n', base + 'BAT0/status': 'Charging\n'})
        self.assertEqual(self.rows()['battery'], '8% charging')

    def test_old_releases(self):
        for name, text, want in (('redhat-release', 'CentOS release 6.10 (Final)\n', 'CentOS release 6.10 (Final)'),
                                 ('slackware-version', 'Slackware 13.0\n', 'Slackware 13.0'),
                                 ('debian_version', '6.0.10\n', 'Debian 6.0.10'), ('issue', 'Thing OS 1 \\n \\l\n', 'Thing OS 1')):
            with self.subTest(name):
                shutil.rmtree(self.root / 'etc', ignore_errors=True)
                self.lay({'etc/' + name: text})
                self.assertEqual(self.rows()['os'], want)
                self.straight(self.run_it())

    def test_nothing_in_a_file_runs_or_reaches_the_terminal(self):
        mark = Path(self.tmp.name) / 'ran'
        bad = f'%s \x1b[2J\x1b]0;x\x07$(touch {mark})`touch {mark}`;touch {mark}|* \\n \u00e9\u4e16'
        self.lay({'etc/os-release': f'NAME="{bad}"\nPRETTY_NAME="{bad}"\nID="{bad}"\nANSI_COLOR="{bad}"\n',
                  'proc/sys/kernel/hostname': bad + '\n', 'proc/sys/kernel/osrelease': bad + '\n', 'proc/cpuinfo': f'model name : {bad}\n',
                  'sys/class/dmi/id/product_name': bad, 'proc/uptime': bad, 'proc/meminfo': f'MemTotal: {bad} kB\n'})
        for shell in SHELLS:
            with self.subTest(shell=shell):
                out = self.run_it('--color', 'always', shell=shell)
                self.straight(out)
                self.assertNotIn('\x1b[2J', out)
                self.assertNotIn('\x07', out)
                self.assertIn('%s', out)
        self.assertFalse(mark.exists())

    def test_any_window(self):
        self.lay(PI)
        for columns in (5, 20, 28, 40, 60, 80, 81, 200):
            for lines in (1, 10, 24, 60):
                with self.subTest(columns=columns, lines=lines):
                    wide = self.straight(self.on_tty(lines, columns))
                    self.assertLess(wide, max(columns, 28))
        self.assertLessEqual(len(self.on_tty(24, 80).splitlines()), 23)
        self.assertEqual(self.straight(self.on_tty(0, 0)), self.straight(self.on_tty(60, 80)))  # a serial line knows no size

    def test_colour_only_where_it_belongs(self):
        self.lay(PI)
        self.assertNotIn('\x1b', self.run_it())
        self.assertIn('\x1b[38;5;', self.on_tty(50, 90))
        self.assertIn('\x1b[38;2;', self.on_tty(50, 90, COLORTERM='truecolor'))
        for env in ({'NO_COLOR': '1'}, {'TERM': 'dumb'}, {'TERM': 'vt220'}):
            self.assertNotIn('\x1b', self.on_tty(50, 90, **env))
        plain = self.on_tty(50, 90, TERM='linux')
        self.assertNotIn('38;', plain)
        self.assertIn('\x1b[1;3', plain)
        own = self.run_it('--color', '#c08040', '--color', 'always', '--only', 'os', COLORTERM='truecolor')
        self.assertIn('\x1b[38;2;192;128;64m', own)

    def test_words(self):
        self.lay(PI)
        everything = ''.join(map(chr, range(32, 127)))
        for word in ('A', 'awm', everything, 'x' * 500, '*', '-', '\\', '%s', '"', "'", '$HOME', '[a]', '/', '#'):
            with self.subTest(word):
                self.straight(self.run_it('--word', word))
        self.assertGreater(self.run_it('--word', 'AB').count('@'), 20)
        self.assertEqual(self.run_it('--no-word').count('@'), 1)

    def test_options(self):
        self.lay(PI)
        self.assertEqual(list(self.rows('--only', 'cpu,os')), ['user', 'os', 'cpu'])
        self.assertEqual(self.rows('--only=os'), self.rows('--only', 'os'))
        self.assertNotIn('cpu', self.rows('--hide', 'cpu'))
        for args in (['--nope'], ['--only', 'nope'], ['--only', '*'], ['--word'], ['--word', ''], ['--color', 'red'], ['--color', '1,2'],
                     ['--color', '256,0,0'], ['--color', '#12345g'], ['--color', ',,'], ['x']):
            with self.subTest(args):
                run = sp.run(['sh', str(SCRIPT), *args], capture_output=True, text=True, env=self.env(), timeout=30)
                self.assertEqual((run.returncode, run.stdout), (2, ''))
                self.assertTrue(run.stderr.startswith('awmfetch: '), run.stderr)

    def test_bare_environment(self):
        self.lay(PI)
        for shell in SHELLS:
            run = sp.run([shutil.which(shell[0]), *shell[1:], str(SCRIPT)], capture_output=True, env={'AWMFETCH_ROOT': str(self.root)}, timeout=30)
            self.assertEqual((run.returncode, run.stderr), (0, b''), shell)
            self.straight(run.stdout.decode('ascii'))

    def test_who_started_it(self):
        def chain(*names):
            shutil.rmtree(self.root / 'proc', ignore_errors=True)
            pids = [os.getpid(), *range(70001, 70000 + len(names)), 0]
            self.lay({f'proc/{pid}/status': f'Name:\t{name}\nUmask:\t0022\nPPid:\t{up}\n' for pid, name, up in zip(pids, names, pids[1:])})
            got = self.rows('--only', 'shell,terminal', SHELL='/bin/tcsh')
            return got.get('shell', '').split(' ')[0], got.get('terminal')
        self.assertEqual(chain('fish', 'foot', 'systemd'), ('fish', 'foot'))
        self.assertEqual(chain('sh', 'sudo', 'mksh', '.kitty-wrapped', 'systemd'), ('mksh', 'kitty'))
        self.assertEqual(chain('dash', 'gnome-terminal-', 'systemd'), ('dash', 'GNOME Terminal'))
        self.assertEqual(chain('ksh', 'tmux: server', 'systemd'), ('ksh', 'tmux'))
        self.assertEqual(chain('ash', 'sshd-session', 'sshd'), ('ash', 'ssh'))
        self.assertEqual(chain('ksh', 'login', 'init'), ('ksh', 'xterm-256color'))
        self.assertEqual(chain('odd ) name (x'), ('tcsh', 'odd ) name (x'))

    def test_desktops(self):
        for env, want in (({'XDG_CURRENT_DESKTOP': 'ubuntu:GNOME', 'XDG_SESSION_TYPE': 'wayland'}, 'GNOME (Wayland)'),
                          ({'XDG_CURRENT_DESKTOP': 'Budgie:GNOME', 'DISPLAY': ':0'}, 'Budgie (X11)'),
                          ({'XDG_CURRENT_DESKTOP': 'KDE', 'KDE_SESSION_VERSION': '6', 'WAYLAND_DISPLAY': 'w'}, 'KDE Plasma 6 (Wayland)'),
                          ({'DISPLAY': ':0'}, 'bspwm (X11)'), ({'XDG_SESSION_TYPE': 'tty'}, None)):
            with self.subTest(want):
                self.lay({'proc/9/comm': 'bspwm\n'})
                self.assertEqual(self.rows(**env).get('desktop'), want)

    def test_inside_the_canvas(self):
        awm = Path(self.tmp.name) / 'awm'
        awm.mkdir()
        (awm / 'asciiwm').write_text('#!/bin/sh\necho asciiwm 9.8.7\n')
        (awm / 'asciiwm').chmod(0o755)
        (awm / 'config.toml').write_text('path = "/no.jpg"\n[background]\ntype = "wallpaper"\npath = "/x/backgrounds/owl.jpg"\n[zoom]\npath = "/no.jpg"\n')
        got = self.rows(XDG_CURRENT_DESKTOP='asciiwm', AWM_ROOT=str(awm), WAYLAND_DISPLAY='w')
        self.assertEqual((got['desktop'], got['scene']), ('AsciiWm 9.8.7', 'owl'))
        self.assertNotIn('scene', self.rows(AWM_ROOT=str(awm)))

    def test_packages(self):
        self.lay({'var/lib/pacman/local/ALPM_DB_VERSION': '9\n', 'var/lib/pacman/local/a-1/desc': '', 'var/lib/pacman/local/b-1/desc': '',
                  'var/lib/dpkg/status': 'Package: a\nStatus: install ok installed\n\nPackage: b\nStatus: deinstall ok config-files\n\n'
                                         'Package: c\nStatus: hold ok installed\n',
                  'lib/apk/db/installed': 'P:a\nV:1\n\nP:b\n', 'var/lib/flatpak/app/org.x/current': ''})
        self.assertEqual(self.rows()['packages'], '2 pacman, 2 dpkg, 2 apk, 1 flatpak')


if __name__ == '__main__':
    unittest.main()
