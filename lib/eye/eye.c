// Vermilion: click-through ASCII eye for a nested Drift canvas.
// Two SHM buffers retain their own copy of the lids. Never rewrite a busy
// buffer or ask for a redraw at rest. IPC and Wayland share one poll loop.
#define _GNU_SOURCE
#include "layer.h"
#include <cairo/cairo.h>
#include <errno.h>
#include <fcntl.h>
#include <json-c/json.h>
#include <math.h>
#include <poll.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/inotify.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))
static int64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000LL + t.tv_nsec / 1000;
}
static struct wl_compositor *comp;
static struct wl_shm *shm;
static struct wl_surface *surface;
static struct zwlr_layer_shell_v1 *shell;
static struct wl_display *display;
static struct wl_callback *frame;
static int width, height, trace;
static bool running = true, redraw = true;
static int64_t active_until;
static float gx, gy, tx, ty;
struct slot {
    struct wl_buffer *buf;
    uint32_t *ptr;
    int w, h;
    bool busy, valid;
    float x, y;
    uint32_t *cells;
};
static struct slot slots[2];
#define CW 7
#define CH 12
#define GL 16
static const char glyphs[] = " .:-=+?x7$#%&8@M";
static unsigned char atlas[GL][CH][CW];
static void init_font(void) {
    cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, CW, CH);
    cairo_t *cr = cairo_create(s);
    cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, 11);
    for (int k = 0; k < GL; k++) {
        cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
        cairo_paint(cr);
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
        cairo_set_source_rgb(cr, 1, 1, 1);
        char c[] = {glyphs[k], 0};
        cairo_move_to(cr, 0, 10);
        cairo_show_text(cr, c);
        cairo_surface_flush(s);
        for (int j = 0; j < CH; j++)
            memcpy(atlas[k][j],
                   cairo_image_surface_get_data(s) + j * cairo_image_surface_get_stride(s), CW);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(s);
}
static float sat(float a) { return fminf(fmaxf(a, 0), 1); }
static float sq(float x) { return x * x; }
static float rand1(uint32_t a) {
    a ^= a >> 16;
    a *= 0x7feb352d;
    a ^= a >> 15;
    a *= 0x846ca68b;
    a ^= a >> 16;
    return (a & 65535) / 65535.f;
}

#include "scenes.h"
#include "ascii.h"
static void render(struct slot *s) {
    if (mode > KOI) {
        cells_render(s);
        return;
    }
    if (mode != EYE) {
        animate(s);
        return;
    }
    int w = s->w, h = s->h;
    uint32_t *pixels = s->ptr;
    float before_x = s->x, before_y = s->y;
    bool first = !s->valid;
    const float scale = 1 / fminf(w * .349f, h * .625f);
    for (int j = 0; j < h; j += CH)
        for (int i = 0; i < w; i += CW) {
            float x = (i + CW * .5f - w * .5f) * scale, y = (j + CH * .5f - h * .5f) * scale;
            // Update only cells crossed by the old or new iris. Cache the lids and backdrop.
            if (!first && (fabsf(y) > .42f || (sq(x - before_x) + sq(y - before_y) > .154f &&
                                               sq(x - .4f * gx) + sq(y - .122f * gy) > .154f)))
                continue;
            float rough = rand1(j * 7381u + i), l = 1 - x * x;
            float v = y - .069f * x + .018f * sinf(x * 4), top = .368f * l * (1 - .18f * x),
                  bot = .352f * l * (1 + .14f * x);
            float edge = fminf(top + v, bot - v);
            float R = 0, G = 0, B = 0, density = 0;
            if (edge < 0) {
                if (!first)
                    continue;
                float d = -edge, warp = d + .033f * sinf(15 * x + 1.2f * sinf(18 * y)) +
                                        .029f * sinf(26 * y + 7 * x);
                float crease =
                    expf(-sq((warp - .115f) / .044f)) + .57f * expf(-sq((warp - .235f) / .042f));
                float t = expf(-4.6f * d - 1.2f * sq(x)) * (.3f + rough * .65f + 1.3f * crease);
                t *= .53f + .47f * sq(sinf(x * 43 + y * 19 + 1.9f * sinf(21 * x - 16 * y)));
                t += .74f * expf(-sq((d - .034f) / .021f));
                t *= sat((d - .008f) * 37);
                R = 195 * t;
                G = 28 * t * t;
                B = 49 * t;
                density = t * .82f;
            } else {
                float dx = x - gx * .40f, dy = y - gy * .122f;
                float r = sqrtf(dx * dx + dy * dy), a = atan2f(dy, dx);
                float shade = sat(edge * 15) * (.88f + .16f * rough);
                if (r > .389f) {
                    float vein =
                        .77f +
                        .2f * sinf(38 * v + 1.9f * sinf(15 * x) + .56f * sinf(37 * x + 33 * y)) +
                        .11f * rough;
                    float scl = shade * sat(1.45f - 1.48f * fabsf(x)) * vein;
                    R = 248 * scl;
                    G = 213 * scl;
                    B = 219 * scl;
                    density = scl * 1.3f;
                } else {
                    float threads = .45f + .18f * sinf(a * 67 + 4 * r) +
                                    .19f * sinf(123 * a + 2 * sinf(29 * r)) + .22f * rough;
                    float halo = expf(-sq((r - .171f) * 53)) + .68f * expf(-sq((r - .351f) * 64));
                    float in = shade * sat((.386f - r) * 38) * sat((r - .134f) * 92);
                    R = in * (176 + 118 * threads + 72 * halo);
                    G = in * (11 + 85 * halo + 19 * threads);
                    B = in * (32 + 75 * halo);
                    density = in * (.62f + .52f * threads + .40f * halo);
                    float glint = sat((.048f - hypotf(dx + .141f, dy + .129f)) * 100) +
                                  sat((.021f - hypotf(dx + .071f, dy + .17f)) * 120);
                    R += 238 * glint;
                    G += 213 * glint;
                    B += 227 * glint;
                    density += glint;
                }
            }
            int k = (int)(sat(density) * 14.9f + rough * .95f);
            int red = (int)fminf(R, 250), green = (int)fminf(G, 252), blue = (int)fminf(B, 252);
            int rows = MIN(CH, h - j), cols = MIN(CW, w - i);
            for (int b = 0; b < rows; b++) {
                uint32_t *row = pixels + (j + b) * w + i;
                for (int c = 0; c < cols; c++) {
                    int m = atlas[k][b][c];
                    row[c] = 0xff030205u + ((red * m >> 8) << 16) + ((green * m >> 8) << 8) +
                             (blue * m >> 8);
                }
            }
        }

    s->valid = true;
    s->x = .4f * gx;
    s->y = .122f * gy;
}
static void free_buffer(void *p, struct wl_buffer *b) { ((struct slot *)p)->busy = false; }
static const struct wl_buffer_listener release = {free_buffer};
static bool allocate(struct slot *s) {
    if (s->w == width && s->h == height && s->buf)
        return true;
    if (s->buf) {
        wl_buffer_destroy(s->buf);
        munmap(s->ptr, (size_t)s->w * s->h * 4);
        free(s->cells);
    }
    size_t bytes = (size_t)width * height * 4;
    int fd = memfd_create("drift-eye", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, bytes))
        return false;
    *s = (struct slot){.w = width, .h = height};
    s->ptr = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (s->ptr == MAP_FAILED)
        return false;
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, bytes);
    close(fd);
    s->buf = wl_shm_pool_create_buffer(pool, 0, width, height, width * 4, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    wl_buffer_add_listener(s->buf, &release, s);
    return true;
}
static void ready(void *p, struct wl_callback *cb, uint32_t t) {
    wl_callback_destroy(cb);
    frame = NULL;
}
static const struct wl_callback_listener frame_listener = {ready};
static bool repaint(void) {
    if (!redraw || frame || !width || !height)
        return true;
    struct slot *s = slots[0].busy ? &slots[1] : &slots[0];
    if (s->busy)
        return true;
    if (!allocate(s))
        return false;
    int64_t start = now();
    bool first = !s->valid;
    render(s);
    wl_surface_attach(surface, s->buf, 0, 0);
    // Damage must cover the previous surface too, not just this slot's iris.
    float radius = fminf(width * .349f, height * .625f);
    int rx = ceilf(.80f * radius) + CW, ry = ceilf(.43f * radius) + CH;
    if (!first && mode > KOI) {
        if (dmg[2] >= 0)
            wl_surface_damage(surface, dmg[0] * CW, dmg[1] * CH, (dmg[2] - dmg[0] + 1) * CW,
                              (dmg[3] - dmg[1] + 1) * CH);
    } else if (first || mode != EYE)
        wl_surface_damage(surface, 0, 0, width, height);
    else
        wl_surface_damage(surface, width / 2 - rx, height / 2 - ry, rx * 2, ry * 2);
    frame = wl_surface_frame(surface);
    wl_callback_add_listener(frame, &frame_listener, NULL);
    wl_surface_commit(surface);
    s->busy = true;
    redraw = false;
    if (trace)
        fprintf(stderr, "paint %ld %d %d %.4f %.4f %ld\n", (long)start, width, height, gx, gy,
                (long)(now() - start));
    return true;
}
static void add(void *p, struct wl_registry *r, uint32_t n, const char *iface, uint32_t version) {
    if (!strcmp(iface, "wl_shm"))
        shm = wl_registry_bind(r, n, &wl_shm_interface, 1);
    if (!strcmp(iface, "wl_compositor"))
        comp = wl_registry_bind(r, n, &wl_compositor_interface, MIN(4, version));
    if (!strcmp(iface, "zwlr_layer_shell_v1"))
        shell = wl_registry_bind(r, n, &zwlr_layer_shell_v1_interface, 1);
}
static void removed(void *p, struct wl_registry *r, uint32_t n) {}
static const struct wl_registry_listener registry_events = {add, removed};
static void size_changed(void *p, struct zwlr_layer_surface_v1 *l, uint32_t serial, uint32_t w,
                         uint32_t h) {
    zwlr_layer_surface_v1_ack_configure(l, serial);
    if (!w || !h || w > 16384 || h > 16384 || (uint64_t)w * h > 33554432) {
        running = false;
        return;
    }
    width = w;
    height = h;
    redraw = true;
}
static void closed(void *p, struct zwlr_layer_surface_v1 *l) { running = false; }
static const struct zwlr_layer_surface_v1_listener layer_events = {size_changed, closed};
static int connect_ipc(void) {
    const char *path = getenv("DRIFTWM_SOCKET");
    struct sockaddr_un sa = {.sun_family = AF_UNIX};
    if (!path || strlen(path) >= sizeof sa.sun_path)
        return -1;
    strcpy(sa.sun_path, path);
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0 || connect(fd, (void *)&sa, sizeof sa))
        return -1;
    struct ucred a, b;
    socklen_t len = sizeof a;
    if (getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &a, &len) ||
        getsockopt(wl_display_get_fd(display), SOL_SOCKET, SO_PEERCRED, &b, &len) ||
        a.uid != getuid() || a.pid != b.pid)
        return -1;
    return fd;
}
static bool selected(const char *asset) {
    FILE *f = fopen("config.toml", "r");
    if (!f)
        return false;
    char line[8192];
    bool bg = false, match = false, wallpaper = false;
    while (fgets(line, sizeof line, f)) {
        if (line[0] == '[') {
            if (bg)
                break;
            bg = !strncmp(line, "[background]", 12);
        }
        if (bg && !strncmp(line, "path = \"", 8))
            match = !strncmp(line + 8, asset, strlen(asset)) && line[8 + strlen(asset)] == '"';
        if (bg && !strncmp(line, "type = \"wallpaper\"", 18))
            wallpaper = true;
    }
    fclose(f);
    return match && wallpaper;
}
static void cursor(const char *buf) {
    json_object *o = json_tokener_parse(buf);
    if (!o)
        return;
    json_object *ok = json_object_object_get(o, "Ok"),
                *cur = ok ? json_object_object_get(ok, "Cursor") : NULL;
    if (cur && width && height) {
        float x = json_object_get_double(json_object_object_get(cur, "x"));
        float y = json_object_get_double(json_object_object_get(cur, "y"));
        if (mode != EYE) {
            if (track(x / width, y / height) || alive) {
                redraw = true;
                active_until = now() + 230000;
            }
            json_object_put(o);
            return;
        }
        tx = tanhf(2.7f * (x / width - .5f));
        ty = tanhf(3.2f * (y / height - .5f));
        if (fabsf(tx - gx) + fabsf(ty - gy) > .003f) {
            active_until = now() + 230000;
            gx += .62f * (tx - gx);
            gy += .62f * (ty - gy);
            redraw = true;
        }
    }
    json_object_put(o);
}
int main(int argc, char **argv) {
    init_font();
    if ((argc == 2 || argc == 3) && !strcmp(argv[1], "--still")) {
        if (argc == 3 && !choose(argv[2]))
            return 1;
        struct slot s = {.w = 1920, .h = 1036, .ptr = calloc(1920 * 1036, 4)};
        if (!s.ptr)
            return 1;
        render(&s);
        cairo_surface_t *img = cairo_image_surface_create_for_data(
            (unsigned char *)s.ptr, CAIRO_FORMAT_RGB24, s.w, s.h, 4 * s.w);
        int rc = cairo_surface_write_to_png(img, "eye.png");
        cairo_surface_destroy(img);
        free(s.ptr);
        return rc;
    }
    if (argc != 2 || strlen(argv[1]) > 4096 || !getenv("XDG_CURRENT_DESKTOP") ||
        strcmp(getenv("XDG_CURRENT_DESKTOP"), "driftwm"))
        return 2;
    if (!choose(argv[1]))
        return 2;
    if (mode != EYE) {
        int priority = nice(5);
        (void)priority;
    }
    trace = getenv("EYE_STATS") != NULL;
    int notify = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    if (notify < 0 ||
        inotify_add_watch(notify, ".", IN_CLOSE_WRITE | IN_MOVED_TO | IN_DELETE_SELF) < 0)
        return 2;
    if (!selected(argv[1]))
        return 0;
    int lock = open(".eye.lock", O_CLOEXEC | O_CREAT | O_RDWR | O_NOFOLLOW, 0600);
    if (lock < 0)
        return 2;
    for (int trial = 0; flock(lock, LOCK_EX | LOCK_NB) < 0; trial++) {
        // The previous instance may be mid-render (a first frame can take
        // hundreds of ms while it caches sprites), so wait up to ~6 s.
        if (trial >= 400 || errno != EWOULDBLOCK || !selected(argv[1]))
            return 0;
        usleep(15000);
    }
    if (!selected(argv[1]))
        return 0;
    display = wl_display_connect(NULL);
    if (!display)
        return 3;
    int ipc = connect_ipc();
    if (ipc < 0)
        return 4;
    struct wl_registry *r = wl_display_get_registry(display);
    wl_registry_add_listener(r, &registry_events, NULL);
    if (wl_display_roundtrip(display) < 0 || !shm || !shell || !comp)
        return 5;
    surface = wl_compositor_create_surface(comp);
    struct zwlr_layer_surface_v1 *l = zwlr_layer_shell_v1_get_layer_surface(
        shell, surface, NULL, ZWLR_LAYER_SHELL_V1_LAYER_BOTTOM, layers[mode]);
    zwlr_layer_surface_v1_add_listener(l, &layer_events, NULL);
    zwlr_layer_surface_v1_set_anchor(
        l, ZWLR_LAYER_SURFACE_V1_ANCHOR_TOP | ZWLR_LAYER_SURFACE_V1_ANCHOR_BOTTOM |
               ZWLR_LAYER_SURFACE_V1_ANCHOR_LEFT | ZWLR_LAYER_SURFACE_V1_ANCHOR_RIGHT);
    zwlr_layer_surface_v1_set_size(l, 0, 0);
    zwlr_layer_surface_v1_set_exclusive_zone(l, -1);
    zwlr_layer_surface_v1_set_keyboard_interactivity(
        l, ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE);
    struct wl_region *empty = wl_compositor_create_region(comp);
    wl_surface_set_input_region(surface, empty);
    wl_region_destroy(empty);
    wl_surface_commit(surface);
    struct pollfd fds[] = {
        {wl_display_get_fd(display), POLLIN, 0}, {ipc, POLLIN, 0}, {notify, POLLIN, 0}};
    char buf[2048];
    size_t used = 0;
    bool pending = false;
    int64_t next = 0;
    while (running) {
        if (wl_display_dispatch_pending(display) < 0 || !repaint())
            break;
        fds[0].events = POLLIN;
        if (wl_display_flush(display) < 0) {
            if (errno != EAGAIN)
                break;
            fds[0].events |= POLLOUT;
        }
        int64_t t = now();
        if (!pending && t >= next) {
            const char q[] = "\"Cursor\"\n";
            if (send(ipc, q, sizeof q - 1, MSG_NOSIGNAL | MSG_DONTWAIT) != (ssize_t)sizeof q - 1)
                break;
            // Keep motion bounded, and sample only position at rest.
            next = t + (t < active_until ? (mode == EYE ? 16667 : 22000) : 32000);
            pending = true;
        }
        int rc = poll(fds, 3, pending ? -1 : MAX(0, (next - t + 999) / 1000));
        if (rc < 0) {
            if (errno == EINTR)
                continue;
            break;
        }
        if ((fds[0].revents | fds[1].revents | fds[2].revents) & (POLLHUP | POLLERR | POLLNVAL))
            break;
        if ((fds[0].revents & POLLIN) && wl_display_dispatch(display) < 0)
            break;
        if (fds[2].revents & POLLIN) {
            char scratch[8192];
            ssize_t n = read(notify, scratch, sizeof scratch);
            if (n > 0 && !selected(argv[1]))
                break;
        }
        if (fds[1].revents & POLLIN) {
            ssize_t n = recv(ipc, buf + used, sizeof buf - 1 - used, MSG_DONTWAIT);
            if (n <= 0)
                break;
            used += n;
            buf[used] = 0;
            if (strchr(buf, '\n')) {
                cursor(buf);
                used = 0;
                pending = false;
            }
        }
    }
    wl_display_disconnect(display);
    return 0;
}