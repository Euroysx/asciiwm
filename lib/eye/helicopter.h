#define helicopter_SIDES 14
#define helicopter_MAX 7000
#define helicopter_CAM 25.f
#define helicopter_DIP .30f
#define helicopter_BLADE 6.35f
#define helicopter_REACH 10.3f
#define helicopter_DEEP 7.2f
#define helicopter_SW 224
#define helicopter_SH 176
#define helicopter_TEX 9.f
#define U helicopter_u
#define S helicopter_s
#define DOT helicopter_dot
#define UNIT helicopter_unit
#define CROSS helicopter_cross
#define SUM helicopter_sum
#define V(a, b, c) ((V3){a, b, c})
enum { HELICOPTER_HULL, HELICOPTER_GLASS, HELICOPTER_FRAME, HELICOPTER_BLACK, HELICOPTER_STEEL, HELICOPTER_ROUND, HELICOPTER_SEEKER, HELICOPTER_POD, HELICOPTER_LENS, HELICOPTER_LAMP, HELICOPTER_HOT, HELICOPTER_TYRE };
typedef struct {
    V3 p[3], n[3];
    int mat, part;
} helicopter_T;
typedef struct {
    float z, u, v;
    int id;
} helicopter_G;
typedef struct {
    V3 o, f, r, u;
} helicopter_F;
typedef struct {
    float x, y, v, l;
} helicopter_R;
static helicopter_T helicopter_t[helicopter_MAX];
static int helicopter_n, helicopter_mat, helicopter_part, helicopter_box[4], helicopter_ss, helicopter_sx, helicopter_sy;
static helicopter_G *helicopter_g;
static helicopter_F helicopter_f[4];
static helicopter_R helicopter_rain[900];
static float helicopter_u, helicopter_dust[128][128], helicopter_shade[helicopter_SH][helicopter_SW];
static const V3 helicopter_moon = {-.386f, .888f, .250f};
static V3 helicopter_mx, helicopter_my;
static struct {
    float x, y, vx, vy, ax, ay, yaw, yv, pit, pv, rol, rv, act, wish, hx, hy, spin, time, turn, err, far, dx;
    int side;
} helicopter_s;
static struct {
    float x, y, z, tz, dx, dy, len, r0, r1, face;
    V3 way;
} helicopter_l;
static const char helicopter_set[] = " .:-=+x*o$#%&8@'`,;\"~^_/\\|";
static const char helicopter_skin[] = ".:;=+*o%$#&8@@", helicopter_dim[] = " .`,.:';,:~+;=", helicopter_glow[] = " .,:;~=+*o%#$&8@@", helicopter_veil[] = " .,-~-=~=+=*";
static float helicopter_ink[128][7];

static float helicopter_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 helicopter_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 helicopter_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(helicopter_dot(a, a) + 1e-12f)); }
static V3 helicopter_sum(V3 a, float x, V3 b, float y, V3 c, float z) { return add3(add3(add3((V3){0}, a, x), b, y), c, z); }
static float helicopter_clamp(float x, float a, float b) { return fminf(b, fmaxf(a, x)); }
static float helicopter_to(float dt, float rate) { return 1 - expf(-dt * rate); }

static void helicopter_tri(V3 a, V3 b, V3 c, V3 na, V3 nb, V3 nc, V3 out) {
    V3 n = CROSS(add3(b, a, -1), add3(c, a, -1));
    if (helicopter_n >= helicopter_MAX || DOT(n, n) < 1e-10f)
        return;
    helicopter_T *t = helicopter_t + helicopter_n++;
    *t = DOT(n, out) > 0 ? (helicopter_T){{a, b, c}, {na, nb, nc}, helicopter_mat, helicopter_part} : (helicopter_T){{a, c, b}, {na, nc, nb}, helicopter_mat, helicopter_part};
}
static void helicopter_face(V3 a, V3 b, V3 c, V3 d, V3 in) {
    V3 n = UNIT(CROSS(add3(c, a, -1), add3(d, b, -1))), m = add3(SUM(a, .25f, b, .25f, c, .25f), d, .25f);
    if (DOT(n, add3(m, in, -1)) < 0)
        n = add3((V3){0}, n, -1);
    helicopter_tri(a, b, c, n, n, n, n), helicopter_tri(a, c, d, n, n, n, n);
}
static void helicopter_hex(const V3 *c) {
    V3 m = {0};
    for (int k = 0; k < 8; k++)
        m = add3(m, c[k], .125f);
    for (int k = 0; k < 4; k++)
        helicopter_face(c[k], c[(k + 1) & 3], c[4 + ((k + 1) & 3)], c[4 + k], m);
    helicopter_face(c[0], c[1], c[2], c[3], m), helicopter_face(c[4], c[5], c[6], c[7], m);
}
static void helicopter_brick(float x0, float x1, float y0, float y1, float z0, float z1) {
    helicopter_hex((V3[]){{x0, y0, z0}, {x1, y0, z0}, {x1, y1, z0}, {x0, y1, z0}, {x0, y0, z1}, {x1, y0, z1}, {x1, y1, z1}, {x0, y1, z1}});
}
static void helicopter_bar(V3 a, V3 b, float w) {
    V3 d = UNIT(add3(b, a, -1)), s = UNIT(CROSS(d, fabsf(d.y) > .8f ? V(0, 0, 1) : V(0, 1, 0))), t = CROSS(s, d), c[8];
    for (int k = 0; k < 8; k++)
        c[k] = SUM(k < 4 ? a : b, 1, s, ((k & 3) == 1 || (k & 3) == 2 ? w : -w), t, ((k & 3) > 1 ? w : -w));
    helicopter_hex(c);
}
static void helicopter_loft(const float (*s)[11], int n, float y0, float side) {
    V3 p[2][10], mid[2] = {0};
    for (int i = 0; i < n; i++) {
        mid[1] = (V3){0};
        for (int k = 0; k < 10; k++) {
            int e = k < 5 ? k : 9 - k;
            p[1][k] = V(s[i][0], y0 + side * (k < 5 ? 1 : -1) * s[i][1 + 2 * e], s[i][2 + 2 * e]), mid[1] = add3(mid[1], p[1][k], .1f);
        }
        for (int k = 0; i && k < 10; k++)
            helicopter_face(p[0][k], p[0][(k + 1) % 10], p[1][(k + 1) % 10], p[1][k], SUM(mid[0], .5f, mid[1], .5f, V(0, 0, 0), 0));
        for (int k = 0; (!i || i == n - 1) && k < 4; k++)
            helicopter_face(p[1][k], p[1][k + 1], p[1][8 - k], p[1][9 - k], add3(mid[1], V(i ? 1 : -1, 0, 0), s[0][0] > s[n - 1][0] ? 1 : -1));
        memcpy(p[0], p[1], sizeof p[0]), mid[0] = mid[1];
    }
}
static void helicopter_tube(V3 a, V3 b, float r0, float r1, int cap0, int cap1) {
    V3 d = add3(b, a, -1), x = UNIT(d), s = UNIT(CROSS(x, fabsf(x.z) > .8f ? V(0, 1, 0) : V(0, 0, 1))), t = CROSS(s, x), no = add3((V3){0}, x, -1);
    float slope = (r0 - r1) / sqrtf(DOT(d, d) + 1e-9f);
    int mat = helicopter_mat;
    for (int k = 0; k < helicopter_SIDES; k++) {
        float w0 = k * tau / helicopter_SIDES, w1 = (k + 1) * tau / helicopter_SIDES;
        V3 m0 = SUM(s, cosf(w0), t, sinf(w0), x, 0), m1 = SUM(s, cosf(w1), t, sinf(w1), x, 0), n0 = UNIT(add3(m0, x, slope)), n1 = UNIT(add3(m1, x, slope));
        V3 a0 = add3(a, m0, r0), a1 = add3(a, m1, r0), b0 = add3(b, m0, r1), b1 = add3(b, m1, r1);
        helicopter_mat = mat;
        helicopter_tri(a0, a1, b1, n0, n1, n1, m0), helicopter_tri(a0, b1, b0, n0, n1, n0, m0);
        if (cap0 >= 0)
            helicopter_mat = cap0, helicopter_tri(a, a0, a1, no, no, no, no);
        if (cap1 >= 0)
            helicopter_mat = cap1, helicopter_tri(b, b0, b1, x, x, x, x);
    }
    helicopter_mat = mat;
}
#define TUBE helicopter_tube
#define MAT(x) helicopter_mat = HELICOPTER_##x
static void helicopter_build(void) {
    static const float hull[][11] = {
        {4.72f, .22f, -.62f, .34f, -.48f, .37f, -.22f, .32f, .00f, .20f, .10f}, {4.15f, .36f, -.90f, .56f, -.68f, .62f, -.25f, .57f, .10f, .42f, .24f},
        {3.20f, .46f, -1.04f, .70f, -.80f, .77f, -.20f, .72f, .24f, .60f, .44f},  {1.50f, .50f, -1.08f, .74f, -.84f, .83f, -.20f, .80f, .34f, .68f, .62f},
        {.40f, .52f, -1.08f, .76f, -.84f, .86f, -.20f, .84f, .38f, .70f, .72f},   {-1.2f, .50f, -1.02f, .74f, -.80f, .84f, -.18f, .82f, .40f, .68f, .78f},
        {-2.7f, .38f, -.80f, .56f, -.60f, .64f, -.08f, .60f, .40f, .42f, .70f},   {-4.0f, .27f, -.54f, .42f, -.38f, .47f, .02f, .42f, .38f, .27f, .58f},
        {-8.1f, .15f, -.14f, .23f, -.04f, .26f, .18f, .23f, .38f, .14f, .48f},    {-9.05f, .08f, .00f, .13f, .08f, .15f, .20f, .12f, .32f, .08f, .40f}};
    static const float dome[][11] = {
        {.95f, .30f, .40f, .55f, .55f, .60f, .95f, .55f, 1.45f, .42f, 1.70f},      {.35f, .30f, .40f, .60f, .55f, .66f, 1.0f, .58f, 1.55f, .40f, 1.86f},
        {-.75f, .30f, .40f, .60f, .55f, .66f, 1.0f, .56f, 1.55f, .38f, 1.88f},     {-1.9f, .30f, .40f, .50f, .50f, .52f, .85f, .42f, 1.24f, .26f, 1.46f},
        {-3.4f, .20f, .40f, .30f, .45f, .30f, .55f, .24f, .66f, .14f, .74f}};
    static const float pane[5][5] = {{4.12f, .44f, .22f, .38f, .30f}, {3.42f, .62f, .42f, .42f, 1.06f}, {2.62f, .69f, .50f, .46f, 1.16f}, {2.10f, .73f, .56f, .47f, 1.72f}, {.95f, .76f, .64f, .48f, 1.80f}};
    static const float cheek[][11] = {
        {4.05f, .10f, -.78f, .16f, -.72f, .18f, -.60f, .16f, -.44f, .10f, -.36f}, {3.55f, .22f, -.92f, .30f, -.84f, .32f, -.60f, .30f, -.34f, .20f, -.24f},
        {1.05f, .22f, -.94f, .32f, -.86f, .34f, -.60f, .32f, -.32f, .20f, -.20f},  {.55f, .10f, -.84f, .16f, -.76f, .18f, -.60f, .16f, -.44f, .08f, -.36f}};
    helicopter_n = helicopter_part = 0;
    MAT(HULL);
    helicopter_loft(hull, 10, 0, 1), helicopter_loft(dome, 5, 0, 1);
    for (int s = -1; s <= 1; s += 2) {
        MAT(HULL);
        helicopter_loft(cheek, 4, s * .80f, s);
        MAT(GLASS);
        for (int k = 0; k < 4; k++) {
            const float *a = pane[k], *b = pane[k + 1];
            V3 a0 = V(a[0], s * a[1], a[2]), a1 = V(a[0], s * a[3], a[4]), b0 = V(b[0], s * b[1], b[2]), b1 = V(b[0], s * b[3], b[4]), in = V((a[0] + b[0]) * .5f, 0, .3f);
            MAT(GLASS), helicopter_face(a0, b0, b1, a1, in);
            if (s > 0)
                helicopter_mat = k == 0 || k == 2 ? HELICOPTER_GLASS : HELICOPTER_HULL, helicopter_face(a1, b1, V(b[0], -b[3], b[4]), V(a[0], -a[3], a[4]), in);
            MAT(FRAME);
            helicopter_bar(a0, b0, .070f), helicopter_bar(a1, b1, .065f), helicopter_bar(b0, b1, k == 1 || k == 3 ? .080f : .062f);
            if (s > 0 && k < 3)
                helicopter_bar(b1, V(b[0], -b[3], b[4]), .065f);
        }
        MAT(HULL);
        TUBE(V(.55f, s * 1.16f, 1.02f), V(1.02f, s * 1.16f, 1.02f), .50f, .42f, -1, HELICOPTER_BLACK);
        TUBE(V(-.75f, s * 1.16f, 1.02f), V(.55f, s * 1.16f, 1.02f), .50f, .50f, -1, -1);
        TUBE(V(-1.55f, s * 1.16f, 1.00f), V(-.75f, s * 1.16f, 1.02f), .40f, .50f, -1, -1);
        helicopter_brick(-1.2f, .5f, s * .45f, s * 1.1f, .72f, 1.30f);
        MAT(STEEL), TUBE(V(.92f, s * 1.16f, 1.02f), V(1.22f, s * 1.16f, 1.02f), .24f, .05f, -1, -1);
        MAT(HULL), helicopter_hex((V3[]){{-1.35f, s * .80f, .62f}, {-1.35f, s * 1.52f, .66f}, {-1.35f, s * 1.52f, 1.34f}, {-1.35f, s * .80f, 1.40f}, {-2.35f, s * .92f, .70f}, {-2.35f, s * 1.66f, .74f}, {-2.35f, s * 1.66f, 1.20f}, {-2.35f, s * .92f, 1.24f}});
        MAT(HOT), helicopter_brick(-2.40f, -2.34f, s * 1.00f, s * 1.58f, .80f, 1.14f);
        MAT(HULL), helicopter_hex((V3[]){{.42f, s * .7f, -.12f}, {-1.15f, s * .7f, -.12f}, {-.95f, s * 2.72f, -.10f}, {.10f, s * 2.72f, -.10f}, {.30f, s * .7f, .12f}, {-1.05f, s * .7f, .10f}, {-.88f, s * 2.72f, .04f}, {.02f, s * 2.72f, .04f}});
        helicopter_brick(-.72f, .02f, s * 1.62f, s * 1.76f, -.42f, -.08f), helicopter_brick(-.72f, .02f, s * 2.42f, s * 2.56f, -.42f, -.08f);
        MAT(STEEL), helicopter_brick(-.90f, .35f, s * 1.62f, s * 1.76f, -1.02f, -.36f);
        for (int k = 0; k < 4; k++) {
            float y = s * (1.69f + (k & 1 ? .20f : -.20f)), z = k & 2 ? -.98f : -.58f;
            MAT(ROUND), TUBE(V(-1.05f, y, z), V(.58f, y, z), .125f, .125f, HELICOPTER_BLACK, -1);
            MAT(SEEKER), TUBE(V(.58f, y, z), V(.80f, y, z), .125f, .05f, -1, HELICOPTER_SEEKER);
        }
        MAT(HULL), TUBE(V(-1.15f, s * 2.49f, -.70f), V(.72f, s * 2.49f, -.70f), .29f, .29f, HELICOPTER_BLACK, HELICOPTER_POD);
        MAT(STEEL);
        TUBE(V(2.05f, s * .80f, -.70f), V(1.55f, s * 1.18f, -1.62f), .10f, .08f, -1, -1);
        TUBE(V(1.10f, s * .75f, -.95f), V(1.55f, s * 1.16f, -1.60f), .06f, .06f, -1, -1);
        MAT(TYRE), TUBE(V(1.55f, s * 1.10f, -1.66f), V(1.55f, s * 1.42f, -1.66f), .42f, .42f, HELICOPTER_TYRE, HELICOPTER_TYRE);
        MAT(HULL), helicopter_hex((V3[]){{-8.35f, s * .1f, .06f}, {-9.20f, s * .1f, .06f}, {-9.30f, s * 1.72f, .06f}, {-8.70f, s * 1.72f, .06f}, {-8.35f, s * .1f, .18f}, {-9.20f, s * .1f, .14f}, {-9.30f, s * 1.72f, .12f}, {-8.70f, s * 1.72f, .14f}});
    }
    helicopter_hex((V3[]){{-7.35f, -.10f, .40f}, {-9.05f, -.05f, .30f}, {-9.05f, .05f, .30f}, {-7.35f, .10f, .40f}, {-8.75f, -.07f, 2.62f}, {-9.75f, -.03f, 2.62f}, {-9.75f, .03f, 2.62f}, {-8.75f, .07f, 2.62f}});
    helicopter_hex((V3[]){{-8.60f, -.08f, 1.70f}, {-9.35f, -.08f, 1.70f}, {-9.35f, .10f, 1.70f}, {-8.60f, .10f, 1.70f}, {-8.72f, -.08f, 2.12f}, {-9.45f, -.08f, 2.12f}, {-9.45f, .10f, 2.12f}, {-8.72f, .10f, 2.12f}});
    MAT(STEEL);
    TUBE(V(-9.02f, 0, 1.92f), V(-9.02f, -.42f, 1.92f), .13f, .10f, -1, HELICOPTER_STEEL);
    TUBE(V(-8.15f, 0, -.05f), V(-8.70f, 0, -1.12f), .07f, .06f, -1, -1);
    TUBE(V(0, 0, 1.75f), V(0, 0, 2.58f), .24f, .16f, -1, -1), TUBE(V(0, 0, 2.42f), V(0, 0, 2.66f), .42f, .34f, HELICOPTER_STEEL, HELICOPTER_STEEL);
    MAT(TYRE), TUBE(V(-8.72f, -.09f, -1.18f), V(-8.72f, .09f, -1.18f), .25f, .25f, HELICOPTER_TYRE, HELICOPTER_TYRE);
    MAT(HULL), helicopter_hex((V3[]){{-1.9f, -.03f, 1.40f}, {-2.3f, -.03f, 1.25f}, {-2.3f, .03f, 1.25f}, {-1.9f, .03f, 1.40f}, {-2.15f, -.02f, 1.95f}, {-2.4f, -.02f, 1.95f}, {-2.4f, .02f, 1.95f}, {-2.15f, .02f, 1.95f}});
    MAT(HULL), TUBE(V(4.62f, 0, .02f), V(4.86f, 0, .30f), .20f, .17f, -1, -1);
    helicopter_part = 1;
    MAT(STEEL), helicopter_brick(-.34f, .22f, -.44f, -.06f, -.34f, .32f), helicopter_brick(-.34f, .22f, .06f, .44f, -.34f, .32f), helicopter_brick(-.36f, .10f, -.10f, .10f, -.22f, .22f);
    MAT(LENS), helicopter_brick(.22f, .25f, -.38f, -.12f, -.24f, .22f), helicopter_brick(.22f, .25f, .12f, .38f, -.24f, .22f);
    MAT(STEEL), helicopter_brick(-.20f, .10f, -.17f, .17f, .44f, .72f);
    MAT(LENS), helicopter_brick(.10f, .13f, -.12f, .12f, .49f, .67f);
    helicopter_part = 2;
    MAT(STEEL), TUBE(V(-.30f, 0, 0), V(.10f, 0, 0), .17f, .30f, HELICOPTER_STEEL, -1), TUBE(V(.10f, 0, 0), V(.30f, 0, 0), .30f, .32f, -1, HELICOPTER_LAMP);
    helicopter_part = 3;
    MAT(STEEL), helicopter_brick(-.45f, .30f, -.17f, .17f, -.16f, .18f), TUBE(V(.25f, 0, 0), V(1.0f, 0, 0), .070f, .060f, -1, HELICOPTER_BLACK), TUBE(V(.86f, 0, 0), V(1.14f, 0, 0), .090f, .090f, HELICOPTER_BLACK, HELICOPTER_BLACK);
    helicopter_part = 0;
    MAT(HULL), TUBE(V(3.62f, 0, -.95f), V(3.62f, 0, -1.24f), .22f, .15f, -1, -1), TUBE(V(2.05f, 0, -1.0f), V(2.05f, 0, -1.24f), .28f, .22f, -1, -1);
}

static void helicopter_raster(const float *a, const float *b, const float *c, int id) {
    const float kx = helicopter_sx / (float)CW, ky = helicopter_sy / (float)CH;
    float ax = a[0] * kx, ay = a[1] * ky, bx = b[0] * kx - ax, by = b[1] * ky - ay, cx = c[0] * kx - ax, cy = c[1] * ky - ay, area = bx * cy - by * cx;
    if (!(area > 1e-3f))
        return;
    int w = GW * helicopter_sx, h = GH * helicopter_sy;
    float in = 1 / area, low = fminf(0, fminf(by, cy)) + ay - .5f, high = fmaxf(0, fmaxf(by, cy)) + ay - .5f;
    if (high < 0 || low > h || ax + fmaxf(0, fmaxf(bx, cx)) < 0 || ax + fminf(0, fminf(bx, cx)) > w)
        return;
    int y0 = MAX(0, (int)ceilf(low)), y1 = MIN(h - 1, (int)floorf(high));
    float dv = cy * in, dq = -by * in, du = -dv - dq;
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
        helicopter_box[0] = MIN(helicopter_box[0], i0 / helicopter_sx), helicopter_box[1] = MIN(helicopter_box[1], y / helicopter_sy), helicopter_box[2] = MAX(helicopter_box[2], i1 / helicopter_sx), helicopter_box[3] = MAX(helicopter_box[3], y / helicopter_sy);
        helicopter_G *g = helicopter_g + (size_t)y * w + i0;
        for (int x = i0; x <= i1; x++, g++) {
            float v = v0 + dv * x, q = q0 + dq * x, z = a[2] + v * (b[2] - a[2]) + q * (c[2] - a[2]);
            if (g->z < z)
                *g = (helicopter_G){z, v, q, id};
        }
    }
}
static V3 helicopter_at(int part, V3 p) {
    const helicopter_F *f = helicopter_f + part;
    return add3(SUM(f->f, p.x, f->r, p.y, f->u, p.z), f->o, 1);
}
static void helicopter_pin(V3 p, float *o) {
    float k = U / fmaxf(.2f, 1 - p.z / helicopter_CAM);
    o[0] = S.x + p.x * k, o[1] = S.y - p.y * k, o[2] = p.z;
}
static V3 helicopter_tilt(V3 p) {
    const float c = cosf(helicopter_DIP), s = sinf(helicopter_DIP);
    return (V3){p.x, p.y * c - p.z * s, p.y * s + p.z * c};
}
static void helicopter_pose(void) {
    float cy = cosf(S.yaw + S.turn), sy = sinf(S.yaw + S.turn), cp = cosf(S.pit), sp = sinf(S.pit), cr = cosf(S.rol), sr = sinf(S.rol);
    V3 f0 = {cy, 0, sy}, r0 = {-sy, 0, cy}, up = {0, 1, 0}, f = SUM(f0, cp, up, sp, up, 0), u0 = SUM(up, cp, f0, -sp, up, 0);
    helicopter_F *b = helicopter_f;
    b->o = (V3){0}, b->f = helicopter_tilt(f), b->r = helicopter_tilt(SUM(r0, cr, u0, -sr, up, 0)), b->u = helicopter_tilt(SUM(u0, cr, r0, sr, up, 0));
    static const V3 seat[4] = {{0}, {4.98f, 0, -.24f}, {3.62f, 0, -1.40f}, {2.05f, 0, -1.34f}};
    float z = helicopter_DEEP * .8f, k = (1 - z / helicopter_CAM) / U;
    V3 aim = {(mx - S.x) * k, (S.y - my) * k, z};
    for (int n = 1; n < 4; n++) {
        helicopter_F *q = b + n;
        q->o = helicopter_at(0, seat[n]);
        q->f = UNIT(add3(aim, q->o, -1));
        if (n != 2)
            q->f = UNIT(add3(q->f, b->f, (n == 3 ? .5f : 0) + 1.6f * sat(.1f - DOT(q->f, b->f))));
        q->r = UNIT(CROSS(q->f, b->u)), q->u = CROSS(q->r, q->f);
    }
    float o[3];
    V3 lens = helicopter_at(2, V(.32f, 0, 0));
    helicopter_pin(lens, o);
    helicopter_l.x = o[0], helicopter_l.y = o[1], helicopter_l.z = o[2], helicopter_l.tz = z, helicopter_l.way = b[2].f, helicopter_l.face = b[2].f.z;
    float dx = mx - o[0], dy = my - o[1], l = hypotf(dx, dy) + 1e-3f;
    helicopter_l.dx = dx / l, helicopter_l.dy = dy / l, helicopter_l.len = l, helicopter_l.r0 = .27f * U / (1 - o[2] / helicopter_CAM), helicopter_l.r1 = 1.66f * U;
}
static void helicopter_cast(const V3 *p) {
    float x[3], y[3], z[3];
    for (int k = 0; k < 3; k++)
        x[k] = DOT(p[k], helicopter_mx) * helicopter_TEX + helicopter_SW * .5f, y[k] = DOT(p[k], helicopter_my) * helicopter_TEX + helicopter_SH * .5f, z[k] = DOT(p[k], helicopter_moon);
    float bx = x[1] - x[0], by = y[1] - y[0], cx = x[2] - x[0], cy = y[2] - y[0], area = bx * cy - by * cx;
    if (fabsf(area) < 1e-4f)
        return;
    int i0 = MAX(0, (int)floorf(fminf(x[0], fminf(x[1], x[2])))), i1 = MIN(helicopter_SW - 1, (int)fmaxf(x[0], fmaxf(x[1], x[2])));
    int j0 = MAX(0, (int)floorf(fminf(y[0], fminf(y[1], y[2])))), j1 = MIN(helicopter_SH - 1, (int)fmaxf(y[0], fmaxf(y[1], y[2])));
    float in = 1 / area;
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float a = i + .5f - x[0], b = j + .5f - y[0], v = (a * cy - b * cx) * in, q = (bx * b - by * a) * in;
            if (v < -.01f || q < -.01f || v + q > 1.01f)
                continue;
            float d = z[0] + v * (z[1] - z[0]) + q * (z[2] - z[0]);
            helicopter_shade[j][i] = fmaxf(helicopter_shade[j][i], d);
        }
}
static float helicopter_sun(V3 p) {
    float x = DOT(p, helicopter_mx) * helicopter_TEX + helicopter_SW * .5f - .5f, y = DOT(p, helicopter_my) * helicopter_TEX + helicopter_SH * .5f - .5f, z = DOT(p, helicopter_moon) + .16f;
    int i = (int)floorf(x), j = (int)floorf(y);
    if (i < 0 || j < 0 || i >= helicopter_SW - 1 || j >= helicopter_SH - 1)
        return 1;
    float u = x - i, v = y - j;
    const float *a = helicopter_shade[j] + i, *b = helicopter_shade[j + 1] + i;
    return ((a[0] < z) * (1 - u) + (a[1] < z) * u) * (1 - v) + ((b[0] < z) * (1 - u) + (b[1] < z) * u) * v;
}
static void helicopter_draw(void) {
    for (int j = 0; j < helicopter_SH; j++)
        for (int i = 0; i < helicopter_SW; i++)
            helicopter_shade[j][i] = -1e9f;
    helicopter_mx = UNIT(CROSS(V(0, 1, 0), helicopter_moon)), helicopter_my = CROSS(helicopter_moon, helicopter_mx);
    for (int n = 0; n < helicopter_n; n++) {
        const helicopter_T *t = helicopter_t + n;
        float o[3][3];
        V3 p[3];
        for (int k = 0; k < 3; k++)
            p[k] = helicopter_at(t->part, t->p[k]), helicopter_pin(p[k], o[k]);
        if (t->mat != HELICOPTER_LAMP)
            helicopter_cast(p);
        helicopter_raster(o[0], o[1], o[2], n);
    }
}

static float helicopter_fog(float x, float y) {
    float fx = floorf(x), fy = floorf(y), u = x - fx, v = y - fy;
    int i = (int)fx & 127, j = (int)fy & 127, a = (i + 1) & 127, b = (j + 1) & 127;
    return (helicopter_dust[j][i] * (1 - u) + helicopter_dust[j][a] * u) * (1 - v) + (helicopter_dust[b][i] * (1 - u) + helicopter_dust[b][a] * u) * v;
}
static float helicopter_beam(float x, float y, float *pool, float *deep) {
    const typeof(helicopter_l) *l = &helicopter_l;
    float dx = x - l->x, dy = y - l->y, s = dx * l->dx + dy * l->dy, w = fabsf(dx * l->dy - dy * l->dx), t = s / l->len, flat = .98f * l->r1;
    float e2 = sq((s - l->len) / flat) + sq(w / l->r1);
    *pool = e2 < 16 ? .84f * expf(-e2 * 2.2f) + .06f * step3(1.3f, .7f, e2) + .16f * expf(-sqrtf(e2) * 1.35f) * step3(16, 5, e2) : 0;
    *deep = mixf(l->z, l->tz, sat(t));
    if (s < -.2f * l->r0 || s > l->len + flat)
        return 0;
    float r = mixf(l->r0, l->r1, sat(t)), q = w / r;
    if (q > 1.35f)
        return 0;
    float end = l->len + flat * sqrtf(fmaxf(0, 1 - q * q)), cut = step3(end, end - flat * 1.1f, s), body = .62f * step3(1.3f, .55f, q) + .38f * expf(-q * q * 5);
    return body * cut * step3(-.2f * l->r0, .3f * l->r0, s) * (.55f * l->r0 / r + 1.45f * sq(l->r0 / r) + .17f);
}

static void helicopter_light(const helicopter_G *g, float px, float py, float *o) {
    static const V3 back = {.62f, .55f, -.56f}, soft = {.680f, .220f, .699f};
    const helicopter_T *t = helicopter_t + g->id;
    const helicopter_F *f = helicopter_f + t->part;
    float v = g->u, q = g->v, u = 1 - v - q, a = (px - S.x) / U, b = (S.y - py) / U, k = 1 - g->z / helicopter_CAM;
    V3 m = SUM(t->p[0], u, t->p[1], v, t->p[2], q), l = SUM(t->n[0], u, t->n[1], v, t->n[2], q), p = {a * k, b * k, g->z};
    V3 n = SUM(f->f, l.x, f->r, l.y, f->u, l.z), eye = UNIT(V(-p.x, -p.y, helicopter_CAM - p.z));
    float base[3] = {.176f, .186f, .096f}, gloss = .72f, glow[3] = {0}, dull = 1;
    int mat = t->mat;
    if (mat == HELICOPTER_HULL) {
        float side = fabsf(l.y), w = side > .55f ? m.z : m.y, dark = 0, tint = 0;
        n = UNIT(add3(add3(n, f->f, .05f * sinf(m.x * 2.7f + w * 2)), f->u, .06f * sinf(w * 4.1f + m.x * .8f)));
        if (t->part == 0) {
            static const float seam[] = {3.55f, 2.35f, 1.15f, -.05f, -1.25f, -2.75f, -4.05f, -5.40f, -6.75f, -8.0f};
            int c = 0;
            for (int z = 0; z < 10; z++)
                dark = fmaxf(dark, 1.25f - fabsf(m.x - seam[z]) / .060f), c += m.x < seam[z];
            float h = m.x > -2.75f ? -.18f : .19f;
            if (side > .55f)
                dark = fmaxf(dark, 1 - fabsf(m.z - h) / .045f), c += m.z > h ? 20 : 0;
            tint = rand1(c * 7 + 91) - .5f;
            if (side > .55f && fabsf(m.y) < .75f && m.z > 1.02f && m.z < 1.5f && m.x < -.85f && m.x > -1.75f)
                dark = fmaxf(dark, step3(.35f, .75f, sinf(m.x * 21)));
            if (m.x < -2.4f && m.x > -5.6f && m.z > .3f)
                tint -= .55f * step3(-5.6f, -2.4f, m.x);
            if (m.x < -7.0f && m.x > -7.35f && m.z < .6f)
                base[0] = .46f, base[1] = .40f, base[2] = .16f;
        }
        tint += .5f * (helicopter_fog(m.x * 5 + 40, w * 7 + 60) - .5f);
        dull = (1 + .30f * tint) * (1 - .62f * sat(dark));
    } else if (mat == HELICOPTER_GLASS) {
        base[0] = .006f, base[1] = .010f, base[2] = .016f, gloss = .50f;
        V3 e = {DOT(eye, f->f), DOT(eye, f->r), DOT(eye, f->u)};
        float d = fabsf(e.y) > .12f ? m.y / e.y : 3, hx = m.x - e.x * d, hz = m.z - e.z * d, h0 = hypotf(hx - 2.92f, (hz - .66f) * .9f), h1 = hypotf(hx - 1.48f, (hz - 1.22f) * .9f), h = fminf(h0, h1);
        float low = m.x > 2.36f ? step3(1.0f, .42f, m.z) : step3(1.6f, .8f, m.z), head = step3(.27f, .20f, h);
        glow[0] = .030f * low + .13f * head, glow[1] = .110f * low + .15f * head, glow[2] = .090f * low + .10f * head;
        float streak = m.x * 1.15f - m.z * .75f + 1.5f * S.yaw;
        streak -= floorf(streak), streak = step3(.0f, .10f, streak) * step3(.42f, .30f, streak);
        glow[0] += .07f * streak, glow[1] += .11f * streak, glow[2] += .15f * streak;
    } else if (mat == HELICOPTER_FRAME)
        base[0] = .36f, base[1] = .37f, base[2] = .25f, gloss = 1.1f;
    else if (mat == HELICOPTER_BLACK)
        base[0] = .016f, base[1] = .018f, base[2] = .022f, gloss = .12f;
    else if (mat == HELICOPTER_STEEL)
        base[0] = .26f, base[1] = .262f, base[2] = .240f, gloss = 1.1f;
    else if (mat == HELICOPTER_ROUND) {
        bool ring = fabsf(m.x + .05f) < .06f;
        base[0] = ring ? .60f : .11f, base[1] = ring ? .48f : .12f, base[2] = ring ? .12f : .11f, gloss = .9f;
    } else if (mat == HELICOPTER_SEEKER)
        base[0] = .30f, base[1] = .34f, base[2] = .36f, gloss = 1.4f;
    else if (mat == HELICOPTER_POD) {
        float y = fabsf(m.y) - 2.49f, z = m.z + .70f, r = hypotf(y, z), w = atan2f(z, y) * 6 / tau, hole = r < .07f ? 1 : step3(.075f, .055f, hypotf(r - .185f, (w - floorf(w) - .5f) * tau / 6 * .185f));
        base[0] = mixf(.24f, .012f, hole), base[1] = mixf(.26f, .013f, hole), base[2] = mixf(.20f, .016f, hole), gloss = .3f * (1 - hole);
    } else if (mat == HELICOPTER_LENS) {
        base[0] = .02f, base[1] = .03f, base[2] = .04f, gloss = 1.8f;
        glow[0] = .58f * sat(.2f + n.z), glow[1] = .44f * sat(.2f + n.z), glow[2] = .19f * sat(.2f + n.z);
    } else if (mat == HELICOPTER_LAMP) {
        o[0] = 1.9f, o[1] = 1.75f, o[2] = 1.35f;
        return;
    } else if (mat == HELICOPTER_HOT)
        base[0] = .02f, base[1] = .02f, base[2] = .02f, glow[0] = .22f, glow[1] = .065f, glow[2] = .02f, gloss = .1f;
    else if (mat == HELICOPTER_TYRE) {
        float r = hypotf(m.x > 0 ? m.x - 1.55f : m.x + 8.72f, m.z + (m.x > 0 ? 1.66f : 1.18f)) / (m.x > 0 ? .42f : .25f), rim = step3(.58f, .50f, r);
        base[0] = mixf(.075f, .34f, rim), base[1] = mixf(.080f, .36f, rim), base[2] = mixf(.092f, .34f, rim), gloss = mixf(.4f, 1.0f, rim);
    }
    V3 lp = {(mx - S.x) / U * .8f - p.x, (S.y - my) / U * .8f - p.y, 5.5f - p.z}, ll = add3(helicopter_at(2, V(.9f, 0, .0f)), p, -1);
    float r2 = DOT(lp, lp), s2 = DOT(ll, ll), warm = 26 / (18 + r2), chin = .55f / (.35f + s2);
    lp = UNIT(lp), ll = UNIT(ll);
    float nv = DOT(n, eye), sun = helicopter_sun(add3(p, n, .05f)), key = fmaxf(0, DOT(n, helicopter_moon)) * (.12f + .88f * sun), rim = 1 - sat(nv), wl = fmaxf(0, .15f + .85f * DOT(n, lp)) * warm, cl = fmaxf(0, .2f + .8f * DOT(n, ll)) * chin, sky = .35f + .20f * n.y + .12f * n.z;
    float nh = sat(DOT(n, UNIT(add3(helicopter_moon, eye, 1)))), nw = sat(DOT(n, UNIT(add3(lp, eye, 1)))), edge = fmaxf(0, DOT(n, back));
    nh *= nh, nh *= nh, nh *= nh, nw *= nw, nw *= nw, nw *= nw;
    float tight = nh * nh * nh, wt = nw * nw * nw;
    V3 ref = add3(add3((V3){0}, n, 2 * nv), eye, -1);
    float band = step3(-.02f, .30f, ref.y) * step3(.85f, .35f, ref.y) * .20f + step3(.55f, .95f, ref.y) * .16f;
    rim = rim * rim * rim;
    float cool = gloss * ((.26f * nh + .95f * tight) * (.15f + .85f * sun) + band * (.5f + 1.2f * rim)) + rim * .16f * (.4f + sat(n.y + .5f)) + edge * .20f * gloss, hot = gloss * warm * (.10f * nw + .55f * wt);
    float day = (sky + 2.9f * key + .85f * fmaxf(0, DOT(n, soft))) * dull;
    o[0] = base[0] * (day * .90f + (wl * 1.5f + cl * 2.2f) * dull) + cool * .74f + hot + glow[0];
    o[1] = base[1] * (day * 1.0f + (wl * 1.32f + cl * 1.9f) * dull) + cool * .88f + hot * .87f + glow[1];
    o[2] = base[2] * (day * 1.20f + (wl * .92f + cl * 1.2f) * dull) + cool * 1.0f + hot * .58f + glow[2];
}
static float helicopter_disc(V3 hub, V3 n, V3 f, V3 r, float px, float py, float size, float phase, int tail, float *z, float *lit) {
    float a = (px - S.x) / U, b = (S.y - py) / U, c = a * n.x + b * n.y, d = n.z - c / helicopter_CAM;
    if (fabsf(d) < 1e-3f)
        return 0;
    *z = (DOT(n, hub) - c) / d;
    float k = 1 - *z / helicopter_CAM;
    if (k < .2f)
        return 0;
    V3 q = add3(V(a * k, b * k, *z), hub, -1);
    float r2 = DOT(q, q) / (size * size);
    if (r2 > 1.02f)
        return 0;
    float s = sqrtf(r2), w = atan2f(DOT(q, r), DOT(q, f)), g = 0, x = (w - phase) * 4 / tau;
    x -= floorf(x);
    g = expf(-sq(fminf(x, 1 - x) / .055f)) + .55f * expf(-x * 5.5f) * step3(0, .03f, x);
    float slope = 1 / (.25f + fabsf(d) * 1.6f), edge = step3(1.005f, .975f, s), root = step3(.05f, .12f, s);
    float dens = tail ? .30f + .30f * g : .085f + .040f / (s + .10f) + .42f * g * (1.1f - .35f * s) + .10f * step3(.90f, .965f, s);
    V3 out = UNIT(q);
    float glint = sat(DOT(out, V(-.62f, .25f, .74f)));
    glint *= glint, glint *= glint;
    *lit = .55f + .42f * g + .55f * glint * (.4f + .6f * s) + .20f * step3(.90f, .97f, s);
    return dens * edge * root * fminf(slope, 1.6f);
}

static void helicopter_step(float dt) {
    S.time += dt;
    float act = S.act, busy = act < 0 ? 0 : step3(-.05f, .15f, act) * step3(1.5f, 1.15f, act);
    float tail = 7.7f * U, near = 6.6f * U, need = 13.4f * U;
    bool left = mx > PW - need, right = mx < need;
    float dx = mx - S.x;
    if (S.side > 0 ? right : left)
        S.side = -S.side;
    else if (dx * S.side < -1.0f * U && !(S.side > 0 ? left : right))
        S.side = -S.side;
    float gx = mx - S.side * helicopter_REACH * U, gy = my - 3.5f * U, top = PH * .065f + (4.25f + 1.5f * busy) * U, low = PH - (2.9f + 3.3f * busy) * U;
    gx = helicopter_clamp(gx, S.side > 0 ? tail : near, PW - (S.side > 0 ? near : tail));
    if (busy > 0)
        gx = mixf(gx, helicopter_clamp(gx, fminf(11.4f * U, PW * .5f), fmaxf(PW - 11.4f * U, PW * .5f)), busy);
    float over = expf(-sq((S.x - mx) / (4.2f * U)));
    gy -= over * 1.6f * U;
    gy = helicopter_clamp(gy, top, fmaxf(top, low));
    float ex = (gx - S.x) / U, ey = (gy - S.y) / U, d = hypotf(ex, ey) + 1e-5f, pull = 50, want = fminf(60, fminf(sqrtf(2 * pull * d) * .74f, d * 4.4f));
    S.far = d;
    float cx = (ex / d * want - S.vx) * 9, cy = (ey / d * want - S.vy) * 9, cl = hypotf(cx, cy), m = cl > 72 ? 72 / cl : 1;
    S.ax += (cx * m - S.ax) * helicopter_to(dt, 24), S.ay += (cy * m - S.ay) * helicopter_to(dt, 24);
    S.vx += S.ax * dt, S.vy += S.ay * dt;
    S.x += S.vx * U * dt, S.y += S.vy * U * dt;
    dx = mx - S.x;
    float yaw = atan2f(helicopter_DEEP * U, dx), w = 8.2f, z = .68f;
    S.err = yaw - S.yaw;
    S.yv += (S.err * w * w - 2 * z * w * S.yv) * dt, S.yaw += S.yv * dt;
    float sy = sinf(S.yaw + S.turn), co = cosf(S.yaw + S.turn), el = atan2f(S.y - my + 3.0f * U, hypotf(dx, helicopter_DEEP * U));
    float pit = .035f - .40f * tanhf((cx * m * co) / 46) + helicopter_clamp(.42f * el, -.16f, .09f) - .05f * tanhf(cy * m / 70), rol = .40f * tanhf(-cx * m * sy / 46) - .035f * S.yv + .16f * busy;
    w = 10.5f, z = .62f;
    S.pv += ((pit - S.pit) * w * w - 2 * z * w * S.pv) * dt, S.pit += S.pv * dt;
    S.rv += ((rol - S.rol) * w * w - 2 * z * w * S.rv) * dt, S.rol += S.rv * dt;
    S.turn = 0;
    if (act >= 0) {
        float t = sat(act / 1.35f);
        S.turn = S.spin * tau * t * t * t * (t * (t * 6 - 15) + 10);
        if ((S.act += dt) > 1.6f)
            S.act = -1, S.turn = 0;
    }
    if (S.wish <= 0 && energy < .2f)
        S.hx = mx, S.hy = my;
    if (S.wish > 0 && (S.wish -= dt, energy < .3f && S.act < 0)) {
        S.wish = 0;
        if (hypotf(mx - S.hx, my - S.hy) < PW * .05f)
            S.act = 0, S.spin = S.side;
    }
}

static void helicopter_night(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH, s = PW / (float)PH;
            float a = fbm(x * 1.5f + 7, y * 4.2f + 3), b = fbm(x * 3.1f + 31 + a, y * 7.5f + 12), c = step3(.40f, .78f, a * .65f + b * .35f) * step3(.25f, .85f, y);
            float v = 1 - .55f * (sq(x / s - .5f) * 2.0f + sq(y - .5f) * 1.4f), l = .66f + .22f * y + .85f * c;
            field[0][k] = .074f * l * v, field[1][k] = .096f * l * v, field[2][k] = .132f * l * v, field[3][k] = 0;
        }
}
static void helicopter(bool first) {
    float dt = lg_clock(first);
    if (first) {
        U = fminf(PH * .0510f, PW * .0287f);
        helicopter_ss = U < 78 ? 2 : 1, helicopter_sx = 2 * helicopter_ss, helicopter_sy = 3 * helicopter_ss;
        size_t n = (size_t)GW * GH * helicopter_sx * helicopter_sy;
        free(helicopter_g);
        if (!(helicopter_g = malloc(n * sizeof *helicopter_g)))
            exit(1);
        for (size_t k = 0; k < n; k++)
            helicopter_g[k].z = -1e9f;
        helicopter_box[0] = GW, helicopter_box[1] = GH, helicopter_box[2] = helicopter_box[3] = -1;
        for (int c = 32; c < 127; c++) {
            helicopter_ink[c][6] = 0;
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[c - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                helicopter_ink[c][z] = .172f + .828f * sum / (16 * 255.f), helicopter_ink[c][6] += helicopter_ink[c][z] / 6;
            }
        }
        for (int j = 0; j < 128; j++)
            for (int i = 0; i < 128; i++)
                helicopter_dust[j][i] = .55f * wrapped(i / 16.f, j / 16.f, 8) + .30f * wrapped(i / 8.f, j / 8.f, 16) + .15f * wrapped(i / 4.f, j / 4.f, 32);
        for (int k = 0; k < 900; k++)
            helicopter_rain[k] = (helicopter_R){rand1(k * 5 + 1) * PW, rand1(k * 5 + 2) * PH, .75f + .6f * rand1(k * 5 + 3), .5f + .5f * rand1(k * 5 + 4)};
        helicopter_build(), helicopter_night();
        memset(&S, 0, sizeof S);
        S.act = -1, S.side = mx > PW * .5f ? 1 : -1, S.x = mx - S.side * helicopter_REACH * U, S.y = my - 3.5f * U, S.yaw = S.side > 0 ? .64f : LG_PI - .64f;
        for (int k = 0; k < 240; k++)
            helicopter_step(.0167f);
    }
    if (lg_flick(1e9f, 2.4f) && S.act < 0)
        S.wish = 2.5f;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        helicopter_step(fminf(left, .0167f));
    const int sx = helicopter_sx, sy = helicopter_sy, ss = helicopter_ss, wide = GW * sx;
    for (int j = helicopter_box[1] * sy; j < (helicopter_box[3] + 1) * sy; j++)
        for (int i = helicopter_box[0] * sx; i < (helicopter_box[2] + 1) * sx; i++)
            helicopter_g[(size_t)j * wide + i].z = -1e9f;
    helicopter_box[0] = GW, helicopter_box[1] = GH, helicopter_box[2] = helicopter_box[3] = -1;
    float x0 = S.x, y0 = S.y, bob = fminf(.028f * U, 1.7f);
    S.x += .5f * bob * sinf(S.time * 1.1f), S.y += bob * sinf(S.time * 1.9f);
    helicopter_pose(), helicopter_draw();

    const helicopter_F *b = helicopter_f;
    V3 lean = UNIT(add3(add3(b->u, b->f, helicopter_clamp(-.30f * S.pit, -.1f, .1f)), b->r, helicopter_clamp(.30f * S.rol, -.1f, .1f)));
    V3 hub = helicopter_at(0, V(0, 0, 2.56f)), df = UNIT(add3(b->f, lean, -DOT(b->f, lean))), dr = CROSS(df, lean), fan = helicopter_at(0, V(-9.02f, -.40f, 1.92f));
    static const float tint[2][3] = {{1.5f, .10f, .07f}, {.08f, 1.25f, .42f}};
    float navi[2][3];
    for (int q = 0; q < 2; q++) {
        helicopter_pin(helicopter_at(0, V(-.38f, q ? 2.80f : -2.80f, .0f)), navi[q]);
        int seen = 0;
        float deep = navi[q][2] + .25f;
        for (int z = 0; z < 25; z++) {
            int gi = (int)floorf((navi[q][0] / CW) * sx) + z % 5 * ss - 2 * ss, gj = (int)floorf((navi[q][1] / CH) * sy) + z / 5 * ss - 2 * ss;
            seen += gi >= 0 && gj >= 0 && gi < wide && gj < GH * sy && helicopter_g[(size_t)gj * wide + gi].z < deep;
        }
        navi[q][2] = seen / 25.f;
    }
    float hp[3], fp[3], big = helicopter_BLADE * U * 1.36f, small = 1.45f * U * 1.4f, *rain = field[3];
    helicopter_pin(hub, hp), helicopter_pin(fan, fp);
    float blade = fmodf(S.time * 7.3f, tau), back = fmodf(S.time * 9.1f, tau);

    for (int k = 0; k < GW * GH; k++)
        rain[k] *= .35f;
    int drops = MIN(900, (int)(PW / (float)PH * 480));
    for (int k = 0; k < drops; k++) {
        helicopter_R *r = helicopter_rain + k;
        float vy = r->v * PH * .95f, vx = -vy * .13f, pool, deep;
        r->y += vy * dt, r->x += vx * dt;
        if (r->y > PH)
            r->y -= PH, r->x = rand1((uint32_t)(S.time * 977) + k * 13) * PW * 1.1f;
        for (int q = 0; q < 3; q++) {
            float x = r->x + q * CH * .13f, y = r->y - q * CH, l = helicopter_beam(x, y, &pool, &deep);
            int i = (int)floorf(x / CW), j = (int)floorf(y / CH);
            if (i < 0 || j < 0 || i >= GW || j >= GH)
                continue;
            l = r->l * (l * 1.5f + pool * .8f) * (1 - .3f * q);
            rain[j * GW + i] = fmaxf(rain[j * GW + i], l);
        }
    }

    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, pool, deep, vol = helicopter_beam(x, y, &pool, &deep), R = field[0][k], G = field[1][k], B = field[2][k];
            float h2 = (sq(x - helicopter_l.x) + sq(y - helicopter_l.y)) / sq(U), halo = h2 < 30 ? (.35f + .65f * sat(helicopter_l.face + .2f)) * (1.1f * expf(-h2 * 9) + .34f * expf(-h2 * 1.3f) + .13f * expf(-sqrtf(h2) * 1.2f) * step3(30, 12, h2)) : 0;
            float dust = 1, wet = rain[k], navy[3] = {0};
            if (vol + pool > .004f) {
                dust = helicopter_fog(x / U * 7 - S.time * 2.6f, y / U * 9 - S.time * 1.3f) * .6f + helicopter_fog(x / U * 17 + S.time * 1.7f, y / U * 20 - S.time * 4.0f) * .4f;
                dust = .25f + 1.6f * dust * dust * 1.35f;
                pool *= .72f + .28f * dust;
            }
            vol = vol * dust;
            float glow = vol * .95f + pool, add[3] = {glow * 1.0f + halo * .9f + wet * .80f, glow * .86f + halo * .74f + wet * .74f, glow * .54f + halo * .42f + wet * .58f};
            for (int q = 0; q < 2; q++) {
                float e2 = (sq(x - navi[q][0]) + sq(y - navi[q][1])) / sq(U);
                if (e2 > 2.6f || navi[q][2] <= 0)
                    continue;
                float e = navi[q][2] * (1.25f * expf(-e2 * 50) + .20f * expf(-e2 * 9) + .035f * step3(2.6f, .2f, e2));
                navy[0] += e * tint[q][0], navy[1] += e * tint[q][1], navy[2] += e * tint[q][2];
            }
            add[0] += navy[0], add[1] += navy[1], add[2] += navy[2];
            bool body = i >= helicopter_box[0] && i <= helicopter_box[2] && j >= helicopter_box[1] && j <= helicopter_box[3];
            bool disc = fabsf(x - hp[0]) < big && fabsf(y - hp[1]) < big * .62f, tail = fabsf(x - fp[0]) < small && fabsf(y - fp[1]) < small;
            float s[6][3], lum[6], C[3] = {0}, mean = 0, high = 0, lo = 9, veil = 0;
            int solid = 0;
            for (int z = 0; (body || disc || tail) && z < 6; z++) {
                float c[3] = {0}, cover = 0, front = -1e9f, sxp = (i + .25f + .5f * (z % 2)) * CW, syp = (j + (z / 2 + .5f) / 3) * CH;
                for (int e = 0; body && e < ss * ss; e++) {
                    int gi = i * sx + (z % 2) * ss + e % ss, gj = j * sy + (z / 2) * ss + e / ss;
                    const helicopter_G *g = helicopter_g + (size_t)gj * wide + gi;
                    if (g->z < -1e8f)
                        continue;
                    float o[3];
                    helicopter_light(g, (gi + .5f) * CW / sx, (gj + .5f) * CH / sy, o);
                    float up = gj > 0 ? g[-wide].z : 0, lf = gi > 0 ? g[-1].z : 0, rt = gi < wide - 1 ? g[1].z : 0, near = fmaxf(up, fmaxf(lf, rt)), cut = near > g->z + .35f ? .50f : 1;
                    float rim = (up < g->z - 1.2f) * .22f + (lf < g->z - 1.2f) * .10f + (rt < g->z - 1.2f) * .10f;
                    c[0] += o[0] * cut + rim * .70f, c[1] += o[1] * cut + rim * .86f, c[2] += o[2] * cut + rim * 1.05f, cover++, front = fmaxf(front, g->z);
                }
                float in = cover > 0 ? 1 / cover : 0, part = cover / (ss * ss), veiled = front > deep ? .0f : 1;
                s[z][0] = mixf(R + add[0], c[0] * in + (add[0] - navy[0]) * veiled * .8f + navy[0], part), s[z][1] = mixf(G + add[1], c[1] * in + (add[1] - navy[1]) * veiled * .8f + navy[1], part), s[z][2] = mixf(B + add[2], c[2] * in + (add[2] - navy[2]) * veiled * .8f + navy[2], part);
                solid += part > .5f;
                for (int d = 0; d < 2; d++) {
                    if (!(d ? tail : disc))
                        continue;
                    float zd, lit, a = d ? helicopter_disc(fan, b->r, b->f, b->u, sxp, syp, 1.45f, back, 1, &zd, &lit) : helicopter_disc(hub, lean, df, dr, sxp, syp, helicopter_BLADE, blade, 0, &zd, &lit);
                    if (a <= 0 || (front > zd && part > .5f))
                        continue;
                    a = 1 - expf(-a), veil += a;
                    s[z][0] = mixf(s[z][0], .50f * lit, a), s[z][1] = mixf(s[z][1], .60f * lit, a), s[z][2] = mixf(s[z][2], .74f * lit, a);
                }
                lum[z] = s[z][0] * .32f + s[z][1] * .52f + s[z][2] * .16f, mean += lum[z] / 6, high = fmaxf(high, lum[z]), lo = fminf(lo, lum[z]);
                for (int q = 0; q < 3; q++)
                    C[q] += s[z][q] / 6;
            }
            if (!solid && veil < .02f) {
                R += add[0], G += add[1], B += add[2];
                float l = R * .32f + G * .52f + B * .16f, d = .05f + 1.0f * powf(l, .62f);
                int dim = MAX(0, MIN(13, (int)(l * 62 + 5.5f * (grain[k] - .4f))));
                char ch = wet > .10f && glow < .46f ? (wet > .22f ? '|' : ':') : glow + halo < .05f ? helicopter_dim[dim] : helicopter_glow[MIN(16, (int)(sat(d) * 14.5f + 1.6f * grain[k]))];
                float up = (glow + halo < .05f ? .56f : .66f) / helicopter_ink[(int)ch][6];
                R *= up, G *= up, B *= up, tone(&R, &G, &B);
                cell(i, j, ch, R, G, B);
                continue;
            }
            char pick = 0;
            float up = 1;
            if (!solid || high - lo < .42f * mean + .02f) {
                pick = solid ? helicopter_skin[(int)(sqrtf(sat(mean)) * 12.4f + .9f * grain[k])] : helicopter_veil[MIN(11, (int)(sat(mean * 1.9f) * 10.6f + 1.4f * grain[k]))], up = .78f / helicopter_ink[(int)pick][6];
            } else {
                float want = .30f + .42f * sqrtf(mean) + .04f * (grain[k] - .5f), best = 1e9f, gain = 1, cap = 1.15f * mean / (fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f);
                pick = '.';
                for (int q = 1; q < (int)sizeof helicopter_set - 1; q++) {
                    const float *ink = helicopter_ink[(int)helicopter_set[q]];
                    float a = 0, c = 0, e = 0;
                    for (int z = 0; z < 6; z++)
                        a += lum[z] * ink[z], c += ink[z] * ink[z];
                    float l = fminf(a / c, cap / .78f);
                    for (int z = 0; z < 6; z++)
                        e += sq(lum[z] - l * ink[z]);
                    e = e / (6 * mean * mean + 1e-4f) + .55f * sq(ink[6] - want);
                    if (e < best)
                        best = e, pick = helicopter_set[q], gain = l;
                }
                up = gain * .78f / (mean + 1e-4f);
            }
            R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, pick, R, G, B);
        }
    S.x = x0, S.y = y0;
}
#undef helicopter_SIDES
#undef helicopter_MAX
#undef helicopter_CAM
#undef helicopter_DIP
#undef helicopter_BLADE
#undef helicopter_REACH
#undef helicopter_DEEP
#undef helicopter_SW
#undef helicopter_SH
#undef helicopter_TEX
#undef U
#undef S
#undef DOT
#undef UNIT
#undef CROSS
#undef SUM
#undef V
#undef TUBE
#undef MAT
