# DriftVM Dotfile

Run [DriftWM](https://github.com/malbiruk/driftwm) 0.23.0 as a zoomable workspace in a Wayland window. The default setup does not replace the desktop, install a display manager, edit shell startup files, or bind global keys. It is not a VM or a security sandbox. Apps run as your user.

## Install

Target: **x86-64 Arch Linux / CachyOS**, with a working Wayland desktop and graphics drivers. Tested on CachyOS using an empty home and a private headless Sway session. Not tested on a bare OS image or on every distro. Allow 4 GiB for the build and an internet connection for the first run.

On a current Arch-based system, install prerequisites with the system package manager:

```sh
sudo pacman -S --needed base-devel git curl libarchive rust pkgconf util-linux \
  libdisplay-info mesa seatd systemd-libs libinput libxkbcommon libdrm wayland \
  python python-gobject python-cairo gtk4 gtk4-layer-shell dbus wl-clipboard \
  fuzzel foot libnotify ttf-dejavu
```

For X11 apps also install `xorg-xwayland xwayland-satellite`. If Xwayland is present but the satellite is missing, setup can extract the satellite from the Arch package. Use a compatible installed Rust toolchain instead of the `rust` package if you already use rustup.

Get the code (the repo is public), then, as a **normal user**:

```sh
git clone https://github.com/Euroysx/driftvm-dotfile
cd driftvm-dotfile
./setup.sh --check
./setup.sh
root="${XDG_DATA_HOME:-$HOME/.local/share}/drift-canvas"
"$root/start"
```

Leave the launcher running. From a second terminal, `"${XDG_DATA_HOME:-$HOME/.local/share}/drift-canvas/drift" doctor` checks the installed config and reports the running display. `./verify.sh` checks installed files against the checkout. Inside a terminal opened with Alt+Enter, use `drift` and `driftw` directly. `drift apps` shows which optional programs are available. Install Dolphin, Firefox, GNOME Text Editor or a VS Code variant for their shortcuts; if missing, the launcher tries alternatives or opens the app picker.

Other Linux distributions are experimental. You need Bash, GNU coreutils, `flock`, a C toolchain, pkg-config, patch, curl, bsdtar, Rust 1.88+ with Cargo, and development packages for libdisplay-info, GBM, seat, udev, libinput, xkbcommon and Wayland. Runtime: modern Linux with pidfd and /proc, system Python 3.11+, GTK 4.12+, PyGObject with Cairo integration, gtk4-layer-shell with introspection bindings, dbus-daemon, wl-clipboard, foot and fuzzel. Run `./setup.sh --check` before building. No X11-only host support.

## Long-running apps

`DRIFT_PROTECT` takes a comma-separated list of app IDs that Drift must never move,
cover or close: `DRIFT_PROTECT=terminal64.exe,mybank ./setup.sh`. It is empty by
default, so nothing is special-cased for anyone.

## Controls and privacy

- Move the pointer onto a window to type in it without clicking or raising it.
- Alt+/ opens the keyboard sheet. Alt+D launches apps; Alt+Enter opens a terminal.
- **Alt + J** opens Window Jump. Press a tile letter or click to fit that exact app, including off-screen windows. Left/right changes pages. Esc cancels without moving the view. Tab requests temporary thumbnails for this page only (no files or clipboard). **Alt + Shift + J** opens Mission Control: the same overview full-screen with live thumbnails always on; click to fit, Esc to close. **Alt + Shift + T / C / F / N** summon or hide a scratchpad (terminal, calculator, files, notes) — the app stays running when hidden, and reappears centred where you are looking. Also in `driftw pick` and `driftw toggle jump`.
- Alt+X flies the view onto the window you are on in one smooth camera+zoom move; press it again and nothing changes.
- Moving the pointer never moves the canvas; pan with Alt+Ctrl+drag or Alt+Shift+arrows. `drift pan off` forces that even if Alt+Z toggled edge glide on. Alt+W fits the windows; Alt+9, Alt+8 and Alt+0 set 25%, 10% and 100%. At 10% and above, clicks go directly to apps, including at the 10% and 25% presets. Below 10%, clicks navigate instead. Use Alt+0 for small buttons and menus.
- Alt+Shift+S snips a region, Alt+Shift+P captures the canvas, Alt+Shift+G browses recent captures, Alt+Shift+B cycles the background. Both capture shortcuts save private PNGs in the Pictures `Screenshots` folder and copy to **both** the desktop and Drift clipboards. Clipboard managers may retain copies. For file only, run `drift snip --no-copy`. Escape cancels selection.
- **Alt + Shift + I** opens the widget picker. Open widgets appear first with **● OPEN**. Click a row or press Enter to toggle it. The small pinned clock (`hud`), canvas clock (`clock`) and dock (`dock`) are independent. **Alt + I** toggles the pinned clock and dock as a pair.
- **Alt + `** shows or hides the status bar: zoom ring and live radar (click to fly, scroll to zoom), the focused window with an icon per open window, then media, CPU, memory, volume, battery, background, clock and settings. The accent follows the background.
- The settings panel (the bar's gear, or `driftw toggle settings`) has five pages. *Look*: background pictures and window frames. *Control*: flight speed, effects, zoom step, volume, brightness, power mode, hover focus and edge pan. *Widgets*: every widget as an on/off button and the scratchpads. *Bar*: which parts the bar shows. *System*: health check, settings backup and restore, and start-up. Changes are checked before they are saved and survive a re-install; `./install.sh --force` restores the shipped values.
- Everyday tools, from that panel or **Alt + Shift + I**: *Processes*, *Places and layouts* (never moves or starts `.exe` windows, or apps listed in `DRIFT_PROTECT`), *Watch* (your own status commands from `~/.config/drift/watch.json`), *Colours* (HEX, RGB, MQL5) and *Updates*.
- Connections: *Wi-Fi* (join, leave; passwords are piped to NetworkManager, never put on a command line), *Bluetooth* (needs `bluetoothctl`), *Weather* (open-meteo.com, only after you type a city) and a *Risk calculator* for lot sizes. The bar shows Wi-Fi, Bluetooth, network speed, weather, waiting updates and a keep-awake button, and drops the least important parts on a narrow screen.
- While the bar runs, open widgets and the **Alt + 1** to **4** places are remembered and return when Drift starts again.
- `quick` controls system audio and brightness (`wpctl`, `brightnessctl`); `media` controls Spotify and other MPRIS players (`playerctl`); `radar` finds windows by app, title or ID. `thermal` shows temperatures, GPU use (`nvidia-smi`) and battery health. These tools are optional: unsupported readings stay unavailable. Only the open cards poll, and audio and display controls affect the whole desktop.
- `clipboard` searches existing cliphist previews. Click a result to copy it into Drift. Stars are kept in memory until you close the card. No new clipboard watcher is started.
- `ocr` and `pin`: click **Select region**, drag, then release. OCR uses local Tesseract with English data. Check the editable text before copying. Pin keeps a screenshot above the canvas; Alt+P toggles pinning. No permanent file or automatic copy. Clipboard managers can retain explicit copies.
- `shelf` holds local file references: drop files or enter a full path, then drag names into another app. Closing clears the list, never the files.
- `network` starts paused. Router checks the local gateway; Internet pings Cloudflare (1.1.1.1) every two seconds until paused or closed. Missing ICMP replies do not necessarily mean a lost connection. Requires `ip` and `ping`.
- `mixer` adjusts individual audio streams with `pactl`. `services` shows local systemd units (user/system) and optional Docker containers, read-only. No remote Docker contexts or elevation.
- Try `calendar` (days until a date), `calc` (decimal arithmetic and percentages), `stopwatch` (laps and splits) or `world` (compare time zones). None starts automatically. From a shell inside Drift, run `driftw pick` or `driftw toggle calc`.
- `driftw list` shows widgets. Try `driftw open map`, `driftw map off`, or `drift bg set eye`. Press `Alt + Shift + B` to cycle through the pointer-reactive backgrounds: `eye`, `skull`, `ink`, `matrix`, `torii`, `peaks`, `knot`, `blackhole`, `whale`, `wheat`, `forest`, `swarm`, `city`, `dragon`, `kraken`, `spider`, `dungeon`, `lighthouse`, `gears`, `harp`, `letters`, `ufo`, `sakura`, `owl`, `astronaut`, `tornado`, `fireworks`, `silk`, `train`, `kaiju`, `bamboo`, `puppet`, `snowglobe`, `pyramids`, `dandelion`, `carousel`, `koi`, `plasma`, `frost`, `fox`, `pinball`, all drawn in ASCII. Use `drift bg list` for all presets. `drift bg set eye` selects a cursor-following red ASCII eye (`drift bg` shows status). The skull watches the cursor, ink is stirred by it, code rain parts around it, it carries the moon over a torii gate, steers a flight over the peaks, and spins a knot; it also tilts a black hole, leads a whale and a flock of starlings, blows through wheat, lights a forest and wakes a rainy city. Or steer a submarine past a kraken, lure a dragon, shake a spider's web, walk a dungeon, aim a lighthouse, drive gears, strum a harp and scatter a word made of letters. Beam up cows, blow cherry petals, stare down an owl, tug an astronaut, drag a tornado, set off fireworks, whip a silk curtain or drive a night train. Provoke a kaiju, slice bamboo, dance a puppet, shake a snow globe, drag the sun over the pyramids, blow a dandelion, spin a carousel or feed the koi. Draw arcs inside a plasma globe, wipe a frosted window, lead an origami fox with a butterfly, or play pinball with the cursor as a bumper and an upward flick for the flippers. Each falls back to a still if cc, pkg-config, wayland-scanner, wayland-protocols, cairo, json-c or wayland-client are missing when installing. Switching away stops the tracker.

This repository contains templates, scripts, widgets, build patches, tests and license text. It ships no compiled compositor, personal profiles, screenshots or logs. Build inputs come from GitHub at the pinned revision in `setup.sh`; source and vendor checksums are checked before extraction. Arch fallback packages are checked against local pacman metadata. Cargo builds offline after download. Keep build caches private and never use an untrusted cache. App profiles, captures, local state and generated files belong outside the checkout. Do not upload your installation directory.

## Updates and removal

Close Drift after saving work. Re-run `./setup.sh` for script/config updates, or `./setup.sh --rebuild` for changed patches. Setup retains the background section and saves the previous generated config as `config.toml.previous` when replaced. Back up custom edits first. `--prefix /absolute/empty/path` chooses a standalone install; use the same prefix with uninstall. Paths must be canonical and free of spaces. `--cache` must be a separate dedicated directory. Default cache: `${XDG_CACHE_HOME:-$HOME/.cache}/drift-setup-build`.

```sh
./uninstall.sh --check
./uninstall.sh
```

Removal moves the managed directory into a private sibling backup, leaving app profiles recoverable. It does not erase screenshots, state or the build cache.

### Optional Hyprland integration

Only for an existing compatible Lua Hyprland + Quickshell profile with a 44-pixel top bar, systemd user session, `luac`, `qs`, `hyprshot`, `slurp`, and `~/.config/hypr/custom/keybinds.lua` already loaded. Review `hypr/99-driftwm.lua` first: it expects `terminal`, `fileManager`, `browser`, `codeEditor`, `textEditor` and the Quickshell actions in that file. It replaces several global shortcuts with context-aware routes and adds Ctrl+Super+D. Not for stock Hyprland or a fresh desktop. Use `./setup.sh --hypr --check`, then `./setup.sh --hypr` only on a matching system. This mode uses `~/.local/share/driftwm-hypr` and `~/.local/bin`; check removal with `./uninstall.sh --hypr --check` before `./uninstall.sh --hypr`. Do not run both modes together.

## Tests

```sh
/usr/bin/python3 -m unittest discover -s tests
lua tests/snip_route.lua
# Also needs Sway, wayland-scanner and Wayland client headers:
/usr/bin/python3 tests/headless/check.py --startup "$root/driftwm"
/usr/bin/python3 tests/headless/check.py --hover "$root/driftwm"  # requires foot
/usr/bin/python3 tests/headless/check.py "$root/driftwm"
```

Headless checks use a temporary home and verify the private compositor socket owners before sending virtual input. They disable Xwayland and do not test the optional live Hyprland integration.

GPL-3.0-or-later; see LICENSE. Upstream DriftWM is by Klim Kostiuk. The nested backend and pointer changes are shipped as local patches.
