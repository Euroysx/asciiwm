#define RING 28
#define ROWS 64
#define U hummingbird_u
#define DOT hummingbird_dot
#define UNIT hummingbird_unit
#define CROSS hummingbird_cross
enum { HUMMINGBIRD_SKIN, HUMMINGBIRD_BILL, HUMMINGBIRD_EYE, HUMMINGBIRD_TAIL, HUMMINGBIRD_FOOT, HUMMINGBIRD_TONGUE };
typedef struct {
    float z, x, y, n, u, v, seed;
    int mat;
} hummingbird_G;
typedef struct {
    float d, r, g, b, c, s;
} hummingbird_W;
typedef struct {
    float x, y, z, u, v;
    V3 n;
} hummingbird_vert;
static const float hummingbird_trunk[7][4] = {{-2.15f, .09f, .08f, .09f}, {-1.92f, .24f, .19f, .24f}, {-1.55f, .42f, .33f, .43f}, {-1.05f, .56f, .44f, .60f}, {-.55f, .62f, .50f, .68f}, {-.12f, .585f, .49f, .62f}, {.22f, .49f, .43f, .49f}};
static const float hummingbird_skull[9][4] = {{-.36f, .405f, .395f, .385f}, {-.18f, .430f, .425f, .390f}, {.02f, .425f, .415f, .365f}, {.18f, .375f, .350f, .315f}, {.32f, .270f, .235f, .235f}, {.44f, .165f, .130f, .155f}, {.54f, .100f, .078f, .092f}, {.62f, .070f, .056f, .060f}, {.66f, .010f, .010f, .010f}};
static struct {
    float x, y, vx, vy, ax, yaw, yv, el, ev, by, bv, bp, bw, roll, fan, still, gap, act, wish, sip, fast, spin, hx, hy;
    int side;
    bool go;
} hummingbird_s;
static float hummingbird_u, hummingbird_time, hummingbird_err;
static hummingbird_G *hummingbird_g;
static hummingbird_W *hummingbird_w;
static hummingbird_vert hummingbird_look[2];
static int hummingbird_box[4], hummingbird_mat;
static float hummingbird_seed;
static V3 hummingbird_hf, hummingbird_hu, hummingbird_hr, hummingbird_bf, hummingbird_bu, hummingbird_br, hummingbird_tip;
static struct {
    float weight, line, soft;
} hummingbird_b;
static const char hummingbird_set[] = " .:-=+x*o$#%&8@'`,;\"~^_/\\|!()<>";
static float hummingbird_ink[sizeof hummingbird_set][7];
static const unsigned char hummingbird_dusk[10] = {1, 1, 17, 2, 18, 2, 5, 18, 6, 7};

static float hummingbird_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 hummingbird_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 hummingbird_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(hummingbird_dot(a, a) + 1e-12f)); }
static V3 hummingbird_mix(V3 a, V3 b, float t) { return (V3){mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)}; }
static V3 hummingbird_sum(V3 a, float x, V3 b, float y, V3 c, float z) { return add3(add3(add3((V3){0}, a, x), b, y), c, z); }
static float hummingbird_clamp(float x, float a, float b) { return fminf(b, fmaxf(a, x)); }
static float hummingbird_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static hummingbird_vert hummingbird_out(V3 p, V3 n, float u, float v) {
    float k = U / (1 - p.z * .022f);
    return (hummingbird_vert){hummingbird_s.x + p.x * k, hummingbird_s.y - p.y * k, p.z, u, v, n};
}
static void hummingbird_tri(const hummingbird_vert *a, const hummingbird_vert *b, const hummingbird_vert *c, bool wing) {
    const float kx = 2.f / CW, ky = 3.f / CH;
    float ax = a->x * kx, ay = a->y * ky, bx = b->x * kx - ax, by = b->y * ky - ay, cx = c->x * kx - ax, cy = c->y * ky - ay, area = bx * cy - by * cx;
    if (!(fabsf(area) > 1e-3f))
        return;
    int w = GW * 2, h = GH * 3;
    float in = 1 / area, low = fminf(0, fminf(by, cy)) + ay - .5f, high = fmaxf(0, fmaxf(by, cy)) + ay - .5f;
    if (high < 0 || low > h || ax + fmaxf(0, fmaxf(bx, cx)) < 0 || ax + fminf(0, fminf(bx, cx)) > w)
        return;
    int y0 = MAX(0, (int)ceilf(low)), y1 = MIN(h - 1, (int)floorf(high));
    float dv = cy * in, dq = -by * in, du = -dv - dq;
    for (int y = y0; y <= y1; y++) {
        float py = y + .5f - ay, v0 = -(.0f + py) * cx * in + (.5f - ax) * dv, q0 = bx * py * in + (.5f - ax) * dq, u0 = 1 - v0 - q0, x0 = 0, x1 = w - 1;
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
        hummingbird_box[0] = MIN(hummingbird_box[0], i0 / 2), hummingbird_box[1] = MIN(hummingbird_box[1], y / 3), hummingbird_box[2] = MAX(hummingbird_box[2], i1 / 2), hummingbird_box[3] = MAX(hummingbird_box[3], y / 3);
        for (int x = i0; x <= i1; x++) {
            float v = v0 + dv * x, q = q0 + dq * x, u = 1 - v - q, z = u * a->z + v * b->z + q * c->z;
            hummingbird_G *g = hummingbird_g + y * w + x;
            if (g->z >= z)
                continue;
            float s = u * a->u + v * b->u + q * c->u, t = u * a->v + v * b->v + q * c->v;
            if (!wing) {
                *g = (hummingbird_G){z, u * a->n.x + v * b->n.x + q * c->n.x, u * a->n.y + v * b->n.y + q * c->n.y, u * a->n.z + v * b->n.z + q * c->n.z, s, t, hummingbird_seed, hummingbird_mat};
                continue;
            }
            float f = t * 5.2f + s * 3.2f, d = f - floorf(f) - .5f, rim = 4 * t * (1 - t), vane = 1 - step3(.22f, .46f, fabsf(d));
            float soft = rim * (2 - rim), hard = sat(t * 9) * sat((1 - t) * 6);
            float dense = hummingbird_b.weight * mixf(hard, soft, hummingbird_b.soft) * (1 - hummingbird_b.line * (1 - vane) * .95f) * (1.15f - .45f * s) * (1 + 1.2f * hummingbird_b.line * sat(1 - t * 6));
            float root = sat(1 - s * 5.5f), lit = (.80f + .35f * vane * hummingbird_b.line) * (.86f + .3f * s);
            hummingbird_W *o = hummingbird_w + y * w + x;
            dense *= 1 + .8f * root;
            o->d += dense, o->r += dense * lit * mixf(.50f, .16f, root), o->g += dense * lit * mixf(.53f, .40f, root), o->b += dense * lit * mixf(.60f, .22f, root);
            o->c += dense * a->n.x, o->s += dense * a->n.y;
        }
    }
}
static void hummingbird_loft(const V3 *c, const V3 *up0, float (*r)[3], const float *q, int n) {
    static hummingbird_vert v[ROWS][RING + 1];
    for (int i = 0; i < n; i++) {
        int a = MAX(0, i - 1), b = MIN(n - 1, i + 1);
        V3 d = add3(c[b], c[a], -1), t = UNIT(d), s = UNIT(CROSS(t, up0[i])), u = CROSS(s, t);
        float ds = 1 / fmaxf(.02f, sqrtf(DOT(d, d)));
        for (int k = 0; k <= RING; k++) {
            float w = k * tau / RING, sn = sinf(w), cs = cosf(w);
            int e = cs > 0 ? 1 : 2;
            float sl = (sn * sn * (r[b][0] - r[a][0]) + cs * cs * (r[b][e] - r[a][e])) * ds;
            V3 p = add3(add3(c[i], s, r[i][0] * sn), u, r[i][e] * cs), m = UNIT(hummingbird_sum(s, sn * r[i][e], u, cs * r[i][0], t, 0));
            v[i][k] = hummingbird_out(p, UNIT(add3(m, t, -sl)), q[i], k * 2.f / RING - (k * 2 > RING ? 2 : 0));
        }
    }
    for (int i = 0; i + 1 < n; i++)
        for (int k = 0; k < RING; k++) {
            hummingbird_vert a = v[i][k], b = v[i][k + 1], d = v[i + 1][k], e = v[i + 1][k + 1];
            if (a.v > b.v)
                a.v = d.v = -1;
            if (a.n.z < 0 && b.n.z < 0 && d.n.z < 0 && e.n.z < 0)
                continue;
            hummingbird_tri(&a, &b, &d, false), hummingbird_tri(&b, &e, &d, false);
        }
}
static void hummingbird_tube(V3 a, V3 b, V3 d, float r0, float r1, int mat) {
    V3 c[14], up[14];
    float r[14][3], q[14];
    for (int i = 0; i < 14; i++) {
        float t = fminf(1, i / 12.f), v = 1 - t, w = i > 12 ? .001f : mixf(r0, r1, t);
        c[i] = hummingbird_sum(a, v * v, b, 2 * v * t, d, t * t), up[i] = hummingbird_hu, q[i] = t;
        c[i] = i > 12 ? add3(c[i], UNIT(add3(d, b, -1)), r1) : c[i];
        r[i][0] = r[i][1] = r[i][2] = w;
    }
    hummingbird_mat = mat;
    hummingbird_loft(c, up, r, q, 14);
}
static void hummingbird_ball(V3 o, float r, int mat) {
    V3 c[11], up[11];
    float w[11][3], q[11];
    for (int i = 0; i < 11; i++) {
        float a = LG_PI * i / 10;
        c[i] = add3(o, hummingbird_hf, -r * cosf(a)), up[i] = hummingbird_hu, q[i] = i / 10.f, w[i][0] = w[i][1] = w[i][2] = fmaxf(.001f, r * sinf(a));
    }
    hummingbird_mat = mat;
    hummingbird_loft(c, up, w, q, 11);
}
static void hummingbird_curve(const float (*t)[4], int m, float s, float *o) {
    int k = 0;
    while (k < m - 2 && t[k + 1][0] < s)
        k++;
    const float *p1 = t[k], *p2 = t[k + 1], *p0 = t[MAX(0, k - 1)], *p3 = t[MIN(m - 1, k + 2)];
    float h = p2[0] - p1[0], f = sat((s - p1[0]) / h), f2 = f * f, f3 = f2 * f;
    for (int j = 0; j < 3; j++) {
        float a = p1[j + 1], b = p2[j + 1], ta = (b - p0[j + 1]) / (p2[0] - p0[0]) * h, tb = (p3[j + 1] - a) / (p3[0] - p1[0]) * h;
        o[j] = fmaxf(.004f, a * (2 * f3 - 3 * f2 + 1) + ta * (f3 - 2 * f2 + f) + b * (3 * f2 - 2 * f3) + tb * (f3 - f2));
    }
}
static void hummingbird_blade(V3 root, V3 d, V3 c, float len) {
    hummingbird_vert v[2][5];
    for (int i = 0; i <= 12; i++) {
        float s = i / 12.f, chord = (.34f + .44f * step3(0, .34f, s)) * sqrtf(fmaxf(0, 1 - powf(s, 2.6f))) + .010f, back = .30f * s * s * len - .06f * sinf(s * LG_PI);
        V3 p = add3(add3(root, d, len * s * (1 - .05f * s)), c, back), way = UNIT(add3(d, c, .5f * s));
        float x = way.x, y = -way.y, l = x * x + y * y + 1e-6f;
        V3 dir = {(x * x - y * y) / l, 2 * x * y / l, 0};
        for (int j = 0; j < 5; j++) {
            float t = j * .25f;
            v[i & 1][j] = hummingbird_out(add3(p, c, chord * t), dir, s, t);
        }
        for (int j = 0; i && j < 4; j++)
            hummingbird_tri(&v[0][j], &v[1][j], &v[0][j + 1], true), hummingbird_tri(&v[1][j], &v[1][j + 1], &v[0][j + 1], true);
    }
}
static void hummingbird_wing(int side, V3 shoulder) {
    float cy = cosf(hummingbird_s.by), sy = sinf(hummingbird_s.by), lean = mixf(1.02f, 1.35f, hummingbird_s.fast);
    V3 ahead = {cy, 0, sy}, up = {0, 1, 0}, A = hummingbird_sum(ahead, -cosf(lean), up, sinf(lean), up, 0), N = hummingbird_sum(ahead, sinf(lean), up, cosf(lean), up, 0), R = add3((V3){0}, (V3){-sy, 0, cy}, side);
    V3 root = add3(add3(shoulder, hummingbird_br, side * .34f), hummingbird_bu, .20f);
    static const float ghost[6][3] = {{0, .66f, 0}, {.26f, .16f, .5f}, {.44f, .08f, 1}, {LG_PI, .15f, .3f}, {LG_PI + .24f, .09f, .7f}, {LG_PI + .42f, .05f, 1}};
    float mid = .50f, amp = .86f, dih = .24f;
    enum { N0 = 30 };
    for (int k = -6; k < N0; k++) {
        const float *g = k < 0 ? ghost[k + 6] : NULL;
        float w = g ? g[0] : (k + .5f) * tau / N0, a = mid + amp * cosf(w), m = -sinf(w);
        V3 d = UNIT(add3(hummingbird_sum(R, cosf(a), A, sinf(a), N, dih + .13f * sinf(2 * w)), up, 0)), t = hummingbird_sum(R, -sinf(a), A, cosf(a), N, 0);
        V3 c = hummingbird_sum(t, -m * .75f, N, -.80f, d, 0);
        c = UNIT(add3(c, d, -DOT(c, d)));
        hummingbird_b.weight = g ? g[1] : .053f, hummingbird_b.line = g ? 1 - .6f * g[2] : .15f, hummingbird_b.soft = g ? g[2] : 1;
        hummingbird_blade(root, d, c, 2.70f);
    }
}
static void hummingbird_feather(V3 p, V3 d, V3 n, float len, float wide, float bend) {
    V3 w = UNIT(CROSS(d, n));
    hummingbird_vert o[2][3];
    for (int k = 0; k <= 8; k++) {
        float t = k / 8.f, v = wide * .5f * (.55f + .45f * step3(0, .5f, t)) * (t > .75f ? sqrtf(fmaxf(0, 1 - sq((t - .75f) / .252f))) : 1);
        V3 c = add3(add3(p, d, len * t), n, bend * t * t);
        for (int j = 0; j < 3; j++) {
            V3 m = UNIT(add3(n, w, (j - 1) * .45f));
            o[k & 1][j] = hummingbird_out(add3(add3(c, w, (j - 1) * v), n, j == 1 ? .012f : 0), m.z < 0 ? add3((V3){0}, m, -1) : m, t, j - 1);
        }
        for (int j = 0; k && j < 2; j++)
            hummingbird_tri(&o[0][j], &o[1][j], &o[0][j + 1], false), hummingbird_tri(&o[1][j], &o[1][j + 1], &o[0][j + 1], false);
    }
}
static void hummingbird_bird(void) {
    float cy = cosf(hummingbird_s.yaw), sy = sinf(hummingbird_s.yaw), ce = cosf(hummingbird_s.el), se = sinf(hummingbird_s.el), cr = cosf(hummingbird_s.roll), sr = sinf(hummingbird_s.roll);
    hummingbird_hf = (V3){cy * ce, se, sy * ce};
    V3 r0 = {-sy, 0, cy}, u0 = CROSS(r0, hummingbird_hf);
    hummingbird_hu = hummingbird_sum(u0, cr, r0, sr, u0, 0), hummingbird_hr = CROSS(hummingbird_hf, hummingbird_hu);
    cy = cosf(hummingbird_s.by), sy = sinf(hummingbird_s.by), ce = cosf(hummingbird_s.bp), se = sinf(hummingbird_s.bp);
    hummingbird_bf = (V3){cy * ce, se, sy * ce}, hummingbird_br = (V3){-sy, 0, cy}, hummingbird_bu = CROSS(hummingbird_br, hummingbird_bf);
    V3 N = hummingbird_sum(hummingbird_hf, -.26f, hummingbird_bf, -.86f, hummingbird_bu, -.05f), c[ROWS], up[ROWS];
    float r[ROWS][3], q[ROWS];
    int n = 0;
    for (int i = 0; i <= 24; i++, n++) {
        float s = -2.15f + 2.37f * i / 24;
        hummingbird_curve(hummingbird_trunk, 7, s, r[n]);
        c[n] = add3(add3(N, hummingbird_bf, s), hummingbird_bu, -.10f * sq(s + .3f) * .5f), up[n] = hummingbird_bu, q[n] = s - .98f;
    }
    V3 a = c[n - 1], b = add3((V3){0}, hummingbird_hf, -.36f);
    float gap = sqrtf(DOT(add3(b, a, -1), add3(b, a, -1)));
    for (int i = 1; i < 12; i++, n++) {
        float t = i / 12.f, t2 = t * t, t3 = t2 * t;
        c[n] = add3(hummingbird_sum(a, 2 * t3 - 3 * t2 + 1, hummingbird_bf, (t3 - 2 * t2 + t) * gap, b, 3 * t2 - 2 * t3), hummingbird_hf, (t3 - t2) * gap);
        up[n] = hummingbird_mix(hummingbird_bu, hummingbird_hu, step3(0, 1, t)), q[n] = mixf(-.76f, -.36f, t);
        for (int k = 0; k < 3; k++)
            r[n][k] = mixf(hummingbird_trunk[6][k + 1], hummingbird_skull[0][k + 1], step3(0, 1, t)) - .012f * sinf(t * LG_PI);
    }
    for (int i = 0; i <= 26; i++, n++) {
        float s = -.36f + 1.02f * i / 26;
        hummingbird_curve(hummingbird_skull, 9, s, r[n]);
        c[n] = add3((V3){0}, hummingbird_hf, s), up[n] = hummingbird_hu, q[n] = s;
    }
    hummingbird_mat = HUMMINGBIRD_SKIN, hummingbird_seed = 0;
    hummingbird_loft(c, up, r, q, n);
    V3 base = hummingbird_sum(hummingbird_hf, .50f, hummingbird_hu, -.012f, hummingbird_hr, 0);
    hummingbird_tip = hummingbird_sum(hummingbird_hf, 1.95f, hummingbird_hu, -.075f, hummingbird_hr, 0);
    hummingbird_tube(base, hummingbird_sum(hummingbird_hf, 1.25f, hummingbird_hu, .035f, hummingbird_hr, 0), hummingbird_tip, .072f, .022f, HUMMINGBIRD_BILL);
    if (hummingbird_s.sip > .02f)
        hummingbird_tube(hummingbird_tip, hummingbird_sum(hummingbird_hf, 2.05f, hummingbird_hu, -.09f, hummingbird_hr, 0), hummingbird_sum(hummingbird_hf, 1.95f + .42f * hummingbird_s.sip, hummingbird_hu, -.13f, hummingbird_hr, 0), .016f, .014f, HUMMINGBIRD_TONGUE);
    for (int s = 0; s < 2; s++) {
        float g = s ? 1 : -1;
        V3 m = UNIT(hummingbird_sum(hummingbird_hr, g * .93f, hummingbird_hu, .22f, hummingbird_hf, .28f)), e = hummingbird_sum(hummingbird_hr, g * .325f, hummingbird_hu, .085f, hummingbird_hf, .150f);
        hummingbird_ball(e, .150f, HUMMINGBIRD_EYE);
        hummingbird_look[s] = hummingbird_out(add3(e, m, .13f), m, 0, 0);
    }
    float dip = -.10f + .55f * hummingbird_s.fan * hummingbird_s.fan - .25f * hummingbird_s.fast, twist = .30f * (sinf(hummingbird_s.by) > -.2f ? 1 : -1) * (cosf(hummingbird_s.by) > 0 ? 1 : -1) * fabsf(cosf(hummingbird_s.by));
    V3 td = UNIT(add3(add3((V3){0}, hummingbird_bf, -1), hummingbird_bu, -dip)), tr = UNIT(hummingbird_sum(hummingbird_br, cosf(twist), hummingbird_bu, sinf(twist), td, 0)), tn = CROSS(td, tr);
    tn = DOT(tn, hummingbird_bu) < 0 ? add3((V3){0}, tn, -1) : tn;
    V3 root = add3(add3(N, hummingbird_bf, -1.86f), hummingbird_bu, -.10f);
    hummingbird_mat = HUMMINGBIRD_TAIL;
    for (int k = 0; k < 10; k++) {
        float o = (k - 4.5f) / 4.5f, w = o * mixf(.15f, 1.0f, hummingbird_s.fan), au = fabsf(o);
        V3 d = UNIT(hummingbird_sum(td, cosf(w), tr, sinf(w), tn, -.05f * au));
        hummingbird_seed = .5f + .5f * au;
        hummingbird_feather(add3(add3(root, tr, o * .10f), tn, .03f * (1 - au)), d, UNIT(add3(tn, tr, .5f * o)), 1.30f + .36f * au * au, .27f, -.05f - .14f * hummingbird_s.fan);
    }
    for (int s = -1; s <= 1; s += 2) {
        V3 hip = hummingbird_sum(hummingbird_bf, -1.75f, hummingbird_bu, -.40f, hummingbird_br, .14f * s), foot = hummingbird_sum(hummingbird_bf, -1.62f, hummingbird_bu, -.60f, hummingbird_br, .15f * s);
        hip = add3(hip, N, 1), foot = add3(foot, N, 1);
        hummingbird_tube(hip, hummingbird_mix(hip, foot, .5f), foot, .05f, .035f, HUMMINGBIRD_FOOT);
        for (int t = -1; t < 2; t++)
            hummingbird_tube(foot, add3(add3(foot, hummingbird_bf, .10f), hummingbird_br, t * .05f), add3(add3(add3(foot, hummingbird_bf, .13f), hummingbird_br, t * .06f), hummingbird_bu, -.08f), .026f, .014f, HUMMINGBIRD_FOOT);
    }
    hummingbird_wing(1, N), hummingbird_wing(-1, N);
}
static void hummingbird_ramp(float t, const float (*c)[4], int n, float *o) {
    int k = 0;
    while (k < n - 2 && t > c[k + 1][0])
        k++;
    float f = sat((t - c[k][0]) / (c[k + 1][0] - c[k][0]));
    for (int j = 0; j < 3; j++)
        o[j] = mixf(c[k][j + 1], c[k + 1][j + 1], f);
}
static void hummingbird_light(const hummingbird_G *g, float x, float y, float *o) {
    static const float ruby[7][4] = {{.22f, .060f, .010f, .026f}, {.42f, .24f, .012f, .055f}, {.60f, .66f, .025f, .11f}, {.76f, 1.08f, .05f, .34f}, {.87f, 1.28f, .13f, .64f}, {.96f, 1.38f, .40f, .24f}, {1.04f, 1.45f, .80f, .25f}};
    static const float jade[6][4] = {{.12f, .020f, .12f, .12f}, {.35f, .040f, .28f, .18f}, {.55f, .070f, .48f, .22f}, {.72f, .22f, .68f, .20f}, {.86f, .54f, .82f, .20f}, {1.0f, .95f, .98f, .42f}};
    static const V3 moon = {-.485f, .630f, .606f}, half = {-.270f, .351f, .896f}, cool = {.72f, .55f, .42f}, half2 = {.427f, .326f, .843f};
    V3 n = UNIT((V3){g->x, g->y, g->n}), l = {(mx - x) / U, (y - my) / U, 1.25f - g->z * .6f};
    float r2 = DOT(l, l), near = 1 / (1 + r2 * .22f), c[3], k = 1, spec = 0;
    l = UNIT(l);
    V3 h = UNIT((V3){l.x, l.y, l.z + 1});
    float key = fmaxf(0, DOT(n, moon)) + .55f * fmaxf(0, DOT(n, cool)), warm = near * fmaxf(0, .25f + .75f * DOT(n, l)), sky = .34f + .22f * n.y + .10f * n.z, rim = 1 - sat(n.z);
    rim *= rim;
    if (g->mat == HUMMINGBIRD_SKIN) {
        float q = g->u, av = fabsf(g->v), sgn = g->v < 0 ? -1 : 1;
        bool head = q > -.62f;
        float row = head ? -q / .185f : .62f / .185f - (q + .62f) / .29f, turn = head ? 7 : 5.5f;
        float a = floorf(row), f = row - a, b = av * turn + .5f * ((int)a & 1), e = floorf(b), d = b - e - .5f, tipd = f + 1.4f * d * d;
        float one = lattice((int)a + 90, (int)e * 2 + (sgn > 0)), two = lattice((int)a + 290, (int)e * 2 + (sgn > 0));
        V3 tw = add3(add3(add3(n, hummingbird_hr, (one - .5f) * .30f), hummingbird_hu, (two - .5f) * .30f), hummingbird_hf, .12f * (.5f - f));
        tw = UNIT(tw);
        float edge = step3(.98f, 1.12f, tipd) + step3(.16f, 0, f) * .6f;
        float flash = .52f * sq(sat(DOT(tw, h))) * (1 + .3f * near) + .34f * sq(sat(DOT(tw, half))) + .30f * sq(sat(DOT(tw, half2)));
        float gorge = av - (.60f - .10f * step3(.0f, .45f, q) + .06f * step3(-.35f, -.62f, q)) + .015f * sinf(q * 40), low = -.74f - .30f * step3(.72f, .60f, av) * 0 - .16f * expf(-sq((av - .66f) / .09f)) + .03f * sinf(av * 60);
        float throat = step3(-.02f, .02f, gorge) * step3(low - .03f, low + .03f, q);
        float pale = step3(.60f, .70f, av + .07f * sinf(q * 5) + .04f * (one - .5f)) * (1 - throat) * step3(low + .06f, low - .02f, q);
        hummingbird_ramp(sat(flash + .12f * (one - .5f)), jade, 6, c);
        k = (.74f + .46f * two) * (1 - .72f * edge) * (1 - .75f * step3(-.075f, -.02f, gorge) * step3(low - .02f, low + .04f, q));
        float day = sky * .9f + key * .95f + warm * .85f;
        for (int j = 0; j < 3; j++)
            c[j] *= day * k * 1.35f;
        if (pale > 0) {
            float collar = step3(low - .62f, low - .30f, q), body = mixf(.62f, .90f, collar) * (1 - .18f * edge) * (.90f + .2f * two), side = step3(.80f, .66f, av) * (1 - collar);
            float p[3] = {body * mixf(1.0f, .45f, side), body * mixf(.98f, .62f, side), body * mixf(1.0f, .42f, side)};
            float lit = sky * 1.0f + key * .85f + warm * .75f;
            for (int j = 0; j < 3; j++)
                c[j] = mixf(c[j], p[j] * lit * (j == 2 ? 1.06f : j ? 1 : .96f), pale);
        }
        if (throat > 0) {
            V3 ff = UNIT(add3(add3(tw, hummingbird_hf, .50f), (V3){0, 0, 1}, .10f));
            float t = .62f * sq(sat(DOT(ff, h))) + .44f * sat(DOT(ff, half)) + .26f * (one - .5f) + .09f, p[3];
            hummingbird_ramp(sat(t), ruby, 7, p);
            float lit = (.55f + .35f * key + .75f * warm) * (1 - .65f * edge) * step3(-.01f, .05f, gorge);
            for (int j = 0; j < 3; j++)
                c[j] = mixf(c[j], p[j] * lit, throat);
        }
        float mask = expf(-sq((q - .28f) / .20f)) * step3(.30f, .40f, av) * (1 - throat) * .45f;
        float spot = expf(-sq((q + .110f) / .068f) - sq((av - .41f) / .085f)), ring = expf(-sq((hypotf(q - .15f, (av - .40f) * 1.28f) - .185f) / .035f));
        for (int j = 0; j < 3; j++)
            c[j] = mixf(c[j] * (1 - mask) * (1 + .8f * ring) + ring * (j == 1 ? .16f : .08f), 1.05f + .2f * key, sat(spot * 1.3f));
        spec = .06f * rim * (.4f + key);
        o[0] = c[0] + spec * .8f, o[1] = c[1] + spec, o[2] = c[2] + spec * 1.3f;
        return;
    }
    float nh = sat(DOT(n, h)), nm = sat(DOT(n, half));
    nh *= nh, nh *= nh, nh *= nh, nm *= nm, nm *= nm, nm *= nm;
    if (g->mat == HUMMINGBIRD_BILL) {
        float seam = expf(-sq((fabsf(g->v) - .55f) / .06f));
        float v = .10f + .30f * sat(n.y) + .30f * key + .10f * warm + .35f * nm;
        v *= 1 - .4f * seam;
        o[0] = v * .92f + .35f * nh * near, o[1] = v * .95f + .28f * nh * near, o[2] = v * 1.10f + .16f * nh * near;
    } else if (g->mat == HUMMINGBIRD_EYE) {
        float v = .035f + .30f * sq(nm) + .10f * rim;
        o[0] = v * 1.1f, o[1] = v, o[2] = v * 1.2f;
    } else if (g->mat == HUMMINGBIRD_TAIL) {
        float shaft = expf(-sq(g->v / .16f)), edge = step3(.72f, 1, fabsf(g->v)), v = (.16f + .14f * sky + .28f * key + .2f * warm) * (1 + .45f * shaft) * (1 - .55f * edge) + .10f * nm, green = (1 - g->seed) * 1.4f * step3(.9f, .2f, g->u);
        o[0] = v * mixf(.92f, .35f, green) , o[1] = v * mixf(.86f, 1.25f, green), o[2] = v * mixf(1.18f, .70f, green);
    } else if (g->mat == HUMMINGBIRD_FOOT) {
        float v = .12f + .25f * key + .15f * warm;
        o[0] = v * 1.05f, o[1] = v * .9f, o[2] = v * .9f;
    } else {
        o[0] = .95f, o[1] = .62f, o[2] = .60f;
    }
}
static float hummingbird_to(float dt, float rate) { return 1 - expf(-dt * rate); }
static void hummingbird_step(float dt) {
    float need = 5.1f * U, turn0 = .46f + .10f * sinf(hummingbird_time * .31f), dx = mx - hummingbird_s.x;
    hummingbird_time += dt;
    bool left = mx > PW - need, right = mx < need;
    if (hummingbird_s.side > 0 ? right : left)
        hummingbird_s.side = -hummingbird_s.side;
    else if (dx * hummingbird_s.side < -.9f * U && !(hummingbird_s.side > 0 ? mx > PW - need - .6f * U : mx < need + .6f * U))
        hummingbird_s.side = -hummingbird_s.side;
    float act = hummingbird_s.act, away = act < 0 ? 0 : step3(0, .20f, act) * step3(1.75f, 1.35f, act);
    float reach = (1.93f + hummingbird_s.gap) * U, e0 = .16f, top = PH * .06f + 1.75f * U;
    float gy = hummingbird_clamp(my + reach * sinf(e0), top, PH - 1.55f * U), se = hummingbird_clamp((gy - my) / reach, -.80f, .80f), low = mixf(3.60f, 1.60f, step3(.10f, -.70f, se)) * U;
    if (gy > PH - low)
        gy = PH - low, se = hummingbird_clamp((gy - my) / reach, -.80f, .80f);
    float gx = mx - hummingbird_s.side * fmaxf(reach * cosf(turn0) * sqrtf(1 - se * se), 1.1f * U);
    gx -= hummingbird_s.side * away * 1.7f * U, gy -= away * 1.5f * U;
    float broad = fmaxf(away, step3(.62f, .95f, fabsf(sinf(hummingbird_s.by))) * step3(.4f, 1.2f, fabsf(gx - hummingbird_s.x) / U));
    gy = fminf(gy, PH - mixf(1.55f, 4.0f, broad) * U);
    float back = 3.3f * U, front = mixf(1.6f, 2.25f, step3(0, .6f, se)) * U;
    back = mixf(back, 3.6f * U, away), front = mixf(front, 3.2f * U, away);
    gx = hummingbird_clamp(gx, hummingbird_s.side > 0 ? back : front, PW - (hummingbird_s.side > 0 ? front : back)), gy = hummingbird_clamp(gy, top, PH - mixf(1.55f, 4.0f, broad) * U);
    float ex = gx - hummingbird_s.x, ey = gy - hummingbird_s.y, d = hypotf(ex, ey) / U;
    hummingbird_err = d;
    hummingbird_s.still = energy < .12f ? hummingbird_s.still + dt : 0;
    if (d > .65f || (hummingbird_s.still > .25f && d > .10f) || act >= 0)
        hummingbird_s.go = true;
    if (d < .03f)
        hummingbird_s.go = false;
    float pull = 46, top_v = 19, want = hummingbird_s.go ? fminf(top_v, fminf(sqrtf(2 * pull * d) * .8f, d * 11)) : d * .8f, wx = ex / U / (d + 1e-4f) * want, wy = ey / U / (d + 1e-4f) * want;
    float ux = wx - hummingbird_s.vx, uy = wy - hummingbird_s.vy, ul = hypotf(ux, uy), most = 95 * dt, take = ul * hummingbird_to(dt, 24);
    take = fminf(take, most) / (ul + 1e-5f);
    ux *= take, uy *= take;
    hummingbird_s.vx += ux, hummingbird_s.vy += uy;
    hummingbird_s.x += hummingbird_s.vx * U * dt, hummingbird_s.y += hummingbird_s.vy * U * dt;
    float face = cosf(hummingbird_s.yaw), acc = ux / dt * face, run = hummingbird_s.vx * face;
    hummingbird_s.ax += (acc - hummingbird_s.ax) * hummingbird_to(dt, 16);
    dx = mx - hummingbird_s.x;
    float dy = hummingbird_s.y - my, zp = fmaxf(reach * sinf(turn0) * .96f, fabsf(dx) * tanf(turn0)), yaw = atan2f(zp, dx), el = atan2f(dy, hypotf(dx, zp)) + .038f;
    if (act >= 0) {
        float w = step3(.25f, 1.25f, act);
        yaw += tau * w * hummingbird_s.spin, el = mixf(el, .30f, away);
        if ((hummingbird_s.act += dt) > 1.9f)
            hummingbird_s.act = -1, hummingbird_s.yaw -= tau * hummingbird_s.spin, hummingbird_s.by -= tau * hummingbird_s.spin, yaw -= tau * hummingbird_s.spin;
    }
    float w = act >= 0 ? 20 : 17, z = .95f;
    hummingbird_s.yv += ((yaw - hummingbird_s.yaw) * w * w - 2 * z * w * hummingbird_s.yv) * dt, hummingbird_s.ev += ((el - hummingbird_s.el) * w * w - 2 * z * w * hummingbird_s.ev) * dt;
    hummingbird_s.yv = hummingbird_clamp(hummingbird_s.yv, -15, 15);
    hummingbird_s.yaw += hummingbird_s.yv * dt, hummingbird_s.el += hummingbird_s.ev * dt;
    w = 8.5f, z = .48f;
    hummingbird_s.bv += ((hummingbird_s.yaw - hummingbird_s.by) * w * w - 2 * z * w * hummingbird_s.bv) * dt, hummingbird_s.by += hummingbird_s.bv * dt;
    float bend = hummingbird_clamp(hummingbird_s.by, hummingbird_s.yaw - 1.25f, hummingbird_s.yaw + 1.25f);
    hummingbird_s.by = bend;
    float room = asinf(hummingbird_clamp((PH - hummingbird_s.y) / U / 5.4f, .08f, .985f)), hold = .86f + (hummingbird_s.el < 0 ? .85f : .45f) * hummingbird_s.el, pitch = hummingbird_clamp(hold - .050f * run - .011f * hummingbird_s.ax, .06f, fminf(1.40f, room)) + .025f * sinf(hummingbird_time * 2.3f);
    w = 9.5f, z = .50f;
    hummingbird_s.bw += ((pitch - hummingbird_s.bp) * w * w - 2 * z * w * hummingbird_s.bw) * dt, hummingbird_s.bp += hummingbird_s.bw * dt;
    hummingbird_s.fast += (sat(run / 14) - hummingbird_s.fast) * hummingbird_to(dt, 8);
    float brake = sat(-hummingbird_s.ax / 34 - .1f) + .55f * away + .25f * sat(fabsf(hummingbird_s.bv) / 5);
    hummingbird_s.fan += (sat(.10f + brake + .05f * sinf(hummingbird_time * .9f)) - hummingbird_s.fan) * hummingbird_to(dt, brake > hummingbird_s.fan ? 14 : 4);
    float calm = step3(.6f, 1.4f, hummingbird_s.still) * (act < 0);
    hummingbird_s.gap += ((calm > 0 ? .02f : .30f) - hummingbird_s.gap) * hummingbird_to(dt, 3);
    float beat = hummingbird_time * .21f, part = beat - floorf(beat), sign = rand1((uint32_t)floorf(beat) + 9) * 2 - 1;
    hummingbird_s.roll += (calm * .42f * sign * step3(.1f, .16f, part) * step3(.72f, .64f, part) + .3f * away - hummingbird_s.roll) * hummingbird_to(dt, 7);
    float sip = fmodf(hummingbird_s.still, 9.f);
    hummingbird_s.sip = calm * step3(2.0f, 2.3f, sip) * step3(5.0f, 4.7f, sip) * (.72f + .28f * sinf(hummingbird_s.still * 9)) * step3(.3f, .1f, d);
    if (hummingbird_s.wish <= 0 && energy < .2f)
        hummingbird_s.hx = mx, hummingbird_s.hy = my;
    if (hummingbird_s.wish > 0 && (hummingbird_s.wish -= dt, energy < .3f && d < 1.6f && act < 0))
        hummingbird_s.wish = 0, hummingbird_s.act = hypotf(mx - hummingbird_s.hx, my - hummingbird_s.hy) < 2 * U ? 0 : -1, hummingbird_s.spin = hummingbird_s.side > 0 ? 1 : -1;
}
static void hummingbird_garden(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH, s = PW / (float)PH;
            float a = fbm(x * 1.3f + 7, y * 1.3f + 3), b = fbm(x * 2.1f + 31, y * 1.7f + 12), l = .35f + 1.1f * step3(.36f, .70f, a), v = 1 - .55f * (sq(x / s - .5f) * 2.2f + sq(y - .5f) * 1.8f);
            float glow = expf(-(sq(x - s * .22f) + sq(y - .10f)) * 1.6f), R = .020f, G = .040f, B = .040f;
            R += .018f * l + .030f * b * l, G += .062f * l + .020f * glow, B += .040f * l + .050f * glow;
            for (int n = 0; n < 22; n++) {
                float cx = rand1(n * 5 + 71) * s, cy = .1f + .95f * rand1(n * 5 + 72), r = .05f + .10f * rand1(n * 5 + 73), h = rand1(n * 5 + 74), d = hypotf(x - cx, y - cy) / r;
                float w = step3(1.15f, .70f, d) * (.018f + .034f * rand1(n * 5 + 75));
                R += w * mixf(.35f, .95f, h * h), G += w * 1.1f, B += w * mixf(.85f, .35f, h);
            }
            field[0][k] = R * v, field[1][k] = G * v, field[2][k] = B * v;
        }
}
static void hummingbird(bool first) {
    float dt = lg_clock(first);
    const int wide = GW * 2;
    if (first) {
        U = fminf(PH * .115f, PW * .065f);
        size_t n = (size_t)GW * GH * 6;
        free(hummingbird_g), free(hummingbird_w);
        hummingbird_g = malloc(n * sizeof *hummingbird_g), hummingbird_w = calloc(n, sizeof *hummingbird_w);
        if (!hummingbird_g || !hummingbird_w)
            exit(1);
        for (size_t k = 0; k < n; k++)
            hummingbird_g[k].z = -1e9f;
        hummingbird_box[0] = GW, hummingbird_box[1] = GH, hummingbird_box[2] = hummingbird_box[3] = -1;
        for (int k = 0; k < (int)sizeof hummingbird_set - 1; k++) {
            hummingbird_ink[k][6] = 0;
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[hummingbird_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                hummingbird_ink[k][z] = .172f + .828f * sum / (16 * 255.f), hummingbird_ink[k][6] += hummingbird_ink[k][z] / 6;
            }
        }
        hummingbird_garden();
        memset(&hummingbird_s, 0, sizeof hummingbird_s);
        hummingbird_time = 0, hummingbird_s.act = -1, hummingbird_s.side = mx > PW * .5f ? 1 : -1, hummingbird_s.x = mx - hummingbird_s.side * 3.5f * U, hummingbird_s.y = my;
        hummingbird_s.yaw = hummingbird_s.by = hummingbird_s.side > 0 ? .45f : LG_PI - .45f, hummingbird_s.bp = .85f, hummingbird_s.go = true;
        for (int k = 0; k < 150; k++)
            hummingbird_step(.0167f);
    }
    if (lg_flick(45, 2.6f))
        hummingbird_s.wish = 3;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        hummingbird_step(fminf(left, .0167f));
    for (int j = hummingbird_box[1] * 3; j < (hummingbird_box[3] + 1) * 3; j++)
        for (int i = hummingbird_box[0] * 2; i < (hummingbird_box[2] + 1) * 2; i++)
            hummingbird_g[j * wide + i].z = -1e9f, hummingbird_w[j * wide + i] = (hummingbird_W){0};
    hummingbird_box[0] = GW, hummingbird_box[1] = GH, hummingbird_box[2] = hummingbird_box[3] = -1;
    float x0 = hummingbird_s.x, y0 = hummingbird_s.y;
    hummingbird_s.x += .010f * U * sinf(hummingbird_time * 1.7f), hummingbird_s.y += .018f * U * sinf(hummingbird_time * 2.9f);
    hummingbird_bird();
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, r2 = (sq(x - mx) + sq(y - my)) / sq(PH), orb = r2 < .20f ? expf(-r2 * 26) : 0, core = r2 < .004f ? expf(-r2 * 5200) : 0;
            float R = field[0][k] * (1 + orb) + orb * .062f + core * .5f, G = field[1][k] * (1 + .8f * orb) + orb * .050f + core * .42f, B = field[2][k] * (1 + .6f * orb) + orb * .022f + core * .24f;
            bool any = i >= hummingbird_box[0] && i <= hummingbird_box[2] && j >= hummingbird_box[1] && j <= hummingbird_box[3];
            float s[6][3], lum[6], C[3] = {0}, c = 0, sn = 0, mean = 0, high = 0, low = 9, veil = 0;
            int solid = 0;
            for (int z = 0; any && z < 6; z++) {
                int e = (j * 3 + z / 2) * wide + i * 2 + z % 2;
                const hummingbird_G *g = hummingbird_g + e;
                const hummingbird_W *w = hummingbird_w + e;
                s[z][0] = R, s[z][1] = G, s[z][2] = B;
                if (g->z > -1e8f)
                    hummingbird_light(g, (i + .25f + .5f * (z % 2)) * CW, (j + (z / 2 + .5f) / 3) * CH, s[z]), solid++;
                if (w->d > 0) {
                    float a = 1 - expf(-w->d), in = 1 / w->d, lamp = 1 + .55f / (1 + r2 * sq(PH / U) * .25f);
                    s[z][0] = mixf(s[z][0], w->r * in * lamp * 1.04f, a), s[z][1] = mixf(s[z][1], w->g * in * lamp, a), s[z][2] = mixf(s[z][2], w->b * in, a);
                    c += w->c, sn += w->s, veil += a;
                }
                lum[z] = s[z][0] * .32f + s[z][1] * .52f + s[z][2] * .16f, mean += lum[z] / 6, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
                for (int q = 0; q < 3; q++)
                    C[q] += s[z][q] / 6;
            }
            if (!any || (!solid && veil < .02f)) {
                float l = R * .32f + G * .52f + B * .16f, d = .8f + 13 * l + 1.9f * (grain[k] - .5f);
                int g = hummingbird_dusk[MAX(0, MIN(9, (int)d))];
                float ink = .62f / hummingbird_ink[g][6] * (.92f + .16f * grain[k]);
                cell(i, j, hummingbird_set[g], R * ink, G * ink, B * ink);
                continue;
            }
            float want = .30f + .42f * sqrtf(mean) + .05f * (grain[k] - .5f), best = 1e9f, gain = 1, topc = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f, cap = 1.15f * mean / topc;
            int pick = 0;
            char way = 0;
            if (!solid && c * c + sn * sn > 1e-8f)
                way = "-\\|/"[(int)floorf(atan2f(sn, c) * .5f / .785398f + 4.5f) & 3];
            for (int q = 1; q < (int)sizeof hummingbird_set - 1; q++) {
                if (way && hummingbird_set[q] != way && hummingbird_set[q] != '.' && hummingbird_set[q] != ':')
                    continue;
                float a = 0, b = 0, e = 0;
                const float *ink = hummingbird_ink[q];
                for (int z = 0; z < 6; z++)
                    a += lum[z] * ink[z], b += ink[z] * ink[z];
                float l = fminf(a / b, cap / .62f);
                for (int z = 0; z < 6; z++)
                    e += sq(lum[z] - l * ink[z]);
                e = e / (6 * mean * mean + 1e-4f) + .55f * sq(ink[6] - want);
                if (way)
                    e += hummingbird_set[q] == way ? 0 : .05f + .9f * veil / 6;
                if (e < best)
                    best = e, pick = q, gain = l;
            }
            float up = gain * .62f / (mean + 1e-4f);
            R = C[0] * up + core * .4f, G = C[1] * up + core * .35f, B = C[2] * up + core * .2f;
            tone(&R, &G, &B);
            cell(i, j, hummingbird_set[pick], R, G, B);
        }
    for (int k = 0; k < 2; k++) {
        const hummingbird_vert *e = hummingbird_look + k;
        float x = e->x - .045f * U, y = e->y - .055f * U;
        int i = (int)floorf(x / CW), j = (int)floorf(y / CH);
        if (e->n.z < .25f || i < 1 || j < 1 || i >= GW - 1 || j >= GH - 1 || hummingbird_g[(j * 3 + 1) * wide + i * 2].mat != HUMMINGBIRD_EYE)
            continue;
        cell(i, j, U > 60 ? 'o' : '.', 1, 1, 1);
    }
    hummingbird_s.x = x0, hummingbird_s.y = y0;
}
#undef RING
#undef ROWS
#undef U
#undef DOT
#undef UNIT
#undef CROSS
