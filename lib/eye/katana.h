#define SX 4
#define SY 6
#define SS (SX * SY)
#define NV 9000
#define NT 15000
#define NC 10
#define CUTN 40
#define L katana_l
#define F katana_f
#define DOT katana_dot
#define UNIT katana_unit
#define CROSS katana_cross
#define YOKOTE .058f
#define RIDGE .36f
#define SETTLE .88f
#define CORD .118f
enum { KATANA_STEEL, KATANA_SPINE, KATANA_BRASS, KATANA_IRON, KATANA_GOLD, KATANA_WRAP, KATANA_CAP, KATANA_SILK, KATANA_TASSEL, KATANA_BAND };
typedef struct {
    float z;
    short x, y;
    unsigned short u, v;
    int mat;
} katana_G;
typedef struct {
    unsigned char arc, cut, hot, pad;
} katana_Glow;
typedef struct {
    V3 p, n;
    float u, v;
} katana_Vert;
typedef struct {
    float x, y, z, u, v;
    V3 n;
} katana_Out;
typedef struct {
    V3 d, w, f;
    float x, y;
} katana_Pose;
static struct {
    float x, y, vx, vy, yaw, yv, el, ev, roll, rv, act, quiet, px, py;
    float ax, ay, since, path, far, sx, sy, dir, turns, calm;
    int side;
    bool still, armed;
} katana_s;
static float katana_l, katana_f, katana_rings, katana_waves, katana_streak, katana_tilt, katana_push;
static float katana_cord[2][NC][4], katana_line[CUTN][4];
static int katana_nv, katana_nt, katana_box[4], katana_lit[4], katana_mat, katana_seen;
static katana_Vert katana_v[NV];
static short katana_t[NT][4];
static katana_G *katana_g;
static katana_Glow *katana_glow;
static katana_Pose katana_now;
static const char katana_set[] = " .,:;-'`\"^~=+*/\\|()<>!%$#&8@";
static float katana_ink[sizeof katana_set][SS + 2];

static float katana_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 katana_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 katana_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(katana_dot(a, a) + 1e-12f)); }
static V3 katana_sum(V3 a, float x, V3 b, float y, V3 c, float z) { return add3(add3(add3((V3){0}, a, x), b, y), c, z); }
static float katana_clamp(float x, float a, float b) { return fminf(b, fmaxf(a, x)); }
static float katana_bell(float x) { return x * x > 12 ? 0 : expf(-x * x); }

static float katana_full(float s) { return mixf(.0355f, .0475f, sat((s - YOKOTE) / .63f)) * F; }
static float katana_wide(float s) { return s >= YOKOTE ? katana_full(s) : katana_full(YOKOTE) * (1 - powf(1 - s / YOKOTE, 1.75f)); }
static float katana_bow(float s) { return .125f * s * (1 - s); }
static float katana_back(float s) { return katana_bow(s) - (katana_full(s) - katana_full(0)) * .5f; }
static float katana_mid(float s) { return katana_back(s) + katana_full(s) * .5f; }
static void katana_vert(float s, float w, float n, V3 m, float u, float v) {
    if (katana_nv < NV)
        katana_v[katana_nv++] = (katana_Vert){{-s, w, n}, UNIT(m), u, v};
}
static void katana_grid(int rows, int cols, int mat) {
    int a = katana_nv - rows * cols;
    for (int i = 0; i + 1 < rows; i++)
        for (int j = 0; j + 1 < cols && katana_nt + 2 <= NT; j++) {
            int p = a + i * cols + j;
            short *t = katana_t[katana_nt++], *q = katana_t[katana_nt++];
            t[0] = p, t[1] = p + 1, t[2] = p + cols, t[3] = mat;
            q[0] = p + 1, q[1] = p + cols + 1, q[2] = p + cols, q[3] = mat;
        }
}
static void katana_loft(const float (*r)[3], int n, int ring, int mat) {
    for (int i = 0; i < n; i++) {
        const float *a = r[MAX(0, i - 1)], *b = r[MIN(n - 1, i + 1)];
        float ds = b[0] - a[0] + 1e-5f, u = (r[i][0] - r[0][0]) / (r[n - 1][0] - r[0][0]);
        for (int k = 0; k <= ring; k++) {
            float q = k * tau / ring, sn = sinf(q), cs = cosf(q);
            V3 m = {(sn * sn * (b[1] - a[1]) + cs * cs * (b[2] - a[2])) / ds, sn * r[i][2] / (r[i][1] + r[i][2]) * 2, cs * r[i][1] / (r[i][1] + r[i][2]) * 2};
            katana_vert(r[i][0], katana_mid(r[i][0]) + sn * r[i][1] * F, cs * r[i][2] * F, m, u, k / (float)ring);
        }
    }
    katana_grid(n, ring + 1, mat);
}
static void katana_build(void) {
    katana_nv = katana_nt = 0;
    enum { ROWS = 66 };
    for (int side = -1; side <= 1; side += 2)
        for (int part = 0; part < 2; part++) {
            for (int i = 0; i < ROWS; i++) {
                float s = i < 16 ? YOKOTE * sq(i / 15.f) : mixf(YOKOTE, .705f, (i - 15) / (ROWS - 16.f)), w = katana_wide(s), b = katana_back(s), k = w / katana_full(.7f);
                float ts = .0040f * F * k, tr = .0058f * F * k, x0 = part ? RIDGE : 0, x1 = part ? 1 : RIDGE, z0 = part ? tr : ts, z1 = part ? 0 : tr;
                V3 m = {0, part ? .24f : -.20f, side};
                katana_vert(s, b + x0 * w, side * z0, m, s, x0), katana_vert(s, b + x1 * w, side * z1, m, s, x1);
            }
            katana_grid(ROWS, 2, KATANA_STEEL);
        }
    for (int i = 0; i < ROWS; i++) {
        float s = .7f * i / (ROWS - 1), k = katana_wide(s) / katana_full(.7f) * .0040f * F;
        katana_vert(s, katana_back(s), -k, (V3){0, -1, -.2f}, s, 0), katana_vert(s, katana_back(s), k, (V3){0, -1, .2f}, s, 1);
    }
    katana_grid(ROWS, 2, KATANA_SPINE);
    static const float habaki[][3] = {{.700f, .010f, .004f}, {.7005f, .0258f, .0085f}, {.708f, .0260f, .0095f}, {.7255f, .0268f, .0105f}};
    static const float seppa[][3] = {{.7250f, .020f, .012f}, {.7255f, .0285f, .0185f}, {.7295f, .0285f, .0185f}};
    static const float seppa2[][3] = {{.7385f, .0285f, .0185f}, {.7425f, .0285f, .0185f}, {.7430f, .020f, .012f}};
    static const float fuchi[][3] = {{.7430f, .0278f, .0195f}, {.7440f, .0302f, .0215f}, {.7540f, .0302f, .0215f}, {.7550f, .0280f, .0195f}};
    static const float grip[][3] = {{.7550f, .0282f, .0200f}, {.80f, .0275f, .0195f}, {.86f, .0266f, .0190f}, {.92f, .0270f, .0192f}, {.978f, .0282f, .0200f}};
    static const float cap[][3] = {{.977f, .0282f, .0200f}, {.978f, .0302f, .0215f}, {.988f, .0298f, .0212f}, {.995f, .0250f, .0178f}, {.9995f, .0145f, .0105f}, {1.001f, .001f, .001f}};
    katana_loft(habaki, 4, 28, KATANA_BRASS), katana_loft(seppa, 3, 28, KATANA_BRASS), katana_loft(seppa2, 3, 28, KATANA_BRASS);
    katana_loft(fuchi, 4, 28, KATANA_CAP), katana_loft(grip, 5, 40, KATANA_WRAP), katana_loft(cap, 6, 28, KATANA_CAP);
    for (int face = 0; face < 2; face++) {
        float s = face ? .7390f : .7290f;
        for (int i = 0; i < 9; i++)
            for (int k = 0; k <= 48; k++) {
                float r = .15f + .85f * i / 8, q = k * tau / 48;
                katana_vert(s, katana_mid(s) + sinf(q) * r * .0555f * F, cosf(q) * r * .0555f * F, (V3){face ? -1 : 1, 0, 0}, r, k / 48.f);
            }
        katana_grid(9, 49, KATANA_IRON);
    }
    static const float rim[][3] = {{.7285f, .0535f, .0535f}, {.7290f, .0558f, .0558f}, {.7340f, .0566f, .0566f}, {.7390f, .0558f, .0558f}, {.7395f, .0535f, .0535f}};
    katana_loft(rim, 5, 48, KATANA_GOLD);
}

static katana_Out katana_out(const katana_Pose *p, V3 q, V3 n, float u, float v) {
    V3 a = katana_sum(p->d, q.x, p->w, q.y, p->f, q.z);
    float k = 1 / (1 - a.z / 4.0f);
    return (katana_Out){p->x + a.x * k * L, p->y - a.y * k * L, a.z * L, u, v, katana_sum(p->d, n.x, p->w, n.y, p->f, n.z)};
}
static katana_Pose katana_axes(float yaw, float el, float roll) {
    float cy = cosf(yaw), sy = sinf(yaw), room = L * .88f, down = asinf(katana_clamp((PH * .92f - katana_s.y) / room, 0, .95f)), up = -asinf(katana_clamp((katana_s.y - PH * .12f) / room, 0, .95f));
    el = mixf(el, katana_clamp(mixf(down, up, step3(.56f, .74f, katana_s.y / PH)), el - .75f, el + .75f), step3(.55f, 1, sy));
    float ce = cosf(el), se = sinf(el);
    V3 d = {cy * ce, se, sy * ce}, w = {se * cy, -ce, se * sy}, f = CROSS(w, d);
    roll += 1.35f * sy * sy;
    float c = cosf(roll), s = sinf(roll);
    return (katana_Pose){d, katana_sum(w, c, f, s, f, 0), katana_sum(f, c, w, -s, w, 0), 0, 0};
}
static katana_Pose katana_raw(float act) {
    float sg = katana_s.side, q = 0, dy = 0, dr = 0, go = 0;
    katana_Pose a = katana_axes(katana_s.yaw, katana_s.el, katana_s.roll), b = a;
    b.x = katana_s.x, b.y = katana_s.y;
    if (act < 0)
        return b;
    float draw = step3(0, .30f, act), cut = step3(.32f, .50f, act), home = step3(.66f, 1.35f, act);
    q = .92f * draw - 1.86f * cut + .94f * home;
    dy = (.42f * draw - .54f * cut + .12f * home) * sg;
    dr = .45f * draw - .75f * cut + .30f * home;
    go = -.10f * draw + .18f * cut - .08f * home;
    b = katana_axes(katana_s.yaw + dy, katana_s.el + q, katana_s.roll + dr);
    b.x = katana_s.x + L * (.46f * (b.d.x - a.d.x) + go * a.d.x), b.y = katana_s.y - L * (.46f * (b.d.y - a.d.y) + go * a.d.y);
    return b;
}
static void katana_reach(const katana_Pose *p, float *e) {
    static const float mark[7][2] = {{0, 0}, {.06f, .034f}, {.35f, .04f}, {.734f, .056f}, {.734f, -.056f}, {1, .029f}, {1, -.029f}};
    for (int k = 0; k < 7; k++) {
        float s = mark[k][0];
        katana_Out o = katana_out(p, (V3){-s, (k ? katana_mid(s) : 0) + mark[k][1] * F * (k == 2 ? .6f : 1), 0}, (V3){0}, 0, 0);
        e[0] = fminf(e[0], o.x), e[1] = fminf(e[1], o.y), e[2] = fmaxf(e[2], o.x), e[3] = fmaxf(e[3], o.y);
    }
}
static Point katana_fit(const float *e) {
    float m = PH * .018f, top = PH * .068f;
    return P(fmaxf(0, m - e[0]) - fmaxf(0, e[2] - PW + m), fmaxf(0, top - e[1]) - fmaxf(0, e[3] - PH + m));
}
static katana_Pose katana_pose(float act) {
    katana_Pose b = katana_raw(act);
    if (act >= 0) {
        float e[4] = {1e9f, 1e9f, -1e9f, -1e9f}, part = step3(0, .26f, act) * step3(1.35f, .70f, act);
        for (int k = 0; k < 9; k++) {
            katana_Pose p = katana_raw(.24f + .035f * k);
            katana_reach(&p, e);
        }
        Point o = katana_fit(e);
        b.x += o.x * part, b.y += o.y * part;
    }
    float e[4] = {1e9f, 1e9f, -1e9f, -1e9f};
    katana_reach(&b, e);
    Point o = katana_fit(e);
    katana_push = hypotf(o.x, o.y), b.x += o.x, b.y += o.y;
    return b;
}
static V3 katana_knot(const katana_Pose *p, int k) {
    float s = k ? .752f : .747f;
    katana_Out o = katana_out(p, (V3){-s, katana_mid(s) + .0290f * F, (k ? .006f : -.002f) * F}, (V3){0}, 0, 0);
    return (V3){o.x, o.y, o.z + .03f * L};
}
static float katana_long(int k) { return CORD * L * (k ? .62f : 1) / (NC - 1); }
static float katana_hang(int k, int i) { return (k ? -1 : 1) * katana_s.side * L * .010f * F * sinf(fminf(1, i / 5.f) * LG_PI * .5f); }

static void katana_goal(float *x, float *y, float *yaw, float *el) {
    float w = PW, h = PH, m = h * .020f, a = mx / w, sg;
    if (katana_s.side > 0 ? a < .435f : a > .475f)
        katana_s.side = -katana_s.side;
    sg = katana_s.side;
    float v = katana_clamp(my / h * 2 - 1, -1, 1), e = .34f - .66f * v - .24f * v * v + ((sg > 0 ? 1 - a : a) - .30f) * .42f;
    *x = katana_clamp(mx - sg * cosf(e) * h * .022f, m, w - m), *y = katana_clamp(my + sinf(e) * h * .022f, h * .075f, h - m);
    float room = sg > 0 ? *x - m : w - m - *x, c = katana_clamp(room / (L * .93f * cosf(e)), .55f, cosf(.30f)), t = acosf(c);
    *el = e, *yaw = sg > 0 ? t : LG_PI - t;
}
static void katana_shake(float dt) {
    float d = hypotf(mx - katana_s.px, my - katana_s.py), speed = d / dt / PW, dx = mx - katana_s.px;
    if (speed < .06f) {
        katana_s.calm += dt;
        if (katana_s.calm > .07f || !katana_s.armed) {
            if (katana_s.armed && katana_s.since < .8f && katana_s.path > .10f * PW && katana_s.turns >= 1 && katana_s.far < .36f * PW && hypotf(mx - katana_s.sx, my - katana_s.sy) < .25f * katana_s.path && katana_s.act < 0)
                katana_s.act = 0;
            katana_s.armed = false;
        }
    } else {
        if (!katana_s.armed)
            katana_s.armed = true, katana_s.since = katana_s.path = katana_s.far = katana_s.turns = katana_s.dir = 0, katana_s.sx = katana_s.px, katana_s.sy = katana_s.py;
        katana_s.calm = 0;
    }
    if (!katana_s.armed)
        return;
    katana_s.since += dt, katana_s.path += d, katana_s.far = fmaxf(katana_s.far, hypotf(mx - katana_s.sx, my - katana_s.sy));
    if (fabsf(dx) > .006f * PW) {
        float way = dx > 0 ? 1 : -1;
        katana_s.turns += katana_s.dir * way < 0, katana_s.dir = way;
    }
    if (katana_s.act < 0 && katana_s.since < .8f && katana_s.path > .16f * PW && katana_s.turns >= 2 && katana_s.far > .03f * PW && katana_s.far < .36f * PW && hypotf(mx - katana_s.sx, my - katana_s.sy) < .30f * katana_s.far)
        katana_s.act = 0, katana_s.since = 9;
}
static void katana_rest(const katana_Pose *p) {
    for (int k = 0; k < 2; k++) {
        V3 o = katana_knot(p, k);
        for (int i = 0; i < NC; i++)
            katana_cord[k][i][0] = o.x + katana_hang(k, i), katana_cord[k][i][1] = o.y + i * katana_long(k), katana_cord[k][i][2] = katana_cord[k][i][3] = 0;
    }
}
static void katana_swing(const katana_Pose *p, float dt, float pull) {
    for (int k = 0; k < 2; k++) {
        V3 o = katana_knot(p, k);
        float (*c)[4] = katana_cord[k], was[NC][2], seg = katana_long(k), drag = expf(-dt * 5.5f);
        for (int i = 0; i < NC; i++) {
            was[i][0] = c[i][0], was[i][1] = c[i][1];
            c[i][3] += 24 * L * dt, c[i][2] *= drag, c[i][3] *= drag;
            c[i][0] += c[i][2] * dt, c[i][1] += c[i][3] * dt;
        }
        for (int n = 0; n < 14; n++) {
            c[0][0] = o.x, c[0][1] = o.y;
            for (int i = 1; i < NC; i++) {
                float dx = c[i][0] - c[i - 1][0], dy = c[i][1] - c[i - 1][1], l = hypotf(dx, dy) + 1e-4f, g = (l - seg) / l, a = i == 1 ? 0 : .5f;
                c[i - 1][0] += dx * g * a, c[i - 1][1] += dy * g * a, c[i][0] -= dx * g * (1 - a), c[i][1] -= dy * g * (1 - a);
            }
        }
        for (int i = 1; i < NC; i++) {
            float dx = c[i][0] - c[i - 1][0], dy = c[i][1] - c[i - 1][1], g = seg / (hypotf(dx, dy) + 1e-4f);
            c[i][0] = c[i - 1][0] + dx * g, c[i][1] = c[i - 1][1] + dy * g;
        }
        for (int i = 0; i < NC; i++) {
            c[i][2] = (c[i][0] - was[i][0]) / dt, c[i][3] = (c[i][1] - was[i][1]) / dt;
            c[i][0] = mixf(c[i][0], o.x + katana_hang(k, i), pull), c[i][1] = mixf(c[i][1], o.y + i * seg, pull);
            c[i][2] *= 1 - pull, c[i][3] *= 1 - pull;
        }
    }
}
static void katana_step(float dt) {
    float x, y, yaw, el;
    katana_goal(&x, &y, &yaw, &el);
    if (katana_s.act >= 0 && (katana_s.act += dt) > 1.85f)
        katana_s.act = -1;
    katana_s.quiet = katana_s.act >= 0 && katana_s.act < 1.30f ? 0 : katana_s.quiet + dt;
    if (katana_s.quiet >= SETTLE && katana_s.act < 0) {
        katana_s.x = x, katana_s.y = y, katana_s.yaw = yaw, katana_s.el = el;
        katana_s.vx = katana_s.vy = katana_s.yv = katana_s.ev = katana_s.roll = katana_s.rv = 0;
        katana_now = katana_pose(-1);
        katana_rest(&katana_now);
        katana_s.still = true;
        return;
    }
    float w = 23, z = 1, ux = katana_s.vx, uy = katana_s.vy;
    katana_s.vx += ((x - katana_s.x) * w * w - 2 * z * w * katana_s.vx) * dt, katana_s.vy += ((y - katana_s.y) * w * w - 2 * z * w * katana_s.vy) * dt;
    katana_s.x += katana_s.vx * dt, katana_s.y += katana_s.vy * dt;
    float cy = cosf(katana_s.yaw), sy = sinf(katana_s.yaw), ce = cosf(katana_s.el), se = sinf(katana_s.el), vx = .5f * (ux + katana_s.vx) / L, vy = -.5f * (uy + katana_s.vy) / L;
    float trail = katana_clamp((vy * ce - vx * se * cy) * .62f, -7, 7), swing = katana_clamp(-vx * sy * .55f, -4, 4);
    w = 8.6f, z = .74f;
    katana_s.yv += ((yaw - katana_s.yaw) * w * w - 2 * z * w * katana_s.yv) * dt, katana_s.yv = katana_clamp(katana_s.yv, -8, 8), katana_s.yaw += katana_clamp(katana_s.yv + swing, -8.5f, 8.5f) * dt;
    w = 9.4f, z = .70f;
    katana_s.ev += ((el - katana_s.el) * w * w - 2 * z * w * katana_s.ev) * dt, katana_s.el = katana_clamp(katana_s.el + (katana_s.ev + trail) * dt, -1.25f, 1.25f);
    float lean = katana_clamp(-(katana_s.ev + trail) * .17f - vx * katana_s.side * .10f, -.85f, .85f);
    w = 13, z = .62f;
    katana_s.rv += ((lean - katana_s.roll) * w * w - 2 * z * w * katana_s.rv) * dt, katana_s.roll += katana_s.rv * dt;
    float pull = 0;
    if (katana_s.quiet > .48f) {
        pull = sat(2 * dt / (SETTLE - katana_s.quiet + dt));
        katana_s.x = mixf(katana_s.x, x, pull), katana_s.y = mixf(katana_s.y, y, pull), katana_s.yaw = mixf(katana_s.yaw, yaw, pull), katana_s.el = mixf(katana_s.el, el, pull), katana_s.roll *= 1 - pull;
        katana_s.vx *= 1 - pull, katana_s.vy *= 1 - pull, katana_s.yv *= 1 - pull, katana_s.ev *= 1 - pull, katana_s.rv *= 1 - pull;
    }
    katana_now = katana_pose(katana_s.act);
    katana_swing(&katana_now, dt, pull);
}

static void katana_tri(const katana_Out *a, const katana_Out *b, const katana_Out *c, int mat, int glow) {
    const float kx = SX / (float)CW, ky = SY / (float)CH;
    float ax = a->x * kx, ay = a->y * ky, bx = b->x * kx - ax, by = b->y * ky - ay, cx = c->x * kx - ax, cy = c->y * ky - ay, area = bx * cy - by * cx;
    if (!(fabsf(area) > 1e-4f))
        return;
    int w = GW * SX, h = GH * SY;
    float in = 1 / area, low = fminf(0, fminf(by, cy)) + ay - .5f, high = fmaxf(0, fmaxf(by, cy)) + ay - .5f;
    if (high < 0 || low > h || ax + fmaxf(0, fmaxf(bx, cx)) < 0 || ax + fminf(0, fminf(bx, cx)) > w)
        return;
    int y0 = MAX(0, (int)ceilf(low)), y1 = MIN(h - 1, (int)floorf(high)), *box = glow ? katana_lit : katana_box;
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
        box[0] = MIN(box[0], i0 / SX), box[1] = MIN(box[1], y / SY), box[2] = MAX(box[2], i1 / SX), box[3] = MAX(box[3], y / SY);
        for (int x = i0; x <= i1; x++) {
            float v = v0 + dv * x, q = q0 + dq * x, u = 1 - v - q, s = u * a->u + v * b->u + q * c->u, t = u * a->v + v * b->v + q * c->v;
            if (glow) {
                katana_Glow *o = katana_glow + y * w + x;
                float l = s * s * (.62f * sq(sq(1 - t)) + .30f * (1 - t));
                o->arc = MAX(o->arc, (int)(sat(l) * 255));
                continue;
            }
            float z = u * a->z + v * b->z + q * c->z;
            katana_G *g = katana_g + y * w + x;
            if (g->z >= z)
                continue;
            if (mat == KATANA_IRON && s > .50f && s < .80f) {
                float k = t * 4 + .5f;
                if (fabsf(k - floorf(k) - .5f) < .5f - .085f / s)
                    continue;
            }
            if (mat == KATANA_TASSEL && s > .93f - .22f * rand1((uint32_t)(sat(t) * 5.99f) + 40))
                continue;
            V3 n = UNIT(katana_sum(a->n, u, b->n, v, c->n, q));
            *g = (katana_G){z, (short)(n.x * 32000), (short)(n.y * 32000), (unsigned short)(sat(s) * 65535), (unsigned short)(sat(t) * 65535), mat};
        }
    }
}
static void katana_ribbon(int k) {
    enum { M = 28 };
    katana_Out o[M + 1][5];
    float (*c)[4] = katana_cord[k], z = katana_knot(&katana_now, k).z, split = k ? .50f : .55f, thin = fmaxf(.0052f * F * L, 2.6f);
    for (int part = 0; part < 2; part++) {
        for (int i = 0; i <= M; i++) {
            float t = part ? mixf(split, 1, i / (float)M) : split * i / M, f = t * (NC - 1) * .9999f, fr;
            int e = f;
            fr = f - e;
            const float *p1 = c[e], *p2 = c[e + 1], *p0 = c[MAX(0, e - 1)], *p3 = c[MIN(NC - 1, e + 2)];
            float q[2], d[2];
            for (int j = 0; j < 2; j++) {
                float ta = (p2[j] - p0[j]) * .5f, tb = (p3[j] - p1[j]) * .5f, f2 = fr * fr, f3 = f2 * fr;
                q[j] = p1[j] * (2 * f3 - 3 * f2 + 1) + ta * (f3 - 2 * f2 + fr) + p2[j] * (3 * f2 - 2 * f3) + tb * (f3 - f2);
                d[j] = p1[j] * (6 * f2 - 6 * fr) + ta * (3 * f2 - 4 * fr + 1) + p2[j] * (6 * fr - 6 * f2) + tb * (3 * f2 - 2 * fr);
            }
            float l = 1 / (hypotf(d[0], d[1]) + 1e-4f), a = i / (float)M, r = part ? thin * (1.55f + 1.1f * step3(0, .45f, a)) * (k ? .82f : 1) * (a < .1f ? sqrtf(sat(a * 10 + .15f)) : 1) : thin;
            if (!part && a < .16f)
                r *= 1 + 1.5f * sinf(a / .16f * LG_PI);
            float nx = -d[1] * l, ny = d[0] * l;
            for (int j = 0; j < 5; j++) {
                float s = j * .5f - 1;
                o[i][j] = (katana_Out){q[0] + nx * s * r, q[1] + ny * s * r, z + (k ? 0 : 2) + part, a, j * .25f, {nx * s * .9f, -ny * s * .9f, sqrtf(1.02f - s * s)}};
            }
        }
        for (int i = 0; i < M; i++)
            for (int j = 0; j < 4; j++) {
                int mat = !part ? KATANA_SILK : i < 5 && i > 1 ? KATANA_BAND : KATANA_TASSEL;
                katana_tri(&o[i][j], &o[i][j + 1], &o[i + 1][j], mat, 0), katana_tri(&o[i][j + 1], &o[i + 1][j + 1], &o[i + 1][j], mat, 0);
            }
    }
}
static void katana_draw(void) {
    static katana_Out o[NV];
    for (int k = 0; k < katana_nv; k++)
        o[k] = katana_out(&katana_now, katana_v[k].p, katana_v[k].n, katana_v[k].u, katana_v[k].v);
    for (int k = 0; k < katana_nt; k++) {
        const short *t = katana_t[k];
        const katana_Out *a = o + t[0], *b = o + t[1], *c = o + t[2];
        if (a->n.z < -.02f && b->n.z < -.02f && c->n.z < -.02f)
            continue;
        katana_tri(a, b, c, t[3], 0);
    }
    katana_ribbon(1), katana_ribbon(0);
}
static void katana_slash(void) {
    const float a0 = .325f, a1 = .50f;
    float a = katana_s.act;
    if (a < a0)
        return;
    if (a < a1 + .05f)
        for (int k = 0; k < CUTN; k++) {
            float t = a0 + (a1 - a0) * k / (CUTN - 1);
            katana_Pose p = katana_pose(t);
            katana_Out b = katana_out(&p, (V3){-.36f, katana_back(.36f) + katana_full(.36f), 0}, (V3){0}, 0, 0);
            katana_line[k][0] = p.x, katana_line[k][1] = p.y, katana_line[k][2] = b.x, katana_line[k][3] = b.y;
        }
    float now0 = sat((a - a0) / (a1 - a0)), die = step3(.95f, .52f, a);
    int last = (int)(now0 * (CUTN - 1));
    if (die > 0) {
        katana_Out p[2][7];
        for (int k = 0; k <= last; k++) {
            const float *q = katana_line[k];
            float u = last ? k / (float)last : 1, thick = sinf(LG_PI * fminf(1, .10f + .90f * k / (CUTN - 1.f))) * .46f * u * (.45f + .55f * die);
            for (int j = 0; j < 7; j++) {
                float t = j / 6.f;
                p[k & 1][j] = (katana_Out){mixf(q[0], q[2], t * thick), mixf(q[1], q[3], t * thick), 0, die * (.25f + .75f * u), t, {0}};
            }
            for (int j = 0; k && j < 6; j++)
                katana_tri(&p[0][j], &p[1][j], &p[0][j + 1], 0, 1), katana_tri(&p[1][j], &p[1][j + 1], &p[0][j + 1], 0, 1);
        }
    }
    const float kx = SX / (float)CW, ky = SY / (float)CH, core = fmaxf(1.7f, PH * .0018f), halo = PH * .0100f, reach = halo * 2.2f;
    int w = GW * SX, h = GH * SY;
    for (int k = 0; k < last; k++) {
        const float *p = katana_line[k], *q = katana_line[k + 1];
        float u = (k + .5f) / (CUTN - 1), age = a - (a0 + (a1 - a0) * u), burn = step3(1.30f, .55f, age), ends = sat((.5f - fabsf(u - .5f)) * 5 - (1 - burn) * 1.4f), hot = step3(.62f, .10f, age), lit = burn * ends;
        if (lit < .01f)
            continue;
        int x0 = MAX(0, (int)((fminf(p[0], q[0]) - reach) * kx)), x1 = MIN(w - 1, (int)((fmaxf(p[0], q[0]) + reach) * kx)), y0 = MAX(0, (int)((fminf(p[1], q[1]) - reach) * ky)), y1 = MIN(h - 1, (int)((fmaxf(p[1], q[1]) + reach) * ky));
        if (x1 < x0 || y1 < y0)
            continue;
        katana_lit[0] = MIN(katana_lit[0], x0 / SX), katana_lit[1] = MIN(katana_lit[1], y0 / SY), katana_lit[2] = MAX(katana_lit[2], x1 / SX), katana_lit[3] = MAX(katana_lit[3], y1 / SY);
        float dx = q[0] - p[0], dy = q[1] - p[1], in = 1 / (dx * dx + dy * dy + 1e-4f);
        for (int y = y0; y <= y1; y++)
            for (int x = x0; x <= x1; x++) {
                float X = (x + .5f) / kx - p[0], Y = (y + .5f) / ky - p[1], t = sat((X * dx + Y * dy) * in), r2 = sq(X - dx * t) + sq(Y - dy * t);
                if (r2 > reach * reach)
                    continue;
                float l = lit * (expf(-r2 / sq(core * (.6f + .5f * lit))) + .26f * expf(-r2 * 1.6f / sq(halo)));
                katana_Glow *g = katana_glow + y * w + x;
                int c = (int)(sat(l) * 255);
                if (c > g->cut)
                    g->cut = c, g->hot = (int)(hot * 255);
            }
    }
}

static void katana_steel(float s, float v, V3 n, float x, float y, float *o) {
    float px = 1 / (L * .93f), wide = katana_wide(s), base = katana_full(.7f), de = (1 - v) * wide / base, dm = v * wide / base, dr = (v - RIDGE) * wide, l, tilt = katana_tilt;
    if (v < RIDGE) {
        float q = v / RIDGE;
        l = (.045f + .16f * q * q) * katana_clamp(1 + 1.9f * tilt, .5f, 2.4f);
    } else {
        float q = (v - RIDGE) / (1 - RIDGE);
        l = (.52f - .44f * sat(q * 1.9f)) * katana_clamp(1 - 1.1f * tilt, .45f, 1.7f);
    }
    float ph = s * katana_waves, h = .262f + .105f * sinf(ph) + .035f * sinf(ph * 2.31f + 1.3f), mist = step3(h + .055f, h - .02f, de);
    if (s < YOKOTE) {
        l = mixf(l, v < RIDGE ? .30f : .58f, .7f);
        h = .22f, mist = step3(h + .05f, h - .03f, de);
    }
    l = mixf(l, .86f, mist);
    l += .26f * katana_bell((de - h) / .055f) * (v > RIDGE);
    l += .50f * katana_bell(dr / (1.5f * px)) * (s > .008f);
    l += .75f * katana_bell((s - YOKOTE) / (1.7f * px)) * (v > RIDGE * .9f);
    l += .45f * katana_bell(de * base / (1.8f * px));
    float a = s - katana_streak - (v - .5f) * .035f, b = a + .43f, flare = katana_bell(a / .030f) + .40f * katana_bell(a / .105f) + .35f * katana_bell(b / .028f) + .14f * katana_bell(b / .09f);
    l += flare * (v < RIDGE ? .72f : .80f);
    float r2 = (sq(x - mx) + sq(y - my)) / sq(PH), lamp = expf(-r2 * 420) * .75f + .30f * expf(-r2 * 60);
    float edge = 1 - sat(n.z);
    l += .5f * edge * edge;
    float r = l * (.80f + .18f * sat(l)) + lamp * .62f, g = l * (.87f + .11f * sat(l)) + lamp * .84f, d = l * 1.04f + .03f + lamp * 1.05f;
    float rim = katana_bell(dm * base / (3.1f * px));
    o[0] = mixf(r, 1.1f, rim), o[1] = mixf(g, .36f, rim), o[2] = mixf(d, .43f, rim);
}
static void katana_light(const katana_G *k, float x, float y, float *o) {
    static const V3 key = {-.40f, .72f, .567f}, half = {-.226f, .407f, .885f}, fill = {.55f, -.30f, .78f};
    float u = k->u / 65535.f, v = k->v / 65535.f;
    V3 n = {k->x / 32000.f, k->y / 32000.f, 0};
    n.z = sqrtf(fmaxf(0, 1 - n.x * n.x - n.y * n.y));
    if (k->mat == KATANA_STEEL) {
        katana_steel(u, v, n, x, y, o);
        return;
    }
    if (k->mat == KATANA_SPINE) {
        float l = .16f + .5f * sat(n.y) + .3f * sq(1 - sat(n.z));
        o[0] = l + .62f, o[1] = l * .8f + .16f, o[2] = l * .95f + .23f;
        return;
    }
    V3 p = {(mx - x) / L, (y - my) / L, .12f};
    float r2 = DOT(p, p), near = 1 / (1 + r2 * 26), kd = sat(DOT(n, key)), fd = sat(DOT(n, fill)), sp = sat(DOT(n, half)), pd = near * sat(DOT(n, UNIT(p))), rim = sq(1 - n.z);
    float s8 = sq(sq(sq(sp))), s32 = sq(sq(s8)), sky = .30f + .16f * n.y;
    float day = sky + .95f * kd + .30f * fd + .9f * pd, top = rim * sat(n.y * .9f + .35f), c[3] = {.5f, .5f, .5f}, gloss = .2f;
    if (k->mat == KATANA_BRASS) {
        float groove = u > .3f && u < .8f ? .5f + .5f * sinf(v * tau * 2 + u * 9) : .5f;
        c[0] = .46f, c[1] = .33f, c[2] = .15f, gloss = .60f, day *= .82f + .3f * groove;
    } else if (k->mat == KATANA_GOLD)
        c[0] = 1.0f, c[1] = .70f, c[2] = .24f, gloss = .9f, day = day * .95f + .28f;
    else if (k->mat == KATANA_IRON) {
        c[0] = .13f, c[1] = .15f, c[2] = .24f, gloss = .25f;
        if (u > .935f)
            c[0] = 1.0f, c[1] = .70f, c[2] = .24f;
        day *= 1.15f;
    } else if (k->mat == KATANA_CAP) {
        float line = u > .72f || u < .12f;
        c[0] = mixf(.17f, .90f, line), c[1] = mixf(.17f, .62f, line), c[2] = mixf(.22f, .24f, line), gloss = .6f;
    } else if (k->mat == KATANA_WRAP) {
        float a = sinf(v * tau), q = u * katana_rings, i = floorf(q), f = q - i - .5f, m = fabsf(f) * 2 + fabsf(a) * .92f, hole = step3(.74f, .62f, m);
        float weave = .5f + .5f * sinf((fabsf(f) * 2 - fabsf(a) * .92f) * 9), knot = katana_bell((.5f - fabsf(f)) / .16f) * katana_bell(a / .36f);
        float band = .15f + .085f * weave + .10f * knot + .06f * katana_bell((m - .98f) / .16f);
        float skin = 1.02f - .18f * step3(.30f, .62f, m);
        c[0] = mixf(band * .85f, skin * 1.0f, hole), c[1] = mixf(band * 1.02f, skin * .93f, hole), c[2] = mixf(band * 1.65f, skin * .80f, hole);
        gloss = mixf(.16f, .10f, hole), day = day * .8f + .22f * hole;
    } else if (k->mat == KATANA_SILK)
        c[0] = .95f, c[1] = .10f, c[2] = .17f, gloss = .30f, day = day * 1.1f + .12f;
    else if (k->mat == KATANA_BAND)
        c[0] = 1.0f, c[1] = .70f, c[2] = .26f, gloss = .5f, day += .15f;
    else {
        float strand = .5f + .5f * cosf(v * tau * 3);
        c[0] = .92f, c[1] = .085f, c[2] = .15f, gloss = .22f, day = (day * 1.0f + .15f) * (.62f + .55f * strand) * (1.08f - .25f * u);
    }
    float g = gloss * (.55f * s8 + .75f * s32 + .5f * near * sq(sq(sat(DOT(n, UNIT((V3){p.x, p.y, p.z + .3f}))))));
    o[0] = c[0] * day + g + top * .72f, o[1] = c[1] * day + g * .9f + top * .24f, o[2] = c[2] * day + g * .85f + top * .29f;
}

static void katana_night(void) {
    float side = PW / (float)PH;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = ((i + .5f) * CW - PW * .5f) / PH, y = ((j + .5f) * CH - PH * .47f) / PH, r = hypotf(x, y), moon = step3(.350f, .318f, r);
            float q = fbm(x * 1.5f + 9, y * 2.6f + 4), sea = fbm(x * 4.2f + 31, y * 4.2f + 17), mist = expf(-(sq(x / side * 1.9f) + sq((y - .06f) * 2.1f)) * 1.5f) * (.55f + .9f * q);
            float glow = expf(-fmaxf(0, r - .335f) * 7.5f) * (1 - moon), face = moon * (.72f + .22f * sat((r / .335f)) + .30f * (sea - .5f)) * (1 - .30f * sat(y / .33f));
            float l = .015f + .060f * mist + .075f * glow + .160f * face, v = 1 - .5f * sat(sq(x / side * 1.7f) + sq(y * 1.35f)), top = step3(0, .10f, (j + .5f) * CH / PH);
            l *= v * (.6f + .4f * top);
            field[0][k] = l * .74f + .003f * face, field[1][k] = l * .80f, field[2][k] = l * 1.55f + .006f;
        }
}
static void katana_ground(int i, int j, int k, float r, float g, float b) {
    float l = r * .3f + g * .5f + b * .2f, d = .55f + 17 * l + 1.5f * (grain[k] - .5f), w = (grain[(k * 7 + 13) % (GW * GH)] - .5f) * .012f;
    int q = d < 1.35f ? 1 : 3;
    float up = .30f / katana_ink[q][SS];
    cell(i, j, katana_set[q], r * up + w, g * up + w, b * up + w);
}
static void katana_paint(void);
static void katana(bool first) {
    float dt = lg_clock(first);
    if (first) {
        L = fminf(PW * .50f, PH * .90f), F = katana_clamp(33 / (.043f * L), 1, 1.5f);
        katana_rings = roundf(katana_clamp(.223f * L * .94f / 40, 3, 8)), katana_waves = tau * fminf(12, .70f * L / 62);
        size_t n = (size_t)GW * GH * SS;
        free(katana_g), free(katana_glow);
        katana_g = malloc(n * sizeof *katana_g), katana_glow = calloc(n, sizeof *katana_glow);
        if (!katana_g || !katana_glow)
            exit(1);
        for (size_t k = 0; k < n; k++)
            katana_g[k].z = -1e9f;
        katana_box[0] = katana_lit[0] = GW, katana_box[1] = katana_lit[1] = GH, katana_box[2] = katana_box[3] = katana_lit[2] = katana_lit[3] = -1;
        for (int k = 0; k < (int)sizeof katana_set - 1; k++) {
            float *t = katana_ink[k], all = 0;
            for (int z = 0; z < SS; z++) {
                float sum = 0, x0 = z % SX * CW / (float)SX, x1 = x0 + CW / (float)SX;
                for (int y = 0; y < 2; y++)
                    for (int x = 0; x < CW; x++)
                        sum += font[katana_set[k] - 32][z / SX * 2 + y][x] * fmaxf(0, fminf(x1, x + 1) - fmaxf(x0, x));
                t[z] = .172f + .828f * sum / (2 * 255.f * CW / SX), all += t[z] / SS;
            }
            t[SS] = all, t[SS + 1] = 0;
            for (int z = 0; z < SS; z++)
                t[SS + 1] += t[z] * t[z];
        }
        katana_build(), katana_night();
        memset(&katana_s, 0, sizeof katana_s);
        katana_s.act = -1, katana_s.side = mx > PW * .455f ? 1 : -1, katana_s.quiet = 9, katana_s.px = mx, katana_s.py = my;
        katana_step(.0167f);
    } else {
        float d = hypotf(mx - katana_s.px, my - katana_s.py);
        if (dt > 1e-5f)
            katana_shake(dt);
        if (d > .02f || katana_s.act >= 0)
            katana_s.still = false;
        if (d > .6f)
            katana_s.quiet = 0;
        katana_s.px = mx, katana_s.py = my;
        if (katana_s.still && katana_seen)
            return;
        for (float left = dt; left > 1e-5f && !katana_s.still; left -= .0125f)
            katana_step(fminf(left, .0125f));
    }
    katana_seen = katana_s.still;
    katana_paint();
}
static void katana_paint(void) {
    static const unsigned char ramp[] = {1, 3, 4, 12, 13, 22, 23, 24, 27};
    const int wide = GW * SX;
    for (int j = katana_box[1] * SY; j < (katana_box[3] + 1) * SY; j++)
        for (int i = katana_box[0] * SX; i < (katana_box[2] + 1) * SX; i++)
            katana_g[j * wide + i].z = -1e9f;
    for (int j = katana_lit[1] * SY; j < (katana_lit[3] + 1) * SY; j++)
        memset(katana_glow + j * wide + katana_lit[0] * SX, 0, (size_t)(katana_lit[2] + 1 - katana_lit[0]) * SX * sizeof *katana_glow);
    katana_box[0] = katana_lit[0] = GW, katana_box[1] = katana_lit[1] = GH, katana_box[2] = katana_box[3] = katana_lit[2] = katana_lit[3] = -1;
    const katana_Pose *p = &katana_now;
    float face = p->f.z < 0 ? -1 : 1;
    katana_tilt = katana_clamp(p->f.y * face * 1.1f + p->w.z * .5f, -.9f, .9f);
    katana_streak = .36f + .27f * sinf((mx * .9f + my * .7f) / PW * 15) + 1.05f * katana_tilt;
    katana_draw(), katana_slash();

    const int *a = katana_box, *b = katana_lit, x0 = MIN(a[0], b[0]), y0 = MIN(a[1], b[1]), x1 = MAX(a[2], b[2]), y1 = MAX(a[3], b[3]);
    bool allow[sizeof katana_set];
    float slope = atanf(p->d.y / (fabsf(p->d.x) < 1e-3f ? 1e-3f : p->d.x)) * 57.3f;
    for (int q = 0; q < (int)sizeof katana_set; q++) {
        char c = katana_set[q];
        allow[q] = c == '/' ? slope > 25 && slope < 82 : c == '\\' ? slope < -25 && slope > -82 : c == '|' || c == '!' || c == '(' || c == ')' ? fabsf(slope) > 58 : c == '-' || c == '~' || c == '=' ? fabsf(slope) < 32 : c != '<' && c != '>';
    }
    float lamp = 1 / sq(PH * .050f), shine[2][3], ray = 1 / sq(PH * .030f);
    for (int k = 0; k < 2; k++) {
        float t = katana_streak - .43f * k, in = step3(-.02f, .05f, t) * step3(.71f, .62f, t);
        katana_Out o = katana_out(p, (V3){-t, katana_mid(t), 0}, (V3){0}, 0, 0);
        shine[k][0] = o.x, shine[k][1] = o.y, shine[k][2] = in * (k ? .05f : .10f);
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, r2 = (sq(x - mx) + sq(y - my)) * lamp, orb = r2 < 9 ? expf(-r2) * .085f + .035f * sq(sat(1 - r2 / 9)) : 0;
            for (int q = 0; q < 2; q++) {
                float d2 = (sq(x - shine[q][0]) + sq(y - shine[q][1])) * ray;
                if (d2 < 12)
                    orb += shine[q][2] * expf(-d2 * .55f) * (1 - d2 / 12);
            }
            float R = field[0][k] + orb * .55f, G = field[1][k] + orb * .80f, B = field[2][k] + orb * 1.15f, s[SS][3], lum[SS], C[3] = {0}, mean = 0, high = 0, low = 9;
            int solid = 0, lights = 0, skin = 0;
            bool in = i >= x0 && i <= x1 && j >= y0 && j <= y1;
            for (int z = 0; in && z < SS; z++) {
                int e = (j * SY + z / SX) * wide + i * SX + z % SX;
                solid += katana_g[e].z > -1e8f, lights += katana_glow[e].arc > 2 || katana_glow[e].cut > 2;
            }
            if (!solid && !lights) {
                katana_ground(i, j, k, R, G, B);
                continue;
            }
            for (int z = 0; z < SS; z++) {
                int e = (j * SY + z / SX) * wide + i * SX + z % SX;
                const katana_G *g = katana_g + e;
                const katana_Glow *w = katana_glow + e;
                s[z][0] = R, s[z][1] = G, s[z][2] = B;
                if (g->z > -1e8f)
                    katana_light(g, (i + (z % SX + .5f) / SX) * CW, (j + (z / SX + .5f) / SY) * CH, s[z]), skin += g->mat <= KATANA_SPINE || g->mat == KATANA_WRAP;
                if (w->arc | w->cut) {
                    float v = w->arc / 255.f, c = w->cut / 255.f, hot = w->hot / 255.f;
                    if (g->z > -1e8f)
                        v *= .4f;
                    s[z][0] += v * .86f + c * 1.6f, s[z][1] += v * .90f + c * mixf(.36f, 1.55f, hot), s[z][2] += v * 1.05f + c * mixf(.40f, 1.6f, hot);
                }
                for (int q = 0; q < 3; q++)
                    s[z][q] = fminf(s[z][q], 1.35f), C[q] += s[z][q] / SS;
                lum[z] = s[z][0] * .34f + s[z][1] * .48f + s[z][2] * .18f, mean += lum[z] / SS, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
            }
            bool even = solid == SS, flat = high - low < (even ? .42f : .55f) * mean + .02f;
            float want = flat || even ? .215f + .265f * powf(sat(mean * 1.12f), .62f) : .195f + .27f * powf(sat(mean * 1.1f), .60f), best = 1e9f, most = 1.02f * mean / (fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f);
            int pick = 1;
            if (flat) {
                want += .020f * (grain[k] - .5f);
                for (int q = 0; q < (int)sizeof ramp; q++)
                    if (fabsf(katana_ink[ramp[q]][SS] - want) < best)
                        best = fabsf(katana_ink[ramp[q]][SS] - want), pick = ramp[q];
            }
            for (int q = even ? 11 : 1; !flat && q < (int)sizeof katana_set - 1; q++) {
                if ((even && q > 13 && q < 22) || (skin && !allow[q]))
                    continue;
                const float *ink = katana_ink[q];
                float d = 0, e = 0;
                for (int z = 0; z < SS; z++)
                    d += lum[z] * ink[z];
                float l = fminf(d / ink[SS + 1], most);
                for (int z = 0; z < SS; z++)
                    e += sq(lum[z] - l * ink[z]);
                e = e / (SS * mean * mean + 1e-5f) + (even ? 14.f : 4.5f) * sq(ink[SS] - want);
                e += .030f * rand1((uint32_t)k * 31 + q);
                if (e < best)
                    best = e, pick = q;
            }
            float up = .60f / katana_ink[pick][SS] * (lights ? 1 : .70f + .30f * step3(0, 9, solid));
            R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, katana_set[pick], R, G, B);
        }
}
#undef SX
#undef SY
#undef SS
#undef NV
#undef NT
#undef NC
#undef CUTN
#undef L
#undef F
#undef DOT
#undef UNIT
#undef CROSS
#undef YOKOTE
#undef RIDGE
#undef SETTLE
#undef CORD
