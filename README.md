<div align="center">

# AsciiWm

**Your Linux desktop on an infinite canvas, drawn in characters. In a window of the desktop you already use, or as the window manager itself.**

[![ci](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml/badge.svg)](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-86e0d1)](LICENSE)
[![distributions](https://github.com/Euroysx/asciiwm/actions/workflows/distros.yml/badge.svg)](#what-it-runs-on)
[![Root is optional](https://img.shields.io/badge/root-optional-ffc27a)](#install)

![A tour flying between four named places on the canvas](docs/media/tour.webp)

*Real apps, one take: filmed with `awm record --tour`.*

**[Play with the backgrounds in your browser](https://euroysx.github.io/asciiwm/)**

</div>

Zoom out and see everything you have open. Give each area a name you can read from far away. Press **Alt + T** and the camera flies you through it.

AsciiWm is a Wayland compositor with its own bar, tools, cards and moving scenes. `./setup.sh` asks how you want it:

1. **In a window** of your desktop (tested under Hyprland and Sway). Your own desktop, bar and shortcuts stay exactly as they are. AsciiWm's shortcuts use **Alt**.
2. **As the window manager**, like Hyprland, Sway or niri: you choose AsciiWm on the login screen. Its shortcuts use **Super**, and the key sheet, guide and menus say so.

- **Nothing to undo.** One folder, no edits to your config, root only if packages are missing. Only the window manager adds one file for the login screen, which asks for your password; `./uninstall.sh` takes it away again.
- **Real windows.** Browsers, terminals, editors and games run natively, not as screenshots.
- **Not a virtual machine and not a sandbox.** Apps run as you, at native speed.

## Scenes made of letters that watch your mouse

**[Try them in your browser](https://euroysx.github.io/asciiwm/)**: the same C code, compiled for the web, following your own mouse.

![Six scenes reacting to a moving mouse: a monster over a city, a dragon, two fighters pushing beams at each other, koi in a pond, jellyfish and an owl](docs/media/mouse.webp)

Each one is drawn live from characters. The monster goes for your helicopter, the dragon hunts the pointer, the koi come to look, and you decide who wins the beam struggle. Most go to sleep when you stop.

### Change the scene, keep your work

![Eight scenes changing behind an open editor and a clock](docs/media/change.webp)

**Alt + Shift + B** goes to the next one, `awm bg set owl` to the one you want. Windows stay where they are and the bar takes on the scene's colour.

### Not only the wallpaper

![The mouse passes along the status bar and over two title bars, whose characters swell and glow under it](docs/media/bar.webp)

The bar, app menu, Mission Control, cards, sheets, signs, title bars and the mouse pointer are characters too. The bar's gauges turn toward the mouse, its clock is brushed aside as you pass, and title bars swell where you touch them. Even the empty background of every app has characters, from the terminal to the browser, without touching its text or pictures.

Prefer it plain? Each part has a switch in Settings; title bars have `title_bar_style` in `config.toml`.

<details>
<summary>All the scenes in one picture</summary>

![A wall of scenes, all drawn in ASCII](docs/media/scenes.webp)

</details>

## Install

```sh
git clone https://github.com/Euroysx/asciiwm
cd asciiwm
./setup.sh
```

![The installer: a banner, a checklist and a progress bar, all drawn with characters](docs/media/install.webp)

*A real installation into an empty home folder. The compiling is sped up.*

`setup.sh` looks at what your PC has, shows the exact command for what is missing, and asks before it runs it. Then it builds the compositor from source: a few minutes on a fast PC, longer on an old one, and 4 GiB of disk. At the end it says how to start: `~/.local/share/asciiwm/start` opens AsciiWm in a window. If your distribution's Rust is too old, it uses the official one for the build only, without installing it.

| | |
| --- | --- |
| `./setup.sh --check` | only say what is missing |
| `./setup.sh --window` or `--session` | answer the question beforehand; run it again to change your mind |
| `./setup.sh --yes` | install missing packages without asking |
| `./uninstall.sh` | remove it |

### What it runs on

[Automatic](https://github.com/Euroysx/asciiwm/actions/workflows/distros.yml) [tests](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml) install AsciiWm from nothing in a container of each of these, start it, use it and remove it again:

| Distribution | Processor |
| --- | --- |
| Arch Linux | x86-64 |
| Debian 13 | x86-64, ARM 64 |
| Ubuntu 26.04 | x86-64 |
| Fedora | x86-64 |
| openSUSE Tumbleweed | x86-64 |
| Void Linux | x86-64 |
| Alpine edge (musl) | x86-64 |

Distributions based on these use the same packages. Ubuntu 24.04 is too old: it has no gtk4-layer-shell. Something else? See [what you need](#other-distributions).

### Old PC, new PC

- **No graphics card needed.** Without one it draws with the processor, and leaves out the characters behind apps, which cost the most there.
- **Any refresh rate.** The canvas follows the monitor it is on, and notices when you move it to another.
- **Scenes adapt.** When a scene cannot keep up it draws with less detail instead of stuttering. `awm bg detail light` keeps it that way, `full` never does it.
- **Quiet when you are.** With a still scene and nothing moving, it draws no frames.

Measured with four terminals open, while flying around the canvas over a moving scene:

| | Screen | Frames per second | Processor, of one core |
| --- | --- | --- | --- |
| No graphics card, 2 cores | 1366x768, 60 Hz | 62 | 90% |
| No graphics card, 2 cores | 1920x1080, 60 Hz | 50 | 123% |
| Built-in Intel graphics | 1920x1080, 240 Hz | 233 | 17% |
| Built-in Intel graphics | 3840x2160, 144 Hz | 153 | 13% |

These are from one PC (i7-13620H), limited to two cores for the first two rows. The screens are virtual, so a few frames over the rate are normal. `tests/headless/pace.py` measures yours.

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

- Every push builds the whole thing from source on a clean Arch system, then drives a private desktop with a virtual mouse: it opens cards, drags signs, flies tours and checks what the compositor really did.
- The [other distributions](#what-it-runs-on) are tested on every change to the code, and weekly, because they move.
- The compositor's source is in this repository. The Rust libraries and toolchain it downloads are checksum-verified before they are used, and the build is offline after that.
- If a system update breaks the compositor's libraries, running `./setup.sh` again notices and rebuilds it.

Limits worth knowing: 64-bit x86 or ARM only, Wayland hosts only, one canvas at a time, and an animated scene costs some CPU while the pointer moves. The automatic tests have no graphics card, and the only real one it was measured on is Intel's built-in graphics. If it misbehaves on NVIDIA, AMD or a small board, please open an [issue](https://github.com/Euroysx/asciiwm/issues).

## Other distributions

To build it: Bash, GNU coreutils, `flock`, a C toolchain, pkg-config, patch, curl, bsdtar, and development packages for libdisplay-info, GBM, seat, udev, libinput, xkbcommon and Wayland. Rust 1.88+ is downloaded if you have none.

To run it: a Linux with pidfd, system Python 3.11+, GTK 4.12+, PyGObject with Cairo, gtk4-layer-shell with introspection, dbus-daemon, wl-clipboard, foot and fuzzel. For X11 apps also Xwayland and xwayland-satellite, which Debian and Ubuntu do not package.

`lib/deps.sh` holds the package names; to add a distribution, add its list there.

## Contributing

Scenes are the easiest way in: one C function that fills a grid of characters. See [CONTRIBUTING](CONTRIBUTING.md).

## Credits

The compositor in [compositor/](compositor) is a fork of [driftwm](https://github.com/malbiruk/driftwm) 0.24.0 by Klim Kostiuk and contributors, built on [Smithay](https://github.com/Smithay/smithay). The infinite canvas is their idea and mostly their code; star that too. The fork changes how it runs inside another desktop and how the camera flies. The bar, tools, cards and scenes were made for this project.

GPL-3.0-or-later, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
