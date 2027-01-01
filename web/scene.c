#include <stdint.h>
#include <stdlib.h>
__attribute__((import_module("page"), import_name("now"))) double page_now(void);
__attribute__((import_module("page"), import_name("day"))) double page_day(void);
static int64_t now(void) { return (int64_t)page_now(); }
static float day_seconds(void) { return (float)page_day(); }
#include "../lib/eye/paint.h"
#define EXPORT(name) __attribute__((export_name(#name))) name
static struct slot sheet;
static uint32_t *rgba;
static int box[4];

int EXPORT(count)(void) { return SCENES; }
const char *EXPORT(title)(int scene) { return names[scene]; }
int EXPORT(tick)(void) { return mode == EYE ? 17 : pace / 1000; }

uint32_t *EXPORT(open)(int scene, int w, int h) {
    if (w <= 0 || h <= 0 || w > 16384 || h > 16384 || (uint64_t)w * h > 33554432)
        return NULL;
    init_font();
    mode = scene;
    sheet = (struct slot){.w = w, .h = h, .ptr = calloc((size_t)w * h, 4)};
    rgba = calloc((size_t)w * h, 4);
    if (!sheet.ptr || !rgba) {
        free(sheet.ptr);
        free(rgba);
        sheet.ptr = NULL;
        rgba = NULL;
        return NULL;
    }
    return rgba;
}
int EXPORT(point)(float x, float y) { return aim(x, y); }

int *EXPORT(paint)(void) {
    if (!sheet.ptr || !rgba) {
        box[0] = box[1] = box[2] = box[3] = 0;
        return box;
    }
    bool first = !sheet.valid;
    render(&sheet);
    if (first || mode == EYE)
        box[0] = box[1] = 0, box[2] = sheet.w, box[3] = sheet.h;
    else {
        box[0] = dmg[0] * CW, box[1] = dmg[1] * CH;
        box[2] = MIN((dmg[2] + 1) * CW, sheet.w), box[3] = MIN((dmg[3] + 1) * CH, sheet.h);
    }
    for (int j = box[1]; j < box[3]; j++)
        for (int i = box[0]; i < box[2]; i++) {
            uint32_t p = sheet.ptr[j * sheet.w + i];
            rgba[j * sheet.w + i] = 0xff000000u | (p & 0xff00) | (p >> 16 & 255) | (p & 255) << 16;
        }
    return box;
}
