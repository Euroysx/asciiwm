#define U submarine_u
#define DOT submarine_dot
#define UNIT submarine_unit
#define CROSS submarine_cross
#define NOSE 6.75f
#define FAR 23.f
#define RING 48
#define ROWS 72
#define HIST 64
#define BUB 1500
enum { SUBMARINE_HULL, SUBMARINE_DOME, SUBMARINE_COLLAR, SUBMARINE_SAIL, SUBMARINE_PLANE, SUBMARINE_FIN, SUBMARINE_BRONZE, SUBMARINE_HUB, SUBMARINE_MAST, SUBMARINE_LAMP, SUBMARINE_LENS, SUBMARINE_RED, SUBMARINE_TORP, SUBMARINE_SCREW };
typedef struct {
    float z, x, y, n, u, v;
    int mat;
} submarine_G;
typedef struct {
    float x, y, z, u, v;
    V3 p, n;
} submarine_V;
typedef struct {
    V3 o, x, y, z;
} submarine_F;
typedef struct {
    float x, y, vx, vy, age, life, r, l;
} submarine_B;
static struct {
    float x, y, vx, vy, yaw, yv, pit, pv, roll, rud, ele, spin, turn, gx, gy, flip, arm, ping, px, py, act, bx, by, coil, time, near0;
    int side, next, hist;
    float h[HIST][3];
    bool shot, past, live;
    V3 tp, td, tq;
    float tv, tgone, tcoil, tox, toy;
} submarine_s;
static float submarine_u, submarine_err, submarine_ext[4], submarine_ray[8], submarine_fade;
static int submarine_box[4], submarine_mat, submarine_ss;
static submarine_G *submarine_g;
static submarine_B submarine_b[BUB];
static submarine_F submarine_f;
static V3 submarine_lamp, submarine_aim, submarine_nose, submarine_beacon, submarine_prop;
static const char submarine_set[] = " .'`,:;-_~=+*^\"/\\|!#%&8@$";
static const char submarine_ramp[] = " .:-=+*#%8@";
static float submarine_ink[sizeof submarine_set][7], submarine_ri[sizeof submarine_ramp];
static unsigned char submarine_pick[64];

static float submarine_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 submarine_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 submarine_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(submarine_dot(a, a) + 1e-12f)); }
static float submarine_lim(float x, float a, float b) { return fminf(b, fmaxf(a, x)); }
static V3 submarine_way(const submarine_F *f, V3 q) { return add3(add3(add3((V3){0}, f->x, q.x), f->y, q.y), f->z, q.z); }
static V3 submarine_at(const submarine_F *f, V3 q) { return add3(f->o, submarine_way(f, q), U); }
static Point submarine_see(V3 p) {
    float k = FAR * U / (FAR * U - p.z);
    return P(submarine_s.bx + p.x * k, submarine_s.by - p.y * k);
}
static float submarine_curve(const float (*t)[2], int n, float x) {
    int i = 0;
    while (i < n - 2 && x > t[i + 1][0])
        i++;
    float h = t[i + 1][0] - t[i][0], u = sat((x - t[i][0]) / h), a = t[i][1], b = t[i + 1][1];
    float ma = i ? (b - t[i - 1][1]) / (t[i + 1][0] - t[i - 1][0]) * h : b - a, mb = i < n - 2 ? (t[i + 2][1] - a) / (t[i + 2][0] - t[i][0]) * h : b - a;
    return a + u * (ma + u * (3 * (b - a) - 2 * ma - mb + u * (2 * (a - b) + ma + mb)));
}
static float submarine_girth(float s) {
    static const float t[][2] = {{1.0f, .735f}, {1.35f, .815f}, {1.8f, .895f}, {2.4f, .960f}, {3.2f, 1.0f}, {5.5f, 1.0f}, {7.6f, .985f}, {8.8f, .915f}, {10.0f, .765f}, {11.1f, .565f}, {12.1f, .370f}, {12.8f, .255f}, {13.1f, .225f}};
    return 1.05f * submarine_curve(t, sizeof t / sizeof *t, s);
}
static float submarine_line(float s) { return .06f * step3(2.6f, 1.0f, s); }
static void submarine_tri(const submarine_V *a, const submarine_V *b, const submarine_V *c) {
    const int w = GW * 2 * submarine_ss, h = GH * 3 * submarine_ss;
    float bx = b->x - a->x, by = b->y - a->y, cx = c->x - a->x, cy = c->y - a->y, area = bx * cy - by * cx;
    if (!(fabsf(area) > 1e-4f))
        return;
    float low = a->y + fminf(0, fminf(by, cy)) - .5f, high = a->y + fmaxf(0, fmaxf(by, cy)) - .5f;
    if (high < 0 || low > h || a->x + fmaxf(0, fmaxf(bx, cx)) < 0 || a->x + fminf(0, fminf(bx, cx)) > w)
        return;
    int y0 = MAX(0, (int)ceilf(low)), y1 = MIN(h - 1, (int)floorf(high));
    float in = 1 / area, dv = cy * in, dq = -by * in, du = -dv - dq;
    for (int y = y0; y <= y1; y++) {
        float py = y + .5f - a->y, px = .5f - a->x, v0 = -py * cx * in + px * dv, q0 = bx * py * in + px * dq, u0 = 1 - v0 - q0, x0 = 0, x1 = w - 1;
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
        submarine_box[0] = MIN(submarine_box[0], i0 / 2 / submarine_ss), submarine_box[1] = MIN(submarine_box[1], y / 3 / submarine_ss);
        submarine_box[2] = MAX(submarine_box[2], i1 / 2 / submarine_ss), submarine_box[3] = MAX(submarine_box[3], y / 3 / submarine_ss);
        submarine_G *g = submarine_g + (size_t)y * w;
        for (int x = i0; x <= i1; x++) {
            float v = v0 + dv * x, q = q0 + dq * x, u = 1 - v - q, z = u * a->z + v * b->z + q * c->z;
            if (g[x].z >= z)
                continue;
            g[x] = (submarine_G){z, u * a->n.x + v * b->n.x + q * c->n.x, u * a->n.y + v * b->n.y + q * c->n.y, u * a->n.z + v * b->n.z + q * c->n.z, u * a->u + v * b->u + q * c->u, u * a->v + v * b->v + q * c->v, submarine_mat};
        }
    }
}
static submarine_V submarine_m[ROWS * (RING + 1)];
static void submarine_patch(const submarine_F *f, int rows, int cols, bool ring, float sgn, int mat) {
    submarine_V *m = submarine_m;
    submarine_mat = mat;
    const float kx = 2.f * submarine_ss / CW, ky = 3.f * submarine_ss / CH;
    for (int k = 0; k < rows * cols; k++) {
        m[k].p = submarine_at(f, m[k].p);
        Point s = submarine_see(m[k].p);
        m[k].x = s.x * kx, m[k].y = s.y * ky, m[k].z = m[k].p.z;
        if (mat < SUBMARINE_TORP) {
            submarine_ext[0] = fminf(submarine_ext[0], s.x), submarine_ext[1] = fminf(submarine_ext[1], s.y);
            submarine_ext[2] = fmaxf(submarine_ext[2], s.x), submarine_ext[3] = fmaxf(submarine_ext[3], s.y);
        }
    }
    static float face[ROWS * (RING + 1)];
    for (int i = 0, k = 0; i < rows; i++)
        for (int j = 0; j < cols; j++, k++) {
            int l = j ? j - 1 : ring ? cols - 2 : 0, r = j < cols - 1 ? j + 1 : ring ? 1 : cols - 1, a = MAX(0, i - 1), b = MIN(rows - 1, i + 1);
            V3 d = add3(m[b * cols + j].p, m[a * cols + j].p, -1), e = add3(m[i * cols + r].p, m[i * cols + l].p, -1), n = CROSS(d, e);
            if (DOT(n, n) < 1e-6f)
                n = CROSS(d, add3(m[MIN(rows - 1, i + 1) * cols + r].p, m[MIN(rows - 1, i + 1) * cols + l].p, -1));
            n = UNIT(n);
            V3 eye = {-m[k].p.x, -m[k].p.y, FAR * U - m[k].p.z};
            float t = DOT(n, eye) * (sgn ? sgn : 1);
            face[k] = sgn ? t : 1;
            m[k].n = add3((V3){0}, n, sgn ? sgn : t < 0 ? -1 : 1);
        }
    for (int i = 0; i + 1 < rows; i++)
        for (int j = 0; j + 1 < cols; j++) {
            int k = i * cols + j;
            if (face[k] < 0 && face[k + 1] < 0 && face[k + cols] < 0 && face[k + cols + 1] < 0)
                continue;
            submarine_tri(m + k, m + k + 1, m + k + cols), submarine_tri(m + k + 1, m + k + cols + 1, m + k + cols);
        }
}
static void submarine_revolve(const submarine_F *f, const float (*t)[2], int n, int seg, int mat) {
    for (int i = 0; i < n; i++)
        for (int j = 0; j <= seg; j++) {
            float a = (j * 2.f / seg - 1) * LG_PI;
            submarine_m[i * (seg + 1) + j] = (submarine_V){.p = {-t[i][0], t[i][1] * cosf(a), t[i][1] * sinf(a)}, .u = t[i][0], .v = a};
        }
    submarine_patch(f, n, seg + 1, true, 1, mat);
}
#define SPIN(f, t, seg, mat) submarine_revolve(f, t, sizeof t / sizeof *t, seg, mat)
static float submarine_foil(float c) { return 5 * (.2969f * sqrtf(fmaxf(c, 0)) - .1260f * c - .3516f * c * c + .2843f * c * c * c - .1015f * c * c * c * c); }
static void submarine_fin(V3 root, V3 span, float len, float c0, float c1, float sweep, float th, float from, float to, float hinge, float defl, int mat) {
    enum { N = 11, M = 20 };
    V3 aft = {-1, 0, 0}, nrm = CROSS(span, aft);
    float cd = cosf(defl), sd = sinf(defl);
    for (int i = 0; i < N; i++) {
        float t = i < N - 4 ? i * .88f / (N - 5) : (const float[]){.94f, .98f, 1, 1}[i - N + 4], e = t > .88f ? sqrtf(fmaxf(0, 1 - sq((t - .88f) / .12f))) : 1;
        float chord = mixf(c0, c1, t) * (.82f + .18f * e), at = sweep * t + mixf(c0, c1, t) * .09f * (1 - e), hin = sweep * t + mixf(c0, c1, t) * hinge;
        for (int k = 0; k <= M; k++) {
            float q = k * 2.f / M, side = q <= 1 ? 1 : -1, w = q <= 1 ? q : 2 - q, c = from + (to - from) * (.5f - .5f * cosf(w * LG_PI));
            float n = side * th * chord * submarine_foil(c) * (i == N - 1 ? 0 : fmaxf(e, .15f)), a = at + c * chord - hin, ra = a * cd + n * sd, rn = n * cd - a * sd;
            submarine_m[i * (M + 1) + k] = (submarine_V){.p = add3(add3(add3(root, span, len * t), aft, hin + ra), nrm, rn), .u = c, .v = t};
        }
    }
    submarine_patch(&submarine_f, N, M + 1, true, 1, mat);
}
static submarine_F submarine_frame(V3 o, V3 x, V3 up) {
    submarine_F f = {.o = o, .x = UNIT(x)};
    f.z = UNIT(CROSS(f.x, up)), f.y = CROSS(f.z, f.x);
    return f;
}
static void submarine_mast(float s, float y0, float y1, float r) {
    const submarine_F *b = &submarine_f;
    submarine_F f = submarine_frame(submarine_at(b, (V3){NOSE - s, y1, 0}), b->y, b->x);
    float l = y1 - y0;
    const float t[][2] = {{0, .001f}, {.01f, r}, {l * .5f, r}, {l, r}};
    SPIN(&f, t, 10, SUBMARINE_MAST);
}
static void submarine_ball(V3 q, float r, int mat) {
    submarine_F f = submarine_f;
    f.o = submarine_at(&submarine_f, q);
    float t[9][2];
    for (int i = 0; i < 9; i++)
        t[i][0] = -r * cosf(i * LG_PI / 8), t[i][1] = fmaxf(.001f, r * sinf(i * LG_PI / 8));
    submarine_revolve(&f, t, 9, 14, mat);
}

static void submarine_build(void) {
    const submarine_F *f = &submarine_f;
    enum { NS = 70 };
    for (int i = 0; i < NS; i++) {
        float s = 1.0f + 12.1f * i / (NS - 1), r = submarine_girth(s), y = submarine_line(s), deck = .055f * step3(2.9f, 3.5f, s) * step3(11.0f, 9.4f, s);
        for (int j = 0; j <= RING; j++) {
            float a = (j * 2.f / RING - 1) * LG_PI, q = r + deck * step3(.50f, .40f, fabsf(a));
            submarine_m[i * (RING + 1) + j] = (submarine_V){.p = {NOSE - s, y + q * cosf(a), q * sinf(a)}, .u = s, .v = a};
        }
    }
    submarine_patch(f, NS, RING + 1, true, 1, SUBMARINE_HULL);

    enum { ND = 13 };
    float glass[ND][2], R = .74f;
    for (int i = 0; i < ND; i++) {
        float a = i * 1.62f / (ND - 1);
        glass[i][0] = -R * cosf(a) * .98f, glass[i][1] = fmaxf(.001f, R * sinf(a));
    }
    submarine_F d = *f;
    d.o = submarine_at(f, (V3){NOSE - 1.0f, .06f, 0});
    submarine_revolve(&d, glass, ND, 30, SUBMARINE_DOME);
    static const float collar[][2] = {{-.10f, .725f}, {-.09f, .79f}, {-.03f, .825f}, {.05f, .825f}, {.12f, .79f}, {.13f, .74f}};
    SPIN(&d, collar, 40, SUBMARINE_COLLAR);

    enum { NL = 17, NK = 28 };
    static const float level[NL] = {.80f, .90f, .97f, 1.04f, 1.12f, 1.22f, 1.36f, 1.50f, 1.64f, 1.78f, 1.90f, 2.00f, 2.07f, 2.115f, 2.14f, 2.15f, 2.15f};
    for (int i = 0; i < NL; i++) {
        float y = level[i], flare = expf(-(y - .84f) / .11f), cap = i < 11 ? 1 : (const float[]){.985f, .95f, .88f, .74f, .45f, 0}[i - 11];
        float le = 4.10f + .16f * (y - .9f) - .28f * flare + .10f * (1 - cap), chord = 2.45f - .24f * (y - .9f) + .75f * flare - .22f * (1 - cap);
        for (int k = 0; k <= NK; k++) {
            float q = k * 2.f / NK, side = q <= 1 ? 1 : -1, w = q <= 1 ? q : 2 - q, c = .5f - .5f * cosf(w * LG_PI);
            submarine_m[i * (NK + 1) + k] = (submarine_V){.p = {NOSE - le - c * chord, y, side * submarine_foil(c) * (.27f * 2.45f * .92f) * (1 + .9f * flare) * cap}, .u = c, .v = y};
        }
    }
    submarine_patch(f, NL, NK + 1, true, 1, SUBMARINE_SAIL);
    submarine_mast(4.78f, 2.05f, 3.12f, .060f), submarine_mast(5.20f, 2.05f, 2.78f, .085f), submarine_mast(5.62f, 2.05f, 2.56f, .050f);
    submarine_ball((V3){NOSE - 4.72f, 3.10f, 0}, .100f, SUBMARINE_MAST);
    submarine_ball((V3){NOSE - 6.02f, 2.21f, 0}, .085f, SUBMARINE_RED);
    submarine_beacon = submarine_at(f, (V3){NOSE - 6.02f, 2.21f, 0});

    float ele = submarine_s.ele, rud = submarine_s.rud;
    for (int k = -1; k <= 1; k += 2) {
        V3 out = {0, 0, k};
        submarine_fin((V3){NOSE - 4.50f, 1.52f, k * .16f}, out, 1.62f, 1.12f, .80f, .20f, .15f, 0, 1, .4f, k * ele * 1.15f, SUBMARINE_PLANE);
        submarine_fin((V3){NOSE - 10.75f, 0, k * .25f}, out, 1.05f, 1.25f, .80f, .36f, .14f, 0, .50f, .5f, 0, SUBMARINE_FIN);
        submarine_fin((V3){NOSE - 10.75f, 0, k * .25f}, out, 1.05f, 1.25f, .80f, .36f, .14f, .54f, 1, .52f, -k * ele, SUBMARINE_PLANE);
        V3 up = {0, k, 0};
        float tall = k > 0 ? 1.28f : .98f;
        submarine_fin((V3){NOSE - 10.55f, k * .25f, 0}, up, tall, 1.40f, .84f, .52f, .14f, 0, .48f, .5f, 0, SUBMARINE_FIN);
        submarine_fin((V3){NOSE - 10.55f, k * .25f, 0}, up, tall, 1.40f, .84f, .52f, .14f, .52f, 1, .50f, k * rud, SUBMARINE_PLANE);
    }

    static const float hub[][2] = {{-.12f, .20f}, {0, .235f}, {.22f, .225f}, {.42f, .17f}, {.60f, .09f}, {.70f, .02f}, {.71f, .001f}};
    submarine_F h = *f;
    h.o = submarine_prop = submarine_at(f, (V3){NOSE - 13.22f, 0, 0});
    float ct = cosf(submarine_s.turn), st = sinf(submarine_s.turn);
    h.y = add3(add3((V3){0}, f->y, ct), f->z, st), h.z = add3(add3((V3){0}, f->z, ct), f->y, -st);
    SPIN(&h, hub, 16, SUBMARINE_HUB);
    for (int b = 0; b < 7; b++) {
        enum { NR = 10, NC = 5 };
        for (int i = 0; i < NR; i++) {
            float t = i / (NR - 1.f), r = .19f + .80f * t, a = b * tau / 7 + .95f * powf(t, 1.5f), pit = atan2f(.42f, r), w = .36f * powf(sinf(LG_PI * mixf(.20f, 1, powf(t, 1.15f))) + .001f, .7f);
            for (int k = 0; k < NC; k++) {
                float q = (k / (NC - 1.f) - .5f) * w, th = a + q * cosf(pit) / r;
                submarine_m[i * NC + k] = (submarine_V){.p = {-.12f - q * sinf(pit) - .10f * t, r * cosf(th), r * sinf(th)}, .u = t, .v = k / (NC - 1.f)};
            }
        }
        submarine_patch(&h, NR, NC, false, 0, SUBMARINE_BRONZE);
    }

    static const float can[][2] = {{-.36f, .27f}, {-.33f, .335f}, {-.24f, .335f}, {-.20f, .30f}, {.06f, .29f}, {.24f, .20f}, {.30f, .001f}}, lens[][2] = {{-.42f, .001f}, {-.40f, .13f}, {-.36f, .23f}, {-.33f, .28f}};
    submarine_F l = submarine_frame(submarine_lamp, submarine_aim, f->y);
    SPIN(&l, can, 20, SUBMARINE_LAMP), SPIN(&l, lens, 20, SUBMARINE_LENS);
    submarine_F y = submarine_frame(submarine_at(f, (V3){NOSE - 1.42f, -.66f, 0}), f->y, f->x);
    static const float yoke[][2] = {{-.10f, .20f}, {.10f, .17f}, {.30f, .13f}};
    SPIN(&y, yoke, 12, SUBMARINE_LAMP);
}
static void submarine_fish(void) {
    if (!submarine_s.live)
        return;
    static const float body[][2] = {{-1.0f, .001f}, {-.985f, .07f}, {-.93f, .125f}, {-.82f, .165f}, {-.68f, .18f}, {-.2f, .18f}, {.45f, .18f}, {.72f, .15f}, {.92f, .085f}, {1.0f, .05f}};
    submarine_F f = submarine_frame(submarine_s.tp, submarine_s.td, (V3){0, 1, .2f});
    f.o = add3(f.o, (V3){1, 0, 0}, submarine_s.tox - submarine_s.bx), f.o = add3(f.o, (V3){0, -1, 0}, submarine_s.toy - submarine_s.by);
    SPIN(&f, body, 16, SUBMARINE_TORP);
    for (int k = 0; k < 4; k++) {
        float a = k * LG_PI / 2 + LG_PI / 4;
        for (int i = 0; i < 2; i++)
            for (int j = 0; j < 2; j++)
                submarine_m[i * 2 + j] = (submarine_V){.p = {-.70f - .30f * j, (.08f + .24f * i) * cosf(a), (.08f + .24f * i) * sinf(a)}, .u = 2, .v = 0};
        submarine_patch(&f, 2, 2, false, 0, SUBMARINE_SCREW);
    }
}

static float submarine_slot(float s, float a, float s0, float s1, float per, float a0, float hw, float hh, int group) {
    if (s < s0 || s > s1 || fabsf(a - a0) > hh * 1.4f)
        return 0;
    float x = (s - s0) / per;
    int n = (int)x;
    if (group && n % (group + 1) == group)
        return 0;
    x = fabsf(x - n - .5f) * per;
    return step3(hw + .03f, hw - .03f, x) * step3(hh * 1.15f, hh * .80f, fabsf(a - a0));
}
static void submarine_plate(float s, float a, float side, float *c, float *gloss, float *lift) {
    float A = fabsf(a), lw = fmaxf(.120f, 1.05f * CW / U), r = submarine_girth(s), q = (s - 2.72f) / 1.32f, k = roundf(q), d = (q - k) * 1.32f;
    int row = A < 1.0f ? 0 : A < 1.98f ? 1 : 2;
    float grit = noise(s * 5.5f + 40, a * 5 + 60), wide = fbm(s * .8f + 9, a * 1.3f + 30), tint = .84f + .30f * lattice((int)floorf(q) * 7 + row + 40, (int)side + 9) + .30f * (wide - .5f) + .16f * (grit - .5f);
    c[0] = .172f * tint, c[1] = .246f * tint, c[2] = .256f * tint;
    float boot = step3(2.12f, 2.20f, A + .05f * (grit - .5f));
    c[0] = mixf(c[0], .44f * tint, boot), c[1] = mixf(c[1], .150f * tint, boot), c[2] = mixf(c[2], .105f * tint, boot);
    float seam = q > -.6f && k <= 7 ? step3(lw * .62f, lw * .30f, fabsf(d)) : 0, lip = q > -.6f && k <= 7 ? step3(lw * .62f, lw * .30f, fabsf(d - lw)) : 0;
    float along1 = (A - 2.10f) * r;
    seam = fmaxf(seam, .8f * step3(.080f, .040f, fabsf(along1)) * (s > 1.6f && s < 12));
    float deck = step3(.46f, .41f, A) * step3(2.9f, 3.4f, s) * step3(11.0f, 9.8f, s), edge = step3(.10f, .03f, fabsf(A - .45f)) * step3(2.9f, 3.4f, s) * step3(11.0f, 9.8f, s);
    float hole = 0, ledge = submarine_slot(s, A, 7.1f, 10.9f, .62f, .97f, .17f, .06f, 0);
    ledge = fmaxf(ledge, submarine_slot(s, A, 3.0f, 10.5f, .62f, 1.93f, .17f, .06f, 4));
    float open = submarine_s.act > 0 && submarine_s.act < .75f ? 1 : 0;
    for (int n = 0; n < 2; n++) {
        float x = fabsf(s - (1.98f + .03f * n)) - .30f, y = fabsf((A - (1.18f + .46f * n)) * r) - .135f, e = fmaxf(x, y), w = fmaxf(.05f, .30f * CW / U);
        seam = fmaxf(seam, step3(w, w * .4f, fabsf(e))), lip = fmaxf(lip, step3(w, w * .4f, fabsf(fmaxf(fabsf(s - (1.98f + .03f * n)) - .30f, fabsf((A - (1.18f + .46f * n)) * r - .10f) - .135f))) * (e > 0) * .8f);
        if (n == 0 && open && e < 0)
            hole = 1;
        else if (e < 0)
            for (int z = 0; z < 3; z++)
                c[z] *= 1.45f;
    }
    float run = 0, drop = A - .84f, drip = A - 1.88f, streak = noise(s * 3.4f, 3 + side * 9);
    if (drop > 0 && s > 6.9f)
        run = step3(.50f, .86f, streak) * expf(-drop * 2.6f);
    if (drip > 0 && s > 2.9f && s < 10.5f)
        run = fmaxf(run, step3(.45f, .80f, noise(s * 3.6f + 60, 8 + side)) * expf(-drip * 3.2f));
    if (A > .5f && A < 1.7f)
        run = fmaxf(run, step3(.62f, .92f, noise(s * 2.9f + 90, 5 + side)) * .75f * expf(-(A - .5f) * 1.6f));
    run = fmaxf(run, .8f * lip * step3(.55f, .8f, grit) * step3(.5f, 1.1f, A));
    c[0] = mixf(c[0], .43f, run * .62f), c[1] = mixf(c[1], .205f, run * .62f), c[2] = mixf(c[2], .095f, run * .62f);
    for (int z = 0; z < 3; z++) {
        c[z] = mixf(c[z], c[z] * .62f, deck);
        c[z] *= (1 - .88f * seam) * (1 + .40f * lip) * (1 + .7f * edge);
        c[z] = mixf(c[z] * (1 + .9f * ledge), z ? .014f : .010f, hole * .94f);
    }
    *gloss = (1 - .55f * deck) * (1 - .9f * hole) * (1 - .7f * seam) * (1 - .5f * run) * (1 - .4f * boot), *lift = lip * .10f + ledge * .14f + edge * .10f;
}
static void submarine_light(const submarine_G *g, float x, float y, float *o) {
    static const V3 key = {-.270f, .800f, .536f}, half = {-.154f, .456f, .876f};
    float in = 1 / sqrtf(g->x * g->x + g->y * g->y + g->n * g->n + 1e-12f), c[3] = {.15f, .20f, .21f}, gloss = 1, lift = 0, em[3] = {0}, shut = 1;
    V3 n = {g->x * in, g->y * in, g->n * in};
    float k = (FAR * U - g->z) / (FAR * U);
    V3 p = {(x - submarine_s.bx) * k, (submarine_s.by - y) * k, g->z};
    switch (g->mat) {
    case SUBMARINE_HULL: {
        submarine_plate(g->u, g->v, g->v > 0, c, &gloss, &lift);
        float ax = fabsf(g->u - 5.3f), av = fabsf(g->v);
        shut = 1 - .55f * step3(1.75f, 1.05f, ax) * step3(.85f, .28f, av);
        break;
    }
    case SUBMARINE_SAIL: {
        float t = .92f + .22f * (noise(g->u * 9 + 4, g->v * 7) - .5f), w = fmaxf(.022f, .30f * CW / U / 2.4f);
        float seam = fmaxf(step3(w, w * .4f, fabsf(g->u - .36f)), step3(w, w * .4f, fabsf(g->u - .70f))) * (g->v > 1.08f && g->v < 2.02f), band = step3(.055f, .025f, fabsf(g->v - 1.30f)), lip = step3(.05f, .02f, fabsf(g->v - 1.22f));
        c[0] = .178f * t, c[1] = .252f * t, c[2] = .262f * t;
        float run = step3(.55f, .85f, noise(g->u * 22, 7)) * step3(1.25f, .95f, g->v) * .6f;
        c[0] = mixf(c[0], .40f, run), c[1] = mixf(c[1], .19f, run), c[2] = mixf(c[2], .09f, run);
        for (int z = 0; z < 3; z++)
            c[z] *= (1 - .72f * fmaxf(seam, band)) * (1 + .6f * lip);
        float q = (g->u - .055f) / .080f, m = q - floorf(q) - .5f;
        if (q > 0 && q < 3 && fabsf(m) < .30f && fabsf(g->v - 1.88f) < .075f)
            em[0] = 1.05f, em[1] = .66f, em[2] = .28f;
        shut = (.55f + .45f * step3(.92f, 1.25f, g->v)) * (1 - .45f * step3(1.50f, 1.40f, g->v) * step3(1.05f, 1.30f, g->v) * step3(.62f, .50f, g->u) * step3(.04f, .14f, g->u));
        break;
    }
    case SUBMARINE_COLLAR: {
        float q = g->v * 14 / tau, bolt = fabsf(q - floorf(q) - .5f);
        c[0] = .26f, c[1] = .33f, c[2] = .33f, gloss = 1.3f;
        if (bolt < .16f)
            c[0] = .08f, c[1] = .10f, c[2] = .10f;
        break;
    }
    case SUBMARINE_PLANE:
    case SUBMARINE_FIN: {
        float t = .90f + .24f * (noise(g->u * 6 + 14, g->v * 6) - .5f), rim = step3(.90f, .98f, g->v) + step3(.10f, .02f, g->u);
        c[0] = .165f * t, c[1] = .235f * t, c[2] = .245f * t;
        for (int z = 0; z < 3; z++)
            c[z] *= (g->mat == SUBMARINE_PLANE ? 1.5f : 1.1f) * (1 + .8f * sat(rim)) * (1 - .5f * step3(.05f, .02f, fabsf(g->v - .45f)));
        break;
    }
    case SUBMARINE_BRONZE:
        c[0] = .82f, c[1] = .49f, c[2] = .17f, gloss = 1.8f, em[0] = .13f, em[1] = .072f, em[2] = .020f;
        for (int z = 0; z < 3; z++)
            c[z] *= (.50f + .70f * g->u) * (g->v < .15f ? 1.5f : g->v > .75f ? .55f : .95f);
        break;
    case SUBMARINE_HUB:
        c[0] = .50f, c[1] = .33f, c[2] = .15f, gloss = 1.5f;
        break;
    case SUBMARINE_MAST:
        c[0] = .26f, c[1] = .34f, c[2] = .35f;
        break;
    case SUBMARINE_LAMP:
        c[0] = .24f, c[1] = .30f, c[2] = .30f, gloss = 1.3f;
        if (g->u > -.20f && g->u < -.12f)
            c[0] = c[1] = c[2] = .05f;
        break;
    case SUBMARINE_LENS:
        o[0] = 1.25f, o[1] = 1.55f, o[2] = 1.45f;
        return;
    case SUBMARINE_RED:
        o[0] = 1.5f, o[1] = .16f, o[2] = .10f;
        return;
    case SUBMARINE_TORP:
        c[0] = .30f, c[1] = .36f, c[2] = .34f;
        if (g->u < -.68f)
            c[0] = .55f, c[1] = .22f, c[2] = .09f;
        else if (fabsf(g->u + .1f) < .07f || fabsf(g->u - .45f) < .05f)
            c[0] = c[1] = c[2] = .07f;
        break;
    case SUBMARINE_SCREW:
        c[0] = .45f, c[1] = .30f, c[2] = .13f;
        break;
    case SUBMARINE_DOME: {
        float th = -g->u / (.74f * .98f), pole = acosf(sat(th)), rib = g->v * 6 / tau, w = fabsf(rib - floorf(rib) - .5f) / 6 * tau * sinf(pole) * .74f, lw = fmaxf(.055f, .66f * CW / U);
        float frame = fmaxf(step3(lw, lw * .45f, w) * step3(.55f, .62f, pole), step3(lw * 1.2f, lw * .5f, fabsf(pole - .60f) * .74f));
        float a = n.x, b = n.y, deep = n.z, floor0 = step3(-.30f, -.40f, b + .05f * a), glow = .72f + 1.75f * expf(-(sq(a * 1.1f + .1f) + sq(b - .20f)) * 3.0f);
        bool screen = b < -.42f && b > -.62f && fabsf(a) < .5f && fmodf(a + 3, .24f) > .10f;
        glow *= (.45f + .55f * deep) * (1 - .45f * floor0) * (1 - .90f * frame);
        float nh = sat(DOT(n, half)), edge = sq(1 - deep), metal = frame * (.10f + .30f * sat(DOT(n, key)));
        nh *= nh, nh *= nh, nh *= nh, nh *= nh, nh *= nh;
        o[0] = glow * 1.75f + metal * .75f + nh * .95f + .10f * edge + (screen ? .06f : 0);
        o[1] = glow * .98f + metal + nh * 1.05f + .40f * edge + (screen ? .40f : 0);
        o[2] = glow * .34f + metal + nh * 1.05f + .38f * edge + (screen ? .38f : 0);
        if (submarine_ray[7] > 0) {
            float far = hypotf(x - submarine_s.px, y - submarine_s.py), ring = submarine_ray[7] * expf(-sq((far - submarine_ray[6]) / (.55f * U)));
            o[0] += ring * .1f, o[1] += ring * .3f, o[2] += ring * .3f;
        }
        return;
    }
    }
    float nk = sat(DOT(n, key)), nh = sat(DOT(n, half)), rim = 1 - sat(n.z), up = sat(n.y * .8f + .2f);
    float sheen = nh * nh;
    sheen *= sheen, sheen *= sheen, sheen *= sheen;
    float spark = sheen * sheen;
    spark *= spark;
    rim *= rim * rim;
    float strip = expf(-sq((n.y - .64f) / .085f)) * step3(.25f, .60f, n.z) * (g->mat == SUBMARINE_HULL || g->mat == SUBMARINE_TORP ? 1 : .4f), wave = n.y > .15f ? noise(p.x / U * 1.7f + submarine_s.bx / U * 1.7f + lg_time * .35f + 200, p.z / U * 1.7f - lg_time * .22f + 90) : 0;
    wave = sq(sat(1 - fabsf(wave - .5f) * 5.5f)) * sat(n.y) * .34f;
    float sky = (.58f + .42f * n.y + .22f * n.z) * shut, sun = (2.55f * nk * sqrtf(nk) + 1.5f * wave) * shut;
    float gl = gloss * shut * (.42f * sheen + .80f * spark + .75f * strip * (.55f + 1.8f * wave)), e = rim * (.24f + .72f * up) * gloss;
    V3 to = add3(submarine_nose, p, -1);
    float r2 = DOT(to, to) / sq(U), warm = (g->mat >= SUBMARINE_TORP ? .3f : .95f) / (1 + r2 * 1.1f) * sat(.45f + .8f * DOT(n, UNIT(to)));
    to = add3(add3(submarine_lamp, submarine_aim, .55f * U), p, -1), r2 = DOT(to, to) / sq(U);
    float beam = g->mat == SUBMARINE_LAMP ? 0 : 1.5f / (1 + r2 * 2.2f) * sat(.25f + DOT(n, UNIT(to)));
    to = add3(submarine_beacon, p, -1), r2 = DOT(to, to) / sq(U);
    float red = .55f / (1 + r2 * 7) * sat(.4f + DOT(n, UNIT(to)));
    float ring = 0;
    if (submarine_s.ping > 0) {
        Point s = P(x - submarine_s.px, y - submarine_s.py);
        float far = hypotf(s.x, s.y);
        ring = (expf(-sq((far - submarine_ray[6]) / (.55f * U))) + .28f * (far < submarine_ray[6]) * expf(-(submarine_ray[6] - far) / (3 * U))) * submarine_ray[7];
    }
    o[0] = c[0] * (sky * .92f + sun * .90f + lift + warm * 2.6f + beam * 1.6f + red * 3 + ring * 2.2f) + gl * .80f + e * .30f + em[0] + ring * .10f;
    o[1] = c[1] * (sky + sun + lift + warm * 1.55f + beam * 2.0f + red * .3f + ring * 4.0f) + gl + e * .82f + em[1] + ring * .30f;
    o[2] = c[2] * (sky + sun * .98f + lift + warm * .62f + beam * 1.9f + red * .2f + ring * 3.9f) + gl * .97f + e * .78f + em[2] + ring * .28f;
    for (int z = 0; z < 3; z++)
        o[z] *= 1.18f;
    if (g->mat >= SUBMARINE_TORP)
        return;
    float haze = sat(.02f - g->z / U * .030f);
    o[0] = mixf(o[0], .012f, haze), o[1] = mixf(o[1], .050f, haze), o[2] = mixf(o[2], .048f, haze);
}

static void submarine_bubble(float x, float y, float vx, float vy, float life, float r, float l) {
    submarine_b[submarine_s.next] = (submarine_B){x, y, vx, vy, 0, life, r, l};
    submarine_s.next = (submarine_s.next + 1) % BUB;
}
static float submarine_dice(void) {
    static uint32_t seed = 9;
    return rand1(seed = seed * 1664525u + 1013904223u);
}
static float submarine_room(int side, float *cx) {
    float want = 11.6f * U, m = 6.0f * U;
    *cx = submarine_lim(mx - side * want, m, PW - m);
    return fmaxf(0, want - side * (mx - *cx)) / U;
}
static void submarine_pose(void) {
    float cy = cosf(submarine_s.yaw), sy = sinf(submarine_s.yaw), cp = cosf(submarine_s.pit), sp = sinf(submarine_s.pit), cr = cosf(submarine_s.roll), sr = sinf(submarine_s.roll);
    V3 f = {cy * cp, sp, sy * cp}, w = {0, .974f, .227f}, up = UNIT(add3(w, f, -DOT(w, f))), rt = CROSS(f, up);
    submarine_f = (submarine_F){{0}, f, add3(add3((V3){0}, up, cr), rt, sr), add3(add3((V3){0}, rt, cr), up, -sr)};
}
static V3 submarine_target(float deep, V3 from) {
    float k = (FAR * U - deep) / (FAR * U);
    return add3((V3){(mx - submarine_s.bx) * k, (submarine_s.by - my) * k, deep}, from, -1);
}
static void submarine_step(float h) {
    float k = 1 - expf(-h / .035f), cx, other;
    submarine_s.time += h, submarine_s.gx += (mx - submarine_s.gx) * k, submarine_s.gy += (my - submarine_s.gy) * k;
    float now0 = submarine_room(submarine_s.side, &cx), then = submarine_room(-submarine_s.side, &other), behind = submarine_s.side * (submarine_s.x - mx) / U;
    submarine_s.flip = now0 > then + 4.3f || (behind > 1.5f && then < 3.2f) ? submarine_s.flip + h : 0;
    if (submarine_s.flip > .07f)
        submarine_s.side = -submarine_s.side, submarine_s.flip = 0;
    submarine_room(submarine_s.side, &cx);
    float y = my + (PH * .54f - my) * .40f;
    y = submarine_lim(y, fmaxf(PH * .06f + 3.5f * U, 3.9f * U), PH - 3.4f * U);
    const float w = 4.7f;
    float ax = w * w * (cx - submarine_s.x) - 2 * w * submarine_s.vx, ay = w * w * (y - submarine_s.y) - 2 * w * submarine_s.vy;
    submarine_s.vx += ax * h, submarine_s.vy += ay * h, submarine_s.x += submarine_s.vx * h, submarine_s.y += submarine_s.vy * h;
    submarine_s.bx = submarine_s.x, submarine_s.by = submarine_s.y + .0013f * PH * sinf(submarine_s.time * .9f);
    V3 t = submarine_target(6.7f * U, (V3){0});
    float ty = atan2f(t.z, t.x), tp = submarine_lim(atan2f(t.y, hypotf(t.x, t.z)), -.52f, .52f);
    const float q = 8.5f;
    submarine_s.yv += (q * q * (ty - submarine_s.yaw) - 2 * q * submarine_s.yv) * h, submarine_s.yv = submarine_lim(submarine_s.yv, -4.6f, 4.6f), submarine_s.yaw += submarine_s.yv * h;
    submarine_s.pv += (q * q * (tp - submarine_s.pit) - 2 * q * submarine_s.pv) * h, submarine_s.pv = submarine_lim(submarine_s.pv, -2.6f, 2.6f), submarine_s.pit += submarine_s.pv * h;
    submarine_err = hypotf(ty - submarine_s.yaw, tp - submarine_s.pit);
    float fast = 1 - expf(-h / .045f);
    submarine_s.rud += (submarine_lim((ty - submarine_s.yaw) * 2.2f + .1f * submarine_s.yv, -.62f, .62f) - submarine_s.rud) * fast;
    submarine_s.ele += (submarine_lim((tp - submarine_s.pit) * 3.2f - (y - submarine_s.y) / U * .20f, -.55f, .55f) - submarine_s.ele) * fast;
    submarine_s.roll += (submarine_lim(-submarine_s.yv * .11f, -.30f, .30f) - submarine_s.roll) * (1 - expf(-h / .16f));
    float cf = cosf(submarine_s.yaw), go = (submarine_s.vx * cf + .35f * ax * h * 12 * cf) / U, thrust = submarine_lim(go * .16f, -1, 1);
    submarine_s.spin += ((fabsf(thrust) < .03f ? .55f : .55f + 9.5f * thrust) - submarine_s.spin) * (1 - expf(-h / .14f));
    submarine_s.turn = fmodf(submarine_s.turn + submarine_s.spin * h, tau);

    submarine_pose();
    V3 stern = submarine_at(&submarine_f, (V3){NOSE - 13.6f, 0, 0});
    float speed = hypotf(submarine_s.vx, submarine_s.vy), hard = sat(fabsf(thrust) * 1.6f) * step3(.30f, .75f, hypotf(submarine_f.x.x, submarine_f.x.y)), jet = (thrust < 0 ? -1.5f : 4.5f) * hard * U, path = hypotf(speed, jet) * h;
    if (hard > .10f) {
        int n = MIN(14, 1 + (int)(path / (.055f * U)));
        for (int i = 0; i < n; i++) {
            float v = (i + submarine_dice()) / n, a = submarine_s.coil + path * v / (2.6f * U) * tau;
            Point p = submarine_see(stern);
            p = P(p.x - submarine_s.vx * h * v, p.y - submarine_s.vy * h * v);
            for (int s = 0; s < 2; s++) {
                float c = cosf(a + s * LG_PI), d = sinf(a + s * LG_PI), r = .66f * U;
                V3 o = add3(add3((V3){0}, submarine_f.y, c * r), submarine_f.z, d * r);
                submarine_bubble(p.x + o.x, p.y - o.y, -submarine_f.x.x * jet + (submarine_dice() - .5f) * .45f * U, submarine_f.x.y * jet + (submarine_dice() - .5f) * .45f * U, .9f + .9f * submarine_dice(), 1, hard * (.62f + .38f * sat(o.z / r + .4f)));
            }
            if (submarine_dice() < .6f)
                submarine_bubble(p.x + (submarine_dice() - .5f) * .7f * U, p.y + (submarine_dice() - .5f) * .7f * U, -submarine_f.x.x * jet * .6f + (submarine_dice() - .5f) * .7f * U, submarine_f.x.y * jet * .6f + (submarine_dice() - .6f) * .7f * U, .5f + 1.4f * submarine_dice(), .6f, hard * .55f);
        }
        submarine_s.coil = fmodf(submarine_s.coil + path / (2.6f * U) * tau, tau);
    } else if (submarine_dice() < h * 5) {
        Point p = submarine_see(submarine_prop);
        submarine_bubble(p.x + (submarine_dice() - .5f) * .9f * U, p.y - submarine_dice() * .6f * U, 0, -.5f * U, 1.6f + submarine_dice(), .5f, .42f);
    }
    for (int i = 0; i < BUB; i++) {
        submarine_B *b = submarine_b + i;
        if (b->age >= b->life)
            continue;
        b->age += h, b->vx *= 1 - 1.7f * h, b->vy += (-.55f * U - b->vy) * 1.1f * h, b->x += b->vx * h, b->y += b->vy * h;
    }

    if (submarine_s.ping > 0 && (submarine_s.ping += h) > 1.5f)
        submarine_s.ping = 0;
    if (submarine_s.act > 0) {
        submarine_s.act += h;
        if (!submarine_s.shot && submarine_s.act > .22f) {
            float side = submarine_f.z.z > 0 ? 1 : -1;
            submarine_s.shot = submarine_s.live = true, submarine_s.past = false, submarine_s.tgone = 0, submarine_s.tv = 5 * U, submarine_s.tcoil = 0;
            submarine_s.tp = submarine_at(&submarine_f, (V3){NOSE - 2.3f, .34f, side * .72f}), submarine_s.td = UNIT(add3(submarine_f.x, submarine_f.z, side * .16f));
            submarine_s.tox = submarine_s.bx, submarine_s.toy = submarine_s.by, submarine_s.tq = submarine_target(-1.0f * U, (V3){0});
        }
        if (submarine_s.live) {
            V3 to = add3(submarine_s.tq, submarine_s.tp, -1);
            submarine_s.tv += (34 * U - submarine_s.tv) * (1 - expf(-h / .75f));
            if (DOT(to, submarine_s.td) < .25f * U)
                submarine_s.past = true;
            if (!submarine_s.past)
                submarine_s.td = UNIT(add3(submarine_s.td, UNIT(to), h * 9));
            else
                submarine_s.tgone += h * submarine_s.tv / U;
            submarine_s.tp = add3(submarine_s.tp, submarine_s.td, submarine_s.tv * h);
            float gone = sat(submarine_s.tgone / 9), step = submarine_s.tv * h;
            int n = MIN(8, 1 + (int)(step / (.10f * U)));
            for (int i = 0; i < n; i++) {
                V3 b = add3(submarine_s.tp, submarine_s.td, -1.05f * U - step * i / n);
                b.x += submarine_s.tox - submarine_s.bx, b.y -= submarine_s.toy - submarine_s.by;
                Point p = submarine_see(b);
                float a = submarine_s.tcoil + i * .5f;
                submarine_bubble(p.x + cosf(a) * .05f * U, p.y + sinf(a) * .16f * U, (submarine_dice() - .5f) * .3f * U, (submarine_dice() - .5f) * .3f * U, .5f + .8f * submarine_dice(), 1, (1 - gone) * .9f);
            }
            submarine_s.tcoil += n * .5f;
            if (gone >= 1)
                submarine_s.live = false;
        }
        if (submarine_s.act > 3 || (submarine_s.act > 1.5f && !submarine_s.live))
            submarine_s.act = 0, submarine_s.live = false;
    }
}
static void submarine_shake(float dt) {
    float *h = submarine_s.h[submarine_s.hist = (submarine_s.hist + 1) % HIST], path = 0;
    h[0] = submarine_s.time, h[1] = mx, h[2] = my;
    submarine_s.arm = lg_flick(1e9f, .35f) ? .6f : submarine_s.arm - dt;
    if (submarine_s.arm <= 0 || submarine_s.act > 0)
        return;
    const float *was = h;
    for (int k = 1; k < HIST; k++) {
        const float *q = submarine_s.h[(submarine_s.hist + HIST - k) % HIST];
        if (q[0] < submarine_s.time - .55f)
            break;
        path += hypotf(q[1] - was[1], q[2] - was[2]), was = q;
        if (path > .10f * PW && hypotf(q[1] - mx, q[2] - my) < .25f * path && hypotf(q[1] - mx, q[2] - my) < .09f * PW) {
            Point p = submarine_see(submarine_nose);
            submarine_s.act = submarine_s.ping = 1e-3f, submarine_s.shot = false, submarine_s.arm = 0, submarine_s.px = p.x, submarine_s.py = p.y;
            return;
        }
    }
}
static float submarine_beam(float x, float y) {
    const float *q = submarine_ray;
    float a = (x - q[0]) * q[2] + (y - q[1]) * q[3], b = (y - q[1]) * q[2] - (x - q[0]) * q[3], w0 = .27f * U, w = w0 + fmaxf(a, 0) * .165f, e = sq(b / w);
    if (a < -w0 || e > 5)
        return 0;
    float past = a - q[4], end = past > 0 ? expf(-sq(past / (.24f * q[4] + 1.3f * U))) : 1;
    return (.95f * (expf(-1.5f * e) - .0006f) + .80f * expf(-7 * e)) * powf(w0 / w, .60f) * end * sat((a + w0) / w0) * expf(-fmaxf(a, 0) / (26 * U));
}
static void submarine_water(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH;
            field[0][k] = fbm(x * 2.2f + 4, y * 3.0f + 9), field[1][k] = fbm(x * 5.5f + 40, y * 6.5f + 70);
            field[3][k] = atan2f(x - .36f * PW / PH, y + .55f);
        }
}
static void submarine_vents(void) {
    const int ny = 3 * submarine_ss, nx = 2 * submarine_ss;
    float side = submarine_f.z.z > 0 ? 1 : -1;
    for (int row = 0; row < 2; row++)
        for (int n = 0; n < (row ? 12 : 6); n++) {
            float s = (row ? 3.31f : 7.41f) + .62f * n, a = row ? 1.72f : .78f, r = submarine_girth(s);
            if (row && n % 5 == 4)
                continue;
            V3 q = {NOSE - s, submarine_line(s) + r * cosf(a), side * r * sinf(a)}, p = submarine_at(&submarine_f, q), m = submarine_way(&submarine_f, (V3){0, cosf(a), side * sinf(a)});
            Point o = submarine_see(p), e = submarine_see(submarine_at(&submarine_f, (V3){q.x + .34f, q.y, q.z}));
            int wide = MAX(1, (int)(hypotf(e.x - o.x, e.y - o.y) / CW + .35f)), tall = MAX(1, (int)(.13f * U / CH + .4f)), i0 = (int)floorf(o.x / CW - .5f * (wide - 1)), j0 = (int)floorf(o.y / CH - .5f * (tall - 1));
            if (m.z < .25f || U < 30)
                continue;
            for (int j = j0; j < j0 + tall; j++)
                for (int i = i0; i < i0 + wide; i++) {
                    if (i < 0 || j < 0 || i >= GW || j >= GH)
                        continue;
                    const submarine_G *g = submarine_g + ((size_t)j * ny + ny / 2) * GW * nx + i * nx + nx / 2;
                    if (g->mat == SUBMARINE_HULL && fabsf(g->z - p.z) < .45f * U)
                        cell(i, j, '%', .055f, .125f, .125f);
                }
        }
}
static void submarine_show(int i, int j, const float *c, float lum) {
    float want = submarine_lim(.185f + .34f * sqrtf(fmaxf(lum, 0)) + .035f * (grain[j * GW + i] - .5f), 0, .999f);
    int g = submarine_pick[(int)(want * 63.9f)];
    float in = .50f / submarine_ri[g], R = c[0] * in, G = c[1] * in, B = c[2] * in;
    tone(&R, &G, &B);
    cell(i, j, submarine_ramp[g], R, G, B);
}

static void submarine(bool first) {
    float dt = lg_clock(first);
    if (first) {
        U = fminf(PH * .755f, PW * .425f) / 13.5f, submarine_ss = (float)PW * PH > 5e6f ? 1 : 2;
        size_t n = (size_t)GW * GH * 6 * submarine_ss * submarine_ss;
        free(submarine_g);
        if (!(submarine_g = malloc(n * sizeof *submarine_g)))
            exit(1);
        for (size_t k = 0; k < n; k++)
            submarine_g[k].z = -1e9f;
        submarine_box[0] = GW, submarine_box[1] = GH, submarine_box[2] = submarine_box[3] = -1;
        for (int k = 0; k < (int)sizeof submarine_set - 1; k++) {
            submarine_ink[k][6] = 0;
            for (int z = 0; z < 6; z++) {
                float sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[submarine_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x] * (x == (z % 2 ? 0 : 3) ? .5f : 1);
                submarine_ink[k][z] = .172f + .828f * sum / (14 * 255.f), submarine_ink[k][6] += submarine_ink[k][z] / 6;
            }
        }
        for (int k = 0; k < (int)sizeof submarine_ramp - 1; k++) {
            float sum = 0;
            for (int y = 0; y < CH; y++)
                for (int x = 0; x < CW; x++)
                    sum += font[submarine_ramp[k] - 32][y][x];
            submarine_ri[k] = .172f + .828f * sum / (255.f * CW * CH);
        }
        for (int q = 0; q < 64; q++) {
            float best = 9;
            for (int k = 0; k < (int)sizeof submarine_ramp - 1; k++)
                if (fabsf(submarine_ri[k] - q / 63.f) < best)
                    best = fabsf(submarine_ri[k] - q / 63.f), submarine_pick[q] = k;
        }
        submarine_water();
        memset(&submarine_s, 0, sizeof submarine_s), memset(submarine_b, 0, sizeof submarine_b);
        submarine_s.side = mx > PW * .5f ? 1 : -1, submarine_s.gx = mx, submarine_s.gy = my, submarine_s.x = mx - submarine_s.side * 13 * U, submarine_s.y = PH * .5f;
        submarine_s.yaw = submarine_s.side > 0 ? .5f : LG_PI - .5f, submarine_s.time = 1;
        for (int k = 0; k < 200; k++)
            submarine_step(.0167f);
    }
    submarine_shake(dt);
    for (float left = dt; left > 1e-5f; left -= .0167f)
        submarine_step(fminf(left, .0167f));

    const int ss = submarine_ss, nx = 2 * ss, ny = 3 * ss, wide = GW * nx;
    for (int j = submarine_box[1] * ny; j < (submarine_box[3] + 1) * ny; j++)
        for (int i = submarine_box[0] * nx; i < (submarine_box[2] + 1) * nx; i++)
            submarine_g[(size_t)j * wide + i].z = -1e9f;
    submarine_box[0] = GW, submarine_box[1] = GH, submarine_box[2] = submarine_box[3] = -1;
    submarine_ext[0] = submarine_ext[1] = 1e9f, submarine_ext[2] = submarine_ext[3] = -1e9f;
    submarine_pose();
    submarine_nose = submarine_at(&submarine_f, (V3){NOSE - .7f, .06f, 0});
    submarine_lamp = submarine_at(&submarine_f, (V3){NOSE - 1.42f, -1.16f, 0});
    submarine_aim = UNIT(submarine_target(6.7f * U, submarine_lamp));
    submarine_build(), submarine_fish();

    float *q = submarine_ray, t = lg_time;
    Point lens = submarine_see(add3(submarine_lamp, submarine_aim, .40f * U)), dome = submarine_see(submarine_nose), red = submarine_see(submarine_beacon);
    q[0] = lens.x, q[1] = lens.y, q[4] = hypotf(mx - lens.x, my - lens.y);
    q[2] = q[4] > 1 ? (mx - lens.x) / q[4] : 1, q[3] = q[4] > 1 ? (my - lens.y) / q[4] : 0;
    q[6] = PH * 1.05f * submarine_s.ping * (1 - .16f * submarine_s.ping), q[7] = submarine_s.ping > 0 ? sq(sat(1 - submarine_s.ping / 1.5f)) * 1.25f : 0;
    submarine_fade = 1 - sat(submarine_s.tgone / 9);

    float *spot = field[2], *bub = field[4], *pop = field[5];
    memset(spot, 0, sizeof(float) * GW * GH), memset(bub, 0, sizeof(float) * GW * GH), memset(pop, 0, sizeof(float) * GW * GH);
    int flakes = MIN(1700, PW * (PH / 1400) + PW * PH / 2100);
    for (int n = 0; n < flakes; n++) {
        float z = .35f + .65f * rand1(n * 5 + 11), fx = rand1(n * 3 + 500) + t * .0016f * z + .004f * sinf(t * .35f + n) - (mx / PW - .5f) * .012f * z, fy = rand1(n * 7 + 900) + t * .0055f * z - (my / PH - .5f) * .012f * z;
        float x = (fx - floorf(fx)) * PW, y = (fy - floorf(fy)) * PH;
        int i = (int)(x / CW), j = (int)(y / CH);
        if (i >= GW || j >= GH)
            continue;
        float l = .050f * z + 2.3f * submarine_beam(x, y) * (.40f + .60f * z);
        if (q[7] > 0)
            l += .8f * q[7] * expf(-sq((hypotf(x - submarine_s.px, y - submarine_s.py) - q[6]) / (.6f * U)));
        spot[j * GW + i] = fmaxf(spot[j * GW + i], l);
    }
    for (int n = 0; n < BUB; n++) {
        const submarine_B *b = submarine_b + n;
        if (b->age >= b->life || b->x < 0 || b->y < 0 || b->x >= PW || b->y >= PH)
            continue;
        float v = b->age / b->life;
        float gain = b->l * b->r * (1 - v) * sat(v * 14 + .4f), fx = b->x / CW - .5f, fy = b->y / CH - .5f;
        int i = (int)floorf(fx), j = (int)floorf(fy);
        fx -= i, fy -= j;
        for (int z = 0; z < 4; z++)
            if (i + (z & 1) >= 0 && i + (z & 1) < GW && j + z / 2 >= 0 && j + z / 2 < GH)
                bub[(j + z / 2) * GW + i + (z & 1)] += gain * (z & 1 ? fx : 1 - fx) * (z / 2 ? fy : 1 - fy);
        if (n % 7 == 0 && gain > .12f)
            pop[(int)(b->y / CH) * GW + (int)(b->x / CW)] = gain;
    }

    const int sx = (int)(t * 7);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, murk = field[0][k] - .5f;
            float top = sq(sat(1 - v * .92f)), ang = field[3][k], shaft = v < .8f && fabsf(ang) < .95f ? noise(ang * 13 + 40 + t * .02f, 3 + t * .035f) * noise(ang * 29 + 70 - t * .03f, 9) : 0;
            shaft = step3(.20f, .62f, shaft) * sq(sat(1 - v * 1.25f)) * step3(.95f, .35f, fabsf(ang));
            float bl = submarine_beam(x, y), base = .048f + .135f * top + .055f * murk * (.6f + top) + .085f * shaft, w[3] = {base * .20f, base * 1.0f, base * .84f};
            if (bl > .002f) {
                int a = (i + sx) % (2 * GW), b = (a + 1) % (2 * GW);
                a = a < GW ? a : 2 * GW - 1 - a, b = b < GW ? b : 2 * GW - 1 - b;
                bl *= .50f + 1.15f * mixf(field[1][j * GW + a], field[1][j * GW + b], t * 7 - floorf(t * 7));
                float far = sat(((x - q[0]) * q[2] + (y - q[1]) * q[3]) / (11 * U));
                w[0] += bl * mixf(.66f, .26f, far), w[1] += bl * mixf(1.0f, .86f, far), w[2] += bl * mixf(.92f, .80f, far);
            }
            float e = (sq(x - q[0]) + sq(y - q[1])) / sq(U), halo = e < 9 ? .80f * expf(-e * 5.5f) + .16f * expf(-e * .9f) : 0, d = (sq(x - dome.x) + sq(y - dome.y)) / sq(U), warm = d < 12 ? .30f * expf(-d * .62f) : 0;
            float r = (sq(x - red.x) + sq(y - red.y)) / sq(U), rl = r < 1 ? .30f * expf(-r * 16) + .05f * expf(-r * 5) : 0;
            float glow[3] = {halo * .75f + warm + rl, halo + warm * .55f + rl * .10f, halo * .93f + warm * .20f + rl * .07f};
            if (q[7] > 0) {
                float far = hypotf(x - submarine_s.px, y - submarine_s.py) - q[6], rim = fminf(fminf(x, PW - x), fminf(y, PH - y)) / PH;
                float c = (expf(-sq(far / (.0085f * PH))) * .85f + (far < 0 ? .10f * expf(far / (.05f * PH)) : 0)) * q[7] * step3(.01f, .16f, rim);
                glow[0] += c * .34f, glow[1] += c * .95f, glow[2] += c * .92f;
            }
            float mist = bub[k] > .01f ? .80f * (1 - expf(-.80f * bub[k])) : 0;
            w[0] += mist * .62f, w[1] += mist, w[2] += mist * .95f;
            for (int z = 0; z < 3; z++)
                w[z] += glow[z];
            float s[6][3], lum[6], C[3] = {0}, mean = 0;
            int solid = 0;
            if (i >= submarine_box[0] && i <= submarine_box[2] && j >= submarine_box[1] && j <= submarine_box[3]) {
                const float part = 1.f / (ss * ss);
                for (int z = 0; z < 6; z++) {
                    s[z][0] = s[z][1] = s[z][2] = 0;
                    for (int m = 0; m < ss * ss; m++) {
                        int gi = i * nx + (z & 1) * ss + m % ss, gj = j * ny + z / 2 * ss + m / ss;
                        const submarine_G *g = submarine_g + (size_t)gj * wide + gi;
                        if (g->z < -1e8f) {
                            for (int a = 0; a < 3; a++)
                                s[z][a] += w[a] * part;
                            continue;
                        }
                        float o[3], over = -1e9f, cut = 1;
                        submarine_light(g, (gi + .5f) * CW / nx, (gj + .5f) * CH / ny, o);
                        if (gi > 1 && gi < wide - 2 && gj > 1 && gj < GH * ny - 2)
                            over = fmaxf(fmaxf(g[-1].z, g[1].z), fmaxf(g[-wide].z, g[wide].z));
                        if (over > g->z + .16f * U)
                            cut = .40f;
                        float fade = g->mat >= SUBMARINE_TORP ? submarine_fade : 1;
                        for (int a = 0; a < 3; a++)
                            s[z][a] += mixf(w[a], o[a] * cut + .30f * bl + .35f * glow[a], fade) * part;
                        solid++;
                    }
                }
            }
            float full = solid / (6.f * ss * ss), clear = sat(1 - full * 2.2f), fleck = spot[k] * clear;
            if (!solid) {
                float lw = w[0] * .30f + w[1] * .54f + w[2] * .16f;
                if (pop[k] > 0) {
                    float l = fminf(1.1f, lw * 1.4f + .30f + .75f * pop[k]);
                    cell(i, j, pop[k] > .5f ? 'o' : pop[k] > .25f ? '*' : '.', l * .82f, l * 1.0f, l * .98f);
                } else if (fleck > .035f && fleck > lw * .6f) {
                    float l = fminf(1.2f, lw * 1.6f + fleck * 1.15f);
                    cell(i, j, fleck > .42f ? '*' : fleck > .14f ? '+' : '.', l * .62f, l * 1.0f, l * .92f);
                } else
                    submarine_show(i, j, w, lw);
                continue;
            }
            for (int z = 0; z < 6; z++) {
                lum[z] = s[z][0] * .30f + s[z][1] * .54f + s[z][2] * .16f, mean += lum[z] / 6;
                for (int a = 0; a < 3; a++)
                    C[a] += s[z][a] / 6;
            }
            float hi = 0, lo = 9;
            for (int z = 0; z < 6; z++)
                hi = fmaxf(hi, lum[z]), lo = fminf(lo, lum[z]);
            if (full > .99f && hi - lo < .62f * mean) {
                submarine_show(i, j, C, mean * 1.1f + .04f);
                continue;
            }
            float want = .26f + .40f * sqrtf(mean) + .05f * (grain[k] - .5f), best = 1e9f, gain = 1, peak = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f, cap = 1.15f * mean / peak;
            int pick = 0;
            for (int n = 1; n < (int)sizeof submarine_set - 1; n++) {
                const float *ink = submarine_ink[n];
                float a = 0, b = 0, err = 0;
                for (int z = 0; z < 6; z++)
                    a += lum[z] * ink[z], b += ink[z] * ink[z];
                float l = fminf(a / b, cap / .50f);
                for (int z = 0; z < 6; z++)
                    err += sq(lum[z] - l * ink[z]);
                err = err / (6 * mean * mean + 1e-4f) + .50f * sq(ink[6] - want);
                if (err < best)
                    best = err, pick = n, gain = l;
            }
            float up = gain * .62f / (mean + 1e-4f), R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, submarine_set[pick], R, G, B);
        }
    submarine_vents();
}
#undef U
#undef DOT
#undef UNIT
#undef CROSS
#undef NOSE
#undef FAR
#undef RING
#undef ROWS
#undef HIST
#undef BUB
#undef SPIN
