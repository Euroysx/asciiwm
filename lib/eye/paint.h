// Everything that turns a pointer position into pixels, and nothing about windows.
// eye.c puts it under your desktop; web/scene.c runs the same code in a browser.
#include <cairo/cairo.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))
static float gx, gy, tx, ty;
struct slot {
    struct wl_buffer *buf;
    uint32_t *ptr;
    int w, h;
    bool busy, valid;
    float x, y;
    uint32_t *cells;
};
#define CW 7
#define CH 12
#define GL 16
static const char glyphs[] = " .:-=+?x7$#%&8@M";
static unsigned char atlas[GL][CH][CW];
static void init_font(void) {
    cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, CW, CH);
    cairo_t *cr = cairo_create(s);
    cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, 11);
    for (int k = 0; k < GL; k++) {
        cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
        cairo_paint(cr);
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
        cairo_set_source_rgb(cr, 1, 1, 1);
        char c[] = {glyphs[k], 0};
        cairo_move_to(cr, 0, 10);
        cairo_show_text(cr, c);
        cairo_surface_flush(s);
        for (int j = 0; j < CH; j++)
            memcpy(atlas[k][j],
                   cairo_image_surface_get_data(s) + j * cairo_image_surface_get_stride(s), CW);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(s);
}
static float sat(float a) { return fminf(fmaxf(a, 0), 1); }
static float sq(float x) { return x * x; }
static float rand1(uint32_t a) {
    a ^= a >> 16;
    a *= 0x7feb352d;
    a ^= a >> 15;
    a *= 0x846ca68b;
    a ^= a >> 16;
    return (a & 65535) / 65535.f;
}

#include "scenes.h"
#include "ascii.h"
static void render(struct slot *s) {
    if (mode != EYE) {
        cells_render(s);
        return;
    }
    int w = s->w, h = s->h;
    uint32_t *pixels = s->ptr;
    float before_x = s->x, before_y = s->y;
    bool first = !s->valid;
    const float scale = 1 / fminf(w * .349f, h * .625f);
    for (int j = 0; j < h; j += CH)
        for (int i = 0; i < w; i += CW) {
            float x = (i + CW * .5f - w * .5f) * scale, y = (j + CH * .5f - h * .5f) * scale;
            // Update only cells crossed by the old or new iris. Cache the lids and backdrop.
            if (!first && (fabsf(y) > .42f || (sq(x - before_x) + sq(y - before_y) > .154f &&
                                               sq(x - .4f * gx) + sq(y - .122f * gy) > .154f)))
                continue;
            float rough = rand1(j * 7381u + i), l = 1 - x * x;
            float v = y - .069f * x + .018f * sinf(x * 4), top = .368f * l * (1 - .18f * x),
                  bot = .352f * l * (1 + .14f * x);
            float edge = fminf(top + v, bot - v);
            float R = 0, G = 0, B = 0, density = 0;
            if (edge < 0) {
                if (!first)
                    continue;
                float d = -edge, warp = d + .033f * sinf(15 * x + 1.2f * sinf(18 * y)) +
                                        .029f * sinf(26 * y + 7 * x);
                float crease =
                    expf(-sq((warp - .115f) / .044f)) + .57f * expf(-sq((warp - .235f) / .042f));
                float t = expf(-4.6f * d - 1.2f * sq(x)) * (.3f + rough * .65f + 1.3f * crease);
                t *= .53f + .47f * sq(sinf(x * 43 + y * 19 + 1.9f * sinf(21 * x - 16 * y)));
                t += .74f * expf(-sq((d - .034f) / .021f));
                t *= sat((d - .008f) * 37);
                R = 195 * t;
                G = 28 * t * t;
                B = 49 * t;
                density = t * .82f;
            } else {
                float dx = x - gx * .40f, dy = y - gy * .122f;
                float r = sqrtf(dx * dx + dy * dy), a = atan2f(dy, dx);
                float shade = sat(edge * 15) * (.88f + .16f * rough);
                if (r > .389f) {
                    float vein =
                        .77f +
                        .2f * sinf(38 * v + 1.9f * sinf(15 * x) + .56f * sinf(37 * x + 33 * y)) +
                        .11f * rough;
                    float scl = shade * sat(1.45f - 1.48f * fabsf(x)) * vein;
                    R = 248 * scl;
                    G = 213 * scl;
                    B = 219 * scl;
                    density = scl * 1.3f;
                } else {
                    float threads = .45f + .18f * sinf(a * 67 + 4 * r) +
                                    .19f * sinf(123 * a + 2 * sinf(29 * r)) + .22f * rough;
                    float halo = expf(-sq((r - .171f) * 53)) + .68f * expf(-sq((r - .351f) * 64));
                    float in = shade * sat((.386f - r) * 38) * sat((r - .134f) * 92);
                    R = in * (176 + 118 * threads + 72 * halo);
                    G = in * (11 + 85 * halo + 19 * threads);
                    B = in * (32 + 75 * halo);
                    density = in * (.62f + .52f * threads + .40f * halo);
                    float glint = sat((.048f - hypotf(dx + .141f, dy + .129f)) * 100) +
                                  sat((.021f - hypotf(dx + .071f, dy + .17f)) * 120);
                    R += 238 * glint;
                    G += 213 * glint;
                    B += 227 * glint;
                    density += glint;
                }
            }
            int k = (int)(sat(density) * 14.9f + rough * .95f);
            int red = (int)fminf(R, 250), green = (int)fminf(G, 252), blue = (int)fminf(B, 252);
            int rows = MIN(CH, h - j), cols = MIN(CW, w - i);
            for (int b = 0; b < rows; b++) {
                uint32_t *row = pixels + (j + b) * w + i;
                for (int c = 0; c < cols; c++) {
                    int m = atlas[k][b][c];
                    row[c] = 0xff030205u + ((red * m >> 8) << 16) + ((green * m >> 8) << 8) +
                             (blue * m >> 8);
                }
            }
        }

    s->valid = true;
    s->x = .4f * gx;
    s->y = .122f * gy;
}
// Feed one pointer sample, 0 to 1 across the output. True when a new frame is due.
static bool aim(float x, float y) {
    if (mode != EYE)
        return track(x, y) || alive;
    tx = tanhf(2.7f * (x - .5f));
    ty = tanhf(3.2f * (y - .5f));
    if (fabsf(tx - gx) + fabsf(ty - gy) <= .003f)
        return false;
    gx += .62f * (tx - gx);
    gy += .62f * (ty - gy);
    return true;
}
