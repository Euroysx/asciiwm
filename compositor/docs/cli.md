# CLI reference

<!-- description: Every command and option of asciiwm and asciiwm msg, with examples and JSON replies. -->

<!-- Generated from the clap command tree, do not edit by hand.
     Regenerate with: UPDATE_CLI_DOCS=1 cargo test docs_cli_md_is_up_to_date -->

`asciiwm` starts the compositor, and `asciiwm msg` controls a running one.
[IPC](ipc.md) explains how to use it in scripts, and
[IPC protocol](ipc-protocol.md) the JSON behind it.

## `asciiwm`

```
asciiwm [OPTIONS] [COMMAND]
```

A trackpad-first infinite canvas Wayland compositor.

Without a subcommand it starts the compositor, with the udev backend on a TTY and the winit one in a window on another desktop. `msg` controls a running asciiwm over its IPC socket.

- `--backend <udev|winit>`: Backend to use (default: udev on a TTY, winit in a window on another desktop)
- `--config <PATH>`: Use this config file instead of the default one
- `--check-config`: Check the config and exit
- `--session-file <PATH>`: Use this session file instead of the default one. With it, asciiwm in a window on another desktop saves and restores the session too, which it skips otherwise
- `-V, --version`: Print version

```bash
asciiwm --backend winit --config ~/dev.toml
```

### `asciiwm msg`

```
asciiwm msg [OPTIONS] <COMMAND>
```

Send a command to the running asciiwm over its IPC socket.

Reaches the asciiwm of the session it runs in (`WAYLAND_DISPLAY`). `ASCIIWM_SOCKET` names another socket and wins.

Most window commands find their window by part of its `app_id` (upper and lower case are the same) or by `--id <n>`, the number `state` prints. `move`, `resize`, `opacity` and `pin` take `--id` only. With neither, a command acts on the focused window, except `relaunch-command`. An `app_id` never finds a widget: use `--id`.

`--json` prints the JSON reply. A command that fails prints an error and exits with a code other than 0. Without `--json` the error goes to stderr, with `--json` the `{"Err":...}` reply goes to stdout.

- `--json`: Print the JSON reply

```bash
asciiwm msg state
asciiwm msg --json focus --id 5
```

| Command | Description |
| --- | --- |
| [`state`](#asciiwm-msg-state) | Print the camera, the zoom, the canvas and all windows |
| [`bindings`](#asciiwm-msg-bindings) | List the bindings in effect: the defaults merged with the config |
| [`subscribe`](#asciiwm-msg-subscribe) | Print the state each time it changes (with --json one JSON line per change) |
| [`focus`](#asciiwm-msg-focus) | Print the focused window, or focus one by part of its `app_id` or by `--id` |
| [`move`](#asciiwm-msg-move) | Get a window's position, or move it to `<x> <y>` (center of the visible frame, Y-up) |
| [`resize`](#asciiwm-msg-resize) | Get a window's size, or resize it to `<width> <height>` |
| [`close`](#asciiwm-msg-close) | Close the focused window, or one by part of its `app_id` or by `--id` |
| [`opacity`](#asciiwm-msg-opacity) | Get a window's opacity, or set it to `<value>`, from `0` (invisible) to `1` (solid) |
| [`pin`](#asciiwm-msg-pin) | Print whether a window is pinned to the screen, or set it with `on` or `off` |
| [`suspend`](#asciiwm-msg-suspend) | Suspend the focused window, or one by part of its `app_id` or by `--id` |
| [`relaunch`](#asciiwm-msg-relaunch) | Start the app of a stand-in: the focused one, or one by part of its `app_id` or by `--id` |
| [`relaunch-command`](#asciiwm-msg-relaunch-command) | Get, set or clear the command a window starts with after it was suspended |
| [`camera`](#asciiwm-msg-camera) | Get the position of the view, or move its center to `<x> <y>` (canvas point, Y-up) |
| [`zoom`](#asciiwm-msg-zoom) | Get the zoom, or set it to `<level>` |
| [`bookmark`](#asciiwm-msg-bookmark) | List the bookmarks, get or set one by `<name>`, or delete it with `--delete` |
| [`layout`](#asciiwm-msg-layout) | Print the keyboard layout in use (full XKB name, e.g. `English (US)`) |
| [`cursor`](#asciiwm-msg-cursor) | Print the position of the pointer on the screens (logical pixels, Y-down, the numbers slurp prints) and the output it is on |
| [`action`](#asciiwm-msg-action) | Run an action, e.g. `action close-window`, `action switch-layout next` |
| [`screenshot`](#asciiwm-msg-screenshot) | Save a picture of the canvas as PNG. Without a subcommand: what the active output shows of the canvas |
| [`debug-counters`](#asciiwm-msg-debug-counters) | Print the sizes of internal lists, to look for leaks (names change) |

#### `asciiwm msg state`

```
asciiwm msg state
```

Print the camera, the zoom, the canvas and all windows.

The canvas line gives the `[canvas] size` mode and, when the canvas has a border, its center (Y-up) and size. Also prints the keyboard layout with Caps Lock and Num Lock, the fullscreen and pinned windows, the layer-shell namespaces, the canvas layers and the view of each output. Every window has an `id` that the other commands take.

`--json` reply: `{"Ok":{"State":{"camera":[-960.0,-600.0],"zoom":1.0,"canvas":{"mode":"Fixed","position":[0,0],"size":[4000,3000]},"windows":[..],"outputs":[..]}}}`.

```bash
asciiwm msg --json state | jq '.Ok.State.windows'
```

#### `asciiwm msg bindings`

```
asciiwm msg bindings
```

List the bindings in effect: the defaults merged with the config.

Prints the key, tap, mouse, gesture and touch bindings as they are written in the config. Mouse, gesture and touch bindings for one place only are marked `[on-window]` or `[on-canvas]`. A live reload of the config counts.

`--json` reply: `{"Ok":{"Bindings":{"mod_key":"super","keys":[{"trigger":"super+Return","action":"exec-terminal"}],"taps":[..],"mouse":[..],"gestures":[..],"touch":[..]}}}`.

```bash
asciiwm msg --json bindings | jq -r '.Ok.Bindings.keys[] | "\(.trigger)\t\(.action)"'
```

#### `asciiwm msg subscribe`

```
asciiwm msg subscribe
```

Print the state each time it changes (with --json one JSON line per change).

It starts with the current state. While something moves, the state comes once per drawn frame, so a pan or a drag comes at the frame rate of the screen. Runs until it is interrupted.

With `--json` each line is `{"State":{..}}`: the whole state, like the `state` reply, but not inside `Ok`. A reader that is too slow misses some states and then gets the newest one. asciiwm never waits for it.

```bash
asciiwm msg --json subscribe | jq --unbuffered -r '.State.zoom'
```

#### `asciiwm msg focus`

```
asciiwm msg focus [OPTIONS] [APP_ID]
```

Print the focused window, or focus one by part of its `app_id` or by `--id`.

The view moves to the window unless all of it is visible already. With `[zoom] reset_on_activation` on (the default) that move also zooms to 1.0. Widgets can't be focused.

`--json` reply: `{"Ok":{"Focused":{"id":5,"app_id":"alacritty"}}}` (or `{"Ok":{"Focused":null}}`).

- `--id <ID>`: The window with this id

```bash
asciiwm msg focus firefox
asciiwm msg focus --id 5
```

#### `asciiwm msg move`

```
asciiwm msg move [OPTIONS] [X] [Y]
```

Get a window's position, or move it to `<x> <y>` (center of the visible frame, Y-up).

Pinned and fullscreen windows can't be moved: they have a place on the screen, not on the canvas. A widget can be moved, and a `widget = true` one only with this command, because it ignores drags and `nudge-window`. Its new place lasts until it closes or asciiwm exits. On a canvas with a fixed size the frame stops at the border (a `widget = true` one goes exactly where asked). The reply is the position the window got.

`--json` reply: `{"Ok":{"Position":{"x":100,"y":200}}}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg move
asciiwm msg move -400 200 --id 5
```

#### `asciiwm msg resize`

```
asciiwm msg resize [OPTIONS] [WIDTH] [HEIGHT]
```

Get a window's size, or resize it to `<width> <height>`.

The size is that of the visible frame, with the title bar and the border if asciiwm draws them. It stays inside the limits the app sets for its content. The reply is the size asciiwm asked for, and the app may still pick another one. On a canvas with a fixed size each edge stops at the border. Pinned, fullscreen and `widget = true` windows can't be resized (`widget = "movable"` ones can). A window can't be resized either while it is moved or resized by hand.

`--json` reply: `{"Ok":{"Size":{"width":800,"height":600}}}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg resize
asciiwm msg resize 800 600 --id 5
```

#### `asciiwm msg close`

```
asciiwm msg close [OPTIONS] [APP_ID]
```

Close the focused window, or one by part of its `app_id` or by `--id`.

Fails when nothing matches.

`--json` reply: `{"Ok":"Ok"}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg close firefox
```

#### `asciiwm msg opacity`

```
asciiwm msg opacity [OPTIONS] [VALUE]
```

Get a window's opacity, or set it to `<value>`, from `0` (invisible) to `1` (solid).

Without a value it prints the opacity the window is drawn with: the one of a window rule or of an earlier `msg opacity`, else the one in `[decorations]`, which depends on the focus. A value set here counts with and without focus, until the window closes or asciiwm exits. A value outside 0 to 1 is refused.

`--json` reply: `{"Ok":{"Opacity":0.85}}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg opacity 0.85 --id 5
```

#### `asciiwm msg pin`

```
asciiwm msg pin [OPTIONS] [on|off]
```

Print whether a window is pinned to the screen, or set it with `on` or `off`.

The same pin as `toggle-pin-to-screen`. The window stays where it is on the screen, and setting the state it already has changes nothing. A fullscreen window reads `false`, and its pin can't be set. Stand-ins are refused.

`--json` reply: `{"Ok":{"Pin":true}}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg pin
asciiwm msg pin on --id 5
```

#### `asciiwm msg suspend`

```
asciiwm msg suspend [OPTIONS] [APP_ID]
```

Suspend the focused window, or one by part of its `app_id` or by `--id`.

The same as the `suspend-window` action: the app closes and a stand-in holds its place. `relaunch`, `Enter` or a click starts the app again. A window that asciiwm can't start again is closed instead.

`--json` reply: `{"Ok":"Ok"}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg suspend firefox
```

#### `asciiwm msg relaunch`

```
asciiwm msg relaunch [OPTIONS] [APP_ID]
```

Start the app of a stand-in: the focused one, or one by part of its `app_id` or by `--id`.

Runs the relaunch command, else the `.desktop` entry, and the new window takes the place of the stand-in. Only stand-ins count, so an `app_id` never matches a running app. Fails when nothing matches.

`--json` reply: `{"Ok":"Ok"}`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg relaunch firefox
```

#### `asciiwm msg relaunch-command`

```
asciiwm msg relaunch-command [OPTIONS] [APP_ID] [COMMAND]...
```

Get, set or clear the command a window starts with after it was suspended.

A stand-in normally starts its app from the `.desktop` entry, which opens the plain app. With a relaunch command the stand-in and the saved session run that command instead, e.g. a terminal with a certain program in it. The command goes after `--`. Without one, the current command is printed (empty when there is none). `--label` gives it a name. Setting a command without a label drops the old label.

With neither `--id` nor `APP_ID` the target is the window whose app started this command, so a script inside a window can set its own. If that app has several windows, or none that can be suspended, the command is refused: use `--id`. All X11 windows belong to xwayland-satellite, so from inside an X11 app the command can reach the window that the app was started from: use `--id` there too. The command is stored in the session file and runs with the rights of the user.

`--json` reply: `{"Ok":{"RelaunchCommand":{"command":["kitty","claude"],"label":"notes"}}}` (get; `label` is `null` when there is none), `{"Ok":{"RelaunchCommand":null}}` (no command set), or `{"Ok":"Ok"}` (set or clear).

- `--id <ID>`: The window with this id
- `--clear`: Remove the relaunch command and its label
- `--label <LABEL>`: A name for the command. The stand-in shows it instead of the command
- `[COMMAND]...`: The relaunch command and its arguments

```bash
asciiwm msg relaunch-command -- kitty --directory ~/src claude --resume abc123
asciiwm msg relaunch-command --label notes -- kitty nvim notes.md
asciiwm msg relaunch-command --clear
```

#### `asciiwm msg camera`

```
asciiwm msg camera [X] [Y]
```

Get the position of the view, or move its center to `<x> <y>` (canvas point, Y-up).

The move is animated. It takes both numbers or none.

Setting a position ends fullscreen, so a script that does it in a loop also ends a video in fullscreen. Reading changes nothing.

`--json` reply: `{"Ok":{"Camera":{"x":500.0,"y":300.0}}}`.

```bash
asciiwm msg camera
asciiwm msg camera 500 300
```

#### `asciiwm msg zoom`

```
asciiwm msg zoom [LEVEL]
```

Get the zoom, or set it to `<level>`.

The change is animated and stays inside the limits in `[zoom]`. Like `camera`, setting it ends fullscreen, and reading changes nothing.

`--json` reply: `{"Ok":{"Zoom":0.5}}`.

```bash
asciiwm msg zoom 0.5
```

#### `asciiwm msg bookmark`

```
asciiwm msg bookmark [OPTIONS] [NAME] [X] [Y]
```

List the bookmarks, get or set one by `<name>`, or delete it with `--delete`.

A bookmark is a point on the canvas (Y-up, like `camera`), and `go-to-bookmark` centers the view on it. It has no zoom. Setting a name that exists replaces it.

`--json` reply: `{"Ok":{"Bookmark":{"x":500.0,"y":300.0}}}` (get and set), or `{"Ok":{"Bookmarks":{"mail":[500.0,300.0]}}}` (list), or `{"Ok":"Ok"}` (delete).

- `[NAME]`: Bookmark name. Leave it out to list all bookmarks
- `[X]`: X coordinate. Needs `<y>` too
- `[Y]`: Y coordinate, up is positive
- `--delete`: Delete the bookmark with this name

```bash
asciiwm msg bookmark
asciiwm msg bookmark inbox 500 300
asciiwm msg bookmark inbox --delete
```

#### `asciiwm msg layout`

```
asciiwm msg layout [OPTIONS]
```

Print the keyboard layout in use (full XKB name, e.g. `English (US)`).

`--json` reply: `{"Ok":{"Layout":"English (US)"}}` (or `"us"` with `--short`).

- `--short`: Print the code of the layout in use instead, as it is in the config (e.g. `us`, `ru`)

```bash
asciiwm msg layout --short
```

#### `asciiwm msg cursor`

```
asciiwm msg cursor
```

Print the position of the pointer on the screens (logical pixels, Y-down, the numbers slurp prints) and the output it is on.

`--json` also has `canvas`, the point of the canvas under the pointer, Y-up as `move` and `camera` take it (`move` wants whole numbers). It is missing while the screen is locked.

`--json` reply: `{"Ok":{"Cursor":{"x":2600.5,"y":12.0,"output":"DP-1","canvas":{"x":-40.5,"y":310.0}}}}`.

```bash
asciiwm msg --json cursor
```

#### `asciiwm msg action`

```
asciiwm msg action <SPEC>...
```

Run an action, e.g. `action close-window`, `action switch-layout next`.

Takes what a key binding in the config takes, so every action works here. The reply is `Ok` when the action can be read, even if it did nothing (e.g. `close-window` with no focused window). An unknown action or a wrong argument is an error.

Window actions act on the focused window: run `focus` first, or use a command with `--id`.

With `exec`, `spawn`, `quit` and `reload-config` the socket gives full control. Only the same user can open it (mode `0600`).

`--json` reply: `{"Ok":"Ok"}`.

- `<SPEC>...`: The action and its arguments, as in the config (e.g. `nudge-window up`)

```bash
asciiwm msg action switch-layout next
asciiwm msg action toggle-fullscreen
```

#### `asciiwm msg screenshot`

```
asciiwm msg screenshot [OPTIONS] [COMMAND]
```

Save a picture of the canvas as PNG. Without a subcommand: what the active output shows of the canvas.

The picture is drawn again from the canvas, so it can show what is off the screen, at any resolution. Windows have their title bar, border and shadow. Panels and blur are not in it: `grim` takes a picture of the screen as it is. Beyond the border of a sized canvas the picture is black when `[canvas] void` is on, and the line along the border is never in it. `-o -` writes the PNG to stdout.

A transparent window has a sharp background here, never a blurred one. `window` keeps an opacity set by a rule or by `msg opacity` (not the one in `[decorations]`), over transparent pixels. A huge TIFF wallpaper gets soft at a very large `--scale`. A picture is at most 16384 px on a side.

`--json` reply: `{"Ok":{"Screenshot":{"path":"/abs/shot.png","width":1920,"height":1080}}}`.

- `--scale <SCALE>`: Pixels per canvas unit, whatever the zoom is. More shows more detail (default: `1`)
- `-o, --output <OUTPUT>`: Path of the PNG, or `-` for stdout (default: `./asciiwm-screenshot-<time>.png`)

```bash
asciiwm msg screenshot --scale 2 -o ~/canvas.png
```

##### `asciiwm msg screenshot window`

```
asciiwm msg screenshot window [OPTIONS] [APP_ID]
```

The focused window, or one by part of its `app_id` or by `--id`.

The window alone, on transparent pixels, without the windows that overlap it. Works for pinned and fullscreen windows too (a fullscreen one has no title bar, border or shadow). The `--json` reply is that of `screenshot`.

- `--id <ID>`: The window with this id

```bash
asciiwm msg screenshot window -o - | wl-copy
```

##### `asciiwm msg screenshot all`

```
asciiwm msg screenshot all
```

The whole area with windows and stand-ins (widgets, pinned and fullscreen windows don't count).

With the background and the title bars, borders and shadows, and a margin of `[zoom] fit_padding` around. The `--json` reply is that of `screenshot`.

```bash
asciiwm msg screenshot all --scale 0.5
```

##### `asciiwm msg screenshot region`

```
asciiwm msg screenshot region [OPTIONS] <COORDS>...
```

A rectangle of the canvas: `X Y W H`, where X and Y are its center, Y-up. With `--from-screen` the numbers are pixels of the screens instead, from the top left corner with Y down, as slurp prints them: `region --from-screen "$(slurp)"`.

With the background and the windows. The `--json` reply is that of `screenshot`.

- `<COORDS>...`: Four whole numbers `X Y W H`, or `X,Y WxH` as slurp writes them (quoted or not)
- `--from-screen`: Take the rectangle as pixels of the screens (top left corner, Y-down, as slurp prints them). The view of the output under that corner decides what it shows

```bash
asciiwm msg screenshot region -1000 -500 2000 1000
asciiwm msg screenshot region "$(slurp)" --from-screen
```

#### `asciiwm msg debug-counters`

```
asciiwm msg debug-counters
```

Print the sizes of internal lists, to look for leaks (names change).

The names are internal and change between releases, so scripts shouldn't rely on them. A count per window, surface or app goes back to its idle value once those are gone. Counts per output follow the outputs instead and can stay after one is unplugged. `direct_scanout_outputs` is the number of outputs that show the picture of an app directly.

`--json` reply: `{"Ok":{"DebugCounters":{"decorations":2,"stage_entries":2}}}`.

```bash
asciiwm msg debug-counters
```
