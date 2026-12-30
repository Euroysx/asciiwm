#include <stdint.h>
#include <stdio.h>
struct wl_buffer;
static int64_t clock_now = 5000000;
static int64_t now(void) { return clock_now; }
static float day_seconds(void) { return 36000; }
#include "../lib/eye/paint.h"

#define WIDTH 960
#define HEIGHT 540
static struct slot slots[2];

static long lit_after(enum scene scene) {
    swap_scene(scene, slots, 2);
    long lit = 0;
    for (int n = 0; n < 6; n++) {
        clock_now += 40000;
        aim(.3f + .08f * n, .6f - .05f * n);
        render(&slots[n % 2]);
    }
    for (int k = 0; k < WIDTH * HEIGHT; k++)
        lit += (slots[1].ptr[k] & 0xff) + (slots[1].ptr[k] >> 8 & 0xff) + (slots[1].ptr[k] >> 16 & 0xff) > 90;
    return lit;
}
int main(void) {
    init_font();
    for (int k = 0; k < 2; k++)
        slots[k] = (struct slot){.w = WIDTH, .h = HEIGHT, .ptr = calloc(WIDTH * HEIGHT, 4)};
    for (int round = 0; round < 2; round++)
        for (int k = 0; k < SCENES; k++) {
            int scene = round ? (k * 37 + 5) % SCENES : k;
            memset(slots[0].ptr, 0, WIDTH * HEIGHT * 4);
            memset(slots[1].ptr, 0, WIDTH * HEIGHT * 4);
            long lit = lit_after(scene);
            printf("%d %s %ld\n", round, names[scene], lit);
        }
    return 0;
}
