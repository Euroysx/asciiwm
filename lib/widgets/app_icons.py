"""Small, full-colour ASCII icons. Keep the native picture for pointer inspection."""
from functools import lru_cache

from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Gtk


# Three pixels across, four down. One pixel of leading keeps lines separate.
FONT = {
    '.': (0, 0, 0, 2), ':': (0, 2, 0, 2), '-': (0, 0, 7, 0),
    '_': (0, 0, 0, 7), '|': (2, 2, 2, 2), '+': (0, 2, 7, 2),
    '/': (1, 2, 2, 4), '\\': (4, 2, 2, 1), '=': (0, 7, 0, 7),
    'x': (0, 5, 2, 5), 'o': (0, 2, 5, 2), '*': (5, 2, 7, 5),
    '%': (5, 1, 4, 5), 'O': (2, 5, 5, 2), '#': (5, 7, 5, 7),
    '@': (7, 5, 4, 7), 'M': (5, 7, 5, 5),
}
MASKS = {ch: tuple(y*3+x for y, row in enumerate(rows) for x in range(3) if row & (4 >> x))
         for ch, rows in FONT.items()}


def letters(pix, size):
    """Match edges to strokes, flat regions to ink density. Never flood the transparent margin."""
    scale = min(size / pix.get_width(), size / pix.get_height())
    w, h = max(1, round(scale*pix.get_width())), max(1, round(scale*pix.get_height()))
    small = pix.scale_simple(w, h, GdkPixbuf.InterpType.BILINEAR)
    if not small.get_has_alpha():
        small = small.add_alpha(False, 0, 0, 0)
    src, stride = small.get_pixels(), small.get_rowstride()
    rgba = bytearray(size*size*4)
    bright = [0] * (size*size)
    for y in range(h):
        start = (y+(size-h)//2)*size + (size-w)//2
        rgba[start*4:(start+w)*4] = src[y*stride:y*stride+w*4]
        for i in range(start, start+w):
            r, g, b, a = rgba[4*i:4*i+4]
            bright[i] = (72 + (r*3 + g*5 + b*2)//14)*a//255
    for y in range(0, size, 5):
        for x in range(0, size, 3):
            cells = [(y+j)*size+x+i if x+i < size and y+j < size else -1
                     for j in range(4) for i in range(3)]
            ink = [bright[i] if i >= 0 else 0 for i in cells]
            if not max(ink):
                continue
            avg = sum(ink)//12
            if max(ink)-min(ink) > 45:
                mask = max(MASKS.values(), key=lambda m: sum(ink[j]-avg for j in m))
            else:
                mask = MASKS['.:+ox%O*M@#'[min(10, avg//23)]]
            for j, i in enumerate(cells):
                if i < 0:
                    continue
                if j in mask:
                    for k in range(4*i, 4*i+3):
                        rgba[k] = min(255, 34 + rgba[k]*6//5)
                else:
                    rgba[4*i+3] = rgba[4*i+3]*2//5
        if y+4 < size:
            for i in range((y+4)*size, (y+5)*size):
                rgba[4*i+3] //= 4
    return Gdk.MemoryTexture.new(size, size, Gdk.MemoryFormat.R8G8B8A8, GLib.Bytes.new(bytes(rgba)), size*4)


@lru_cache(maxsize=160)
def themed(uri, size):
    file = Gio.File.new_for_uri(uri)
    if file.get_uri_scheme() not in ('file', 'resource'):
        return None
    stream = file.read(None)
    try:
        return letters(GdkPixbuf.Pixbuf.new_from_stream_at_scale(stream, size*2, size*2, True), size)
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
        source = theme.lookup_by_gicon(icon, size, 1, image.get_direction(), Gtk.IconLookupFlags.FORCE_REGULAR)
    if isinstance(source, Gtk.IconPaintable) and source.get_file() and not source.is_symbolic():
        return themed(source.get_file().get_uri(), size)


class Icon(Gtk.Stack):
    """Switch on the whole button, not just the tiny part under the pointer."""
    def __init__(self, button, size):
        super().__init__()
        self.original, self.art = Gtk.Image(pixel_size=size), Gtk.Image(pixel_size=size)
        self.add_child(self.original)
        self.add_child(self.art)
        self.motion = Gtk.EventControllerMotion()
        self.motion.connect('notify::contains-pointer', self.show_icon)
        button.add_controller(self.motion)

    def refresh(self):
        try:
            art = texture(self.original)
        except (GLib.Error, ValueError, TypeError):
            art = None
        self.art.set_from_paintable(art)
        self.show_icon()
        return art is not None

    def show_icon(self, *_):
        plain = self.motion.contains_pointer() or self.art.get_paintable() is None
        self.set_visible_child(self.original if plain else self.art)
