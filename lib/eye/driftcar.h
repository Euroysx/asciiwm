#define SX 2
#define SY 3
#define S driftcar_s
#define DOT driftcar_dot
#define UNIT driftcar_unit
#define CROSS driftcar_cross
#define DRIFTCAR_VERTS 14000
#define DRIFTCAR_TRIS 26000
#define DRIFTCAR_PUFFS 340
#define DRIFTCAR_AX 1.26f
#define DRIFTCAR_WR .325f
#define DRIFTCAR_GAP 2.62f
enum { DRIFTCAR_WALL, DRIFTCAR_TOP, DRIFTCAR_CABIN, DRIFTCAR_ROOF, DRIFTCAR_TUB, DRIFTCAR_WING, DRIFTCAR_MIRROR, DRIFTCAR_PIPE, DRIFTCAR_TYRE, DRIFTCAR_RIM, DRIFTCAR_SPOKE, DRIFTCAR_DISC };
typedef struct {
    V3 p, n;
    float u, v;
} driftcar_Vert;
typedef struct {
    float x, y, iz;
} driftcar_Spot;
typedef struct {
    int a, b, c, part;
} driftcar_Tri;
typedef struct {
    float iz;
    V3 p, n;
    float u, v;
    int part, group;
} driftcar_G;
typedef struct {
    driftcar_G *g;
    int w, h, box[4];
    float kx, ky, flip;
} driftcar_View;
typedef struct {
    float x, y, z, vx, vy, vz, r, age, life, a, seed;
} driftcar_Puff;
typedef struct {
    V3 f, l, u, o;
} driftcar_Frame;
static const float driftcar_plan[19][2] = {{2.14f, 0}, {2.125f, .28f}, {2.07f, .52f}, {1.95f, .70f}, {1.76f, .80f}, {1.50f, .845f}, {1.26f, .865f}, {1.0f, .855f}, {.70f, .835f}, {.20f, .825f}, {-.40f, .83f}, {-.85f, .855f}, {-1.26f, .885f}, {-1.65f, .87f}, {-1.92f, .81f}, {-2.10f, .68f}, {-2.20f, .48f}, {-2.26f, .22f}, {-2.28f, 0}};
static const float driftcar_rise[10] = {0, .035f, .16f, .20f, .40f, .60f, .86f, .94f, .985f, 1};
static const float driftcar_in[3][10] = {{.05f, 0, .010f, .055f, .040f, .008f, 0, .015f, .045f, .085f}, {-.02f, -.03f, 0, .012f, 0, .008f, .070f, .130f, .200f, .270f}, {.10f, .06f, .035f, .02f, -.02f, 0, .035f, .020f, .035f, .070f}};
static const float driftcar_edge[12][2] = {{2.14f, .60f}, {2.0f, .612f}, {1.76f, .672f}, {1.50f, .745f}, {1.26f, .80f}, {.80f, .845f}, {0, .865f}, {-.80f, .89f}, {-1.26f, .925f}, {-1.70f, .93f}, {-2.10f, .93f}, {-2.28f, .92f}};
static const float driftcar_mid[9][2] = {{1.90f, .635f}, {1.60f, .74f}, {1.26f, .825f}, {.90f, .89f}, {.60f, .92f}, {-1.30f, .955f}, {-1.90f, .950f}, {-2.12f, .962f}, {-2.30f, .955f}};
static const float driftcar_belt[12][2] = {{.88f, 0}, {.85f, .25f}, {.77f, .48f}, {.61f, .645f}, {.36f, .705f}, {0, .725f}, {-.45f, .72f}, {-.88f, .695f}, {-1.18f, .635f}, {-1.38f, .47f}, {-1.47f, .24f}, {-1.50f, 0}};
static const float driftcar_lid[12][2] = {{.10f, 0}, {.085f, .20f}, {.05f, .38f}, {-.03f, .495f}, {-.14f, .535f}, {-.27f, .548f}, {-.45f, .54f}, {-.60f, .52f}, {-.71f, .485f}, {-.78f, .36f}, {-.82f, .18f}, {-.83f, 0}};
static const char driftcar_set[] = " .':,-_=+/\\|^\"~*o$%#&8@", driftcar_even[] = " .,:;-+=*o%$#&8@";
static const char driftcar_dust[17] = " .,.:,;:;+*xo%#&";
static float driftcar_ink[sizeof driftcar_set][7], driftcar_full[16], driftcar_thin[16], driftcar_cloud[128][128];
static driftcar_Vert *driftcar_v;
static driftcar_Tri *driftcar_t;
static driftcar_Spot *driftcar_p;
static int driftcar_nv, driftcar_nt, driftcar_span[2][2];
static driftcar_View driftcar_eye, driftcar_wet;
static float *driftcar_fog, driftcar_soft, driftcar_K, driftcar_F, driftcar_sp, driftcar_cp, driftcar_roll[4], driftcar_blur[4], driftcar_was[4][2];
static const float driftcar_D = 17;
static driftcar_Puff driftcar_puff[DRIFTCAR_PUFFS];
static int driftcar_next;
static V3 driftcar_cam;
static driftcar_Frame driftcar_body, driftcar_wheel[4];
static struct {
    float x, y, vx, vy, a, w, gx, gy, tx, ty, steer, lamp[2], pitch, pv, lean, lv, brake, drift, side, slip, front, spin[2], idle, still, puff, donut, turned, need, way, far, err, gap;
    float calm, cx, cy, wish, ox, oy, burn, lx, ly;
    bool go, set;
} driftcar_s;
static struct {
    float x, y, z, c, s, reach, face;
} driftcar_beam[2], driftcar_tail[2];

static float driftcar_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 driftcar_unit(V3 a) {
    float l = 1 / sqrtf(DOT(a, a) + 1e-12f);
    return (V3){a.x * l, a.y * l, a.z * l};
}
static V3 driftcar_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static float driftcar_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float driftcar_clamp(float x, float a) { return fmaxf(-a, fminf(a, x)); }
static float driftcar_cat(const float *f, int step, int n, float u) {
    int k = MAX(0, MIN(n - 2, (int)u));
    float t = u - k, a = f[MAX(0, k - 1) * step], b = f[k * step], c = f[(k + 1) * step], d = f[MIN(n - 1, k + 2) * step];
    return b + .5f * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)));
}
static float driftcar_look(const float (*f)[2], int n, float x) {
    int k = 0;
    while (k < n - 2 && x < f[k + 1][0])
        k++;
    return driftcar_cat(&f[0][1], 2, n, k + sat((f[k][0] - x) / (f[k][0] - f[k + 1][0])));
}
static V3 driftcar_turn(const driftcar_Frame *f, V3 p) { return add3(add3(add3((V3){0}, f->f, p.x), f->l, p.y), f->u, p.z); }
static float driftcar_see(V3 p, float *x, float *y) {
    float z = p.y * driftcar_cp - p.z * driftcar_sp + driftcar_D, k = driftcar_F / z;
    *x = PW * .5f + p.x * k, *y = PH * .5f - (p.y * driftcar_sp + p.z * driftcar_cp) * k;
    return z;
}
static Point driftcar_ground(float x, float y) {
    float v = (PH * .5f - y) / driftcar_F, d = v * driftcar_D / (driftcar_sp - v * driftcar_cp);
    return P((x - PW * .5f) / driftcar_F * (d * driftcar_cp + driftcar_D), d);
}

static void driftcar_patch(const driftcar_Vert *g, int rows, int cols, int part, V3 in, bool both) {
    for (int side = 0; side < (both ? 2 : 1); side++) {
        int at = driftcar_nv;
        float m = side ? -1 : 1;
        if (at + rows * cols > DRIFTCAR_VERTS || driftcar_nt + rows * cols * 2 > DRIFTCAR_TRIS)
            return;
        for (int r = 0; r < rows; r++)
            for (int c = 0; c < cols; c++) {
                driftcar_Vert q = g[r * cols + c];
                int r0 = MAX(0, r - 1), r1 = MIN(rows - 1, r + 1), c0 = MAX(0, c - 1), c1 = MIN(cols - 1, c + 1), ca = c ? c - 1 : 1, ra = r ? r - 1 : 1;
                V3 a = add3(g[r1 * cols + c].p, g[r0 * cols + c].p, -1), b = add3(g[r * cols + c1].p, g[r * cols + c0].p, -1);
                if (DOT(a, a) < 1e-9f)
                    a = add3(g[r1 * cols + ca].p, g[r0 * cols + ca].p, -1);
                if (DOT(b, b) < 1e-9f)
                    b = add3(g[ra * cols + c1].p, g[ra * cols + c0].p, -1);
                q.n = CROSS(a, b);
                if (both && fabsf(q.p.y) < 1e-4f)
                    q.n.y = 0;
                q.n = UNIT(q.n);
                if (DOT(q.n, add3(q.p, in, -1)) < 0)
                    q.n = add3((V3){0}, q.n, -1);
                q.p.y *= m, q.n.y *= m;
                driftcar_v[driftcar_nv++] = q;
            }
        for (int r = 0; r + 1 < rows; r++)
            for (int c = 0; c + 1 < cols; c++)
                for (int h = 0; h < 2; h++) {
                    int a = at + r * cols + c, b = h ? a + cols + 1 : a + 1, d = h ? a + cols : a + cols + 1;
                    V3 x = driftcar_v[a].p, n = CROSS(add3(driftcar_v[b].p, x, -1), add3(driftcar_v[d].p, x, -1));
                    if (DOT(n, n) < 1e-14f)
                        continue;
                    bool back = DOT(n, add3(add3(driftcar_v[a].n, driftcar_v[b].n, 1), driftcar_v[d].n, 1)) < 0;
                    driftcar_t[driftcar_nt++] = (driftcar_Tri){a, back ? d : b, back ? b : d, part};
                }
    }
}
static void driftcar_slab(V3 lo, V3 hi, int part, bool both) {
    V3 mid = {(lo.x + hi.x) * .5f, (lo.y + hi.y) * .5f, (lo.z + hi.z) * .5f};
    for (int f = 0; f < 6; f++) {
        driftcar_Vert g[4];
        for (int k = 0; k < 4; k++) {
            float a = k & 1, b = k >> 1, c = f & 1;
            V3 q = f < 2 ? (V3){c, a, b} : f < 4 ? (V3){a, c, b} : (V3){a, b, c};
            g[k] = (driftcar_Vert){.p = {mixf(lo.x, hi.x, q.x), mixf(lo.y, hi.y, q.y), mixf(lo.z, hi.z, q.z)}, .u = a, .v = b};
        }
        driftcar_patch(g, 2, 2, part, mid, both);
    }
}
static void driftcar_lathe(const float (*r)[2], int n, int seg, int part, float in) {
    driftcar_Vert g[40 * 12];
    for (int k = 0; k <= seg; k++)
        for (int q = 0; q < n; q++) {
            float a = k * tau / seg;
            g[k * n + q] = (driftcar_Vert){.p = {cosf(a) * r[q][0], r[q][1], sinf(a) * r[q][0]}, .u = r[q][0], .v = a};
        }
    int at = driftcar_nv;
    driftcar_patch(g, seg + 1, n, part, (V3){0, in, 0}, false);
    for (int q = 0; q < n && at + (seg + 1) * n <= driftcar_nv; q++) {
        driftcar_Vert *a = driftcar_v + at + q, *b = driftcar_v + at + seg * n + q;
        a->n = b->n = UNIT(add3(a->n, b->n, 1));
    }
}
static V3 driftcar_wall(float u, float v) {
    const float *p = &driftcar_plan[0][0];
    float a = fmaxf(0, u - .05f), b = fminf(18, u + .05f), x = driftcar_cat(p, 2, 19, u), y = driftcar_cat(p + 1, 2, 19, u);
    float dx = driftcar_cat(p, 2, 19, b) - driftcar_cat(p, 2, 19, a), dy = driftcar_cat(p + 1, 2, 19, b) - driftcar_cat(p + 1, 2, 19, a), l = 1 / hypotf(dx, dy), nx = dy * l, ny = -dx * l;
    if (u < .01f || u > 17.99f)
        nx = u < 9 ? 1 : -1, ny = 0, y = 0;
    float nose = step3(1.45f, 2.0f, x), back = step3(-1.75f, -2.08f, x), low = mixf(mixf(.13f, .10f, nose), .19f, back), top = driftcar_look(driftcar_edge, 12, x);
    float z = low + (top - low) * driftcar_cat(driftcar_rise, 1, 10, v), d = mixf(mixf(driftcar_cat(driftcar_in[0], 1, 10, v), driftcar_cat(driftcar_in[1], 1, 10, v), nose), driftcar_cat(driftcar_in[2], 1, 10, v), back);
    for (int k = -1; k <= 1; k += 2) {
        float r = hypotf(x - k * DRIFTCAR_AX, z - DRIFTCAR_WR);
        d -= (k < 0 ? .062f : .050f) * expf(-sq((r - .40f) / .115f)) * step3(.10f, .30f, z) * (1 - nose) * (1 - back) * step3(9, 7.4f, v);
    }
    return (V3){x - nx * d, y - ny * d, z};
}
static float driftcar_roof(float x) { return 1.205f - .040f * step3(-.2f, .12f, x) - .045f * step3(-.45f, -.85f, x); }
static void driftcar_build(void) {
    static driftcar_Vert g[80 * 24];
    driftcar_nv = driftcar_nt = 0;
    for (int i = 0; i < 73; i++)
        for (int k = 0; k < 19; k++)
            g[i * 19 + k] = (driftcar_Vert){.p = driftcar_wall(i * .25f, k * .5f), .u = i * .25f, .v = k * .5f};
    driftcar_patch(g, 73, 19, DRIFTCAR_WALL, (V3){0, 0, .45f}, true);
    for (int i = 0; i < 73; i++)
        for (int k = 0; k < 13; k++) {
            V3 e = driftcar_wall(i * .25f, 9);
            float q = k / 12.f, y = e.y * q, z = mixf(driftcar_look(driftcar_mid, 9, e.x), e.z, q * q * q);
            z += .030f * expf(-sq((e.x - 1.22f) / .42f)) * expf(-sq((y - .66f) / .09f)) + .022f * expf(-sq((e.x + 1.30f) / .45f)) * expf(-sq((y - .70f) / .09f));
            z += .030f * step3(.09f, -.03f, y - .27f - .20f * (1.85f - e.x)) * step3(1.90f, 1.45f, e.x) * (e.x > .2f);
            g[i * 13 + k] = (driftcar_Vert){.p = {e.x, y, z}, .u = i * .25f, .v = q};
        }
    driftcar_patch(g, 73, 13, DRIFTCAR_TOP, (V3){0, 0, -9}, true);
    for (int i = 0; i < 45; i++)
        for (int k = 0; k < 9; k++) {
            const float *p = &driftcar_belt[0][0], *q = &driftcar_lid[0][0];
            float u = i * .25f, t = k / 8.f, x0 = driftcar_cat(p, 2, 12, u), y0 = driftcar_cat(p + 1, 2, 12, u), x1 = driftcar_cat(q, 2, 12, u), y1 = driftcar_cat(q + 1, 2, 12, u);
            float z0 = mixf(.862f, .930f, sat((.3f - x0) / 1.8f)), b = 4 * t * (1 - t), side = step3(2, 4, u) * step3(9, 7, u);
            V3 e = {mixf(x0, x1, t) + (1 - side) * b * (u < 5 ? .020f : -.025f), mixf(y0, y1, t) + side * b * .022f, mixf(z0, driftcar_roof(x1), t) + (1 - side) * b * .022f};
            if (i % 44 == 0)
                e.y = 0;
            g[i * 9 + k] = (driftcar_Vert){.p = e, .u = u, .v = t};
        }
    driftcar_patch(g, 45, 9, DRIFTCAR_CABIN, (V3){-.3f, 0, .7f}, true);
    for (int i = 0; i < 45; i++)
        for (int k = 0; k < 7; k++) {
            float u = i * .25f, q = k / 6.f, x = driftcar_cat(&driftcar_lid[0][0], 2, 12, u), y = i % 44 ? driftcar_cat(&driftcar_lid[0][1], 2, 12, u) : 0;
            g[i * 7 + k] = (driftcar_Vert){.p = {x, y * q, driftcar_roof(x) + .040f * (1 - q * q * q) * sat((.12f - x) * 5) * sat((x + .85f) * 5)}, .u = u, .v = q};
        }
    driftcar_patch(g, 45, 7, DRIFTCAR_ROOF, (V3){0, 0, -9}, true);
    driftcar_slab((V3){-2.0f, -.585f, .14f}, (V3){1.80f, .585f, .56f}, DRIFTCAR_TUB, false);
    static const float foil[9][2] = {{0, 0}, {-.05f, .020f}, {-.13f, .024f}, {-.21f, .016f}, {-.27f, .030f}, {-.20f, -.004f}, {-.13f, -.012f}, {-.05f, -.012f}, {0, 0}};
    for (int i = 0; i < 17; i++)
        for (int k = 0; k < 9; k++) {
            float s = i / 8.f - 1;
            g[i * 9 + k] = (driftcar_Vert){.p = {-1.99f + foil[k][0] - .03f * s * s, s * .73f, 1.115f + foil[k][1]}, .u = s, .v = k / 8.f};
        }
    driftcar_patch(g, 17, 9, DRIFTCAR_WING, (V3){-2.12f, 0, 1.119f}, false);
    driftcar_slab((V3){-2.31f, .725f, 1.05f}, (V3){-1.99f, .750f, 1.165f}, DRIFTCAR_WING, true);
    driftcar_slab((V3){-2.17f, .44f, .93f}, (V3){-2.05f, .465f, 1.115f}, DRIFTCAR_PIPE, true);
    for (int i = 0; i < 9; i++)
        for (int k = 0; k < 13; k++) {
            float a = i * LG_PI / 8, b = k * tau / 12, r = powf(sat(sinf(a)) + 1e-6f, .55f);
            g[i * 13 + k] = (driftcar_Vert){.p = {.50f + r * .072f * cosf(b), .865f - .105f * cosf(a), .945f + r * .060f * sinf(b)}, .u = i / 8.f, .v = k / 12.f};
        }
    driftcar_patch(g, 9, 13, DRIFTCAR_MIRROR, (V3){.50f, .865f, .945f}, true);
    driftcar_slab((V3){.47f, .70f, .90f}, (V3){.53f, .80f, .93f}, DRIFTCAR_PIPE, true);
    static const float pipe[4][2] = {{-2.10f, .062f}, {-2.36f, .062f}, {-2.36f, .062f}, {-2.33f, 0}};
    for (int i = 0; i < 4; i++)
        for (int k = 0; k < 11; k++) {
            float b = k * tau / 10;
            g[i * 11 + k] = (driftcar_Vert){.p = {pipe[i][0], -.46f + pipe[i][1] * cosf(b), .245f + pipe[i][1] * sinf(b)}, .u = i, .v = k / 10.f};
        }
    driftcar_patch(g, 2, 11, DRIFTCAR_PIPE, (V3){-2.2f, -.46f, .245f}, false);
    driftcar_patch(g + 22, 2, 11, DRIFTCAR_TUB, (V3){-2.0f, -.46f, .245f}, false);
    driftcar_span[0][0] = driftcar_nv, driftcar_span[0][1] = driftcar_nt;
    static const float tyre[9][2] = {{.250f, .108f}, {.264f, .122f}, {.292f, .124f}, {.315f, .108f}, {.325f, .070f}, {.325f, -.070f}, {.315f, -.108f}, {.292f, -.124f}, {.20f, -.118f}};
    static const float lip[4][2] = {{.254f, .110f}, {.244f, .120f}, {.230f, .108f}, {.222f, .030f}};
    static const float face[4][2] = {{.001f, .066f}, {.055f, .070f}, {.14f, .080f}, {.234f, .104f}};
    static const float disc[3][2] = {{.001f, .034f}, {.10f, .034f}, {.224f, .030f}};
    driftcar_lathe(tyre, 9, 32, DRIFTCAR_TYRE, 0);
    driftcar_lathe(lip, 4, 32, DRIFTCAR_RIM, -.30f);
    driftcar_lathe(face, 4, 24, DRIFTCAR_SPOKE, -3);
    driftcar_lathe(disc, 3, 24, DRIFTCAR_DISC, -3);
    driftcar_span[1][0] = driftcar_nv, driftcar_span[1][1] = driftcar_nt;
}

static bool driftcar_hole(int part, int group, V3 p) {
    if (part == DRIFTCAR_WALL)
        return sq(fabsf(p.x) - DRIFTCAR_AX) + sq(p.z - DRIFTCAR_WR) < sq(.366f) && fabsf(p.y) > .5f;
    float r2 = p.x * p.x + p.z * p.z;
    if (r2 < sq(.062f) || driftcar_blur[group - 1] > .6f)
        return false;
    float a = atan2f(p.z, p.x) / tau * 5 + driftcar_roll[group - 1], f = fabsf(a - floorf(a) - .5f), r = sqrtf(r2);
    return f * r * tau / 5 > .034f + .012f * step3(.14f, .21f, r);
}
static void driftcar_tri(driftcar_View *w, int part, int group, const driftcar_Vert *va, const driftcar_Vert *vb, const driftcar_Vert *vc, const driftcar_Spot *a, const driftcar_Spot *b, const driftcar_Spot *c) {
    float ax = a->x * w->kx, ay = a->y * w->ky, bx = b->x * w->kx - ax, by = b->y * w->ky - ay, cx = c->x * w->kx - ax, cy = c->y * w->ky - ay, area = bx * cy - by * cx;
    if (area * w->flip > -1e-5f)
        return;
    float lx0 = fminf(0, fminf(bx, cx)) + ax, hx = fmaxf(0, fmaxf(bx, cx)) + ax, ly0 = fminf(0, fminf(by, cy)) + ay, hy = fmaxf(0, fmaxf(by, cy)) + ay;
    if (!(hx > 0 && hy > 0 && lx0 < w->w && ly0 < w->h))
        return;
    int x0 = MAX(0, (int)ceilf(lx0 - .5f)), x1 = MIN(w->w - 1, (int)floorf(hx - .5f)), y0 = MAX(0, (int)ceilf(ly0 - .5f)), y1 = MIN(w->h - 1, (int)floorf(hy - .5f));
    if (x0 > x1 || y0 > y1)
        return;
    float in = 1 / area;
    bool holes = part == DRIFTCAR_WALL || part == DRIFTCAR_SPOKE;
    for (int y = y0; y <= y1; y++) {
        float py = y + .5f - ay;
        driftcar_G *row = w->g + (size_t)y * w->w;
        for (int x = x0; x <= x1; x++) {
            float px = x + .5f - ax, v = (px * cy - py * cx) * in, q = (bx * py - by * px) * in, u = 1 - v - q;
            if (u < -1e-4f || v < -1e-4f || q < -1e-4f)
                continue;
            float iz = u * a->iz + v * b->iz + q * c->iz;
            driftcar_G *g = row + x;
            if (g->iz >= iz)
                continue;
            V3 p = {u * va->p.x + v * vb->p.x + q * vc->p.x, u * va->p.y + v * vb->p.y + q * vc->p.y, u * va->p.z + v * vb->p.z + q * vc->p.z};
            if (holes && driftcar_hole(part, group, p))
                continue;
            g->iz = iz, g->p = p, g->v = u * va->v + v * vb->v + q * vc->v, g->u = u * va->u + v * vb->u + q * vc->u, g->part = part, g->group = group;
            g->n = (V3){u * va->n.x + v * vb->n.x + q * vc->n.x, u * va->n.y + v * vb->n.y + q * vc->n.y, u * va->n.z + v * vb->n.z + q * vc->n.z};
        }
    }
    w->box[0] = MIN(w->box[0], x0), w->box[1] = MIN(w->box[1], y0), w->box[2] = MAX(w->box[2], x1), w->box[3] = MAX(w->box[3], y1);
}
static void driftcar_draw(driftcar_View *w, bool mirror) {
    for (int m = 0; m < 5; m++) {
        const driftcar_Frame *f = m ? driftcar_wheel + m - 1 : &driftcar_body;
        int v0 = m ? driftcar_span[0][0] : 0, v1 = driftcar_span[m > 0][0], t0 = m ? driftcar_span[0][1] : 0, t1 = driftcar_span[m > 0][1];
        float flip = m == 2 || m == 4 ? -1 : 1;
        for (int k = v0; k < v1; k++) {
            V3 p = add3(driftcar_turn(f, driftcar_v[k].p), f->o, 1);
            if (mirror)
                p.z = -p.z;
            driftcar_p[k].iz = 1 / driftcar_see(p, &driftcar_p[k].x, &driftcar_p[k].y);
        }
        w->flip = mirror ? -flip : flip;
        for (int k = t0; k < t1; k++) {
            const driftcar_Tri *t = driftcar_t + k;
            driftcar_tri(w, t->part, m, driftcar_v + t->a, driftcar_v + t->b, driftcar_v + t->c, driftcar_p + t->a, driftcar_p + t->b, driftcar_p + t->c);
        }
    }
}
static void driftcar_wipe(driftcar_View *w) {
    for (int j = w->box[1]; j <= w->box[3]; j++)
        for (int i = w->box[0]; i <= w->box[2]; i++)
            w->g[(size_t)j * w->w + i].iz = 0;
    w->box[0] = w->w, w->box[1] = w->h, w->box[2] = w->box[3] = -1;
}

static float driftcar_line(float d, float w) { return sat(1.5f - fabsf(d) / w); }
#define INK(a, b, d, k) (c[0] = a, c[1] = b, c[2] = d, coat = k)
static void driftcar_light(const driftcar_G *g, float *out) {
    static const V3 key = {-.4826f, -.2011f, .8525f};
    const driftcar_Frame *f = g->group ? driftcar_wheel + g->group - 1 : &driftcar_body;
    V3 p = g->p, n = UNIT(driftcar_turn(f, g->n)), at = add3(driftcar_turn(f, p), f->o, 1), eye = UNIT(add3(driftcar_cam, at, -1));
    float c[3] = {.50f, .010f, .026f}, coat = 1, metal = 0, e[3] = {0}, u = g->u, v = g->v, ay = fabsf(p.y), gap = 0, occ = .42f + .58f * step3(.02f, .50f, at.z);
    switch (g->part) {
    case DRIFTCAR_WALL:
        if (u < 5) {
            if (v < 1.2f)
                INK(.025f, .026f, .030f, .5f);
            if (p.z > .150f && p.z < .345f && ay < .49f && u < 3) {
                float bar = .07f * sinf(p.z * 210);
                INK(.006f, .007f, .009f, .05f);
                if (p.z > .175f && p.z < .32f && ay < .42f)
                    INK(.42f + bar, .45f + bar, .50f + bar, .4f);
            } else if (p.z > .16f && p.z < .31f && ay > .57f && ay < .75f)
                INK(.006f, .007f, .009f, .05f);
            else if (v > 5.05f && v < 5.75f && ay < .27f && u < 2)
                INK(.008f, .009f, .011f, .15f);
            float a = (u - 2.75f) / 1.45f, b = (v - 6.9f - .25f * a) / (1.15f - .30f * a);
            if (fabsf(a) < 1 && fabsf(b) < 1) {
                float r0 = hypotf((u - 2.25f) * .55f, (v - 6.8f) * .62f), r1 = hypotf((u - 3.25f) * .55f, (v - 7.0f) * .70f), glow = expf(-sq(r0 / .30f)) + .75f * expf(-sq(r1 / .24f));
                INK(.05f, .055f, .065f, .8f);
                e[0] = .16f + 1.9f * glow, e[1] = .17f + 1.75f * glow, e[2] = .19f + 1.45f * glow;
            }
        } else if (u > 13) {
            if (v > 5.25f && v < 7.0f && u > 14.0f) {
                INK(.012f, .012f, .015f, .7f);
                if (u < 16.85f && u > 14.15f) {
                    float l = 1.15f + .75f * S.brake, hot = step3(.80f, .30f, fabsf(v - 6.1f)) * (.45f + .55f * S.brake);
                    e[0] = l, e[1] = (.05f + .56f * hot) * l, e[2] = (.09f + .60f * hot) * l;
                }
            } else if (p.z > .43f && p.z < .55f && ay < .20f && u > 16)
                INK(.30f, .30f, .28f, .2f);
            else if (p.z < .315f && ay < .62f && u > 15) {
                float fin = .03f * (fabsf(fmodf(ay + .06f, .16f) - .08f) < .015f);
                INK(.012f + fin, .012f + fin, .015f + fin, .25f);
            }
        } else {
            if (v < 1.6f)
                INK(.022f, .023f, .028f, .6f);
            if (v > 3)
                gap = fmaxf(driftcar_line(p.x - .60f - .10f * (p.z - .5f), .016f), driftcar_line(p.x + .52f, .016f));
            if (p.x > -.52f && p.x < .60f)
                gap = fmaxf(gap, driftcar_line(p.z - .285f, .016f));
            if (p.x > -.43f && p.x < -.27f && fabsf(p.z - .735f) < .022f)
                gap = .8f;
            if (p.x > 1.66f && p.x < 1.80f && fabsf(p.z - .50f) < .024f)
                e[0] = .55f, e[1] = .24f, e[2] = .03f;
        }
        if (u > 4 && u < 15)
            occ *= .35f + .65f * step3(.366f, .392f, hypotf(fabsf(p.x) - DRIFTCAR_AX, p.z - DRIFTCAR_WR));
        break;
    case DRIFTCAR_TOP:
        if (p.x > .3f) {
            float a = (ay - .235f) / .055f, b = (p.x - 1.16f - .5f * (ay - .235f)) / .17f;
            if (p.x < .93f - .30f * ay * ay && ay < .66f)
                INK(.016f, .017f, .021f, .25f);
            gap = p.x < 1.84f && p.x > .72f ? driftcar_line(ay - .615f + .05f * (p.x - .8f), .014f) : 0;
            if (fabsf(a) < 1 && fabsf(b) < 1)
                INK(.012f, .012f, .014f, .1f);
            occ *= .55f + .45f * step3(0, .14f, fmaxf(0, p.x - .86f) + fmaxf(0, ay - .66f) * 2);
        } else {
            gap = p.x < -1.42f && p.x > -2.13f ? driftcar_line(ay - .66f, .014f) : 0;
            occ *= .45f + .55f * step3(0, .16f, fmaxf(fmaxf(0, -1.48f - p.x), (ay - .70f) * 1.6f));
            occ *= 1 - .40f * step3(-1.95f, -2.05f, p.x) * step3(-2.32f, -2.24f, p.x) * (ay < .76f);
        }
        break;
    case DRIFTCAR_CABIN: {
        bool side = u > 3.28f && u < 7.45f;
        float t0 = side ? .10f + .20f * step3(6.2f, 7.45f, u) : .06f;
        if ((u < 2.72f || side || u > 8.75f) && v > t0 && v < .92f && !(side && u > 6.12f && u < 6.34f))
            INK(.010f, .014f, .020f, 1.75f), metal = -1;
        else if (v <= t0 || (side && v < .92f))
            INK(.010f, .011f, .013f, .3f);
        break;
    }
    case DRIFTCAR_WING: INK(.030f, .032f, .038f, .9f); break;
    case DRIFTCAR_MIRROR:
        if (p.x < .47f)
            INK(.02f, .025f, .03f, 1.4f);
        break;
    case DRIFTCAR_PIPE: INK(.16f, .17f, .19f, .9f), metal = .6f; break;
    case DRIFTCAR_TUB: INK(.004f, .004f, .005f, 0); break;
    case DRIFTCAR_TYRE: INK(.030f, .032f, .038f, .16f), occ = .6f + .4f * occ; break;
    case DRIFTCAR_RIM: INK(.70f, .73f, .80f, .9f), metal = 1, occ = .5f + .5f * occ; break;
    case DRIFTCAR_SPOKE: {
        float l = mixf(1, .50f, driftcar_blur[g->group - 1]);
        INK(.95f * l, .98f * l, 1.05f * l, .8f), metal = 1, occ = 1;
        if (u < .030f)
            INK(.05f, .05f, .06f, .5f);
        break;
    }
    case DRIFTCAR_DISC:
        occ = .55f, metal = .5f;
        if (u > .165f)
            INK(.008f, .008f, .010f, .05f);
        else
            INK(.17f, .17f, .18f, .5f);
        if (u > .095f && u < .180f && fabsf(driftcar_wrap(atan2f(p.z, p.x) - .35f * LG_PI)) < .60f)
            INK(.80f, .13f, .17f, .3f), metal = 0;
        break;
    }
    float nv = fmaxf(0, DOT(n, eye)), nl = fmaxf(0, DOT(n, key)), fill = .5f + .5f * n.z, fres = 1 - nv;
    V3 r = add3(add3((V3){0}, n, 2 * nv), eye, -1);
    fres = fres * fres * fres * sqrtf(fres + 1e-6f);
    float ba = r.x * .4356f + r.y * .90f, bb = r.x * -.6525f + r.y * .3158f - r.z * .6887f, wide = driftcar_soft, box = step3(.55f + .07f * wide, .55f - .07f * wide, fabsf(ba)) * (step3(.085f + .020f * wide * wide, .085f - .020f * wide, fabsf(bb + .02f)) + .55f * (2 - wide) * step3(.050f, .025f, fabsf(bb - .17f))) * step3(.2f, .5f, r.z), strip = expf(-sq((r.x * .30f + r.y * .86f + r.z * -.41f) / (.060f * wide))) * step3(-.05f, .35f, r.z) * (1.25f - .25f * wide), rim = expf(-sq((r.z - .10f) / (.085f * wide))), sky = step3(-.12f, .85f, r.z), floor0 = expf(-sq((r.z + .52f) / (.085f * wide))) * step3(.3f, -.4f, r.y);
    float env = (.040f + .15f * sky + 2.0f * box + 1.6f * strip + .65f * rim + .85f * floor0) * occ, k = coat * (metal > .4f ? .55f * metal : (metal < 0 ? .15f : .28f) + .72f * fres) * (1 - .8f * gap);
    float base = (.12f + .24f * fill + 1.30f * nl * nl * nl + .50f * fmaxf(0, n.z * .45f - n.y * .75f)) * occ * (1 - .85f * gap);
    if (metal < 0)
        env += .55f * sq(sky) * occ + .25f * step3(.5f, 1, v) * occ;
    base *= 1.22f, k *= 1.12f;
    out[0] = c[0] * base + env * k * .93f + e[0], out[1] = c[1] * base + env * k * .98f + e[1], out[2] = c[2] * base + env * k * 1.10f + e[2];
}
#undef INK

static bool driftcar_fits(float x, float y, float a) {
    float c = cosf(a), s = sinf(a), sx, sy;
    for (int k = 0; k < 8; k++) {
        float f = k & 1 ? .95f : -3.62f, l = k & 2 ? .95f : -.95f;
        driftcar_see((V3){x + c * f - s * l, y + s * f + c * l, k & 4 ? (k & 1 ? .7f : 1.2f) : 0}, &sx, &sy);
        if (sx < CW * 1.5f || sx > PW - CW * 1.5f || sy < PH * .035f || sy > PH - CH)
            return false;
    }
    return true;
}
static float driftcar_out(float x, float y, float a, float *px, float *py) {
    float c = cosf(a), s = sinf(a), sx, sy, l = 0, r = 0, t = 0, b = 0, k = 1 / driftcar_K;
    for (int n = 0; n < 8; n++) {
        float f = n & 1 ? .92f : -3.60f, o = n & 2 ? .92f : -.92f;
        driftcar_see((V3){x + c * f - s * o, y + s * f + c * o, n & 4 ? (n & 1 ? .7f : 1.2f) : 0}, &sx, &sy);
        l = fmaxf(l, CW - sx), r = fmaxf(r, sx - PW + CW), t = fmaxf(t, PH * .03f - sy), b = fmaxf(b, sy - PH + CH * .5f);
    }
    *px = (l - r) * k, *py = (b - t) * k / driftcar_sp;
    return fmaxf(fmaxf(l, r), fmaxf(t, b)) * k;
}
static void driftcar_goal(float bear) {
    float best = bear, gap = DRIFTCAR_GAP;
    for (int k = 0, fit = 0; k < 117 * 6 && !fit; k++) {
        float a = bear + (k % 117 & 1 ? 1 : -1) * S.way * ((k % 117 + 1) / 2) * .055f, g = DRIFTCAR_GAP + .33f * (k / 117);
        if (driftcar_fits(S.tx - cosf(a) * g, S.ty - sinf(a) * g, a))
            best = a, gap = g, fit = 1;
    }
    S.gap = gap, S.gx = S.tx - cosf(best) * gap, S.gy = S.ty - sinf(best) * gap;
}
static void driftcar_mark(float x0, float y0, float x1, float y1, float deep) {
    float ax, ay, bx, by, z = driftcar_see((V3){x0, y0, 0}, &ax, &ay), wide = .105f * driftcar_F / z;
    driftcar_see((V3){x1, y1, 0}, &bx, &by);
    if (!(fabsf(bx - ax) + fabsf(by - ay) < PH))
        return;
    float dx = bx - ax, dy = (by - ay) / driftcar_sp, in = 1 / (dx * dx + dy * dy + 1e-3f);
    int i0 = MAX(0, (int)((fminf(ax, bx) - wide * 1.4f) / CW)), i1 = MIN(GW - 1, (int)((fmaxf(ax, bx) + wide * 1.4f) / CW)), j0 = MAX(0, (int)((fminf(ay, by) - wide * 1.2f) / CH)), j1 = MIN(GH - 1, (int)((fmaxf(ay, by) + wide * 1.2f) / CH));
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float px = (i + .5f) * CW - ax, py = ((j + .5f) * CH - ay) / driftcar_sp, t = sat((px * dx + py * dy) * in), d = hypotf(px - t * dx, py - t * dy), *f = &field[5][j * GW + i];
            *f = fmaxf(*f, deep * step3(wide * 1.35f, wide * .55f, d));
        }
}
static float driftcar_dice(void) {
    static uint32_t n = 1;
    return rand1(n++ * 2654435761u);
}
static void driftcar_smoke(float x, float y, float z, float vx, float vy, float r, float a, float life) {
    driftcar_Puff *p = driftcar_puff + driftcar_next;
    driftcar_next = (driftcar_next + 1) % DRIFTCAR_PUFFS;
    float d = driftcar_dice() * tau, s = driftcar_dice() * .55f * sat(a * 5);
    *p = (driftcar_Puff){x + cosf(d) * r * .5f, y + sinf(d) * r * .5f, z, vx + cosf(d) * s, vy + sinf(d) * s, .25f + .45f * driftcar_dice(), r, 0, life * (.8f + .4f * driftcar_dice()), a, driftcar_dice() * 128};
}
static void driftcar_step(float dt) {
    const float L = 2 * DRIFTCAR_AX;
    float dx = S.tx - S.x, dy = S.ty - S.y, far = hypotf(dx, dy), bear = far > .05f ? atan2f(dy, dx) : S.a, err = driftcar_wrap(bear - S.a), moved = hypotf(S.tx - S.ox, S.ty - S.oy);
    bool stay = !S.go && far > 2.02f && far < S.gap + .72f && driftcar_fits(S.x, S.y, bear);
    if (!stay && (!S.go || moved > .004f || !S.set))
        S.go = S.set = true, S.ox = S.tx, S.oy = S.ty, driftcar_goal(bear);
    float ex = S.go ? S.gx - S.x : 0, ey = S.go ? S.gy - S.y : 0;
    if (S.donut > 0) {
        float x, y, m = driftcar_K * 3.75f;
        driftcar_see((V3){S.x, S.y, 0}, &x, &y);
        Point c = driftcar_ground(fminf(PW - m, fmaxf(m, x)), fminf(PH - m * .92f, fmaxf(m * .98f, y)));
        ex = c.x - S.x, ey = c.y - S.y;
    }
    float D = hypotf(ex, ey), head = D > 1e-4f ? atan2f(ey, ex) : bear, speed = hypotf(S.vx, S.vy), want = bear + driftcar_wrap(head - bear) * step3(2.2f, 4.5f, D) * (S.donut <= 0), turn = driftcar_wrap(want - S.a), face = cosf(head - S.a);
    if (fabsf(turn) > .75f && S.donut <= 0) {
        S.drift = fmaxf(S.drift, sat(fabsf(turn) / 1.5f));
        if (fabsf(turn) < 2.7f || S.side == 0)
            S.side = turn > 0 ? 1 : -1;
    }
    S.drift *= expf(-dt / .75f);
    turn = driftcar_wrap(want + S.side * .80f * S.drift * step3(.6f, 3.2f, D) * sat(speed / 5) - S.a);
    if (fabsf(turn) > 2.7f && S.side != 0)
        turn = S.side * fabsf(turn);
    float spin = driftcar_clamp(turn * 10, 8.0f);
    if (S.donut > 0) {
        S.turned += fabsf(S.w) * dt, S.donut += dt, spin = S.way * 7.6f;
        if (S.turned > S.need - .75f || S.donut > 2.4f)
            S.donut = 0, S.drift = 0, S.go = true, S.set = false;
    }
    float ox, oy, hx, hy, ux, uy, swing = S.a + driftcar_clamp(spin, 1) * .42f, now0 = driftcar_out(S.x, S.y, S.a, &ox, &oy), soon = driftcar_out(S.x + S.vx * .05f, S.y + S.vy * .05f, swing, &hx, &hy), late = driftcar_out(S.x + S.vx * .20f, S.y + S.vy * .20f, swing, &ux, &uy);
    float room = 1 - .90f * step3(0, .45f, fmaxf(soon, late)) * (fmaxf(soon, late) > now0 - .02f), away = S.donut > 0 ? 1 : step3(.05f, 1.3f, D);
    spin *= mixf(1, room, away), ox = (hx * 9 + ux * 5 + ox * 7) * away, oy = (hy * 9 + uy * 5 + oy * 7) * away;
    S.w += driftcar_clamp((spin - S.w) * (1 - expf(-dt * 36)), 95 * dt);
    float top = fminf(16.5f, fminf(8.5f * D, sqrtf(38 * D))), gate = S.donut > 0 ? .8f : mixf(.28f, 1, step3(-.15f, .75f, D < 2.4f ? fabsf(face) : fmaxf(face, fabsf(face) * (1 - room) * 1.2f)));
    float k = D > 1e-5f ? top * gate / D : 0, ax = (ex * k + ox - S.vx) * (1 - expf(-dt * 26)), ay = (ey * k + oy - S.vy) * (1 - expf(-dt * 26)), al = hypotf(ax, ay), cap = 28 * dt;
    if (al > cap)
        ax *= cap / al, ay *= cap / al;
    S.vx += ax, S.vy += ay, S.x += S.vx * dt, S.y += S.vy * dt, S.a = driftcar_wrap(S.a + S.w * dt);
    if (S.go && S.donut <= 0 && D < .10f && speed < .8f && fabsf(err) < .06f && driftcar_fits(S.x + S.vx * .05f, S.y + S.vy * .05f, bear))
        S.gx = S.x + S.vx * .04f, S.gy = S.y + S.vy * .04f;
    if (S.go && S.donut <= 0 && D < .012f && speed < .06f && fabsf(err) < .006f && fabsf(S.w) < .05f)
        S.go = false, S.vx = S.vy = 0;
    float c = cosf(S.a), s = sinf(S.a), fa = (ax * c + ay * s) / dt, la = (-ax * s + ay * c) / dt, fv = S.vx * c + S.vy * s, lv = -S.vx * s + S.vy * c;
    S.pv += ((-fa * .0024f - S.pitch) * 210 - S.pv * 17) * dt, S.pitch = driftcar_clamp(S.pitch + S.pv * dt, .060f);
    S.lv += ((driftcar_clamp(S.w * fmaxf(fabsf(fv), 2) * .0052f + la * .0010f, .095f) - S.lean) * 190 - S.lv * 15) * dt, S.lean = driftcar_clamp(S.lean + S.lv * dt, .11f);
    bool slow = fa * (fv >= 0 ? 1 : -1) < -5 && speed > .3f;
    S.brake += (slow - S.brake) * (1 - expf(-dt * (slow ? 30 : 9)));
    float full = S.donut > 0 ? -S.way * .60f : driftcar_clamp(driftcar_wrap(atan2f(S.ty - S.y, S.tx - S.x) - S.a), .66f);
    S.steer += (full - S.steer) * (1 - expf(-dt * 32));
    for (int n = 0; n < 2; n++) {
        float o = n ? .58f : -.58f, x = S.x + c * .72f - s * o, y = S.y + s * .72f + c * o, b = driftcar_clamp(driftcar_wrap(atan2f(S.ty - y, S.tx - x) - S.a), .95f) * (S.donut > 0 ? .25f : 1);
        S.lamp[n] += (b - S.lamp[n]) * (1 - expf(-dt * 38));
    }
    S.slip = fabsf(lv - S.w * L), S.front = fabsf(-S.vx * sinf(S.a + S.steer) + S.vy * cosf(S.a + S.steer));
    float burn = S.donut > 0 ? 1.25f : sat((S.slip - .22f) / 4.2f) + .45f * sat((fabsf(fa) - 14) / 16) * (speed < 8);
    S.burn = burn, S.spin[0] = fv / DRIFTCAR_WR, S.spin[1] = (fv + (burn > .15f ? 9 * burn : 0) * (fv < -.5f ? -1 : 1)) / DRIFTCAR_WR;
    float rx = S.x - c * L, ry = S.y - s * L;
    for (int n = 0; n < 4; n++) {
        driftcar_roll[n] += S.spin[n / 2] * dt * 5 / tau, driftcar_roll[n] -= floorf(driftcar_roll[n]);
        driftcar_blur[n] += (step3(10, 26, fabsf(S.spin[n / 2])) - driftcar_blur[n]) * (1 - expf(-dt * 20));
        float o = n & 1 ? .76f : -.76f, x = (n < 2 ? S.x : rx) - s * o, y = (n < 2 ? S.y : ry) + c * o, m = n < 2 ? sat((S.front - 1.6f) / 5) * .7f : sat(burn * 1.6f);
        if (m > .06f && hypotf(x - driftcar_was[n][0], y - driftcar_was[n][1]) < 1.2f)
            driftcar_mark(driftcar_was[n][0], driftcar_was[n][1], x, y, m * .95f);
        driftcar_was[n][0] = x, driftcar_was[n][1] = y;
    }
    float hot = sat(burn), rvx = S.vx + S.w * s * L, rvy = S.vy - S.w * c * L;
    for (S.puff += dt * (burn > .015f ? 14 + 122 * fminf(burn, 1.1f) : 0); S.puff > 1; S.puff -= 1) {
        float o = driftcar_dice() < .5f ? .76f : -.76f, b = driftcar_dice() * dt;
        driftcar_smoke(rx - s * o - rvx * b, ry + c * o - rvy * b, .10f, rvx * .22f - c * 1.6f * hot, rvy * .22f - s * 1.6f * hot, .15f + .10f * hot, .22f + .85f * hot, 1.5f + 1.1f * hot);
    }
    S.idle += dt;
    if ((S.still += dt) > .11f)
        S.still = 0, driftcar_smoke(S.x - c * 3.64f + s * .46f, S.y - s * 3.64f - c * .46f, .24f, S.vx * .5f - c * .75f, S.vy * .5f - s * .75f, .055f, .085f, .9f);
    for (int n = 0; n < DRIFTCAR_PUFFS; n++) {
        driftcar_Puff *p = driftcar_puff + n;
        if (p->life <= 0)
            continue;
        if ((p->age += dt) > p->life) {
            p->life = 0;
            continue;
        }
        float drag = expf(-dt * 2.4f);
        p->vx *= drag, p->vy *= drag, p->vz *= expf(-dt * .9f);
        p->x += p->vx * dt, p->y += p->vy * dt, p->z += p->vz * dt, p->r += dt * (.20f + .62f * sat(p->a * 2)) * expf(-p->age * .55f);
    }
    S.far = far, S.err = err;
}
static void driftcar_pilot(float dt) {
    Point g = driftcar_ground(mx, my);
    float v = hypotf(mx - S.lx, my - S.ly) / fmaxf(dt, .001f) / PH;
    S.tx = g.x, S.ty = g.y, S.lx = mx, S.ly = my;
    if (lg_flick(1e9f, 1.2f) && S.donut <= 0)
        S.wish = .75f;
    S.calm = v < .06f ? S.calm + dt : 0;
    if (S.wish > 0) {
        S.wish -= dt;
        if (S.calm > .05f || S.wish <= 0) {
            S.wish = 0;
            if (hypotf(mx - S.cx, my - S.cy) < PH * .11f) {
                float e = driftcar_wrap(atan2f(S.ty - S.y, S.tx - S.x) - S.a);
                S.way = e < 0 ? -1 : 1, S.need = tau + fabsf(e), S.turned = 0, S.donut = 1e-3f;
            }
        }
    } else if (S.calm > .12f)
        S.cx = mx, S.cy = my;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        driftcar_step(fminf(left, .0167f));
}
static void driftcar_pose(void) {
    float a = S.a, c = cosf(a), s = sinf(a), shake = .0016f * sinf(S.idle * 71) + .0010f * sinf(S.idle * 113), p = S.pitch, r = S.lean;
    V3 f = {c * cosf(p), s * cosf(p), -sinf(p)}, l = {-s, c, 0}, u = CROSS(f, l);
    driftcar_body.f = f, driftcar_body.l = add3(add3((V3){0}, l, cosf(r)), u, -sinf(r)), driftcar_body.u = add3(add3((V3){0}, u, cosf(r)), l, sinf(r));
    driftcar_body.o = add3(add3((V3){S.x, S.y, .18f + shake}, (V3){c, s, 0}, -DRIFTCAR_AX), driftcar_body.u, -.18f);
    for (int n = 0; n < 4; n++) {
        float side = n & 1 ? -1 : 1, b = a + (n < 2 ? S.steer : 0), cb = cosf(b), sb = sinf(b), lean = n < 2 ? .06f : .03f, ox = n < 2 ? 0 : -2 * DRIFTCAR_AX, oy = side * .765f;
        driftcar_wheel[n] = (driftcar_Frame){{cb, sb, 0}, {-sb * side, cb * side, lean}, {sb * side * lean, -cb * side * lean, 1}, {S.x + c * ox - s * oy, S.y + s * ox + c * oy, DRIFTCAR_WR}};
    }
    for (int k = 0; k < 2; k++) {
        float o = k ? .58f : -.58f, b = a + S.lamp[k];
        driftcar_beam[k].x = S.x + c * .72f - s * o, driftcar_beam[k].y = S.y + s * .72f + c * o, driftcar_beam[k].z = .52f;
        driftcar_beam[k].c = cosf(b), driftcar_beam[k].s = sinf(b), driftcar_beam[k].reach = fminf(7, fmaxf(2.4f, S.far - .4f)), driftcar_beam[k].face = -s;
        driftcar_tail[k].x = S.x - c * 3.46f - s * o * .95f, driftcar_tail[k].y = S.y - s * 3.46f + c * o * .95f, driftcar_tail[k].z = .76f;
        driftcar_tail[k].c = -c, driftcar_tail[k].s = -s, driftcar_tail[k].face = s;
    }
}
static float driftcar_cone(float x, float y) {
    float sum = 0;
    for (int k = 0; k < 2; k++) {
        float rx = x - driftcar_beam[k].x, ry = y - driftcar_beam[k].y, f = rx * driftcar_beam[k].c + ry * driftcar_beam[k].s;
        if (f < .02f || f > 11)
            continue;
        float q = fabsf(ry * driftcar_beam[k].c - rx * driftcar_beam[k].s) / (.10f + f * .30f);
        if (q > 1.35f)
            continue;
        float e = step3(1.35f, .15f, q);
        sum += 1.45f * e * e * ((f + .10f) / (f + .40f)) * step3(3.0f, .6f, f / driftcar_beam[k].reach) / (1 + .10f * f * f);
    }
    return sum;
}
static float driftcar_glow(float x, float y) {
    float sum = 0;
    for (int k = 0; k < 2; k++) {
        float rx = x - driftcar_tail[k].x, ry = y - driftcar_tail[k].y, r2 = rx * rx + ry * ry;
        if (r2 < 14)
            sum += step3(-.25f, .55f, (rx * driftcar_tail[k].c + ry * driftcar_tail[k].s) / sqrtf(r2 + .02f)) / (1 + 1.5f * r2) * step3(14, 5, r2);
    }
    return sum;
}
static void driftcar_mist(void) {
    const size_t n = (size_t)GW * GH;
    float *near = driftcar_fog, *away = driftcar_fog + n * 4;
    memset(driftcar_fog, 0, n * 8 * sizeof(float));
    for (int q = 0; q < DRIFTCAR_PUFFS; q++) {
        const driftcar_Puff *p = driftcar_puff + q;
        if (p->life <= 0)
            continue;
        float sx, sy, z = driftcar_see((V3){p->x, p->y, p->z}, &sx, &sy), k = driftcar_F / z, rx = p->r * k * 1.35f, ry = p->r * k * 1.05f, t = p->age / p->life, fade = p->a * step3(0, .06f, t) * step3(1, .25f, t) * fminf(1, .30f / p->r + .25f);
        if (fade < .004f)
            continue;
        float beam = driftcar_cone(p->x, p->y) * expf(-sq((p->z - .35f) / .8f)), glow = driftcar_glow(p->x, p->y) * (.8f + 1.6f * S.brake), iz = 1 / (z - p->r * .35f);
        float R = .33f + .85f * beam + .46f * glow, G = .35f + .80f * beam + .030f * glow, B = .41f + .66f * beam + .050f * glow, per = 20 / (rx + 20), ix = 1 / rx, iy = 1 / ry;
        int i0 = MAX(0, (int)((sx - rx) / CW)), i1 = MIN(GW - 1, (int)((sx + rx) / CW)), j0 = MAX(0, (int)((sy - ry) / CH)), j1 = MIN(GH - 1, (int)((sy + ry) / CH)), a = (int)p->seed, b = (int)(p->seed * 7);
        for (int j = j0; j <= j1; j++) {
            float v = ((j + .5f) * CH - sy) * iy;
            const float *row = driftcar_cloud[((int)((v + 2) * ry * per) + b) & 127];
            for (int i = i0; i <= i1; i++) {
                float u = ((i + .5f) * CW - sx) * ix, d = 1 - u * u - v * v;
                if (d <= 0)
                    continue;
                size_t e = (size_t)j * GW + i;
                float w = d * d * fade * row[((int)((u + 2) * rx * per) + a) & 127], *o = (field[6][e] > iz ? away : near) + e * 4, up = 1 - .34f * v - .16f * u;
                o[0] += w, o[1] += w * R * up, o[2] += w * G * up, o[3] += w * B * up;
            }
        }
    }
}
static void driftcar_motes(void) {
    for (int q = 0; q < 110; q++) {
        float a = rand1(q * 5 + 3), b = rand1(q * 5 + 4), t = lg_time * (.05f + .05f * rand1(q * 5 + 5)) + rand1(q * 5 + 6), life = t - floorf(t), f = .5f + 5.5f * a, o = (b - .5f) * (.5f + f * .5f), x, y;
        int n = (int)floorf(t), k = q & 1;
        f += .6f * (rand1(q * 91 + n * 17) - .5f), o += .35f * (life - .5f);
        V3 p = {driftcar_beam[k].x + driftcar_beam[k].c * f - driftcar_beam[k].s * o, driftcar_beam[k].y + driftcar_beam[k].s * f + driftcar_beam[k].c * o, .05f + .25f * rand1(q * 5 + 7) + .10f * life};
        float l = driftcar_cone(p.x, p.y) * 4 * life * (1 - life);
        driftcar_see(p, &x, &y);
        int i = (int)floorf(x / CW), j = (int)floorf(y / CH);
        if (l < .16f || i < 0 || j < 0 || i >= GW || j >= GH || field[6][j * GW + i] > 0)
            continue;
        l = fminf(1, .35f + .8f * l);
        cell(i, j, l > .75f ? '*' : '+', l, l * .95f, l * .80f);
    }
}
static void driftcar_road(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point g = driftcar_ground((i + .5f) * CW, (j + .5f) * CH);
            float a = fbm(g.x * .55f + 40, g.y * .55f + 40), b = fbm(g.x * 1.7f + 9, g.y * 1.7f + 70);
            field[0][k] = .82f + .38f * (b - .5f) + .34f * (grain[k] - .5f), field[1][k] = step3(.42f, .66f, a + .22f * (b - .5f));
            field[2][k] = .8f * step3(.085f, .045f, fabsf(g.y + .16f * g.x - 3.1f)) * (.45f + .55f * step3(.35f, .6f, fbm(g.x * 3 + 5, g.y * 3 + 90)));
            field[3][k] = g.x, field[4][k] = g.y, field[5][k] = field[6][k] = 0;
        }
}
static void driftcar_begin(void) {
    driftcar_sp = sinf(.84f), driftcar_cp = cosf(.84f), driftcar_K = fminf(PH * .1190f, PW * .0670f), driftcar_F = driftcar_K * driftcar_D, driftcar_soft = fminf(1.8f, fmaxf(1, 210 / driftcar_K));
    driftcar_cam = (V3){0, -driftcar_D * driftcar_cp, driftcar_D * driftcar_sp};
    size_t n = (size_t)GW * GH;
    free(driftcar_eye.g), free(driftcar_wet.g), free(driftcar_fog), free(driftcar_v), free(driftcar_t), free(driftcar_p);
    driftcar_eye = (driftcar_View){calloc(n * SX * SY, sizeof(driftcar_G)), GW * SX, GH * SY, {GW * SX, GH * SY, -1, -1}, (float)SX / CW, (float)SY / CH, 1};
    driftcar_wet = (driftcar_View){calloc(n, sizeof(driftcar_G)), GW, GH, {GW, GH, -1, -1}, 1.f / CW, 1.f / CH, 1};
    driftcar_fog = malloc(n * 8 * sizeof(float)), driftcar_v = malloc(DRIFTCAR_VERTS * sizeof *driftcar_v), driftcar_t = malloc(DRIFTCAR_TRIS * sizeof *driftcar_t), driftcar_p = malloc(DRIFTCAR_VERTS * sizeof *driftcar_p);
    if (!driftcar_eye.g || !driftcar_wet.g || !driftcar_fog || !driftcar_v || !driftcar_t || !driftcar_p)
        exit(1);
    for (int k = 0; k < (int)sizeof driftcar_set - 1; k++) {
        driftcar_ink[k][6] = 0;
        for (int z = 0; z < 6; z++) {
            int sum = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    sum += font[driftcar_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
            driftcar_ink[k][z] = .172f + .828f * sum / (16 * 255.f), driftcar_ink[k][6] += driftcar_ink[k][z] / 6;
        }
    }
    for (int k = 0; k < 16; k++) {
        int sum = 0, few = 0;
        for (int y = 0; y < CH; y++)
            for (int x = 0; x < CW; x++)
                sum += font[driftcar_even[k] - 32][y][x], few += font[driftcar_dust[k] - 32][y][x];
        driftcar_full[k] = .172f + .828f * sum / (CW * CH * 255.f), driftcar_thin[k] = .172f + .828f * few / (CW * CH * 255.f);
    }
    for (int j = 0; j < 128; j++)
        for (int i = 0; i < 128; i++)
            driftcar_cloud[j][i] = .25f + 1.5f * step3(.30f, .70f, fbm(abs(i - 64) * .094f + 3, abs(j - 64) * .094f + 3));
    driftcar_road(), driftcar_build();
    memset(&S, 0, sizeof S), memset(driftcar_puff, 0, sizeof driftcar_puff), memset(driftcar_roll, 0, sizeof driftcar_roll), memset(driftcar_blur, 0, sizeof driftcar_blur);
    Point g = driftcar_ground(mx, my), c = driftcar_ground(PW * .5f, PH * .55f);
    driftcar_next = 0, S.tx = g.x, S.ty = g.y, S.way = 1, S.cx = S.lx = mx, S.cy = S.ly = my;
    driftcar_goal(hypotf(g.x - c.x, g.y - c.y) > .5f ? atan2f(g.y - c.y, g.x - c.x) : .45f);
    S.x = S.gx, S.y = S.gy, S.a = atan2f(g.y - S.y, g.x - S.x), S.far = DRIFTCAR_GAP;
    for (int k = 0; k < 60; k++)
        driftcar_step(.0167f);
}
static void driftcar(bool first) {
    float dt = lg_clock(first);
    if (first)
        driftcar_begin();
    driftcar_pilot(dt), driftcar_pose();
    driftcar_wipe(&driftcar_eye), driftcar_wipe(&driftcar_wet);
    driftcar_draw(&driftcar_eye, false), driftcar_draw(&driftcar_wet, true);
    memset(field[6], 0, (size_t)GW * GH * sizeof(float));
    const int *box = driftcar_eye.box, wide = GW * SX, bx0 = box[0] / SX, by0 = box[1] / SY, bx1 = box[2] < 0 ? -1 : box[2] / SX, by1 = box[3] < 0 ? -1 : box[3] / SY;
    for (int j = by0; j <= by1; j++)
        for (int i = bx0; i <= bx1; i++) {
            float top = 0;
            int hit = 0;
            for (int z = 0; z < 6; z++) {
                float iz = driftcar_eye.g[(size_t)(j * SY + z / 2) * wide + i * SX + z % 2].iz;
                top = fmaxf(top, iz), hit += iz > 0;
            }
            field[6][j * GW + i] = hit > 2 ? top : 0;
        }
    driftcar_mist();
    float ca = cosf(S.a), sa = sinf(S.a), fade = dt / 12, spot[4][5], unit = 1 / driftcar_K;
    for (int k = 0; k < 4; k++) {
        V3 p = k < 2 ? (V3){driftcar_beam[k].x + ca * .12f, driftcar_beam[k].y + sa * .12f, -.52f} : (V3){driftcar_tail[k - 2].x - ca * .1f, driftcar_tail[k - 2].y - sa * .1f, -.76f};
        driftcar_see(p, &spot[k][0], &spot[k][1]);
        p.z = -p.z, driftcar_see(p, &spot[k][3], &spot[k][4]);
        spot[k][2] = step3(-.25f, .7f, k < 2 ? driftcar_beam[k].face : driftcar_tail[k - 2].face);
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, wx = field[3][k], wy = field[4][k], g = grain[k], wet = field[1][k], *mark = &field[5][k];
            *mark = fmaxf(0, *mark - fade);
            float vx = (x - PW * .5f) / PW, vy = (y - PH * .45f) / PH, vig = 1.06f - 1.15f * (vx * vx + vy * vy), m = fminf(1, *mark * 1.35f), alb = field[0][k] * (1 - .74f * m);
            float sheen = wet * (.030f + .045f * step3(.75f, .1f, y / PH)) * (1 - .5f * m), l = .100f * alb + field[2][k] * .060f * (1 - .6f * m);
            float fx = wx - S.x + ca * DRIFTCAR_AX, fy = wy - S.y + sa * DRIFTCAR_AX, px = fx * ca + fy * sa, py = fy * ca - fx * sa, dark = 0;
            if (fabsf(px) < 3.4f && fabsf(py) < 2) {
                float ox = .30f * ca + .16f * sa, oy = .16f * ca - .30f * sa, d = hypotf(fmaxf(0, fabsf(px + .05f) - 1.80f), fmaxf(0, fabsf(py) - .55f)), d2 = hypotf(fmaxf(0, fabsf(px + .05f - ox) - 1.75f), fmaxf(0, fabsf(py - oy) - .55f));
                dark = 1 - (1 - .93f * step3(.52f, .16f, d)) * (1 - .55f * step3(.75f, .10f, d2));
            }
            float cone = driftcar_cone(wx, wy) * (1 - .8f * dark), red = driftcar_glow(wx, wy) * (1 - .6f * dark) * (.55f + 1.5f * S.brake);
            float bright = cone * (.88f * alb + .30f * wet * (.6f + .8f * g)) * (1 + 1.1f * field[2][k]), r2 = (sq(x - mx) + sq(y - my)) * unit * unit, orb = r2 < 2 ? .035f * expf(-r2 * 3) : 0;
            float lit = l * vig * (1 - dark), wash = sheen * vig * (1 - dark);
            float R = lit * .82f + wash * .70f + bright + red * .34f * alb + orb, G = lit * .98f + wash * .95f + bright * .94f + red * .020f + orb * .8f, B = lit * 1.36f + wash * 1.45f + bright * .78f + red * .034f + orb * .5f;
            const driftcar_G *mir = driftcar_wet.g + k;
            if (mir->iz > 0) {
                float o[3], w = (.20f + .38f * wet) * (.75f + .5f * g);
                driftcar_light(mir, o);
                R += fminf(o[0], 1.2f) * w, G += fminf(o[1], 1.2f) * w, B += fminf(o[2], 1.2f) * w;
            }
            for (int q = 0; q < 4; q++) {
                float u = (x - spot[q][0]) * unit, v = (y - spot[q][1]) * unit;
                if (spot[q][2] < .02f || fabsf(u) > .5f || v < -1.0f || v > 2.4f)
                    continue;
                float s = expf(-sq(u / (.085f + .05f * fabsf(v)))) * expf(-sq(v / (v > 0 ? .85f : .45f))) * spot[q][2] * (.30f + .70f * wet) * (.55f + .9f * g);
                if (q < 2)
                    R += s * .60f, G += s * .56f, B += s * .46f;
                else
                    s *= .7f + 1.3f * S.brake, R += s * .50f, G += s * .04f, B += s * .055f;
            }
            float hr = 0, hg = 0, hb = 0;
            for (int q = 0; q < 4; q++) {
                float d = (sq(x - spot[q][3]) + sq(y - spot[q][4])) * unit * unit;
                if (d > 1.2f || spot[q][2] < .02f)
                    continue;
                d = (.16f * expf(-d * 6) + .30f * expf(-d * 60)) * spot[q][2];
                if (q < 2)
                    hr += d * 1.2f, hg += d * 1.1f, hb += d * .9f;
                else
                    d *= .55f + 1.4f * S.brake, hr += d * 1.1f, hg += d * .08f, hb += d * .12f;
            }
            const float *away = driftcar_fog + (size_t)GW * GH * 4 + (size_t)k * 4, *near = driftcar_fog + (size_t)k * 4;
            float c0[3] = {R, G, B}, s[6][3], lum[6], mean = 0, hi = 0, lo = 9, na = near[0] > .002f ? 1 - expf(-near[0]) : 0, ni = na > 0 ? na / near[0] : 0;
            int solid = 0;
            if (away[0] > .002f) {
                float a = 1 - expf(-away[0]), in = a / away[0];
                for (int q = 0; q < 3; q++)
                    c0[q] = c0[q] * (1 - a) + away[q + 1] * in;
            }
            c0[0] += hr, c0[1] += hg, c0[2] += hb;
            if (i >= bx0 && i <= bx1 && j >= by0 && j <= by1)
                for (int z = 0; z < 6; z++) {
                    const driftcar_G *q = driftcar_eye.g + (size_t)(j * SY + z / 2) * wide + i * SX + z % 2;
                    s[z][0] = c0[0], s[z][1] = c0[1], s[z][2] = c0[2];
                    if (q->iz <= 0)
                        continue;
                    driftcar_light(q, s[z]), solid++;
                    s[z][0] += hr, s[z][1] += hg, s[z][2] += hb;
                    if (i > 0 && i < GW - 1 && j > 0 && j < GH - 1) {
                        float over = fmaxf(fmaxf(q[-1].iz, q[1].iz), fmaxf(q[-wide].iz, q[wide].iz));
                        if (1 / q->iz - 1 / over > .16f)
                            s[z][0] *= .55f, s[z][1] *= .55f, s[z][2] *= .55f;
                    }
                }
            if (!solid) {
                for (int q = 0; q < 3; q++)
                    c0[q] = c0[q] * (1 - na) + near[q + 1] * ni;
                float w = (c0[0] * .32f + c0[1] * .52f + c0[2] * .16f) * .4f + .6f * fmaxf(c0[0], fmaxf(c0[1], c0[2])), d = .04f + .66f * sqrtf(sat(w * 1.15f)) + .10f * na + .07f * (g - .5f);
                int q = MAX(0, MIN(15, (int)(sat(d) * 14.9f + g * .95f)));
                float up = .62f / driftcar_thin[q];
                R = c0[0] * up, G = c0[1] * up, B = c0[2] * up;
                tone(&R, &G, &B);
                cell(i, j, driftcar_dust[q], R, G, B);
                continue;
            }
            float C[3] = {0}, up, top;
            for (int z = 0; z < 6; z++) {
                for (int q = 0; q < 3; q++)
                    s[z][q] = fminf(s[z][q], 1.8f) * (1 - na) + near[q + 1] * ni, C[q] += s[z][q] / 6;
                lum[z] = s[z][0] * .40f + s[z][1] * .45f + s[z][2] * .15f, mean += lum[z] / 6, hi = fmaxf(hi, lum[z]), lo = fminf(lo, lum[z]);
            }
            char ch;
            top = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f;
            if (solid == 6 && hi - lo < .30f * mean + .012f) {
                int q = MAX(1, MIN(15, (int)((.16f + .76f * sqrtf(sat(top * .95f))) * 14.9f + g * .6f)));
                ch = driftcar_even[q], up = .62f / driftcar_full[q];
            } else {
                float want = .28f + .42f * sqrtf(sat(.7f * top)), best = 1e9f, gain = 1, cap = 1.25f * mean / top;
                int pick = 1;
                for (int q = 1; q < (int)sizeof driftcar_set - 1; q++) {
                    float a = 0, b = 0, e = 0;
                    const float *ink = driftcar_ink[q];
                    for (int z = 0; z < 6; z++)
                        a += lum[z] * ink[z], b += ink[z] * ink[z];
                    float t = fminf(a / b, cap / .62f);
                    for (int z = 0; z < 6; z++)
                        e += sq(lum[z] - t * ink[z]);
                    e = e / (6 * mean * mean + 1e-4f) + .50f * sq(ink[6] - want);
                    if (e < best)
                        best = e, pick = q, gain = t;
                }
                ch = driftcar_set[pick], up = gain * .62f / (mean + 1e-4f);
            }
            R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, ch, R, G, B);
        }
    driftcar_motes();
}
#undef S
#undef SX
#undef SY
#undef DOT
#undef UNIT
#undef CROSS
#undef DRIFTCAR_VERTS
#undef DRIFTCAR_TRIS
#undef DRIFTCAR_PUFFS
#undef DRIFTCAR_AX
#undef DRIFTCAR_WR
#undef DRIFTCAR_GAP
