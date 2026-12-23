// Move a virtual mouse along a path given on stdin, one "milliseconds x y" per line.
// Only ever talks to the socket it is handed, which tools/showcase.py has checked is
// the private Sway. It never opens a device or looks for a display by name.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <wayland-client.h>
#include "seat.h"

static struct zwlr_virtual_pointer_v1 *pointer;

static void add(void *data, struct wl_registry *registry, uint32_t id, const char *name, uint32_t version) {
    const struct wl_interface *iface = &zwlr_virtual_pointer_manager_v1_interface;
    if (!strcmp(name, iface->name))
        pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(
            wl_registry_bind(registry, id, iface, 1), NULL);
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}

int main(int argc, char **argv) {
    if (argc != 4 || atoi(argv[1]) < 3)
        return 1;
    int w = atoi(argv[2]), h = atoi(argv[3]), x, y;
    struct wl_display *display = wl_display_connect_to_fd(atoi(argv[1]));
    if (!display)
        return 2;
    struct wl_registry_listener listener = {add, removed};
    wl_registry_add_listener(wl_display_get_registry(display), &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !pointer)
        return 3;
    struct timespec start, at;
    clock_gettime(CLOCK_MONOTONIC, &start);
    long ms;
    while (scanf("%ld %d %d", &ms, &x, &y) == 3) {
        at.tv_sec = start.tv_sec + ms / 1000;
        at.tv_nsec = start.tv_nsec + ms % 1000 * 1000000;
        if (at.tv_nsec >= 1000000000)
            at.tv_sec++, at.tv_nsec -= 1000000000;
        clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &at, NULL);
        zwlr_virtual_pointer_v1_motion_absolute(pointer, at.tv_sec * 1000 + at.tv_nsec / 1000000, x, y, w, h);
        zwlr_virtual_pointer_v1_frame(pointer);
        if (wl_display_roundtrip(display) < 0)
            return 4;
    }
    wl_display_disconnect(display);
    return 0;
}
