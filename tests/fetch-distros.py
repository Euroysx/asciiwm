#!/usr/bin/python3
"""Run bin/awmfetch inside the real root filesystem of many distributions.

  tests/fetch-distros.py [--keep DIR] [NAME ...]

Downloads container images (several GB for all of them), unpacks each as a normal
user and starts the script in it with bubblewrap: no Docker, no root. Needs bwrap,
bsdtar and, for NixOS, unsquashfs. Checks that it
ends well, prints nothing to stderr, draws a straight frame, names the distribution
and counts the same packages as the distribution's own package manager.
"""
import argparse
import concurrent.futures as cf
import json
import os
from pathlib import Path
import re
import shutil
import subprocess as sp
import sys
import tempfile
import urllib.error
import urllib.parse
import urllib.request

SCRIPT = Path(__file__).resolve().parent.parent / 'bin' / 'awmfetch'
HUB = 'registry-1.docker.io'
# name: (image, what the os row has to contain)
IMAGES = {
    'alma-8': ('almalinux:8', 'AlmaLinux'), 'alma-10': ('almalinux:10', 'AlmaLinux'),
    'alpine-3.3': ('alpine:3.3', 'Alpine'), 'alpine': ('alpine:latest', 'Alpine'), 'alpine-edge': ('alpine:edge', 'Alpine'),
    'alt': ('alt:sisyphus', 'ALT'), 'amazon-1': ('amazonlinux:1', 'Amazon'), 'amazon-2': ('amazonlinux:2', 'Amazon'),
    'amazon-2023': ('amazonlinux:2023', 'Amazon'), 'arch': ('archlinux:latest', 'Arch'),
    'artix': ('artixlinux/artixlinux:latest', 'Artix'), 'azure': ('mcr.microsoft.com/azurelinux/base/core:3.0', 'Azure'),
    'blackarch': ('blackarchlinux/blackarch:latest', 'BlackArch'), 'busybox': ('busybox:latest', 'BusyBox'),
    'cachyos': ('cachyos/cachyos:latest', 'CachyOS'), 'centos-6': ('centos:6', 'CentOS'), 'centos-7': ('centos:7', 'CentOS'),
    'centos-stream': ('quay.io/centos/centos:stream10', 'CentOS'), 'chimera': ('chimeralinux/chimera:latest', 'Chimera'),
    'clear': ('clearlinux:latest', 'Clear Linux'), 'crux': ('crux:latest', 'CRUX'),
    'debian-7': ('debian/eol:wheezy', 'Debian'), 'debian-12': ('debian:12', 'Debian'), 'debian': ('debian:latest', 'Debian'),
    'debian-sid': ('debian:sid', 'Debian'), 'devuan': ('devuan/devuan:latest', 'Devuan'),
    'euler': ('openeuler/openeuler:latest', 'openEuler'), 'fedora': ('fedora:latest', 'Fedora'),
    'fedora-rawhide': ('fedora:rawhide', 'Fedora'), 'gentoo': ('gentoo/stage3:latest', 'Gentoo'),
    'kali': ('kalilinux/kali-rolling:latest', 'Kali'), 'mageia': ('mageia:latest', 'Mageia'),
    'manjaro': ('manjarolinux/base:latest', 'Manjaro'), 'mint': ('lxc:mint/zena', 'Mint'),
    'nix': ('nixos/nix:latest', ''), 'nixos': ('lxc:nixos/unstable', 'NixOS'), 'openwrt': ('lxc:openwrt/snapshot', 'OpenWrt'),
    'openwrt-old': ('openwrt/rootfs:x86-64-23.05.5', 'OpenWrt'), 'oracle': ('oraclelinux:9', 'Oracle'),
    'parrot': ('parrotsec/core:latest', 'Parrot'), 'photon': ('photon:latest', 'Photon'), 'plamo': ('lxc:plamo/9.x', 'Plamo'),
    'rocky': ('rockylinux/rockylinux:10', 'Rocky'), 'slackware': ('lxc:slackware/current', 'Slackware'),
    'slackware-14': ('vbatts/slackware:14.2', 'Slackware'), 'solus': ('silkeh/solus:slim', 'Solus'),
    'suse-leap': ('opensuse/leap:latest', 'openSUSE'), 'suse-tumbleweed': ('opensuse/tumbleweed:latest', 'openSUSE'),
    'sles': ('registry.suse.com/bci/bci-base:latest', 'SUSE'), 'ubi': ('registry.access.redhat.com/ubi9/ubi:latest', 'Red Hat'),
    'ubuntu-14': ('ubuntu:14.04', 'Ubuntu'), 'ubuntu-24': ('ubuntu:24.04', 'Ubuntu'), 'ubuntu': ('ubuntu:latest', 'Ubuntu'),
    'void': ('ghcr.io/void-linux/void-glibc-full:latest', 'Void'), 'void-musl': ('ghcr.io/void-linux/void-musl-busybox:latest', 'Void'),
    'wolfi': ('cgr.dev/chainguard/wolfi-base:latest', 'Wolfi'),
}
# The distribution's own answer, for the row "packages".
TRUTH = r'''
c() { n=$(cat | wc -l); [ "$n" -gt 0 ] && echo "$1 $((n))"; }
{ command -v pacman && pacman -Qq 2>/dev/null | c pacman
command -v dpkg-query && dpkg-query -f '${Status}\n' -W 2>/dev/null | grep ' installed$' | c dpkg
command -v rpm && rpm -qa 2>/dev/null | grep -v '^gpg-pubkey' | c rpm
command -v apk && apk info 2>/dev/null | grep -v ^WARNING | c apk
command -v opkg && opkg list-installed 2>/dev/null | c opkg
command -v xbps-query && xbps-query -l 2>/dev/null | grep '^ii' | c xbps
command -v qlist && qlist -I 2>/dev/null | c portage
command -v eopkg && eopkg li -N 2>/dev/null | c eopkg
command -v pkginfo && pkginfo -i 2>/dev/null | c pkgutils; } 2>/dev/null | grep '^[a-z]* [0-9]*$'
'''


def get(url, headers=None):
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers or {}), timeout=120)


def unpack(archive, root):
    """As a normal user: no devices, and folders that stay writable for the next layer."""
    sp.run(['bsdtar', '-xf', str(archive), '-C', str(root), '--no-same-owner', '--no-same-permissions', '--no-xattrs', '--no-acls',
            '--no-fflags', '--exclude', 'dev/*', '--exclude', './dev/*'], stderr=sp.DEVNULL, check=False)
    sp.run(['chmod', '-R', 'u+rwX', str(root)], stderr=sp.DEVNULL, check=False)
    for mark in list(root.rglob('.wh.*')):
        gone = mark.with_name(mark.name[4:])
        if mark.name != '.wh..wh..opq':
            if gone.is_dir() and not gone.is_symlink():
                shutil.rmtree(gone, ignore_errors=True)
            else:
                gone.unlink(missing_ok=True)
        mark.unlink(missing_ok=True)


def download(url, path, headers=None):
    with get(url, headers) as src, path.open('wb') as dst:
        shutil.copyfileobj(src, dst, 1 << 20)


def pull(image, root):
    tmp = root.with_suffix('.part')
    if image.startswith('lxc:'):
        want = image[4:].replace('/', ':') + ':amd64:default'
        base = 'https://images.linuxcontainers.org/'
        found = json.load(get(base + 'streams/v1/images.json'))['products'][want]['versions']
        items = found[max(found)]['items']
        if 'root.tar.xz' in items:
            download(base + items['root.tar.xz']['path'], tmp)
            unpack(tmp, root)
        else:
            download(base + items['root.squashfs']['path'], tmp)
            sp.run(['unsquashfs', '-q', '-n', '-no-xattrs', '-ignore-errors', '-f', '-d', str(root), str(tmp)], stderr=sp.DEVNULL, check=False)
            sp.run(['chmod', '-R', 'u+rwX', str(root)], stderr=sp.DEVNULL, check=False)
        tmp.unlink()
        return
    name, _, tag = image.rpartition(':')
    host, _, rest = name.partition('/')
    if '.' not in host:
        host, rest = HUB, name if '/' in name else 'library/' + name
    headers = {'Accept': ', '.join('application/vnd.' + t for t in (
        'oci.image.index.v1+json', 'docker.distribution.manifest.list.v2+json',
        'oci.image.manifest.v1+json', 'docker.distribution.manifest.v2+json'))}
    url = f'https://{host}/v2/{rest}/'
    try:
        get(url + 'manifests/' + tag, headers)
    except urllib.error.HTTPError as exc:
        ask = dict(re.findall(r'(\w+)="([^"]*)"', exc.headers.get('WWW-Authenticate', '')))
        if exc.code != 401 or 'realm' not in ask:
            raise
        query = urllib.parse.urlencode({'service': ask.get('service', ''), 'scope': f'repository:{rest}:pull'})
        reply = json.load(get(ask['realm'] + '?' + query))
        headers['Authorization'] = 'Bearer ' + (reply.get('token') or reply['access_token'])
    manifest = json.load(get(url + 'manifests/' + tag, headers))
    if 'manifests' in manifest:
        digest = next(m['digest'] for m in manifest['manifests']
                      if m['platform']['architecture'] == 'amd64' and m['platform']['os'] == 'linux')
        manifest = json.load(get(url + 'manifests/' + digest, headers))
    for layer in manifest['layers']:
        # The token is for the registry, not for the storage it sends us on to.
        request = urllib.request.Request(url + 'blobs/' + layer['digest'])
        if 'Authorization' in headers:
            request.add_unredirected_header('Authorization', headers['Authorization'])
        with urllib.request.urlopen(request, timeout=300) as src, tmp.open('wb') as dst:
            shutil.copyfileobj(src, dst, 1 << 20)
        unpack(tmp, root)
    tmp.unlink()


def switch_on(root):
    """What NixOS does while it starts: /run/current-system, /etc and /bin/sh point into the store."""
    system = next(iter(sorted(root.glob('nix/store/*-nixos-system-*'))), None)
    if not system:
        return
    system = '/' + str(system.relative_to(root))
    for link, target in (('run/current-system', system), ('etc/os-release', system + '/etc/os-release'),
                         ('bin/sh', '/run/current-system/sw/bin/sh')):
        path = root / link
        if not path.is_symlink() and not path.exists():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.symlink_to(target)


def inside(root, *cmd, term='xterm-256color'):
    path = '/usr/local/bin:/usr/local/sbin:/usr/bin:/usr/sbin:/bin:/sbin:/run/current-system/sw/bin:/root/.nix-profile/bin'
    for d in ('proc', 'dev', 'sys', 'tmp', 'root'):
        if not (root / d).exists() and not (root / d).is_symlink():
            (root / d).mkdir()
    return sp.run(['bwrap', '--unshare-all', '--uid', '0', '--gid', '0', '--bind', str(root), '/', '--proc', '/proc', '--dev', '/dev',
                   '--ro-bind', '/sys', '/sys', '--tmpfs', '/tmp', '--ro-bind', str(SCRIPT), '/tmp/awmfetch', '--hostname', 'test',
                   '--clearenv', '--setenv', 'PATH', path, '--setenv', 'HOME', '/root', '--setenv', 'TERM', term, '--chdir', '/', *cmd],
                  capture_output=True, timeout=120, stdin=sp.DEVNULL)


def shell_of(root):
    """NixOS puts /bin/sh in place while it starts; the image has only the store."""
    if (root / 'bin/sh').exists() or (root / 'bin/sh').is_symlink():
        return '/bin/sh'
    found = sorted(root.glob('nix/store/*-bash*/bin/sh'))
    return '/' + str(found[0].relative_to(root)) if found else '/bin/sh'


def check(name, keep):
    image, needle = IMAGES[name]
    root = keep / name
    if not (keep / (name + '.ok')).exists():
        shutil.rmtree(root, ignore_errors=True)
        root.mkdir(parents=True)
        try:
            pull(image, root)
        except Exception as exc:  # a mirror that is away says nothing about the script
            return name, None, f'no image: {exc}'
        (keep / (name + '.ok')).touch()
    switch_on(root)
    sh = shell_of(root)
    wrong = []
    run = inside(root, sh, '/tmp/awmfetch', '--color', 'always')
    out = run.stdout.decode('ascii', 'replace')
    if run.returncode or run.stderr:
        wrong.append(f'exit {run.returncode}, stderr {run.stderr.decode(errors="replace")[:300]!r}')
    if '\ufffd' in out:
        wrong.append('not ASCII')
    text = re.sub(r'\x1b\[[0-9;]*m', '', out)
    if len({len(line) for line in text.splitlines()}) != 1:
        wrong.append('crooked frame')
    plain = inside(root, sh, '/tmp/awmfetch', '--plain')
    if plain.returncode or plain.stderr:
        wrong.append('--plain: ' + plain.stderr.decode(errors='replace')[:300])
    rows = dict(line.split(': ', 1) for line in plain.stdout.decode('ascii', 'replace').splitlines())
    if needle not in rows.get('os', '') or not rows.get('os'):
        wrong.append(f"os is {rows.get('os')!r}")
    for row in ('kernel', 'uptime', 'cpu', 'memory'):
        if row not in rows:
            wrong.append('no ' + row)
    truth = dict(line.split() for line in inside(root, sh, '-c', TRUTH).stdout.decode(errors='replace').splitlines())
    counted = {k: n for n, k in (part.split(' ', 1) for part in rows.get('packages', '').split(', ') if part)}
    for manager, count in truth.items():
        if counted.get(manager) != count:
            wrong.append(f'{manager} says {count}, we say {counted.get(manager)}')
    return name, not wrong, '; '.join(wrong) or f"{rows['os']} | {rows.get('packages', 'no packages')} | {rows.get('shell', '-')}", text


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('names', nargs='*')
    ap.add_argument('--keep', type=Path, help='keep the images here for the next run')
    ap.add_argument('--show', action='store_true', help='print every card')
    args = ap.parse_args()
    unknown = set(args.names) - set(IMAGES)
    if unknown:
        ap.error('unknown: ' + ' '.join(sorted(unknown)))
    keep = (args.keep or Path(tempfile.mkdtemp(prefix='awmfetch-'))).resolve()
    keep.mkdir(parents=True, exist_ok=True)
    good = bad = away = 0
    try:
        with cf.ThreadPoolExecutor(min(6, os.cpu_count() or 2)) as pool:
            for name, ok, note, *card in pool.map(lambda n: check(n, keep), args.names or sorted(IMAGES)):
                good += ok is True
                bad += ok is False
                away += ok is None
                print(f"{'ok  ' if ok else 'skip' if ok is None else 'FAIL'} {name:16} {note}", flush=True)
                if args.show and card:
                    print(card[0])
    finally:
        if not args.keep:
            shutil.rmtree(keep, ignore_errors=True)
    print(f'{good} good, {bad} bad, {away} not available')
    return 1 if bad or not good else 0


if __name__ == '__main__':
    sys.exit(main())
