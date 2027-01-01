# Changelog

Unreleased
----------

The widget buttons in Settings → Widgets follow the alphabet of the language you chose. Before, they kept the English order in every language. Thanks to staglib.

1.12.1
------

Choose from 15 styles for the lyrics on the bar, 15 in the lyrics window and five spectrum shapes in Settings → Bar → Music. The beat, spectrum and lyrics account for speaker latency. Scroll over music to change the volume.

Online lyrics remain optional. Local + online sends song details to LRCLIB and Deezer, and can try NetEase, QQ Music and lyrics.ovh. For Spotify, the player can check the public track page for the original duration. Choose Local to keep lookups offline.

Choose flower or circle meters, change the clock size and use a two-line date. Messages open beneath their controls and follow the scene colour. The privacy indicator no longer treats the spectrum as a microphone. AsciiGuard status is available when installed. Claude and OpenAI usage checks are off by default. Enable them separately in Settings → Bar to check your own account with Claude Code or Hermes credentials. Choose which plan appears on the shared ring.

Tools opened from the bar return to the previous view when closed. Focus mode follows the active window. Edge panning and bar, dock and clock preferences survive login. Drag Settings with the window modifier and either mouse button. File manager colours and ASCII icons, the clipboard card and pointer previews have been updated. You can cycle pointers automatically.

Go below minimum backlight brightness with gamma dimming. On compatible systems Settings can control the keyboard light, CPU power, GPU sleep and fans. Hardware changes require suitable permissions; automatic fan control remains the default. Keyboard layouts, VPN, DNS, hotspot, Bluetooth pairing and supported speaker battery readings are available from the desktop.

1.12.0
------

Press Alt + Shift + A to arrange every open window. You see each layout first, drawn in characters with your own windows in it, and nothing moves until you choose: 2 × 2, 4 × 4, 4 × 2 × 2, a large window with the rest around it, a spiral, an orbit and more. Tab changes the main window, dragging swaps two, and U puts everything back.

Right-click the speaker or the microphone on the bar to open its settings right below it: level, device, the apps that use it, balance and a sound test, or a meter to try the microphone.

An arrangement stays known. Centre one window with Alt + C or maximize it with two taps, then press Alt + W: every window is back in its arranged place and size. Alt + W again returns to the window you were on. Only a window you resized by hand keeps the place and size you gave it.

The title bars of your windows follow the beat. While music plays, their characters swell and light up from the middle to the ends, together with the glow around the mouse. Turn it off with *Window titles follow the beat* in Settings → Bar → Music, under Lyrics. It needs *Title bars* in characters and starts after you log out and back in.

1.11.0
------

The bar sings along. It shows the current line with the next one under it, and fills in the words as they are sung when the song has word timing. Long lines glide instead of being cut, and ♪ marks a break. Online lyrics now also find songs whose title says *feat.* or *Remastered*, and songs played on music sites in a browser. Online lyrics stay off until you choose **Local + online** in Settings → Bar → Music. `.lrc` files with word times work too.

Click the lyrics on the bar to open them in their own window. The current line is written in big letters made of characters that fill in as it is sung, take the colours of the cover and fall apart when the line is over. Click any line to jump there, or scroll to read ahead. Space plays and pauses, the arrow keys skip, and Esc closes. The button beside the lyrics on the bar still plays and pauses.

Nine styles for the lyrics window: Blocks, Clean, One word, Terminal, Wave, Neon, Rain, Space crawl and Flip board. Switch with `<` and `>` at the top of the window, press S, or choose one in Settings → Bar → Music. Turn on *Reduce motion* there to keep them still.

Put every tool on the bar where you want it. Open Settings → Bar → Arrange and drag a tool into any of the five groups, in any order. The bar changes as you drop it. You can also click a tool, then click a place or use the arrows. Drag it to *Not on the bar* to take it off, and back to add it again. *Original places* undoes it all.

The bar has a living island. Change the volume or the brightness, with keys, the wheel or any app, and it opens over the middle of the bar, shows the new level and closes again. The next song and short messages show there too. Click it to open what it tells you about. Nothing on the bar moves. Turn it off with *Living island* in Settings → Bar. A bar at the left or right does not have it.

A bell on the bar counts the notifications you missed. Click it to read them, open one or clear them. Right-click it for *Do not disturb*: then only urgent ones show, and the others wait behind the bell. The list stays in memory and is gone when you log out. `awm quiet on|off` does the same. This works when AsciiWm is the window manager.

A running recording, focus timer or stopwatch counts on the bar.

A red microphone or camera appears on the bar while a program listens or watches, and the hint names it.

Plug in a USB drive and it shows on the bar. Click it to open the drive, right-click it to eject.

A small cat lives on the bar. It runs faster when the PC works harder and sleeps when there is nothing to do.

See how much of your Claude plan is used, and when it starts over. Turn on *Claude limits* in Settings → Bar. It needs Claude Code and asks Anthropic every 5 minutes with the login Claude Code keeps on this PC. The login is only read. The bar tells you at 75, 90 and 100%.

*Eye breaks* in Settings → Bar reminds you to look far away for 20 seconds, every 20 to 60 minutes at the PC. It is off until you choose a time.

Night light makes the screen warmer in the evening and fades in and out. Turn it on in Settings → Control, or right-click the sun or moon on the bar. Choose how warm and between which hours. `awm night off` turns it off. It needs AsciiWm as the window manager.

Eight new backgrounds, 86 in all, in the new group *Illusions*. They hold still when the mouse does. In statue, floating stones line up into a lion from one hidden spot. In worlds, the mouse is the border between a cherry tree in bloom and the same tree on fire. In sleeper, it is the moon over hills that turn out to be a sleeping face. Pull the sky apart in unseam, look for a city in a fingerprint in address, or grow a pear tree out of a rib cage in orchard. In lowtide the moon casts a jellyfish for a reflection. Pull left in loosethread to unravel the stag, then right to stitch it back together. Give the mouse a quick shake in each one.

When AsciiWm is your window manager, it can now put the PC to sleep after a while without mouse and keys. Choose the time in Settings → Control → PC sleep, or run `awm sleep pc 10`. Keep awake, the coffee cup on the bar, holds it off, and so do recordings and videos that ask the screen to stay on. It is off until you choose a time; `awm sleep pc off` switches it off again.

A notification now asks for the charger when the battery is down to 8%, and stays until you plug it in. Change the level in Settings → Control → Battery warning, or with `awm battery warn 15`; `awm battery warn off` stops it.

The lock screen covers your windows and shows the password box first, and draws its background after that. A background that takes long to prepare no longer leaves the desktop in view.

Find any setting by typing. Open Settings and start to type, or press Ctrl+F. Enter goes to the first match and marks it.

If you use AsciiWm's login screen, run `awm login update` once after updating, so it knows the new backgrounds.

1.10.0
------

Fifteen new backgrounds, 78 in all. Animals: centipede, hummingbird, cuttlefish, turtle and horse. Machines: jet, helicopter, drift car, submarine and spider robot. Magic: living metal, a pawn with the shadow of a king, a diamond, a katana and a paper crane. Move the mouse to steer them, and shake it to see what else they do. Settings → Look sorts all backgrounds into groups.

In Settings → Look, turn on Auto-change to cycle through the built-in backgrounds every 1, 5, 10, 15, 30 or 60 minutes. Turn it off to keep the current scene.

Moving backgrounds use less of the processor. They slow down only when the PC cannot keep up, or on battery. Turn off *Save on battery* in Settings → Look to keep full speed without the charger.

Settings opens in the center with more room on each page. Drag the title to move it. Close and reopen it to center it again. Click GitHub to open the AsciiWm repository.

Hover over a bar icon to see its hint in an ASCII frame. Scroll over the microphone to adjust its level without unmuting it. Scroll over the sun or moon to change screen brightness, or click to switch themes.

If you use AsciiWm's login screen, run `awm login update` once after updating, so it knows the new backgrounds.

1.9.5
-----

Change the background on the login screen itself: press F4 or click *Background*, and pick one from the list. It shows behind the list as you move. Enter keeps it, Esc goes back. *Same as your desktop*, at the top, follows your background again. If you already use the login screen, run `awm login update` once to get this.

1.9.4
-----

Light mode: click the sun on the bar and the bar, dock, cards, menus, window title bars and terminals turn light. Click the moon to go back. It is also at the top of Settings, in Alt+D and in `awm light on|off`. Terminals follow while they are open, also inside tmux. When AsciiWm is your login session, GTK, Qt and KDE apps, browsers and websites follow too, and get their own colours back when you switch it off or log out. Some apps need to be reopened. You can hide the button in Settings → Bar.

After an update, a small card tells you what is new, once. Open it again with `awm news` or by typing “new” in Alt+D.

Older games that quit with “No available video device” can open again. SDL 3 games still try Wayland first.

When you leave fullscreen with Alt+F, AsciiWm brings the game back into view if it would otherwise disappear offscreen.

VLC 3 could close as soon as you opened it on Debian or Ubuntu. AsciiWm now includes the X11 support it needs and repairs a missing link to it the next time you start AsciiWm.

If you run AsciiWm in a window with software rendering and no GPU access, X11 apps no longer crash on startup trying to load the NVIDIA driver.

When AsciiWm uses software rendering, VLC now decodes video in software too. This fixes a green picture on some machines.

1.9.3
-----

If you run AsciiWm in a window, Alt+F11 now makes the whole canvas fullscreen. Press it again to go back to your window. Alt+F still makes just the focused app fullscreen.

If your desktop already uses Alt+F11, click the fullscreen button on the bar instead. You can hide the button in Settings → Bar.

1.9.2
-----

- Bar and dock controls have built-in icons when Material Symbols is absent. The ASCII bar shows icons instead of abbreviations.
- Hover over an app in the bar, tray or launcher to see its original icon. Move away to return to ASCII. Missing icons keep their initials.

1.9.1
-----

- Settings → Look → Background now lets you pause animation and mouse tracking on every screen without replacing your scenes or changing individual display settings.

1.9.0
-----

- Each display gets its own status bar, ASCII scene and motion controls. Choose a connector in Settings or use `awm bg outputs`. Settings return when the port reconnects.

1.8.6
-----

- Updates ask before replacing a custom config.toml. Keep it exactly as written or use the new defaults with a backup. Unmodified configurations update automatically.
- Running desktops offer to log out later. In a nested window, only AsciiWm closes, never the host session.

1.8.5
-----

- Package updates now track widgets, icons and configuration templates as well as the compositor. An open desktop stays on its current version until you log out or reopen the window.
- The bar announces new package builds. The packaged version command reports the installed version and warns when a restart is pending.
- Package refreshes keep custom shortcuts and save the previous configuration when it changes.

1.8.4
-----

- App icons stay in ASCII on hover. Apps without artwork get a monogram.
- Setup and updates offer a redesigned, optional file and folder theme. Packaged installs ask each user on first launch. Enter keeps the current theme; `awm icons off` restores the previous one.

## 1.8.3

- Settings → Look → ASCII files turns on an original folder and file icon theme for your account. `awm icons off` restores your previous theme. File previews stay on.

## 1.8.2

- Window buttons, the system tray and the app launcher draw icons in colour using tiny ASCII characters. Hover to see the original. Turn off Settings → Bar → ASCII icons to keep the native artwork.

## 1.8.1

- Music: synced lyrics and a theme-colored ASCII spectrum confined to the lyric area. Toggle the spectrum independently in Settings → Bar → Music. Local lyrics by default; LRCLIB is opt-in.
- Playback: click the song to play or pause, right-click to skip, or middle-click for player selection and lyrics timing.
- System tray: apps that support the tray can stay visible after their window closes. Right-click for the app’s own menu, including Quit when offered. Duplicate network and Bluetooth icons are filtered.
- Seven more scenes for the desktop, lock and login screens: shark, python, scorpion, crocodile, eagle, manta and tiger.
- Localized dates now keep the ASCII clock style across all six languages.

## 1.8.0

**New**
- AsciiWm speaks French, Russian, Arabic, Chinese and Japanese next to English. *Settings, System* or the globe at the top of the panel; everything that is open changes at once.
- The time as you like to read it: *Settings, Bar, Clock* switches between 24 hours and AM/PM, on the bar, the clock cards, the lock, the sleep and the login screen.
- The clipboard card shows copied pictures instead of *binary data*, with their size beside them. Type `image` to see only pictures.

**Better**
- The dock looks like the bar: rounded islands with the same symbols, in the colour of the scene, with characters that follow the mouse. A second click on *Widgets* or *Apps* closes the list, and a right-click on *Screenshot* takes the whole view.
- The bar stays inside the screen on every size, with any number of windows. It used to stick out for a moment at each full minute when it was nearly full, and all the time on very small screens. Now icons give way too (the rest is a number, click it for every window), space left over is filled again, big screens show more icons, and a screen that changes its size takes the bar along.
- The clock on the bar is as small as the date beside it, so the date stays in characters on a full bar.

## 1.7.0

**New**
- Ubuntu 24.04 works, and what is based on it, such as Linux Mint 22. It has no `gtk4-layer-shell`, so the package brings it along and `./setup.sh` builds it.
- `./setup.sh` asks whether you want the login screen too, and keeps it up to date. `--login` answers beforehand.
- The login screen is tested on whole virtual machines that boot, with the real `greetd` and a real password: log in, log out, broken graphics, and back to the login screen from before.

**Fixed**
- On Debian 13 with a graphics card the bar, dock and cards crashed, and so could any other app with GTK 4.18. AsciiWm offered it a newer version of the dmabuf protocol than it can read.
- `awm login off` brings GDM back on Debian and Ubuntu. It has nothing for systemd to switch on, so the PC would have started without a login screen.
- The text login that steps in when the graphics fail gives you your own shell. Where the user of greetd has none, it ended at once.

## 1.6.0

**New**
- A sleep screen, drawn in characters: leave the PC alone for 5 minutes and the scene fills the screen, looks around and follows the mouse, with the clock breathing under it. A key or a click ends it, or your password if you choose so. **Super + Shift + L** shows it now; *Settings, Control* or `awm sleep after` sets the time.
- A login screen in the same look, with `greetd`: the scene follows the mouse before you are logged in. Choose the desktop and the person with the arrow keys or the mouse. `awm login on` switches it on, `awm login off` brings the old one back, and a text login steps in if the graphics fail.
- Packages for Debian 13, Ubuntu 26.04, Fedora, openSUSE Tumbleweed, Alpine and Void, on the release page. Each is installed, started, updated and removed on an empty system before it is published.
- NixOS: a flake with a module, `programs.asciiwm.enable = true`. A whole NixOS in a virtual machine tests it, from the login to the lock screen.

**Fixed**
- The shortcuts for the browser, files and editor find programs outside `/usr/bin` too, as on NixOS or in `~/.local/bin`.

## 1.5.0

**New**
- On Arch, AsciiWm is a package in the AUR: `asciiwm`. The programs are in `/usr`, and each user gets a folder of their own on the first start. For packages on other distributions there is `lib/stage.sh`.
- As the window manager, AsciiWm draws the notifications of every app with characters: icon, progress and buttons too. A click flies to the window of the app. `awm notices off` leaves them to another program.
- `./setup.sh` finds what your PC is missing, shows the command and asks before it installs it: on Arch, Debian, Ubuntu, Fedora, openSUSE, Void and Alpine, and distributions based on them. `--yes` does not ask. It draws itself with characters, with a progress bar; in a log or with `NO_COLOR` it prints plain lines.
- No Rust, or one that is too old? Setup uses the official one for the build, checksum-verified, without installing it. ARM 64 and musl work too.
- A lock screen of its own, drawn in characters: the scene follows the mouse and looks at the password box while you type. **Super + L**, sleep, or `awm lock`; `awm lock set` picks the scene, `awm lock test` tries your password without locking, and `awm lock --screen` locks another Wayland desktop with it, tested on Sway. `awm lock set other` keeps swaylock and its like.
- Scenes draw with less detail when they cannot keep up, instead of stuttering. `awm bg detail auto|full|light` decides.
- AsciiWm can be your window manager, chosen on the login screen like Hyprland, Sway or niri. `./setup.sh` asks: in a window, or as the window manager. There every shortcut uses **Super** instead of Alt, and the key sheet, guide and menus show it. With a lock screen, log out, and the volume, brightness, media and Print keys.
- Every app has characters on its background: terminals, browsers, file managers, whatever toolkit they use, dark or light. Text, pictures and buttons stay clean. *Settings, Look, ASCII in apps* switches it and sets how strong it is; a window rule with `app_background = "plain"` leaves one app out.
- Title bars follow the mouse like the status bar: their characters swell and glow where it is nearest, in the colour of the scene, and a short trail stays behind. *Settings, Look, Titles follow mouse* switches it.
- `awmfetch`, or `awm fetch`: this computer on one card, with the distribution spelled in big letters in its own colour. One shell script for any Linux, also without the rest of AsciiWm.
- 22 more mouse pointers, 28 in all: `sword`, `wand`, `bolt`, `pencil`, `plane`, `candle`, `target`, `rocket`, `fish`, `ghost`, `skull`, `heart`, `comet`, `cat`, `bull`, `ufo`, `invader`, `eye`, `ninja`, `snake`, `gem` and `rose`.
- *Settings, Look, See-through* shows the background through every app, as much as you like, with or without *Blur background*. Focus mode gives windows back the look they had.
- New apps open at the mouse, whole inside the view and clear of the status bar. For the middle of the view as before, set `window_placement = "center"` in `config.toml`.
- **Alt + C** puts the window under the status bar instead of behind it. A window that filled the screen gives up the strip the bar takes. Tap C twice to maximize the window there, and twice again to go back.
- Snips and captures of the view show what you see: the bar, dock, cards and blur too. `awm shot --window` still gives one clean window.
- Three more scenes that never stop moving, each with one big event on a flick of the mouse: `hollow` (the Six Eyes, and blue and red that fuse into purple), `thunder` (a sleeping swordsman, six strides and a lightning dragon) and `clash` (a beam struggle you lean on).
- A new scene, `angler`: you are the light on the end of the line, and all there is to see is what you shine on.
- The [live page](https://euroysx.github.io/asciiwm/) is a small canvas of its own: drag it, zoom, move its windows, take the tour, or type in its terminal.
- A GPU gauge on the bar for every graphics card in the computer: NVIDIA, AMD, Intel, and boards with VideoCore, Mali, Adreno or Vivante graphics. The ring shows the busiest, the words tell about each. It never wakes a sleeping laptop card. *Thermals* lists all of them too.
- The status bar can be at the top, bottom, left or right: *Settings, Bar, Position*. At the left or right it stands upright. New windows, cards, the dock, the settings panel and Alt + C keep clear of it on every side.
- The date on the bar is drawn with characters, like the clock. On a bar short of room it goes back to small words first.
- *Log out* is on the *Power* card too when AsciiWm is a window: it ends the desktop around it. `awm logout` does the same.
- *Keep awake* stays on after a restart or a new login, until you switch it off. *Settings, Control, Awake with lid closed* makes it cover a closed laptop too; that is off at first.
- Weather and updates are on the bar from the start: *city?* until you type one, and a tick when everything is up to date.

**Removed**
- The candle timer and the MT5 light on the bar, with their *Trading* row in *Settings, Bar*.

**Fixed**
- **Alt + C** on a full window closes the gaps after the bar moved to another edge or was hidden, and a double tap no longer makes it small.
- The canvas draws at the refresh rate of the monitor it is on, and follows when you move it to another. It used to assume 60 Hz.
- Without a graphics card, apps no longer get characters on their background: that alone could cost two thirds of the frames.
- Settings, the app menu and Mission Control open as layers of the screen on every distribution, not only where libraries are in `/usr/lib`.
- Batteries with other names than `BAT0` show on the bar; the one in a wireless mouse does not.
- The shortcuts for browser, files and editor know many more programs, and Firefox from a snap.
- Setup no longer stops when only the helper for X11 apps cannot be fetched, and a new installation passes its own check.
- The word of the `letters` scene is whole on 4K and larger screens.
- Scenes stay smooth when the PC has been on for days.
- A canvas that is slow to answer once no longer stops the minimap, signs and other parts of the desktop for good.
- Notes and to-dos added with `awmw note` and `awmw todo add` while the card is open are kept. A file that cannot be read is set aside instead of written over.
- `awm layout` keeps names in every alphabet apart, and restoring a layout can no longer run a command hidden in an app's name.
- **Alt + X** finds the window under the pointer at every zoom and on every monitor.
- `awm record` works with an ffmpeg that has no x264, and says so when it fails. With several monitors, films and snips show the one you are on.
- Sleep, restart, shut down and *Keep awake* work without systemd, through elogind.
- *Market sessions* opens without time zone data, *Processes* with program names in any language, and *Focus* starts a new count after midnight.
- *System monitor* opens inside the view on small screens, and the clock below the status bar.
- The glow on a title bar goes out when the pointer moves to another monitor.
- Changing how strong the characters in apps are always repaints them. They are also drawn exactly on graphics chips with coarse arithmetic.
- Covered videos and a recorder of a hidden canvas no longer draw faster than the screen.
- Cards no longer open with their top under the status bar.
- A long window title no longer pushes the ends of the bar, with its power button, off the screen.
- *Settings, Look* fits a screen 900 pixels high again: seven smaller scene pictures in a row instead of six.

## 1.4.0

Every card, every sheet and the mouse pointer are drawn with characters now.

**New**
- Mission Control (Alt+Shift+J) and Window Jump (Alt+J) show each window as a picture made of characters. It clears under the mouse, so you can read what is there.
- All cards, the keyboard sheet, the guide, recent captures, the minimap, the dock and the small clock have the look of the settings panel: characters that follow the mouse and lie still when it does.
- Buttons, switches, sliders, bars, check boxes, lines and charts are characters too. The clock, focus timer and system monitor have big solid digits.
- Taking a snip shows a frame of characters outside the area, with a fine line on its exact edge.
- The mouse pointer is drawn with characters. There are six: `arrow`, `outline`, `matrix`, `fade`, `cross` and `block`, each with its own hand, text, busy, grab and resize shapes.
- *Settings, Mouse* picks one, or any pointer theme installed on the computer, in four sizes. It changes at once, and a row of shapes lets you try it. *System* brings your usual pointer back.
- Hover focus and edge pan moved from *Control* to *Mouse*.

**Fixed**
- The guide and the keyboard sheet were taller than a 900 pixel high screen, so the close button was out of reach. They fit now, and open in the middle.
- New windows could be moved partly off screens smaller than 1920 by 1080.

**Lighter:** cards and sheets open sooner. *Settings, Look, ASCII cards* brings the plain look back.

## 1.3.0

One box for everything, drawn with characters.

**New**
- The app menu (Alt+D) is drawn from characters that follow the mouse. What you open often comes first, and the same key closes it.
- Type in it and it finds more than apps: open windows, cards, scenes and every shortcut, with its key beside it. Enter goes there, opens it or runs it.
- It works out sums too: `(12.5+7)*4`, then Enter copies the answer.
- The card list (Alt+Shift+I), window switcher, command list and the box that names a place look the same. Open cards are marked `[x]`.
- The keyboard sheet (Alt+/) has a search: type `zoom` and only those keys stay lit.
- The dock, the small clock and the minimap have frames of characters.

**Fixed**
- The small clock no longer hangs off the edge of screens narrower than 1920 pixels.

*Settings, Look, ASCII menus* brings fuzzel back for the lists; *ASCII cards* switches the rest.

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

First release as **InfiniteCastleVM**. Until now this was a set of tools around a downloaded compositor. It is now one project with its own.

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
- A newer compositor base. Apps inside the canvas can use the graphics card, and recording a hidden canvas no longer hangs.
- Long flights start softly and zoom by ratio. The first frame from 10% to 100% magnifies 1.06 times; it was 4.7.
- The canvas runs ahead of the apps it draws, as other compositors do. With every CPU core busy, late frames went from 6.3% to 1.2% at 144 Hz. Apps keep their normal priority.

**Fixed**
- A canvas could lose its host connection and hang when a mouse was unplugged while the clipboard changed. The bug was in winit, the library that connects the canvas to your desktop.
- When the host desktop goes away, the canvas now ends instead of running on unseen.
- Installing on a current Arch system. libdisplay-info 0.4 made the old pin impossible to build.
- `./setup.sh` rebuilds a compositor that no longer starts after a system update.
- A fresh install opened on a missing background.
