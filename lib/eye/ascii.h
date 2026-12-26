// Character-cell scenes. Every frame fills a grid of glyph + colour; only the
// cells that differ are drawn again. Motion comes from the pointer and coasts
// to a full stop, so an untouched canvas costs nothing.
#define NG 95
static unsigned char font[NG][CH][CW];
static int GW, GH, PW, PH, dmg[4];
static uint32_t *cells;
static float *grain, *field[8];
static float coast, flow, mx, my, lx, ly;
static bool alive;
static int pace = 22000; // microseconds between samples while a scene moves
static bool endless;     // the scene runs on its own clock and never settles
static Point last;
typedef struct {
    float x, y, z;
} V3;

static void init_cells(int w, int h) {
    PW = w, PH = h, GW = (w + CW - 1) / CW, GH = (h + CH - 1) / CH;
    size_t n = (size_t)GW * GH;
    free(cells);
    free(grain);
    cells = calloc(n, 4);
    grain = malloc(n * 4);
    for (int k = 0; k < 8; k++) {
        free(field[k]);
        field[k] = calloc(n, 4);
        if (!field[k])
            exit(1);
    }
    if (!cells || !grain)
        exit(1);
    for (size_t i = 0; i < n; i++)
        grain[i] = rand1(i * 2654435761u + 77);
    cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, CW, CH);
    cairo_t *cr = cairo_create(s);
    cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, 11);
    for (int k = 0; k < NG; k++) {
        cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
        cairo_paint(cr);
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
        cairo_set_source_rgb(cr, 1, 1, 1);
        cairo_move_to(cr, 0, 10);
        cairo_show_text(cr, (char[]){k + 32, 0});
        cairo_surface_flush(s);
        for (int j = 0; j < CH; j++)
            memcpy(font[k][j],
                   cairo_image_surface_get_data(s) + j * cairo_image_surface_get_stride(s), CW);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(s);
}
static inline void cell(int i, int j, char ch, float r, float g, float b) {
    uint32_t key = (uint32_t)ch << 24 | ((uint32_t)(sat(r) * 255) & 0xfc) << 16 |
                   ((uint32_t)(sat(g) * 255) & 0xfc) << 8 | ((uint32_t)(sat(b) * 255) & 0xfc);
    uint32_t *a = cells + j * GW + i;
    if (*a == key)
        return;
    *a = key;
    dmg[0] = MIN(dmg[0], i), dmg[1] = MIN(dmg[1], j);
    dmg[2] = MAX(dmg[2], i), dmg[3] = MAX(dmg[3], j);
}
static inline char shade(float d, float rough) {
    return glyphs[(int)(sat(d) * 14.9f + rough * .95f)];
}
// Glyph that runs along a line perpendicular to a gradient given in pixels.
static inline char along(float gx0, float gy0) {
    float a = atan2f(gx0, -gy0);
    int k = (int)floorf(a / .785398f + .5f) & 3;
    return "-\\|/"[k];
}
static void blit(struct slot *s) {
    if (!s->cells)
        s->cells = calloc((size_t)GW * GH, 4);
    if (!s->cells)
        exit(1);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            uint32_t k = cells[j * GW + i];
            if (k == s->cells[j * GW + i])
                continue;
            s->cells[j * GW + i] = k;
            unsigned r = k >> 16 & 255, g = k >> 8 & 255, b = k & 255;
            int rows = MIN(CH, s->h - j * CH), cols = MIN(CW, s->w - i * CW);
            const unsigned char(*bits)[CW] = font[(k >> 24) - 32];
            for (int y = 0; y < rows; y++) {
                uint32_t *out = s->ptr + (j * CH + y) * s->w + i * CW;
                for (int x = 0; x < cols; x++) {
                    unsigned m = 44 + (bits[y][x] * 211 >> 8);
                    out[x] = 0xff020204u + ((r * m >> 8) << 16) + ((g * m >> 8) << 8) + (b * m >> 8);
                }
            }
        }
}

static float lattice(int x, int y) { return rand1((uint32_t)x * 73856093u ^ (uint32_t)y * 19349663u); }
static float noise(float x, float y) {
    int i = floorf(x), j = floorf(y);
    float u = x - i, v = y - j;
    u = u * u * (3 - 2 * u), v = v * v * (3 - 2 * v);
    float a = lattice(i, j), b = lattice(i + 1, j), d = lattice(i, j + 1), e = lattice(i + 1, j + 1);
    return a + (b - a) * u + (d - a) * v + (a - b - d + e) * u * v;
}
static float fbm(float x, float y) {
    float a = .5f, t = 0;
    for (int i = 0; i < 5; i++) {
        t += a * noise(x, y);
        x = x * 2.03f + 17.1f, y = y * 2.01f + 9.7f, a *= .5f;
    }
    return t / .96875f;
}
static float sample(const float *f, float x, float y) {
    x = fminf(fmaxf(x, 0), GW - 1.001f), y = fminf(fmaxf(y, 0), GH - 1.001f);
    int i = x, j = y;
    float u = x - i, v = y - j;
    f += j * GW + i;
    return (f[0] * (1 - u) + f[1] * u) * (1 - v) + (f[GW] * (1 - u) + f[GW + 1] * u) * v;
}
static float step3(float a, float b, float x) {
    x = sat((x - a) / (b - a));
    return x * x * (3 - 2 * x);
}

// ---- skull: ray-marched bone that turns to the pointer; the jaw drops with speed.
static float smin(float a, float b, float k) {
    float h = fmaxf(k - fabsf(a - b), 0) / k;
    return fminf(a, b) - h * h * k * .25f;
}
static float smax(float a, float b, float k) { return -smin(-a, -b, k); }
static inline float ell(float x, float y, float z, float a, float b, float d) {
    x /= a, y /= b, z /= d;
    float k = sqrtf(x * x + y * y + z * z), q = sqrtf(sq(x / a) + sq(y / b) + sq(z / d));
    return k * (k - 1) / fmaxf(q, 1e-4f);
}
// Both halves are baked into distance grids once, so a frame only does lookups.
#define BX 50
#define BY 124
#define BZ 108
#define BS .02f
static float jaw_c, jaw_s, *baked[2];
static float arch(float x, float y, float z, float at, float tall, float grow) {
    float wall = ell(x, 0, z - .44f, .262f + grow, 1, .330f + grow);
    return smax(wall, fabsf(y - at) - tall, .05f);
}
static float upper(float x, float y, float z) {
    float d = ell(x, y - .36f, z + .12f, .76f, .70f, .90f);
    d = smin(d, ell(x, y + .06f, z - .28f, .53f, .52f, .48f), .16f);
    d = smin(d, ell(x - .43f, y + .20f, z - .45f, .15f, .10f, .17f), .13f);
    d = smin(d, ell(x - .25f, y - .175f, z - .69f, .25f, .065f, .13f), .10f);
    d = smin(d, ell(x, y + .44f, z - .42f, .29f, .22f, .335f), .10f);
    d = smax(d, -ell(x - .86f, y + .03f, z - .32f, .27f, .36f, .34f), .13f);
    d = smax(d, -ell(x - .265f, y + .015f, z - .84f, .185f, .165f, .34f), .05f);
    d = smax(d, -ell(x - .052f, y + .275f + x * .5f, z - .86f, .068f, .135f, .24f), .03f);
    return smin(d, arch(x, y, z, -.675f, .095f, 0), .025f);
}
static float lower(float x, float y, float z) {
    float d = ell(x, y + .985f, z - .37f, .33f, .150f, .365f);
    d = smin(d, ell(x, y + 1.06f, z - .62f, .15f, .10f, .15f), .10f);
    d = smax(d, -ell(x, y + .95f, z - .12f, .23f, .30f, .36f), .05f);
    d = smin(d, arch(x, y, z, -.855f, .080f, -.006f), .025f);
    float ax = x - .50f, ay = y + .32f, az = z - .06f;
    float t = sat((ax * -.18f + ay * -.60f + az * .16f) / .418f);
    ax += .18f * t, ay += .60f * t, az -= .16f * t;
    return smin(d, sqrtf(ax * ax + ay * ay + az * az) - .075f, .13f);
}
static void bake(void) {
    for (int m = 0; m < 2; m++) {
        float *o = baked[m] = malloc(sizeof(float) * BX * BY * BZ);
        if (!o)
            exit(1);
        for (int k = 0; k < BZ; k++)
            for (int j = 0; j < BY; j++)
                for (int i = 0; i < BX; i++)
                    *o++ = (m ? lower : upper)(i * BS, j * BS - 1.28f, k * BS - 1.12f);
    }
}
static inline float look(const float *g, float x, float y, float z) {
    x = fminf(x / BS, BX - 1.01f), y = fminf(fmaxf((y + 1.28f) / BS, 0), BY - 1.01f);
    z = fminf(fmaxf((z + 1.12f) / BS, 0), BZ - 1.01f);
    int i = x, j = y, k = z;
    x -= i, y -= j, z -= k;
    g += (k * BY + j) * BX + i;
    const float *f = g + BX * BY;
    float a = (g[0] + (g[1] - g[0]) * x) * (1 - y) + (g[BX] + (g[BX + 1] - g[BX]) * x) * y;
    float b = (f[0] + (f[1] - f[0]) * x) * (1 - y) + (f[BX] + (f[BX + 1] - f[BX]) * x) * y;
    return a + (b - a) * z;
}
static inline V3 hinge(V3 p) { // the jaw swings below the ear
    float y = p.y + .30f, z = p.z - .02f;
    return (V3){fabsf(p.x), y * jaw_c + z * jaw_s - .30f, -y * jaw_s + z * jaw_c + .02f};
}
static float bone(V3 p) {
    float d = look(baked[0], fabsf(p.x), p.y, p.z);
    if (d < p.y + .16f)
        return d; // the jaw cannot be closer
    V3 q = hinge(p);
    return fminf(d, look(baked[1], q.x, q.y, q.z));
}
// Darkness between teeth; painted, because the gaps are thinner than a cell.
static float gaps(V3 p) {
    V3 q = hinge(p);
    bool up = p.y > -.785f && p.y < -.585f, low = q.y > -.945f && q.y < -.765f && !up;
    if (p.z < .3f || (!up && !low))
        return 0;
    float a = fabsf(atan2f(p.x, p.z - .24f)) * (up ? 4.1f : 4.6f), f = fabsf(a - roundf(a));
    float root = up ? (p.y + .785f) / .2f : (-.765f - q.y) / .18f; // gums reach up between teeth
    return expf(-sq(f / (.13f + .10f * root)));
}
static V3 turn(V3 p, float cy, float sy, float cx, float sx) {
    float y = p.y * cx + p.z * sx, z = -p.y * sx + p.z * cx;
    return (V3){p.x * cy - z * sy, y, p.x * sy + z * cy};
}
static void skull(bool first) {
    if (!baked[0])
        bake();
    if (first)
        for (int j = 0; j < GH; j++)
            for (int i = 0; i < GW; i++) {
                float x = i * CW / 330.f, y = j * CH / 210.f;
                float q = fbm(x + 3, y), w = fbm(x + 3.2f * q, y + 2.3f * q + 5);
                field[0][j * GW + i] = sq(step3(.28f, .80f, w));
            }
    Point g = wake(4);
    float u = g.x / W - .5f, v = g.y / H - .5f, open = .015f + .30f * sat(coast * 1.25f) * (.72f + .28f * sinf(flow * 9));
    float yaw = 1.28f * u, pitch = .80f * v;
    float cy = cosf(yaw), sy = sinf(yaw), cx = cosf(pitch), sx = sinf(pitch);
    jaw_c = cosf(open), jaw_s = sinf(open);
    float unit = fminf(PH * .352f, PW * .24f), ox = PW * (.5f + .045f * u), oy = PH * (.468f + .03f * v);
    V3 light = {(mx - ox) / unit * .75f, (oy - my) / unit * .75f, 1.15f};
    float n = 1 / sqrtf(sq(light.x) + sq(light.y) + sq(light.z));
    light = (V3){light.x * n, light.y * n, light.z * n};
    light = turn(light, cy, sy, cx, sx);
    const float cam = 5.2f;
    V3 ro = turn((V3){0, 0, cam}, cy, sy, cx, sx);
    // sockets projected back to the screen, for the embers
    float ex[2], ey[2];
    for (int k = 0; k < 2; k++) {
        float X = k ? .262f : -.262f, Y = -.012f, Z = .60f;
        float x = X * cy + Z * sy, z = -X * sy + Z * cy;
        float y = Y * cx - z * sx, zz = Y * sx + z * cx, f = cam / (cam - zz);
        ex[k] = ox + x * f * unit + 17 * u, ey[k] = oy - y * f * unit + 11 * v;
    }
    // A coarse cone per 4x2 block finds empty space once for its eight cells.
    float *depth = field[1];
    for (int j = 0; j < GH; j += 2)
        for (int i = 0; i < GW; i += 4) {
            float x = ((i + 2) * CW - ox) / unit, y = (oy - (j + 1) * CH) / unit, t = 1e3f;
            if (x * x + y * y < 1.9f) {
                float l = 1 / sqrtf(x * x + y * y + cam * cam), wide = 21.f / unit;
                V3 rd = turn((V3){x * l, y * l, -cam * l}, cy, sy, cx, sx);
                t = cam - 1.4f;
                for (int k = 0; k < 40 && t < cam + 1.2f; k++) {
                    float h = bone((V3){ro.x + rd.x * t, ro.y + rd.y * t, ro.z + rd.z * t});
                    if (h < wide)
                        break;
                    t += (h - wide * .8f) * .95f;
                }
                if (t >= cam + 1.2f)
                    t = 1e3f;
            }
            depth[(j / 2) * GW + i / 4] = t;
        }
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float px = (i + .5f) * CW, py = (j + .5f) * CH, x = (px - ox) / unit, y = (oy - py) / unit;
            float t0 = depth[(j / 2) * GW + i / 4];
            float rough = grain[j * GW + i], near = expf(-(sq(px - mx) + sq(py - my)) / sq(PH * .27f));
            float smoke = field[0][j * GW + i] * (.42f + 1.1f * near);
            float R = smoke * .28f, G = smoke * .62f, B = smoke * .92f, d = smoke * .8f;
            if (t0 < 1e2f) {
                float l = 1 / sqrtf(x * x + y * y + cam * cam);
                V3 rd = turn((V3){x * l, y * l, -cam * l}, cy, sy, cx, sx);
                float t = t0, h = 1;
                V3 p = ro;
                for (int k = 0; k < 24 && t < cam + 1.2f; k++) {
                    p = (V3){ro.x + rd.x * t, ro.y + rd.y * t, ro.z + rd.z * t};
                    h = bone(p);
                    if (h < .006f)
                        break;
                    t += h * .93f;
                }
                if (h < .02f) {
                    const float e = .016f;
                    float a = bone((V3){p.x + e, p.y - e, p.z - e}), b = bone((V3){p.x - e, p.y - e, p.z + e});
                    float c0 = bone((V3){p.x - e, p.y + e, p.z - e}), f = bone((V3){p.x + e, p.y + e, p.z + e});
                    V3 q = {a - b - c0 + f, -a - b + c0 + f, -a + b - c0 + f};
                    float m = 1 / fmaxf(sqrtf(q.x * q.x + q.y * q.y + q.z * q.z), 1e-6f);
                    q = (V3){q.x * m, q.y * m, q.z * m};
                    float occ = sat(bone((V3){p.x + q.x * .17f, p.y + q.y * .17f, p.z + q.z * .17f}) / .17f);
                    float lit = fmaxf(0, q.x * light.x + q.y * light.y + q.z * light.z);
                    float rim = 1 + q.x * rd.x + q.y * rd.y + q.z * rd.z;
                    rim = rim * rim * rim;
                    float crack = 1 - .34f * expf(-fabsf(noise(p.x * 5 + 9, p.y * 5 + p.z * 4) - .5f) * 36);
                    float body = (.085f + 1.12f * lit) * (.12f + .88f * occ * occ) * crack * (1 - .86f * gaps(p));
                    R = body * 1.02f + rim * .10f;
                    G = body * .92f + rim * .42f;
                    B = body * .74f + rim * .66f;
                    d = body * .93f + rim * .42f + .07f;
                }
            }
            for (int k = 0; k < 2; k++) {
                float r2 = sq(px - ex[k]) + sq(py - ey[k]);
                float a = expf(-r2 / sq(unit * .050f)) * 1.5f, b = expf(-r2 / sq(unit * .15f)) * (.62f + .6f * coast);
                R += a + b, G += a * .80f + b * .27f, B += a * .42f + b * .03f, d += a + b * .8f;
            }
            cell(i, j, shade(d, rough), R, G, B);
        }
}

// ---- ink: marbled paper stirred by a real incompressible flow, then healing.
static void ink_paper(void) {
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = i * CW / 520.f, y = j * CH / 520.f;
            float a = .72f * noise(x * 1.5f + 2, y * 1.5f + 7) + .28f * noise(x * 3.4f + 5, y * 3.4f);
            float b = .72f * noise(x * 1.5f + 31, y * 1.5f + 3) + .28f * noise(x * 3.4f, y * 3.4f + 41);
            float r = hypotf(x - 1.25f + a * .8f, y - 1.05f + b * .8f);
            float r2 = hypotf(x - 2.75f + b * .7f, y - .75f + a * .7f);
            field[0][j * GW + i] = 5.4f * smin(r, r2 + .18f, .7f) + 2.2f * (.7f * noise(1.4f * x + 1.7f * a, 1.4f * y + 1.7f * b) + .3f * noise(3.1f * x + a, 3.1f * y + b));
        }
}
static void advect(int out, int in, float keep) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++)
            field[out][k] = keep * sample(field[in], i - field[1][k], j - field[2][k]);
}
static void swap(int a, int b) {
    float *t = field[a];
    field[a] = field[b], field[b] = t;
}
static void ink_step(Point a, Point b) {
    // 0 paper, 1-2 velocity (cells/step), 3-4 offset, 5 heat, 6 pressure, 7 spare
    const float asp = 49.f / 144;
    float x0 = a.x / CW, y0 = a.y / CH, x1 = b.x / CW, y1 = b.y / CH, ux = x1 - x0, uy = y1 - y0;
    float len = hypotf(ux * CW, uy * CH);
    if (len > .8f) {
        float cap = fminf(1, 95 / len), R2 = 58 * 58;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float t = sat(((i - x0) * ux * 49 + (j - y0) * uy * 144) / (len * len));
                float w = (sq(i - x0 - t * ux) * 49 + sq(j - y0 - t * uy) * 144) / R2;
                if (w > 6)
                    continue;
                w = expf(-w);
                field[1][k] += (ux * cap * .82f - field[1][k]) * w * .8f;
                field[2][k] += (uy * cap * .82f - field[2][k]) * w * .8f;
                field[5][k] = fminf(1.3f, field[5][k] + w * w * sat(len / 40) * .55f);
            }
    }
    float *p = field[6];
    for (int turns = 0; turns < 18; turns++)
        for (int j = 1; j < GH - 1; j++)
            for (int i = 1, k = j * GW + 1; i < GW - 1; i++, k++) {
                float div = .5f * (field[1][k + 1] - field[1][k - 1] + field[2][k + GW] - field[2][k - GW]);
                float q = (p[k - 1] + p[k + 1] + asp * (p[k - GW] + p[k + GW]) - div) / (2 + 2 * asp);
                p[k] += 1.72f * (q - p[k]);
            }
    for (int j = 1; j < GH - 1; j++)
        for (int i = 1, k = j * GW + 1; i < GW - 1; i++, k++) {
            field[1][k] -= .5f * (p[k + 1] - p[k - 1]);
            field[2][k] -= .5f * asp * (p[k + GW] - p[k - GW]);
        }
    advect(7, 3, .984f);
    swap(7, 3);
    advect(7, 4, .984f);
    swap(7, 4);
    advect(7, 5, .955f);
    swap(7, 5);
    for (int k = 0; k < GW * GH; k++)
        field[3][k] -= field[1][k], field[4][k] -= field[2][k];
    advect(7, 1, .968f);
    advect(6, 2, .968f); // pressure is only a warm start; reuse it as scratch
    swap(7, 1);
    swap(6, 2);
    memset(field[6], 0, (size_t)GW * GH * 4);
}
static void inkwell(bool first) {
    if (first) {
        ink_paper();
        for (int i = 0; i < 26; i++) {
            float t = i / 25.f, s = t + 1 / 25.f;
            ink_step(P(PW * (.20f + .56f * t), PH * (.55f + .27f * sinf(t * 7))),
                     P(PW * (.20f + .56f * s), PH * (.55f + .27f * sinf(s * 7))));
        }
    } else
        ink_step(P(lx, ly), P(mx, my));
    float peak = 0;
    float *f = field[7];
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            f[k] = sample(field[0], i + field[3][k], j + field[4][k]);
            peak = fmaxf(peak, fabsf(field[3][k]) + fabsf(field[4][k]) + 4 * field[5][k]);
        }
    alive |= peak > .22f;
    static const float pal[5][3] = {{.10f, .20f, .62f}, {.93f, .22f, .20f}, {.08f, .46f, .66f}, {.96f, .84f, .66f}, {.30f, .12f, .52f}};
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float v = f[k], gx0 = (f[k + (i < GW - 1)] - f[k - (i > 0)]) / 14, gy0 = (f[k + (j < GH - 1) * GW] - f[k - (j > 0) * GW]) / 24;
            float grad = hypotf(gx0, gy0) + 1e-5f, band = floorf(v), z = v - band;
            const float *c0 = pal[((int)band % 5 + 5) % 5];
            float edge = fminf(z, 1 - z) / grad; // pixels to the nearest contour
            float line = sat(1.35f - edge / 6.5f), inner = .26f + .58f * z * z + .15f * sinf(z * 25) * z;
            float heat = field[5][k], l = fmaxf(inner, 0) * .86f + heat * .35f;
            char ch = line > .42f ? along(gx0, gy0) : shade(l * .95f, grain[k]);
            float wl = line * .74f, tone = l * 1.45f + .14f;
            cell(i, j, ch, c0[0] * tone + wl * .95f + heat * .55f, c0[1] * tone + wl * .80f + heat * .30f,
                 c0[2] * tone + wl * .62f + heat * .06f);
        }
}

// ---- matrix: falling code that streams around a glass sphere on the pointer.
static struct {
    float y, speed, len;
} drops[4096][3];
static void matrix(bool first) {
    int cols = MIN(GW, 4096);
    if (first)
        for (int i = 0; i < cols; i++)
            for (int k = 0; k < 3; k++) {
                uint32_t q = i * 31 + k * 977;
                drops[i][k].len = 7 + 34 * sq(rand1(q + 5));
                drops[i][k].speed = .35f + 1.1f * rand1(q + 9);
                drops[i][k].y = rand1(q + 1) * (GH + 50);
            }
    float *b = field[0], *head = field[1];
    memset(b, 0, (size_t)GW * GH * 4);
    memset(head, 0, (size_t)GW * GH * 4);
    for (int i = 0; i < cols; i++)
        for (int k = 0; k < 3; k++) {
            typeof(&drops[0][0]) d = &drops[i][k];
            d->y += d->speed * coast * 1.15f;
            if (d->y - d->len * 2.4f > GH)
                d->y = -rand1((uint32_t)(flow * 911) + i * 7 + k) * 30;
            float power = k == 2 ? .42f : 1;
            for (int j = MAX(0, (int)(d->y - d->len * 2.4f)); j <= (int)d->y && j < GH; j++) {
                float a = expf(-(d->y - j) / d->len) * power;
                b[j * GW + i] = fmaxf(b[j * GW + i], a);
                if (j == (int)d->y && k != 2)
                    head[j * GW + i] = 1;
            }
        }
    float R0 = PH * .165f, gxp = wake(1).x * S, gyp = wake(1).y * S;
    int beat = (int)(flow * 7);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float dx = (i + .5f) * CW - gxp, dy = (j + .5f) * CH - gyp, r = hypotf(dx, dy);
            float l, h, glass = 0, spec = 0;
            int si = i, sj = j;
            if (r > R0) {
                // Streamlines of ideal flow past a cylinder pick the source column.
                si = (int)((gxp + dx * (1 - sq(R0 / r))) / CW);
                float squeeze = sq(R0 / r);
                l = 1 + .9f * expf(-(r - R0) / (R0 * .26f)) + .2f * squeeze;
            } else {
                float q = r / R0, z = sqrtf(1 - q * q);
                // The lens turns the code upside down and magnifies its middle.
                si = (int)((gxp - dx * (.45f + 1.5f * (1 - z))) / CW);
                sj = (int)((gyp - dy * (.45f + 1.5f * (1 - z))) / CH);
                glass = q * q * q * q * q * q;
                l = .52f;
                float lgt = (-dx * .5f - dy * .72f) / R0 + z * .48f;
                spec = sat((lgt - .93f) * 14) + .13f * sat(lgt);
            }
            si = MAX(0, MIN(GW - 1, si)), sj = MAX(0, MIN(GH - 1, sj));
            h = head[sj * GW + si];
            l *= b[sj * GW + si];
            uint32_t id = sj * 7919u + si * 104729u;
            id += (rand1(id) > .72f ? (uint32_t)(beat + rand1(id + 3) * 9) / 3 : 0) * 13u;
            char ch = 33 + (int)(rand1(id + 11) * 93.9f);
            if (l < .035f && glass < .25f && spec < .1f)
                ch = grain[k] > .55f ? '.' : ' ', l = .035f;
            float e = h * .85f;
            cell(i, j, ch, l * l * .46f + e + glass * .32f + spec, l * 1.12f + .05f + e + glass * .95f + spec,
                 l * l * .40f + .02f + e * .85f + glass * .70f + spec);
        }
}

// ---- torii: the pointer carries the moon; low moons burn red over the water.
static float gate(float u, float v) {
    // distance-like mask of a vermilion shrine gate standing in the sea
    float a = fabsf(u), lift = .034f * sq(a / .30f), m = 0;
    float post = a - (.172f + .040f * (v - .30f));
    if (fabsf(post) < .0165f + .004f * (v > .665f) && v > .245f && v < .705f)
        m = 1 - .55f * sq(post / .0165f);
    if (a < .305f + (.215f - v) * .35f && v > .178f - lift && v < .206f - lift)
        m = 1.1f; // roof beam
    if (a < .272f && v > .211f - lift * .8f && v < .238f - lift * .7f)
        m = .72f;
    if (a < .222f && v > .312f && v < .340f)
        m = .82f;
    if (a < .020f && v > .236f && v < .314f)
        m = .62f;
    return m;
}
static void torii(bool first) {
    if (first)
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float u = (i + .5f) * CW / PH, v = (j + .5f) * CH / PH;
                field[0][k] = step3(.44f, .86f, fbm(u * 2.0f + 4, v * 9.5f));
                field[1][k] = fbm(u * 7, v * 7 + 40);
            }
    const float sea = .615f;
    float mid = PW * .5f / PH, gu = wake(2).x * S / PH - mid, gv = .135f + .505f * sat(wake(2).y / H);
    float warm = step3(.20f, .60f, gv), r0 = .092f + .030f * warm, t = flow * 1.9f;
    float Mr = .80f + .20f * warm, Mg = .90f - .42f * warm, Mb = 1 - .80f * warm;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float u = (i + .5f) * CW / PH - mid, v = (j + .5f) * CH / PH, rough = grain[k];
            float R, G, B, d;
            char ch = 0;
            if (v < sea) {
                float r = hypotf(u - gu, v - gv), glow = .55f * expf(-r * 5.2f) + .16f * expf(-r * 1.7f);
                float low = sq(v / sea), cloud = field[0][k] * (.10f + 1.25f * glow);
                glow *= 1.25f;
                d = .06f + .24f * low + glow * .66f + cloud * .55f;
                R = .03f + (.10f + .56f * warm) * low * .85f + Mr * (glow + cloud) * .82f;
                G = .04f + (.20f + .02f * warm) * low * .85f + Mg * (glow + cloud) * .72f;
                B = .11f + (.46f - .22f * warm) * low * .85f + Mb * (glow + cloud) * .82f;
                if (rough > .982f && r > r0 * 1.3f) {
                    float a = sat(1.1f - glow * 3.5f - low * .8f) * (.35f + .65f * rand1(k));
                    ch = a > .7f ? '+' : a > .45f ? '*' : '.', R += a * .8f, G += a * .85f, B += a;
                }
                if (r < r0) {
                    float z = sqrtf(1 - sq(r / r0)), crater = noise((u - gu) * 34 + 50, (v - gv) * 34 + 50);
                    float a = (.66f + .34f * z) * (1 - .52f * step3(.52f, .74f, crater));
                    d = a, R = Mr * a * 1.15f, G = Mg * a * 1.12f, B = Mb * a * 1.1f, ch = 0;
                }
                // two ranges of islands, edge-lit by the moon
                for (int q = 0; q < 2; q++) {
                    float x = u * (q ? 2.7f : 1.55f) + q * 9 + 12;
                    float ridge = sea - (q ? .006f : .016f) - (q ? .13f : .19f) * sq(noise(x, 3.3f)) * (.10f + .9f * sq(sat(fabsf(u) * 1.35f))) - .012f * noise(x * 8, 9);
                    if (v > ridge) {
                        float e = expf(-(v - ridge) * 75) * expf(-fabsf(u - gu) * 2.1f);
                        float haze = q ? .050f : .125f;
                        d = haze * 1.7f + e * .62f + .07f * rough;
                        R = haze * (.6f + warm) + e * Mr * .9f, G = haze * .95f + e * Mg * .8f, B = haze * (1.9f - warm) + e * Mb * .9f;
                        ch = e > .34f ? '^' : 0;
                    }
                }
            } else {
                float z = 1 / (v - sea + .022f), fade = sat((v - sea) * 3.2f);
                float a = sinf(z * 1.9f + u * z * .33f - t) + .62f * sinf(z * 3.7f - u * z * .72f - t * 1.31f + 2) + .5f * sinf(u * z * 2.1f + t * .71f + z);
                float b = noise(u * z * 1.7f + t * .23f + 60, z * 2.7f - t * .57f + 60);
                float wave = .5f + .21f * a, wob = (b - .5f) * (.10f + .30f * fade) + a * .013f;
                float w = .030f + r0 * .62f + .26f * fade, path = expf(-sq((u - gu + wob) / w));
                float glint = path * step3(.42f, .80f, wave * .55f + b * .52f) * (gv > sea + r0 ? .5f : 1);
                d = .07f + .34f * wave * wave + glint * .95f;
                R = .022f + wave * .085f * (1 + 2.4f * warm) + glint * Mr * 1.12f;
                G = .045f + wave * .175f + glint * Mg * 1.05f;
                B = .110f + wave * (.34f - .10f * warm) + glint * Mb * 1.02f;
                ch = d < .11f ? (rough > .5f ? '.' : ' ') : glint > .60f ? '=' : wave > .74f ? '~' : wave > .52f ? '-' : 0;
                float m = gate(u + wob * .42f, 1.41f - v + a * .004f);
                if (m > 0 && v > .705f)
                    d = fmaxf(d * .5f, .26f * m), R = R * .45f + .36f * m, G = G * .45f + .05f * m, B = B * .45f + .055f * m, ch = wave > .5f ? '~' : '-';
            }
            float m = gate(u, v);
            if (m > 0) {
                float side = expf(-fabsf(u - gu) * 1.5f), wet = step3(.60f, .70f, v);
                float a = m * (.42f + .58f * side) * (.80f + .32f * field[1][k]);
                d = .45f + .5f * a;
                R = a * (1.18f - .55f * wet), G = a * (.21f + .10f * side) * (1 - .3f * wet), B = a * (.12f + .06f * (1 - warm));
                ch = 0;
            }
            cell(i, j, ch ? ch : shade(d, rough), R, G, B);
        }
}

// ---- peaks: fly an endless range; steer with the pointer, moving is throttle.
#define TM 512
static float ground[TM][TM];
static float height_at(float x, float y) {
    float fx = floorf(x), fy = floorf(y), u = x - fx, v = y - fy;
    int i = (int)fx & (TM - 1), j = (int)fy & (TM - 1), i1 = (i + 1) & (TM - 1), j1 = (j + 1) & (TM - 1);
    return (ground[j][i] * (1 - u) + ground[j][i1] * u) * (1 - v) + (ground[j1][i] * (1 - u) + ground[j1][i1] * u) * v;
}
static float wrapped(float x, float y, int period) {
    int i = floorf(x), j = floorf(y);
    float u = x - i, v = y - j;
    u = u * u * u * (u * (u * 6 - 15) + 10), v = v * v * v * (v * (v * 6 - 15) + 10);
#define AT(a, b) lattice(((a) % period + period) % period + 7 * period, ((b) % period + period) % period)
    float a = AT(i, j), b = AT(i + 1, j), d = AT(i, j + 1), e = AT(i + 1, j + 1);
#undef AT
    return a + (b - a) * u + (d - a) * v + (a - b - d + e) * u * v;
}
static float fly_x = 70, fly_y = 40, fly_a = .7f, fly_h;
static void peaks(bool first) {
    if (first)
        for (int j = 0; j < TM; j++)
            for (int i = 0; i < TM; i++) {
                float sum = 0, amp = .56f, gain = 1;
                for (int o = 0, p = 7; o < 5; o++, p *= 2) {
                    float r = 1 - fabsf(2 * wrapped(i * p / (float)TM, j * p / (float)TM, p) - 1);
                    r *= r;
                    sum += r * amp * gain, gain = sat(r * 1.7f), amp *= .47f;
                }
                ground[j][i] = 84 * powf(sum, 1.5f);
            }
    float u = wake(3).x / W - .5f, v = wake(3).y / H - .5f;
    fly_a += u * .030f * coast;
    fly_x += cosf(fly_a) * coast * .95f, fly_y += sinf(fly_a) * coast * .95f;
    float floor0 = 0;
    for (int k = 0; k < 26; k++) // climb early for whatever lies ahead
        floor0 = fmaxf(floor0, height_at(fly_x + cosf(fly_a) * k * 5, fly_y + sinf(fly_a) * k * 5) - k * .55f);
    float goal = fmaxf(floor0 + 13, 48) + 16 * (.5f - v);
    fly_h = first ? goal : fly_h + .07f * (goal - fly_h);
    alive |= fabsf(goal - fly_h) > .1f;
    float view = fly_a + u * .62f, horizon = PH * (.40f - .24f * v), focal = PW * .62f;
    float sx = mx, sy = fminf(my, horizon * .92f);
    float la = view + (mx / PW - .5f) * 1.35f, LX = -cosf(la), LY = -sinf(la);
    for (int i = 0; i < GW; i++) {
        float px = (i + .5f) * CW, ang = atanf((px - PW * .5f) / focal), ca = cosf(view + ang), sa = sinf(view + ang), fix = cosf(ang);
        int top = GH;
        for (float z = 5; z < 430 && top > 0; z *= 1.0125f, z += .10f) {
            float x = fly_x + ca * z, y = fly_y + sa * z, h = height_at(x, y);
            int row = (int)ceilf((horizon + (fly_h - h) * focal / (z * fix)) / CH - .5f);
            if (row >= top)
                continue;
            row = MAX(0, row);
            float hx = height_at(x + 1.4f, y) - height_at(x - 1.4f, y), hy = height_at(x, y + 1.4f) - height_at(x, y - 1.4f);
            float n = 1 / sqrtf(hx * hx + hy * hy + 7.84f), steep = 2.8f * n;
            // a low sun behind the range: slopes facing it catch fire
            float lit = 1.25f * sat(.42f * steep - (hx * LX + hy * LY) * n * -.95f);
            float back = .50f + .85f * sat(.42f + (hx * LX + hy * LY) * n * .8f);
            float snow = step3(20, 36, h + 16 * (steep - .55f)), fog = 1 - expf(-sq(z / 210));
            float R = (.24f + .44f * snow) * back + lit * (.80f + .62f * snow), G = (.33f + .56f * snow) * back + lit * (.33f + .58f * snow),
                  B = (.56f + .72f * snow) * back + lit * (.20f + .44f * snow);
            float side = hx * -sa + hy * ca; // slope across the view decides the stroke
            for (int j = row; j < top; j++) {
                float g = grain[j * GW + i], l = .22f * R + .6f * G + .3f * B;
                char ch = j == row && fabsf(side) < 1.3f ? '^' : steep < .52f && g > .30f ? (side > 0 ? '/' : '\\') : shade(l * 1.12f + .05f, g);
                float glow = expf(-fabsf(px - sx) / (PW * .30f));
                cell(i, j, ch, R + ((.27f + .55f * glow) - R) * fog, G + ((.23f + .25f * glow) - G) * fog, B + (.42f - B) * fog);
            }
            top = row;
        }
        for (int j = 0; j < top; j++) {
            float py = (j + .5f) * CH, r = hypotf(px - sx, py - sy) / PH, low = sat(py / horizon), g = grain[j * GW + i];
            float glow = .62f * expf(-r * 6.5f) + .30f * expf(-r * 2.1f), disc = step3(.050f, .042f, r);
            float R = .035f + .27f * low * low + glow * 1.0f + disc, G = .050f + .17f * low * low + glow * .52f + disc * .86f, B = .16f + .34f * low + glow * .24f + disc * .55f;
            float star = g > .984f ? sat(1 - low * .9f - glow * 3) : 0;
            char ch = star > .25f ? (g > .994f ? '+' : '.') : shade(.04f + .24f * low * low + glow * .74f + disc, g);
            cell(i, j, ch, R + star, G + star, B + star);
        }
    }
}

// ---- knot: a trefoil you spin by flicking the pointer. It keeps its momentum.
#define KU 1900
#define KV 72
static V3 knot_p[KU][KV], knot_n[KU][KV];
static float spin[9] = {1, 0, 0, 0, 1, 0, 0, 0, 1}, wx, wy;
static void rotate3(float a, float b) { // yaw then pitch, in view space
    float ca = cosf(a), sa = sinf(a), cb = cosf(b), sb = sinf(b), t[9];
    float m[9] = {ca, 0, sa, sb * sa, cb, -sb * ca, -cb * sa, sb, cb * ca};
    for (int r = 0; r < 3; r++)
        for (int k = 0; k < 3; k++)
            t[r * 3 + k] = m[r * 3] * spin[k] + m[r * 3 + 1] * spin[3 + k] + m[r * 3 + 2] * spin[6 + k];
    // re-orthonormalise so days of spinning do not shear the model
    float l = 1 / sqrtf(t[0] * t[0] + t[1] * t[1] + t[2] * t[2]);
    t[0] *= l, t[1] *= l, t[2] *= l;
    float q = t[0] * t[3] + t[1] * t[4] + t[2] * t[5];
    t[3] -= q * t[0], t[4] -= q * t[1], t[5] -= q * t[2];
    l = 1 / sqrtf(t[3] * t[3] + t[4] * t[4] + t[5] * t[5]);
    t[3] *= l, t[4] *= l, t[5] *= l;
    t[6] = t[1] * t[5] - t[2] * t[4], t[7] = t[2] * t[3] - t[0] * t[5], t[8] = t[0] * t[4] - t[1] * t[3];
    memcpy(spin, t, sizeof spin);
}
static V3 trefoil(float t) {
    return (V3){(sinf(t) + 2 * sinf(2 * t)) * .36f, (cosf(t) - 2 * cosf(2 * t)) * .36f, -sinf(3 * t) * .42f};
}
static void knot(bool first) {
    if (first) {
        for (int i = 0; i < KU; i++) {
            float t = i * tau / KU, e = .01f;
            V3 p = trefoil(t), a = trefoil(t - e), b = trefoil(t + e);
            V3 T = {b.x - a.x, b.y - a.y, b.z - a.z};
            float l = 1 / sqrtf(T.x * T.x + T.y * T.y + T.z * T.z);
            T = (V3){T.x * l, T.y * l, T.z * l};
            V3 N = {T.y, -T.x, 0};
            l = 1 / fmaxf(hypotf(N.x, N.y), 1e-4f);
            N = (V3){N.x * l, N.y * l, 0};
            V3 M = {T.y * N.z - T.z * N.y, T.z * N.x - T.x * N.z, T.x * N.y - T.y * N.x};
            for (int k = 0; k < KV; k++) {
                float s = k * tau / KV, u = cosf(s), v = sinf(s), r = .235f;
                V3 n = {N.x * u + M.x * v, N.y * u + M.y * v, N.z * u + M.z * v};
                knot_n[i][k] = n;
                knot_p[i][k] = (V3){p.x + n.x * r, p.y + n.y * r, p.z + n.z * r};
            }
        }
        rotate3(.5f, .42f);
    }
    float kx = (mx - lx) / PH, ky = (my - ly) / PH;
    wx = fmaxf(-.26f, fminf(.26f, wx * .972f + kx * .42f)), wy = fmaxf(-.26f, fminf(.26f, wy * .972f + ky * .42f));
    rotate3(wx, wy);
    alive |= fabsf(wx) + fabsf(wy) > .0012f;
    float *zb = field[0], *lum = field[1], *hue = field[2], *rim = field[3];
    memset(zb, 0, (size_t)GW * GH * 4);
    float unit = fminf(PH * .345f, PW * .22f) * 3.9f, ox = PW * .5f, oy = PH * .5f;
    float L[3] = {(mx - ox) / PH * 1.7f, (my - oy) / PH * 1.7f, 1};
    float l = 1 / sqrtf(L[0] * L[0] + L[1] * L[1] + 1);
    L[0] *= l, L[1] *= l, L[2] *= l;
    float hx = L[0], hy = L[1], hz = L[2] + 1;
    l = 1 / sqrtf(hx * hx + hy * hy + hz * hz);
    hx *= l, hy *= l, hz *= l;
    for (int i = 0; i < KU; i++)
        for (int k = 0; k < KV; k++) {
            V3 p = knot_p[i][k], n = knot_n[i][k];
            float nz = spin[6] * n.x + spin[7] * n.y + spin[8] * n.z;
            if (nz < -.12f)
                continue;
            float z = 1 / (3.9f - (spin[6] * p.x + spin[7] * p.y + spin[8] * p.z));
            int x = (ox + (spin[0] * p.x + spin[1] * p.y + spin[2] * p.z) * z * unit) / CW;
            int y = (oy + (spin[3] * p.x + spin[4] * p.y + spin[5] * p.z) * z * unit) / CH;
            if ((unsigned)x >= (unsigned)GW || (unsigned)y >= (unsigned)GH || zb[y * GW + x] >= z)
                continue;
            float nx = spin[0] * n.x + spin[1] * n.y + spin[2] * n.z, ny = spin[3] * n.x + spin[4] * n.y + spin[5] * n.z;
            int q = y * GW + x;
            zb[q] = z;
            float s = fmaxf(0, nx * hx + ny * hy + nz * hz);
            s *= s, s *= s, s *= s, s *= s, s *= s;
            lum[q] = .07f + .74f * fmaxf(0, nx * L[0] + ny * L[1] + nz * L[2]) + s;
            rim[q] = sq(1 - fmaxf(nz, 0));
            // braided stripes make the twist of the tube readable
            hue[q] = i / (float)KU * 2 + .10f * sinf(tau * (k / (float)KV * 2 + i * 27 / (float)KU));
        }
    for (int j = 1; j < GH - 1; j++) // close pinholes between samples
        for (int i = 1, k = j * GW + 1; i < GW - 1; i++, k++) {
            float side = fminf(zb[k - 1], zb[k + 1]), post = fminf(zb[k - GW], zb[k + GW]);
            if (zb[k] >= fmaxf(side, post) * .93f)
                continue;
            int q = side > post ? k - 1 : k - GW;
            zb[k] = zb[q], lum[k] = lum[q], hue[k] = hue[q], rim[k] = rim[q];
        }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float px = (i + .5f) * CW, py = (j + .5f) * CH;
            if (zb[k] > 0) {
                float a = lum[k] * sat(.35f + (zb[k] - .20f) * 7.5f), h = hue[k] * tau, e = rim[k] * .55f;
                float white = sat(lum[k] - .82f);
                float R = a * (.56f + .46f * cosf(h)) + e * .45f + white, G = a * (.52f + .42f * cosf(h - 2.2f)) + e * .30f + white,
                      B = a * (.64f + .40f * cosf(h - 4.0f)) + e * .85f + white;
                cell(i, j, shade(a * 1.1f + e * .25f + .08f, grain[k]), R * 1.35f + .02f, G * 1.35f + .02f, B * 1.35f + .04f);
                continue;
            }
            // field lines bend round the pointer behind the knot
            float dx = px - mx, dy = py - my, r = hypotf(dx, dy) / PH, a = expf(-r * 3.6f), cx = (px - ox) / PH, cy = (py - oy) / PH;
            float ring = cosf(38 * logf(hypotf(cx, cy) + .10f) + 3 * atan2f(cy, cx) + 7 * a);
            float on = step3(.72f, 1, ring), f = on * (.20f + .65f * a) + a * .14f;
            char ch = on > .25f ? along(cx + dx / PH * a, cy + dy / PH * a) : a > .12f ? shade(a * .32f, grain[k]) : ' ';
            cell(i, j, ch, f * .62f + .012f, f * .52f + .012f, f * 1.15f + .03f);
        }
}

#include "wild.h"
#include "play.h"
#include "tales.h"
#include "toys.h"
#include "arcade.h"
#include "mixtape.h"
#include "castle.h"
#include "legends.h"
#include "fables.h"
#include "domains.h"
#include "deep.h"
#include "shark.h"
#include "python.h"
#include "scorpion.h"
#include "crocodile.h"
#include "eagle.h"
#include "manta.h"
#include "tiger.h"
static void cells_render(struct slot *s) {
    // A clock that only counts up loses its small steps: after three days an endless
    // scene ran a third too slow, after a week it stood still. Start it afresh long
    // before that, if possible while nobody could see it.
    static int64_t born, painted;
    int64_t t = now();
    bool stale = endless && (t - born > 8 * 3600000000LL || (t - born > 3600000000LL && t - painted > 3000000));
    bool first = !cells || PW != s->w || PH != s->h || stale;
    painted = t;
    if (first) {
        born = t;
        init_cells(s->w, s->h);
        S = s->h / 1036.f, H = 1036, W = s->w / S;
        if (!started)
            track(.60f, .40f);
        last = tail[0];
        coast = 0;
    }
    lx = last.x * s->w, ly = last.y * s->h, mx = tail[0].x * s->w, my = tail[0].y * s->h;
    last = tail[0];
    coast = fmaxf(coast * .962f, fminf(energy, 1));
    if (coast < .012f)
        coast = 0;
    flow += coast * .085f;
    alive = coast > 0;
    dmg[0] = GW, dmg[1] = GH, dmg[2] = dmg[3] = -1;
    switch (mode) {
    case SKULL:
        skull(first);
        break;
    case INK:
        inkwell(first);
        break;
    case MATRIX:
        matrix(first);
        break;
    case TORII:
        torii(first);
        break;
    case PEAKS:
        peaks(first);
        break;
    case BLACKHOLE:
        blackhole(first);
        break;
    case WHALE:
        whale(first);
        break;
    case WHEAT:
        wheat(first);
        break;
    case FOREST:
        forest(first);
        break;
    case SWARM:
        swarm(first);
        break;
    case CITY:
        city(first);
        break;
    case DRAGON:
        dragon(first);
        break;
    case KRAKEN:
        kraken(first);
        break;
    case SPIDER:
        spider(first);
        break;
    case DUNGEON:
        dungeon(first);
        break;
    case LIGHTHOUSE:
        lighthouse(first);
        break;
    case GEARS:
        gears(first);
        break;
    case HARP:
        harp(first);
        break;
    case LETTERS:
        letters(first);
        break;
    case UFO:
        ufo(first);
        break;
    case SAKURA:
        sakura(first);
        break;
    case OWL:
        owl(first);
        break;
    case ASTRONAUT:
        astronaut(first);
        break;
    case TORNADO:
        tornado(first);
        break;
    case FIREWORKS:
        fireworks(first);
        break;
    case SILK:
        silk(first);
        break;
    case TRAIN:
        train(first);
        break;
    case KAIJU:
        kaiju(first);
        break;
    case BAMBOO:
        bamboo(first);
        break;
    case PUPPET:
        puppet(first);
        break;
    case SNOWGLOBE:
        snowglobe(first);
        break;
    case PYRAMIDS:
        pyramids(first);
        break;
    case DANDELION:
        dandelion(first);
        break;
    case CAROUSEL:
        carousel(first);
        break;
    case KOI:
        koi(first);
        break;
    case PLASMA:
        plasma(first);
        break;
    case FROST:
        frost(first);
        break;
    case FOX:
        fox(first);
        break;
    case PINBALL:
        pinball(first);
        break;
    case VINYL:
        vinyl(first);
        break;
    case JELLY:
        jelly(first);
        break;
    case KALEIDO:
        kaleido(first);
        break;
    case HIGHWAY:
        highway(first);
        break;
    case CASTLE:
        castle(first);
        break;
    case SHRINE:
        shrine(first);
        break;
    case TITAN:
        titan(first);
        break;
    case WAVE:
        wave(first);
        break;
    case PHOENIX:
        phoenix(first);
        break;
    case HOURGLASS:
        hourglass(first);
        break;
    case HOLLOW:
        hollow(first);
        break;
    case THUNDER:
        thunder(first);
        break;
    case CLASH:
        clash(first);
        break;
    case ANGLER:
        angler(first);
        break;
    case SHARK:
        shark(first);
        break;
    case PYTHON:
        python(first);
        break;
    case SCORPION:
        scorpion(first);
        break;
    case CROCODILE:
        crocodile(first);
        break;
    case EAGLE:
        eagle(first);
        break;
    case MANTA:
        manta(first);
        break;
    case TIGER:
        tiger(first);
        break;
    case BLOOM:
        bloom(first);
        break;
    default:
        knot(first);
        break;
    }
    blit(s);
    s->valid = true;
}