// Pointer-driven scenes. All frames are rendered in the same process as the
// ASCII eye. Static content is cached at output size; animation sleeps at rest.
enum scene { EYE, DRAGON, BLACKHOLE, STORM, KOI, PHOENIX, AURORA, GALAXY, MANDALA, EMBER };
static enum scene mode = EYE;
static const char *names[] = {"eye", "dragon", "singularity", "storm", "koi", "phoenix", "aurora", "galaxy", "mandala", "ember"};
static const char *layers[] = {"drift-vermilion", "drift-dragon", "drift-singularity", "drift-storm",
                               "drift-koi", "drift-phoenix", "drift-aurora", "drift-galaxy", "drift-mandala",
                               "drift-ember"};
static bool choose(const char *path) {
    const char *base = strrchr(path, '/');
    base = base ? base + 1 : path;
    for (int i = 0; i <= EMBER; i++) {
        size_t n = strlen(names[i]);
        if (!strncmp(base, names[i], n) && (!base[n] || !strcmp(base + n, ".jpg"))) {
            mode = i;
            return true;
        }
    }
    return false;
}
typedef struct {
    float x, y;
} Point;
static Point P(float x, float y) { return (Point){x, y}; }
static Point lerp(Point a, Point b, float t) {
    return P(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
}
static Point shift(Point a, float u, float v) { return P(a.x + u, a.y + v); }
static Point polar(Point a, float t, float r) { return shift(a, cosf(t) * r, sinf(t) * r); }
static float separation(Point a, Point b) { return hypotf(a.x - b.x, a.y - b.y); }
static float heading(Point a, Point b) { return atan2f(b.y - a.y, b.x - a.x); }
static const float tau = 6.283185307f;
static Point tail[20];
static float energy, phase;
static bool started;
static float W, H, S;
static cairo_t *c;
static cairo_surface_t *plate, *disk;
static uint32_t rngseed;
static float rnd(void) { return rand1(++rngseed); }
static float uniform(float a, float b) { return a + (b - a) * rnd(); }
#define RGB(col) (((col) >> 16) & 255) / 255., (((col) >> 8) & 255) / 255., ((col) & 255) / 255.
static void ink(int col, float alpha) { cairo_set_source_rgba(c, RGB(col), alpha); }
static void stop(cairo_pattern_t *p, double t, int col, float alpha) {
    cairo_pattern_add_color_stop_rgba(p, t, RGB(col), alpha);
}
static void fill(int col, float a) {
    ink(col, a);
    cairo_fill(c);
}
static void stroke(int col, double w, float a) {
    ink(col, a);
    cairo_set_line_width(c, w);
    cairo_stroke(c);
}
static void mv(float x, float y) { cairo_move_to(c, x, y); }
static void ln(float x, float y) { cairo_line_to(c, x, y); }
static void cv(float a, float b, float d, float e, float f, float g) {
    cairo_curve_to(c, a, b, d, e, f, g);
}
static void ball(float x, float y, float r, int col, float a) {
    cairo_arc(c, x, y, r, 0, tau);
    fill(col, a);
}
static void halo(float x, float y, float r, int col, float alpha) {
    cairo_pattern_t *p = cairo_pattern_create_radial(x, y, 0, x, y, r);
    stop(p, 0, col, alpha);
    stop(p, .26, col, alpha * .44);
    stop(p, .60, col, alpha * .116);
    stop(p, 1, col, 0);
    cairo_set_source(c, p);
    cairo_rectangle(c, x - r, y - r, 2 * r, 2 * r);
    cairo_fill(c);
    cairo_pattern_destroy(p);
}
static void sky(int a, int b, int d) {
    cairo_pattern_t *p = cairo_pattern_create_linear(0, 0, 0, H);
    stop(p, 0, a, 1);
    stop(p, .64, b, 1);
    stop(p, 1, d, 1);
    cairo_set_source(c, p);
    cairo_paint(c);
    cairo_pattern_destroy(p);
}
static void motes(int n, int col) {
    for (int i = 0; i < n; i++) {
        float x = rnd() * W, y = rnd() * H, r = .3 + sq(sq(rnd())) * 1.35;
        if (i % 38 == 0) {
            halo(x, y, 11 * r, col, .32);
            mv(x - 4 * r, y);
            ln(x + 4 * r, y);
            mv(x, y - 5 * r);
            ln(x, y + 5 * r);
            stroke(col, .58, .66);
        }
        ball(x, y, r, col, uniform(.14, .86));
    }
}
static void world(cairo_t *ctx) {
    c = ctx;
    cairo_scale(c, S, S);
    cairo_set_line_cap(c, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(c, CAIRO_LINE_JOIN_ROUND);
}
// A chain of low-pass filters makes a short, bounded wake. No clock-driven
// repaint once the last point has settled. Coordinates are relative to output.
static bool track(float x, float y) {
    Point p = P(sat(x), sat(y));
    if (!started) {
        for (int i = 0; i < 20; i++)
            tail[i] = p;
        started = true;
        return true;
    }
    float speed = separation(tail[0], p);
    bool dirty = false;
    for (int i = 0; i < 20; i++) {
        Point q = i ? tail[i - 1] : p;
        float gap = separation(tail[i], q);
        if (gap > .00029f) {
            tail[i] = lerp(tail[i], q, i ? .57f : .53f);
            dirty = true;
        } else
            tail[i] = q;
    }
    phase += fminf(speed * 3, .22f);
    energy = fmaxf(energy * .88f, sat(speed * 14));
    return dirty || energy > .009f;
}
static Point wake(int i) { return P(tail[i].x * W, tail[i].y * H); }

// Render detailed paths only once, then composite the transparent sprites.
static cairo_surface_t *sprites[80];
static cairo_t *sprite_begin(int i, int w, int h, float x, float y) {
    cairo_t *saved = c;
    sprites[i] = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w, h);
    c = cairo_create(sprites[i]);
    cairo_set_line_cap(c, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(c, CAIRO_LINE_JOIN_ROUND);
    cairo_translate(c, x, y);
    return saved;
}
static void sprite_end(cairo_t *saved) {
    cairo_destroy(c);
    c = saved;
}
static void stamp(int i, Point pos, float angle, float sx, float sy, float x, float y) {
    cairo_save(c);
    cairo_translate(c, pos.x, pos.y);
    cairo_rotate(c, angle);
    cairo_scale(c, sx, sy);
    cairo_set_source_surface(c, sprites[i], -x, -y);
    cairo_pattern_set_filter(cairo_get_source(c), CAIRO_FILTER_FAST);
    cairo_rectangle(c, -x, -y, cairo_image_surface_get_width(sprites[i]),
                    cairo_image_surface_get_height(sprites[i]));
    cairo_identity_matrix(c);
    double l, t, r, b;
    cairo_path_extents(c, &l, &t, &r, &b);
    cairo_new_path(c);
    cairo_rectangle(c, floor(l), floor(t), ceil(r) - floor(l), ceil(b) - floor(t));
    cairo_clip(c);
    cairo_paint(c);
    cairo_restore(c);
}

// A gilded river dragon, articulated along an arc-length sampled spine.
static void night(void) {
    sky(0x030a1c, 0x124052, 0x030813);
    halo(.74 * W, 254, 556, 0x5ea7b3, .64);
    motes(1400, 0xd6edff);
    float u = W * .74;
    halo(u, 251, 304, 0xffcf7b, .7);
    ball(u, 251, 137, 0xffdf9c, 1);
    cairo_save(c);
    cairo_arc(c, u, 251, 137, 0, tau);
    cairo_clip(c);
    for (int i = 0; i < 350; i++)
        ball(u + uniform(-142, 142), 251 + uniform(-142, 142), uniform(2, 31), 0xbf734a,
             uniform(.008, .052));
    cairo_restore(c);
    for (int i = 0; i < 120; i++) {
        float x = uniform(0, W), y = uniform(98, 685);
        cairo_save(c);
        cairo_translate(c, x, y);
        cairo_scale(c, 2.7, .12);
        halo(0, 0, uniform(60, 225), 0x9bdeef, uniform(.025, .14));
        cairo_restore(c);
    }
    int mountains[] = {0x205267, 0x15364c, 0x0b2136, 0x07172b, 0x030d1c};
    for (int i = 0; i < 5; i++) {
        mv(0, H);
        float prev = 0;
        for (int x = 0; x < W + 8; x += 4) {
            float a = x * .009f + i * 3.91f;
            prev = .91f * prev + uniform(-10, 10);
            ln(x, 627 + i * 90 + 65 * sinf(a) + 29 * sinf(2.37f * a) + 20 * sinf(4.8f * a) + prev -
                      139 * sq(2 * x / W - 1));
        }
        ln(W, H);
        fill(mountains[i], .96);
    }
    motes(500, 0xffb153);
}
static void dragon_head(Point pos, float angle, float scale) {
    cairo_save(c);
    cairo_translate(c, pos.x, pos.y);
    cairo_rotate(c, angle);
    cairo_scale(c, scale, scale);
    for (int sign = -1; sign <= 1; sign += 2) {
        cairo_save(c);
        cairo_scale(c, 1, sign);
        // swept mane, gilded antlers and ears
        for (int i = 9; i >= 0; --i) {
            float a = 35 + i * 4;
            mv(2, 13);
            cv(-43, a + 14, -95 - i * 5, 39 + i * 7, -159 + i * 6, 67 + i * 6);
            cv(-101, 84, -69, 15, -32, 9);
            fill(i % 2 ? 0x086374 : 0x0ba598, .94);
            mv(-18, 21);
            cv(-64, a + 3, -92 - i * 4, 36 + i * 7, -159 + i * 6, 67 + i * 6);
            stroke(i % 3 ? 0x4fffe3 : 0xffcf74, 1.3, .82);
        }
        mv(-28, 28);
        cv(-85, 84, -138, 47, -207, 88);
        cv(-164, 45, -126, 64, -149, 116);
        cv(-122, 97, -142, 58, -108, 64);
        cv(-64, 68, -60, 34, -28, 28);
        fill(0xe5a044, 1);
        mv(-28, 32);
        cv(-88, 88, -138, 43, -207, 88);
        stroke(0xffeab0, 3, 1);
        mv(-98, 61);
        cv(-103, 82, -80, 102, -95, 129);
        cv(-65, 100, -94, 80, -86, 58);
        fill(0xffcd76, 1);
        mv(-28, 14);
        cv(-51, 46, -79, 36, -101, 29);
        cv(-58, 22, -70, -1, -28, 14);
        fill(0x0c4658, 1);
        mv(-26, 15);
        cv(-54, 51, -86, 32, -101, 29);
        stroke(0x8affdd, 2, 1);
        cairo_restore(c);
    }
    cairo_save(c);
    cairo_scale(c, 1, .88);
    ball(-12, 0, 62, 0x062333, 1);
    ball(-9, 0, 56, 0x12827b, 1);
    cairo_restore(c);
    for (int sign = -1; sign <= 1; sign += 2) {
        cairo_save(c);
        cairo_scale(c, 1, sign);
        mv(-53, 0);
        cv(-40, 35, -28, 60, 7, 49);
        cv(35, 44, 40, 17, 72, 23);
        ln(83, 0);
        fill(0x073845, 1);
        mv(-46, 0);
        cv(-4, 1, 10, 35, 39, 36);
        cv(22, 6, 57, 20, 76, 12);
        ln(84, -1);
        fill(0x209d89, 1);
        mv(-14, 40);
        cv(6, 26, 22, 29, 31, 21);
        cv(16, 47, 0, 43, -14, 40);
        fill(0xffb834, 1);
        halo(11, 33, 32, 0xffb132, .86);
        ball(12, 34, 6, 0xffffbb, 1);
        ball(14, 33, 3, 0x501317, 1);
        mv(-46, 49);
        cv(3, 52, 9, 14, 44, 23);
        cv(18, 17, 7, 19, -46, 49);
        fill(0xffdd83, 1);
        mv(-37, 44);
        cv(3, 17, 5, 19, 33, 16);
        stroke(0x79facc, 3, 1);
        mv(-35, 49);
        cv(31, 79, 34, 21, 81, 27);
        stroke(0xffce70, 3, .96);
        for (int i = 0; i < 3; i++) {
            mv(43 + i * 10, 23);
            ln(50 + i * 10, 33);
            ln(51 + i * 10, 21);
            fill(0xfff6cd, 1);
        }
        float wave = 18 * sinf(phase + sign * .7f);
        mv(70, 16);
        cv(148, 46 + wave, 93, 148, -16, 116 + wave);
        cv(-136, 76, -124, 198 + wave, -231, 140);
        stroke(0xffbd58, 2.4, .84);
        mv(74, 17);
        cv(145, 41 + wave, 82, 139, -32, 107 + wave);
        cv(-101, 81, -181, 178, -197, 109);
        stroke(0x7cffec, 1.3, .78);
        cairo_restore(c);
    }
    ball(69, 0, 21, 0x41cead, 1);
    ball(75, 10, 4, 0x002833, 1);
    ball(75, -10, 4, 0x002833, 1);
    for (int i = 0; i < 5; i++) {
        float x = -51 + 16 * i;
        mv(x, 0);
        ln(x + 13, 10);
        ln(x + 26, 0);
        ln(x + 13, -10);
        fill(i % 2 ? 0xefad4d : 0xffde8d, 1);
    }
    cairo_restore(c);
}
static void cache_dragon(void) {
    if (sprites[0])
        return;
    cairo_t *saved = sprite_begin(0, 404, 370, 250, 185);
    dragon_head(P(0, 0), 0, 1);
    sprite_end(saved);
    for (int i = 0; i < 20; i++) {
        saved = sprite_begin(1 + i, 100, 164, 52, 104);
        float r = 6 + 45 * i / 19.f;
        mv(-8, -r * .58);
        cv(-21, -r * 1.15, -20, -r * 1.55, -r * .86, -r * 1.92);
        ln(9, -r * .74);
        fill(0xd48d3c, .97);
        mv(-6, -r * .8);
        ln(-r * .86, -r * 1.92);
        stroke(0xffda77, 1.6, .9);
        mv(20, -r);
        ln(-14, -r);
        cv(-26, -r * .68, -26, r * .68, -14, r);
        ln(20, r);
        fill(0x0c7676, 1);
        for (int m = -2; m <= 2; m++) {
            float z = r * m * .376f, u = (m & 1) ? 2 : -6;
            mv(u + 20, z - r * .23);
            cv(u - 12, z - r * .27, u - 12, z + r * .28, u + 20, z + r * .23);
            fill(m == -2 ? 0x2fd4be : m == 2 ? 0xb07637 : 0x084154, 1);
            mv(u + 18, z - r * .20);
            cv(u - 13, z - r * .22, u - 13, z + r * .22, u + 18, z + r * .20);
            stroke(m == 2 ? 0xffe29d : 0x4feac7, 1.6, .91);
        }
        sprite_end(saved);
    }
}
static void dragon(void) {
    cache_dragon();
    Point pearl = wake(0), p = wake(2), delayed = wake(12);
    float sway = phase * .52f + (p.y / H - .5f) * 2, scale = fminf(1, W / 1470);
    // Sweep the spine through a smooth turn instead of flipping at the midline.
    float turn = .5f + .5f * tanhf((p.x / W - .415f) * 12), dir = 2 * turn - 1;
    float theta = -tau * .25f + dir * (1.30f + .73f * (p.y / H - .5f) + .14f * sinf(sway)) +
                  .00028f * (p.y - delayed.y);
    Point head = polar(p, theta + M_PI, 148 * scale);
    head.x = fminf(W - 66, fmaxf(66, head.x));
    head.y = fminf(H - 104, fmaxf(104, head.y));
    theta = heading(head, p);
    Point spine[122];
    spine[0] = head;
    float distance = (dir > 0 ? head.x : W - head.x);
    float step = fminf(14 * scale, (distance - 29) / 102);
    for (int i = 1; i <= 121; i++) {
        float t = i / 121.f, blend = sat(t * 5.5f), a = -tau * .25f + dir * tau * .25f;
        a += (1.16f * sinf(t * 11.7f + sway - 1.08f) + .24f * sinf(20 * t + 1.3f)) *
             (.73f + .27f * fabsf(dir));
        a += .00035f * (p.y - delayed.y) + .14f * sinf(t * 23 + sway);
        a += sat((t - .14f) * 3) * (1 - sq(dir)) * (1.66f + 1.2f * sinf(8 * t));
        a = theta + atan2f(sinf(a - theta), cosf(a - theta)) * blend;
        float top = sat((251 - spine[i - 1].y) / 247), bottom = sat((spine[i - 1].y - H + 251) / 247);
        float dx = -cosf(a), dy = -sinf(a);
        dy = dy * (1 - MAX(top, bottom)) + top - bottom;
        spine[i] = shift(spine[i - 1], dx * step, dy * step);
    }
    Point tip = spine[120];
    for (int j = -3; j <= 3; j++) {
        float a = heading(spine[116], tip) + .13f * j;
        Point q = polar(tip, a, scale * (104 - 16 * abs(j)));
        mv(tip.x, tip.y);
        cv(tip.x - 40 * dir, tip.y + 13 * j, q.x + 15 * dir, q.y + 40, q.x, q.y);
        stroke(j % 2 ? 0xf6b151 : 0x35e6cd, 3.8 - .48 * abs(j), .85);
    }
    for (int i = 119; i >= 1; i -= 2) {
        float t = i / 121.f;
        float a = heading(spine[i + 1], spine[i - 1]);
        int idx = 1 + (int)(19 * powf(1 - t, .65f));
        stamp(idx, spine[i], a, step / 12, scale, 52, 104);
    }
    stamp(0, head, theta, 1.14f * scale, 1.14f * scale, 250, 185);
    if (!sprites[21]) {
        cairo_t *saved = sprite_begin(21, 208, 208, 104, 104);
        halo(0, 0, 104, 0xff8826, .8);
        halo(0, 0, 55, 0xffde67, 1);
        ball(0, 0, 14, 0xffe494, 1);
        ball(-3, -3, 9, 0xfffada, 1);
        sprite_end(saved);
    }
    stamp(21, pearl, 0, 1, 1, 104, 104);
    for (int i = 0; i < 49; i++) {
        float a = rand1(i) * tau + phase;
        Point q = polar(pearl, a, 22 + rand1(607 + i) * 49);
        ball(q.x, q.y, rand1(i + 98) * 2, 0xffcf64, .77);
    }
}

static uint32_t pixel(float r, float g, float b, float a) {
    int alpha = 255 * sat(a);
    return (uint32_t)alpha << 24 | (uint32_t)(sat(r) * alpha) << 16 |
           (uint32_t)(sat(g) * alpha) << 8 | (uint32_t)(sat(b) * alpha);
}
static void cosmos(void) {
    sky(0x01030d, 0x090a23, 0x030611);
    halo(.8 * W, 150, 820, 0x243e8f, .69);
    halo(.14 * W, 740, 770, 0x822c6b, .48);
    motes(5200, 0xb3dfff);
    motes(970, 0xffce97);
    // Precompute luminous dust, lensed far side and the photon ring once.
    const int w = 1920, h = 960;
    disk = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w, h);
    uint32_t *out = (uint32_t *)cairo_image_surface_get_data(disk);
    for (int j = 0; j < h; j++)
        for (int i = 0; i < w; i++) {
            float x = (i - w / 2) / 220.f, y = (j - h / 2) / 220.f, d = sqrtf(x * x + y * y),
                  r = d - 1;
            float v = y + .022f * sinf(4 * x);
            float z = (v - .11f * sqrtf(fmaxf(0, 1.5f - x * x))) * 5.3f;
            float rad = sqrtf(x * x + z * z);
            float far = 1.13f + v * .13f;
            float arc = d - far;
            float dust = rand1(j * w + i) - .5f;
            float waves = rad * 172 + 3.8f * sinf(rad * 27 + x) + dust * .71f;
            float threads = .79f + .18f * sinf(waves) + .16f * sinf(waves * 2.1f + .9f) +
                            .08f * sinf(waves * 3.7f) + .25f * dust;
            float band =
                expf(-fabsf(rad - 1.48f) * .95f) * sat((rad - 1.16f) * 6) * sat((4.23f - rad) * 1.3f);
            band *= sat(3.4f * v + sat(r * 6.0f) + .01f);
            float trail = expf(-fabsf(arc - .084f) * 7.5f) * sat((arc + .02f) * 25) *
                          (.56f + .22f * sinf(arc * 183 + x * 3) + .31f * dust) *
                          sat(-v * 2.4f + .27f);
            float main = 1.58f * band * threads + 1.6f * trail;
            float white = expf(-fabsf(r) * 98) * 1.7f + expf(-fabsf(r) * 22) * .66f;
            float shine = expf(-fabsf(r) * 3.2f) * sat(1 + r * 6) +
                          .76f * expf(-fabsf(v) * 4.1f) * sat((4.3f - fabsf(x)) * .42f) *
                              (.28f + .72f * sat(2 * r));
            float side = sat(.5f + .35f * x);
            float l = main * (1.65f - .69f * side) + white;
            float R = l * (1.66f - side * 1.14f) + shine * .58f + white * .25f,
                  G = l * (.74f + .05f * side) + l * l * .142f + shine * .124f,
                  B = l * (.24f + side * 1.02f) + l * l * .097f + shine * .30f;
            float a = fmaxf(sat(1.48f - r * 2), sat(shine * 1.3f + main * 2.8f));
            a *= sat((2.17f - fabsf(y)) * 3) * sat((4.35f - fabsf(x)) * 2);
            out[j * w + i] = pixel(R + .005f, G + .004f, B + .017f, a);
        }
    cairo_surface_mark_dirty(disk);
}
static void singularity(void) {
    Point p = wake(2);
    float u = p.x / W - .5f, v = p.y / H - .5f;
    Point center = P(W * (.5f + .37f * u), H * (.5f + .34f * v));
    float a = -.22f + u * 1.3f + v * .43f;
    float scale = fminf(1, W / 1650.f) * (.89f + .25f * v + .045f * energy);
    cairo_save(c);
    cairo_translate(c, center.x, center.y);
    cairo_rotate(c, a);
    cairo_scale(c, scale, scale * (1 + .23 * v));
    cairo_set_source_surface(c, disk, -960, -480);
    cairo_pattern_set_filter(cairo_get_source(c), CAIRO_FILTER_FAST);
    cairo_paint(c);
    // Streaks spin in opposite directions on the near and far sides.
    for (int i = 0; i < 210; i++) {
        float b = rand1(i + 26) * tau + phase * .18f / (1 + rand1(i + 532));
        float r = 283 + rand1(i + 33) * 505;
        float k = .16f + rand1(i + 547) * .2f;
        float x = cosf(b) * r, y = sinf(b) * r * k;
        if (y < 0 && x * x + y * y < 53000)
            continue;
        float t = .016f + .07f * energy;
        mv(x, y);
        ln(r * cosf(b + t), r * k * sinf(b + t));
        stroke(x < 0 ? 0xffc279 : 0x93dfff, uniform(.45, 1.6), uniform(.14, .68));
    }
    cairo_restore(c);
}

static void thundercloud(void) {
    sky(0x050615, 0x0a0826, 0x020511);
    halo(W * .27, 240, 715, 0x400c85, .56);
    halo(.81 * W, 703, 786, 0x092e7b, .6);
    motes(1942, 0x88aaff);
    for (int j = 0; j < 9; j++) {
        float a = j * tau / 9.f;
        Point p = polar(P(W * .5, H * .5), a, 336 + 139 * sinf(3 * a));
        halo(p.x, p.y, 245, j % 2 ? 0x164dac : 0x7e1cb6, .19);
    }
}
static float driftwave(int k) { return sinf(phase * 1.9f + rand1(k) * tau); }
// Small additive brush atlas: render branches with linear cost in bolt length.
static struct slot *dst;
static inline void spark(int x, int y, int col) {
    if ((unsigned)x >= (unsigned)dst->w || (unsigned)y >= (unsigned)dst->h)
        return;
    uint32_t *a = dst->ptr + y * dst->w + x;
    uint32_t rb = (*a & 0xff00ff) + (col & 0xff00ff), g = (*a & 0xff00) + (col & 0xff00);
    uint32_t carry = rb & 0x1000100;
    rb |= carry - (carry >> 8);
    *a = 0xff000000u | (rb & 0xff00ff) | MIN(g, 0xff00u);
}
static void discharge(Point a, Point b, bool small, int hue) {
    float dx = (b.x - a.x) * S, dy = (b.y - a.y) * S;
    int n = 1 + (int)fmaxf(fabsf(dx), fabsf(dy));
    dx /= n;
    dy /= n;
    bool vertical = fabsf(dy) > fabsf(dx);
    int pal = hue == 0x7340ff;
    static const int tones[2][10] = {{0xacdeff, 0x246dff, 0x06368e, 0x03206e, 0x02164f, 0x020f3b,
                                      0x010c2c, 0x010923, 0x010619, 0x010512},
                                     {0xe5d6ff, 0x8048ff, 0x451695, 0x26086e, 0x180645, 0x12043a,
                                      0x0e0331, 0x0b0323, 0x09021b, 0x050119}};
    for (int i = 0; i < n; i++) {
        float u = a.x * S + i * dx, v = a.y * S + i * dy;
        int x = (int)u, y = (int)v;
        int r = small ? 2 : 9;
        for (int j = -r; j <= r; j++)
            spark(x + (vertical ? j : 0), y + (vertical ? 0 : j),
                  tones[pal][abs(j) + (small ? 3 : 0)]);
    }
}
static void bolt(Point a, Point b, int steps, float arc, int key, int hue, bool branch) {
    Point pts[81];
    float heading0 = heading(a, b) + tau * .25f;
    for (int j = 0; j <= steps; j++) {
        float t = (float)j / steps;
        float d = arc * sinf(t * 3.14159f) *
                  (.61f * sinf(t * 7 + rand1(key) * tau + phase * .49f) +
                   .21f * sinf(t * 21 + key + phase) + .08f * driftwave(key + j) +
                   .13f * (rand1(key + 17 * j) - .5f));
        pts[j] = polar(lerp(a, b, t), heading0, d);
    }
    if (!branch) {
        for (int i = 0; i < 6; i++) {
            int j = 9 + rand1(i + key * 13) * (steps - 18);
            Point q = pts[j];
            float a0 = heading(a, b) + (.34f + .98f * rand1(key + j)) * (i % 2 ? 1 : -1);
            bolt(q, polar(q, a0, uniform(62, 201)), 21, 42, key * 3 + i, hue, true);
        }
    }
    for (int j = 1; j <= steps; j++)
        discharge(pts[j - 1], pts[j], branch, hue);
}
static void storm(void) {
    Point p = wake(0);
    cairo_set_operator(c, CAIRO_OPERATOR_ADD);
    for (int i = 0; i < 7; i++) {
        float a = tau * i / 7 - .27f + .082f * driftwave(700 + i);
        Point root = P(W * (.5f + .561f * cosf(a)), H * (.5f + .663f * sinf(a)));
        int hue = i % 2 == 0 ? 0x7340ff : 0x007dfa;
        bolt(root, p, 76, 137 + 80 * energy, 100 * i + 32, hue, false);
    }
    cairo_surface_mark_dirty(cairo_get_target(c));
    if (!sprites[0]) {
        cairo_t *saved = sprite_begin(0, 256, 256, 128, 128);
        halo(0, 0, 123, 0x448eff, .9);
        halo(0, 0, 37, 0xdaffff, 1);
        sprite_end(saved);
        saved = sprite_begin(1, 140, 140, 70, 70);
        halo(0, 0, 68, 0x2665fc, .31);
        sprite_end(saved);
    }
    for (int i = 0; i < 20; i += 4)
        stamp(1, wake(i), 0, 1, 1, 70, 70);
    stamp(0, p, 0, 1, 1, 128, 128);
    for (int i = 0; i < 127; i++) {
        float a = rand1(i + 39) * tau + .33f * phase;
        float r = rand1(i * 5 + 127);
        Point q = polar(p, a, 18 + (92 + energy * 145) * r);
        Point tip = polar(q, a, rand1(i) * 19 * r);
        mv(q.x, q.y);
        ln(tip.x, tip.y);
        stroke(i % 2 ? 0xff95eb : 0x81fdff, uniform(.5, 2), .74f * (1 - r * .85f));
    }
}

static void pond(void) {
    sky(0x031d29, 0x065054, 0x021822);
    for (int i = 0; i < 88; i++) {
        float x = W * rnd(), y = H * rnd();
        halo(x, y, uniform(80, 410), i % 2 ? 0x068b88 : 0x021326, uniform(.18, .57));
    }
    for (int i = 0; i < 65; i++) {
        float a = uniform(0, tau);
        float x = W * (.5f + .52f * cosf(a)), y = H * (.5f + .52f * sinf(a));
        float r = uniform(23, 120);
        x += uniform(-94, 94);
        y += uniform(-53, 53);
        cairo_save(c);
        cairo_translate(c, x, y);
        cairo_rotate(c, a);
        cairo_scale(c, 1, .77);
        ball(2, 9, r + 3, 0x001d2b, .5);
        mv(0, 0);
        cairo_arc(c, 0, 0, r, .18, tau - .18);
        fill(i % 2 ? 0x165547 : 0x185f53, .96);
        for (int k = 1; k <= 22; k++) {
            Point p = polar(P(0, 0), k * tau / 23, r * .98f);
            mv(0, 0);
            ln(p.x, p.y);
            stroke(0x98db82, 1, .25);
        }
        cairo_arc(c, 0, 0, r, .18, tau - .18);
        stroke(0xcde77d, 1.7, .38);
        cairo_restore(c);
    }
    for (int j = 0; j < 5; j++) {
        float x = W * (float[]){.13, .089, .89, .77, .35}[j],
              y = H * (float[]){.24, .37, .78, .89, .072}[j];
        cairo_save(c);
        cairo_translate(c, x, y);
        cairo_scale(c, j % 2 ? .62 : 1, j % 2 ? .52 : .8);
        halo(0, 0, 130, 0xff9780, .3);
        for (int k = 0; k < 24; k++) {
            cairo_rotate(c, 2.4);
            float r = 92 - 2.5 * k;
            mv(0, 0);
            cv(r * .29, -30, r * .68, -26, r, 0);
            cv(r * .71, 26, r * .25, 33, 0, 0);

            fill(k < 9 ? 0xe57391 : k < 17 ? 0xffb2b8 : 0xffe3ce, .98);
            mv(4, 0);
            ln(r - 3, 0);
            stroke(0xffebd4, 2, .65);
        }
        ball(0, 0, 14, 0xffb536, 1);
        ball(0, 0, 9, 0xffec85, 1);
        cairo_restore(c);
    }
    motes(1010, 0xbdf2d8);
}
static void fish(Point p, float a, float z, int id, float f) {
    cairo_save(c);
    cairo_translate(c, p.x, p.y);
    cairo_rotate(c, a);
    cairo_scale(c, z, z);
    int spots[] = {0xfb4214, 0xffae17, 0xe64824, 0xff511f, 0xffc63e};
    float wave = f * 44;
    // Submerged shadows, two lobes of the tail and ribbed pectoral fins.
    cairo_save(c);
    cairo_translate(c, -111, 24);
    cairo_scale(c, 2.72, .94);
    ball(0, 0, 47, 0x001a23, .52);
    cairo_restore(c);
    for (int side = -1; side <= 1; side += 2) {
        cairo_save(c);
        cairo_scale(c, 1, side);
        float w = side * wave;
        mv(-216, w);
        cv(-249, 42 + w, -328, 52 + w, -369, 61 + w * 1.6);
        cv(-329, 10 + w, -288, -7 + w, -233, w - 10);
        fill(0xffe9bd, .74);
        for (int k = 0; k < 7; k++) {
            mv(-235, w);
            cv(-275, k * 3 + w, -315, k * 7 + w, -356 + k * 8, 54 - k * 6 + w * 1.6);
            stroke(0xfffbdf, 1.6, .53);
        }
        mv(-64, 31);
        cv(-85, 115, -103, 128, -157, 76);
        cv(-117, 64, -131, 35, -114, 33);
        fill(0xffebcf, .76);
        for (int k = 0; k < 7; k++) {
            mv(-71, 39);
            ln(-149 + k * 8, 75 + 14 * sinf(k * .49));
            stroke(0xfff8df, 1.5, .65);
        }
        mv(-178, 17);
        ln(-228, 53 + w * .42);
        ln(-213, 8 + w * .64);
        fill(0xffdeb0, .7);
        cairo_restore(c);
    }
    mv(0, 0);
    cv(-6, -65, -98, -72, -160, -38);
    cv(-208, -14, -216, wave - 19, -257, wave - 10);
    ln(-257, wave + 10);
    cv(-215, wave + 19, -202, 24, -160, 38);
    cv(-104, 72, -7, 65, 0, 0);
    cairo_save(c);
    cairo_clip(c);
    ink(id == 1 ? 0xffb522 : id == 3 ? 0x263b44 : 0xffecd8, 1);
    cairo_paint(c);
    for (int i = 0; i < 11; i++) {
        float x = -33 - i * 19 + uniform(-13, 13), y = uniform(-34, 34) + wave * sq(x / 240);
        int co = i % 4 == 2 && id % 2 == 0 ? 0x202235 : spots[id];
        if (i == 0) {
            x = -33;
            y = 1;
            co = spots[id];
        }
        float r = uniform(14, 27);
        ball(x, y, r, co, 1);
        for (int j = 0; j < 5; j++)
            ball(x + uniform(-r, r), y + uniform(-r, r), r * uniform(.31, .71), co, .98);
    }
    for (int i = 0; i < 13; i++)
        for (int k = -3; k <= 3; k++) {
            float x = -66 - 13 * i + 6 * (k & 1);
            cairo_arc(c, x, k * 13 + wave * sq(x / 250), 10, 2.29, 3.98);
            stroke(0xffe9a0, 1.25, .46);
        }
    mv(-83, -5);
    cv(-123, -16, -156, 5, -212, wave * .62);
    cv(-154, -8, -117, 21, -83, -5);
    fill(0xfff3c4, .68);
    cairo_restore(c);
    for (int sign = -1; sign <= 1; sign += 2) {
        ball(-28, sign * 32, 7, 0xffedc2, 1);
        ball(-27, sign * 32, 5, 0x0b1420, 1);
        ball(-26, sign * 30, 1.8, 0xffffff, 1);
        mv(-6, sign * 13);
        ln(12, sign * 26);
        stroke(0xffdeb2, 1.6, .75);
    }
    cairo_restore(c);
}
static void koi(void) {
    Point center = wake(0);
    float scale = fminf(1, W / 1650);
    for (int i = 4; i >= 0; i--) {
        float a = .58f + i * tau / 5 + phase * .27f;
        Point lag = wake(4 + i * 3);
        float r = (136 + 80 * sinf(i * 2.8f + phase * .39f) + i * 23) * scale;
        Point p = polar(lag, a, r);
        p.x = MAX(64, MIN(W - 64, p.x));
        p.y = MAX(64, MIN(H - 64, p.y));
        float angle = heading(p, center) + .32f + .25f * sinf(phase + i);
        float f = (.38f + energy * .62f) * sinf(phase * 2 + i * 2.23f);
        int pose = (int)roundf((f + 1) * 4), idx = 22 + i * 9 + pose;
        if (!sprites[idx]) {
            cairo_t *saved = sprite_begin(idx, 408, 286, 382, 143);
            rngseed = 572 + i * 741;
            fish(P(0, 0), 0, 1, i, (pose - 4) * .25f);
            sprite_end(saved);
        }
        float size = scale * (1 - i * .114f);
        stamp(idx, p, angle, size, size, 382, 143);
    }
    for (int j = 0; j < 5; j++) {
        Point q = wake(j * 4);
        float r = 14 + 24 * j + energy * 32;
        cairo_save(c);
        cairo_translate(c, q.x, q.y);
        cairo_scale(c, 1, .61);
        cairo_arc(c, 0, 0, r, 0, tau);
        stroke(0xaffaff, 2.3, .49f - .082f * j);
        cairo_arc(c, 0, 0, r + 6, phase + j, phase + j + 1.9);
        stroke(0xeefff1, 1.4, .6f - .09f * j);
        cairo_restore(c);
    }
    halo(center.x, center.y, 31, 0xffd363, .78);
    ball(center.x, center.y, 5, 0xffedb6, 1);
}



static void oval(float x,float y,float a,float b,int col,float alpha){
    cairo_save(c);cairo_translate(c,x,y);cairo_scale(c,a,b);ball(0,0,1,col,alpha);cairo_restore(c);
}
static void ring(float x,float y,float r,int col,float w,float alpha){
    cairo_new_sub_path(c);cairo_arc(c,x,y,r,0,tau);stroke(col,w,alpha);
}

// ---- aurora: northern lights curtains over snowy peaks ----
static void aurora_plate(void){
    sky(0x02040f,0x0a1a3a,0x030a1c);
    motes(1200,0xbfd8ff);
    halo(W*.78f,180,300,0x9fc4ff,.5f);ball(W*.78f,180,90,0xe8f2ff,1);
    for(int j=0;j<4;j++){
        mv(0,H*.62f);float prev=0;
        for(int x=0;x<W+8;x+=4){float a=x*.007f+j*2.7f;prev=.9f*prev+uniform(-9,9);
            ln(x,H*.62f+j*70+70*sinf(a)+30*sinf(2.1f*a)+prev);}
        ln(W,H);fill((int[]){0x0a1a3a,0x07122a,0x040b1c,0x02060f}[j],1);
    }
}
static void aurora(void){
    Point p=wake(0);
    float steer=(p.x/W-.5f)*2;
    cairo_set_operator(c,CAIRO_OPERATOR_ADD);
    for(int band=0;band<5;band++){
        float bx=W*(.5f+steer*.3f)+(band-2)*W*.16f;
        float ph=phase*.5f+band*1.7f;
        float top=H*.02f,bot=H*.55f;
        int steps=60;
        cairo_pattern_t *g=cairo_pattern_create_linear(0,top,0,bot);
        int c1=band%2?0x2fd4a0:0x7a5cff;
        stop(g,0,c1,0);stop(g,.4f,c1,.5f);stop(g,1,c1,.9f);
        cairo_set_source(c,g);
        float x0=bx+sinf(top*.011f+ph)*W*.07f+sinf(top*.027f+ph*1.9f)*W*.035f;
        mv(x0-W*.05f,top);
        for(int i=1;i<=steps;i++){
            float tt=(float)i/steps;
            float y=top+tt*(bot-top);
            float x=bx+sinf(y*.011f+ph)*W*.07f+sinf(y*.027f+ph*1.9f)*W*.035f;
            float w=W*.05f*(1-tt*.5f);
            ln(x-w,y);
        }
        for(int i=steps;i>=0;i--){
            float tt=(float)i/steps;
            float y=top+tt*(bot-top);
            float x=bx+sinf(y*.011f+ph)*W*.07f+sinf(y*.027f+ph*1.9f)*W*.035f;
            float w=W*.05f*(1-tt*.5f);
            ln(x+w,y);
        }
        cairo_fill(c);
        cairo_pattern_destroy(g);
    }
    cairo_set_operator(c,CAIRO_OPERATOR_OVER);
}

// ---- galaxy: a spiral galaxy that tilts toward the cursor ----
static void galaxy_plate(void){
    sky(0x01030d,0x050a1e,0x02040f);
    motes(3000,0x9fb8ff);
    motes(800,0xffd9a0);
    if(!sprites[0]){
        cairo_t *saved=sprite_begin(0,900,900,450,450);
        for(int arm=0;arm<3;arm++){
            float a0=arm*tau/3;
            for(int i=0;i<1300;i++){
                float t=i/1300.f;
                float r=t*t*430;
                float a=a0+t*4.2f;
                float x=cosf(a)*r,y=sinf(a)*r;
                float w=uniform(1,4)*(1-t*.6f);
                int col=(i%7==0)?0xffd9a0:0x6f8fff;
                ball(x+uniform(-12,12),y+uniform(-12,12),w,col,uniform(.1f,.7f)*(1-t*.5f));
            }
        }
        // dust lanes: darker filaments between the arms
        for(int arm=0;arm<3;arm++){
            float a0=arm*tau/3+tau/6;
            for(int i=0;i<400;i++){
                float t=i/400.f;
                float r=t*t*400;
                float a=a0+t*4.2f;
                float x=cosf(a)*r,y=sinf(a)*r;
                ball(x+uniform(-14,14),y+uniform(-14,14),uniform(2,6),0x0a0f2a,uniform(.1f,.5f));
            }
        }
        halo(0,0,150,0xffe0a0,1);halo(0,0,70,0xfff0d0,1);ball(0,0,34,0xffffff,1);
        sprite_end(saved);
    }
}
static void galaxy(void){
    Point p=wake(0);
    float cx=W/2+(p.x-W/2)*.3f,cy=H/2+(p.y-H/2)*.3f;
    float tilt=(p.x/W-.5f)*.6f+phase*.03f;
    stamp(0,P(cx,cy),tilt,1,1,450,450);
    for(int i=0;i<30;i++){
        float a=rand1(i)*tau;float r=rand1(i+50)*200;
        ball(cx+cosf(a)*r,cy+sinf(a)*r,uniform(1,2),0xffffff,uniform(.3f,.9f));
    }
}

// ---- phoenix: a fire bird with flame wings and an ember trail ----
static void phoenix_plate(void){
    sky(0x0a0208,0x2a0a12,0x050208);
    motes(600,0xff8a5a);
    halo(W*.7f,200,400,0xff5a2a,.4f);
}
static void flame_wing(float flap){
    for(int layer=0;layer<6;layer++){
        float s=1-layer*.18f,a=flap*(1+layer*.2f);
        cairo_save(c);cairo_scale(c,1,s);
        cairo_pattern_t *g=cairo_pattern_create_linear(0,0,150,-60);
        stop(g,0,0xff5a2a,.9f);stop(g,.5f,0xffa050,.7f);stop(g,1,0xffd060,.2f);
        cairo_set_source(c,g);
        mv(0,0);cv(30,-40-a*20,90,-70-a*30,150,-50-a*40);cv(120,-10,60,10,0,0);cairo_fill(c);
        cairo_pattern_destroy(g);
        cairo_restore(c);
    }
}
static void phoenix(void){
    Point p=wake(0);
    float flap=sinf(phase*2)*.5f;
    cairo_save(c);cairo_translate(c,p.x,p.y);
    for(int i=0;i<7;i++){
        float a=sinf(phase+i)*.3f;
        mv(0,0);cv(-40,40+a*20,-90,90+a*30,-150,150+a*45);stroke(i%2?0xff8a3a:0xffc060,3,.7f);
    }
    for(int j=-1;j<=1;j+=2){
        cairo_save(c);cairo_scale(c,j,1);flame_wing(flap);cairo_restore(c);
    }
    oval(0,0,30,60,0xffb050,1);
    oval(0,-20,20,30,0xffd080,1);
    ball(0,-70,14,0xffd080,1);
    ball(4,-72,3,0x2a0a12,1);
    cairo_restore(c);
    for(int i=0;i<20;i++){
        Point q=wake(i);
        ball(q.x,q.y,uniform(1,3),0xffa050,uniform(.2f,.8f));
    }
}

// ---- mandala: an iridescent kaleidoscope that rotates with the cursor ----
static void mandala_plate(void){
    sky(0x05030a,0x0a0614,0x030208);
    motes(400,0x8a7bd0);
}
static void mandala(void){
    Point p=wake(0);
    float cx=W/2,cy=H/2;
    float rot=(p.x/W-.5f)*tau+phase*.1f;
    float scale=.85f+.35f*(1-p.y/H);
    cairo_save(c);cairo_translate(c,cx,cy);cairo_rotate(c,rot);cairo_scale(c,scale,scale);
    int N=14;
    int cols[6]={0xff5a8a,0xffa050,0xffd060,0x5ad0a0,0x5aa0ff,0xa05aff};
    for(int i=0;i<N;i++){
        cairo_save(c);cairo_rotate(c,i*tau/N);
        cairo_pattern_t *g=cairo_pattern_create_linear(0,0,0,-260);
        stop(g,0,cols[i%6],.9f);stop(g,1,cols[(i+1)%6],.1f);
        cairo_set_source(c,g);
        mv(0,0);cv(30,-60,90,-140,130,-180);cv(90,-60,30,-20,0,0);cairo_fill(c);
        cairo_pattern_destroy(g);
        cairo_restore(c);
    }
    for(int r=20;r<=120;r+=20)ring(0,0,r,0xd0c0ff,1.5f,.5f);
    ball(0,0,16,0xffd060,1);
    cairo_restore(c);
}

// ---- ember: a glowing ember trail that follows the cursor ----
static void ember_plate(void){
    sky(0x020208,0x08060f,0x020208);
    motes(300,0x5a4a6a);
}
static void ember(void){
    Point p=wake(0);
    // fixed comet tail, always visible, sweeping up-left
    for(int i=0;i<40;i++){
        float tt=i/40.f;
        float x=p.x-tt*W*.3f;
        float y=p.y-tt*H*.15f;
        float w=uniform(2,8)*(1-tt);
        int col=i%2?0xff8a3a:0xffc060;
        ball(x+uniform(-10,10),y+uniform(-10,10),w,col,(1-tt)*.6f);
        if(i%3==0)halo(x,y,30*(1-tt),col,.3f*(1-tt));
    }
    halo(p.x,p.y,100,0xffa050,.9f);
    halo(p.x,p.y,50,0xffe0a0,1);
    ball(p.x,p.y,12,0xfff0c0,1);
    for(int i=0;i<40;i++){
        float a=rand1(i)*tau;
        float r=rand1(i+40)*120;
        ball(p.x+cosf(a)*r,p.y+sinf(a)*r,uniform(1,3),0xffc060,uniform(.2f,.7f));
    }
}

static void animate(struct slot *s) {
    if (!plate || s->w != cairo_image_surface_get_width(plate) ||
        s->h != cairo_image_surface_get_height(plate)) {
        if (plate)
            cairo_surface_destroy(plate);
        if (disk)
            cairo_surface_destroy(disk);
        disk = NULL;
        S = s->h / 1036.f;
        H = 1036;
        W = s->w / S;
        plate = cairo_image_surface_create(CAIRO_FORMAT_RGB24, s->w, s->h);
        world(cairo_create(plate));
        rngseed = 4727;
        switch (mode) {
        case DRAGON:
            night();
            break;
        case BLACKHOLE:
            cosmos();
            break;
        case STORM:
            thundercloud();
            break;
        case KOI:
            pond();
            break;
        case PHOENIX:
            phoenix_plate();
            break;
        case AURORA:
            aurora_plate();
            break;
        case GALAXY:
            galaxy_plate();
            break;
        case MANDALA:
            mandala_plate();
            break;
        case EMBER:
            ember_plate();
            break;
        default:
            break;
        }
        cairo_destroy(c);
        cairo_surface_flush(plate);
    }
    if (!started)
        track(.58f, .47f);
    memcpy(s->ptr, cairo_image_surface_get_data(plate), (size_t)s->w * s->h * 4);
    cairo_surface_t *out = cairo_image_surface_create_for_data(
        (unsigned char *)s->ptr, CAIRO_FORMAT_RGB24, s->w, s->h, s->w * 4);
    world(cairo_create(out));
    rngseed = 555;
    switch (mode) {
    case DRAGON:
        dragon();
        break;
    case BLACKHOLE:
        singularity();
        break;
    case STORM:
        dst = s;
        storm();
        break;
    case KOI:
        koi();
        break;
    case PHOENIX:
        phoenix();
        break;
    case AURORA:
        aurora();
        break;
    case GALAXY:
        galaxy();
        break;
    case MANDALA:
        mandala();
        break;
    case EMBER:
        ember();
        break;
    default:
        break;
    }
    cairo_destroy(c);
    cairo_surface_flush(out);
    cairo_surface_destroy(out);
    s->valid = true;
}