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
#include <sys/stat.h>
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
#include "brain.h"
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
static void read_rate(void) {
    FILE *f = fopen("scene-rate", "r");
    int rate = 0;
    if (f) {
        if (fscanf(f, "%d", &rate) != 1)
            rate = 0;
        fclose(f);
    }
    fixed_rate = rate >= 10 && rate <= 60 ? rate : 0;
}
static bool battery;
static float waiting;
static int64_t felt;
static const char *proc_file(const char *name) {
    static char path[256];
    const char *base = getenv("AWM_PROC");
    snprintf(path, sizeof path, "%s/%s", base && *base ? base : "/proc", name);
    return path;
}
static void feel_machine(int64_t t) {
    static unsigned long long total0, idle0, stalled0;
    static int64_t own0;
    static bool primed;
    if (t - felt < (primed ? 1000000 : 300000))
        return;
    unsigned long long v[8] = {0}, total = 0, stalled = 0;
    FILE *f = fopen(proc_file("stat"), "r");
    if (!f)
        return;
    int got = fscanf(f, "cpu %llu %llu %llu %llu %llu %llu %llu %llu", v, v + 1, v + 2, v + 3, v + 4, v + 5, v + 6, v + 7);
    fclose(f);
    if (got < 4)
        return;
    for (int i = 0; i < 8; i++)
        total += v[i];
    unsigned long long idle = v[3] + v[4];
    if ((f = fopen(proc_file("pressure/cpu"), "r"))) {
        if (fscanf(f, "some avg10=%*f avg60=%*f avg300=%*f total=%llu", &stalled) != 1)
            stalled = 0;
        fclose(f);
    }
    int64_t own = processor();
    bool fresh = felt && t - felt < 3000000 && total > total0 && idle >= idle0 && stalled >= stalled0;
    if (fresh) {
        float ticks = total - total0;
        busy = sat((ticks - (idle - idle0) - (own - own0) * 1e-6f * sysconf(_SC_CLK_TCK)) / ticks);
        waiting = sat((stalled - stalled0) / (float)(t - felt));
        feel_load(busy, waiting);
    }
    primed = fresh;
    felt = t;
    total0 = total, idle0 = idle, stalled0 = stalled, own0 = own;
}
static void tell(int64_t t, float rate, const char *why) {
    static int fd = -2;
    static float told = -1;
    static const char *said;
    static int64_t last;
    if ((why == said && fabsf(rate - told) < 1) || (last && t - last < 300000 && rate))
        return;
    if (fd == -2) {
        char path[300];
        const char *run = getenv("XDG_RUNTIME_DIR");
        fd = -1;
        if (run) {
            snprintf(path, sizeof path, "%s/awm", run);
            mkdir(path, 0700);
            snprintf(path, sizeof path, "%s/awm/scene-%s", run, target);
            fd = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC | O_NOFOLLOW, 0600);
        }
    }
    told = rate, said = why, last = t;
    if (fd < 0)
        return;
    char line[97];
    snprintf(line, sizeof line, "%.0f %s %.1f %.2f %.0f %.0f %d", rate, why, cost * 1e-3f, brain.excitement, busy * 100, waiting * 100, detail);
    size_t n = strlen(line);
    memset(line + n, ' ', sizeof line - n);
    line[95] = '\n';
    if (pwrite(fd, line, 96, 0) != 96) {
        close(fd);
        fd = -1;
    }
}
static void save_power(bool on) {
    if (saving == on)
        return;
    saving = on;
    if (width)
        set_detail(fixed_detail >= 0 ? fixed_detail : on ? 2 : 0);
}
static bool behind, hiding, over;
static float was_x = -1, was_y = -1, speed;
static int64_t seen;
static struct {
    float x0, y0, x1, y1;
} apps[64];
static int app_count;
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
    app_count = 0;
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
        if (app_count < 64 && !json_object_get_boolean(json_object_object_get(o, "is_widget"))) {
            apps[app_count].x0 = .5 + (x - rx) / sw, apps[app_count].x1 = .5 + (x + rx) / sw;
            apps[app_count].y0 = .5 - (y + ry) / sh, apps[app_count].y1 = .5 - (y - ry) / sh;
            app_count++;
        }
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
        case 'L':
        case 'B':
        case 'M':
            battery = words[i] != 'M';
            save_power(words[i] == 'L');
            break;
        case 'C':
        case 'O':
            hiding = words[i] == 'C';
            behind = behind && hiding;
        }
}
static bool tied(void) {
    return mode == WHEAT || mode == INK || mode == SPIDER || mode == HARP || mode == PUPPET || mode == SNOWGLOBE || mode == SILK || mode == KOI;
}
static void keep_time(int64_t t) {
    static int64_t last;
    static float gap;
    if (mode == EYE)
        return;
    float d = t - last;
    gap = !last || d > 250000 || t >= active_until ? 22000 : gap + (d - gap) * .3f;
    last = t;
    tempo = fminf(gap / 22000, 2.5f);
    if (fabsf(tempo - 1) < .1f)
        tempo = 1;
}
static void watch(float x, float y, bool here, int64_t t) {
    float dt = (t - seen) * 1e-6f;
    speed = here && was_x >= 0 && dt > .002f && dt < .3f ? hypotf(x - was_x, (y - was_y) * height / width) / dt : 0;
    seen = t;
    was_x = here ? x : -1, was_y = here ? y : -1;
    over = false;
    for (int i = 0; here && i < app_count; i++)
        over = over || (x >= apps[i].x0 && x <= apps[i].x1 && y >= apps[i].y0 && y <= apps[i].y1);
}
static void cursor(const char *buf) {
    json_object *o = json_tokener_parse(buf);
    if (!o)
        return;
    json_object *ok = json_object_object_get(o, "Ok"),
                *cur = ok ? json_object_object_get(ok, "Cursor") : NULL, *all = ok ? json_object_object_get(ok, "State") : NULL;
    if (all)
        behind = hidden(all) && hiding;
    if (cur && width && height) {
        float x = json_object_get_double(json_object_object_get(cur, "x"));
        float y = json_object_get_double(json_object_object_get(cur, "y"));
        const char *name = json_object_get_string(json_object_object_get(cur, "output"));
        bool here = !name || !strcmp(name, target);
        if (!here) {
            x = width * .5f;
            y = height * .5f;
        } else {
            x -= chosen->x;
            y -= chosen->y;
        }
        int64_t t = now();
        watch(x / width, y / height, here, t);
        keep_time(t);
        if (aim(x / width, y / height)) {
            redraw = true;
            active_until = t + 230000;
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
            bool active = t < active_until, look = active && t - looked > (behind ? 240000 : 1000000);
            const char *q = look ? "\"State\"\n" : "\"Cursor\"\n";
            if (send(ipc, q, strlen(q), MSG_NOSIGNAL | MSG_DONTWAIT) != (ssize_t)strlen(q))
                break;
            if (look)
                looked = t;
            if (active) {
                moved = t;
                feel_machine(t);
            }
            if (look)
                next = t;
            else if (active) {
                int64_t step = think((struct senses){t, speed, cost * 1e-3f, over, behind, battery, tied()});
                next = t + MAX(mode == EYE && !fixed_rate && brain.rate > 44 ? 16667 : mode == EYE ? 22000 : pace, step);
                tell(t, brain.rate, brain.why);
            } else {
                next = t + (t - moved < 5000000 ? 32000 : 64000);
                tell(t, 0, "still");
            }
            if (slow && !look)
                next = MAX(next, t + 100000);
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
