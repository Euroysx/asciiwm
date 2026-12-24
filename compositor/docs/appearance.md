# Look of windows

<!-- description: Title bars, borders, round corners, shadows, transparency, blur and animations of windows in asciiwm. -->

Apps draw their own title bars by default, and asciiwm adds round corners and a shadow. The
settings here are for all windows. A [window rule](rules-look.md) changes one app.

```toml
[decorations]
corner_radius = 0
opacity = 0.9              # windows without the focus
opacity_focused = 1.0
blur = true
```

https://github.com/user-attachments/assets/e30e3821-1e84-4f6e-be60-adcb0ee58d3c

## Title bars

<!-- settings: decorations.default_mode -->

In `[decorations]`:

### `default_mode`

Default: `"client"`

Who draws the title bar of a window without a rule:

- `"client"`: the app. One that asks asciiwm for a title bar, such as Alacritty, gets asciiwm's own.
- `"minimal"`: nobody. asciiwm draws the shadow, the round corners and the border.
- `"none"`: nobody, and there is no shadow, corner or border either, also if a rule sets them.

"server", asciiwm's own title bar, is for single windows, with a window rule. Many apps draw their own anyway, and the window would have two.

A GTK app without a header bar hides its title bar with "minimal" and "none". It gets the mode when it starts, so a change counts for apps that start after it, and a window rule doesn't change it.

<!-- /settings -->

These are for the title bar that asciiwm draws: on stand-ins, for apps that ask for one, and with
`decoration = "server"` in a window rule.

<!-- settings: decorations.title_bar_height, decorations.bg_color, decorations.fg_color, decorations.font, decorations.font_size, decorations.font_weight, decorations.title_align, decorations.title_bar_style, decorations.title_bar_glow -->

In `[decorations]`:

### `title_bar_height`

Default: `25`

Height of asciiwm's own title bar, in pixels.

### `bg_color`

Default: `"#ffffff"`

Background of asciiwm's own title bar.

### `fg_color`

Default: `"#333333"`

Its title and its ×.

### `font`

Default: `"Adwaita Sans"`

Font of its title, any that is installed. The default is in the package adwaita-fonts.

### `font_size`

Default: `11`

In points.

### `font_weight`

Default: `"medium"`

One of thin, extralight, light, regular, medium, semibold, bold, extrabold, black.

### `title_align`

Default: `"center"`

"center" or "left". A title that is too long always starts at the left.

### `title_bar_style`

Default: `"plain"`

"plain" or "ascii". With "ascii" the bar is one line of characters, `+==[ title ]====[x]`. The line is `=` on the focused window and `-` on the others. Use a font such as "monospace" with it.

### `title_bar_glow`

Default: `"none"`

A color such as "#ff9f4a" makes the characters of an "ascii" bar swell and glow where the pointer is nearest. "none" keeps them still.

<!-- /settings -->

## Characters in apps

Where an app shows only its plain background, asciiwm can draw characters.

<!-- settings: decorations.app_background, decorations.app_background_strength -->

In `[decorations]`:

### `app_background`

Default: `"plain"`

Characters where an app shows only its plain background, "ascii" or "plain". Text, pictures, lines and small buttons stay as the app draws them. The characters are the lighter of `bg_color` and `fg_color` on a dark app and the darker one on a light app, and they fade out when you zoom out. The window rule `app_background` wins over it. Fullscreen windows, widgets and windows with the decoration "none" are left out.

### `app_background_strength`

Default: `0.3`

How clearly they show, from 0.0 to 1.0.

<!-- /settings -->

`app_background = "plain"` in a [window rule](rules-look.md#characters-in-the-app) leaves one app out.

## Corners and shadow

<!-- settings: decorations.corner_radius, decorations.shadow -->

In `[decorations]`:

### `corner_radius`

Default: `10`

How round the corners are, in pixels. They are square while the window covers the whole screen beside the panels.

### `shadow`

Default: `true`

Windows have a shadow, except while one covers the whole screen beside the panels.

<!-- /settings -->

## Borders

<!-- settings: decorations.border_width, decorations.border_color, decorations.border_color_focused -->

In `[decorations]`:

### `border_width`

Default: `0`

Width of the border, in pixels. 0 is no border, and the mode "none" has none either.

### `border_color`

Default: `"#333333"`

Border of windows without the focus.

### `border_color_focused`

Default: `"#333333"`

Border of the focused window. A color of its own shows where the focus is.

<!-- /settings -->

## Transparency and blur

`asciiwm msg opacity` changes a single open window. Blur shows only behind windows that are
transparent.

<!-- settings: decorations.opacity, decorations.opacity_focused, decorations.blur -->

In `[decorations]`:

### `opacity`

Default: `1.0`

How opaque windows without the focus are, from 0.0 to 1.0. The window rule `opacity` and `asciiwm msg opacity` win over it. Fullscreen windows and widgets stay opaque. With an animated background, every transparent window costs the GPU more.

### `opacity_focused`

Default: `1.0`

The same for the focused window.

### `blur`

Default: `false`

Blur what is behind a transparent window, for all windows. The `blur` rule does it for one. Fullscreen windows and layer surfaces, such as panels, are left out.

**Example: transparent and blurred**

```toml
opacity = 0.85
blur = true
```

<!-- /settings -->

<!-- settings: effects.blur_radius, effects.blur_strength, effects.animate_blur_fps -->

In `[effects]`:

### `blur_radius`

Default: `5`

How many times the blur is applied. More is softer.

### `blur_strength`

Default: `1.5`

How far it spreads each time.

### `animate_blur_fps`

Default: `20`

How many times per second the blur follows a background that moves by itself, such as an animated shader or a live wallpaper, up to 144. 0 doesn't follow it. A pan or a zoom always does.

<!-- /settings -->

## Animations

<!-- settings: effects.animation_speed, effects.animation_scale -->

In `[effects]`:

### `animation_speed`

Default: `0.5`

How fast the animations of windows are, above 0 and up to 1, which is at once.

### `animation_scale`

Default: `0.95`

The size from which a window grows when it opens, and to which it shrinks when it closes. 1 only fades.

<!-- /settings -->
