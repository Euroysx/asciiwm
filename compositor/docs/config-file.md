# How the config works

<!-- description: Where the config file of infinitycastlewm is, how to write it, when a change counts and how mistakes show. -->

All settings are in one file, `~/.config/infinitycastlewm/config.toml`. It isn't there at first.
It needs only the settings that should differ from the defaults.

```toml
# ~/.config/infinitycastlewm/config.toml
focus_follows_mouse = true      # a setting without a section goes to the top

[input.keyboard]
layout = "us,de"

[decorations]
border_width = 2
```

The file is [TOML](https://toml.io). Settings without a section, such as `autostart`, have to
come before the first `[section]`.

## Finding a setting

[All settings](config.md) lists every one with its default and leads to its description. The
same list is a file on the disk, `/etc/infinitycastlewm/config.reference.toml`, with every line
commented out. On NixOS it is in the
[repository](../config.reference.toml) only.

[`extras/`](../extras/) has a complete config that is used with a panel, scripts and a
launcher theme.

## When a change counts

Right after the file is saved. These wait:

| Setting | Counts |
| --- | --- |
| [`autostart`](autostart.md), [`[xwayland]`](x11.md), [`render_gpu` and `gpus`](monitors.md#two-graphics-cards) | at the next start of infinitycastlewm |
| [`restore_camera`, `restore_bookmarks`](session.md), [`num_lock`, `caps_lock`](input.md#keyboard) | at the next start of infinitycastlewm |
| [Window rules](window-rules.md#when-a-rule-counts), except a few, and the title bar of [`default_mode`](appearance.md#default_mode) | for windows that open after it |
| [`[env]`](autostart.md#environment-variables), [`theme` and `size` of the pointer](input.md#pointer) in apps | for apps that start after it |

To reload without a change, for example after editing a shader, bind the action
`reload-config` to a key or run `touch ~/.config/infinitycastlewm/config.toml`.

## Mistakes

A mistake in the file doesn't stop infinitycastlewm. A message stays at the bottom of the screen until it
is fixed. This prints the same messages in a terminal:

```bash
infinitycastlewm --check-config
```

- **A value that doesn't work,** such as an opacity of 3 or a binding with an unknown action, is
  left out or changed to the nearest one that works. The rest of the file counts. A wrong `scale`,
  `mode`, `transform`, `position` or hot corner `threshold` leaves out the whole entry of that
  monitor.
- **A misspelled name, a missing quote, or text in place of a number** stops the whole file from
  loading. After a save the settings from before stay. When infinitycastlewm starts with such a file,
  everything is at its default.

## Another file

`infinitycastlewm --config <path>` uses another file, and so does the environment variable
`INFINITYCASTLEWM_CONFIG`. Without them, infinitycastlewm reads `$XDG_CONFIG_HOME/infinitycastlewm/config.toml` if that is
set to an absolute path.
