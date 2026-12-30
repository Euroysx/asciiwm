from functools import lru_cache
from weakref import WeakSet
from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Gtk
from glyphs import app

import awmlib as dl
import tint


icons = WeakSet()


def toned(grid):
    """The same characters, dark enough to see on a light bar."""
    if dl.light():
        grid.cells = {at: (s, tuple(bytes.fromhex(dl.shade('#%02x%02x%02x' % tuple(c))[1:]))) for at, (s, c) in grid.cells.items()}
    return grid


def switched():
    themed.cache_clear()
    for icon in list(icons):
        icon.refresh(*icon.last)


def letters(pix, size, name=''):
    surface = toned(app(pix, size, name)).render(size)
    return Gdk.MemoryTexture.new(
        size,
        size,
        Gdk.MemoryFormat.B8G8R8A8_PREMULTIPLIED,
        GLib.Bytes.new(bytes(surface.get_data())),
        surface.get_stride(),
    )


@lru_cache(maxsize=160)
def themed(uri, size):
    file = Gio.File.new_for_uri(uri)
    if file.get_uri_scheme() not in ('file', 'resource'):
        return None
    stream = file.read(None)
    try:
        return letters(
            GdkPixbuf.Pixbuf.new_from_stream_at_scale(stream, size * 2, size * 2, True),
            size,
            file.get_basename().rsplit('.', 1)[0],
        )
    finally:
        stream.close(None)


def texture(image):
    size = image.get_pixel_size()
    source = image.get_paintable()
    if isinstance(source, Gdk.Texture):
        return letters(Gdk.pixbuf_get_from_texture(source), size)
    icon = image.get_gicon()
    if not icon and image.get_icon_name():
        icon = Gio.ThemedIcon.new(image.get_icon_name())
    if icon:
        theme = Gtk.IconTheme.get_for_display(image.get_display())
        source = theme.lookup_by_gicon(
            icon, size, 1, image.get_direction(), Gtk.IconLookupFlags.FORCE_REGULAR
        )
    if (
        isinstance(source, Gtk.IconPaintable)
        and source.get_file()
        and source.get_icon_name() != 'image-missing'
    ):
        return themed(source.get_file().get_uri(), size)


class Icon(Gtk.Stack):
    def __init__(self, button, size):
        super().__init__()
        self.original, self.art = Gtk.Image(pixel_size=size), Gtk.Image(pixel_size=size)
        self.add_child(self.original)
        self.add_child(self.art)
        self.monogram = True
        self.set_visible_child(self.art)
        self.motion = Gtk.EventControllerMotion()
        self.motion.connect('notify::contains-pointer', self.show_icon)
        button.add_controller(self.motion)
        self.last = '', False
        icons.add(self)
        if switched not in tint.callers:
            tint.changed(switched)

    def show_icon(self, *_):
        preview = not self.monogram and self.motion.contains_pointer()
        self.set_visible_child(self.original if preview else self.art)

    def refresh(self, identity='', missing=False):
        self.last = identity, missing
        try:
            art = None if missing else texture(self.original)
        except (GLib.Error, ValueError, TypeError):
            art = None
        self.monogram = art is None
        if self.monogram:
            import hashlib
            from glyphs import Grid, WHITE, rgb

            size = self.original.get_pixel_size()
            icon = self.original.get_gicon()
            key = identity or (icon.to_string() if icon else '') or 'App'
            signature = hashlib.blake2s(key.encode(), digest_size=3).digest()
            accent = rgb(('81e8ff', '9effbe', 'ff95ba', 'e1b2ff', 'ffd480', '8cbaff')[signature[0] % 6])
            initials = ''.join(ch for ch in key.upper() if ch.isascii() and ch.isalnum())[:2]
            if not initials:
                initials = signature.hex()[:2].upper()
            grid = Grid(4, 3)
            grid.center(0, '+--+', accent)
            grid.center(1, initials, WHITE)
            grid.center(2, '+--+', accent)
            s = toned(grid).render(size)
            art = Gdk.MemoryTexture.new(
                size,
                size,
                Gdk.MemoryFormat.B8G8R8A8_PREMULTIPLIED,
                GLib.Bytes.new(bytes(s.get_data())),
                s.get_stride(),
            )
        self.art.set_from_paintable(art)
        self.show_icon()
        return True
