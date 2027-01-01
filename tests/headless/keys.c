#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xkbcommon/xkbcommon.h>
#include "keys.h"

static struct wl_seat *seat;
static struct zwp_virtual_keyboard_manager_v1 *manager;
static struct zwp_virtual_keyboard_v1 *keyboard;
static struct wl_display *display;

static void add(void *data, struct wl_registry *registry, uint32_t id, const char *name, uint32_t version) {
    if (!strcmp(name, wl_seat_interface.name))
        seat = wl_registry_bind(registry, id, &wl_seat_interface, 1);
    else if (!strcmp(name, zwp_virtual_keyboard_manager_v1_interface.name))
        manager = wl_registry_bind(registry, id, &zwp_virtual_keyboard_manager_v1_interface, 1);
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}

static void press(struct xkb_state *state, int key, int down) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    zwp_virtual_keyboard_v1_key(keyboard, ts.tv_sec * 1000 + ts.tv_nsec / 1000000, key, down);
    xkb_state_update_key(state, key + 8, down ? XKB_KEY_DOWN : XKB_KEY_UP);
    zwp_virtual_keyboard_v1_modifiers(keyboard, xkb_state_serialize_mods(state, XKB_STATE_MODS_DEPRESSED), 0, 0, 0);
    if (wl_display_roundtrip(display) < 0) exit(4);
    usleep(60000);
}

int main(int argc, char **argv) {
    if (argc < 3 || !(display = wl_display_connect_to_fd(atoi(argv[1])))) return 1;
    struct wl_registry_listener listener = {add, removed};
    wl_registry_add_listener(wl_display_get_registry(display), &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !seat || !manager) return 2;
    struct xkb_context *context = xkb_context_new(0);
    struct xkb_rule_names names = {.layout = "us"};
    struct xkb_keymap *keymap = xkb_keymap_new_from_names(context, &names, 0);
    char *text = keymap ? xkb_keymap_get_as_string(keymap, XKB_KEYMAP_FORMAT_TEXT_V1) : NULL;
    if (!text) return 3;
    size_t size = strlen(text) + 1;
    int fd = memfd_create("keys", MFD_CLOEXEC);
    if (fd < 0 || write(fd, text, size) != (ssize_t)size) return 3;
    keyboard = zwp_virtual_keyboard_manager_v1_create_virtual_keyboard(manager, seat);
    zwp_virtual_keyboard_v1_keymap(keyboard, XKB_KEYMAP_FORMAT_TEXT_V1, fd, size);
    wl_display_roundtrip(display);
    usleep(300000);
    struct xkb_state *state = xkb_state_new(keymap);
    press(state, 42, 1);
    press(state, 42, 0);
    for (int n = 2; n < argc; n++) {
        int keys[4], count = 0, times = 1;
        char *again = strchr(argv[n], '*');
        if (again) *again = 0, times = atoi(again + 1);
        for (char *part = strtok(argv[n], "+"); part && count < 4; part = strtok(NULL, "+")) keys[count++] = atoi(part);
        for (int i = 0; i < count; i++) press(state, keys[i], 1);
        while (count && --times > 0) press(state, keys[count - 1], 0), usleep(250000), press(state, keys[count - 1], 1);
        for (int i = count; i--;) press(state, keys[i], 0);
    }
    usleep(200000);
    zwp_virtual_keyboard_v1_destroy(keyboard);
    wl_display_roundtrip(display);
    return 0;
}
