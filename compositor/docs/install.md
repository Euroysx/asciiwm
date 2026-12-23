# Install

Run `./setup.sh` in the top folder of this repository. It builds the compositor from
`compositor/`, installs it in `~/.local/share/infinitycastlewm` and adds the bar, tools and
scenes. The [main README](../../README.md) lists the packages it needs.

## Programs for the default keys

These are the keys the compositor uses without Castle's own settings file. They start these programs. Without a terminal and a launcher nothing can be
opened, so install at least the first two in each command below.

| Program                                | Use                                       |
| -------------------------------------- | ------------------------------------------------------------- |
| `foot`, or another terminal            | `Mod+Return` opens it                                         |
| `fuzzel`, or another launcher          | `Mod+D` opens it                                              |
| `swaylock`                             | `Mod+L` locks the screen                                      |
| `xwayland-satellite` (0.7 or newer)    | runs X11 apps                                                 |
| `grim`, `slurp`, `wl-clipboard`        | `Print` copies the screen, `Shift+Print` a region, `Ctrl+Print` the focused window |
| `brightnessctl`, `playerctl`           | brightness and media keys                                     |
| `wpctl`, part of WirePlumber           | volume keys; most distros have it already                     |
| `xdg-desktop-portal-wlr` and `-gtk`    | [screen sharing](screenshots.md#screen-sharing-and-recording), file dialogs |
| Adwaita fonts                          | the font of infinitycastlewm's own title bars; without them it takes another |

```bash
# Arch Linux
sudo pacman -S foot fuzzel swaylock xwayland-satellite grim slurp wl-clipboard brightnessctl playerctl xdg-desktop-portal-wlr xdg-desktop-portal-gtk adwaita-fonts

# Fedora
sudo dnf install foot fuzzel swaylock xwayland-satellite grim slurp wl-clipboard brightnessctl playerctl xdg-desktop-portal-wlr xdg-desktop-portal-gtk adwaita-sans-fonts

# Debian, Ubuntu
sudo apt install foot fuzzel swaylock grim slurp wl-clipboard brightnessctl playerctl xdg-desktop-portal-wlr xdg-desktop-portal-gtk
```

Debian and Ubuntu don't package `xwayland-satellite`. For X11 apps there, build it:

```bash
sudo apt install gcc pkg-config libxcb-cursor-dev libclang-dev xwayland
cargo install --locked --git https://github.com/Supreeeme/xwayland-satellite
sudo install ~/.cargo/bin/xwayland-satellite /usr/local/bin/
```

infinitycastlewm looks for a terminal in this order: `$TERMINAL`, foot, alacritty, ptyxis,
kitty, wezterm, gnome-terminal, konsole. For a launcher: `$LAUNCHER`, fuzzel,
wofi, rofi, bemenu-run, wmenu-run, tofi-drun, mew-run. To use another one, [change the key](bindings.md).
