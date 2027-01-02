#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/inotify.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include "gamma.h"

#undef MIN
#undef MAX
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))

enum { DAY = 6500 };
struct screen {
    struct wl_output *output;
    struct zwlr_gamma_control_v1 *control;
    uint32_t name, size;
    struct screen *next;
};
static struct screen *screens;
static struct zwlr_gamma_control_manager_v1 *manager;
static float warmth = DAY;
static int gain = 100;
static bool refused;
static volatile sig_atomic_t stopped;

static void stop(int n) { (void)n; stopped = 1; }

static void light(float kelvin, float out[3]) {
    float t = kelvin / 100;
    out[0] = t <= 66 ? 255 : 329.698727f * powf(t - 60, -.1332047592f);
    out[1] = t <= 66 ? 99.4708025861f * logf(t) - 161.1195681661f : 288.1221695283f * powf(t - 60, -.0755148492f);
    out[2] = t >= 66 ? 255 : t <= 19 ? 0 : 138.5177312231f * logf(t - 10) - 305.0447927307f;
    for (int i = 0; i < 3; i++)
        out[i] = fminf(fmaxf(out[i], 0), 255);
}

static void apply(struct screen *s) {
    if (!s->control || !s->size)
        return;
    size_t bytes = s->size * 3 * sizeof(uint16_t);
    int fd = memfd_create("awm-night", MFD_CLOEXEC);
    uint16_t *ramp = MAP_FAILED;
    if (fd >= 0 && !ftruncate(fd, bytes))
        ramp = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (ramp != MAP_FAILED) {
        float now[3], day[3];
        light(warmth, now);
        light(DAY, day);
        for (int c = 0; c < 3; c++)
            for (uint32_t i = 0; i < s->size; i++)
                ramp[c * s->size + i] = lrintf(65535.f * (gain / 100.f) * i / MAX(1u, s->size - 1) * fminf(1, now[c] / day[c]));
        munmap(ramp, bytes);
        zwlr_gamma_control_v1_set_gamma(s->control, fd);
    }
    if (fd >= 0)
        close(fd);
}

static void sized(void *data, struct zwlr_gamma_control_v1 *control, uint32_t size) {
    (void)control;
    struct screen *s = data;
    s->size = size <= 1 << 16 ? size : 0;
    apply(s);
}
static void failed(void *data, struct zwlr_gamma_control_v1 *control) {
    struct screen *s = data;
    zwlr_gamma_control_v1_destroy(control);
    s->control = NULL;
    s->size = 0;
    refused = true;
}
static const struct zwlr_gamma_control_v1_listener controls = {sized, failed};

static void take(struct screen *s) {
    if (!manager || s->control)
        return;
    s->control = zwlr_gamma_control_manager_v1_get_gamma_control(manager, s->output);
    zwlr_gamma_control_v1_add_listener(s->control, &controls, s);
}

static void appeared(void *data, struct wl_registry *registry, uint32_t name, const char *kind, uint32_t version) {
    (void)data;
    (void)version;
    if (!strcmp(kind, wl_output_interface.name)) {
        struct screen *s = calloc(1, sizeof *s);
        if (!s)
            return;
        s->name = name;
        s->output = wl_registry_bind(registry, name, &wl_output_interface, 1);
        s->next = screens;
        screens = s;
        take(s);
    } else if (!strcmp(kind, zwlr_gamma_control_manager_v1_interface.name)) {
        manager = wl_registry_bind(registry, name, &zwlr_gamma_control_manager_v1_interface, 1);
        for (struct screen *s = screens; s; s = s->next)
            take(s);
    }
}
static void vanished(void *data, struct wl_registry *registry, uint32_t name) {
    (void)data;
    (void)registry;
    for (struct screen **at = &screens; *at; at = &(*at)->next)
        if ((*at)->name == name) {
            struct screen *s = *at;
            *at = s->next;
            if (s->control)
                zwlr_gamma_control_v1_destroy(s->control);
            wl_output_destroy(s->output);
            free(s);
            return;
        }
}
static const struct wl_registry_listener registries = {appeared, vanished};

static bool wish(const char *path, int *kelvin, int *from, int *until) {
    FILE *f = fopen(path, "re");
    int on = 0, percent = 100;
    int count = f ? fscanf(f, "%d %d %d %d %d", &on, kelvin, from, until, &percent) : 0;
    gain = MIN(100, MAX(25, percent));
    if (f)
        fclose(f);
    *kelvin = MIN(MAX(*kelvin, 1500), DAY);
    return count >= 4 && on;
}

static void zone(void) {
    static bool ours;
    if (getenv("TZ") && !ours)
        return;
    ours = true;
    setenv("TZ", ":/etc/localtime", 1);
    tzset();
    unsetenv("TZ");
    tzset();
}

static double seconds(void) {
    struct timespec t;
    clock_gettime(CLOCK_BOOTTIME, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

int main(int argc, char **argv) {
    if (argc != 3) {
        fputs("Usage: awm-night WISH LOCK\n", stderr);
        return 2;
    }
    int lock = open(argv[2], O_RDWR | O_CREAT | O_CLOEXEC, 0600);
    if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB))
        return errno == EWOULDBLOCK ? 0 : 1;
    if (!ftruncate(lock, 0))
        dprintf(lock, "%d", getpid());
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        fputs("awm-night: no Wayland display\n", stderr);
        return 1;
    }
    wl_registry_add_listener(wl_display_get_registry(display), &registries, NULL);
    if (wl_display_roundtrip(display) < 0 || !manager || wl_display_roundtrip(display) < 0) {
        fputs("awm-night: this display cannot change its colours\n", stderr);
        return 1;
    }
    bool held = false;
    for (struct screen *s = screens; s; s = s->next)
        held |= s->control && s->size;
    if (refused && !held) {
        fputs("awm-night: another program sets the colours, or the screen cannot\n", stderr);
        return 1;
    }
    char folder[PATH_MAX];
    snprintf(folder, sizeof folder, "%s", argv[1]);
    char *slash = strrchr(folder, '/');
    if (!slash)
        return 2;
    *slash = 0;
    int watch = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    inotify_add_watch(watch, folder, IN_MOVED_TO | IN_CLOSE_WRITE | IN_DELETE);
    signal(SIGTERM, stop);
    signal(SIGINT, stop);
    int kelvin = 4000, from = 0, until = 0;
    bool on = wish(argv[1], &kelvin, &from, &until);
    float pace = 1.2f, shown = -1, begun = warmth, goal = warmth;
    int applied = -1;
    double start = seconds();
    time_t looked = 0;
    while (!stopped) {
        time_t clock = time(NULL);
        struct tm at;
        if (clock / 60 != looked / 60) {
            looked = clock;
            zone();
            for (struct screen *s = screens; s; s = s->next)
                take(s);
        }
        localtime_r(&clock, &at);
        int minute = at.tm_hour * 60 + at.tm_min;
        bool dark = from == until || (from < until ? minute >= from && minute < until : minute >= from || minute < until);
        float want = on && dark ? kelvin : DAY;
        double now = seconds();
        if (want != goal)
            begun = warmth, goal = want, start = now;
        float t = fminf(1, (now - start) / pace);
        warmth = begun + (goal - begun) * t * t * (3 - 2 * t);
        if (gain != applied || fabsf(warmth - shown) >= 8 || (t >= 1 && warmth != shown)) {
            shown = warmth;
            for (struct screen *s = screens; s; s = s->next)
                apply(s);
            if (gain != applied) {
                if (wl_display_roundtrip(display) < 0)
                    return 1;
                held = false;
                for (struct screen *s = screens; s; s = s->next)
                    held |= s->control && s->size;
                if (!held)
                    return 1;
                char status[48];
                int len = snprintf(status, sizeof status, "%d %03d\n", getpid(), gain);
                if (pwrite(lock, status, len, 0) != len)
                    return 1;
                applied = gain;
            }
        }
        if (t >= 1) {
            if (!on && gain == 100)
                break;
            pace = 45;
        }
        while (wl_display_prepare_read(display))
            if (wl_display_dispatch_pending(display) < 0)
                return 1;
        wl_display_flush(display);
        struct pollfd ready[2] = {{wl_display_get_fd(display), POLLIN, 0}, {watch, POLLIN, 0}};
        int got = poll(ready, 2, t < 1 ? 33 : (60 - at.tm_sec) * 1000 + 50);
        if (got > 0 && ready[0].revents) {
            if (wl_display_read_events(display) < 0)
                return 1;
        } else
            wl_display_cancel_read(display);
        if (wl_display_dispatch_pending(display) < 0)
            return 1;
        if (got > 0 && ready[1].revents) {
            char seen[4096];
            while (read(watch, seen, sizeof seen) > 0)
                ;
            int was[4] = {on, kelvin, from, until};
            on = wish(argv[1], &kelvin, &from, &until);
            if (was[0] != on || was[1] != kelvin || was[2] != from || was[3] != until)
                pace = 1.2f;
        }
    }
    for (struct screen *s = screens; s; s = s->next)
        if (s->control)
            zwlr_gamma_control_v1_destroy(s->control);
    wl_display_roundtrip(display);
    wl_display_disconnect(display);
    return 0;
}
