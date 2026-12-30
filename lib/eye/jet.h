#define U jet_u
#define DOT jet_dot
#define UNIT jet_unit
#define CROSS jet_cross
#define SUM jet_sum
#define TILT .60f
#define DEEP 36.f
#define VMAX 9000
#define TMAX 15000
#define TW 640
#define TH 232
#define NT 512
#define SHW 192
#define TRAIL 56
enum { JET_SKIN, JET_BELLY, JET_FIN, JET_GLASS, JET_PETAL, JET_HOT, JET_MOUTH, JET_LIP };
enum { JET_FIX, JET_SLAT, JET_FLAP = 3, JET_AIL = 5, JET_STAB = 7, JET_RUD = 9, JET_PARTS = 11 };
typedef struct {
    float z;
    V3 n, p;
    int mat;
} jet_G;
typedef struct {
    unsigned short a, b, c;
    unsigned char mat;
} jet_T;
typedef struct {
    float x, y, z;
} jet_O;
typedef struct {
    float x, y, vx, vy, k;
} jet_P;
static struct {
    float x, y, vx, vy, gx, gy, a, av, lag, flow, bank, bv, pitch, load, thr, act, spin, wish, hx, hy, t, err, ox, oy, going;
} jet_s;
static float jet_u, jet_ink[40][7], *jet_tex, *jet_cloud, *jet_shade, *jet_back, *jet_front, jet_kx, jet_ky, jet_ha[JET_PARTS];
static unsigned char *jet_mark;
static jet_G *jet_g;
static V3 jet_vp[VMAX], jet_vn[VMAX], jet_wn[VMAX], jet_wp[VMAX], jet_hp[JET_PARTS], jet_hd[JET_PARTS], jet_F, jet_R, jet_T3, jet_ls[4], jet_lp, jet_half, jet_eye, jet_moon, jet_sky, jet_sa, jet_sb;
static jet_O jet_o[VMAX], jet_so[VMAX];
static unsigned char jet_part[VMAX];
static jet_T jet_t[TMAX];
static int jet_nv, jet_nt, jet_q, jet_wide, jet_box[4];
static jet_P jet_trail[4][TRAIL], jet_flare[12][18];
static float jet_flit;
static const char jet_set[] = " .:-=+*#%&@'`,~^_/\\|!;";
static const float jet_wing[4][4] = {{1.90f, 6.2f, 14.55f, .36f}, {2.75f, 7.95f, 14.32f, .30f}, {6.35f, 11.25f, 13.15f, .13f}, {6.80f, 12.05f, 12.75f, .06f}};
static const float jet_tail[4][4] = {{1.70f, 14.7f, 17.9f, .20f}, {3.30f, 16.10f, 18.85f, .14f}, {4.30f, 17.0f, 18.10f, .09f}, {4.45f, 17.35f, 17.85f, .06f}};
static const float jet_vert[3][4] = {{0, 11.7f, 15.85f, .26f}, {2.75f, 14.1f, 15.75f, .11f}, {2.95f, 14.7f, 15.45f, .06f}};

static float jet_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 jet_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 jet_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(jet_dot(a, a) + 1e-16f)); }
static V3 jet_sum(V3 a, float x, V3 b, float y, V3 c, float z) { return (V3){a.x * x + b.x * y + c.x * z, a.y * x + b.y * y + c.y * z, a.z * x + b.z * y + c.z * z}; }
static float jet_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float jet_clamp(float x, float a, float b) { return fminf(b, fmaxf(a, x)); }
static float jet_to(float dt, float r) { return 1 - expf(-dt * r); }
static float jet_at(const float (*k)[2], int n, float s) {
    int i = 0;
    while (i < n - 2 && k[i + 1][0] < s)
        i++;
    const float *a = k[i], *b = k[i + 1], *p = k[MAX(0, i - 1)], *q = k[MIN(n - 1, i + 2)];
    float h = b[0] - a[0], t = sat((s - a[0]) / h), t2 = t * t, t3 = t2 * t, u = (b[1] - p[1]) / (b[0] - p[0]) * h, v = (q[1] - a[1]) / (q[0] - a[0]) * h;
    return a[1] * (2 * t3 - 3 * t2 + 1) + u * (t3 - 2 * t2 + t) + b[1] * (3 * t2 - 2 * t3) + v * (t3 - t2);
}
static float jet_nose(float s) {
    static const float k[8][2] = {{0, .015f}, {.5f, .23f}, {1.2f, .47f}, {2.2f, .74f}, {3.4f, .96f}, {5, 1.11f}, {6.5f, 1.14f}, {8.5f, 1.1f}};
    return jet_at(k, 8, s);
}
static float jet_top(float s, float y) {
    static const float t[8][2] = {{0, .015f}, {.5f, .15f}, {1.2f, .30f}, {2.2f, .46f}, {3.4f, .58f}, {5, .64f}, {6.5f, .62f}, {8.5f, .58f}};
    float v = sat(fabsf(y) / jet_nose(s));
    return -.12f + .17f * step3(0, 5, s) + jet_at(t, 8, s) * (1 - powf(v, 1.9f));
}
static float jet_low(float s, float y) {
    static const float t[8][2] = {{0, .015f}, {.5f, .16f}, {1.2f, .32f}, {2.2f, .50f}, {3.4f, .66f}, {5, .80f}, {6.5f, .86f}, {8.5f, .86f}};
    float v = sat(fabsf(y) / jet_nose(s));
    return -.12f + .17f * step3(0, 5, s) - jet_at(t, 8, s) * (1 - powf(v, 2.4f));
}
static float jet_girth(float s) {
    static const float k[6][2] = {{5.4f, 1.98f}, {7, 2.12f}, {10, 2.2f}, {13, 2.15f}, {15, 1.98f}, {16.3f, 1.74f}};
    return jet_at(k, 6, s);
}
static float jet_deck(float s, float y) {
    float w = jet_girth(s), v = sat(fabsf(y) / w), e = mixf(.32f, .02f, step3(12, 16.3f, s)), a = fabsf(y);
    float z = e + mixf(.26f, .16f, step3(11, 16.3f, s)) * (1 - v * v * v);
    z += .44f * expf(-sq(y / .48f)) * step3(5.8f, 7.4f, s) * step3(15.5f, 9.5f, s);
    z += mixf(.24f, .54f, step3(12.0f, 16.0f, s)) * expf(-sq(sq((a - 1.0f) / .62f))) * step3(8, 12, s);
    return z;
}
static float jet_keel(float s, float y) {
    float a = fabsf(y), z = -.86f + .42f * step3(12.5f, 16.3f, s) - .30f * expf(-sq(sq((a - 1.0f) / .60f))) * step3(9, 13, s);
    return z + .10f * step3(.2f, 0, a);
}

static void jet_tri3(int a, int b, int c, int mat) {
    if (jet_nt < TMAX)
        jet_t[jet_nt++] = (jet_T){a, b, c, mat};
}
static int jet_vertex(V3 p, V3 n, int part) {
    if (jet_nv >= VMAX)
        exit(1);
    jet_vp[jet_nv] = p, jet_vn[jet_nv] = n, jet_part[jet_nv] = part;
    return jet_nv++;
}
static void jet_sheet(const V3 *g, int r, int c, V3 o, V3 h, int mat, int part, float facet, float side) {
    static V3 q[2400], m[2400];
    bool way = DOT(h, h) > 0;
    h.y *= side, o.y *= side;
    for (int k = 0; k < r * c; k++)
        q[k] = g[k], q[k].y *= side;
    for (int i = 0; i < r; i++)
        for (int j = 0; j < c; j++) {
            V3 a = add3(q[MIN(i + 1, r - 1) * c + j], q[MAX(i - 1, 0) * c + j], -1), b = add3(q[i * c + MIN(j + 1, c - 1)], q[i * c + MAX(j - 1, 0)], -1), n = CROSS(a, b), p = q[i * c + j];
            if (DOT(n, n) < 1e-12f) {
                int e = i ? i - 1 : 1;
                b = add3(q[e * c + MIN(j + 1, c - 1)], q[e * c + MAX(j - 1, 0)], -1), n = CROSS(a, b);
            }
            V3 ref = way ? h : (V3){0, p.y - o.y, p.z - o.z};
            m[i * c + j] = add3((V3){0}, UNIT(n), DOT(n, ref) < 0 ? -1 : 1);
        }
    if (facet <= 0) {
        int base = jet_nv;
        for (int k = 0; k < r * c; k++)
            jet_vertex(q[k], m[k], part);
        for (int i = 0; i + 1 < r; i++)
            for (int j = 0; j + 1 < c; j++) {
                int a = base + i * c + j;
                jet_tri3(a, a + 1, a + c, mat), jet_tri3(a + 1, a + c + 1, a + c, mat);
            }
        return;
    }
    for (int i = 0; i + 1 < r; i++)
        for (int j = 0; j + 1 < c; j++) {
            int e[4] = {i * c + j, i * c + j + 1, i * c + c + j, i * c + c + j + 1}, v[4];
            V3 n = CROSS(add3(q[e[3]], q[e[0]], -1), add3(q[e[1]], q[e[2]], -1));
            n = add3((V3){0}, UNIT(n), DOT(n, m[e[0]]) < 0 ? -1 : 1);
            for (int k = 0; k < 4; k++)
                v[k] = jet_vertex(q[e[k]], UNIT(SUM(m[e[k]], 1 - facet, n, facet, n, 0)), part);
            jet_tri3(v[0], v[1], v[2], mat), jet_tri3(v[1], v[3], v[2], mat);
        }
}
static float jet_knot(const float (*k)[4], int n, float s, int f) {
    int i = 0;
    while (i < n - 2 && k[i + 1][0] < s)
        i++;
    return mixf(k[i][f], k[i + 1][f], (s - k[i][0]) / (k[i + 1][0] - k[i][0]));
}
static V3 jet_plan(const float (*k)[4], int n, V3 o, V3 e, float s, float c) {
    V3 p = add3(o, e, s);
    p.x = 9.2f - mixf(jet_knot(k, n, s, 1), jet_knot(k, n, s, 2), c);
    return p;
}
static void jet_foil(const float (*k)[4], int n, V3 o, V3 e, V3 m, float s0, float s1, float c0, float c1, int part, int mat) {
    float row[16];
    int r = 0, c = 9;
    row[r++] = s0;
    for (int i = 0; i < n; i++)
        if (k[i][0] > s0 + .02f && k[i][0] < s1 - .02f) {
            float a = row[r - 1];
            if (k[i][0] - a > 1)
                row[r++] = mixf(a, k[i][0], .5f);
            row[r++] = k[i][0];
        }
    if (s1 - row[r - 1] > 1)
        row[r] = mixf(row[r - 1], s1, .5f), r++;
    row[r++] = s1;
    V3 up[160], low[160], cap[18];
    for (int i = 0; i < r; i++)
        for (int j = 0; j < c; j++) {
            float v = mixf(c0, c1, j / (c - 1.f)), h = .5f * jet_knot(k, n, row[i], 3) * (v < .3f ? 1 - sq((.3f - v) / .3f) : 1 - sq((v - .3f) / .7f)) + .008f;
            V3 p = jet_plan(k, n, o, e, row[i], v);
            up[i * c + j] = add3(p, m, h), low[i * c + j] = add3(p, m, -h);
        }
    for (int j = 0; j < c; j++)
        cap[j] = up[(r - 1) * c + j], cap[c + j] = low[(r - 1) * c + j];
    for (int k0 = 0; k0 < 2; k0++) {
        float side = k0 ? 1 : -1;
        int b = part ? part + k0 : 0;
        jet_sheet(up, r, c, o, m, mat, b, 0, side), jet_sheet(low, r, c, o, add3((V3){0}, m, -1), mat == JET_SKIN ? JET_BELLY : mat, b, 0, side), jet_sheet(cap, 2, c, o, e, mat, b, 0, side);
        if (part) {
            float hinge = part == JET_SLAT ? c1 : part == JET_STAB ? .55f : c0;
            V3 a = jet_plan(k, n, o, e, s0, hinge), d = jet_plan(k, n, o, e, part == JET_STAB ? s0 + .01f : s1, hinge);
            if (part == JET_STAB)
                d = add3(a, e, 1);
            a.y *= side, d.y *= side, d = UNIT(add3(d, a, -1));
            if (part == JET_RUD ? d.z < 0 : d.y < 0)
                d = add3((V3){0}, d, -1);
            jet_hp[b] = a, jet_hd[b] = d;
        }
    }
}
static void jet_mesh(void) {
    static V3 g[2400], h[2400];
    const V3 up = {0, 0, 1}, down = {0, 0, -1}, none = {0};
    jet_nv = jet_nt = 0;
    int r = 25, c = 17;
    for (int i = 0; i < r; i++)
        for (int j = 0; j < c; j++) {
            float s = 8.3f * powf(i / (r - 1.f), 1.4f), v = sinf((j / (c - 1.f) * 2 - 1) * LG_PI * .5f), y = jet_nose(s) * v;
            g[i * c + j] = (V3){9.2f - s, y, jet_top(s, y)}, h[i * c + j] = (V3){9.2f - s, y, jet_low(s, y)};
        }
    jet_sheet(g, r, c, none, up, JET_SKIN, 0, 0, 1), jet_sheet(h, r, c, none, down, JET_BELLY, 0, 0, 1);
    r = 27, c = 33;
    for (int i = 0; i < r; i++)
        for (int j = 0; j < c; j++) {
            float v = j / (c - 1.f) * 2 - 1, a = fabsf(v), f = 5.55f + 1.0f * step3(.45f, 1, a), s = mixf(f, 16.3f, i / (r - 1.f)), y = jet_girth(s) * v, yb;
            g[i * c + j] = (V3){9.2f - s, y, jet_deck(s, y)};
            s = mixf(5.0f, 16.3f, i / (r - 1.f)), yb = jet_girth(s) * v * .84f;
            h[i * c + j] = (V3){9.2f - s, yb, jet_keel(s, yb)};
        }
    jet_sheet(g, r, c, none, up, JET_SKIN, 0, 0, 1), jet_sheet(h, r, c, none, down, JET_BELLY, 0, 0, 1);
    V3 w[2 * 40];
    for (int k = -1; k < 2; k += 2) {
        for (int i = 0; i < r; i++) {
            float s = mixf(6.55f, 16.3f, i / (r - 1.f)), y = jet_girth(s);
            w[i * 2] = (V3){9.2f - s, y, jet_deck(s, y)}, w[i * 2 + 1] = (V3){9.2f - s, y * .84f, jet_keel(s, y * .84f)};
        }
        jet_sheet(w, r, 2, none, (V3){0, 1, -.2f}, JET_BELLY, 0, 0, k);
        for (int i = 0; i < 6; i++) {
            float s = mixf(5.0f, 6.6f, i / 5.f), y = jet_girth(s), z = jet_keel(s, y * .84f);
            w[i * 2] = (V3){9.2f - s, mixf(y * .84f, y, i / 5.f), mixf(z, jet_deck(s, y), i / 5.f)}, w[i * 2 + 1] = (V3){9.2f - s, y * .84f, z};
        }
        jet_sheet(w, 6, 2, none, (V3){0, 1, -.2f}, JET_LIP, 0, 0, k);
        for (int i = 0; i < 6; i++)
            for (int j = 0; j < 6; j++) {
                float s = mixf(5.0f, 7.4f, i / 5.f), y = mixf(1.0f, jet_girth(s) * (i < 5 ? .90f : .9f), j / 5.f);
                g[i * 6 + j] = (V3){9.2f - s, y, -.52f + .3f * i / 5};
            }
        jet_sheet(g, 6, 6, none, up, JET_MOUTH, 0, 0, k);
        for (int i = 0; i < 2; i++)
            for (int j = 0; j < 9; j++) {
                float a = mixf(.52f, 1, j / 8.f), f = 5.55f + 1.0f * step3(.45f, 1, a) - .10f + .16f * i, y = jet_girth(f) * a;
                g[i * 9 + j] = (V3){9.2f - f, y, jet_deck(f, y) + .02f};
            }
        jet_sheet(g, 2, 9, none, up, JET_LIP, 0, 0, k);
    }
    V3 e = {0, 1, -.055f}, m = UNIT((V3){0, .055f, 1}), o = {0, 0, .24f};
    jet_foil(jet_wing, 4, o, e, m, 1.9f, 6.8f, .135f, .73f, 0, JET_SKIN);
    jet_foil(jet_wing, 4, o, e, m, 1.9f, 2.75f, 0, .135f, 0, JET_SKIN);
    jet_foil(jet_wing, 4, o, e, m, 2.80f, 6.32f, 0, .12f, JET_SLAT, JET_SKIN);
    jet_foil(jet_wing, 4, o, e, m, 6.38f, 6.8f, 0, .135f, 0, JET_SKIN);
    jet_foil(jet_wing, 4, o, e, m, 1.95f, 4.25f, .75f, 1, JET_FLAP, JET_SKIN);
    jet_foil(jet_wing, 4, o, e, m, 4.34f, 6.22f, .75f, 1, JET_AIL, JET_SKIN);
    jet_foil(jet_wing, 4, o, e, m, 6.30f, 6.8f, .73f, 1, 0, JET_SKIN);
    jet_foil(jet_tail, 4, (V3){0, 0, .02f}, (V3){0, 1, 0}, up, 1.70f, 4.45f, 0, 1, JET_STAB, JET_SKIN);
    V3 fe = {0, sinf(.48f), cosf(.48f)}, fm = {0, cosf(.48f), -sinf(.48f)}, fo = {0, 1.78f, .16f};
    jet_foil(jet_vert, 3, fo, fe, fm, 0, 2.95f, 0, .70f, 0, JET_FIN);
    jet_foil(jet_vert, 3, fo, fe, fm, .30f, 2.6f, .72f, 1, JET_RUD, JET_FIN);
    jet_foil(jet_vert, 3, fo, fe, fm, 0, .26f, .70f, 1, 0, JET_FIN);
    static const float cw[9][2] = {{2.75f, .03f}, {3.2f, .30f}, {3.8f, .52f}, {4.6f, .66f}, {5.5f, .67f}, {6.3f, .57f}, {7.1f, .40f}, {7.7f, .24f}, {8, .2f}}, ch[9][2] = {{2.75f, .02f}, {3.2f, .36f}, {3.8f, .72f}, {4.6f, 1.0f}, {5.5f, 1.0f}, {6.3f, .80f}, {7.1f, .56f}, {7.7f, .5f}, {8, .46f}};
    r = 10, c = 9;
    for (int i = 0; i < r; i++)
        for (int j = 0; j < c; j++) {
            float s = 2.75f + 4.6f * i / (r - 1), a = (j / (c - 1.f) - .5f) * LG_PI;
            g[i * c + j] = (V3){9.2f - s, jet_at(cw, 9, s) * sinf(a), .40f + jet_at(ch, 9, s) * cosf(a)};
        }
    jet_sheet(g, r, c, (V3){0, 0, .3f}, none, JET_GLASS, 0, .62f, 1);
    static const float nz[9][2] = {{15.0f, .74f}, {15.8f, .86f}, {16.35f, .88f}, {16.42f, .80f}, {16.9f, .79f}, {17.4f, .72f}, {17.85f, .62f}, {17.85f, .53f}, {16.6f, .46f}};
    for (int k = -1; k < 2; k += 2) {
        c = 25;
        for (int i = 0; i < 9; i++)
            for (int j = 0; j < c; j++) {
                float a = j * tau / (c - 1), q = nz[i][1];
                (i < 7 ? g : h)[(i < 7 ? i : i - 7) * c + j] = (V3){9.2f - nz[i][0], 1.02f + q * sinf(a), q * cosf(a)};
            }
        jet_sheet(g, 7, c, (V3){0, 1, 0}, none, JET_PETAL, 0, 0, k);
        for (int j = 0; j < c; j++)
            h[2 * c + j] = (V3){9.2f - 16.6f, 1, 0}, w[j] = g[6 * c + j], w[c + j] = h[j];
        jet_sheet(w, 2, c, (V3){0, 1, 0}, (V3){-1, 0, 0}, JET_LIP, 0, 0, k);
        jet_sheet(h, 3, c, none, (V3){-1, 0, 0}, JET_HOT, 0, 0, k);
    }
    for (int i = 0; i < 6; i++)
        for (int j = 0; j < 9; j++) {
            float s = mixf(15.6f, 18.4f, i / 5.f), a = j * tau / 8, q = mixf(.34f, .10f, i / 5.f);
            g[i * 9 + j] = (V3){9.2f - s, q * sinf(a), .06f + q * .8f * cosf(a)};
        }
    jet_sheet(g, 6, 9, (V3){0, 0, .06f}, none, JET_SKIN, 0, .5f, 1);
}
static float jet_seg(float x, float y, float a, float b, float c, float d) {
    float u = c - a, v = d - b, t = sat(((x - a) * u + (y - b) * v) / (u * u + v * v + 1e-9f));
    return hypotf(x - a - u * t, y - b - v * t);
}
static float jet_saw(float x, float y, float at, float y0, float y1, float n) {
    if (y < y0 || y > y1)
        return 9;
    float f = (y - y0) / (y1 - y0) * n, d = fabsf(f - floorf(f) - .5f) * 2;
    return fabsf(x - at - .26f * (d - .5f)) * .72f;
}
static void jet_paint(void) {
    static const float top[][4] = {{8.1f, 0, 8.1f, 2.1f}, {12.4f, .3f, 12.4f, 2.0f}, {14.4f, .3f, 14.4f, 1.9f}, {8.1f, .62f, 15.4f, .46f}, {10.1f, 1.45f, 15.8f, 1.40f}, {14.4f, .3f, 14.4f, 1.9f}};
    static const float low[][4] = {{8.3f, 0, 12.6f, 0}, {8.3f, .0f, 8.3f, .9f}, {12.6f, 0, 12.6f, .9f}, {8.3f, .9f, 12.6f, .9f}, {7.0f, 1.2f, 7.0f, 1.8f}, {14.2f, .2f, 14.2f, 1.8f}, {3.0f, 0, 5.2f, 0}, {3.0f, .35f, 5.2f, .35f}, {9.4f, 1.1f, 11.6f, 1.1f}, {9.4f, 1.6f, 11.6f, 1.6f}};
    for (int l = 0; l < 3; l++)
        for (int j = 0; j < TH; j++)
            for (int i = 0; i < TW; i++) {
                float s = (i + .5f) / 32, y = (j + .5f) / 32, d = 9, tone0 = 1, pale = 0;
                float blot = step3(.44f, .54f, fbm(s * .42f + l * 9 + 5, y * .55f + 7)), fine = noise(s * 3 + 40, y * 3 + l * 20) - .5f;
                tone0 = mixf(.80f, 1.10f, blot) * (1 + .10f * fine);
                if (l < 2) {
                    bool wing = y > jet_girth(jet_clamp(s, 5.4f, 16.3f)) - .02f && s > 6 && s < 14.7f && y < 6.8f, tail = y > 1.72f && s > 14.6f;
                    const float(*k)[4] = tail ? jet_tail : jet_wing;
                    if (wing || tail) {
                        float yy = jet_clamp(y, k[0][0], k[3][0]), le = jet_knot(k, 4, yy, 1), te = jet_knot(k, 4, yy, 2), c = (s - le) / (te - le), a = (s - le) * .70f, b = (te - s) * .95f, e = fminf(fminf(a, b), k[3][0] - y);
                        pale = step3(.24f, .15f, e);
                        d = fminf(d, fabsf(e - .27f) * 1.2f);
                        if (wing) {
                            d = fminf(d, fminf(fabsf(c - .13f), fabsf(c - .74f)) * (te - le) * .75f);
                            if (c > .13f && c < .74f)
                                d = fminf(d, fminf(fabsf(y - 4.3f), fabsf(c - .43f) * (te - le) * .75f));
                            if (c > .74f)
                                d = fminf(d, fabsf(y - 4.3f));
                            tone0 *= (.66f + .16f * rand1((int)(c * 2.3f) * 7 + (y > 4.3f) + 31)) * (1 - .55f * expf(-fmaxf(0, y - jet_girth(jet_clamp(s, 5.4f, 16.3f))) / .30f));
                        } else
                            d = fminf(d, fabsf(hypotf(s - 16.5f, y - 1.9f) - .42f));
                    } else {
                        const float(*g)[4] = l ? low : top;
                        int n = l ? 10 : 6;
                        for (int q = 0; q < n; q++)
                            d = fminf(d, jet_seg(s, y, g[q][0], g[q][1], g[q][2], g[q][3]));
                        d = fminf(d, jet_saw(s, y, 1.85f, 0, .8f, 2));
                        if (!l) {
                            
                            float e = hypotf((s - 5.0f) / 2.45f, y / .80f);
                            d = fminf(d, fabsf(e - 1) * .75f);
                            tone0 *= .94f + .12f * rand1((int)((s - .1f) / 2.1f) * 5 + (y > .55f) + (y > 1.45f));
                        }
                        tone0 *= s < 1.85f ? .84f : 1.14f;
                        if (!l && s > 7.4f && s < 15.6f)
                            pale = .55f * step3(.26f, .12f, jet_girth(s) - y);
                        if (s < 8.4f)
                            pale = step3(.12f, .06f, jet_nose(s) - y) * (s < 6) * .8f;
                    }
                } else {
                    float yy = fminf(y, 2.95f), le = jet_knot(jet_vert, 3, yy, 1), te = jet_knot(jet_vert, 3, yy, 2), c = (s - le) / (te - le), e = fminf(fminf((s - le) * .74f, te - s), 2.95f - y);
                    pale = step3(.22f, .14f, e), d = fminf(fabsf(e - .25f) * 1.2f, fabsf(c - .71f) * (te - le));
                    if (c < .71f)
                        d = fminf(d, fminf(fabsf(y - .95f), fabsf(y - 1.95f)));
                }
                float line = step3(.105f, .050f, d);
                jet_tex[(l * TH + j) * TW + i] = mixf(tone0, 1.75f, pale) * (1 - .72f * line);
            }
}
static float jet_knob(int i, int j, float u, float v) {
    float a = lattice(i, j) * tau;
    return cosf(a) * u + sinf(a) * v;
}
static float jet_tile(float x, float y, int p) {
    int i = floorf(x), j = floorf(y), a = i % p + p * 7, b = j % p, c = (i + 1) % p + p * 7, d = (j + 1) % p;
    float u = x - i, v = y - j, s = u * u * (3 - 2 * u), t = v * v * (3 - 2 * v);
    return mixf(mixf(jet_knob(a, b, u, v), jet_knob(c, b, u - 1, v), s), mixf(jet_knob(a, d, u, v - 1), jet_knob(c, d, u - 1, v - 1), s), t);
}
static void jet_weather(void) {
    for (int j = 0; j < NT; j++)
        for (int i = 0; i < NT; i++) {
            float x = i / (float)NT, y = j / (float)NT, u = x + jet_tile(x * 3, y * 3, 3) * .30f + 2, v = y + jet_tile(x * 5, y * 5, 5) * .22f + 2, t = 0, a = .8f;
            for (int o = 0, p = 5; o < 5; o++, p *= 2, a *= .52f)
                t += a * jet_tile(u * p, v * p, p);
            jet_cloud[j * NT + i] = .5f + t * .75f;
        }
}
static float jet_mist(float x, float y) {
    x = (x - floorf(x)) * NT, y = (y - floorf(y)) * NT;
    int i = (int)x & (NT - 1), j = (int)y & (NT - 1), a = (i + 1) & (NT - 1), b = (j + 1) & (NT - 1);
    float u = x - floorf(x), v = y - floorf(y);
    return mixf(mixf(jet_cloud[j * NT + i], jet_cloud[j * NT + a], u), mixf(jet_cloud[b * NT + i], jet_cloud[b * NT + a], u), v);
}

static void jet_pose(float a, float bank, float pitch, V3 *f, V3 *r, V3 *u) {
    float s = sinf(a), th = .37f - .15f * s + pitch, c = cosf(th);
    const V3 w = {0, -sinf(TILT), cosf(TILT)};
    *f = (V3){cosf(a) * c, s * c, -sinf(th)};
    V3 u0 = UNIT(add3(w, *f, -DOT(w, *f))), r0 = CROSS(u0, *f);
    *u = SUM(u0, cosf(bank), r0, sinf(bank), r0, 0), *r = SUM(r0, cosf(bank), u0, -sinf(bank), u0, 0);
}
static jet_O jet_see(V3 q, float x, float y) {
    float k = U / (1 - q.z / DEEP);
    return (jet_O){x + q.x * k, y + q.y * k, q.z};
}
static jet_O jet_spot(V3 p) { return jet_see(SUM(jet_F, p.x, jet_R, p.y, jet_T3, p.z), jet_s.x, jet_s.y); }
static float jet_reach(float a) {
    V3 f, r, u;
    jet_pose(a, 0, 0, &f, &r, &u);
    float c = hypotf(f.x, f.y);
    return 9.2f * c / (1 - 9.2f * f.z / DEEP) * U + fmaxf(1.7f * U, PH * .055f);
}
static void jet_bounds(float a, float x, float y, float *o) {
    static const V3 mark[] = {{9.2f, 0, 0}, {-2.9f, 6.8f, -.1f}, {-2.9f, -6.8f, -.1f}, {-9.6f, 3.3f, 0}, {-9.6f, -3.3f, 0}, {-8.6f, 4.4f, 0}, {-8.6f, -4.4f, 0}, {-6, 3.1f, 2.75f}, {-6, -3.1f, 2.75f}, {-11.6f, 1.3f, 0}, {-11.6f, -1.3f, 0}};
    V3 f, r, u;
    float edge = .45f * U;
    o[0] = o[1] = o[2] = o[3] = -1e9f;
    jet_pose(a, 0, 0, &f, &r, &u);
    for (int k = 0; k < 11; k++) {
        jet_O q = jet_see(SUM(f, mark[k].x, r, mark[k].y, u, mark[k].z), x, y);
        o[0] = fmaxf(o[0], edge - q.x), o[1] = fmaxf(o[1], q.x - PW + edge), o[2] = fmaxf(o[2], PH * .05f - q.y), o[3] = fmaxf(o[3], q.y - PH + edge);
    }
}
static float jet_miss(float a, float *px, float *py) {
    float d = jet_reach(a), o[4];
    *px = mx - cosf(a) * d, *py = my - sinf(a) * d;
    jet_bounds(a, *px, *py, o);
    return fmaxf(0, fmaxf(fmaxf(o[0], o[1]), fmaxf(o[2], o[3])));
}
static float jet_seek(float a, float *px, float *py) {
    float x, y, low = jet_miss(a, px, py), best = a;
    if (low <= 0)
        return a;
    for (int k = 1; k <= 36; k++)
        for (int s = -1; s < 2; s += 2) {
            float b = a + s * k * .0873f, m = jet_miss(b, &x, &y);
            if (m > 0) {
                if (m < low - 1)
                    low = m, best = b;
                continue;
            }
            float in = b, out = b - s * .0873f;
            for (int q = 0; q < 12; q++) {
                float c = (in + out) * .5f;
                if (jet_miss(c, &x, &y) > 0)
                    out = c;
                else
                    in = c;
            }
            jet_miss(in, px, py);
            return in;
        }
    jet_miss(best, px, py);
    return best;
}
static void jet_step(float dt) {
    float dx = mx - jet_s.x, dy = my - jet_s.y, far = hypotf(dx, dy), b = far > .3f * U ? atan2f(dy, dx) : jet_s.a, gx1, gy1;
    jet_s.t += dt;
    jet_seek(b, &gx1, &gy1);
    float over[4];
    jet_bounds(jet_s.a, gx1, gy1, over);
    const float slack = .4f * U;
    gx1 += fmaxf(0, over[0] - slack) - fmaxf(0, over[1] - slack), gy1 += fmaxf(0, over[2] - slack) - fmaxf(0, over[3] - slack);
    jet_s.gx += (gx1 - jet_s.gx) * jet_to(dt, 22), jet_s.gy += (gy1 - jet_s.gy) * jet_to(dt, 22);
    const float w = 6.3f;
    float ax = (jet_s.gx - jet_s.x) * w * w - 2 * w * jet_s.vx, ay = (jet_s.gy - jet_s.y) * w * w - 2 * w * jet_s.vy;
    jet_s.vx += ax * dt, jet_s.vy += ay * dt, jet_s.x += jet_s.vx * dt, jet_s.y += jet_s.vy * dt;
    dx = mx - jet_s.x, dy = my - jet_s.y, b = hypotf(dx, dy) > .3f * U ? atan2f(dy, dx) : jet_s.a;
    float e = jet_wrap(b - jet_s.a);
    jet_s.av += (jet_clamp(e * 20, -15, 15) - jet_s.av) * jet_to(dt, 62);
    jet_s.a = jet_wrap(jet_s.a + jet_s.av * dt), jet_s.err = jet_wrap(b - jet_s.a);
    float c = cosf(jet_s.a), s = sinf(jet_s.a), run = (jet_s.vx * c + jet_s.vy * s) / U, push = (ax * c + ay * s) / U, slip = (ay * c - ax * s) / U;
    jet_s.lag = jet_wrap(jet_s.lag + jet_wrap(jet_s.a - jet_s.lag) * jet_to(dt, 3.2f));
    jet_s.flow = jet_wrap(jet_s.flow + jet_wrap(jet_s.a - jet_s.flow) * jet_to(dt, 5));
    float want = 1.30f * tanhf(1.9f * jet_wrap(jet_s.a - jet_s.lag) + slip * .0022f);
    V3 f, r, u;
    jet_pose(jet_s.a, 0, 0, &f, &r, &u);
    float flat = atan2f(r.z, u.z);
    want = jet_clamp(want, flat - .98f, flat + .98f);
    jet_s.bv += ((want - jet_s.bank) * 15 * 15 - 2 * .78f * 15 * jet_s.bv) * dt, jet_s.bank += jet_s.bv * dt;
    jet_s.pitch += (-.13f * tanhf(push * .006f) - .12f * fabsf(jet_s.bank) - jet_s.pitch) * jet_to(dt, 7);
    jet_s.load += (sat(fabsf(jet_s.bank) * .95f - .12f) - jet_s.load) * jet_to(dt, 12);
    float thr = jet_clamp(.62f + .55f * tanhf(push * .012f) + .45f * sat(run / 22), .22f, 1.35f);
    jet_s.thr += (thr - jet_s.thr) * jet_to(dt, thr > jet_s.thr ? 14 : 4.5f);
    jet_s.going += (sat(hypotf(jet_s.vx, jet_s.vy) / U / 30) - jet_s.going) * jet_to(dt, 5);
    float fc = cosf(jet_s.flow), fs = sinf(jet_s.flow), v = (1 + .8f * jet_s.going) * dt;
    jet_s.ox += fc * v, jet_s.oy += fs * v;

    if (jet_s.wish <= 0 && energy < .2f)
        jet_s.hx = mx, jet_s.hy = my;
    if (jet_s.wish > 0 && (jet_s.wish -= dt, energy < .32f)) {
        jet_s.wish = 0;
        if (jet_s.act < 0 && hypotf(mx - jet_s.hx, my - jet_s.hy) < PW * .055f)
            jet_s.act = 0, jet_s.spin = jet_s.spin > 0 ? -1 : 1, jet_flit = 0, memset(jet_flare, 0, sizeof jet_flare);
    }
    if (jet_s.act >= 0 && (jet_s.act += dt) > 2.6f)
        jet_s.act = -1;
    float roll = jet_s.act < 0 ? 0 : step3(0, .92f, jet_s.act) * tau * jet_s.spin;
    jet_pose(jet_s.a, jet_s.bank + roll, jet_s.pitch, &jet_F, &jet_R, &jet_T3);

    static const V3 tip[4] = {{-3.2f, 6.8f, -.12f}, {-3.2f, -6.8f, -.12f}, {2.6f, 2.2f, .3f}, {2.6f, -2.2f, .3f}};
    float back = 27 * U, rolling = jet_s.act >= 0 && jet_s.act < .92f ? sinf(jet_s.act / .92f * LG_PI) : 0;
    for (int k = 0; k < 4; k++) {
        memmove(jet_trail[k] + 1, jet_trail[k], (TRAIL - 1) * sizeof(jet_P));
        for (int i = 1; i < TRAIL; i++)
            jet_trail[k][i].x += jet_trail[k][i].vx * dt, jet_trail[k][i].y += jet_trail[k][i].vy * dt;
        jet_O o = jet_spot(tip[k]);
        float wet = fmaxf(step3(.22f, .75f, jet_s.load), rolling * (k < 2 ? .9f : 0)) * (k < 2 ? 1 : .8f);
        jet_trail[k][0] = (jet_P){o.x, o.y, jet_s.vx * .25f - fc * back, jet_s.vy * .25f - fs * back, wet};
    }
    float h = jet_s.act;
    jet_flit = 0;
    if (h >= 0)
        for (int n = 0; n < 12; n++) {
            float born = .20f + .085f * (n / 2), age = h - born, side = n & 1 ? 1 : -1;
            jet_P *p = jet_flare[n];
            if (age < 0)
                continue;
            if (p[0].k <= 0) {
                float sp = (20.0f - 2.9f * (n / 2)) * U;
                jet_O o = jet_see(SUM(jet_F, -4.5f, jet_R, 0, jet_T3, 0), jet_s.x, jet_s.y);
                p[0] = (jet_P){o.x - s * side * 1.4f * U, o.y + c * side * 1.4f * U, -s * side * sp - c * 2 * U, c * side * sp - s * 2 * U, 1};
                for (int i = 1; i < 18; i++)
                    p[i] = p[0];
            }
            memmove(p + 1, p, 17 * sizeof *p);
            float g = jet_to(dt, 2.6f), fall = 17 * U;
            p[0].vx += (-fc * fall - p[0].vx) * g, p[0].vy += (-fs * fall - p[0].vy) * g;
            p[0].x += p[0].vx * dt, p[0].y += p[0].vy * dt;
            p[0].k = fmaxf(.001f, step3(1.45f, .55f, age));
            jet_flit += p[0].k * expf(-age * 3) * .30f;
        }
    float hard = jet_s.act >= 0 && jet_s.act < .92f ? cosf(jet_s.act / .92f * LG_PI) * jet_s.spin : 0, twist = jet_clamp(jet_s.bv * .07f + hard * .9f, -1, 1), g = 1 - expf(-dt * 22), pull = jet_s.load;
    float yaw = jet_clamp(jet_s.av * .10f, -1, 1), to[JET_PARTS] = {0};
    for (int k = 0; k < 2; k++) {
        float q = k ? 1 : -1;
        to[JET_SLAT + k] = .06f + .40f * pull, to[JET_FLAP + k] = -.05f - .26f * pull + .25f * twist * q, to[JET_AIL + k] = .55f * twist * q;
        to[JET_STAB + k] = .32f * pull + .30f * twist * q, to[JET_RUD + k] = -.42f * yaw + .10f * pull * q;
    }
    for (int k = 1; k < JET_PARTS; k++)
        jet_ha[k] += (to[k] - jet_ha[k]) * g;
}

static void jet_fill(const jet_O *v, const jet_T *t, float *depth) {
    const jet_O *a = v + t->a, *b = v + t->b, *c = v + t->c;
    float kx = depth ? 1 : jet_kx, ky = depth ? 1 : jet_ky, ax = a->x * kx, ay = a->y * ky, bx = b->x * kx - ax, by = b->y * ky - ay, cx = c->x * kx - ax, cy = c->y * ky - ay, area = bx * cy - by * cx;
    if (!(fabsf(area) > 1e-3f))
        return;
    int w = depth ? SHW : jet_wide, h = depth ? SHW : GH * 3 * jet_q;
    float in = 1 / area, low = fminf(0, fminf(by, cy)) + ay - .5f, high = fmaxf(0, fmaxf(by, cy)) + ay - .5f;
    if (high < 0 || low > h || ax + fmaxf(0, fmaxf(bx, cx)) < 0 || ax + fminf(0, fminf(bx, cx)) > w)
        return;
    int y0 = MAX(0, (int)ceilf(low)), y1 = MIN(h - 1, (int)floorf(high));
    float dv = cy * in, dq = -by * in, du = -dv - dq;
    V3 pa = jet_vp[t->a], pb = jet_vp[t->b], pc = jet_vp[t->c], na = jet_wn[t->a], nb = jet_wn[t->b], nc = jet_wn[t->c];
    for (int y = y0; y <= y1; y++) {
        float py = y + .5f - ay, v0 = -py * cx * in + (.5f - ax) * dv, q0 = bx * py * in + (.5f - ax) * dq, u0 = 1 - v0 - q0, x0 = 0, x1 = w - 1;
        const float e[3][2] = {{u0, du}, {v0, dv}, {q0, dq}};
        for (int k = 0; k < 3; k++) {
            if (e[k][1] > 1e-7f)
                x0 = fmaxf(x0, -e[k][0] / e[k][1]);
            else if (e[k][1] < -1e-7f)
                x1 = fminf(x1, -e[k][0] / e[k][1]);
            else if (e[k][0] < 0)
                x1 = -1;
        }
        if (x1 < x0)
            continue;
        int i0 = (int)ceilf(x0), i1 = (int)floorf(x1);
        if (i0 > i1)
            continue;
        if (!depth)
            jet_box[0] = MIN(jet_box[0], i0), jet_box[1] = MIN(jet_box[1], y), jet_box[2] = MAX(jet_box[2], i1), jet_box[3] = MAX(jet_box[3], y);
        for (int x = i0; x <= i1; x++) {
            float q1 = v0 + dv * x, q2 = q0 + dq * x, q3 = 1 - q1 - q2, z = q3 * a->z + q1 * b->z + q2 * c->z;
            if (depth) {
                if (depth[y * w + x] < z)
                    depth[y * w + x] = z;
                continue;
            }
            jet_G *g = jet_g + y * w + x;
            if (g->z < z)
                *g = (jet_G){z, SUM(na, q3, nb, q1, nc, q2), SUM(pa, q3, pb, q1, pc, q2), t->mat};
        }
    }
}
static V3 jet_body(V3 v) { return (V3){DOT(v, jet_F), DOT(v, jet_R), DOT(v, jet_T3)}; }
static void jet_draw(void) {
    float cs[JET_PARTS], sn[JET_PARTS];
    for (int k = 0; k < JET_PARTS; k++)
        cs[k] = cosf(jet_ha[k]), sn[k] = sinf(jet_ha[k]);
    jet_eye = jet_body((V3){0, 0, 1}), jet_moon = jet_body(UNIT((V3){-.56f, -.50f, .66f})), jet_half = UNIT(add3(jet_eye, jet_moon, 1)), jet_sky = jet_body((V3){0, -sinf(TILT), cosf(TILT)});
    jet_sa = UNIT(CROSS(jet_moon, fabsf(jet_moon.x) < .8f ? (V3){1, 0, 0} : (V3){0, 1, 0})), jet_sb = CROSS(jet_moon, jet_sa);
    jet_lp = jet_body((V3){(mx - jet_s.x) / U, (my - jet_s.y) / U, 1.5f});
    for (int k = 0; k < jet_nv; k++) {
        V3 p = jet_vp[k], n = jet_vn[k];
        int h = jet_part[k];
        if (h) {
            V3 d = jet_hd[h], q = add3(p, jet_hp[h], -1);
            p = add3(jet_hp[h], add3(SUM(q, cs[h], CROSS(d, q), sn[h], d, 0), d, DOT(d, q) * (1 - cs[h])), 1);
            n = add3(SUM(n, cs[h], CROSS(d, n), sn[h], d, 0), d, DOT(d, n) * (1 - cs[h]));
        }
        jet_wp[k] = p, jet_wn[k] = n, jet_o[k] = jet_spot(p);
        jet_so[k] = (jet_O){(DOT(p, jet_sa) + 11) * SHW / 22, (DOT(p, jet_sb) + 11) * SHW / 22, DOT(p, jet_moon)};
    }
    for (int k = 0; k < SHW * SHW; k++)
        jet_shade[k] = -1e9f;
    for (int k = 0; k < jet_nt; k++) {
        const jet_T *t = jet_t + k;
        jet_fill(jet_so, t, jet_shade);
        V3 n = add3(add3(jet_wn[t->a], jet_wn[t->b], 1), jet_wn[t->c], 1);
        if (DOT(n, jet_eye) > -.6f)
            jet_fill(jet_o, t, NULL);
    }
}
static float jet_skin(V3 p, int l) {
    float s = (9.2f - p.x) * 32, y = (l == 2 ? (p.z - .16f) / .887f : fabsf(p.y)) * 32;
    int i = MAX(0, MIN(TW - 1, (int)s)), j = MAX(0, MIN(TH - 1, (int)y));
    return jet_tex[(l * TH + j) * TW + i];
}
static void jet_light(const jet_G *g, float *o) {
    V3 n = UNIT(g->n), p = g->p;
    float nv = sat(DOT(n, jet_eye)), nl = DOT(n, jet_moon), sun = 0, fres = 1 - nv;
    fres *= fres * fres;
    if (nl > 0) {
        float x = (DOT(p, jet_sa) + 11) * SHW / 22 - .5f, y = (DOT(p, jet_sb) + 11) * SHW / 22 - .5f, z = DOT(p, jet_moon) + .24f;
        int i = MAX(0, MIN(SHW - 2, (int)x)), j = MAX(0, MIN(SHW - 2, (int)y));
        const float *q = jet_shade + j * SHW + i;
        float u = sat(x - i), v = sat(y - j);
        sun = mixf(mixf(q[0] < z, q[1] < z, u), mixf(q[SHW] < z, q[SHW + 1] < z, u), v);
    } else
        nl = 0;
    float c[3] = {.150f, .182f, .240f}, gloss = 1, k = 1, nh = sat(DOT(n, jet_half)), s1, s2;
    s1 = nh * nh, s1 *= s1, s1 *= s1, s2 = s1 * s1, s1 *= s1, s2 *= s2, s2 *= s2, s2 *= s2;
    float up = DOT(n, jet_sky), sky = .44f + .22f * up;
    V3 e = add3(add3((V3){0}, n, 2 * DOT(n, jet_eye)), jet_eye, -1);
    float high = DOT(e, jet_sky), band = expf(-sq((high - .30f) / .16f));
    if (g->mat == JET_SKIN || g->mat == JET_LIP)
        k = g->mat == JET_LIP ? 1.75f : jet_skin(p, 0);
    else if (g->mat == JET_BELLY)
        k = .82f * jet_skin(p, 1);
    else if (g->mat == JET_FIN)
        k = 1.35f * jet_skin(p, 2), sky += .42f;
    else if (g->mat == JET_MOUTH)
        k = .10f, gloss = .05f;
    else if (g->mat == JET_PETAL) {
        float a = atan2f(fabsf(p.y) - 1, p.z) / tau * 10, d = fabsf(a - floorf(a) - .5f), s = 9.2f - p.x, gap = s > 16.42f ? step3(.30f, .42f, d) : 0, heat = step3(16.6f, 17.9f, s);
        c[0] = mixf(.21f, .30f, heat), c[1] = mixf(.21f, .20f, heat), c[2] = mixf(.24f, .17f, heat);
        k = (1 - .80f * gap) * (1 - .6f * expf(-sq((s - 16.40f) / .07f))) * (s < 16.4f ? 1.5f - .5f * step3(16.1f, 15.4f, s) : .70f), gloss = s < 16.4f ? 1.5f : .9f;
    } else if (g->mat == JET_HOT) {
        float r = hypotf(fabsf(p.y) - 1, p.z) / .53f, s = 9.2f - p.x, deep = step3(17.9f, 16.6f, s), hot = .75f + .5f * jet_s.thr;
        o[0] = hot * mixf(1.15f, 1.5f, deep), o[1] = hot * mixf(.42f, 1.05f, deep * (1.2f - .5f * r)), o[2] = hot * mixf(.14f, .75f, deep * (1.2f - .8f * r));
        return;
    }
    for (int q = 0; q < 3; q++)
        c[q] *= k;
    float m = nl * sun, spec = gloss * (sun * (.40f * s1 + .85f * s2) + .10f * band + .015f), edge = fres * gloss * .22f;
    o[0] = c[0] * (sky * .92f + 2.35f * m) + spec * .74f + edge * .55f;
    o[1] = c[1] * (sky + 2.35f * m) + spec * .88f + edge * .80f;
    o[2] = c[2] * (sky * 1.12f + 2.40f * m) + spec * 1.06f + edge * 1.15f;
    if (g->mat == JET_SKIN || g->mat == JET_FIN || g->mat == JET_BELLY) {
        float trim = sat((k - 1.25f) * 2.2f) * .15f;
        o[0] += trim * .72f, o[1] += trim * .92f, o[2] += trim * 1.2f;
    }
    if (g->mat == JET_GLASS) {
        float s = 9.2f - p.x, seat = expf(-sq((s - 5.55f) / .42f)) * .55f + expf(-sq((s - 4.65f) / .30f) - sq(p.y / .3f)) * .35f, frame = step3(.10f, .03f, fabsf(s - 6.45f)) + step3(.16f, .06f, p.z - .42f);
        float gold = (.10f + .95f * m + .40f * band + .25f * sky) * (1 - seat);
        o[0] = gold * .98f + 1.7f * s1 * s1 * sun + fres * .34f, o[1] = gold * .60f + 1.65f * s1 * s1 * sun + fres * .42f, o[2] = gold * .17f + 1.55f * s1 * s1 * sun + fres * .62f;
        float shine = expf(-sq((atan2f(p.y / .66f, p.z - .40f) - atan2f(jet_half.y, fmaxf(.2f, jet_half.z))) / .22f)) * step3(3.2f, 3.7f, s) * step3(6.1f, 5.0f, s) * 1.15f;
        o[0] += shine, o[1] += shine * .98f, o[2] += shine * .92f;
        frame = sat(frame) * .75f;
        o[0] = mixf(o[0], .10f + .2f * m, frame), o[1] = mixf(o[1], .11f + .22f * m, frame), o[2] = mixf(o[2], .14f + .25f * m, frame);
    }
    V3 l = add3(jet_lp, p, -1);
    float r2 = DOT(l, l), near = 1.5f / (1 + r2 * .055f), pl;
    l = UNIT(l), pl = sat(DOT(n, l) * .75f + .25f);
    V3 h = UNIT(add3(l, jet_eye, 1));
    float ph = sat(DOT(n, h));
    ph *= ph, ph *= ph, ph *= ph, ph *= ph;
    o[0] += near * (c[0] * 2.6f * pl + .55f * ph * gloss), o[1] += near * (c[1] * 1.9f * pl + .40f * ph * gloss), o[2] += near * (c[2] * 1.05f * pl + .20f * ph * gloss);
    float fire = (g->mat == JET_PETAL ? .10f + .9f * step3(-8.2f, -8.65f, p.x) : 1) * jet_s.thr * (1 + .10f * sinf(jet_s.t * 41) + .07f * sinf(jet_s.t * 67));
    if (p.x < 1)
        for (int q = 0; q < 4; q++) {
            V3 d = add3(jet_ls[q], p, -1);
            float a = DOT(d, d), in = 1 / sqrtf(a + .01f), w = sat((DOT(n, d) * in + .30f) / 1.30f), f = fire * w / (1 + a * (q < 2 ? .42f : .20f)) * (q < 2 ? 1.5f : 1.15f);
            float t = q < 2 ? .55f : 0;
            o[0] += f * (c[0] * 2.6f + .10f), o[1] += f * (c[1] * mixf(1.35f, 1.9f, t) + .055f), o[2] += f * (c[2] * mixf(.55f, 1.9f, t) + .025f + .06f * t);
        }
    if (jet_flit > .001f) {
        float f = jet_flit * sat(.35f + .65f * fabsf(n.y)) * expf(-sq((p.x + 4) / 4.5f));
        o[0] += f * (c[0] * 2.5f + .2f), o[1] += f * (c[1] * 1.7f + .1f), o[2] += f * c[2] * .8f;
    }
    float lum = jet_clamp(sqrtf((o[0] * .3f + o[1] * .5f + o[2] * .2f) * 2.3f), .58f, 1.7f);
    o[0] *= lum, o[1] *= lum, o[2] *= lum;
}

static void jet_blob(float *buf, float x, float y, float r, float cr, float cg, float cb) {
    const float kx = 2.f / CW, ky = 3.f / CH;
    float in = 1 / (r * r), reach = 1.9f * r;
    int w = GW * 2, x0 = MAX(0, (int)ceilf((x - reach) * kx - .5f)), x1 = MIN(w - 1, (int)floorf((x + reach) * kx - .5f)), y0 = MAX(0, (int)ceilf((y - reach) * ky - .5f)), y1 = MIN(GH * 3 - 1, (int)floorf((y + reach) * ky - .5f));
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            float d = (sq((i + .5f) / kx - x) + sq((j + .5f) / ky - y)) * in;
            if (d > 3.6f)
                continue;
            d = sq(1 - d / 3.6f);
            float *o = buf + (j * w + i) * 3;
            o[0] += cr * d, o[1] += cg * d, o[2] += cb * d;
            jet_mark[j / 3 * GW + i / 2] = 1;
        }
}
static void jet_ray(float x0, float y0, float x1, float y1, float l) {
    const float kx = 2.f / CW, ky = 3.f / CH;
    float dx = (x1 - x0) * kx, dy = (y1 - y0) * ky;
    int n = 1 + (int)fmaxf(fabsf(dx), fabsf(dy)), w = GW * 2;
    bool flat = fabsf(dx) > fabsf(dy);
    for (int k = 0; k <= n; k++) {
        float t = k / (float)n, a = x0 * kx + dx * t - .5f, b = y0 * ky + dy * t - .5f, g = l * sinf(t * LG_PI * .5f) * step3(1, .9f, t);
        for (int q = 0; q < 2; q++) {
            int i = flat ? (int)floorf(a + .5f) : (int)floorf(a) + q, j = flat ? (int)floorf(b) + q : (int)floorf(b + .5f);
            float f = flat ? b - floorf(b) : a - floorf(a);
            if (i < 0 || j < 0 || i >= w || j >= GH * 3)
                continue;
            f = g * (q ? f : 1 - f);
            float *o = jet_back + (j * w + i) * 3;
            o[0] += f * .62f, o[1] += f * .80f, o[2] += f * 1.15f;
            jet_mark[j / 3 * GW + i / 2] = 1;
        }
    }
}
static void jet_streaks(void) {
    float c = cosf(jet_s.flow), s = sinf(jet_s.flow), big = 34 * U, W0 = PW + 12 * U, H0 = PH + 12 * U;
    for (int k = 0; k < 30; k++) {
        float deep = .45f + .55f * rand1(k * 5 + 1), v = big * deep, x = rand1(k * 5 + 2) * W0 - jet_s.ox * v, y = rand1(k * 5 + 3) * H0 - jet_s.oy * v;
        x -= floorf(x / W0) * W0, y -= floorf(y / H0) * H0, x -= 6 * U, y -= 6 * U;
        float len = (2.4f + 3.2f * deep) * U * (1 + .7f * jet_s.going), l = (.05f + .13f * deep * deep) * step3(PH * .05f, PH * .16f, y);
        jet_ray(x - c * len * .5f, y - s * len * .5f, x + c * len * .5f, y + s * len * .5f, l);
    }
}
static void jet_vapour(void) {
    for (int k = 0; k < 4; k++)
        for (int i = 0; i + 1 < TRAIL; i++) {
            const jet_P *a = jet_trail[k] + i, *b = a + 1;
            float age = i / (float)TRAIL, l = fminf(a->k, b->k) * sq(1 - age) * sat(.4f + i * .3f);
            if (l < .01f)
                continue;
            float r = (.16f + .75f * age) * U, d = hypotf(b->x - a->x, b->y - a->y);
            if (d > PH * .3f)
                continue;
            int n = 1 + (int)(d / fmaxf(r * .8f, 3));
            l *= .34f / (1 + 1.5f * age) * fminf(1, d / n / (r * .8f) + .35f);
            for (int q = 0; q < n; q++)
                jet_blob(jet_front, mixf(a->x, b->x, q / (float)n), mixf(a->y, b->y, q / (float)n), fmaxf(r, 4), l * .74f, l * .88f, l * 1.08f);
        }
}
static void jet_flares(void) {
    if (jet_s.act < 0)
        return;
    for (int n = 0; n < 12; n++) {
        const jet_P *p = jet_flare[n];
        if (p[0].k <= .002f)
            continue;
        float k = p[0].k, f = k * (.85f + .3f * rand1((int)(jet_s.t * 45) * 13 + n));
        for (int i = 17; i > 0; i--) {
            float g = k * sq(1 - i / 18.f) * .20f;
            jet_blob(jet_front, p[i].x, p[i].y, fmaxf(4, (.10f + .016f * i) * U), g, g * mixf(.62f, .40f, i / 18.f), g * mixf(.30f, .22f, i / 18.f));
        }
        jet_blob(jet_front, p[0].x, p[0].y, 1.25f * U, f * .22f, f * .11f, f * .035f);
        jet_blob(jet_front, p[0].x, p[0].y, fmaxf(5, .27f * U), f * 1.9f, f * 1.6f, f * 1.15f);
    }
}
static float jet_long(void) { return 4.2f + 6.2f * jet_s.thr; }
static void jet_plume(void) {
    const float kx = 2.f / CW, ky = 3.f / CH;
    float len = jet_long(), thr = jet_s.thr, t0 = jet_s.t;
    int w = GW * 2;
    for (int e = 0; e < 2; e++) {
        float y = e ? 1 : -1;
        jet_O a = jet_spot((V3){-8.65f, y, 0}), b = jet_spot((V3){-8.65f - len, y, 0});
        float dx = b.x - a.x, dy = b.y - a.y, l = hypotf(dx, dy) + 1e-3f, ux = dx / l, uy = dy / l, ka = 1 / (1 - a.z / DEEP), kb = 1 / (1 - b.z / DEEP), pad = 1.5f * U;
        float flick = 1 + .16f * (noise(t0 * 17 + e * 40, 3) - .5f) + .10f * (noise(t0 * 31 + e * 40, 9) - .5f), step = 1.02f + .32f * thr;
        int x0 = MAX(0, (int)((fminf(a.x, b.x) - pad) * kx)), x1 = MIN(w - 1, (int)((fmaxf(a.x, b.x) + pad) * kx)), y0 = MAX(0, (int)((fminf(a.y, b.y) - pad) * ky)), y1 = MIN(GH * 3 - 1, (int)((fmaxf(a.y, b.y) + pad) * ky));
        for (int j = y0; j <= y1; j++)
            for (int i = x0; i <= x1; i++) {
                float px = (i + .5f) / kx - a.x, py = (j + .5f) / ky - a.y, f = (px * ux + py * uy) / l, r = fabsf(py * ux - px * uy);
                if (f < -.06f || f > 1.05f)
                    continue;
                float t = f * len, k = mixf(ka, kb, f) * U;
                r /= k;
                if (r > 1.35f)
                    continue;
                float z = mixf(a.z, b.z, f), in = step3(-.03f, .03f, f), wob = noise(t * 1.1f - t0 * 15 + e * 30 + 200, 5) - .5f, end = step3(1.0f, .45f, f + .25f * wob);
                const jet_G *q = jet_g + (j * jet_q + jet_q / 2) * jet_wide + i * jet_q + jet_q / 2;
                if (q->z > z + .5f)
                    continue;
                float core = expf(-sq(r / (.34f - .14f * f))) * in, body = expf(-sq(r / (.50f + .035f * t))) * in, blue = expf(-sq(t / (.36f * len))), warm = t / (t + 1.1f), dia = 0;
                for (int d = 0; d < 6; d++) {
                    float at = .62f + step * d, m = 1.3f - fabsf(t - at) / .40f - r / (.40f - .03f * d);
                    dia += sat(m) * expf(-at / (.55f * len));
                }
                dia *= 1.0f + .5f * thr;
                float glow = (.62f + .52f * thr) * flick * end * (.84f + .16f * cosf((t - .62f) / step * tau)), c1 = core * glow, b1 = body * glow;
                float *o = jet_front + (j * w + i) * 3;
                o[0] += b1 * (.16f * blue + .72f * warm) + c1 * (.22f * blue + .55f * warm) + dia * flick * 1.05f;
                o[1] += b1 * (.26f * blue + .30f * warm) + c1 * (.42f * blue + .34f * warm) + dia * flick * .84f;
                o[2] += b1 * (.80f * blue + .07f * warm) + c1 * (1.15f * blue + .12f * warm) + dia * flick * .72f;
                jet_mark[j / 3 * GW + i / 2] = 1;
            }
    }
    for (int k = 0; k < 18; k++) {
        float h = rand1(k * 7 + 900), n = t0 * (1.1f + .7f * h) + rand1(k * 7 + 901), f = n - floorf(n);
        int id = k * 131 + (int)floorf(n) * 17;
        float side = (k & 1 ? 1 : -1) + (rand1(id) - .5f) * (.5f + 1.8f * f), l = (1 - f) * sat(f * 8) * thr * .8f;
        jet_O o = jet_spot((V3){-8.8f - f * len * 1.55f, side, (rand1(id + 5) - .5f) * (.5f + f)});
        jet_blob(jet_front, o.x, o.y, 3.6f, l, l * .55f, l * .20f);
    }
}

static void jet(bool first) {
    float dt = lg_clock(first);
    const int sw = GW * 2;
    if (first) {
        U = fminf(PH * .0342f, PW * .0192f), jet_q = U > 58 ? 1 : 2, jet_wide = GW * 2 * jet_q, jet_kx = 2.f * jet_q / CW, jet_ky = 3.f * jet_q / CH;
        size_t n = (size_t)GW * GH * 6;
        free(jet_g), free(jet_back), free(jet_front), free(jet_mark), free(jet_tex), free(jet_cloud), free(jet_shade);
        jet_g = malloc(n * jet_q * jet_q * sizeof *jet_g), jet_back = calloc(n * 3, sizeof(float)), jet_front = calloc(n * 3, sizeof(float)), jet_mark = calloc((size_t)GW * GH, 1);
        jet_tex = malloc(3 * TW * TH * sizeof(float)), jet_cloud = malloc(NT * NT * sizeof(float)), jet_shade = malloc(SHW * SHW * sizeof(float));
        if (!jet_g || !jet_back || !jet_front || !jet_mark || !jet_tex || !jet_cloud || !jet_shade)
            exit(1);
        for (size_t k = 0; k < n * jet_q * jet_q; k++)
            jet_g[k].z = -1e9f;
        jet_box[0] = jet_box[1] = 1 << 20, jet_box[2] = jet_box[3] = -1;
        for (int k = 0; k < (int)sizeof jet_set - 1; k++) {
            jet_ink[k][6] = 0;
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[jet_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                jet_ink[k][z] = .172f + .828f * sum / (16 * 255.f), jet_ink[k][6] += jet_ink[k][z] / 6;
            }
        }
        jet_mesh(), jet_paint(), jet_weather();
        memset(&jet_s, 0, sizeof jet_s), memset(jet_trail, 0, sizeof jet_trail), memset(jet_flare, 0, sizeof jet_flare), memset(jet_ha, 0, sizeof jet_ha);
        jet_flit = 0, jet_s.act = -1, jet_s.hx = mx, jet_s.hy = my, jet_s.thr = .62f, jet_s.spin = -1;
        float dx = mx - PW * .5f, dy = my - PH * .5f, a = hypotf(dx, dy) > U ? atan2f(dy, dx) : -.4f;
        jet_s.a = jet_s.lag = jet_s.flow = jet_seek(a, &jet_s.x, &jet_s.y), jet_s.gx = jet_s.x, jet_s.gy = jet_s.y;
        for (int k = 0; k < 200; k++)
            jet_step(.0167f);
    }
    if (lg_flick(1e9f, .9f) && jet_s.act < 0)
        jet_s.wish = 1.2f;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        jet_step(fminf(left, .0167f));

    for (int j = jet_box[1]; j <= jet_box[3]; j++)
        for (int i = jet_box[0]; i <= jet_box[2]; i++)
            jet_g[j * jet_wide + i].z = -1e9f;
    jet_box[0] = jet_box[1] = 1 << 20, jet_box[2] = jet_box[3] = -1;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++)
            if (jet_mark[j * GW + i])
                for (int z = 0; z < 3; z++)
                    memset(jet_back + ((j * 3 + z) * sw + i * 2) * 3, 0, 6 * sizeof(float)), memset(jet_front + ((j * 3 + z) * sw + i * 2) * 3, 0, 6 * sizeof(float));
    memset(jet_mark, 0, (size_t)GW * GH);

    float len = jet_long();
    for (int k = 0; k < 4; k++)
        jet_ls[k] = (V3){-8.9f - (k < 2 ? .5f : .34f * len), k & 1 ? 1 : -1, .1f};
    jet_draw(), jet_streaks(), jet_plume(), jet_vapour(), jet_flares();
    for (int k = 0; k < 2; k++) {
        jet_O o = jet_spot((V3){-3.1f, k ? 6.75f : -6.75f, -.1f});
        jet_blob(jet_front, o.x, o.y, fmaxf(4.5f, .20f * U), k ? .10f : .95f, k ? .85f : .12f, k ? .35f : .10f);
    }

    jet_O n0 = jet_spot((V3){-8.6f, 0, 0}), n1 = jet_spot((V3){-8.6f - len, 0, 0});
    float ax = n1.x - n0.x, ay = n1.y - n0.y, al = 1 / (ax * ax + ay * ay + 1), scale = .62f / PH, warm0 = jet_s.thr * (1 + .06f * sinf(jet_s.t * 41)), lamp0 = 1 / sq(PH * .13f), unit2 = 1 / sq(2.3f * U);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, f = jet_mist(x * scale * .55f + jet_s.ox * .045f, y * scale * .80f + jet_s.oy * .065f), g = jet_mist(x * scale * 1.1f + jet_s.ox * .110f + .37f, y * scale * 1.6f + jet_s.oy * .160f + .61f);
            float wisp = step3(.46f, .86f, f) * .85f + step3(.48f, .85f, g) * step3(.38f, .7f, f) * .7f, v = 1 - .75f * (sq(x / PW - .5f) + sq(y / PH - .45f)) * 1.5f, calm = .55f + .45f * step3(PH * .03f, PH * .16f, y);
            float R = (.034f + .150f * wisp) * v * calm, G = (.050f + .205f * wisp) * v * calm, B = (.115f + .330f * wisp) * v * calm;
            float t = sat(((x - n0.x) * ax + (y - n0.y) * ay) * al), d2 = (sq(x - n0.x - ax * t) + sq(y - n0.y - ay * t)) * unit2, halo = warm0 / (1 + d2) / (1 + .22f * d2) * (.13f + .36f * wisp);
            R += halo * 1.0f, G += halo * .50f, B += halo * .22f;
            float r2 = (sq(x - mx) + sq(y - my)) * lamp0, orb = 1 / (1 + r2) / (1 + .4f * r2) * (.075f + .22f * wisp);
            R += orb, G += orb * .66f, B += orb * .30f;
            bool any = jet_mark[k];
            int i0 = i * 2 * jet_q, j0 = j * 3 * jet_q, solid = 0;
            any |= i0 + 2 * jet_q > jet_box[0] && i0 <= jet_box[2] && j0 + 3 * jet_q > jet_box[1] && j0 <= jet_box[3];
            float s[6][3], lum[6], C[3] = {0}, mean = 0, cover = 0;
            for (int z = 0; any && z < 6; z++) {
                int e = ((j * 3 + z / 2) * sw + i * 2 + z % 2) * 3, n = 0;
                float o[3] = {0};
                const jet_G *f0 = jet_g + (j0 + z / 2 * jet_q) * jet_wide + i0 + z % 2 * jet_q;
                bool full = jet_q == 2 && f0[0].z > -1e8f && f0[1].z > -1e8f && f0[jet_wide].z > -1e8f && f0[jet_wide + 1].z > -1e8f;
                for (int q = 0; q < jet_q * jet_q; q += full ? 3 : 1) {
                    int u = i0 + z % 2 * jet_q + q % jet_q, w = j0 + z / 2 * jet_q + q / jet_q;
                    const jet_G *h = jet_g + w * jet_wide + u;
                    if (h->z < -1e8f)
                        continue;
                    float c[3];
                    jet_light(h, c);
                    float le = u > 0 ? h[-1].z : h->z, ri = u < jet_wide - 1 ? h[1].z : h->z, to = w > 0 ? h[-jet_wide].z : h->z, bo = w < GH * 3 * jet_q - 1 ? h[jet_wide].z : h->z;
                    float over = fmaxf(fmaxf(le, ri), fmaxf(to, bo)), dark = over > h->z + .30f ? .55f : 1, rim = (le < h->z - .5f || to < h->z - .5f) && h->mat != JET_HOT ? .20f : 0;
                    o[0] += c[0] * dark + rim * .75f, o[1] += c[1] * dark + rim * .92f, o[2] += c[2] * dark + rim * 1.15f, n++;
                }
                float a = full ? 1 : n / (float)(jet_q * jet_q), in = n ? 1.f / n : 0;
                solid += n > 0, cover += a / 6;
                s[z][0] = mixf(R + jet_back[e], o[0] * in, a) + jet_front[e], s[z][1] = mixf(G + jet_back[e + 1], o[1] * in, a) + jet_front[e + 1], s[z][2] = mixf(B + jet_back[e + 2], o[2] * in, a) + jet_front[e + 2];
                tone(&s[z][0], &s[z][1], &s[z][2]);
                lum[z] = s[z][0] * .32f + s[z][1] * .52f + s[z][2] * .16f, mean += lum[z] / 6;
                for (int q = 0; q < 3; q++)
                    C[q] += s[z][q] / 6;
            }
            float most = 0, least = 9;
            for (int z = 0; any && z < 6; z++)
                most = fmaxf(most, lum[z]), least = fminf(least, lum[z]);
            bool even = most - least < .42f * mean;
            if (any && !solid && even && mean < .14f)
                R = C[0], G = C[1], B = C[2], any = false;
            if (!any || (!solid && !jet_mark[k])) {
                static const unsigned char dusk[8] = {1, 1, 2, 2, 3, 3, 4, 5};
                float l = R * .32f + G * .52f + B * .16f, d = .1f + 20 * l + 1.2f * (grain[k] - .5f);
                int q = dusk[MAX(0, MIN(7, (int)d))];
                float ink = .62f / jet_ink[q][6] * .62f;
                cell(i, j, jet_set[q], R * ink, G * ink, B * ink);
                continue;
            }
            float want = mixf(.20f, .21f, cover) + .36f * sqrtf(mean) + .03f * (grain[k] - .5f), best = 1e9f, gain = 1, top = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f, cap = 1.1f * mean / top;
            int pick = 0;
            for (int q = 1; q < (even || cover > .97f ? 11 : (int)sizeof jet_set - 1); q++) {
                float a = 0, b = 0, e = 0;
                const float *ink = jet_ink[q];
                for (int z = 0; z < 6; z++)
                    a += lum[z] * ink[z], b += ink[z] * ink[z];
                float l = fminf(a / b, cap / .62f);
                for (int z = 0; z < 6; z++)
                    e += sq(lum[z] - l * ink[z]);
                e = (even ? 0 : e / (6 * mean * mean + 1e-4f)) + .5f * sq(ink[6] - want);
                if (e < best)
                    best = e, pick = q, gain = l;
            }
            float up = gain * .62f / (mean + 1e-4f);
            R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, jet_set[pick], R, G, B);
        }
}
#undef U
#undef DOT
#undef UNIT
#undef CROSS
#undef SUM
#undef TILT
#undef DEEP
#undef VMAX
#undef TMAX
#undef TW
#undef TH
#undef NT
#undef SHW
#undef TRAIL
