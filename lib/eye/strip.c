#include <cairo/cairo.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#define EXPORT __attribute__((visibility("default")))
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))

enum { ISLAND, QUIET, BUTTON, GAUGE, BOX, FRAME, CLOCK, PANEL, SLIDER, SWITCH, WORD, RULE, CHECK, RING, DATE, LYRICS };
struct item {
    int32_t kind, flags;
    float x, y, w, h, value;
    uint32_t colour;
    char text[8];
};
enum { ACCENT, TEXT, DIM, LINE, GROUND, RAISED, COLOURS };

#define CW 6
#define CH 7
#define FW 5
#define FH 6
static const char ramp[] = " .:-=+?x7$#%&8@M";
#define GL 16
#define SPARE 10
static const char spare[] = "[](){}<>|_";
static unsigned char *atlas[2];
static int scale = 1, width, height, cols, rows;
static uint32_t *base;
static float *heat, *quiet;
static struct item *items;
static struct item lyrics;  // mapped caption rectangle in logical pixels, empty when hidden
static int count;
static uint32_t colour[COLOURS];
static float px = -1, py, sx, sy, speed;
static float hx0, hx1, hv0, hv1, hover;
static float hy0, hy1, hu0, hu1;
static bool panel;
static bool tall;
static bool pale;
static struct { float x, y, age; } ping[4];
static bool seen, absent;
static float here = 1, flowx, flowy;

static float sat(float v) { return fminf(fmaxf(v, 0), 1); }
static float sq(float v) { return v * v; }
static float noise(uint32_t a) {
    a ^= a >> 16;
    a *= 0x7feb352d;
    a ^= a >> 15;
    a *= 0x846ca68b;
    a ^= a >> 16;
    return (a & 65535) / 65535.f;
}

static void font(int which, int w, int h, float size, float baseline) {
    int cw = w * scale, ch = h * scale;
    free(atlas[which]);
    atlas[which] = calloc((GL + SPARE) * ch, cw);
    cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, cw, ch);
    cairo_t *cr = cairo_create(s);
    cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, size * scale);
    for (int k = 0; k < GL + SPARE; k++) {
        cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
        cairo_paint(cr);
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
        char c[] = {k < GL ? ramp[k] : spare[k - GL], 0};
        cairo_text_extents_t e;
        cairo_text_extents(cr, c, &e);
        cairo_move_to(cr, (cw - e.x_advance) / 2, baseline * scale);
        cairo_show_text(cr, c);
        cairo_surface_flush(s);
        for (int j = 0; j < ch; j++)
            memcpy(atlas[which] + (k * ch + j) * cw,
                   cairo_image_surface_get_data(s) + j * cairo_image_surface_get_stride(s), cw);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(s);
}

static void blend(uint32_t *to, uint32_t rgb, int a) {
    uint32_t d = *to;
    int island = d >> 24, back = 255 - a;
    if (!island || !a)
        return;
    int r = ((rgb >> 16 & 255) * a + (d >> 16 & 255) * back) / 255;
    int g = ((rgb >> 8 & 255) * a + (d >> 8 & 255) * back) / 255;
    int b = ((rgb & 255) * a + (d & 255) * back) / 255;
    *to = (uint32_t)(island + (255 - island) * a / 255) << 24 | r << 16 | g << 8 | b;
}

static void put(uint32_t *out, int which, int k, float x, float y, uint32_t rgb, float alpha) {
    int cw = (which ? FW : CW) * scale, ch = (which ? FH : CH) * scale;
    int left = lrintf(x * scale - cw * .5f), top = lrintf(y * scale - ch * .5f), a = sat(alpha) * 256;
    if (k <= 0 || !a)
        return;
    const unsigned char *g = atlas[which] + k * ch * cw;
    for (int j = MAX(0, -top); j < ch && top + j < height; j++)
        for (int i = MAX(0, -left); i < cw && left + i < width; i++)
            if (g[j * cw + i])
                blend(out + (top + j) * width + left + i, rgb, g[j * cw + i] * a >> 8);
}

static uint32_t mix(uint32_t a, uint32_t b, float t) {
    int k = sat(t) * 256, out = 0;
    for (int n = 0; n < 24; n += 8)
        out |= (((a >> n & 255) * (256 - k) + (b >> n & 255) * k) >> 8) << n;
    return out;
}
static uint32_t bright(uint32_t c, float t) { return mix(c, pale ? 0 : 0xffffff, t); }

static float warm(float x, float y) {
    int c = x / CW, r = y / CH;
    if (!heat || x < 0 || y < 0 || c >= cols || r >= rows)
        return 0;
    return heat[r * cols + c];
}

static float inside(const struct item *q, float x, float y, float r) {
    float dx = fabsf(x - q->x - q->w / 2) - q->w / 2 + r, dy = fabsf(y - q->y - q->h / 2) - q->h / 2 + r;
    return r - hypotf(fmaxf(dx, 0), fmaxf(dy, 0)) - fminf(fmaxf(dx, dy), 0);
}

static void wash(uint32_t *out, const struct item *q, uint32_t rgb, float a) {
    int x1 = MIN(width, (int)lrintf((q->x + q->w) * scale)), y1 = MIN(height, (int)lrintf((q->y + q->h) * scale));
    for (int j = MAX(0, (int)lrintf(q->y * scale)); j < y1; j++)
        for (int i = MAX(0, (int)lrintf(q->x * scale)); i < x1; i++)
            blend(out + j * width + i, rgb, a * 255);
}

static void ground(void) {
    memset(base, 0, (size_t)width * height * 4);
    for (int i = 0; i < cols * rows; i++)
        quiet[i] = 1;
    for (int n = 0; n < count; n++) {
        const struct item *q = items + n;
        if (q->kind == PANEL) {
            uint32_t c = colour[GROUND], a = 245;
            uint32_t fill = a << 24 | (c >> 16 & 255) * a / 255 << 16 | (c >> 8 & 255) * a / 255 << 8 | (c & 255) * a / 255;
            for (int i = 0; i < width * height; i++)
                base[i] = fill;
        }
        if (q->kind == ISLAND)
            for (int j = MAX(0, q->y * scale); j < MIN(height, ceilf((q->y + q->h) * scale)); j++)
                for (int i = MAX(0, q->x * scale); i < MIN(width, ceilf((q->x + q->w) * scale)); i++) {
                    float d = inside(q, (i + .5f) / scale, (j + .5f) / scale, fminf(q->value, fminf(q->w, q->h) / 2));
                    int a = sat(d * scale + .5f) * .93f * 255;
                    uint32_t c = colour[GROUND];
                    base[j * width + i] = (uint32_t)a << 24 | (c >> 16 & 255) * a / 255 << 16 |
                                          (c >> 8 & 255) * a / 255 << 8 | (c & 255) * a / 255;
                }
        if (tall && q->kind == BUTTON && !(q->flags & 8) && (q->flags & 1 || !(q->flags & 2)))
            wash(base, q, colour[q->flags & 1 ? ACCENT : RAISED], (q->flags & 1 ? .22f : .55f) * (q->flags & 4 ? .35f : 1));
        if (q->kind == QUIET)
            for (int r = MAX(0, (int)(q->y / CH) - 2); r < MIN(rows, (q->y + q->h) / CH + 2); r++)
                for (int c = MAX(0, (int)(q->x / CW) - 2); c < MIN(cols, (q->x + q->w) / CW + 2); c++) {
                    float x = (c + .5f) * CW, y = (r + .5f) * CH;
                    if (x > q->x - 2 && x < q->x + q->w + 2 && y > q->y - 2 && y < q->y + q->h + 2)
                        quiet[r * cols + c] = fminf(quiet[r * cols + c], q->value);
                }
    }
}

EXPORT bool strip_open(int w, int h, int factor) {
    if (w < 1 || h < 1 || factor < 1 || factor > 4 || w > 16384 || h > 4096)
        return false;
    if (factor != scale || !atlas[0]) {
        scale = factor;
        font(0, CW, CH, 8.6f, 6.1f);
        font(1, FW, FH, 7.4f, 5.2f);
    }
    if (w * scale == width && h * scale == height)
        return true;
    width = w * scale;
    height = h * scale;
    tall = panel || h > 100;
    cols = (w + CW - 1) / CW;
    rows = (h + CH - 1) / CH;
    free(base);
    free(heat);
    free(quiet);
    base = calloc((size_t)width * height, 4);
    heat = calloc(cols * rows, sizeof *heat);
    quiet = calloc(cols * rows, sizeof *quiet);
    if (!base || !heat || !quiet)
        return false;
    ground();
    return true;
}

EXPORT void strip_items(const struct item *from, int n) {
    free(items);
    items = malloc(n * sizeof *items);
    count = items ? n : 0;
    if (items)
        memcpy(items, from, n * sizeof *items);
    panel = false;
    lyrics = (struct item){0};
    for (int i = 0; i < count; i++) {
        panel |= items[i].kind == PANEL;
        if (items[i].kind == LYRICS)
            lyrics = items[i];
    }
    tall = panel || height > 100 * scale;
    if (base)
        ground();
}

EXPORT void strip_colours(const uint32_t *c) {
    memcpy(colour, c, sizeof colour);
    pale = .3f * (c[GROUND] >> 16 & 255) + .59f * (c[GROUND] >> 8 & 255) + .11f * (c[GROUND] & 255) > 128;
    if (base)
        ground();
}

EXPORT void strip_ping(float x, float y) {
    int n = 0;
    for (int i = 1; i < 4; i++)
        if (ping[i].age > ping[n].age || ping[i].age == 0)
            n = i;
    ping[n].x = x;
    ping[n].y = y;
    ping[n].age = 1e-3f;
}

static bool spring(float *at, float *v, float to, float dt) {
    // Critically damped, so the brackets arrive without wobbling.
    const float k = 32;
    float gap = *at - to, pull = (*v + k * gap) * dt, e = expf(-k * dt);
    *at = to + (gap + pull) * e;
    *v = (*v - k * pull) * e;
    return fabsf(*at - to) > .2f || fabsf(*v) > 4;
}

EXPORT void strip_attend(bool on) { absent = !on; }

EXPORT bool strip_step(float x, float y, float dt) {
    if (!heat)
        return false;
    dt = fminf(fmaxf(dt, 1e-3f), .05f);
    if (!seen) {
        seen = true;
        sx = px = flowx = x;
        sy = py = flowy = y;
        here = absent ? 0 : 1;
    }
    if (absent) {
        x = px;
        y = py;
    } else if (here < .3f) {
        sx = px = x;
        sy = py = y;
        speed = 0;
    }
    here += ((absent ? 0 : 1) - here) * (1 - expf(-dt * 12));
    bool turning = fabsf(here - (absent ? 0 : 1)) > .01f;
    if (!turning)
        here = absent ? 0 : 1;
    speed += (hypotf(x - px, y - py) / dt - speed) * (1 - expf(-dt * 14));
    px = x;
    py = y;
    float ox = sx, oy = sy, follow = 1 - expf(-dt * 21);
    sx += (px - sx) * follow;
    sy += (py - sy) * follow;
    flowx += (px - flowx) * follow;
    flowy += (py - flowy) * follow;
    bool alive = hypotf(px - sx, py - sy) > .3f || hypotf(px - flowx, py - flowy) > .3f || speed > 6;
    if (!alive) {
        sx = flowx = px;
        sy = flowy = py;
    }
    alive |= turning;
    float h = (float)height / scale, away = fmaxf(0, fmaxf(sy - h, -sy));
    float w = (float)width / scale, ax = ox, ay = 0, bx = sx, by = 0;
    if (tall) {
        away = hypotf(away, fmaxf(0, fmaxf(sx - w, -sx)));
        ax = fminf(fmaxf(ox, 0), w), bx = fminf(fmaxf(sx, 0), w);
        ay = fminf(fmaxf(oy, 0), h), by = fminf(fmaxf(sy, 0), h);
    }
    float near = here * (.34f + .66f / (1 + sq(away / 130))), rx = 44 + fminf(away * .42f, 210), ry = tall ? rx : 26 + away;
    float cy = fminf(fmaxf(sy, 0), h), way = sq(bx - ax) + sq(by - ay), stir = sat(speed / 700), fade = expf(-dt / .26f);
    for (int n = 0; n < 4; n++)
        if (ping[n].age > 0) {
            ping[n].age += dt;
            alive = true;
            if (ping[n].age > .7f)
                ping[n].age = 0;
        }
    for (int r = 0; r < rows; r++)
        for (int c = 0; c < cols; c++) {
            float cx = (c + .5f) * CW, ry0 = (r + .5f) * CH;
            float lo = fminf(ox, sx), hi = fmaxf(ox, sx), nx = fminf(fmaxf(cx, lo), hi);
            float ny = cy, mx = sx;
            if (tall) {
                float t = way > 0 ? sat(((cx - ax) * (bx - ax) + (ry0 - ay) * (by - ay)) / way) : 1;
                nx = ax + (bx - ax) * t, ny = ay + (by - ay) * t, mx = bx;
            }
            float g = expf(-sq((cx - nx) / rx) - sq((ry0 - ny) / ry));
            float still = near * .62f * expf(-sq((cx - mx) / rx) - sq((ry0 - cy) / ry));
            float now = near * g * (.62f + .38f * stir);
            for (int n = 0; n < 4; n++)
                if (ping[n].age > 0) {
                    float d = hypotf(cx - ping[n].x, (ry0 - ping[n].y) * 1.4f), at = ping[n].age * 420;
                    now = fmaxf(now, 1.1f * expf(-sq((d - at) / 13)) * (1 - ping[n].age / .7f));
                }
            float *q = heat + r * cols + c, was = *q;
            *q = fmaxf(now, still + (was - still) * fade);
            if (fabsf(*q - still) < .012f)
                *q = still;
            else
                alive = true;
        }
    const struct item *over = NULL;
    for (int n = 0; n < count && !absent; n++)
        if (items[n].kind == BUTTON && !(items[n].flags & 4) && px >= items[n].x && px < items[n].x + items[n].w &&
            py >= fmaxf(0, tall ? items[n].y : 0) && py < fminf(h, tall ? items[n].y + items[n].h : h))
            over = items + n;
    for (int n = 0; tall && n < count; n++)
        if (items[n].kind == BUTTON && items[n].flags & 16)
            over = items + n;
    if (over) {
        if (hover < .05f) {
            hx0 = hx1 = over->x + over->w / 2;
            hv0 = hv1 = hu0 = hu1 = 0;
            hy0 = hy1 = over->y + over->h / 2;
        }
        alive |= spring(&hx0, &hv0, over->x, dt);
        alive |= spring(&hx1, &hv1, over->x + over->w, dt);
        if (tall) {
            alive |= spring(&hy0, &hu0, over->y, dt);
            alive |= spring(&hy1, &hu1, over->y + over->h, dt);
        }
    }
    float want = over ? 1 : 0;
    if (fabsf(want - hover) > .01f) {
        hover += (want - hover) * (1 - expf(-dt * (over ? 24 : 30)));
        alive = true;
    } else
        hover = want;
    return alive;
}

static void flower(uint32_t *out, const struct item *q) {
    enum { N = 32 };
    float cx = q->x + q->w / 2, cy = q->y + q->h / 2, size = q->w / 28, look = atan2f(sy - cy, sx - cx);
    float glow = warm(cx, cy), full = q->value * N;
    for (int i = 0; i < N; i++) {
        float a = i * 2 * (float)M_PI / N - (float)M_PI / 2, part = sat(full - i);
        float face = here * powf(.5f + .5f * cosf(a - look), 5), petal = powf(fabsf(sinf(4 * a)), .7f);
        float r = (10.55f + 3.6f * petal) * size + 1.2f * glow * face, x = cx + cosf(a) * r, y = cy + sinf(a) * r;
        if (part > 0) {
            int k = 9 + 3 * part + 3 * face * (.4f + glow);
            put(out, 1, MIN(k, GL - 1), x, y, bright(q->colour, .55f * face), .62f + .2f * part + .38f * face);
        } else
            put(out, 1, 5 + 2 * face, x, y, mix(colour[DIM], q->colour, face), .42f + .58f * face);
    }
}

static void gauge(uint32_t *out, const struct item *q) {
    enum { N = 16 };
    float cx = q->x + q->w / 2, cy = q->y + q->h / 2, r = (q->w / 2 - 2.2f) * .88f, look = atan2f(sy - cy, sx - cx);
    float glow = warm(cx, cy), full = q->value * N;
    for (int i = 0; i < N; i++) {
        float a = (i + .5f) * 2 * (float)M_PI / N - (float)M_PI / 2, part = sat(full - i);
        float face = here * powf(.5f + .5f * cosf(a - look), 5), push = 1.6f * glow * face;
        float x = cx + cosf(a) * (r + push), y = cy + sinf(a) * (r + push);
        if (part > 0) {
            int k = 9 + 3 * part + 3 * face * (.4f + glow);
            put(out, 1, MIN(k, GL - 1), x, y, bright(q->colour, .55f * face), .62f + .2f * part + .38f * face);
        } else
            put(out, 1, 2 + 5 * face, x, y, mix(colour[DIM], q->colour, face), .34f + .66f * face);
    }
}

static void radar_box(uint32_t *out, const struct item *q) {
    int x0 = lrintf(q->x * scale), y0 = lrintf(q->y * scale);
    int x1 = MAX(x0 + 2 * scale, lrintf((q->x + q->w) * scale)), y1 = MAX(y0 + 2 * scale, lrintf((q->y + q->h) * scale));
    int cw = FW * scale, ch = FH * scale;
    float strength = q->flags & 2 ? .4f : 1;
    for (int j = MAX(0, y0); j < MIN(y1, height); j++)
        for (int i = MAX(0, x0); i < MIN(x1, width); i++) {
            float lit = warm((float)i / scale, (float)j / scale);
            int k = MIN(GL - 1, (q->flags & 1 ? 10 : 6) + (int)(5 * lit));
            int m = atlas[1][(k * ch + j % ch) * cw + i % cw];
            float wash = (q->flags & 1 ? .34f : .2f) * strength;
            uint32_t c = bright(q->colour, .35f * lit);
            blend(out + j * width + i, c, MIN(255, wash * 255 + m * strength * .8f));
        }
}

static void radar_frame(uint32_t *out, const struct item *q) {
    float x1 = q->x + q->w, y1 = q->y + q->h;
    for (float x = q->x + 3; x < x1 - 2; x += 4) {
        put(out, 1, 3, x, q->y, colour[TEXT], .55f + .5f * warm(x, q->y));
        put(out, 1, 3, x, y1, colour[TEXT], .55f + .5f * warm(x, y1));
    }
    for (float y = q->y + 4; y < y1 - 2; y += 4) {
        put(out, 1, GL + 8, q->x, y, colour[TEXT], .55f + .5f * warm(q->x, y));
        put(out, 1, GL + 8, x1, y, colour[TEXT], .55f + .5f * warm(x1, y));
    }
    for (int n = 0; n < 4; n++)
        put(out, 1, 5, n & 1 ? x1 : q->x, n & 2 ? y1 : q->y, colour[TEXT], 1);
}

static const unsigned char digits[10][7] = {
    {6, 9, 9, 9, 9, 9, 6}, {2, 6, 2, 2, 2, 2, 7}, {6, 9, 1, 2, 4, 8, 15}, {6, 9, 1, 6, 1, 9, 6},
    {9, 9, 9, 15, 1, 1, 1}, {15, 8, 8, 14, 1, 9, 6}, {6, 9, 8, 14, 9, 9, 6}, {15, 1, 1, 2, 2, 4, 4},
    {6, 9, 9, 6, 9, 9, 6}, {6, 9, 9, 7, 1, 9, 6}};
#define DX 3.6f
#define DY 4.1f
static void dot(uint32_t *out, const struct item *q, float x, float y, uint32_t seed) {
    float lit = warm(x, y);
    float dx = x - sx, dy = y - sy, len = hypotf(dx, dy) + 1;
    float shove = 4.5f * sat(speed / 500) * expf(-sq(len / 24));
    int k = 10 + (int)(5 * sat(lit + .25f * noise(seed)));
    put(out, 1, MIN(k, GL - 1), x + dx / len * shove, y + dy / len * shove,
        mix(q->colour, bright(colour[ACCENT], .5f), lit), 1);
}
static void speck(uint32_t *out, const struct item *q, float x, float y, float w, float h, uint32_t seed) {
    float lit = warm(x, y), dx = x - sx, dy = y - sy, len = hypotf(dx, dy) + 1;
    float shove = 2.2f * sat(speed / 500) * expf(-sq(len / 24)), part = .84f + .16f * sat(lit + noise(seed));
    uint32_t c = mix(q->colour, bright(colour[ACCENT], .5f), lit);
    float x0 = (x + dx / len * shove - w / 2) * scale, y0 = (y + dy / len * shove - h / 2) * scale;
    float x1 = x0 + w * scale, y1 = y0 + h * scale;
    for (int j = MAX(0, (int)floorf(y0)); j < MIN(height, (int)ceilf(y1)); j++)
        for (int i = MAX(0, (int)floorf(x0)); i < MIN(width, (int)ceilf(x1)); i++) {
            float over = (fminf(x1, i + 1) - fmaxf(x0, i)) * (fminf(y1, j + 1) - fmaxf(y0, j));
            blend(out + j * width + i, c, MIN(255, (int)(255 * part * over)));
        }
}
static const char letters[] = "SETINGAPCRDWOVMKYJUHFBL";
static const unsigned char shapes[][7] = {{15, 16, 16, 14, 1, 1, 30}, {31, 16, 16, 30, 16, 16, 31},
                                          {31, 4, 4, 4, 4, 4, 4},     {14, 4, 4, 4, 4, 4, 14},
                                          {17, 25, 21, 19, 17, 17, 17}, {14, 17, 16, 23, 17, 17, 14},
                                          {14, 17, 17, 31, 17, 17, 17}, {30, 17, 17, 30, 16, 16, 16},
                                          {14, 17, 16, 16, 16, 17, 14}, {30, 17, 17, 30, 20, 18, 17},
                                          {30, 17, 17, 17, 17, 17, 30}, {17, 17, 17, 21, 21, 21, 10},
                                          {14, 17, 17, 17, 17, 17, 14}, {17, 17, 17, 17, 17, 10, 4},
                                          {17, 27, 21, 21, 17, 17, 17}, {17, 18, 20, 24, 20, 18, 17},
                                          {17, 17, 10, 4, 4, 4, 4},   {7, 2, 2, 2, 2, 18, 12},
                                          {17, 17, 17, 17, 17, 17, 14},
                                          {17, 17, 17, 31, 17, 17, 17}, {31, 16, 16, 30, 16, 16, 16},
                                          {30, 17, 17, 30, 17, 17, 30}, {16, 16, 16, 16, 16, 16, 31}};
static void word(uint32_t *out, const struct item *q) {
    float x = q->x + 2, top = q->y + q->h / 2 - 3 * DY;
    for (const char *s = q->text; s < q->text + sizeof q->text && *s; s++, x += 5 * DX + 3.4f) {
        const char *at = strchr(letters, *s);
        for (int r = 0; at && r < 7; r++)
            for (int c = 0; c < 5; c++)
                if (shapes[at - letters][r] >> (4 - c) & 1)
                    dot(out, q, x + c * DX, top + r * DY, r * 31 + c * 7 + *s);
    }
}

#define SX 3.f
#define SY 3.5f
static float date_step(char c) {
    return c >= '0' && c <= '9' ? 4 * SX + 2.6f : c == ' ' ? 9 : c == ':' ? SX + 2.6f : 5 * SX + 2.6f;
}
static void date_dot(uint32_t *out, const struct item *q, float x, float y, float z, uint32_t seed) {
    if (z < .8f)
        speck(out, q, x, y, SX * z, SY * z, seed);
    else
        dot(out, q, x, y, seed);
}
static void date(uint32_t *out, const struct item *q) {
    float z = q->value > 0 ? q->value : 1, x = q->x + 2, top = q->y + q->h / 2 - 3 * SY * z;
    for (const char *s = q->text; s < q->text + sizeof q->text && *s; x += date_step(*s++) * z) {
        if (*s == ':')
            for (int r = 2; r < 6; r += 3)
                date_dot(out, q, x, top + r * SY * z, z, r * 31 + *s);
        bool digit = *s >= '0' && *s <= '9';
        const char *at = digit ? NULL : strchr(letters, *s);
        if (!digit && !at)
            continue;
        const unsigned char *shape = digit ? digits[*s - '0'] : shapes[at - letters];
        for (int r = 0, wide = digit ? 4 : 5; r < 7; r++)
            for (int c = 0; c < wide; c++)
                if (shape[r] >> (wide - 1 - c) & 1)
                    date_dot(out, q, x + c * SX * z, top + r * SY * z, z, r * 31 + c * 7 + *s);
    }
}
EXPORT float strip_date_width(const char *s) {
    float w = 1;
    for (; *s; w += date_step(*s++))
        if (*s != ' ' && *s != ':' && (*s < '0' || *s > '9') && !strchr(letters, *s))
            return 0;
    return w;
}
EXPORT float strip_clock_width(const char *s) { return strip_date_width(s); }

EXPORT float strip_word_width(int n) { return n * (5 * DX + 3.4f) + 1; }

#define BAR (GL + 8)
static void outline(uint32_t *out, float x0, float y0, float x1, float y1, uint32_t a, uint32_t b, float alpha, bool sides) {
    x0 += 2, y0 += 2.5f, x1 -= 2, y1 -= 2.5f;
    int across = MAX(1, (int)((x1 - x0) / 5)), down = MAX(1, (int)((y1 - y0) / 5));
    for (int n = 0; n < 4; n++) {
        float x = n & 1 ? x1 : x0, y = n & 2 ? y1 : y0;
        put(out, 1, 5, x, y, mix(a, b, 1.5f * warm(x, y)), alpha + .3f * warm(x, y));
    }
    if (!sides || x1 <= x0 || y1 <= y0)
        return;
    for (int side = 0; side < 2; side++) {
        for (int i = 1; i < across; i++) {
            float x = x0 + (x1 - x0) * i / across, y = side ? y1 : y0, lit = warm(x, y);
            put(out, 1, lit > .5f ? 4 : 3, x, y, mix(a, b, 1.5f * lit), alpha + .3f * lit);
        }
        for (int i = 1; i < down; i++) {
            float x = side ? x1 : x0, y = y0 + (y1 - y0) * i / down, lit = warm(x, y);
            put(out, 1, BAR, x, y, mix(a, b, 1.5f * lit), alpha + .3f * lit);
        }
    }
}

static void button(uint32_t *out, const struct item *q) {
    bool lit = q->flags & 1;
    float on = q->flags & 4 ? .35f : 1;
    if (q->flags & 16)
        return;
    if (lit)
        outline(out, q->x, q->y, q->x + q->w, q->y + q->h, colour[ACCENT], bright(colour[ACCENT], .6f), .85f, true);
    else if (!(q->flags & 10))
        outline(out, q->x, q->y, q->x + q->w, q->y + q->h, mix(colour[LINE], colour[DIM], .45f), colour[ACCENT], .9f * on, false);
}

static void slider(uint32_t *out, const struct item *q) {
    float y = q->y + q->h / 2, at = q->x + q->value * q->w;
    int n = MAX(2, (int)(q->w / 5));
    for (int i = 0; i < n; i++) {
        float x = q->x + (i + .5f) * q->w / n, lit = warm(x, y);
        if (!(q->flags & 1) && fabsf(x - at) < 8)
            continue;
        if (x < at) {
            put(out, 1, MIN(GL - 1, 10 + (int)(5 * lit)), x, y, bright(q->colour, .5f * lit), .8f + .2f * lit);
            if (lit > .3f)
                for (int s = -1; s < 2; s += 2)
                    put(out, 1, 2 + (int)(4 * lit), x, y + s * 5, q->colour, lit * .9f);
        } else
            put(out, 1, lit > .35f ? 4 : 3, x, y, mix(colour[DIM], q->colour, 1.3f * lit), .5f + .5f * lit);
    }
    if (q->flags & 1) {
        uint32_t c = mix(colour[DIM], q->colour, .3f + warm(at, y));
        put(out, 0, GL, q->x - 3, y, c, 1);
        put(out, 0, GL + 1, q->x + q->w + 3, y, c, 1);
        return;
    }
    uint32_t c = mix(colour[TEXT], bright(q->colour, .5f), warm(at, y));
    for (int s = -1; s < 2; s += 2) {
        put(out, 0, GL, at - 5, y + s * 3, c, 1);
        put(out, 0, GL + 1, at + 5, y + s * 3, c, 1);
        put(out, 0, 10, at, y + s * 3, c, 1);
    }
}

static void toggle(uint32_t *out, const struct item *q) {
    float y = q->y + q->h / 2, lit = warm(q->x + q->w / 2, y), on = q->flags & 4 ? .4f : 1;
    float at = q->x + 9 + (q->w - 18) * sat(q->value);
    uint32_t c = mix(colour[DIM], q->colour, fmaxf(q->value, lit));
    for (int row = -1; row < 2; row++) {
        put(out, 0, GL, q->x + 2, y + row * 5, c, on);
        put(out, 0, GL + 1, q->x + q->w - 2, y + row * 5, c, on);
        for (float x = q->x + 7; x < q->x + q->w - 5; x += 4.5f)
            if (fabsf(x - at) > 6)
                put(out, 1, x < at ? 10 : row ? 1 : 3, x, y + row * 5, c, (x < at ? .75f : .6f) * on);
        for (int i = -1; i < 2; i++)
            put(out, 1, q->value > .5f ? 14 : 8, at + i * 4, y + row * 5, q->value > .5f ? bright(q->colour, .45f) : colour[TEXT],
                (q->value > .5f ? 1 : .7f) * on);
    }
}

static void rule(uint32_t *out, const struct item *q) {
    int n = MAX(1, (int)(q->w / 6));
    float y = q->y + q->h / 2;
    for (int i = 0; i < n; i++) {
        float x = q->x + (i + .5f) * q->w / n, lit = warm(x, y);
        put(out, 1, lit > .4f ? 4 : 3, x, y, mix(colour[LINE], colour[ACCENT], .25f + 1.3f * lit), .8f + .2f * lit);
    }
}

static void check(uint32_t *out, const struct item *q) {
    float x = q->x + q->w / 2, y = q->y + q->h / 2, lit = warm(x, y);
    uint32_t c = mix(colour[DIM], q->colour, fmaxf(q->value, lit));
    for (int row = -1; row < 2; row++) {
        put(out, 0, GL, x - 8, y + row * 4, c, 1);
        put(out, 0, GL + 1, x + 8, y + row * 4, c, 1);
    }
    for (int i = -1; q->value > .5f && i < 2; i++)
        for (int s = -1; s < 2; s += 2)
            put(out, 1, 14, x + i * 3.4f, y + s * i * 3.6f, bright(q->colour, .4f), 1);
}

static void ring(uint32_t *out, const struct item *q) {
    float cx = q->x + q->w / 2, cy = q->y + q->h / 2, r = fminf(q->w, q->h) / 2 - 4;
    for (int j = 0; j < 3; j++, r -= 6) {
        int n = MAX(8, (int)(2 * (float)M_PI * r / 5.8f));
        for (int i = 0; i < n; i++) {
            float t = (i + .5f) / n, a = t * 2 * (float)M_PI - (float)M_PI / 2;
            float x = cx + cosf(a) * r, y = cy + sinf(a) * r, lit = warm(x, y);
            if (t < q->value)
                put(out, 1, MIN(GL - 1, 10 + (int)(5 * lit)), x, y, bright(q->colour, .5f * lit), 1);
            else
                put(out, 1, j == 1 ? 3 + (int)(3 * lit) : 2, x, y, mix(colour[LINE], q->colour, .3f + lit), .8f);
        }
    }
}

EXPORT void strip_picture(const uint32_t *in, uint32_t *out, int w, int h, float mx, float my, float reach) {
    int cw = FW * scale, ch = FH * scale;
    if (!atlas[1] || w < 1 || h < 1) {
        if (w > 0 && h > 0)
            memcpy(out, in, (size_t)w * h * 4);
        return;
    }
    int across = (w + cw - 1) / cw, down = (h + ch - 1) / ch;
    uint32_t *mean = malloc((size_t)across * down * 4);
    if (!mean)
        return;
    float lo = 255, hi = 0;
    int often[32] = {0}, most = 0;
    for (int r = 0; r < down; r++)
        for (int c = 0; c < across; c++) {
            uint32_t sum[3] = {0}, n = 0;
            for (int j = r * ch; j < MIN(h, (r + 1) * ch); j++)
                for (int i = c * cw; i < MIN(w, (c + 1) * cw); i++, n++)
                    for (int k = 0; k < 3; k++)
                        sum[k] += in[j * w + i] >> 8 * k & 255;
            for (int k = 0; k < 3; k++)
                sum[k] /= n;
            mean[r * across + c] = sum[2] << 16 | sum[1] << 8 | sum[0];
            float v = .3f * sum[2] + .59f * sum[1] + .11f * sum[0];
            lo = fminf(lo, v);
            hi = fmaxf(hi, v);
            often[(int)v >> 3]++;
        }
    for (int k = 1; k < 32; k++)
        if (often[k] > often[most])
            most = k;
    float rest = most * 8 + 4, span = fmaxf(fmaxf(hi - rest, rest - lo), 40);
    for (int r = 0; r < down; r++)
        for (int c = 0; c < across; c++) {
            uint32_t m = mean[r * across + c];
            float level = .3f * (m >> 16 & 255) + .59f * (m >> 8 & 255) + .11f * (m & 255);
            float v = sat((fabsf(level - rest) - 4) / span);
            const unsigned char *g = atlas[1] + (1 + (int)(powf(v, .55f) * (GL - 1.01f))) * ch * cw;
            uint32_t back = mix(m, 0, .5f - .15f * v), ink = level < rest - 8 && rest > 128 ? mix(m, 0, .75f) : mix(m, 0xffffff, .12f + .3f * v);
            for (int j = 0; j < ch && r * ch + j < h; j++)
                for (int i = 0; i < cw && c * cw + i < w; i++) {
                    int at = (r * ch + j) * w + c * cw + i;
                    uint32_t p = mix(back, ink, g[j * cw + i] / 255.f);
                    if (reach > 0) {
                        float d = hypotf(c * cw + i - mx, r * ch + j - my) / reach;
                        if (d < 1)
                            p = mix(p, in[at] & 0xffffff, 3 * (1 - d));
                    }
                    out[at] = 0xff000000 | p;
                }
        }
    free(mean);
}

// Same 46 ms Hann window and 64 log bands on every install. Called on the
// audio worker, never touches GTK or the renderer. Input: 2048 stereo s16le frames.
EXPORT void strip_spectrum(const unsigned char *pcm, float *out) {
    enum { N = 4096 };
    double re[N] = {0}, im[N] = {0};
    for (unsigned i = 0, j = 0; i < N/2; i++, pcm += 4) {
        int left = (int16_t)(pcm[0] | pcm[1] << 8);
        int right = (int16_t)(pcm[2] | pcm[3] << 8);
        double window = .5 - .5 * cos(2 * M_PI * i / (N/2 - 1));
        re[j] = (left + right) * window / 65536.;
        unsigned bit = N/2;
        while (j & bit) { j ^= bit; bit >>= 1; }
        j |= bit;  // bit-reversed order, second half zero-padded
    }
    for (int span = 2; span <= N; span *= 2) {
        double c = cos(2*M_PI/span), s = -sin(2*M_PI/span);
        for (int base = 0; base < N; base += span) {
            double x = 1., y = 0.;
            for (int i = base; i < base + span/2; i++) {
                int j = i + span/2;
                double r = x*re[j] - y*im[j], t = x*im[j] + y*re[j];
                re[j] = re[i] - r; im[j] = im[i] - t;
                re[i] += r; im[i] += t;
                double next = x*c - y*s;
                y = y*c + x*s;
                x = next;
            }
        }
    }
    int first = (int)round(35.*N/44100);
    for (int i = 0; i < 64; i++) {
        double hz = 35 * pow(16000./35, i/64.);
        int end = (int)round(35 * pow(16000./35, (i+1)/64.) * N/44100);
        double peak = 0.;
        for (int j = first; j < MAX(first+1, end); j++) {
            double power = re[j]*re[j] + im[j]*im[j];
            peak = MAX(peak, power);
        }
        double db = 20*log10(sqrt(peak)/512 + 1e-8) + 3.6*log2(hz/65);
        out[i] = sat((db + 51)/45);
        first = end;
    }
}

enum { BARS, MIRROR, WAVE, RIPPLE, SPARKS, SHAPES };
static float sound[64], sound_gain, rings[48], held;
static int shape;
static uint32_t turn;
EXPORT void strip_shape(int n) {
    shape = n >= 0 && n < SHAPES ? n : BARS;
}

EXPORT void strip_audio(const float *data, float amount) {
    memcpy(sound, data, sizeof sound);
    sound_gain = sat(amount);
    static int64_t last;
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    int64_t now = t.tv_sec * 1000ll + t.tv_nsec / 1000000;
    if (now - last > 1000)
        last = now - 12, held = 0, memset(rings, 0, sizeof rings);
    float bass = 0;
    for (int i = 0; i < 10; i++)
        bass = MAX(bass, sound[i]);
    for (; now - last >= 12; last += 12) {
        memmove(rings + 1, rings, sizeof rings - sizeof *rings);
        rings[0] = sound_gain ? sat((bass - held) * 3.2f) : 0;
        held += (bass - held) * .07f;
    }
    turn = now / 70;
}

// Audio only modulates the bar's existing glyph cells. No extra drawing
// pass, pixel lines, filled columns, geometry displacement or extra widget.
static float density(float x, float y) {
    if (!sound_gain || tall) return 0;
    x -= lyrics.x;
    y -= lyrics.y;
    // Include whole glyphs only. A missing or collapsed caption paints nothing.
    if (x < .5f*CW || x > lyrics.w - .5f*CW || y < .5f*CH || y > lyrics.h - .5f*CH)
        return 0;
    float v = y / lyrics.h;
    // Mirror the frequency range in the caption margins, bass nearest the words.
    float margin = MAX(CW, lyrics.value);
    float dist = MIN(x, lyrics.w - x);
    float p = sat(1.f - (dist - .5f*CW) / margin)*63;
    int j = MIN(62,(int)p);
    float band = sound[j] + (sound[j+1]-sound[j])*(p-j), loud = .42f + .58f*band;
    if (shape == MIRROR)
        return sound_gain * sat((band - fabsf(2*v - 1))*5 + .45f) * loud;
    if (shape == WAVE)
        return band < .04f ? 0 : sound_gain * sat(1.45f - fabsf(v - .93f + .86f*band) * lyrics.h / CH) * (.6f + .4f*band);
    if (shape == RIPPLE) {
        float away = p / 63 * 38 + 5 * sq(2*v - 1);
        int i = MIN(46, (int)away);
        return sound_gain * (rings[i] + (rings[i+1] - rings[i]) * (away - i)) * (1 - .35f * p / 63);
    }
    if (shape == SPARKS) {
        float luck = noise((uint32_t)(y / CH) * 7919u + (uint32_t)(x / CW) * 31u + turn * 104729u);
        return luck < band * .62f ? sound_gain * (.55f + .45f*band) : 0;
    }
    return sound_gain * sat((band+v-1)*6+.45f) * loud;
}

// Around an island, lying or standing: two straight sides, joined by round corners.
static void rim(uint32_t *out, const struct item *q) {
    float r = fminf(q->value, fminf(q->w, q->h) / 2) - 2.5f, x0 = q->x + 2.5f, y0 = q->y + 2.5f, w = q->w - 5, h = q->h - 5;
    const float run[4] = {w - 2 * r, h - 2 * r, w - 2 * r, h - 2 * r}, arc = (float)M_PI * r / 2;
    float total = 2 * (run[0] + run[1]) + 4 * arc;
    int n = total / 5.2f;
    for (int i = 0; i < n; i++) {
        float t = i * total / n, x, y;
        int side = 0;
        while (side < 3 && t >= run[side] + arc)
            t -= run[side++] + arc;
        bool flat = t < run[side];
        float past = fminf(t, run[side]), a = (side - 1) * (float)M_PI / 2 + (flat ? 0 : (t - run[side]) / r);
        float cx = side == 0 ? x0 + r + past : side == 1 ? x0 + w - r : side == 2 ? x0 + w - r - past : x0 + r;
        float cy = side == 0 ? y0 + r : side == 1 ? y0 + r + past : side == 2 ? y0 + h - r : y0 + h - r - past;
        x = cx + cosf(a) * r, y = cy + sinf(a) * r;
        float lit = warm(x, y);
        int k = !flat ? lit > .4f ? 10 : 2 : side & 1 ? lit > .5f ? 10 : BAR : lit > .5f ? 10 : lit > .22f ? 4 : 3;
        put(out, 1, k, x, y, mix(colour[LINE], colour[ACCENT], .18f + lit * 1.7f), .8f + .4f * lit);
    }
}

EXPORT void strip_paint(uint32_t *out) {
    if (!base)
        return;
    memcpy(out, base, (size_t)width * height * 4);
    float drift = flowx * .055f, lean = flowy * .02f;
    for (int r = 0; r < rows; r++)
        for (int c = 0; c < cols; c++) {
            float x = (c + .5f) * CW, y = (r + .5f) * CH, lit = heat[r * cols + c], hush = quiet[r * cols + c];
            float swell = sinf((x + drift * 6) * .021f + r * .9f) + sinf((x - drift * 4) * .047f - r * 1.3f + lean) +
                          .7f * sinf(x * .113f + drift + r * 2.1f);
            float grain = noise(r * 7919u + c), low = sat(.25f + .085f * swell) * (.62f + .6f * grain);
            float music = density(x, y);
            lit = sat(lit + music);
            float level = low*(1-.5f*music) + sat(lit) * (.75f + .35f * grain);
            int k = MIN(GL - 1, (int)(level * 14.5f));
            float alpha = ((.42f + .7f * low) * (panel ? .6f : 1) + .75f * sat(lit)) * hush;
            uint32_t ink = mix(colour[LINE], bright(colour[ACCENT], .3f * sat(lit - .5f)), .26f + 1.25f * lit);
            if (music > 0) {
                ink = mix(ink, colour[ACCENT], sat(1.6f * music - .35f));
                alpha += music * .14f * (1-hush) * (hush>.1f);
            }
            put(out, 0, k, x, y, ink, alpha);
        }
    for (int n = 0; n < count; n++) {
        const struct item *q = items + n;
        if (q->kind == ISLAND)
            rim(out, q);
        else if (q->kind == GAUGE)
            (q->flags & 1 ? flower : gauge)(out, q);
        else if (q->kind == BOX)
            radar_box(out, q);
        else if (q->kind == FRAME)
            radar_frame(out, q);
        else if (q->kind == WORD)
            word(out, q);
        else if (q->kind == DATE || q->kind == CLOCK)
            date(out, q);
        else if (q->kind == BUTTON && tall)
            button(out, q);
        else if (q->kind == SLIDER)
            slider(out, q);
        else if (q->kind == SWITCH)
            toggle(out, q);
        else if (q->kind == RULE)
            rule(out, q);
        else if (q->kind == CHECK)
            check(out, q);
        else if (q->kind == RING)
            ring(out, q);
    }
    for (int n = 0; n < count; n++)
        if (items[n].kind == PANEL)
            outline(out, items[n].x, items[n].y, items[n].x + items[n].w, items[n].y + items[n].h,
                    mix(colour[LINE], colour[ACCENT], .35f), bright(colour[ACCENT], .3f), .9f, true);
    if (hover > .02f && tall)
        outline(out, hx0 - 2, hy0 - 2, hx1 + 2, hy1 + 2, bright(colour[ACCENT], .3f), bright(colour[ACCENT], .7f), hover, true);
    else if (hover > .02f) {
        float mid = (float)height / scale / 2;
        for (int n = -1; n <= 1; n++) {
            put(out, 0, n ? n < 0 ? 4 : 4 : GL + 8, hx0 + (n ? 2.5f : 0), mid + n * 11, bright(colour[ACCENT], .3f), hover);
            put(out, 0, n ? 4 : GL + 8, hx1 - (n ? 2.5f : 0), mid + n * 11, bright(colour[ACCENT], .3f), hover);
        }
        for (int n = -8; n <= 8; n += 4) {
            put(out, 0, GL + 8, hx0, mid + n, bright(colour[ACCENT], .3f), hover);
            put(out, 0, GL + 8, hx1, mid + n, bright(colour[ACCENT], .3f), hover);
        }
    }
}

struct live {
    float x0, x1, mx, my, age, level, g0, g1, digits, fade;
    uint32_t ink;
    char text[8];
};

EXPORT void strip_live(uint32_t *out, int w, int h, const struct live *q) {
    if (!atlas[0] || w < 1 || h < 1)
        return;
    int was[4] = {width, height, cols, rows};
    float *kept = heat;
    width = w * scale, height = h * scale, cols = (w + CW - 1) / CW, rows = (h + CH - 1) / CH;
    memset(out, 0, (size_t)width * height * 4);
    heat = calloc(cols * rows, sizeof *heat);
    struct item pill = {.kind = ISLAND, .x = q->x0, .y = 0, .w = q->x1 - q->x0, .h = h, .value = 21};
    if (heat && pill.w > 8) {
        float r = fminf(21, fminf(pill.w, pill.h) / 2), mid = (q->x0 + q->x1) / 2, front = q->age * 620;
        for (int j = 0; j < height; j++)
            for (int i = MAX(0, (int)((q->x0 - 14) * scale)); i < MIN(width, ceilf((q->x1 + 14) * scale)); i++) {
                float d = inside(&pill, (i + .5f) / scale, (j + .5f) / scale, r);
                int a = (d > 0 ? 1 : .96f * sq(sat(1 + d / (pale ? 4 : 14)))) * 255;
                uint32_t c = d > 0 ? colour[GROUND] : mix(colour[GROUND], 0, pale ? 0 : .55f);
                out[j * width + i] = (uint32_t)a << 24 | (c >> 16 & 255) * a / 255 << 16 | (c >> 8 & 255) * a / 255 << 8 | (c & 255) * a / 255;
            }
        for (int n = 0; n < rows; n++)
            for (int c = 0; c < cols; c++) {
                float x = (c + .5f) * CW, y = (n + .5f) * CH;
                float near = .8f * expf(-sq((x - q->mx) / 46) - sq((y - q->my) / 34));
                float wave = expf(-sq((fabsf(x - mid) - front) / 22)) * expf(-q->age * 2.6f);
                heat[n * cols + c] = sat(near + wave);
            }
        int beat = q->age < .6f ? q->age * 30 : 18;
        for (int n = 0; n < rows; n++)
            for (int c = 0; c < cols; c++) {
                float x = (c + .5f) * CW, y = (n + .5f) * CH, lit = heat[n * cols + c];
                if (inside(&pill, x, y, r) < 5)
                    continue;
                float grain = noise(n * 7919u + c + beat * 104729u * (lit > .3f));
                put(out, 0, MIN(GL - 1, (int)((.10f + .16f * grain + lit * .8f) * 14)), x, y,
                    mix(colour[LINE], q->ink, .2f + lit), .16f + .5f * lit);
            }
        for (int n = 0; n < cols * rows; n++)
            heat[n] = fmaxf(heat[n], .30f);
        rim(out, &pill);
        if (q->level >= 0 && q->g1 > q->g0) {
            int n = (q->g1 - q->g0) / FW;
            for (int i = 0; i < n; i++) {
                float at = (i + .5f) / n, x = q->g0 + (i + .5f) * FW, part = sat(q->level * n - i), tip = expf(-sq((q->level * n - i - .5f) / 1.6f));
                float shut = sat((q->age - .05f - .22f * fabsf(at - .5f)) / .16f);
                for (int k = -1; k <= 1; k++) {
                    float grain = noise(i * 131u + k * 17u + (shut < 1 ? beat * 7717u : 0)), lift = heat[MIN(rows - 1, MAX(0, (int)((h / 2.f + k * FH) / CH))) * cols + MIN(cols - 1, (int)(x / CW))] - .3f;
                    int glyph = shut < 1 ? (part > 0 ? 7 : 1) + grain * (part > 0 ? 8 : 5) : part > 0 ? 10 + 3 * grain + 2 * tip : k ? 1 : 3;
                    put(out, 1, MIN(glyph, GL - 1), x, h / 2.f + k * FH, part > 0 ? bright(q->ink, .5f * tip + .3f * lift) : mix(colour[DIM], q->ink, lift),
                        (part > 0 ? .55f + .45f * MAX(at, tip) : .30f + .5f * lift) * q->fade);
                }
            }
        }
        if (q->text[0] && q->fade > .5f) {
            struct item d = {.kind = DATE, .x = q->digits, .y = 0, .w = 90, .h = h, .colour = colour[TEXT]};
            memcpy(d.text, q->text, sizeof d.text);
            date(out, &d);
        }
    }
    free(heat);
    heat = kept;
    width = was[0], height = was[1], cols = was[2], rows = was[3];
}
