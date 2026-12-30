#define MECHSPIDER_CT .7431f
#define MECHSPIDER_ST .6691f
#define MECHSPIDER_D 21.f
#define MECHSPIDER_SN 300
#define MECHSPIDER_SR 5.8f
#define MECHSPIDER_R 3.55f
#define MECHSPIDER_L1 1.20f
#define MECHSPIDER_L2 1.78f
#define MECHSPIDER_FACES 6000
#define MECHSPIDER_BITS 90
#define MECHSPIDER_PUFFS 48
#define DOT mechspider_dot
#define UNIT mechspider_unit
#define CROSS mechspider_cross
enum { MECHSPIDER_PLATE, MECHSPIDER_HEAD, MECHSPIDER_DARK, MECHSPIDER_RED, MECHSPIDER_STEEL, MECHSPIDER_VENT, MECHSPIDER_LENS, MECHSPIDER_CABLE, MECHSPIDER_SENSOR, MECHSPIDER_CORE, MECHSPIDER_HULL };
enum { MECHSPIDER_FLAT, MECHSPIDER_ROUND, MECHSPIDER_DISC, MECHSPIDER_DOME, MECHSPIDER_PLAIN };
typedef struct {
    float z, u, v;
    int f;
} mechspider_S;
typedef struct {
    V3 n, t, b;
    float w, h, seed;
    int mat, kind;
} mechspider_F;
typedef struct {
    float x, y, z, u, v;
} mechspider_V;
typedef struct {
    float t, w, hi, lo, c;
} mechspider_R;
typedef struct {
    Point at, from, to;
    float g, lift, high;
} mechspider_Foot;
typedef struct {
    float x, y, z, vx, vy, vz, age, life;
} mechspider_Bit;
static const float mechspider_home[4][2] = {{2.20f, 1.42f}, {.95f, 2.30f}, {-.75f, 2.42f}, {-2.10f, 1.98f}};
static const float mechspider_hip[4][2] = {{.70f, .50f}, {.27f, .64f}, {-.18f, .66f}, {-.60f, .56f}};
static const V3 mechspider_sun = {-.6090f, .1218f, .7838f};
static struct {
    Point p, v, q, was, goal, calm, from, to;
    float last, a, w, aim, aimv, h, hv, pitch, pv, roll, rv, ax, ay, iris, near, jump, air, apex, wish, still, run, tilt, dist, face, rush, swing;
    bool go, hold, lock, rested;
} mechspider_m;
static float mechspider_u, mechspider_f, mechspider_err, *mechspider_sh, *mechspider_low;
static V3 mechspider_la, mechspider_lb, mechspider_glass, mechspider_eye, mechspider_ray, mechspider_cam, mechspider_bf, mechspider_bl, mechspider_bu, mechspider_bo, mechspider_neck;
static mechspider_S *mechspider_s;
static mechspider_F mechspider_face[MECHSPIDER_FACES];
static int mechspider_n, mechspider_box[4];
static unsigned char *mechspider_seam;
static mechspider_Foot mechspider_foot[8];
static mechspider_Bit mechspider_bit[MECHSPIDER_BITS], mechspider_puff[MECHSPIDER_PUFFS];
static const char mechspider_set[] = " .:-=+x*o$#%&@'`,;\"~^_/\\|!";
static float mechspider_ink[sizeof mechspider_set][7];
static const char mechspider_calm[] = ".:-=+x*o#%&@";
static int mechspider_even[12];
static const unsigned char mechspider_dusk[9] = {1, 1, 16, 2, 17, 3, 4, 5, 6};

static float mechspider_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 mechspider_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 mechspider_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(mechspider_dot(a, a) + 1e-12f)); }
static V3 mechspider_sum(V3 o, V3 a, float x, V3 b, float y, V3 c, float z) { return add3(add3(add3(o, a, x), b, y), c, z); }
static float mechspider_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float mechspider_lim(float x, float a) { return fmaxf(-a, fminf(a, x)); }
static float mechspider_to(float dt, float rate) { return 1 - expf(-dt * rate); }

static mechspider_V mechspider_see(V3 p) {
    float d = 1 / (MECHSPIDER_D + p.y * MECHSPIDER_CT - p.z * MECHSPIDER_ST);
    return (mechspider_V){PW * .5f + mechspider_f * p.x * d, PH * .5f - mechspider_f * (p.y * MECHSPIDER_ST + p.z * MECHSPIDER_CT) * d, d, 0, 0};
}
static Point mechspider_ground(float x, float y) {
    float a = (x - PW * .5f) / mechspider_f, b = (PH * .5f - y) / mechspider_f, t = MECHSPIDER_D * MECHSPIDER_ST / fmaxf(MECHSPIDER_ST - b * MECHSPIDER_CT, .05f);
    return P(a * t, t * (MECHSPIDER_CT + b * MECHSPIDER_ST) - MECHSPIDER_D * MECHSPIDER_CT);
}
static void mechspider_fill(mechspider_V a, mechspider_V b, mechspider_V c, int w, int h, int face) {
    float bx = b.x - a.x, by = b.y - a.y, cx = c.x - a.x, cy = c.y - a.y, area = bx * cy - by * cx;
    if (!(fabsf(area) > 1e-4f))
        return;
    float lo = a.y + fminf(0, fminf(by, cy)) - .5f, hi = a.y + fmaxf(0, fmaxf(by, cy)) - .5f, in = 1 / area;
    if (hi < 0 || lo > h || a.x + fmaxf(0, fmaxf(bx, cx)) < 0 || a.x + fminf(0, fminf(bx, cx)) > w)
        return;
    int y0 = MAX(0, (int)ceilf(lo)), y1 = MIN(h - 1, (int)floorf(hi));
    float dv = cy * in, dq = -by * in, du = -dv - dq;
    for (int y = y0; y <= y1; y++) {
        float py = y + .5f - a.y, px = .5f - a.x, v0 = -py * cx * in + px * dv, q0 = bx * py * in + px * dq, u0 = 1 - v0 - q0, x0 = 0, x1 = w - 1;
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
        if (face < 0) {
            float *o = mechspider_sh + y * w;
            for (int x = i0; x <= i1; x++)
                o[x] = fmaxf(o[x], a.z + (v0 + dv * x) * (b.z - a.z) + (q0 + dq * x) * (c.z - a.z));
            continue;
        }
        mechspider_box[0] = MIN(mechspider_box[0], i0 / 2), mechspider_box[1] = MIN(mechspider_box[1], y / 3), mechspider_box[2] = MAX(mechspider_box[2], i1 / 2), mechspider_box[3] = MAX(mechspider_box[3], y / 3);
        for (int x = i0; x <= i1; x++) {
            float v = v0 + dv * x, q = q0 + dq * x, z = a.z + v * (b.z - a.z) + q * (c.z - a.z);
            mechspider_S *o = mechspider_s + y * w + x;
            if (o->z < z)
                *o = (mechspider_S){z, a.u + v * (b.u - a.u) + q * (c.u - a.u), a.v + v * (b.v - a.v) + q * (c.v - a.v), face};
        }
    }
}
static void mechspider_poly(const V3 *p, const float (*uv)[2], int n, mechspider_F f, V3 n0) {
    if (mechspider_n >= MECHSPIDER_FACES)
        return;
    bool seen = DOT(n0, add3(mechspider_cam, p[0], -1)) > 0, lit = DOT(n0, mechspider_sun) > 0;
    mechspider_V a[16];
    if (seen) {
        for (int k = 0; k < n; k++) {
            a[k] = mechspider_see(p[k]);
            a[k].x *= 2.f / CW, a[k].y *= 3.f / CH, a[k].u = uv[k][0], a[k].v = uv[k][1];
        }
        mechspider_face[mechspider_n] = f;
        for (int k = 1; k + 1 < n; k++)
            mechspider_fill(a[0], a[k], a[k + 1], GW * 2, GH * 3, mechspider_n);
        mechspider_n++;
    }
    if (lit) {
        V3 o = {mechspider_m.p.x, mechspider_m.p.y, 0};
        for (int k = 0; k < n; k++) {
            V3 d = add3(p[k], o, -1);
            a[k] = (mechspider_V){(DOT(d, mechspider_la) / MECHSPIDER_SR * .5f + .5f) * MECHSPIDER_SN, (DOT(d, mechspider_lb) / MECHSPIDER_SR * .5f + .5f) * MECHSPIDER_SN, DOT(d, mechspider_sun), 0, 0};
        }
        for (int k = 1; k + 1 < n; k++)
            mechspider_fill(a[0], a[k], a[k + 1], MECHSPIDER_SN, MECHSPIDER_SN, -1);
    }
}
static void mechspider_quad(V3 a, V3 b, V3 c, V3 d, V3 mid, int mat, int kind) {
    static const float uv[4][2] = {{0, 0}, {1, 0}, {1, 1}, {0, 1}};
    V3 s = add3(b, a, -1), e = add3(d, a, -1), s1 = add3(c, d, -1), e1 = add3(c, b, -1), n = UNIT(CROSS(add3(s, s1, 1), add3(e, e1, 1)));
    V3 o = add3(add3(add3(add3((V3){0}, a, .25f), b, .25f), c, .25f), d, .25f);
    if (DOT(n, add3(o, mid, -1)) < 0)
        n = add3((V3){0}, n, -1);
    float w = (sqrtf(DOT(s, s)) + sqrtf(DOT(s1, s1))) * .5f, h = (sqrtf(DOT(e, e)) + sqrtf(DOT(e1, e1))) * .5f;
    mechspider_poly((V3[]){a, b, c, d}, uv, 4, (mechspider_F){n, UNIT(add3(s, s1, 1)), UNIT(add3(e, e1, 1)), w, h, mechspider_n % 97, mat, kind}, n);
}
static void mechspider_loft(V3 o, V3 x, V3 s, V3 u, const mechspider_R *r, int m, float len, int top, int bevel, int side) {
    const int skin[8] = {top, bevel, side, MECHSPIDER_DARK, MECHSPIDER_DARK, MECHSPIDER_DARK, side, bevel};
    V3 p[2][8], mid[2];
    for (int i = 0; i < m; i++) {
        float w = r[i].w, c = r[i].c, hi = r[i].hi, lo = r[i].lo;
        const float y[8] = {c - w, w - c, w, w, w - c, c - w, -w, -w}, z[8] = {hi, hi, hi - c, lo + c, lo, lo, lo + c, hi - c};
        mid[1] = add3(add3(o, x, r[i].t * len), u, (hi + lo) * .5f);
        V3 c0 = add3(o, x, r[i].t * len);
        for (int k = 0; k < 8; k++)
            p[1][k] = add3(add3(c0, s, y[k]), u, z[k]);
        if (i) {
            V3 in = add3(add3((V3){0}, mid[0], .5f), mid[1], .5f);
            for (int k = 0; k < 8; k++)
                mechspider_quad(p[0][k], p[0][(k + 1) & 7], p[1][(k + 1) & 7], p[1][k], in, skin[k], MECHSPIDER_FLAT);
        }
        if (!i || i == m - 1) {
            V3 in = add3(mid[1], x, i ? -.1f : .1f), *q = p[1];
            mechspider_quad(q[0], q[1], q[2], q[7], in, bevel, MECHSPIDER_PLAIN), mechspider_quad(q[7], q[2], q[3], q[6], in, side, MECHSPIDER_PLAIN), mechspider_quad(q[6], q[3], q[4], q[5], in, side, MECHSPIDER_PLAIN);
        }
        memcpy(p[0], p[1], sizeof p[0]), mid[0] = mid[1];
    }
}
#define LOFT(o, x, s, u, r, len, top, bevel, side) mechspider_loft(o, x, s, u, r, sizeof(r) / sizeof *(r), len, top, bevel, side)
static void mechspider_can(V3 a, V3 b, float r0, float r1, int n, int mat, int cap) {
    V3 x = UNIT(add3(b, a, -1)), s = UNIT(CROSS(fabsf(x.z) > .8f ? (V3){1, 0, 0} : (V3){0, 0, 1}, x)), u = CROSS(x, s), ring[2][16];
    static const float uv[4][2] = {{0, 0}, {1, 0}, {1, 1}, {0, 1}};
    float disc[16][2], h = sqrtf(DOT(add3(b, a, -1), add3(b, a, -1)));
    for (int k = 0; k < n; k++) {
        float w = k * tau / n, c = cosf(w), e = sinf(w);
        ring[0][k] = add3(add3(a, s, c * r0), u, e * r0), ring[1][k] = add3(add3(b, s, c * r1), u, e * r1), disc[k][0] = c, disc[k][1] = e;
    }
    for (int k = 0; k < n; k++) {
        int l = (k + 1) % n;
        float w = (k + .5f) * tau / n;
        V3 nn = add3(add3((V3){0}, s, cosf(w)), u, sinf(w)), t = add3(add3((V3){0}, s, -sinf(w)), u, cosf(w));
        mechspider_poly((V3[]){ring[0][k], ring[0][l], ring[1][l], ring[1][k]}, uv, 4, (mechspider_F){UNIT(add3(nn, x, (r0 - r1) / fmaxf(h, .01f))), t, x, LG_PI / n, h, 0, mat, MECHSPIDER_ROUND}, nn);
    }
    if (cap < 0)
        return;
    mechspider_poly(ring[1], disc, n, (mechspider_F){x, s, u, r1, r1, 0, cap, MECHSPIDER_DISC}, x);
    mechspider_poly(ring[0], disc, n, (mechspider_F){add3((V3){0}, x, -1), s, u, r0, r0, 0, cap, MECHSPIDER_DISC}, add3((V3){0}, x, -1));
}
static void mechspider_dome(V3 o, V3 x, float r, float part, int mat) {
    V3 s = UNIT(CROSS((V3){0, 0, 1}, x)), u = CROSS(x, s);
    static const float uv[4][2] = {{0, 0}, {1, 0}, {1, 1}, {0, 1}};
    for (int i = 0; i < 5; i++)
        for (int k = 0; k < 14; k++) {
            V3 p[4], n = {0};
            for (int z = 0; z < 4; z++) {
                float a = (i + (z > 1)) * part / 5, w = (k + (z == 1 || z == 2)) * tau / 14;
                V3 d = add3(add3(add3((V3){0}, x, cosf(a)), s, sinf(a) * cosf(w)), u, sinf(a) * sinf(w));
                n = add3(n, d, 1), p[z] = add3(o, d, r);
            }
            mechspider_poly(p, uv, 4, (mechspider_F){o, x, s, r, r, 0, mat, MECHSPIDER_DOME}, n);
        }
}
static void mechspider_hose(V3 a, V3 b, V3 d, float r, int mat) {
    V3 was = a;
    for (int i = 1; i <= 6; i++) {
        float t = i / 6.f, v = 1 - t;
        V3 p = mechspider_sum((V3){0}, a, v * v, b, 2 * v * t, d, t * t);
        mechspider_can(was, p, r, r, 6, mat, -1);
        was = p;
    }
}

static void mechspider_axes(void) {
    float c = cosf(mechspider_m.a), s = sinf(mechspider_m.a);
    V3 f = {c, s, 0}, l = {-s, c, 0}, z = {0, 0, 1};
    mechspider_bf = UNIT(add3(f, z, mechspider_m.pitch)), mechspider_bl = UNIT(add3(l, z, mechspider_m.roll));
    mechspider_bu = UNIT(CROSS(mechspider_bf, mechspider_bl)), mechspider_bl = CROSS(mechspider_bu, mechspider_bf);
    mechspider_bo = (V3){mechspider_m.p.x, mechspider_m.p.y, mechspider_m.h};
}
static V3 mechspider_at(float x, float y, float z) { return mechspider_sum(mechspider_bo, mechspider_bf, x, mechspider_bl, y, mechspider_bu, z); }

static void mechspider_leg(int n) {
    static const mechspider_R link[] = {{0, .13f, .13f, -.13f, .04f}, {1, .12f, .12f, -.12f, .04f}};
    static const mechspider_R thigh[] = {{-.06f, .10f, .10f, -.10f, .03f}, {.10f, .175f, .16f, -.15f, .06f}, {.62f, .185f, .17f, -.17f, .065f}, {.93f, .125f, .12f, -.12f, .04f}};
    static const mechspider_R cover[] = {{.10f, .13f, .20f, .10f, .03f}, {.20f, .205f, .225f, .06f, .06f}, {.62f, .205f, .225f, .06f, .06f}, {.76f, .13f, .18f, .08f, .03f}};
    static const mechspider_R shin[] = {{-.05f, .10f, .10f, -.11f, .03f}, {.10f, .15f, .13f, -.14f, .05f}, {.45f, .125f, .11f, -.12f, .045f}, {.70f, .085f, .085f, -.085f, .03f}};
    static const mechspider_R plate[] = {{.06f, .10f, .20f, .08f, .03f}, {.14f, .165f, .235f, .08f, .05f}, {.42f, .14f, .205f, .08f, .045f}, {.62f, .07f, .14f, .05f, .02f}};
    static const mechspider_R claw[] = {{.68f, .075f, .075f, -.075f, .02f}, {.74f, .115f, .115f, -.115f, .035f}, {.80f, .095f, .095f, -.095f, .03f}, {1.0f, .012f, .012f, -.012f, .002f}};
    int q = n % 4, side = n < 4 ? 1 : -1;
    V3 up = {0, 0, 1}, h = mechspider_at(mechspider_hip[q][0], side * mechspider_hip[q][1], -.02f), e = {mechspider_foot[n].at.x, mechspider_foot[n].at.y, mechspider_foot[n].lift};
    V3 d = add3(e, h, -1), out = UNIT((V3){d.x, d.y, 0}), s = CROSS(up, out), t = add3(add3(h, out, .34f), up, .03f);
    d = add3(e, t, -1);
    float l = sqrtf(DOT(d, d)), most = (MECHSPIDER_L1 + MECHSPIDER_L2) * .997f, least = .68f;
    V3 x = UNIT(d);
    if (l > most || l < least)
        l = l > most ? most : least, e = add3(t, x, l);
    float a = (l * l + MECHSPIDER_L1 * MECHSPIDER_L1 - MECHSPIDER_L2 * MECHSPIDER_L2) / (2 * l), rise = sqrtf(fmaxf(0, MECHSPIDER_L1 * MECHSPIDER_L1 - a * a));
    V3 k = add3(add3(t, x, a), CROSS(x, s), rise);
    if (CROSS(x, s).z < 0)
        k = add3(add3(t, x, a), CROSS(x, s), -rise);
    mechspider_can(add3(h, mechspider_bu, -.24f), add3(h, mechspider_bu, .20f), .21f, .20f, 12, MECHSPIDER_DARK, MECHSPIDER_STEEL);
    LOFT(h, UNIT(add3(t, h, -1)), s, UNIT(CROSS(UNIT(add3(t, h, -1)), s)), link, .36f, MECHSPIDER_DARK, MECHSPIDER_DARK, MECHSPIDER_DARK);
    V3 tx = UNIT(add3(k, t, -1)), tu = CROSS(tx, s), kx = UNIT(add3(e, k, -1)), ku = CROSS(kx, s);
    mechspider_can(add3(t, s, -.15f), add3(t, s, .15f), .15f, .15f, 10, MECHSPIDER_DARK, MECHSPIDER_STEEL);
    LOFT(t, tx, s, tu, thigh, MECHSPIDER_L1, MECHSPIDER_PLATE, MECHSPIDER_PLATE, MECHSPIDER_DARK);
    LOFT(t, tx, s, tu, cover, MECHSPIDER_L1, MECHSPIDER_PLATE, MECHSPIDER_PLATE, MECHSPIDER_PLATE);
    mechspider_can(add3(k, s, -.20f), add3(k, s, .20f), .185f, .185f, 14, MECHSPIDER_DARK, MECHSPIDER_RED);
    LOFT(k, kx, s, ku, shin, MECHSPIDER_L2, MECHSPIDER_DARK, MECHSPIDER_DARK, MECHSPIDER_DARK);
    LOFT(k, kx, s, ku, plate, MECHSPIDER_L2, MECHSPIDER_PLATE, MECHSPIDER_PLATE, MECHSPIDER_PLATE);
    LOFT(k, kx, s, ku, claw, MECHSPIDER_L2, MECHSPIDER_STEEL, MECHSPIDER_STEEL, MECHSPIDER_STEEL);
    V3 p0 = add3(add3(t, tx, -.02f), tu, .29f), p1 = add3(add3(k, kx, -.16f), ku, .20f), y = UNIT(add3(p1, p0, -1));
    mechspider_can(p0, add3(p0, y, .64f), .078f, .078f, 8, MECHSPIDER_DARK, MECHSPIDER_STEEL);
    mechspider_can(add3(p0, y, .58f), add3(p0, y, .68f), .098f, .098f, 8, MECHSPIDER_RED, MECHSPIDER_DARK);
    mechspider_can(add3(p0, y, .68f), p1, .045f, .045f, 6, MECHSPIDER_STEEL, -1);
    mechspider_can(add3(p1, s, -.12f), add3(p1, s, .12f), .07f, .07f, 8, MECHSPIDER_DARK, MECHSPIDER_STEEL);
}
static void mechspider_body(void) {
    static const mechspider_R front[] = {{1.06f, .26f, .06f, -.16f, .07f}, {.82f, .50f, .22f, -.26f, .13f}, {.12f, .66f, .34f, -.30f, .19f}, {-.52f, .62f, .34f, -.30f, .19f}, {-.86f, .34f, .20f, -.22f, .12f}};
    static const mechspider_R deck[] = {{.02f, .30f, .40f, .20f, .06f}, {-.12f, .38f, .45f, .20f, .08f}, {-.50f, .34f, .44f, .20f, .08f}, {-.70f, .20f, .34f, .16f, .06f}};
    static const mechspider_R rear[] = {{-1.02f, .32f, .24f, -.16f, .10f}, {-1.28f, .70f, .50f, -.30f, .22f}, {-1.92f, .84f, .62f, -.34f, .28f}, {-2.42f, .60f, .44f, -.22f, .22f}, {-2.68f, .26f, .20f, -.06f, .09f}};
    static const mechspider_R grill[] = {{-1.30f, .36f, .62f, .40f, .10f}, {-1.42f, .43f, .72f, .40f, .12f}, {-2.02f, .43f, .75f, .40f, .12f}, {-2.20f, .34f, .64f, .36f, .10f}};
    LOFT(mechspider_bo, mechspider_bf, mechspider_bl, mechspider_bu, front, 1, MECHSPIDER_HULL, MECHSPIDER_HULL, MECHSPIDER_HULL);
    LOFT(mechspider_bo, mechspider_bf, mechspider_bl, mechspider_bu, deck, 1, MECHSPIDER_HULL, MECHSPIDER_PLATE, MECHSPIDER_DARK);
    LOFT(mechspider_bo, mechspider_bf, mechspider_bl, mechspider_bu, rear, 1, MECHSPIDER_PLATE, MECHSPIDER_PLATE, MECHSPIDER_PLATE);
    LOFT(mechspider_bo, mechspider_bf, mechspider_bl, mechspider_bu, grill, 1, MECHSPIDER_VENT, MECHSPIDER_RED, MECHSPIDER_DARK);
    mechspider_can(mechspider_at(-.78f, 0, 0), mechspider_at(-1.12f, 0, .02f), .22f, .22f, 12, MECHSPIDER_CABLE, -1);
    for (int k = -1; k <= 1; k += 2) {
        mechspider_hose(mechspider_at(-.60f, k * .30f, .28f), mechspider_at(-.98f, k * .40f, .66f), mechspider_at(-1.34f, k * .42f, .40f), .055f, MECHSPIDER_CABLE);
        mechspider_hose(mechspider_at(-.66f, k * .16f, .34f), mechspider_at(-1.0f, k * .18f, .62f), mechspider_at(-1.36f, k * .20f, .48f), .042f, MECHSPIDER_CABLE);
        mechspider_can(mechspider_at(-2.40f, k * .30f, .20f), mechspider_at(-2.78f, k * .34f, .30f), .135f, .15f, 12, MECHSPIDER_STEEL, MECHSPIDER_CORE);
    }
}
static void mechspider_turret(void) {
    static const mechspider_R shell[] = {{-.52f, .26f, .42f, .06f, .09f}, {-.28f, .45f, .62f, .00f, .15f}, {.12f, .50f, .70f, -.04f, .16f}, {.28f, .44f, .66f, -.02f, .15f}};
    static const mechspider_R brow[] = {{-.34f, .15f, .68f, .44f, .04f}, {-.20f, .22f, .76f, .44f, .06f}, {.24f, .26f, .83f, .50f, .06f}, {.52f, .22f, .83f, .75f, .02f}};
    static const mechspider_R ear[] = {{-.20f, .05f, .34f, .12f, .02f}, {-.06f, .09f, .40f, .06f, .03f}, {.18f, .09f, .40f, .08f, .03f}, {.30f, .05f, .32f, .14f, .02f}};
    V3 o = mechspider_neck = mechspider_at(.36f, 0, .33f), f = {cosf(mechspider_m.aim), sinf(mechspider_m.aim), 0};
    f = UNIT(add3(f, mechspider_bu, -DOT(f, mechspider_bu)));
    V3 l = CROSS(mechspider_bu, f);
    mechspider_can(o, add3(o, mechspider_bu, .20f), .46f, .42f, 16, MECHSPIDER_DARK, MECHSPIDER_STEEL);
    o = add3(o, mechspider_bu, .20f);
    float c = cosf(mechspider_m.tilt), s = sinf(mechspider_m.tilt);
    V3 x = add3(add3((V3){0}, f, c), mechspider_bu, s), u = add3(add3((V3){0}, mechspider_bu, c), f, -s);
    LOFT(o, x, l, u, shell, 1, MECHSPIDER_HEAD, MECHSPIDER_HEAD, MECHSPIDER_HEAD);
    LOFT(o, x, l, u, brow, 1, MECHSPIDER_PLATE, MECHSPIDER_PLATE, MECHSPIDER_DARK);
    for (int k = -1; k <= 1; k += 2) {
        LOFT(add3(o, l, k * .55f), x, l, u, ear, 1, MECHSPIDER_PLATE, MECHSPIDER_PLATE, MECHSPIDER_PLATE);
        V3 a = mechspider_sum(o, x, .26f, l, k * .55f, u, .25f);
        mechspider_can(a, add3(a, x, .12f), .075f, .075f, 8, MECHSPIDER_DARK, MECHSPIDER_SENSOR);
    }
    V3 e = mechspider_sum(o, x, .22f, l, 0, u, .32f);
    mechspider_can(e, add3(e, x, .20f), .43f, .43f, 16, MECHSPIDER_DARK, -1);
    mechspider_can(add3(e, x, .16f), add3(e, x, .25f), .445f, .40f, 16, MECHSPIDER_STEEL, MECHSPIDER_DARK);
    mechspider_dome(add3(e, x, .14f), x, .365f, 1.35f, MECHSPIDER_LENS);
    mechspider_eye = add3(e, x, .50f), mechspider_ray = x, mechspider_glass = add3(e, x, .14f);
}

static void mechspider_light(const mechspider_S *g, float sx, float sy, float *o) {
    static const float base[][4] = {{.40f, .45f, .53f, .9f}, {.58f, .63f, .71f, 1.0f}, {.135f, .15f, .185f, .6f}, {.92f, .20f, .13f, .7f}, {.72f, .77f, .84f, 1.5f}, {.30f, .33f, .39f, .6f}, {.02f, .01f, .01f, 1.2f}, {.10f, .105f, .125f, .4f}, {.9f, .15f, .10f, .8f}, {.06f, .06f, .07f, .2f}, {.35f, .395f, .475f, 1.0f}};
    const mechspider_F *f = mechspider_face + g->f;
    float d = 1 / g->z, X = (sx - PW * .5f) / mechspider_f * d, q = (PH * .5f - sy) / mechspider_f * d, u = g->u, v = g->v, wear = 0, glow = 0;
    V3 p = {X, d * MECHSPIDER_CT + q * MECHSPIDER_ST - MECHSPIDER_D * MECHSPIDER_CT, MECHSPIDER_D * MECHSPIDER_ST - d * MECHSPIDER_ST + q * MECHSPIDER_CT}, n = f->n, view = UNIT(add3(mechspider_cam, p, -1));
    float c[4];
    memcpy(c, base[f->mat], sizeof c);
    if (f->kind == MECHSPIDER_FLAT) {
        float a = fminf(u, 1 - u) * f->w, b = fminf(v, 1 - v) * f->h, e = fminf(a, b), k = 1 + .22f * (noise(u * f->w * 9 + f->seed, v * f->h * 9 + 7) - .5f);
        n = UNIT(add3(add3(n, f->t, (u - .5f) * .22f), f->b, (v - .5f) * .30f));
        if (f->mat == MECHSPIDER_VENT && a > .06f && b > .05f && f->w > .3f) {
            float w = v * f->h / .235f;
            w -= floorf(w);
            k = w < .5f ? .06f : 1.25f, glow = w < .5f ? .13f : 0;
        } else if ((f->mat <= MECHSPIDER_HEAD || f->mat == MECHSPIDER_HULL) && f->w > .30f && f->h > .30f) {
            if (f->h > .45f && sq(a - .11f) + sq(b - .11f) < sq(.036f))
                wear = .8f;
            else if (e > .16f && e < .195f)
                k *= .55f;
        }
        wear = fmaxf(wear, step3(.055f, .018f, e) * (f->mat == MECHSPIDER_DARK ? .10f : fminf(f->w, f->h) > .25f ? .60f : .22f));
        for (int z = 0; z < 3; z++)
            c[z] *= k;
    } else if (f->kind == MECHSPIDER_ROUND) {
        float w = (u * 2 - 1) * f->w;
        n = add3(add3((V3){0}, n, cosf(w)), f->t, sinf(w));
        if (f->mat == MECHSPIDER_CABLE)
            c[0] *= .6f + .8f * (sinf(v * f->h * 60) > 0), c[1] = c[0] * 1.05f, c[2] = c[0] * 1.2f;
        wear = step3(.03f, .008f, fminf(v, 1 - v) * f->h) * .3f;
    } else if (f->kind == MECHSPIDER_DISC) {
        float r = hypotf(u, v);
        if (f->mat == MECHSPIDER_RED) {
            if (r < .42f)
                memcpy(c, base[r < .22f ? MECHSPIDER_STEEL : MECHSPIDER_DARK], sizeof c);
            wear = step3(.80f, .95f, r) * .5f;
        } else if (f->mat == MECHSPIDER_SENSOR)
            glow = r < .7f ? 1.0f : 0;
        else if (f->mat == MECHSPIDER_CORE)
            glow = .22f * sat(1 - r);
        else
            wear = step3(.85f, .97f, r) * .4f;
    } else if (f->kind == MECHSPIDER_DOME)
        n = UNIT(add3(p, f->n, -1));
    for (int z = 0; z < 3; z++)
        c[z] = mixf(c[z], (const float[]){.78f, .83f, .90f}[z], wear);
    V3 t = add3(p, (V3){mechspider_m.p.x, mechspider_m.p.y, 0}, -1), half = UNIT(add3(mechspider_sun, view, 1));
    float nl = DOT(n, mechspider_sun), sun = 0;
    if (nl > 0) {
        float x = (DOT(t, mechspider_la) / MECHSPIDER_SR * .5f + .5f) * MECHSPIDER_SN, y = (DOT(t, mechspider_lb) / MECHSPIDER_SR * .5f + .5f) * MECHSPIDER_SN, h = DOT(t, mechspider_sun) - .07f;
        for (int k = 0; k < 4; k++) {
            int i = (int)(x + (k & 1 ? .8f : -.8f)), j = (int)(y + (k & 2 ? .8f : -.8f));
            sun += (unsigned)i >= MECHSPIDER_SN || (unsigned)j >= MECHSPIDER_SN || mechspider_sh[j * MECHSPIDER_SN + i] < h ? .25f : 0;
        }
    } else
        nl = 0;
    float nv = fmaxf(0, DOT(n, view)), nh = fmaxf(0, DOT(n, half)), s2 = nh * nh, s8 = sq(sq(s2)), s32 = sq(sq(s8)), rim = 1 - nv;
    V3 r = add3(add3((V3){0}, n, 2 * nv), view, -1);
    float sky = step3(.10f, .75f, r.z) * .35f + .55f * expf(-sq((r.z - .55f + .25f * r.x) / .16f)) + .25f * expf(-sq((r.x * .8f + r.y * .6f + .25f) / .14f)), low = .55f + .45f * sat(p.z * .8f);
    rim = rim * rim * rim;
    float amb = (.23f + .22f * n.z + .40f * fmaxf(0, .42f * n.x - .78f * n.y + .46f * n.z)) * low, key = nl * sun * 1.25f, spec = f->mat == MECHSPIDER_LENS ? s32 * .5f + 1.3f * step3(.955f, .985f, nh) : c[3] * (sun * (.22f * s8 + .75f * s32) + .16f * sky * low);
    o[0] = c[0] * (amb * .92f + key * .95f) + spec * .90f + rim * .10f * c[3];
    o[1] = c[1] * (amb * 1.0f + key) + spec * 1.0f + rim * .16f * c[3];
    o[2] = c[2] * (amb * 1.16f + key * 1.05f) + spec * 1.12f + rim * .27f * c[3];
    V3 l = add3(mechspider_eye, p, -1);
    float r2 = DOT(l, l), in = 1 / sqrtf(r2 + 1e-4f), cone = -DOT(l, mechspider_ray) * in, red = step3(.30f, .95f, cone) * (fmaxf(0, DOT(n, l) * in) * .9f + .10f) * 1.1f / (1 + .8f * r2);
    if (f->mat == MECHSPIDER_HULL || f->mat == MECHSPIDER_DARK) {
        V3 w = add3(p, mechspider_neck, -1);
        float a = DOT(w, mechspider_bu), b = sqrtf(fmaxf(0, DOT(w, w) - a * a)), k = a < .22f ? 1 - .48f * step3(.80f, .45f, b) : 1;
        o[0] *= k, o[1] *= k, o[2] *= k;
    }
    if (f->mat != MECHSPIDER_LENS)
        o[0] += red * (.35f + c[0]), o[1] += red * .10f * (.2f + c[1]), o[2] += red * .06f * (.2f + c[2]);
    o[0] += glow * 1.1f, o[1] += glow * .22f, o[2] += glow * .10f;
    if (f->mat == MECHSPIDER_LENS) {
        float z = DOT(n, f->t), w = sqrtf(fmaxf(0, 1 - z * z)) * 1.03f, i = mechspider_m.iris, beat = 1 + .05f * sinf(lg_time * 1.7f);
        V3 b = CROSS(f->t, f->b);
        float turn = atan2f(DOT(n, b), DOT(n, f->b)) + w * 1.2f, blade = .72f + .28f * sinf(turn * 9), hot = expf(-sq(sq(w / (i * .72f + .05f)))), ring = expf(-sq((w - i - .07f) / .05f)), wide = step3(i, i + .06f, w) * step3(.93f, .84f, w);
        o[0] += (1.5f * hot + .80f * step3(i + .02f, i - .06f, w) + .50f * wide * blade) * beat, o[1] += (1.35f * hot * hot + .06f * wide * blade) * beat, o[2] += (.95f * hot * hot + .04f * wide * blade) * beat;
        o[0] *= 1 - .90f * ring, o[1] *= 1 - .9f * ring, o[2] *= 1 - .9f * ring;
        o[0] += .85f * expf(-sq((w - .90f) / .06f)), o[1] += .10f * expf(-sq((w - .90f) / .06f));
    }
}

static Point mechspider_spot(int n, Point c, float a, float r) {
    int q = n % 4;
    float x = mechspider_home[q][0] * r, y = (n < 4 ? 1 : -1) * mechspider_home[q][1] * r, co = cosf(a), s = sinf(a);
    return P(c.x + co * x - s * y, c.y + s * x + co * y);
}
static float mechspider_over(Point c, float a) {
    float worst = 0;
    for (int n = 0; n < 18; n++) {
        V3 p = n < 16 ? (V3){0, 0, n < 8 ? 0 : 1.95f} : (V3){c.x + .6f * cosf(a), c.y + .6f * sinf(a), 2.60f};
        if (n < 16) {
            Point e = mechspider_spot(n % 8, c, a, n < 8 ? 1.05f : .74f);
            p.x = e.x, p.y = e.y;
        } else if (n == 17)
            p = (V3){c.x - 2.8f * cosf(a), c.y - 2.8f * sinf(a), 1.5f};
        mechspider_V s = mechspider_see(p);
        worst = fmaxf(worst, fmaxf(fmaxf(PW * .012f - s.x, s.x - PW * .988f), fmaxf(PH * (n < 8 ? .04f : .055f) - s.y, s.y - PH * .985f)));
    }
    return worst / mechspider_u;
}
static void mechspider_plan(void) {
    float dx = mechspider_m.q.x - mechspider_m.p.x, dy = mechspider_m.q.y - mechspider_m.p.y, b = hypotf(dx, dy) > .5f ? atan2f(dy, dx) : mechspider_m.a, best = 1e9f;
    for (int r = 0; r < 17; r++)
        for (int k = -30; k <= 30; k++) {
            float a = b + k * LG_PI / 30, R = MECHSPIDER_R + r * .35f, cost = fabsf(k * LG_PI / 30) + 2.2f * fmaxf(0, sinf(a) + .60f) + r * .30f;
            if (cost >= best)
                continue;
            Point g = P(mechspider_m.q.x - cosf(a) * R, mechspider_m.q.y - sinf(a) * R);
            cost += 40 * mechspider_over(g, a);
            if (cost < best)
                best = cost, mechspider_m.goal = g, mechspider_m.dist = R;
        }
}
static void mechspider_burst(Point p, int n, float power, bool sparks) {
    static unsigned seed;
    for (int k = 0; k < MECHSPIDER_PUFFS && n > 0; k++)
        if (mechspider_puff[k].age >= mechspider_puff[k].life) {
            float a = rand1(seed++) * tau, v = power * (.5f + .7f * rand1(seed++));
            mechspider_puff[k] = (mechspider_Bit){p.x, p.y, .04f, cosf(a) * v, sinf(a) * v, .25f * power, 0, .45f + .4f * rand1(seed++)}, n--;
        }
    for (int k = 0, m = sparks ? 9 : 0; k < MECHSPIDER_BITS && m > 0; k++)
        if (mechspider_bit[k].age >= mechspider_bit[k].life) {
            float a = rand1(seed++) * tau, v = 1.0f + 2.2f * rand1(seed++), up = 1.2f + 2.0f * rand1(seed++), life = .18f + .24f * rand1(seed++);
            mechspider_bit[k] = (mechspider_Bit){p.x, p.y, .05f, cosf(a) * v, sinf(a) * v, up, 0, life}, m--;
        }
}
static Point mechspider_next(int n, float ahead) {
    float a = mechspider_m.a + mechspider_m.w * ahead;
    return mechspider_spot(n, P(mechspider_m.p.x + mechspider_m.v.x * ahead, mechspider_m.p.y + mechspider_m.v.y * ahead), a, 1);
}
static void mechspider_feet(float dt) {
    float speed = hypotf(mechspider_m.v.x, mechspider_m.v.y) + fabsf(mechspider_m.w) * 1.7f, take = mixf(.19f, .088f, sat(speed / 11)), worst[2] = {0, 0};
    bool busy = false;
    for (int n = 0; n < 8; n++) {
        int g = (n % 4 + n / 4) & 1;
        busy |= mechspider_foot[n].g < 1;
        worst[g] = fmaxf(worst[g], separation(mechspider_foot[n].at, mechspider_next(n, 0)));
    }
    for (int n = 0; n < 8; n++) {
        float c = cosf(mechspider_m.a), s = sinf(mechspider_m.a), hx = mechspider_hip[n % 4][0], hy = (n < 4 ? 1 : -1) * mechspider_hip[n % 4][1];
        float far = hypotf(mechspider_foot[n].at.x - mechspider_m.p.x - c * hx + s * hy, mechspider_foot[n].at.y - mechspider_m.p.y - s * hx - c * hy) - .34f;
        if (mechspider_foot[n].g >= 1 && far * far + mechspider_m.h * mechspider_m.h > sq((MECHSPIDER_L1 + MECHSPIDER_L2) * .955f))
            mechspider_foot[n].from = mechspider_foot[n].at, mechspider_foot[n].g = 0;
    }
    int g = worst[1] > worst[0];
    if (!busy && worst[g] > (speed > .4f ? .26f : .05f))
        for (int n = 0; n < 8; n++)
            if (((n % 4 + n / 4) & 1) == g && mechspider_foot[n].g >= 1)
                mechspider_foot[n].from = mechspider_foot[n].at, mechspider_foot[n].g = 0;
    for (int n = 0; n < 8; n++) {
        mechspider_Foot *f = &mechspider_foot[n];
        if (f->g >= 1)
            continue;
        f->g = fminf(1, f->g + dt / take);
        if (f->g < .8f)
            f->to = mechspider_next(n, (1 - f->g) * take + take * .52f), f->high = .16f + .16f * sat(separation(f->from, f->to) / 1.4f);
        f->at = lerp(f->from, f->to, step3(.04f, .96f, f->g));
        f->lift = f->high * powf(sat(sinf(LG_PI * f->g)), .8f);
        if (f->g >= 1) {
            f->lift = 0;
            if (speed > 6)
                mechspider_burst(f->at, 1, .5f, false);
        }
    }
}
static float mechspider_bear(void) {
    float x = mechspider_m.p.x + .36f * cosf(mechspider_m.a), y = mechspider_m.p.y + .36f * sinf(mechspider_m.a), dx = mechspider_m.q.x - x, dy = mechspider_m.q.y - y;
    return hypotf(dx, dy) > .12f ? atan2f(dy, dx) : mechspider_m.aim;
}
static void mechspider_step(float dt) {
    float b0 = mechspider_bear(), dx = mechspider_m.q.x - mechspider_m.p.x, dy = mechspider_m.q.y - mechspider_m.p.y, d = hypotf(dx, dy), face = d > .3f ? atan2f(dy, dx) : mechspider_m.a, rel = mechspider_wrap(face - mechspider_m.a);
    Point e = P(mechspider_m.goal.x - mechspider_m.p.x, mechspider_m.goal.y - mechspider_m.p.y), v0 = mechspider_m.v, want = {0, 0};
    float l = hypotf(e.x, e.y), turn = 0, crouch = 0;
    if (mechspider_m.jump < 0) {
        if (mechspider_m.go && !mechspider_m.lock) {
            mechspider_m.face = face;
            if (l < .45f && fabsf(rel) < .40f && mechspider_m.rush < 3.6f)
                mechspider_m.lock = true;
        }
        turn = mechspider_wrap(mechspider_m.face - mechspider_m.a);
        if (mechspider_m.go && l < .025f && fabsf(turn) < .02f && hypotf(v0.x, v0.y) < .15f)
            mechspider_m.go = false;
        if (mechspider_m.go) {
            float s = fminf(13.5f, fminf(sqrtf(2 * 26 * l), 8.5f * l)) / fmaxf(l, 1e-3f);
            s *= mechspider_m.hold ? .15f : 1, want = P(e.x * s, e.y * s), turn = mechspider_lim(turn * 10, 7.5f);
        } else
            turn = 0;
        float k = mechspider_to(dt, 12);
        mechspider_m.v = lerp(mechspider_m.v, want, k), mechspider_m.w += (turn - mechspider_m.w) * mechspider_to(dt, 18);
        if (!mechspider_m.go && hypotf(mechspider_m.v.x, mechspider_m.v.y) < .02f && fabsf(mechspider_m.w) < .02f)
            mechspider_m.v = P(0, 0), mechspider_m.w = 0;
        mechspider_m.p = P(mechspider_m.p.x + mechspider_m.v.x * dt, mechspider_m.p.y + mechspider_m.v.y * dt), mechspider_m.a = mechspider_wrap(mechspider_m.a + mechspider_m.w * dt);
        mechspider_feet(dt);
    } else {
        float t0 = mechspider_m.jump, t = mechspider_m.jump += dt, up = .17f, land = up + mechspider_m.air;
        if (t < up) {
            crouch = .42f * step3(0, up, t), mechspider_m.v = lerp(mechspider_m.v, P(0, 0), mechspider_to(dt, 25)), mechspider_m.w *= 1 - mechspider_to(dt, 25);
            mechspider_m.p = P(mechspider_m.p.x + mechspider_m.v.x * dt, mechspider_m.p.y + mechspider_m.v.y * dt), mechspider_m.a = mechspider_wrap(mechspider_m.a + mechspider_m.w * dt), mechspider_m.from = mechspider_m.p;
        } else if (t0 < land) {
            float s = sat((t - up) / mechspider_m.air), was = sat((t0 - up) / mechspider_m.air), tuck = step3(0, .35f, s) * step3(1, .62f, s) * fminf(1, mechspider_m.apex / .6f);
            mechspider_m.p = lerp(mechspider_m.from, mechspider_m.to, s);
            mechspider_m.a = mechspider_wrap(mechspider_m.a + rel * mechspider_to(dt, 12));
            float arc = mechspider_m.apex * 4 * s * (1 - s), foot = (mechspider_m.apex + .20f) * 4 * s * (1 - s) + .30f * tuck;
            for (int n = 0; n < 8; n++) {
                Point w = mechspider_spot(n, mechspider_m.p, mechspider_m.a, 1 - .25f * tuck);
                mechspider_foot[n].at = s < .12f ? lerp(mechspider_foot[n].from, w, s / .12f) : w, mechspider_foot[n].lift = foot, mechspider_foot[n].g = 1;
            }
            mechspider_m.h = 1.0f + arc + .10f * tuck - .42f * step3(.12f, 0, s), mechspider_m.hv = 0;
            if (was < 1 && s >= 1) {
                mechspider_m.h = 1.0f, mechspider_m.hv = -5.6f, mechspider_m.v = P(0, 0), mechspider_m.w = 0;
                for (int n = 0; n < 8; n++)
                    mechspider_foot[n].lift = 0, mechspider_burst(mechspider_foot[n].at, 5, 1.7f, true);
            }
        } else if (t > land + .45f)
            mechspider_m.jump = -1, mechspider_m.go = false, mechspider_m.goal = mechspider_m.p, mechspider_m.face = mechspider_m.a, mechspider_m.dist = fmaxf(d, mechspider_m.dist - .55f);
        if (t < up)
            for (int n = 0; n < 8; n++)
                mechspider_foot[n].from = mechspider_foot[n].at;
    }
    float speed = hypotf(mechspider_m.v.x, mechspider_m.v.y), c = cosf(mechspider_m.a), s = sinf(mechspider_m.a), ax = (mechspider_m.v.x - v0.x) / dt, ay = (mechspider_m.v.y - v0.y) / dt;
    mechspider_m.ax += (ax - mechspider_m.ax) * mechspider_to(dt, 20), mechspider_m.ay += (ay - mechspider_m.ay) * mechspider_to(dt, 20);
    mechspider_m.run += (sat(speed / 7) - mechspider_m.run) * mechspider_to(dt, 12);
    if (mechspider_m.jump < .17f || mechspider_m.jump > .17f + mechspider_m.air) {
        float want0 = .98f - .20f * mechspider_m.run - crouch;
        for (int k = 0; k < 2; k++)
            mechspider_m.hv += ((want0 - mechspider_m.h) * 420 - mechspider_m.hv * 24) * dt * .5f, mechspider_m.h += mechspider_m.hv * dt * .5f;
        if (mechspider_m.h < .46f)
            mechspider_m.h = .46f, mechspider_m.hv = fmaxf(mechspider_m.hv, 0);
    }
    float fwd = c * mechspider_m.ax + s * mechspider_m.ay, left = c * mechspider_m.ay - s * mechspider_m.ax, tp = mechspider_lim(-fwd * .0032f, .20f), tr = mechspider_lim(-left * .0032f, .20f);
    for (int k = 0; k < 2; k++) {
        mechspider_m.pv += ((tp - mechspider_m.pitch) * 260 - mechspider_m.pv * 19) * dt * .5f, mechspider_m.pitch += mechspider_m.pv * dt * .5f;
        mechspider_m.rv += ((tr - mechspider_m.roll) * 260 - mechspider_m.rv * 19) * dt * .5f, mechspider_m.roll += mechspider_m.rv * dt * .5f;
    }
    float b1 = mechspider_bear();
    mechspider_m.aim += mechspider_wrap(b1 - b0);
    for (int k = 0; k < 4; k++) {
        float off = mechspider_wrap(b1 - mechspider_m.aim);
        mechspider_m.aimv += (off * 2900 - mechspider_m.aimv * 88) * dt * .25f, mechspider_m.aim += mechspider_m.aimv * dt * .25f;
    }
    mechspider_m.aim = mechspider_wrap(mechspider_m.aim), mechspider_err = mechspider_wrap(mechspider_bear() - mechspider_m.aim);
    mechspider_m.near += (step3(8.5f, 2.4f, d) - mechspider_m.near) * mechspider_to(dt, 9);
    mechspider_m.iris = mixf(.62f, .34f, mechspider_m.near) + .014f * sinf(lg_time * .8f);
    mechspider_m.tilt += (mixf(.36f, .12f, step3(5, 1.5f, d)) - mechspider_m.tilt) * mechspider_to(dt, 14);
    for (int k = 0; k < MECHSPIDER_BITS; k++) {
        mechspider_Bit *b = mechspider_bit + k;
        if (b->age >= b->life)
            continue;
        b->age += dt, b->vz -= 11 * dt, b->x += b->vx * dt, b->y += b->vy * dt, b->z += b->vz * dt;
        if (b->z < 0)
            b->z = 0, b->vz *= -.4f;
    }
    for (int k = 0; k < MECHSPIDER_PUFFS; k++) {
        mechspider_Bit *b = mechspider_puff + k;
        if (b->age >= b->life)
            continue;
        float drag = 1 - mechspider_to(dt, 5);
        b->age += dt, b->x += b->vx * dt, b->y += b->vy * dt, b->z += b->vz * dt, b->vx *= drag, b->vy *= drag, b->vz *= drag;
    }
}
static void mechspider_steer(float dt, bool first) {
    bool moved = false;
    Point q = mechspider_ground(mx, my), px = P(mx, my);
    float quick = separation(px, mechspider_m.was) / fmaxf(dt, .005f) / PW;
    mechspider_m.was = px;
    mechspider_m.rush += (separation(q, mechspider_m.q) / fmaxf(dt, .005f) - mechspider_m.rush) * mechspider_to(dt, 10);
    if (separation(q, mechspider_m.q) > 1e-4f)
        mechspider_m.q = q, moved = true;
    bool rest = mechspider_m.still > .18f && mechspider_m.rush < .05f && !mechspider_m.rested;
    mechspider_m.rested = rest || (mechspider_m.rested && !moved);
    if (!first && mechspider_m.jump < 0 && (moved || rest || mechspider_m.jump != mechspider_m.last)) {
        float dx = q.x - mechspider_m.p.x, dy = q.y - mechspider_m.p.y, d = hypotf(dx, dy), rel = d > .3f ? mechspider_wrap(atan2f(dy, dx) - mechspider_m.a) : 0, dist = mechspider_m.dist;
        bool loose = mechspider_m.go && !mechspider_m.lock, off = fabsf(rel) > (rest ? .45f : 1.10f) || d > dist + (rest ? .35f : 1.20f) || d < dist - (rest ? .60f : 1.70f);
        if (loose)
            mechspider_plan();
        else if (off || dy > .20f * d) {
            Point goal = mechspider_m.goal;
            mechspider_plan();
            if (off || separation(mechspider_m.goal, mechspider_m.p) > (rest ? 1.6f : 2.9f))
                mechspider_m.go = true, mechspider_m.lock = false;
            else
                mechspider_m.goal = goal, mechspider_m.dist = dist;
        }
    }
    mechspider_m.last = mechspider_m.jump;
    if (lg_flick(1e9f, .9f) && mechspider_m.jump < 0)
        mechspider_m.wish = .9f;
    mechspider_m.still = quick < .25f ? mechspider_m.still + dt : 0;
    mechspider_m.swing = fmaxf(mechspider_m.swing, separation(px, mechspider_m.calm));
    if (mechspider_m.wish > 0) {
        mechspider_m.wish -= dt;
        if (quick < .5f && separation(px, mechspider_m.calm) < fminf(.075f * PW, .5f * mechspider_m.swing)) {
            float dx = mechspider_m.q.x - mechspider_m.p.x, dy = mechspider_m.q.y - mechspider_m.p.y, d = hypotf(dx, dy) + 1e-3f, l = fmaxf(0, fminf(d - mechspider_m.dist + .55f, 2.6f)), a = atan2f(dy, dx);
            mechspider_plan();
            Point back = separation(mechspider_m.goal, mechspider_m.p) < 1.2f ? mechspider_m.goal : mechspider_m.p, to = back;
            for (; l > .05f; l -= .1f) {
                to = P(mechspider_m.p.x + dx / d * l, mechspider_m.p.y + dy / d * l);
                if (mechspider_over(to, a) <= 0)
                    break;
                to = back;
            }
            for (mechspider_m.apex = 1.05f; mechspider_m.apex > .1f && mechspider_see((V3){to.x, fmaxf(to.y, mechspider_m.p.y) + 1.6f, 2.62f + mechspider_m.apex}).y < .012f * PH;)
                mechspider_m.apex -= .05f;
            mechspider_m.to = to, mechspider_m.air = .22f + .17f * mechspider_m.apex + .03f * l, mechspider_m.jump = 0, mechspider_m.wish = 0;
        } else if (mechspider_m.still > .12f)
            mechspider_m.wish = 0;
    }
    mechspider_m.hold = mechspider_m.wish > 0 && separation(px, mechspider_m.calm) < .16f * PW;
    if (mechspider_m.still > .15f && mechspider_m.wish <= 0)
        mechspider_m.calm = px, mechspider_m.swing = 0;
}

static void mechspider_bake(void) {
    for (int k = 0; k < (int)sizeof mechspider_set - 1; k++) {
        mechspider_ink[k][6] = 0;
        for (int z = 0; z < 6; z++) {
            int sum = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    sum += font[mechspider_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
            mechspider_ink[k][z] = .172f + .828f * sum / (16 * 255.f), mechspider_ink[k][6] += mechspider_ink[k][z] / 6;
        }
    }
    for (int k = 0; k < 12; k++)
        mechspider_even[k] = (int)(strchr(mechspider_set, mechspider_calm[k]) - mechspider_set);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float cut = 0, lum[6], x = (i + .5f) * CW, y = (j + .5f) * CH;
            Point g = mechspider_ground(x, y), g1 = mechspider_ground(x + 1, y), g2 = mechspider_ground(x, y - 1);
            for (int z = 0; z < 6; z++) {
                Point e = mechspider_ground((i + .25f + .5f * (z % 2)) * CW, (j + (z / 2 + .5f) / 3) * CH);
                float row = floorf(e.y / 2.9f + .37f), u = e.x / 4.3f + .5f * ((int)row & 1) + .21f, v = e.y / 2.9f + .37f, a = fabsf(u - floorf(u + .5f)) * 4.3f, b = fabsf(v - floorf(v + .5f)) * 2.9f;
                float s = step3(.055f, .02f, fminf(a, b)), bolt = sq(a - .22f) + sq(b - .22f) < sq(.05f);
                lum[z] = 1 - .62f * s + .55f * bolt, cut += lum[z] / 6;
            }
            float big = fbm(g.x * .34f + 40, g.y * .34f + 40), fine = fbm(g.x * 2.1f + 90, g.y * 2.1f + 60), scratch = noise(g.x * 1.1f + g.y * .5f + 70, g.y * 9 - g.x * 3 + 200);
            field[0][k] = g.x, field[1][k] = g.y, field[3][k] = g1.x - g.x, field[4][k] = g2.y - g.y;
            field[2][k] = (.80f + .42f * (big - .5f) + .30f * (fine - .5f) + .22f * step3(.80f, .95f, scratch)) * cut;
            mechspider_seam[k] = 0;
            float high = 0, low = 9, best = 1e9f;
            for (int z = 0; z < 6; z++)
                high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
            if (high - low > .25f)
                for (int q = 1; q < (int)sizeof mechspider_set - 1; q++) {
                    float a = 0, b = 0, e = 0;
                    if (!strchr("|/\\_-.,:'`", mechspider_set[q]))
                        continue;
                    for (int z = 0; z < 6; z++)
                        a += lum[z] * mechspider_ink[q][z], b += sq(mechspider_ink[q][z]);
                    for (int z = 0; z < 6; z++)
                        e += sq(lum[z] - a / b * mechspider_ink[q][z]);
                    e += 3 * sq(mechspider_ink[q][6] - .24f);
                    if (e < best)
                        best = e, mechspider_seam[k] = q;
                }
        }
}
static float mechspider_mark(float x, float y, Point q, Point f, float reach) {
    float dx = x - q.x, dy = y - q.y, a = dx * f.x + dy * f.y, b = dx * f.y - dy * f.x, r = hypotf(dx, dy), m = 0;
    if (a < 0 && a > -reach)
        m = (expf(-sq(b / .038f)) * 1.25f + expf(-sq(b / .13f)) * .22f) * step3(-reach, -reach + .7f, a);
    m += 1.5f * expf(-sq(r / .085f)) + .30f * expf(-sq(r / .30f));
    m += .95f * expf(-sq((r - .54f) / .026f));
    if (r > .42f && r < .74f)
        m += .9f * expf(-sq(fminf(fabsf(a), fabsf(b)) / .026f));
    return m;
}
static void mechspider(bool first) {
    float dt = lg_clock(first);
    const int wide = GW * 2;
    if (first) {
        mechspider_u = fminf(PH * .1035f, PW * .0582f), mechspider_f = mechspider_u * MECHSPIDER_D;
        mechspider_cam = (V3){0, -MECHSPIDER_D * MECHSPIDER_CT, MECHSPIDER_D * MECHSPIDER_ST};
        mechspider_la = UNIT(CROSS((V3){0, 0, 1}, mechspider_sun)), mechspider_lb = CROSS(mechspider_sun, mechspider_la);
        size_t n = (size_t)GW * GH;
        free(mechspider_s), free(mechspider_sh), free(mechspider_seam);
        mechspider_s = malloc(n * 6 * sizeof *mechspider_s), mechspider_sh = malloc(MECHSPIDER_SN * MECHSPIDER_SN * sizeof(float)), mechspider_seam = malloc(n);
        if (!mechspider_s || !mechspider_sh || !mechspider_seam)
            exit(1);
        mechspider_bake();
        memset(&mechspider_m, 0, sizeof mechspider_m), memset(mechspider_bit, 0, sizeof mechspider_bit), memset(mechspider_puff, 0, sizeof mechspider_puff), memset(mechspider_foot, 0, sizeof mechspider_foot);
        mechspider_box[0] = mechspider_box[1] = 0, mechspider_box[2] = GW - 1, mechspider_box[3] = GH - 1;
        mechspider_m.q = mechspider_ground(mx, my), mechspider_m.jump = -1, mechspider_m.h = .98f, mechspider_m.was = mechspider_m.calm = P(mx, my), mechspider_m.iris = .4f;
        float side = mx > PW * .5f ? 1 : -1;
        mechspider_m.p = P(mechspider_m.q.x - side * MECHSPIDER_R, mechspider_m.q.y + .8f), mechspider_m.a = mechspider_m.aim = atan2f(-.8f, side * MECHSPIDER_R);
        mechspider_plan(), mechspider_m.p = mechspider_m.goal, mechspider_m.a = mechspider_m.aim = mechspider_m.face = atan2f(mechspider_m.q.y - mechspider_m.p.y, mechspider_m.q.x - mechspider_m.p.x);
        for (int k = 0; k < 8; k++)
            mechspider_foot[k] = (mechspider_Foot){.at = mechspider_next(k, 0), .g = 1};
        for (int k = 0; k < 40; k++)
            mechspider_step(.0167f);
    }
    mechspider_steer(dt, first);
    for (float left = dt; left > 1e-5f; left -= .0167f)
        mechspider_step(fminf(left, .0167f));

    for (int j = mechspider_box[1] * 3; j < (mechspider_box[3] + 1) * 3; j++)
        for (int i = mechspider_box[0] * 2; i < (mechspider_box[2] + 1) * 2; i++)
            mechspider_s[j * wide + i].z = 0;
    mechspider_box[0] = GW, mechspider_box[1] = GH, mechspider_box[2] = mechspider_box[3] = -1, mechspider_n = 0;
    for (int k = 0; k < MECHSPIDER_SN * MECHSPIDER_SN; k++)
        mechspider_sh[k] = -9;
    mechspider_axes(), mechspider_turret(), mechspider_body();
    for (int n = 0; n < 8; n++)
        mechspider_leg(n);

    memset(field[5], 0, (size_t)GW * GH * sizeof(float));
    for (int n = 0; n < MECHSPIDER_PUFFS; n++) {
        const mechspider_Bit *b = mechspider_puff + n;
        if (b->age >= b->life)
            continue;
        mechspider_V s = mechspider_see((V3){b->x, b->y, b->z});
        float t = b->age / b->life, r = (.14f + .30f * sqrtf(t)) * mechspider_f * s.z, w = .34f * (1 - t) * sat(t * 8);
        for (int j = MAX(0, (int)((s.y - r) / CH)); j <= MIN(GH - 1, (int)((s.y + r) / CH)); j++)
            for (int i = MAX(0, (int)((s.x - r) / CW)); i <= MIN(GW - 1, (int)((s.x + r) / CW)); i++)
                field[5][j * GW + i] += w * sq(sat(1 - (sq((i + .5f) * CW - s.x) + sq((j + .5f) * CH - s.y) * 1.6f) / sq(r)));
    }

    Point q = mechspider_m.q, aim = P(q.x - mechspider_eye.x, q.y - mechspider_eye.y);
    float far = hypotf(aim.x, aim.y) + 1e-3f, reach = fmaxf(0, far - .55f), true0 = step3(.5f, .06f, fabsf(mechspider_err));
    aim.x /= far, aim.y /= far;
    mechspider_V es = mechspider_see(mechspider_eye), qs = {mx, my, mechspider_see((V3){q.x, q.y, 0}).z, 0, 0}, gs = mechspider_see((V3){q.x - aim.x * reach, q.y - aim.y * reach, 0});
    float shut = .25f + .75f * sat(DOT(mechspider_ray, UNIT(add3(mechspider_cam, mechspider_eye, -1))) * 1.6f + .2f), tri = (gs.x - es.x) * (qs.y - es.y) - (gs.y - es.y) * (qs.x - es.x), sx = qs.x - es.x, sy = qs.y - es.y, sl = 1 / (sx * sx + sy * sy + 1);
    float ca = cosf(mechspider_m.a), sa = sinf(mechspider_m.a), lifted = 1 / (1 + sq(fmaxf(0, mechspider_m.h - 1) * 1.4f));
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, gx0 = field[0][k], gy0 = field[1][k], dx = gx0 - mechspider_m.p.x, dy = gy0 - mechspider_m.p.y, sun = 1, dark = 1, r2 = dx * dx + dy * dy;
            if (r2 < sq(MECHSPIDER_SR)) {
                float a = (dx * mechspider_la.x + dy * mechspider_la.y) / MECHSPIDER_SR * .5f + .5f, b = (dx * mechspider_lb.x + dy * mechspider_lb.y) / MECHSPIDER_SR * .5f + .5f, h = dx * mechspider_sun.x + dy * mechspider_sun.y + .06f, hit = 0;
                for (int z = 0; z < 9; z++) {
                    int e = (int)(a * MECHSPIDER_SN + (z % 3 - 1) * 1.25f), f = (int)(b * MECHSPIDER_SN + (z / 3 - 1) * 1.7f);
                    hit += (unsigned)e < MECHSPIDER_SN && (unsigned)f < MECHSPIDER_SN && mechspider_sh[f * MECHSPIDER_SN + e] > h;
                }
                sun = 1 - hit / 9;
                float bx = ca * dx + sa * dy, by = ca * dy - sa * dx;
                dark -= .62f * lifted * expf(-sq((bx + .7f) / 1.65f) - sq(by / 1.0f));
                for (int n = 0; n < 8; n++) {
                    float w = sq(gx0 - mechspider_foot[n].at.x) + sq(gy0 - mechspider_foot[n].at.y);
                    if (w < .25f)
                        dark *= 1 - .60f * expf(-w / sq(.17f)) / (1 + 40 * sq(mechspider_foot[n].lift));
                }
            }
            float vig = 1 - .62f * sat((sq((x - PW * .46f) / PW) + sq((y - PH * .50f) / PH)) * 2.1f), l = field[2][k] * vig, m = l * dark * (.042f + .118f * sun);
            float R = m * .86f, G = m * 1.02f, B = m * 1.36f;
            float ex = mechspider_eye.x - gx0, ey = mechspider_eye.y - gy0, e2 = ex * ex + ey * ey + sq(mechspider_eye.z), cone = -(ex * aim.x + ey * aim.y) / sqrtf(ex * ex + ey * ey + .05f), spill = step3(.10f, 1, cone) * .30f * (.4f + .6f * sun) / (1 + .42f * e2);
            float p2 = sq(gx0 - q.x) + sq(gy0 - q.y);
            spill += .045f / (1 + 3.2f * p2) * true0;
            R += spill * (.5f + .6f * l), G += spill * .09f, B += spill * .07f;
            float dust = field[5][k];
            R += dust * .50f, G += dust * .52f, B += dust * .58f;
            float s[6][3], lum[6], C[3] = {0}, mean = 0, high = 0, low = 9;
            float side = (gx0 - q.x) * aim.y - (gy0 - q.y) * aim.x, along0 = (gx0 - q.x) * aim.x + (gy0 - q.y) * aim.y;
            float t = sat(((x - es.x) * sx + (y - es.y) * sy) * sl), away = hypotf(x - es.x - sx * t, y - es.y - sy * t) / mechspider_u, air = 0, airz = mixf(es.z, qs.z, t);
            bool fine = p2 < .75f || away < .30f || (fabsf(side) < .34f && along0 < 0 && along0 > -reach), any = i >= mechspider_box[0] && i <= mechspider_box[2] && j >= mechspider_box[1] && j <= mechspider_box[3];
            if (fabsf(tri) > 30) {
                float u = ((x - es.x) * (qs.y - es.y) - (y - es.y) * (qs.x - es.x)) / tri, v = ((gs.x - es.x) * (y - es.y) - (gs.y - es.y) * (x - es.x)) / tri;
                if (u > 0 && v > 0 && u + v < 1)
                    air += .030f * true0 * (1.2f - u - v) * (.6f + .8f * noise(u * 5 + 30, v * 9 + lg_time * .25f));
            }
            float h2 = (sq(x - es.x) + sq(y - es.y)) / sq(mechspider_u), halo = h2 < 3 ? shut * (.26f * expf(-h2 * 9) + .05f * expf(-h2 * 1.6f)) : 0;
            int solid = 0;
            for (int z = 0; (any || fine) && z < 6; z++) {
                const mechspider_S *g = mechspider_s + (j * 3 + z / 2) * wide + i * 2 + z % 2;
                float px = (i + .25f + .5f * (z % 2)) * CW, py = (j + (z / 2 + .5f) / 3) * CH, air1 = air;
                if (away < .30f) {
                    float w = hypotf(px - es.x - sx * t, py - es.y - sy * t) / mechspider_u;
                    air1 += (.42f * expf(-sq(w / .040f)) + .10f * expf(-sq(w / .13f))) * (1 - .65f * t) * true0;
                }
                if (g->z > 0) {
                    mechspider_light(g, px, py, s[z]), solid++;
                    float over = 0;
                    if (i > 0 && i < GW - 1 && j > 0 && j < GH - 1)
                        over = fmaxf(fmaxf(g[-1].z, g[1].z), fmaxf(g[-wide].z, g[wide].z));
                    float cut = over > 0 && 1 / g->z - 1 / over > .16f ? .42f : 1, a = g->z < airz ? air1 : 0;
                    cut *= .38f + 1.22f * fminf(1.05f, s[z][0] * .3f + s[z][1] * .5f + s[z][2] * .2f);
                    for (int c = 0; c < 3; c++)
                        s[z][c] = s[z][c] * cut * 1.42f;
                    s[z][0] += a * .9f + dust * .4f, s[z][1] += a * .10f + dust * .4f, s[z][2] += a * .07f + dust * .45f;
                } else {
                    s[z][0] = R + air1, s[z][1] = G + air1 * .12f, s[z][2] = B + air1 * .09f;
                    if (fine) {
                        float w = mechspider_mark(gx0 + (px - x) * field[3][k], gy0 - (py - y) * field[4][k], q, aim, reach) * true0 * .62f;
                        s[z][0] += w, s[z][1] += w * .13f + .10f * w * w, s[z][2] += w * .10f + .06f * w * w;
                    }
                }
                float bloom = g->z <= 0 ? halo : mechspider_face[g->f].mat == MECHSPIDER_LENS ? 0 : halo * .55f;
                s[z][0] += bloom, s[z][1] += bloom * .10f, s[z][2] += bloom * .07f;
                lum[z] = s[z][0] * .36f + s[z][1] * .50f + s[z][2] * .14f, mean += lum[z] / 6, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
                for (int c = 0; c < 3; c++)
                    C[c] += s[z][c] / 6;
            }
            if (!any && !fine)
                C[0] = R + air + halo, C[1] = G + air * .12f + halo * .1f, C[2] = B + air * .09f + halo * .07f, mean = C[0] * .36f + C[1] * .50f + C[2] * .14f, high = low = mean;
            int pick = 0;
            float gain;
            if (!solid && high - low < .30f * mean) {
                float d = .9f + 22 * mean + 1.5f * (grain[k] - .5f);
                pick = mechspider_seam[k] ? mechspider_seam[k] : mechspider_dusk[MAX(0, MIN(8, (int)d))];
                gain = .62f / mechspider_ink[pick][6];
            } else if (solid == 6 && high - low < .42f * mean) {
                float want = .20f + .46f * sqrtf(mean) + .03f * (grain[k] - .5f), best = 9;
                for (int g = 0; g < 12; g++)
                    if (fabsf(mechspider_ink[mechspider_even[g]][6] - want) < best)
                        best = fabsf(mechspider_ink[mechspider_even[g]][6] - want), pick = mechspider_even[g];
                gain = .62f / mechspider_ink[pick][6];
            } else {
                float want = .22f + .46f * sqrtf(mean) + .03f * (grain[k] - .5f), best = 1e9f, cap = 1.15f * mean / (fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f);
                gain = 1;
                for (int g = 1; g < (int)sizeof mechspider_set - 1; g++) {
                    const float *ink = mechspider_ink[g];
                    float a = 0, b = 0, e = 0;
                    for (int z = 0; z < 6; z++)
                        a += lum[z] * ink[z], b += ink[z] * ink[z];
                    float v = fminf(a / b, cap / .62f);
                    for (int z = 0; z < 6; z++)
                        e += sq(lum[z] - v * ink[z]);
                    e = e / (6 * mean * mean + 1e-4f) + (solid ? .8f : .15f) * sq(ink[6] - want);
                    if (e < best)
                        best = e, pick = g, gain = v;
                }
                gain *= .62f / (mean + 1e-4f);
            }
            R = C[0] * gain, G = C[1] * gain, B = C[2] * gain;
            tone(&R, &G, &B);
            cell(i, j, mechspider_set[pick], R, G, B);
        }
    mechspider_V shine = mechspider_see(add3(mechspider_glass, UNIT(add3(UNIT(add3(mechspider_cam, mechspider_glass, -1)), (V3){-.44f, .10f, .34f}, 1)), .365f));
    int gi = (int)floorf(shine.x / CW), gj = (int)floorf(shine.y / CH);
    if (gi > 0 && gj > 0 && gi < GW - 1 && gj < GH - 1) {
        const mechspider_S *g = mechspider_s + (gj * 3 + 1) * wide + gi * 2;
        if (g->z > 0 && mechspider_face[g->f].mat == MECHSPIDER_LENS)
            cell(gi, gj, '*', 1, .86f, .82f);
    }
    for (int n = 0; n < MECHSPIDER_BITS; n++) {
        const mechspider_Bit *b = mechspider_bit + n;
        if (b->age >= b->life)
            continue;
        mechspider_V s = mechspider_see((V3){b->x, b->y, b->z});
        int i = (int)floorf(s.x / CW), j = (int)floorf(s.y / CH);
        float t = 1 - b->age / b->life;
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH && mechspider_s[(j * 3 + 1) * wide + i * 2].z < s.z)
            cell(i, j, t > .45f ? '*' : '+', .25f + .85f * t, .10f + .75f * t * t, .05f + .45f * t * t);
    }
    for (int n = 0; n < 14; n++) {
        float t = rand1(n * 7 + 5) + lg_time * (.012f + .02f * rand1(n + 40)), u = rand1(n * 3 + 9), a = .5f + .5f * sinf(lg_time * (.5f + rand1(n + 80)) + n * 2.1f);
        t -= floorf(t);
        V3 p = {mixf(mechspider_eye.x, q.x, .12f + .86f * t), mixf(mechspider_eye.y, q.y, .12f + .86f * t), mechspider_eye.z * (.88f - .86f * t) * u + .02f};
        mechspider_V s = mechspider_see(p);
        int i = (int)floorf(s.x / CW), j = (int)floorf(s.y / CH);
        a *= true0 * sat(t * 6) * sat((1 - t) * 8);
        if (a > .25f && (unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH && mechspider_s[(j * 3 + 1) * wide + i * 2].z < s.z)
            cell(i, j, a > .7f ? '*' : '.', .55f + .45f * a, .16f + .16f * a, .12f + .12f * a);
    }
}
#undef MECHSPIDER_CT
#undef MECHSPIDER_ST
#undef MECHSPIDER_D
#undef MECHSPIDER_SN
#undef MECHSPIDER_SR
#undef MECHSPIDER_R
#undef MECHSPIDER_L1
#undef MECHSPIDER_L2
#undef MECHSPIDER_FACES
#undef MECHSPIDER_BITS
#undef MECHSPIDER_PUFFS
#undef DOT
#undef UNIT
#undef CROSS
#undef LOFT
