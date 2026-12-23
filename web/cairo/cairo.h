// The dozen cairo calls the scenes make, answered from letters baked by web/bake.c.
#pragma once
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include "font.h"
enum { CAIRO_FORMAT_A8, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER };
typedef struct {
    int w, h;
    unsigned char *data;
} cairo_surface_t;
typedef struct {
    cairo_surface_t *to;
    double size, sx, sy, tx, ty;
    int op;
} cairo_t;
typedef struct {
    double x_bearing, y_bearing, width, height;
} cairo_text_extents_t;

static cairo_surface_t *cairo_image_surface_create(int format, int w, int h) {
    cairo_surface_t *s = malloc(sizeof *s);
    *s = (cairo_surface_t){w, h, calloc(w, h)};
    return s;
}
static int cairo_surface_status(cairo_surface_t *s) { return !s->data; }
static unsigned char *cairo_image_surface_get_data(cairo_surface_t *s) { return s->data; }
static int cairo_image_surface_get_stride(cairo_surface_t *s) { return s->w; }
static void cairo_surface_flush(cairo_surface_t *s) {}
static void cairo_surface_destroy(cairo_surface_t *s) {
    free(s->data);
    free(s);
}
static cairo_t *cairo_create(cairo_surface_t *s) {
    cairo_t *c = malloc(sizeof *c);
    *c = (cairo_t){.to = s, .sx = 1, .sy = 1, .op = CAIRO_OPERATOR_OVER};
    return c;
}
static void cairo_destroy(cairo_t *c) { free(c); }
static void cairo_select_font_face(cairo_t *c, const char *name, int slant, int weight) {}
static void cairo_set_font_size(cairo_t *c, double size) { c->size = size; }
static void cairo_set_operator(cairo_t *c, int op) { c->op = op; }
static void cairo_set_source_rgb(cairo_t *c, double r, double g, double b) {}
static void cairo_move_to(cairo_t *c, double x, double y) {}
static void cairo_paint(cairo_t *c) {
    if (c->op == CAIRO_OPERATOR_CLEAR)
        memset(c->to->data, 0, (size_t)c->to->w * c->to->h);
}
static void cairo_translate(cairo_t *c, double x, double y) { c->tx = x, c->ty = y; }
static void cairo_scale(cairo_t *c, double x, double y) { c->sx = x, c->sy = y; }
static void cairo_text_extents(cairo_t *c, const char *text, cairo_text_extents_t *e) {
    *e = (cairo_text_extents_t){word_box[0], word_box[1], word_box[2], word_box[3]};
}
// Either one 7x12 character, or the word CASTLE averaged down to the size asked for.
static void cairo_show_text(cairo_t *c, const char *text) {
    cairo_surface_t *s = c->to;
    if (c->size < 20) {
        memcpy(s->data, baked_mono[text[0] - 32], sizeof baked_mono[0]);
        return;
    }
    const int N = 4;
    for (int j = 0; j < s->h; j++)
        for (int i = 0; i < s->w; i++) {
            int sum = 0;
            for (int q = 0; q < N * N; q++) {
                int u = floor((i + (q % N + .5) / N - c->tx) / c->sx - word_box[0] + 1);
                int v = floor((j + (q / N + .5) / N - c->ty) / c->sy - word_box[1] + 1);
                if (u >= 0 && v >= 0 && u < WORD_W && v < WORD_H)
                    sum += baked_word[v * WORD_W + u];
            }
            s->data[j * s->w + i] = sum / (N * N);
        }
}
