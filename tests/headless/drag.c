#include <linux/input-event-codes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include "seat.h"

static struct zwlr_virtual_pointer_v1 *pointer;
static struct wl_display *display;

static void add(void *data, struct wl_registry *registry, uint32_t id,
                const char *name, uint32_t version) {
    const struct wl_interface *iface = &zwlr_virtual_pointer_manager_v1_interface;
    if (!strcmp(name, iface->name)) {
        void *manager = wl_registry_bind(registry, id, iface, 1);
        pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, NULL);
    }
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}

static void step(int x, int y) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    uint32_t ms = ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
    if (x < 0)
        zwlr_virtual_pointer_v1_button(pointer, ms, -x, y);
    else
        zwlr_virtual_pointer_v1_motion_absolute(pointer, ms, x, y, 1440, 944);
    zwlr_virtual_pointer_v1_frame(pointer);
    if (wl_display_roundtrip(display) < 0) exit(4);
    usleep(95000);
}

int main(int argc, char **argv) {
    if (argc != 3 || atoi(argv[1]) < 3) return 1;
    display = wl_display_connect_to_fd(atoi(argv[1]));
    if (!display) return 2;
    struct wl_registry_listener listener = {add, removed};
    wl_registry_add_listener(wl_display_get_registry(display), &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !pointer) return 3;
    wl_display_roundtrip(display);
    if (!strncmp(argv[2], "hover-", 6)) {
        int x;
        if (!strcmp(argv[2], "hover-left")) x = 370;
        else if (!strcmp(argv[2], "hover-right")) x = 1070;
        else if (!strcmp(argv[2], "hover-center")) x = 720;
        else return 5;
        step(x - 2, 494);
        step(x, 494);
        wl_display_disconnect(display);
        return 0;
    }
    step(300, 20);
    int x, y, n, end_x, end_y;
    if (sscanf(argv[2], "click:%d,%d", &x, &y) == 2 || sscanf(argv[2], "menu:%d,%d", &x, &y) == 2) {
        int button = argv[2][0] == 'm' ? BTN_RIGHT : BTN_LEFT;
        step(x - 1, y);
        step(x, y);
        step(-button, 1);
        step(-button, 0);
    } else if (sscanf(argv[2], "drag:%d,%d,%d,%d", &x, &y, &end_x, &end_y) == 4 ||
               sscanf(argv[2], "carry:%d,%d,%d,%d", &x, &y, &end_x, &end_y) == 4) {
        int button = argv[2][0] == 'c' ? BTN_RIGHT : BTN_LEFT;
        step(x, y);
        step(-button, 1);
        step((x + end_x) / 2, (y + end_y) / 2);
        step(end_x, end_y);
        step(-button, 0);
    } else if (sscanf(argv[2], "move:%d,%d", &x, &y) == 2) {
        step(x - 1, y);
        step(x, y);
    } else if (sscanf(argv[2], "wheel:%d,%d,%d", &x, &y, &n) == 3) {
        step(x - 1, y);
        step(x, y);
        zwlr_virtual_pointer_v1_axis_source(pointer, WL_POINTER_AXIS_SOURCE_WHEEL);
        zwlr_virtual_pointer_v1_axis_discrete(pointer, 0, WL_POINTER_AXIS_VERTICAL_SCROLL,
                                              wl_fixed_from_int(15 * n), n);
        zwlr_virtual_pointer_v1_frame(pointer);
        wl_display_roundtrip(display);
        usleep(95000);
    } else if (!strcmp(argv[2], "enter")) {
        step(521, 410);
    } else if (!strcmp(argv[2], "jump-middle")) {
        step(714, 510);
        step(720, 510);
        step(-BTN_LEFT, 1);
        step(-BTN_LEFT, 0);
    } else if (!strcmp(argv[2], "cancel")) {
        step(788, 435);
        step(-BTN_RIGHT, 1);
        step(-BTN_RIGHT, 0);
    } else {
        int reverse = !strcmp(argv[2], "reverse");
        if (!reverse && strcmp(argv[2], "forward")) return 5;
        step(reverse ? 680 : 227, reverse ? 566 : 286);
        step(-BTN_LEFT, 1);
        step(450, 414);
        step(reverse ? 227 : 680, reverse ? 286 : 566);
        step(-BTN_LEFT, 0);
    }
    wl_display_disconnect(display);
    return 0;
}
