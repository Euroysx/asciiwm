<div align="center">

# AsciiWm

**Your Linux desktop on an infinite canvas, drawn in characters.<br>And something behind your windows can see your mouse.**

[![A camera flies between four named places on the desktop while a dragon, a titan, koi, a kraken and an eye take turns behind the windows](docs/media/hero.webp)](https://euroysx.github.io/asciiwm/)

*One take, real windows. Everything behind them is made of letters.*

### [▶ Fly around it in your browser](https://euroysx.github.io/asciiwm/)

[Install](#install) · [Creatures](#scenes-made-of-letters-that-watch-your-mouse) · [First five minutes](#first-five-minutes) · [Guide](docs/GUIDE.md)

[![ci](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml/badge.svg)](https://github.com/Euroysx/asciiwm/actions/workflows/ci.yml)
[![distributions](https://github.com/Euroysx/asciiwm/actions/workflows/distros.yml/badge.svg)](#what-it-runs-on)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-86e0d1)](LICENSE)
[![Join the AsciiWm Discord](https://img.shields.io/badge/Discord-Join%20us-5865F2?logo=discord&logoColor=white)](https://discord.gg/n373Fsc4sZ)

</div>

Your screen is a window onto a desktop without edges. Put work where you can find it again, give each place a name you can read from far away, zoom out to see it all, and press one key to fly through it.

- **Real windows.** Browsers, terminals, editors and games run natively, at full speed. It is a Wayland compositor, not a virtual machine.
- **Your way in.** Open it [in a window](#install) of the desktop you have, or choose it on the login screen like Hyprland, Sway or niri.
- **Nothing to undo.** One folder, no edits to your config, and `./uninstall.sh` takes it away again.
- **Your language.** English, French, Russian, Arabic, Chinese or Japanese, switched at once in every open window.
- **Old PCs welcome.** It runs [without a graphics card](#old-pc-new-pc), and draws nothing while nothing moves.

## Scenes made of letters that watch your mouse

These are not videos. Each one is a small C program that draws itself from characters, live, and knows where your pointer is. **Click one to play with it in your browser**: it is the same code.

<table>
<tr>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#whale"><img src="docs/media/scenes/whale.webp" width="100%" alt="A whale turning toward a light"></a><br><b>whale</b> follows the light you carry, and has to swim wide to turn.</td>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#dragon"><img src="docs/media/scenes/dragon.webp" width="100%" alt="A dragon chasing a burning pearl under the moon"></a><br><b>dragon</b> hunts the burning pearl. You are the pearl.</td>
</tr>
<tr>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#spider"><img src="docs/media/scenes/spider.webp" width="100%" alt="A spider crossing its web toward the pointer"></a><br><b>spider</b> feels every touch of the web, and comes to look.</td>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#ufo"><img src="docs/media/scenes/ufo.webp" width="100%" alt="A flying saucer lifting a cow with its beam"></a><br><b>ufo</b> is yours to fly. Park the beam over a cow.</td>
</tr>
<tr>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#koi"><img src="docs/media/scenes/koi.webp" width="100%" alt="Koi swimming toward ripples in a pond"></a><br><b>koi</b> come to the ripples. They think you have food.</td>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#matrix"><img src="docs/media/scenes/matrix.webp" width="100%" alt="Green rain bending around the pointer"></a><br><b>matrix</b> has to flow around you.</td>
</tr>
<tr>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#eye"><img src="docs/media/scenes/eye.webp" width="100%" alt="A red eye following the pointer"></a><br><b>eye</b> watches you. Only you.</td>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#kraken"><img src="docs/media/scenes/kraken.webp" width="100%" alt="Tentacles reaching for a small submarine"></a><br><b>kraken</b> reaches for the little submarine. Guess who steers it.</td>
</tr>
<tr>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#titan"><img src="docs/media/scenes/titan.webp" width="100%" alt="A giant looking over a wall, his eyes on the pointer"></a><br><b>titan</b> looks over the wall. His eyes never leave you.</td>
<td width="50%" valign="top"><a href="https://euroysx.github.io/asciiwm/#angler"><img src="docs/media/scenes/angler.webp" width="100%" alt="An anglerfish lit only by the light on its line"></a><br><b>angler</b> comes closer when you hold still. You are the light on its line.</td>
</tr>
</table>

Most go to sleep when you stop moving. There are many more:

<details>
<summary><b>The rest of them, in one picture</b></summary>

![A wall of scenes, all drawn in ASCII](docs/media/scenes.webp)

</details>

### Change the scene, keep your work

![Eight scenes changing behind an open editor and a clock](docs/media/change.webp)

**Alt + Shift + B** goes to the next one, `awm bg set titan` to the one you want. Windows stay where they are and the bar takes on the scene's colour.

### It watches while you are away

![The screen locks over open windows. A titan follows the mouse, looks down while a password is typed, and the box shakes at the wrong one](docs/media/lock.webp)

The lock screen is made of characters too. Whoever lives behind your windows follows the mouse there, and looks at the box while you type. **Super + L** locks, and so does sleep. The password is checked by your system's own login rules (PAM), and `awm lock test` tries yours without locking anything.

If the picture ever crashes or hangs, the screen stays locked and the password box comes back without it. Left alone for a minute it falls asleep: the scene looks around by itself under a big clock, and after ten minutes the picture stops and uses next to no power.

The same picture is the sleep screen: after 5 idle minutes, or with **Super + Shift + L**, it covers the desktop while everything runs on. A key or a click ends it.

![The login screen: a dragon of characters follows the mouse above a clock, a password box, a choice of desktops and the power keys](docs/media/login.webp)

And it can be there before you log in. `awm login on` makes it the login screen of your PC, with `greetd` behind it: pick the desktop with the arrow keys, change the background with F4, type your password. `awm login off` brings the old one back, and if the graphics ever fail you get a text login. It needs systemd and the package `greetd`. [Tests](https://github.com/Euroysx/asciiwm/actions/workflows/packages.yml) boot whole virtual machines with Arch, Debian, Ubuntu and Fedora, log in and out, break the graphics, and go back to GDM, LightDM and SDDM. On NixOS, set the login screen in your system configuration instead.

You can use it without the rest, on any Wayland desktop with `ext-session-lock`. It is tested on Sway; Hyprland and niri have the same protocol. Bind `~/.local/share/asciiwm/awm lock --screen` to a key there.

### Not only the wallpaper

![The mouse passes along the status bar and over two title bars, whose characters swell and glow under it](docs/media/bar.webp)

The bar, app menu, Mission Control, cards, sheets, signs, title bars and the mouse pointer are characters too. The bar's gauges turn toward the mouse, its clock is brushed aside as you pass, and title bars swell where you touch them. Even the empty background of every app has characters, from the terminal to the browser, without touching its text or pictures.

Prefer it plain? Each part has a switch in Settings; title bars have `title_bar_style` in `config.toml`.

## Install

App icons use ASCII in the launcher, bar and tray. Hover to see the original icon. Missing icons keep their initials.
The installer asks whether to use ASCII file and folder icons in all supported file managers.
Press Enter to keep your current theme. Choose yes to change the GTK and Qt icon theme for your account.
Reopen file managers to see the change. Run `awm icons off` to undo it.
Package installs and updates ask on the next AsciiWm launch. Unattended setup (`--yes`) also defers the question.

```sh
git clone https://github.com/Euroysx/asciiwm
cd asciiwm
./setup.sh
```

The installer asks how you want it:

1. **In a window** of your desktop (tested under Hyprland and Sway). Your own desktop, bar and shortcuts stay exactly as they are. AsciiWm's shortcuts use **Alt**. The window asks to start maximized. Press **Alt + F11** to fill the screen, and again to go back. If your desktop takes that shortcut, click the four corners on the AsciiWm bar.
2. **As the window manager**: you choose AsciiWm on the login screen, and its shortcuts use **Super**. This adds one file for the login screen, which asks for your password.

![The installer: a banner, a checklist and a progress bar, all drawn with characters](docs/media/install.webp)

*A real installation into an empty home folder. The compiling is sped up.*

`setup.sh` looks at what your PC has, shows the exact command for what is missing, and asks before it runs it. Then it builds the compositor from source: a few minutes on a fast PC, longer on an old one, and 4 GiB of disk. At the end it says how to start: `~/.local/share/asciiwm/start` opens AsciiWm in a window. If your distribution's Rust is too old, it uses the official one for the build only, without installing it.

| | |
| --- | --- |
| `./setup.sh --check` | only say what is missing |
| `./setup.sh --window` or `--session` | answer the question beforehand; run it again to change your mind |
| `./setup.sh --login` | as the window manager, with AsciiWm's login screen for the whole PC; it asks about this otherwise |
| `./setup.sh --yes` | install missing packages without asking |
| `./uninstall.sh` | remove it |

### Packages

| | |
| --- | --- |
| Arch | `yay -S asciiwm` |
| Debian 13, Ubuntu 24.04 and 26.04 | `sudo apt install ./asciiwm_*.deb` |
| Linux Mint 22 | the same, with the file for Ubuntu 24.04 |
| Fedora | `sudo dnf install ./asciiwm-*.rpm` |
| openSUSE Tumbleweed | `sudo zypper install --allow-unsigned-rpm ./asciiwm-*.rpm` |
| Alpine edge | `doas apk add --allow-untrusted ./asciiwm-*.apk` |
| Void | `xbps-rindex -a asciiwm-*.xbps`, then `sudo xbps-install -R . asciiwm` |
| NixOS | see below |

Download the file for your distribution and processor from the [latest release](https://github.com/Euroysx/asciiwm/releases/latest), then run the command in that folder. `SHA256SUMS` there has the checksums. These files do not update themselves: for a new version, install the new file.

On Arch, use `yay -Syu` for updates. If AsciiWm is running, save your work and log out and back in, or close and reopen the AsciiWm window. The package launcher refreshes the compositor, widgets, icons and config together on the next start. No setup script is needed. `asciiwm --version` reports the installed version and warns if a restart is pending. Unmodified configurations update automatically. If you customized `config.toml`, choose **Keep my config** (the default) or **Use new defaults**. The latter backs up your file as `config.toml.previous`. A noninteractive update leaves your file alone until you can answer. Choose **Later** to finish your work before logging out.

Then `asciiwm` opens it in a window, and the login screen offers it as the window manager. The programs are in `/usr`; your config, profiles and notes are in `~/.local/share/asciiwm`, made on the first start and kept when you update. If you installed with `./setup.sh --session` before, run `./setup.sh --window` first: both want the same file for the login screen.

On NixOS, in your flake:

```nix
inputs.asciiwm.url = "github:Euroysx/asciiwm";
# and in the modules of your system:
inputs.asciiwm.nixosModules.default
{ programs.asciiwm.enable = true; }
```

To only try it on NixOS, in a window of your Wayland desktop: `nix run github:Euroysx/asciiwm`.

### What it runs on

[Automatic](https://github.com/Euroysx/asciiwm/actions/workflows/distros.yml) [tests](https://github.com/Euroysx/asciiwm/actions/workflows/packages.yml) install AsciiWm from nothing on an empty system of each of these, start it, use it and remove it again:

| Distribution | Processor |
| --- | --- |
| Arch Linux | x86-64 |
| Debian 13 | x86-64, ARM 64 |
| Ubuntu 24.04, 26.04 | x86-64, ARM 64 |
| Linux Mint 22 | x86-64 |
| Fedora | x86-64, ARM 64 |
| openSUSE Tumbleweed | x86-64 |
| Void Linux | x86-64 |
| Alpine edge (musl) | x86-64, ARM 64 |
| NixOS unstable | x86-64 |

Distributions based on these use the same packages. Something else? See [what you need](#other-distributions).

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
| **Alt + F11** | fullscreen the entire canvas or restore it (window mode only) |
| **Alt + F** | fullscreen the focused app inside the canvas or restore it |
| **Alt + C** | centre the window; tap C twice to maximize it, twice again to go back |
| **Alt + N** | name this place |
| **Alt + T** | take the tour, press again to stop |
| **Alt + Shift + J** | Mission Control |
| **Alt + Shift + A** | arrange every window, from pictures of each layout |
| **Alt + Shift + R** | film the canvas, press again to save |
| **Alt + Shift + B** | next scene |
| **Alt + /** | every other shortcut |

Multiple monitors
-----------------

Log into the AsciiWm session for separate physical displays. Each monitor has its own view and zoom on the same canvas. The nested desktop is one window; the host controls its monitors.

With multiple outputs, open Settings → Look. Click the connector name to switch screens, choose a scene, and switch between Live, Slow and Still. Settings → Bar lets you choose a different edge on each screen. Shared changes the defaults. Reset on Look clears just that connector’s overrides, including its bar edge. Profiles live in `monitors.json` next to `config.toml` and survive unplugging. They follow the port, not the monitor serial number.

    awm bg outputs
    awm bg --output DP-1 set matrix
    awm bg --output DP-1 motion slow
    awm bg --output DP-1 side left
    awm bg --output HDMI-A-1 set skull
    awm bg --output DP-1 reset

In Settings → Look → Background, turn off Animate to stop animation and mouse tracking on all screens. Your ASCII scenes stay visible. Turn it back on to restore each screen’s saved speed. From a terminal, use `awm bg motion off` or `awm bg motion on`.

For light colours, click the sun on the bar, or use `awm light on`. AsciiWm and your terminals change at once, tmux too. When AsciiWm is your login session, GTK, Qt and KDE apps, browsers and websites follow as well; some need to be reopened. Everything goes back when you switch it off or log out.

Use the names from `awm bg outputs`. The bar’s background button cycles its own screen. `awm bg cycle` follows the active screen when several are connected. `awm bg set` changes the shared default. Per-monitor scenes use the built-in ASCII backgrounds; custom images and shaders are shared.

[Resolution, layout, scale and rotation](compositor/docs/monitors.md) are configured per connector in `[[outputs]]`.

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

### A bar that tells you things

![The middle of the bar opens for the volume, a message, a program that uses the microphone, a USB drive and the end of a focus timer, while a cat runs beside it](docs/media/island.webp)

- **Island.** Change the volume or brightness and the bar opens over its middle for a moment. The next song and short messages show there too. Click one to open it.
- **Bell.** It counts the notifications you missed. Click to read them, right-click for *Do not disturb*.
- **Who is listening.** A red microphone or camera shows while a program uses it, and names the program.
- **USB drives.** Click to open, right-click to eject.
- **Night light.** Warmer colours in the evening, at the hours you choose: Settings → Control, or right-click the sun or moon.
- **A cat.** It runs as fast as your processor works, and sleeps when there is nothing to do.

*Claude limits* and *Eye breaks* are off until you turn them on in Settings → Bar. *Claude limits* asks Anthropic every 5 minutes with the login of Claude Code, which it only reads. Every part can be moved or taken off. Messages, the bell and night light need AsciiWm as the window manager.

### Music and lyrics

In **Settings → Bar → Music**, switch **ASCII spectrum** on or off, adjust its intensity, or reduce motion. The characters beside the lyric line on a horizontal ASCII bar react to the beat, and so do the title bars of your windows. **Window titles follow the beat**, under Lyrics, turns that off. Hover to see the title, click to play or pause, right-click to skip, or middle-click for Now Playing and player selection. Scroll to change the volume.

Use an MPRIS player and install `playerctl` for the transport buttons. By default lyrics come from a matching `.lrc` file beside the track. **Local + online** optionally sends the title, artist, album and duration to LRCLIB, and also finds songs whose title says *feat.* or *Remastered*. The title and artist also go to Deezer, whose word times follow the voice most closely. If neither has timed lyrics or both take long, they also go to NetEase, QQ Music and, for words without timing, lyrics.ovh. The words and the spectrum wait for the delay your speaker reports, which matters most over Bluetooth; *Lyric timing* adjusts the rest. In a browser it asks only for music that names an album, never for videos or pages.

The bar sings along: the current line with the next one under it. It has fifteen styles of its own, under *Bar lyrics style* in Settings → Bar → Music. Songs with word timing fill in word by word, long lines glide, and ♪ marks a break. Hover to see the title. Click the lyrics to open the lyrics window, and the button beside them to play or pause.

The lyrics window shows the current line in big letters made of characters, filled in as it is sung, with the cover as characters beside it. Click a line to jump there, scroll to read ahead, and move the mouse over the cover to see the real picture. Choose one of fifteen styles with `<` and `>` at the top, with S, or in Settings → Bar → Music:

- **Blocks**: big letters of characters that fall apart after each line.
- **Clean**: smooth letters.
- **One word**: one huge word at a time.
- **Terminal**: each line is typed out.
- **Wave**: letters on a wave that grows with the bass.
- **Neon**: a sign on a brick wall that lights up word by word.
- **Rain**: falling characters behind and inside the letters.
- **Space crawl**: lines that fly off into space.
- **Flip board**: a departure board. Songs with letters it does not have, such as Arabic or Japanese, show Blocks instead.
- **Bouncing ball**: a ball hops from word to word.
- **Beat**: every letter jumps to its own part of the music.
- **Glitch**: lines tear apart in red and blue on the beat.
- **Fire**: flames follow the music and the voice.
- **Hyperspace**: stars rush past, lines fly in from far away.
- **Spotlight**: a beam follows the voice.

Space plays and pauses, Left and Right skip five seconds, Up and Down jump a line, and Esc closes. With **Local + online** it loads the cover from the address your player gives.

A positive timing offset shows lines earlier. Without timed lyrics the bar shows the track title.

The spectrum uses the default audio output monitor (the whole mix, not the microphone) via `pactl` and `parec` from PulseAudio or PipeWire-Pulse, and `setpriv` from util-linux. It processes audio in memory and stops listening when hidden, paused or disabled. Playback and lyrics work independently.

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

To build it: Bash, GNU coreutils, `flock`, a C toolchain, pkg-config, patch, curl, bsdtar, and development packages for libdisplay-info, GBM, seat, udev, libinput, xkbcommon, PAM and Wayland. Rust 1.88+ is downloaded if you have none.

To run it: a Linux with pidfd, system Python 3.11+, GTK 4.12+, PyGObject with Cairo, gtk4-layer-shell with introspection, dbus-daemon, wl-clipboard, foot and fuzzel. X11 apps such as VLC 3 need Xwayland and xwayland-satellite. Debian and Ubuntu packages include a private copy of xwayland-satellite. When building from source on those systems, setup downloads and checks the helper source and builds it with Cargo using its lockfile if no compatible helper is installed. This step needs internet access on the first build.

`lib/deps.sh` holds the package names; to add a distribution, add its list there.

## Contributing

[Join us on Discord](https://discord.gg/n373Fsc4sZ) to get help with setup, share your desktop or pitch a new scene.

Scenes are the easiest way in: one C function that fills a grid of characters. See [CONTRIBUTING](CONTRIBUTING.md).

## License

GPL-3.0-or-later, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
