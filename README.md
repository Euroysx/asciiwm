<div align="center">

# AsciiWm

**Your Linux desktop on an infinite canvas, drawn in characters. In a window of the desktop you already use, or as the window manager itself.**

[![ci](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml/badge.svg)](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-86e0d1)](LICENSE)
[![Arch Linux](https://img.shields.io/badge/tested%20on-Arch%20Linux-8fb8ff)](#install)
[![Root is optional](https://img.shields.io/badge/root-optional-ffc27a)](#install)

![A tour flying between four named places on the canvas](docs/media/tour.webp)

*Real apps, one take: filmed with `awm record --tour`.*

**[Play with the backgrounds in your browser](https://euroysx.github.io/asciiwm/)**

</div>

Zoom out and see everything you have open. Give each area a name you can read from far away. Press **Alt + T** and the camera flies you through it.

AsciiWm is a Wayland compositor with its own bar, tools, cards and moving scenes. `./setup.sh` asks how you want it:

1. **In a window** of your desktop (tested under Hyprland and Sway). Your own desktop, bar and shortcuts stay exactly as they are. AsciiWm's shortcuts use **Alt**.
2. **As the window manager**, like Hyprland, Sway or niri: you choose AsciiWm on the login screen. Its shortcuts use **Super**, and the key sheet, guide and menus say so.

- **Nothing to undo.** One folder, no root, no edits to your config. Only the window manager adds one file for the login screen, which asks for your password; `./uninstall.sh` takes it away again.
- **Real windows.** Browsers, terminals, editors and games run natively, not as screenshots.
- **Not a virtual machine and not a sandbox.** Apps run as you, at native speed.

## Scenes made of letters that watch your mouse

**[Try them in your browser](https://euroysx.github.io/asciiwm/)**: the same C code, compiled for the web, following your own mouse.

![Six scenes reacting to a moving mouse: an owl, a dragon, a skull, the word ASCII, an eye and a lighthouse](docs/media/mouse.webp)

There are 55. Each one is drawn live from characters: the owl and the skull look at the pointer, the dragon hunts it, the word breaks apart where you cut through it. Most go to sleep when you stop.

### Change the scene, keep your work

![Eight scenes changing behind an open editor and a clock](docs/media/change.webp)

**Alt + Shift + B** goes to the next one, `awm bg set owl` to the one you want. Windows stay where they are and the bar takes on the scene's colour.

### Not only the wallpaper

![A sign, title bars and terminals drawn with characters](docs/media/build.webp)

The bar, app menu, Mission Control, cards, sheets, signs, title bars and the mouse pointer are characters too. So is the empty background of every app, from the terminal to the browser, without touching its text or pictures. Settings has 28 pointers to pick from, or use any you have installed. The focused window has a double line: `+==[ flight.py ]====[x]`. The bar's gauges turn toward the mouse and its clock is brushed aside as you pass. Prefer it plain? Each part has a switch in Settings; title bars have `title_bar_style` in `config.toml`.

<details>
<summary>All the scenes in one picture</summary>

![A wall of scenes, all drawn in ASCII](docs/media/scenes.webp)

</details>

## Install

On Arch, CachyOS and friends:

```sh
sudo pacman -S --needed base-devel git curl libarchive rust pkgconf util-linux \
  libdisplay-info mesa seatd systemd-libs libinput libxkbcommon libdrm wayland \
  python python-gobject python-cairo gtk4 gtk4-layer-shell dbus wl-clipboard \
  fuzzel foot libnotify ttf-dejavu wayland-protocols json-c grim ffmpeg

git clone https://github.com/Euroysx/asciiwm
cd asciiwm
./setup.sh
~/.local/share/asciiwm/start
```

The first run compiles the compositor, so give it a few minutes and 4 GiB of disk. `./setup.sh --check` tells you what is missing without changing anything. `--window` or `--session` answers the question beforehand, and running it again changes your mind. For X11 apps add `xorg-xwayland xwayland-satellite`.

Remove it with `./uninstall.sh`. Other distributions work if they have the same libraries, but are not tested: see [what you need](#other-distributions).

## First five minutes

These are the shortcuts in a window. As the window manager, read **Super** for **Alt**.

| Press | |
| --- | --- |
| **Alt + D** | find and open anything |
| **Alt + Enter** | terminal |
| **Alt + wheel**, **Alt + Ctrl + drag** | zoom, move around |
| **Alt + W** / **Alt + 0** | see everything / back to 100% |
| **Alt + X** | fly to the window under your pointer |
| **Alt + C** | centre the window; tap C twice to maximize it, twice again to go back |
| **Alt + N** | name this place |
| **Alt + T** | take the tour, press again to stop |
| **Alt + Shift + J** | Mission Control |
| **Alt + Shift + R** | film the canvas, press again to save |
| **Alt + Shift + B** | next scene |
| **Alt + /** | every other shortcut |

## What is in it

### Places you can read from orbit

![Four named places on one canvas](docs/media/overview.webp)

Signs lie on the canvas floor like town names on a map. Click one and you fly there with everything around it in view. They remember where you put them.

### A camera that flies

Tours follow the [van Wijk and Nuij](https://doi.org/10.1109/INFVIS.2003.1249004) path: pull back, travel, dive in, at a pace that looks constant. Every long jump inside the compositor starts softly too. Going from 10% to 100% used to magnify the picture 4.7 times in its first frame; now it is 1.06.

### One box for everything

![The app menu with apps, a card and shortcuts in one list](docs/media/menu.webp)

**Alt + D**, then type. It finds apps, open windows, cards, scenes and every shortcut, with its key beside it, and Enter opens it, goes there or runs it. Type `(12.5+7)*4` and it is a calculator.

### Mission Control, settings and cards

| | |
| --- | --- |
| ![Mission Control with previews](docs/media/mission.webp) | ![Settings with a picture of every scene](docs/media/settings.webp) |
| **Mission Control.** Every window as a picture made of characters. It clears under the mouse, so you can read what is there. One letter or click flies you to it. | **Settings.** Everything applies at once, is checked before saving, and survives updates. |
| ![Todo, focus timer and calendar cards](docs/media/plan.webp) | ![An editor and two terminals](docs/media/build.webp) |
| **Cards.** Todo, notes, focus timer, calendar, weather, Wi-Fi, Bluetooth, mixer, OCR, colour picker, processes and more: **Alt + Shift + I**. | **Your apps.** Layouts and views saved by name, scratchpads, tidy-up with `awm arrange`. |

The [guide](docs/GUIDE.md) covers every tool, what each one reads, and what it never touches.

## Script it

```sh
awm sign RESEARCH            # name the place you are looking at
awm layout save monday       # remember which windows go where
awm tour signs --loop        # a slow show for a second monitor
awm record demo.gif --tour   # a film for your own README
awm fit firefox              # fly to a window by name
awm fetch                    # this computer on one card
```

## Its own fetch

![Four cards: Arch, Debian, Fedora and Alpine, each spelled in big letters in its own colour](docs/media/fetch.webp)

`awmfetch` spells any distribution in big letters, in that distribution's colour. It is one shell script with nothing to build, and works without the rest of AsciiWm:

```sh
mkdir -p ~/.local/bin
curl -fsSL https://raw.githubusercontent.com/Euroysx/asciiwm/main/bin/awmfetch -o ~/.local/bin/awmfetch
chmod +x ~/.local/bin/awmfetch
```

`awmfetch --word HELLO` writes what you like. `awmfetch --help` has the rest.

## How it holds up

- Every push builds the whole thing from source on a clean Arch system, then drives a private desktop with a virtual mouse: it opens cards, drags signs, flies tours and checks what the compositor really did. The same job runs weekly, because Arch moves.
- The compositor's source is in this repository. The Rust libraries and toolchain packages it needs are checksum-verified before they are used, and the build is offline after that download.
- If a system update breaks the compositor's libraries, running `./setup.sh` again notices and rebuilds it.

Limits worth knowing: x86-64 only, Wayland hosts only, one canvas at a time, and an animated scene costs some CPU while the pointer moves.

## Other distributions

You need Bash, GNU coreutils, `flock`, a C toolchain, pkg-config, patch, curl, bsdtar, Rust 1.88+ with Cargo, and development packages for libdisplay-info, GBM, seat, udev, libinput, xkbcommon and Wayland. To run it: a Linux with pidfd, system Python 3.11+, GTK 4.12+, PyGObject with Cairo, gtk4-layer-shell with introspection, dbus-daemon, wl-clipboard, foot and fuzzel. A report that it works, or how it fails, is a very welcome [issue](https://github.com/Euroysx/asciiwm/issues).

## Contributing

Scenes are the easiest way in: one C function that fills a grid of characters. See [CONTRIBUTING](CONTRIBUTING.md).

## Credits

The compositor in [compositor/](compositor) is a fork of [driftwm](https://github.com/malbiruk/driftwm) 0.24.0 by Klim Kostiuk and contributors, built on [Smithay](https://github.com/Smithay/smithay). The infinite canvas is their idea and mostly their code; star that too. The fork changes how it runs inside another desktop and how the camera flies. The bar, tools, cards and scenes were made for this project.

GPL-3.0-or-later, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
