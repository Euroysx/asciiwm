#!/usr/bin/python3
"""The login screen on a whole computer that boots: login_vm.py IMAGE PACKAGE OLD_LOGIN_SCREEN PICTURES

IMAGE is a cloud image of a distribution, PACKAGE the AsciiWm package for it. The virtual machine
gets another login screen first (gdm3, lightdm ...), then ours. Every password is typed on its keyboard.
Needs qemu, cloud-localds and /dev/kvm.
"""
import json
from pathlib import Path
import shlex
import socket
import subprocess as sp
import sys
import tempfile
import time

PASSWORD = 'opensesame7'
PORT = 2222


class Computer:
    def __init__(self, tmp, image, pictures):
        self.tmp, self.pictures = tmp, pictures
        sp.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', tmp/'key'], check=True)
        (tmp/'user').write_text('#cloud-config\n' + json.dumps(dict(
            hostname='box', ssh_pwauth=False, users=[dict(
                name='you', shell='/bin/bash', lock_passwd=False, plain_text_passwd=PASSWORD, sudo='ALL=(ALL) NOPASSWD:ALL',
                ssh_authorized_keys=[(tmp/'key.pub').read_text().strip()])])))
        (tmp/'meta').write_text('instance-id: box\n')
        sp.run(['cloud-localds', tmp/'seed.img', tmp/'user', tmp/'meta'], check=True)
        sp.run(['qemu-img', 'create', '-q', '-f', 'qcow2', '-F', 'qcow2', '-b', image, tmp/'disk.qcow2', '24G'], check=True)
        self.qemu = sp.Popen([
            'qemu-system-x86_64', '-enable-kvm', '-cpu', 'host', '-smp', '4', '-m', '6144', '-display', 'none',
            '-vga', 'none', '-device', 'virtio-vga,xres=1440,yres=900', '-device', 'virtio-keyboard-pci', '-device', 'virtio-tablet-pci',
            '-drive', f'file={tmp}/disk.qcow2,if=virtio', '-drive', f'file={tmp}/seed.img,if=virtio,format=raw',
            '-nic', f'user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:{PORT}-:22',
            '-serial', f'file:{pictures}/serial.log', '-qmp', f'unix:{tmp}/qmp,server=on,wait=off'])
        for _ in range(100):
            if (tmp/'qmp').exists():
                break
            time.sleep(.1)
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(str(tmp/'qmp'))
        self.lines = self.sock.makefile()
        self.lines.readline()
        self.qmp('qmp_capabilities')

    def qmp(self, command, **arguments):
        self.sock.sendall(json.dumps(dict(execute=command, arguments=arguments)).encode() + b'\n')
        while True:
            back = json.loads(self.lines.readline())
            if 'error' in back:
                raise RuntimeError(back)
            if 'return' in back:
                return back['return']

    def key(self, *names):
        self.qmp('send-key', keys=[dict(type='qcode', data=n) for n in names], **{'hold-time': 40})
        time.sleep(.12)

    def type(self, text):
        for c in text:
            self.key({'\n': 'ret', ' ': 'spc'}.get(c, c))

    def picture(self, name):
        self.qmp('screendump', filename=str(self.pictures/f'{name}.png'), format='png')
        print('picture', name, flush=True)

    def ssh(self, command, check=True, timeout=1500):
        got = sp.run(['ssh', '-q', '-p', str(PORT), '-i', self.tmp/'key', '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=/dev/null',
                      '-o', 'ConnectTimeout=5', 'you@127.0.0.1', 'bash -c ' + shlex.quote(command)], stdin=sp.DEVNULL, capture_output=True, text=True, timeout=timeout)
        if check and got.returncode:
            raise RuntimeError(f'{command}\n{got.stdout[-3000:]}\n{got.stderr[-3000:]}')
        return got.stdout.strip() if check else got

    def until(self, command, what, seconds=120):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            try:
                got = self.ssh(command, check=False, timeout=20)
                if not got.returncode:
                    print('ok:', what, flush=True)
                    return got.stdout.strip()
            except sp.TimeoutExpired:
                pass
            time.sleep(1)
        raise RuntimeError('Timed out: ' + what)

    def boot_id(self):
        return self.ssh('cat /proc/sys/kernel/random/boot_id')

    def restart(self):
        old = self.boot_id()
        self.ssh('sudo systemctl reboot', check=False)
        self.until(f'[ $(cat /proc/sys/kernel/random/boot_id) != {old} ]', 'restarted', 240)


UP = 'sudo find /run/user -maxdepth 2 -name awm-login.up | grep -q .'
SESSION = "pgrep -u you -f 'asciiwm --backend ude[v]'"
INSIDE = 'export XDG_RUNTIME_DIR=/run/user/$(id -u); export ASCIIWM_SOCKET=$(ls $XDG_RUNTIME_DIR/asciiwm/ipc-*.sock) AWM_ROOT=$HOME/.local/share/asciiwm; '


def exercise(box, package, old):
    box.until('true', 'it runs', 300)
    box.ssh('cloud-init status --wait', check=False)
    sp.run(['scp', '-q', '-P', str(PORT), '-i', box.tmp/'key', '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=/dev/null',
            package, 'you@127.0.0.1:'], check=True)
    if package.suffix == '.deb':
        box.ssh('sudo apt-get update -q')
        # Cloud kernels can come without the drivers for a screen.
        box.ssh('. /etc/os-release; if [ $ID = ubuntu ]; then sudo DEBIAN_FRONTEND=noninteractive apt-get install -qy linux-image-generic; fi')
        box.ssh(f'sudo DEBIAN_FRONTEND=noninteractive apt-get install -qy --no-install-recommends {old}')
        box.ssh(f'sudo DEBIAN_FRONTEND=noninteractive apt-get install -qy ./{package.name}')
        before = box.ssh('basename $(readlink /etc/systemd/system/display-manager.service)')
        box.ssh('sudo DEBIAN_FRONTEND=noninteractive apt-get install -qy greetd')
    elif package.name.endswith('.pkg.tar.zst'):
        box.ssh('sudo pacman -Syu --noconfirm')
        box.restart()  # the modules of the running kernel went with the update
        box.ssh(f'sudo pacman -S --noconfirm --needed {old} && sudo pacman -U --noconfirm ./{package.name}')
        box.ssh(f'sudo systemctl enable --force {old.split()[0]}')
        before = box.ssh('basename $(readlink /etc/systemd/system/display-manager.service)')
        box.ssh('sudo pacman -S --noconfirm --needed greetd')
    else:
        box.ssh(f'sudo dnf install -y --setopt=install_weak_deps=False kernel-modules {old} ./{package.name}')
        box.ssh(f'sudo systemctl enable --force {old}; sudo systemctl set-default graphical.target')
        before = box.ssh('basename $(readlink /etc/systemd/system/display-manager.service)')
        box.ssh('sudo dnf install -y greetd')
    box.ssh('sudo systemctl set-default graphical.target')
    # It has to work before, or its return proves nothing.
    box.ssh('sudo systemctl start display-manager; sleep 8; systemctl is-active display-manager')
    box.picture('0-before')
    print('the login screen before:', before, flush=True)
    print(box.ssh('awm login on 2>&1'), flush=True)
    assert "AsciiWm's own" in box.ssh('awm login status')

    # A real start, a wrong password, the right one.
    box.restart()
    box.until(UP, 'the login screen is up', 180)
    time.sleep(6)
    box.picture('1-login')
    box.type('wrong\n')
    time.sleep(6)
    box.picture('2-wrong')
    assert box.ssh(SESSION, check=False).returncode, 'a wrong password got in'
    box.type(PASSWORD + '\n')
    box.until(SESSION, 'AsciiWm runs as the person who logged in', 90)
    box.until(INSIDE + 'asciiwm msg --json state | grep -q asciiwm-bar', 'the bar', 120)
    time.sleep(6)
    box.picture('3-desktop')
    status = box.ssh(INSIDE + 'awm status')
    print(status, flush=True)
    assert 'window manager' in status
    session = box.ssh('for s in $(loginctl list-sessions --no-legend | awk "{print \\$1}"); do loginctl show-session $s -p Name -p Type -p Class -p Service -p State | paste -sd" "; done')
    print(session, flush=True)
    assert any('Name=you' in s and 'Type=wayland' in s and 'State=active' in s for s in session.splitlines()), 'logind does not know the session'

    # In a window of a desktop: here of the first AsciiWm, with a folder of its own.
    display = box.ssh(INSIDE + 'basename $(ls $XDG_RUNTIME_DIR/asciiwm/ipc-*.sock) .sock').removeprefix('ipc-')
    box.ssh(f'export XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY={display} XDG_DATA_HOME=$HOME/second; setsid asciiwm >~/second.log 2>&1 </dev/null &')
    second = f'export XDG_RUNTIME_DIR=/run/user/$(id -u); export ASCIIWM_SOCKET=$(ls $XDG_RUNTIME_DIR/asciiwm/ipc-*.sock | grep -v {display}.sock); asciiwm msg --json state'
    box.until(second + ' | grep -q asciiwm-bar', 'the bar of AsciiWm in a window', 120)
    time.sleep(5)
    box.picture('3-window')
    no_crash(box)

    # Logging out leads back to it, and in again.
    box.ssh(INSIDE + 'awm logout', check=False)
    box.until(f'! {SESSION}', 'logged out', 60)
    box.until(UP, 'the login screen is back', 60)
    time.sleep(5)
    box.type(PASSWORD + '\n')
    box.until(SESSION, 'logged in a second time', 90)

    no_crash(box)

    # The picture is broken: a text login takes its place.
    box.ssh('sudo mv /usr/local/lib/awm-login/awm-login /usr/local/lib/awm-login/awm-login.away')
    box.restart()
    box.until('pgrep -x agreety', 'the text login', 180)
    time.sleep(4)
    box.picture('4-text')
    box.type('you\n')
    time.sleep(3)
    box.type(PASSWORD + '\n')
    box.until('pgrep -u you -t tty1 bash', 'a shell after the text login', 60)
    time.sleep(1)
    box.picture('5-shell')
    box.ssh('sudo mv /usr/local/lib/awm-login/awm-login.away /usr/local/lib/awm-login/awm-login')

    # And back to the login screen from before.
    print(box.ssh('awm login off 2>&1'), flush=True)
    box.restart()
    box.until(f'[ $(basename $(readlink /etc/systemd/system/display-manager.service)) = {before} ] && systemctl is-active -q display-manager',
              f'{before} is back', 180)
    time.sleep(12)
    box.picture('6-before')
    assert box.ssh('systemctl is-active awm-login', check=False).returncode, 'ours still runs'


def no_crash(box):
    bad = box.ssh("sudo journalctl -k -b --no-pager -o cat | grep -E 'segfault|general protection|trap ' || true")
    assert not bad, 'something crashed:\n' + bad


def main():
    image, package, old, pictures = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3], Path(sys.argv[4]).resolve()
    pictures.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='awm-vm.') as tmp:
        box = Computer(Path(tmp), image, pictures)
        try:
            exercise(box, package, old)
            print(f'{image.name}: login screen OK')
        except BaseException:
            try:
                box.picture('failed')
                for command in ('systemctl --no-pager status awm-login display-manager', 'sudo journalctl -b --no-pager -o short-monotonic -t awm-login -t greetd -t desktop -u awm-login -n 80',
                                'sudo journalctl -b --no-pager -p warning -n 40', 'loginctl; ls -la /dev/dri; ls -la /etc/systemd/system/display-manager.service'):
                    print('$', command, '\n' + box.ssh(command, check=False, timeout=30).stdout, flush=True)
            except Exception as e:
                print('no report:', e)
            raise
        finally:
            box.qemu.kill()
            box.qemu.wait()


if __name__ == '__main__':
    main()
