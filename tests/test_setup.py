"""The installer: how it looks, and the package lists it offers."""
from pathlib import Path
import os
import re
import subprocess as sp
import unittest

REPO = Path(__file__).resolve().parents[1]


def look(code, fancy=False, wide=80):
    """Run something with lib/look.sh; `fancy` pretends to be a terminal of that width."""
    env = {'PATH': os.environ['PATH'], 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    dress = f'fancy=1 wide={wide} colours=256; ((wide > 78)) && span=76 || span=$((wide - 2)); teal= blue= dim= gold= plain=\n' if fancy else ''
    got = sp.run(['bash', '-euo', 'pipefail', '-c', f'. lib/look.sh\n{dress}{code}'], cwd=REPO, env=env, capture_output=True, text=True)
    return got.returncode, re.sub(r'\x1b\[[0-9;?]*[A-Za-z]', '', got.stdout), got.stderr


class Look(unittest.TestCase):
    def test_a_log_gets_plain_lines(self):
        code, out, _ = look("banner 1.2; step one; say two; bar 1 2 x; card Title line; quietly words echo loud")
        self.assertEqual(code, 0)
        self.assertEqual(out, 'AsciiWm 1.2\n==> one\n==> two\n\nTitle\nline\nloud\n')

    def test_boxes_close_at_every_width(self):
        for wide in (40, 60, 80, 200):
            code, out, err = look("step_all=3; step 'a title'; card Title '' ' some words'", True, wide)
            self.assertEqual(code, 0, err)
            widths = {len(line) for line in out.splitlines() if line}
            self.assertEqual(widths, {min(wide - 2, 76)}, (wide, out))
            self.assertTrue(out.isascii())

    def test_the_bar_stays_on_its_line(self):
        for done in (0, 1, 50, 100, 130):
            code, out, err = look(f"bar {done} 100 a-very-long-name-of-a-library", True)
            self.assertEqual(code, 0, err)
            self.assertLess(len(out.strip('\r')), 80)
        self.assertEqual(look('bar 1 0 none', True)[0], 0)

    def test_a_failing_step_shows_why_and_fails(self):
        code, out, err = look("log=$(mktemp); quietly words bash -c 'echo reason; exit 3' || echo status $?", True)
        self.assertIn('reason', err)
        self.assertIn('status 3', out)


class Packages(unittest.TestCase):
    def test_every_manager_has_a_list_and_a_command(self):
        text = (REPO / 'lib/deps.sh').read_text().rsplit('\nm=$(manager)', 1)[0]
        for name in ('pacman', 'apt-get', 'dnf', 'zypper', 'xbps-install', 'apk'):
            got = sp.run(['bash', '-c', f'{text}\npackages {name}; install_with {name}'], capture_output=True, text=True)
            *names, how = got.stdout.splitlines()
            names = ' '.join(names).split()
            self.assertEqual(got.returncode, 0, got.stderr)
            self.assertTrue(how.startswith(name))
            self.assertEqual(len(names), len(set(names)), name + ' names a package twice')
            for must in ('fuzzel', 'foot', 'wl-clipboard', 'grim', 'patch' if name != 'pacman' and 'xbps' not in name else 'git'):
                self.assertIn(must, names, name)

    def test_the_rust_it_brings_is_complete(self):
        rows = [line.split() for line in (REPO / 'build/rust.sums').read_text().splitlines()]
        self.assertTrue(all(re.fullmatch('[0-9a-f]{64}', r[0]) for r in rows))
        for arch in ('x86_64', 'aarch64'):
            for libc in ('gnu', 'musl'):
                parts = {r[1].split('-1.')[0] for r in rows if f'{arch}-unknown-linux-{libc}' in r[1]}
                self.assertEqual(parts, {'rustc', 'cargo', 'rust-std'})


if __name__ == '__main__':
    unittest.main()
