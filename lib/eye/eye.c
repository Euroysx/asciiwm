// Vermilion: click-through ASCII eye for a nested AsciiWm canvas.
// Two SHM buffers retain their own copy of the lids. Never rewrite a busy
// buffer or ask for a redraw at rest. IPC and Wayland share one poll loop.
#define _GNU_SOURCE
#include "layer.h"
#include "viewporter.h"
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
static int64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000LL + t.tv_nsec / 1000;
}
static float day_seconds(void) { // local time since midnight, for scenes with a real clock
    struct timespec t;
    struct tm tm;
    clock_gettime(CLOCK_REALTIME, &t);
    localtime_r(&t.tv_sec, &tm);
    return tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec + t.tv_nsec * 1e-9f;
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
#include "paint.h"
static struct slot slots[2];
// Detail. A scene costs as much as it has characters, so on a slow processor or a huge
// screen it is drawn smaller, with fewer characters, and the compositor enlarges it.
// Only its own processor time counts, so a busy PC does not make it coarse.
static struct wp_viewporter *viewporter;
static struct wp_viewport *viewport;
static const float details[] = {1, 1.5f, 2, 3};
static int detail, fixed_detail = -1;
static int bw, bh; // size of the picture, in its own pixels
static float cost; // microseconds of processor time per frame, averaged
static int timed, easy;
static int64_t processor(void) {
    struct timespec t;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t);
    return t.tv_sec * 1000000LL + t.tv_nsec / 1000;
}
static void set_detail(int d) {
    if (!viewport || width < 640 || height < 360)
        d = 0; // nothing to win, or nobody to enlarge it
    detail = d;
    cost = timed = easy = 0;
    int w = ceilf(width / details[d]), h = ceilf(height / details[d]);
    if (w == bw && h == bh)
        return;
    bw = w, bh = h, redraw = true;
    if (viewport)
        wp_viewport_set_destination(viewport, width, height);
}
static void weigh(int64_t spent) {
    if (fixed_detail >= 0)
        return;
    timed++;
    cost += (spent - cost) * fmaxf(1.f / timed, .08f);
    if (timed < 6)
        return;
    const int most = sizeof details / sizeof *details - 1;
    float budget = mode == EYE ? 16667 : pace, cells1 = cost * details[detail] * details[detail];
    if (cost > .6f * budget && detail < most) {
        int d = detail + 1;
        while (d < most && cells1 / (details[d] * details[d]) > .4f * budget)
            d++;
        set_detail(d);
    } else if (detail && cells1 / (details[detail - 1] * details[detail - 1]) < .25f * budget) {
        if (++easy > 600) // it was a slow moment, not a slow processor
            set_detail(detail - 1);
    } else
        easy = 0;
}
static void read_detail(void) { // `awm bg detail` writes it
    char word[16] = "";
    FILE *f = fopen("scene-detail", "r");
    if (f) {
        if (fscanf(f, "%15s", word) != 1)
            word[0] = 0;
        fclose(f);
    }
    int was = fixed_detail;
    fixed_detail = !strcmp(word, "full") ? 0 : !strcmp(word, "light") ? 2 : -1;
    if (fixed_detail != was && width)
        set_detail(fixed_detail < 0 ? 0 : fixed_detail);
}
static void free_buffer(void *p, struct wl_buffer *b) { ((struct slot *)p)->busy = false; }
static const struct wl_buffer_listener release = {free_buffer};
static bool allocate(struct slot *s) {
    if (s->w == bw && s->h == bh && s->buf)
        return true;
    if (s->buf) {
        wl_buffer_destroy(s->buf);
        munmap(s->ptr, (size_t)s->w * s->h * 4);
        free(s->cells);
    }
    size_t bytes = (size_t)bw * bh * 4;
    int fd = memfd_create("awm-eye", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, bytes))
        return false;
    *s = (struct slot){.w = bw, .h = bh};
    s->ptr = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (s->ptr == MAP_FAILED)
        return false;
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, bytes);
    close(fd);
    s->buf = wl_shm_pool_create_buffer(pool, 0, bw, bh, bw * 4, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    wl_buffer_add_listener(s->buf, &release, s);
    return true;
}
static void ready(void *p, struct wl_callback *cb, uint32_t t) {
    wl_callback_destroy(cb);
    frame = NULL;
}
static const struct wl_callback_listener frame_listener = {ready};
static void damage(int x, int y, int w, int h) { // in pixels of the picture
    if (wl_surface_get_version(surface) >= WL_SURFACE_DAMAGE_BUFFER_SINCE_VERSION)
        wl_surface_damage_buffer(surface, x, y, w, h);
    else // then it is never enlarged either
        wl_surface_damage(surface, x, y, w, h);
}
static bool repaint(void) {
    if (!redraw || frame || !width || !height)
        return true;
    struct slot *s = slots[0].busy ? &slots[1] : &slots[0];
    if (s->busy)
        return true;
    if (!allocate(s))
        return false;
    int64_t start = now(), work = processor();
    bool first = !s->valid;
    render(s);
    work = processor() - work;
    wl_surface_attach(surface, s->buf, 0, 0);
    // Damage must cover the previous surface too, not just this slot's iris.
    float radius = fminf(bw * .349f, bh * .625f);
    int rx = ceilf(.80f * radius) + CW, ry = ceilf(.43f * radius) + CH;
    if (!first && mode != EYE) {
        if (dmg[2] >= 0)
            damage(dmg[0] * CW, dmg[1] * CH, (dmg[2] - dmg[0] + 1) * CW, (dmg[3] - dmg[1] + 1) * CH);
    } else if (first)
        damage(0, 0, bw, bh);
    else
        damage(bw / 2 - rx, bh / 2 - ry, rx * 2, ry * 2);
    frame = wl_surface_frame(surface);
    wl_callback_add_listener(frame, &frame_listener, NULL);
    wl_surface_commit(surface);
    s->busy = true;
    redraw = false;
    if (trace)
        fprintf(stderr, "paint %ld %d %d %.4f %.4f %ld\n", (long)start, bw, bh, gx, gy,
                (long)(now() - start));
    if (!first) // the first one also makes the scene's tables
        weigh(work);
    return true;
}
static void add(void *p, struct wl_registry *r, uint32_t n, const char *iface, uint32_t version) {
    if (!strcmp(iface, "wl_shm"))
        shm = wl_registry_bind(r, n, &wl_shm_interface, 1);
    if (!strcmp(iface, "wl_compositor"))
        comp = wl_registry_bind(r, n, &wl_compositor_interface, MIN(4, version));
    if (!strcmp(iface, "zwlr_layer_shell_v1"))
        shell = wl_registry_bind(r, n, &zwlr_layer_shell_v1_interface, 1);
    if (!strcmp(iface, "wp_viewporter"))
        viewporter = wl_registry_bind(r, n, &wp_viewporter_interface, 1);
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
    set_detail(fixed_detail < 0 ? detail : fixed_detail);
}
static void closed(void *p, struct zwlr_layer_surface_v1 *l) { running = false; }
static const struct zwlr_layer_surface_v1_listener layer_events = {size_changed, closed};
static int connect_ipc(void) {
    const char *path = getenv("ASCIIWM_SOCKET");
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
        if (aim(x / width, y / height)) {
            redraw = true;
            active_until = now() + 230000;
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
        strcmp(getenv("XDG_CURRENT_DESKTOP"), "asciiwm"))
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
    if (viewporter && wl_surface_get_version(surface) >= WL_SURFACE_DAMAGE_BUFFER_SINCE_VERSION)
        viewport = wp_viewporter_get_viewport(viewporter, surface);
    read_detail();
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
    int64_t next = 0, moved = now();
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
            if (t < active_until)
                moved = t;
            next = t + (t < active_until ? (mode == EYE ? 16667 : pace) : t - moved < 5000000 ? 32000 : 64000);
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
            if (n > 0) {
                if (!selected(argv[1]))
                    break;
                read_detail();
            }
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