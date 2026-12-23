# Changelog

## Unreleased

- The app menu (Alt+D) is drawn from characters that follow the mouse. It searches names, descriptions and keywords, puts what you open often first, and closes with the same key. *Settings, Look, ASCII app menu* brings fuzzel back.

## 1.2.1

- The settings panel is drawn from characters that follow the mouse too: its name, buttons, sliders and switches. It scales its pictures once instead of for every frame.
- The six new scenes run on the [live page](https://euroysx.github.io/asciiwm/) too.

## 1.2.0

The project is now **AsciiWm**, and the characters leave the wallpaper: the bar, signs, cards and title bars are drawn with them too.

**New**
- The status bar is drawn from characters that follow the mouse from anywhere on the canvas: gauges turn toward it, a glow runs along the islands, and the clock is brushed aside as you pass. *Settings, Bar* switches back to the plain look.
- Signs are built from characters, with a lit top and a shaded side. Characters near the mouse light up.
- Title bars are one line of characters: `+==[ title ]====[x]`. The line is `=` on the focused window and `-` on the others. `title_bar_style = "plain"` in `[decorations]` brings the drawn cross back.
- Cards, settings, Window Jump and Mission Control have a frame of characters. *Settings, Look, ASCII cards and signs* switches them and the signs back.
- Six scenes that never stop moving: `castle`, `shrine`, `titan`, `wave`, `phoenix` and `hourglass`. That makes 52.
- The `letters` scene spells ASCII.

**Fixed**
- A tour now always ends when you jump somewhere else. On a busy or slow machine it could overwrite a single jump and fly on. The compositor's new `Landing` request tells it at once.
- Switches in Settings, Wi-Fi and Bluetooth no longer miss a click that lands while the card refreshes.

**Changed names**
- `infinitycastlewm` is now `asciiwm`: the compositor, its service, settings file and repository. The app ID is `io.github.euroysx.AsciiWm`.
- `castle` is now `awm`, `castlew` is `awmw`, and `CASTLE_*` settings are `AWM_*`. The scene called `castle` keeps its name.
- It installs in `~/.local/share/asciiwm`. Your notes, places and settings are copied over the first time.
- Coming from 1.1.0: run that version's `./uninstall.sh`, then `./setup.sh` from this one.

## 1.1.0

The project is now **InfinityCastleWM**. It was InfiniteCastleVM for one release; it is a window manager, not a virtual machine.

**Changed names**
- `infinitecastlevm` is now `infinitycastlewm`: the compositor, its service, settings file and repository.
- It installs in `~/.local/share/infinitycastlewm`. The app ID is `io.github.euroysx.InfinityCastleWM`.
- `castle`, `castlew`, `CASTLE_*` and your notes, places and settings are unchanged.
- Coming from 1.0.0: run that version's `./uninstall.sh`, then `./setup.sh` from this one.

**New**
- The scenes run in a browser: the [live page](https://euroysx.github.io/infinitycastlewm/) compiles `lib/eye` to WebAssembly.
- Films of the scenes following a mouse, and changing behind open apps.

**Fixed**
- The compositor's install page lists the programs its default keys open again.

## 1.0.0

First release as **InfiniteCastleVM**. Until now this was DriftVM Dotfile, a set of tools around a downloaded DriftWM. It is now one project with its own compositor.

**Changed names**
- The compositor is `infinitecastlevm`, and its source is in `compositor/`.
- `drift` is now `castle`, and `driftw` is now `castlew`.
- `DRIFT_*` settings are now `CASTLE_*`. App IDs `drift-*` are now `castle-*`.
- It installs in `~/.local/share/infinitecastlevm`. An older install is left alone; its notes, places and settings are copied over the first time.

**New**
- `castle tour` (Alt + T): the camera flies through your saved places, signs or windows, then gives you back your view and keyboard focus.
- `castle sign` (Alt + N): big names on the canvas floor, readable from far out. Click one to fly there.
- `castle record` (Alt + Shift + R): films the canvas to MP4 or GIF.
- Mission Control sizes its previews to fill the screen instead of a strip along the top.

**Faster and steadier**
- DriftWM 0.24.0. Apps inside the canvas can use the graphics card, and recording a hidden canvas no longer hangs.
- Long flights start softly and zoom by ratio. The first frame from 10% to 100% magnifies 1.06 times; it was 4.7.
- The canvas runs ahead of the apps it draws, as other compositors do. With every CPU core busy, late frames went from 6.3% to 1.2% at 144 Hz. Apps keep their normal priority.

**Fixed**
- A canvas could lose its host connection and hang when a mouse was unplugged while the clipboard changed. The bug is in the winit release that DriftWM 0.24 uses.
- When the host desktop goes away, the canvas now ends instead of running on unseen.
- Installing on a current Arch system. libdisplay-info 0.4 made the old pin impossible to build.
- `./setup.sh` rebuilds a compositor that no longer starts after a system update.
- A fresh install opened on a missing background.
