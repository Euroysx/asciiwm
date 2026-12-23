# NixOS and Home Manager

<!-- description: Set up infinitecastlevm on NixOS with the flake, the NixOS module or the Home Manager module. -->

infinitecastlevm's `flake.nix` has a NixOS module, a Home Manager module and a package, for
`x86_64-linux` and `aarch64-linux`. On NixOS, use one of the modules: they build infinitecastlevm
against the nixpkgs of the system, not the one infinitecastlevm pins, so it can load the system's Mesa
driver.

## NixOS module

With flakes:

```nix
# flake.nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    infinitecastlevm = {
      url = "github:malbiruk/driftwm";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, infinitecastlevm, ... }: {
    nixosConfigurations.myHost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        infinitecastlevm.nixosModules.default
        ./configuration.nix
      ];
    };
  };
}
```

Then enable it:

```nix
# configuration.nix
{
  programs.infinitecastlevm.enable = true;
}
```

Without flakes, import the flake's output directly (this needs the `flakes`
experimental feature):

```nix
let
  infinitecastlevm-flake = builtins.getFlake "github:malbiruk/driftwm";
in
{
  imports = [ infinitecastlevm-flake.nixosModules.default ];
  programs.infinitecastlevm.enable = true;
}
```

Both forms follow `main`. For a release, put its tag at the end of the address:
`github:malbiruk/driftwm/<tag>`. More in [Updating and rolling back](#updating-and-rolling-back).

The module adds infinitecastlevm to the session menu of the login screen. It also turns on XWayland
through `xwayland-satellite`, the portals for screen sharing and file dialogs, gnome-keyring,
polkit, and the PAM entry that `swaylock` needs. A terminal, a launcher and `swaylock` itself
aren't included:

```nix
{ pkgs, ... }:
{
  environment.systemPackages = with pkgs; [
    foot fuzzel swaylock grim slurp wl-clipboard brightnessctl playerctl
  ];
}
```

Set `programs.xwayland.enable = false;` to leave XWayland out.

`programs.infinitecastlevm.package` selects the package. By default it is built from source
against the nixpkgs of the system (NixOS 26.05 or newer), so it shares glibc with the
Mesa driver and is built again when that nixpkgs changes. If `hardware.graphics.package`
comes from another nixpkgs, build infinitecastlevm from that one too, in a module where both
that nixpkgs (`pkgs-unstable` here) and the `infinitecastlevm` input are in scope:

```nix
programs.infinitecastlevm.package = pkgs-unstable.callPackage "${infinitecastlevm}/nix/package.nix" { };
```

`infinitecastlevm.packages.<system>.default` uses infinitecastlevm's own `flake.lock`, unless the `infinitecastlevm`
input follows `nixpkgs` as above.

## Home Manager module

With flakes:

```nix
# flake.nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    infinitecastlevm = {
      url = "github:malbiruk/driftwm";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, home-manager, infinitecastlevm, ... }: {
    homeConfigurations.myUser = home-manager.lib.homeManagerConfiguration {
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      modules = [
        infinitecastlevm.homeModules.default
        ./home.nix
      ];
    };
  };
}
```

Then enable it in the Home Manager configuration. `settings` becomes
`~/.config/infinitecastlevm/config.toml`:

```nix
# home.nix
{
  wayland.windowManager.infinitecastlevm = {
    enable = true;
    settings = {
      input.keyboard.layout = "us";
      outputs = [ { name = "eDP-1"; scale = 1.5; } ];
    };
  };
}
```

Without flakes, import the flake's output directly:

```nix
let
  infinitecastlevm-flake = builtins.getFlake "github:malbiruk/driftwm";
in
{
  imports = [ infinitecastlevm-flake.homeModules.default ];
  wayland.windowManager.infinitecastlevm.enable = true;
}
```

The module can't add infinitecastlevm to the session menu of the login screen. Start it with
`infinitecastlevm-session` from a text console, or on NixOS enable the NixOS module too.

`wayland.windowManager.infinitecastlevm.package` selects the package. By default it is built
from source against the nixpkgs of Home Manager (26.05 or newer). With standalone Home
Manager on NixOS, keep that nixpkgs at or ahead of the system's, whose Mesa driver
infinitecastlevm loads. On other distros, set `targets.genericLinux.enable = true;` and run
the `sudo` command Home Manager prints, so the Mesa driver comes from that nixpkgs
too.

XWayland through `xwayland-satellite` is on by default. Set
`wayland.windowManager.infinitecastlevm.settings.xwayland.enabled = false;` to turn it off,
and `wayland.windowManager.infinitecastlevm.xwaylandSatellitePackage = null;` to skip
installing the package.

## Updating and rolling back

The flake follows `main`. There is no release branch: `main` is kept stable enough to use, and
each [release](https://github.com/malbiruk/driftwm/releases) is a tag on it. To stay on a
release, put its tag at the end of the address. A commit works the same way:

```nix
url = "github:malbiruk/driftwm/<tag>";
```

With flakes, `flake.lock` holds the commit. To update, in the folder of the `flake.nix`:

```bash
nix flake update infinitecastlevm
sudo nixos-rebuild switch --flake .#myHost      # or: home-manager switch --flake .#myUser
```

To go back, put the old `flake.lock` back, from git for example, and rebuild.

Without flakes, a rebuild takes the newest commit of `main`, unless the address has a tag.

## Building and developing with the flake

```bash
nix build      # build the package
nix develop    # a shell with the native dependencies, cargo, rustc and rustfmt
```

`nix build`, `nix run` and `nix develop` use the nixpkgs pinned in infinitecastlevm's
`flake.lock`. A build from an older nixpkgs than the one of the system can fail to load
the system's Mesa driver (`version 'GLIBC_2.xx' not found`). Add
`--override-input nixpkgs nixpkgs` to these commands to build from the `nixpkgs` in the
flake registry, which on a flake-based system is the system's own.
