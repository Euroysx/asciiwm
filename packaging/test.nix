# A whole NixOS in a virtual machine: log in to AsciiWm, use it, lock and open it.
{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "asciiwm";
  nodes.machine = { pkgs, ... }: {
    imports = [ module ];
    programs.asciiwm.enable = true;
    users.users.alice = { isNormalUser = true; uid = 1000; password = "open-sesame"; };
    services.greetd = {
      enable = true;
      settings.default_session = { command = "asciiwm --session"; user = "alice"; };
    };
    environment.systemPackages = [ pkgs.jq ];
    virtualisation = { memorySize = 3072; cores = 4; qemu.options = [ "-vga none" "-device virtio-gpu-pci,xres=1440,yres=900" ]; };
  };
  testScript = ''
    import json

    def alice(command):
        return f"su - alice -c 'export XDG_RUNTIME_DIR=/run/user/1000 AWM_ROOT=$HOME/.local/share/asciiwm ASCIIWM_SOCKET=$(ls /run/user/1000/asciiwm/ipc-*.sock) WAYLAND_DISPLAY=wayland-1 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; {command}'"

    def layers():
        return json.loads(machine.succeed(alice("asciiwm msg --json state")))["Ok"]["State"]["layers"]

    try:
        machine.wait_until_succeeds("ls /run/user/1000/asciiwm/ipc-*.sock", timeout=240)
        machine.wait_until_succeeds(alice("asciiwm msg --json state") + " | grep -q asciiwm-bar", timeout=120)
        machine.wait_until_succeeds(alice("asciiwm msg --json state") + " | grep -q asciiwm-dock", timeout=60)
        machine.sleep(5)
        print("layers:", layers())
        print(machine.succeed(alice("awm status")))
        assert "window manager" in machine.succeed(alice("awm status"))
        machine.succeed(alice("awm doctor"))
        assert "drawn by AsciiWm" in machine.succeed(alice("awm notices status"))
        machine.succeed(alice("awm notices test"))
        machine.sleep(2)
        assert "awm-notices" in layers(), layers()
        machine.succeed(alice("asciiwm msg action exec foot"))
        machine.wait_until_succeeds(alice("asciiwm msg --json state") + " | grep -q foot", timeout=30)
        machine.wait_until_succeeds("pgrep -x Xwayland", timeout=30)
        machine.screenshot("desktop")
        # Super + D opens the menu: this goes through the launcher, which looks for programs.
        machine.send_key("meta_l-d")
        machine.sleep(4)
        machine.screenshot("menu")
        machine.send_key("esc")
        # The lock screen takes a real password.
        machine.execute(alice("awm lock >/dev/null 2>&1 &"))
        machine.wait_until_succeeds("pgrep -x awm-lock", timeout=30)
        machine.sleep(3)
        machine.screenshot("locked")
        machine.send_chars("wrong\n")
        machine.sleep(5)
        machine.succeed("pgrep -x awm-lock")
        machine.send_chars("open-sesame\n")
        machine.wait_until_fails("pgrep -x awm-lock", timeout=30)
        machine.screenshot("open")
        # In a window of a desktop: here of the first AsciiWm, with a folder of its own.
        machine.execute(alice("env -u ASCIIWM_SOCKET -u AWM_ROOT XDG_DATA_HOME=/home/alice/second asciiwm >/tmp/second.log 2>&1 &"))
        machine.wait_until_succeeds("ls /run/user/1000/asciiwm/ipc-wayland-2.sock", timeout=120)
        second = alice("ASCIIWM_SOCKET=/run/user/1000/asciiwm/ipc-wayland-2.sock asciiwm msg --json state")
        machine.wait_until_succeeds(second + " | grep -q asciiwm-bar", timeout=120)
        machine.wait_until_succeeds(second + " | grep -q asciiwm-dock", timeout=60)
        machine.sleep(3)
        machine.screenshot("window")
    finally:
        print(machine.execute("journalctl -b --no-pager -o cat | grep -iE 'asciiwm|awm|traceback|error|python' | tail -60")[1])
    machine.fail("journalctl -b --no-pager | grep -q Traceback")
    machine.fail("grep Traceback /tmp/second.log")
  '';
}
