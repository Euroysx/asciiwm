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
static float day_seconds(void) {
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
#include "sheet.h"
static const char *target;
static struct screen {
    struct wl_output *output;
    uint32_t id;
    int32_t x, y;
    struct screen *next;
} *screens, *chosen;

static void geometry(void *data, struct wl_output *out, int32_t x, int32_t y, int32_t w, int32_t h,
                     int32_t subpixel, const char *make, const char *model, int32_t transform) {
    struct screen *screen = data;
    screen->x = x;
    screen->y = y;
}
static void output_name(void *data, struct wl_output *out, const char *name) {
    if (!strcmp(target, name))
        chosen = data;
}
static void output_mode(void *data, struct wl_output *out, uint32_t flags, int32_t w, int32_t h, int32_t hz) {}
static void output_done(void *data, struct wl_output *out) {}
static void output_scale(void *data, struct wl_output *out, int32_t scale) {}
static void description(void *data, struct wl_output *out, const char *text) {}
static const struct wl_output_listener events = {
    .geometry = geometry, .mode = output_mode, .done = output_done, .scale = output_scale,
    .name = output_name, .description = description};

static void add(void *p, struct wl_registry *r, uint32_t n, const char *iface, uint32_t version) {
    if (!strcmp(iface, "wl_output") && version >= 4) {
        struct screen *item = calloc(1, sizeof *item);
        if (!item)
            return;
        item->id = n;
        item->next = screens;
        screens = item;
        item->output = wl_registry_bind(r, n, &wl_output_interface, 4);
        wl_output_add_listener(item->output, &events, item);
    }
    if (!strcmp(iface, "wl_shm"))
        shm = wl_registry_bind(r, n, &wl_shm_interface, 1);
    if (!strcmp(iface, "wl_compositor"))
        comp = wl_registry_bind(r, n, &wl_compositor_interface, MIN(4, version));
    if (!strcmp(iface, "zwlr_layer_shell_v1"))
        shell = wl_registry_bind(r, n, &zwlr_layer_shell_v1_interface, 1);
    if (!strcmp(iface, "wp_viewporter"))
        viewporter = wl_registry_bind(r, n, &wp_viewporter_interface, 1);
}
static void removed(void *p, struct wl_registry *r, uint32_t n) {
    for (struct screen **link = &screens; *link; link = &(*link)->next) {
        struct screen *item = *link;
        if (item->id != n)
            continue;
        if (item == chosen) {
            running = false;
            return;
        }
        *link = item->next;
        wl_output_release(item->output);
        free(item);
        return;
    }
}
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
    set_detail(fixed_detail >= 0 ? fixed_detail : saving ? 2 : detail);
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
static int64_t slowest = 33333;
static void read_rate(void) {
    FILE *f = fopen("scene-rate", "r");
    int rate = 0;
    if (f) {
        if (fscanf(f, "%d", &rate) != 1)
            rate = 0;
        fclose(f);
    }
    slowest = rate >= 10 && rate <= 60 ? 1000000 / rate : 33333;
}
static void save_power(bool on) {
    if (saving == on)
        return;
    saving = on;
    if (width)
        set_detail(fixed_detail >= 0 ? fixed_detail : on ? 2 : 0);
}
static bool behind, hiding;
static double reach(json_object *o, const char *key, int i) {
    json_object *list = json_object_object_get(o, key);
    return list ? json_object_get_double(json_object_array_get_idx(list, i)) : 0;
}
static bool hidden(json_object *state) {
    json_object *outputs = json_object_object_get(state, "outputs"), *windows = json_object_object_get(state, "windows"), *mine = NULL;
    for (size_t i = 0; outputs && i < json_object_array_length(outputs); i++) {
        json_object *o = json_object_array_get_idx(outputs, i);
        const char *name = json_object_get_string(json_object_object_get(o, "name"));
        if (name && !strcmp(name, target))
            mine = o;
    }
    double zoom = mine ? json_object_get_double(json_object_object_get(mine, "zoom")) : 0;
    if (zoom <= 0 || !windows)
        return false;
    enum { ACROSS = 48, DOWN = 27 };
    bool under[DOWN][ACROSS] = {0};
    int count = 0;
    double cx = reach(mine, "camera", 0), cy = reach(mine, "camera", 1);
    double sw = reach(mine, "size", 0) / zoom, sh = reach(mine, "size", 1) / zoom;
    for (size_t i = 0; i < json_object_array_length(windows); i++) {
        json_object *o = json_object_array_get_idx(windows, i);
        double x = reach(o, "position", 0) - cx, y = reach(o, "position", 1) - cy;
        double rx = reach(o, "size", 0) / 2, ry = reach(o, "size", 1) / 2;
        for (int j = 0; j < DOWN; j++)
            for (int k = 0; k < ACROSS; k++)
                if (!under[j][k] && fabs(((k + .5) / ACROSS - .5) * sw - x) <= rx && fabs((.5 - (j + .5) / DOWN) * sh - y) <= ry)
                    under[j][k] = true, count++;
    }
    return count >= .85 * ACROSS * DOWN;
}
static void obey(const char *words, ssize_t n) {
    for (ssize_t i = 0; i < n; i++)
        switch (words[i]) {
        case 'B':
        case 'M':
            save_power(words[i] == 'B');
            break;
        case 'C':
        case 'O':
            hiding = words[i] == 'C';
            behind = behind && hiding;
        }
}
static void cursor(const char *buf) {
    json_object *o = json_tokener_parse(buf);
    if (!o)
        return;
    json_object *ok = json_object_object_get(o, "Ok"),
                *cur = ok ? json_object_object_get(ok, "Cursor") : NULL, *all = ok ? json_object_object_get(ok, "State") : NULL;
    if (all)
        behind = hiding && hidden(all);
    if (cur && width && height) {
        float x = json_object_get_double(json_object_object_get(cur, "x"));
        float y = json_object_get_double(json_object_object_get(cur, "y"));
        const char *name = json_object_get_string(json_object_object_get(cur, "output"));
        if (name && strcmp(name, target)) {
            x = width * .5f;
            y = height * .5f;
        } else {
            x -= chosen->x;
            y -= chosen->y;
        }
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
    if (argc != 4 || strlen(argv[1]) > 4096 || !getenv("XDG_CURRENT_DESKTOP") ||
        strcmp(getenv("XDG_CURRENT_DESKTOP"), "asciiwm"))
        return 2;
    if (!choose(argv[1]))
        return 2;
    if (mode != EYE) {
        int priority = nice(5);
        (void)priority;
    }
    trace = getenv("EYE_STATS") != NULL;
    target = argv[2];
    bool still = !strcmp(argv[3], "still"), slow = !strcmp(argv[3], "slow");
    display = wl_display_connect(NULL);
    if (!display)
        return 3;
    int ipc = connect_ipc();
    if (ipc < 0)
        return 4;
    struct wl_registry *r = wl_display_get_registry(display);
    wl_registry_add_listener(r, &registry_events, NULL);
    if (wl_display_roundtrip(display) < 0 || !shm || !shell || !comp ||
        wl_display_roundtrip(display) < 0 || !chosen || !running)
        return 5;
    surface = wl_compositor_create_surface(comp);
    if (viewporter && wl_surface_get_version(surface) >= WL_SURFACE_DAMAGE_BUFFER_SINCE_VERSION)
        viewport = wp_viewporter_get_viewport(viewporter, surface);
    read_detail();
    read_rate();
    struct zwlr_layer_surface_v1 *l = zwlr_layer_shell_v1_get_layer_surface(
        shell, surface, chosen->output, ZWLR_LAYER_SHELL_V1_LAYER_BOTTOM, layers[mode]);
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
        {wl_display_get_fd(display), POLLIN, 0}, {ipc, POLLIN, 0}, {STDIN_FILENO, POLLIN, 0}};
    size_t used = 0, room = 65536;
    char *buf = malloc(room);
    if (!buf)
        return 6;
    bool pending = false;
    int64_t next = 0, moved = now(), looked = 0;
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
        if (!still && !pending && t >= next) {
            bool look = hiding && t < active_until && t - looked > (behind ? 240000 : 1000000);
            const char *q = look ? "\"State\"\n" : "\"Cursor\"\n";
            if (send(ipc, q, strlen(q), MSG_NOSIGNAL | MSG_DONTWAIT) != (ssize_t)strlen(q))
                break;
            if (look)
                looked = t;
            if (t < active_until)
                moved = t;
            int64_t natural = mode == EYE ? 16667 : pace;
            int64_t step = MAX(natural, behind ? 200000 : saving ? MAX(50000, slowest) : slowest);
            next = t + (look ? 0 : t < active_until ? step : t - moved < 5000000 ? 32000 : 64000);
            if (slow && !look)
                next = MAX(next, t + 100000);
            tempo = mode == EYE || t >= active_until ? 1 : fminf(MAX(step, slow ? 100000 : 0) / 22000.f, 2.5f);
            pending = true;
        }
        int rc = poll(fds, 3, still || pending ? -1 : MAX(0, (next - t + 999) / 1000));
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
            char words[16];
            ssize_t n = read(STDIN_FILENO, words, sizeof words);
            if (n <= 0)
                break;
            obey(words, n);
        }
        if (fds[1].revents & POLLIN) {
            ssize_t n = recv(ipc, buf + used, room - 1 - used, MSG_DONTWAIT);
            if (n <= 0)
                break;
            used += n;
            buf[used] = 0;
            if (strchr(buf, '\n')) {
                cursor(buf);
                used = 0;
                pending = false;
            } else if (used > room / 2) {
                char *more = realloc(buf, room *= 2);
                if (!more)
                    break;
                buf = more;
            }
        }
    }
    wl_display_disconnect(display);
    return 0;
}
