#define DIRS 32
#define NS 15
#define NT 8
#define HX 300
#define HY 280
#define HQ 2.6f
#define HX0 -340.f
#define HY0 300.f
#define FAR 1000.f
#define MID 420.f
#define EYEZ 212.f
#define YAW .16f
#define sleeper_at sleeper_q.at
#define HOMEX 138.f
#define HOMEY 384.f
typedef struct {
    float x, y, z, nx, ny, nz, alb, mist, ao, rim, far, warm, field;
    unsigned char h[DIRS];
    signed char kind;
} sleeper_S;
static sleeper_S *sleeper_s;
static float *sleeper_lit, *sleeper_grid, sleeper_f, sleeper_cx, sleeper_hy, sleeper_u;
typedef struct {
    int k;
    float u, v, side;
} sleeper_Lid;
typedef struct {
    float at[2], v[2], goal[2], was[2], calm, act;
    float last[2], home[2], way[2], turn[3], slow, path, wide, wait;
    bool done;
} sleeper_State;
static sleeper_State sleeper_q;
static sleeper_Lid *sleeper_lid;
static int sleeper_lids;
static bool sleeper_awake;
static float sleeper_home, *sleeper_glow;
static unsigned char *sleeper_hor;
static int sleeper_w, sleeper_h;
static const char sleeper_set[] = " .:-=+*#%&$'`,;\"~^/\\|", sleeper_even[] = " .`',:;\"+*%$#&8";
static float sleeper_tint[257][3], sleeper_ink[sizeof sleeper_set][7], sleeper_ramp[sizeof sleeper_even], sleeper_sun[8];
static unsigned char sleeper_pick[256];

static float sleeper_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 sleeper_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(sleeper_dot(a, a) + 1e-12f)); }
static float sleeper_bump(float u) { return fabsf(u) < 1 ? sq(1 - u * u) : 0; }
static float sleeper_gauss(float x, float y) { return expf(-(x * x + y * y)); }
static float sleeper_curve(const float *k, const float *v, int n, int step, float x) {
    int i = 0;
    if (x <= k[0])
        return v[0];
    if (x >= k[n - 1])
        return v[(n - 1) * step];
    while (i < n - 2 && k[i + 1] < x)
        i++;
    float h = k[i + 1] - k[i], t = (x - k[i]) / h, a = v[i * step], b = v[(i + 1) * step];
    float s = (b - a) / h, sl = i ? (a - v[(i - 1) * step]) / (k[i] - k[i - 1]) : s, sr = i < n - 2 ? (v[(i + 2) * step] - b) / (k[i + 2] - k[i + 1]) : s;
    float ta = (sl + s) * .5f * h, tb = (sr + s) * .5f * h, t2 = t * t, t3 = t2 * t;
    return a * (2 * t3 - 3 * t2 + 1) + ta * (t3 - 2 * t2 + t) + b * (3 * t2 - 2 * t3) + tb * (t3 - t2);
}
static float sleeper_face(float s, float t) {
    static const float ks[NS] = {-54, -46, -28, 0, 25, 50, 72, 95, 118, 145, 170, 186, 196, 207, 250}, kt[NT] = {0, 15, 30, 42, 52, 60, 67, 74};
    static const float d[NS][NT] = {
        {-104, -105, -108, -112, -118, -124, -130, -138}, {-66, -67, -72, -81, -92, -104, -114, -126},   {-34, -35, -41, -50, -62, -76, -92, -112},
        {-10, -11.5f, -17, -26, -37, -50, -68, -92},      {0, -1.5f, -6.5f, -13.5f, -23, -36, -53, -78}, {3, 1.5f, -2.5f, -8, -17, -30, -48, -72},
        {-3, -3.5f, -6, -9.5f, -17, -31, -49, -72},       {-4, -4.5f, -7, -10, -16.5f, -29, -46, -69},   {-2, -4, -10, -15, -23, -35, -52, -75},
        {2, -1, -9.5f, -18, -29, -42, -59, -81},          {0, -3, -13, -24, -37, -52, -69, -91},         {-6, -10, -22, -35, -49, -63, -81, -101},
        {-25, -29, -40, -51, -62, -75, -91, -109},        {-49, -51, -57, -64, -74, -86, -99, -116},     {-58, -59, -63, -69, -78, -89, -102, -120}};
    static const float ns[] = {66, 74, 82, 91, 100, 107, 113, 117.5f, 121, 124.5f, 128}, nh[] = {0, 1.6f, 5.2f, 10.4f, 15.6f, 19.6f, 21.2f, 19.2f, 12.5f, 4, 0}, nw[] = {9, 9, 10, 11, 12.5f, 14.5f, 16.5f, 16.5f, 14, 11, 9};
    float a = fabsf(t), row[NS], u, v, z;
    for (int k = 0; k < NS; k++)
        row[k] = sleeper_curve(kt, d[k], NT, 1, a) - fmaxf(0, a - 74) * 3;
    z = sleeper_curve(ks, row, NS, 1, s);
    if (s < -54)
        z -= (-54 - s) * 4;
    if (s < -20 || s > 205 || a > 75)
        return z;
    z += 3.6f * sleeper_gauss((s - 58 + .012f * sq(a - 28)) / 7, (a - 27) / 19) * step3(4, 14, a) + 1.5f * sleeper_gauss((s - 57) / 9, a / 14);
    z -= 8.0f * sleeper_gauss((s - 73.0f) / 10.5f, (a - 30) / 18) + 2.5f * sleeper_gauss((s - 77) / 7, (a - 13.5f) / 5.5f);
    u = s - 78, v = a - 31;
    float r2 = sq(u) + sq(v * .80f), ball = -28.6f + sqrtf(fmaxf(0, 330 - r2));
    if (r2 < 320)
        z = smax(z, ball, 6);
    float lash = 85.5f - .021f * v * v - .03f * v, in = step3(21, 14, fabsf(v));
    z -= 1.9f * expf(-sq((s - lash - .5f) / 1.5f)) * in;
    z -= .9f * expf(-sq((s - 69.5f - .008f * v * v) / 2.2f)) * step3(21, 12, fabsf(v));
    z -= .9f * expf(-sq((s - 96 + .014f * v * v) / 4)) * step3(20, 8, fabsf(v));
    float h = sleeper_curve(ns, nh, 11, 1, s), w = sleeper_curve(ns, nw, 11, 1, s);
    float q = a / w, nose = h * (q < 1 ? sq(1 - q * q) * (1 + .9f * q * q) : 0);
    float wing = 9.5f * sleeper_bump(hypotf((s - 114.5f) / 9, (a - 13.5f) / 7.5f));
    z += smax(nose, wing, 3);
    z -= 5.0f * sleeper_gauss((s - 121) / 2.4f, (a - 7.5f) / 3.4f);
    z -= 1.8f * expf(-sq((s - 113 - .8f * (a - 21)) / 3)) * step3(17, 20, a) * step3(34, 25, a);
    z -= 1.3f * sleeper_gauss((s - 130) / 6, a / 2.8f) - .7f * sleeper_gauss((s - 131) / 6, (a - 6) / 2.6f);
    float m = a / 26, c = m < 1 ? sqrtf(1 - m * m) : 0, line = 145.5f - 2.2f * m * m + .7f * cosf(a * .42f) * (1 - m) * (m < 1);
    z += c * (6.2f * sleeper_bump((s - line + 4.0f) / 6.0f) * (1 - .12f * sleeper_gauss(a / 3, 0)) + 7.2f * sq(c) * sleeper_bump((s - line - 5.2f) / 6.6f));
    z -= 3.0f * expf(-sq((s - line) / 1.3f)) * step3(1.12f, .9f, m);
    z -= 2.0f * sleeper_gauss((s - 143) / 4, (a - 29) / 3.5f);
    z -= 3.6f * sleeper_gauss((s - 160.5f) / 4.5f, a / 17);
    z += 4.2f * sleeper_gauss((s - 175) / 9, a / 15);
    return z;
}
static float sleeper_tree(float x, float y, float want, float tall, float *id) {
    const float q = 4.3f;
    int i = (int)floorf(x / q), j = (int)floorf(y / q);
    float best = 0;
    for (int b = -1; b < 2; b++)
        for (int a = -1; a < 2; a++) {
            uint32_t n = (uint32_t)(i + a) * 73856093u ^ (uint32_t)(j + b) * 19349663u;
            float g = rand1(n), px = (i + a + .5f + .7f * (rand1(n + 1) - .5f)) * q, py = (j + b + .5f + .7f * (rand1(n + 2) - .5f)) * q;
            if (g > want)
                continue;
            float r = q * (.52f + .22f * rand1(n + 3)), e = (sq(x - px) + sq(y - py)) / (r * r), h = tall * (.7f + .5f * rand1(n + 4));
            if (e < 1 && h * sqrtf(1 - e) > best)
                best = h * sqrtf(1 - e), *id = rand1(n + 5);
        }
    return best;
}
static void sleeper_st(float x, float y, float *s, float *t) {
    const float c = cosf(YAW), n = sinf(YAW);
    y -= MID;
    *s = 78 + x * c + y * n, *t = x * n - y * c;
}
static float sleeper_way(float x, float y) {
    float a = y < HOMEY ? HOMEX - 1 - 62 * step3(HOMEY + 6, 322, y) + 9 * sinf((HOMEY - y) * .11f) : HOMEX + 10 + 34 * sinf((y - HOMEY) * .021f) + .10f * (y - HOMEY);
    float e = .5f, b = y < HOMEY ? HOMEX - 1 - 62 * step3(HOMEY + 6, 322, y - e) + 9 * sinf((HOMEY - y + e) * .11f) : HOMEX + 10 + 34 * sinf((y + e - HOMEY) * .021f) + .10f * (y + e - HOMEY);
    return fabsf(y - HOMEY) < 5 ? 99 : fabsf(x - a) / sqrtf(1 + sq((b - a) / e));
}
static float sleeper_land(float x, float y, float *tree, float *id) {
    float s, t, wood = 0;
    sleeper_st(x, y, &s, &t);
    float big = noise(x * .0085f + 7.3f, y * .0085f + 3.1f), small = noise(x * .024f + 31, y * .024f + 12), g = -62 + 18 * step3(20, 75, t) * step3(150, 60, t) + 20 * (big - .5f) + 7 * (small - .5f);
    g += 76 * sleeper_gauss((s - 306) / 58, (t + 6) / 90) + 26 * sleeper_gauss((s - 268) / 32, (t - 84) / 40) + 12 * sleeper_gauss((s - 225) / 34, (t + 12) / 34);
    float away = fmaxf(0, y - 575);
    g += 30 * sleeper_bump((y - 575 - 28 * sinf(x * .011f + 2.2f)) / 62) * step3(.35f, .75f, noise(x * .010f + 3, 5)) + (30 + 26 * sinf(x * .0058f + 3.6f)) * sleeper_bump((y - 700 - 22 * sinf(x * .009f)) / 85) + (74 + 66 * noise(x * .0062f + 17.4f, 3) + 20 * noise(x * .024f + 5, 8)) * sleeper_bump((y - 880) / 80) - .0021f * away * away;
    float f = sleeper_face(s, t), calm = sleeper_gauss((s - 78) / 17, (fabsf(t) - 30) / 22) + sleeper_gauss((s - 146) / 16, t / 32) + .8f * sleeper_gauss((s - 112) / 14, t / 22);
    float w = y + .8f * f;
    f += fmaxf(0, 1 - calm) * (4.4f * (noise(x * .055f + 9, w * .055f + 70) - .5f) + 1.3f * (noise(x * .17f + 90, w * .17f + 27) - .5f));
    float z = smax(g + 1.6f * (noise(x * .11f + 60, y * .11f + 17) - .5f), f, 24);
    if (tree) {
        sleeper_home = sleeper_home < -900 ? z : sleeper_home;
        float edge = noise(x * .06f + 40, y * .06f + 3) - .5f, line = 2 + .011f * t * t + 58 * step3(52, 76, t) + 1.6f * fmaxf(0, t - 72) + 44 * edge + 7 * (noise(x * .16f + 5, y * .16f + 9) - .5f);
        wood = step3(-5, 13, line - s) * step3(-92, -60, s + 30 * edge) * step3(-105, -78, t);
        wood *= .30f + 1.1f * step3(.24f, .44f, noise(x * .045f + 11, y * .045f + 23));
        float copse = -step3(60, 40, hypotf(x - HOMEX, y - HOMEY)) + noise(x * .019f + 77, y * .024f + 5);
        wood = fmaxf(wood, .85f * step3(.66f, .76f, copse) * step3(34, 60, hypotf(fmaxf(0, fabsf(s - 90) - 80), t) * (fabsf(s - 90) < 110 && fabsf(t) < 62 ? 0 : 1)));
        wood = fmaxf(wood, .012f * step3(14, 26, hypotf(s - 78, fabsf(t) - 30)) * step3(24, 34, hypotf(s - 146, t)) * step3(12, 24, hypotf((s - 105) * .6f, t)));
        float home = hypotf(x - HOMEX, y - HOMEY), way = sleeper_way(x, y);
        wood *= step3(13, 20, home) * step3(3, 5, way);
        *tree = sleeper_tree(x, y, wood, 6, id);
        z -= .5f * step3(2.2f, 1.0f, way);
        if (home < 24)
            z = mixf(sleeper_home, z, step3(9, 24, home));
        float hx = fabsf(x - HOMEX), hy = fabsf(y - HOMEY);
        if (hx < 8.2f && hy < 6.2f)
            *tree = hx > 6.8f && fmaxf(hx - 7.4f, 0) > 0 ? 0 : 15.5f - 1.25f * hx, *id = 9;
        if (fabsf(x - HOMEX - 4) < 1.2f && fabsf(y - HOMEY - 2) < 1.2f)
            *tree = 17, *id = 9;
        if (s > 60 && s < 100) {
            for (int k = 0; k < 11; k++) {
                float v = -18.5f + 3.7f * k, u = s - 85.7f + .021f * v * v + .03f * v, w1 = 1 - (sq((fabsf(t) - 31 - v) / .95f) + sq((u - 1.0f) / 1.9f));
                if (w1 > 0 && (.7f + 1.3f * rand1(k + 3)) * sqrtf(w1) > *tree)
                    *tree = (.7f + 1.3f * rand1(k + 3)) * sqrtf(w1), *id = 3;
            }
        }
        z += *tree;
    }
    return z;
}
static void sleeper_build(void) {
    float home_t, home_i;
    sleeper_home = -999, sleeper_land(HOMEX, HOMEY - 3, &home_t, &home_i);
    for (int j = 0; j < HY; j++)
        for (int i = 0; i < HX; i++) {
            float tr, id;
            sleeper_grid[j * HX + i] = sleeper_land(HX0 + i * HQ, HY0 + j * HQ, &tr, &id);
        }
    for (int a = 0; a < DIRS; a++) {
        float dx = cosf(a * tau / DIRS), dy = sinf(a * tau / DIRS);
        for (int j = 0, k = 0; j < HY; j++)
            for (int i = 0; i < HX; i++, k++) {
                float top = 0, z0 = sleeper_grid[k] + .6f;
                for (float r = 1.5f; r < 110; r = r * 1.13f + .5f) {
                    float x = i + dx * r, y = j + dy * r;
                    if (x < 0 || y < 0 || x > HX - 1.01f || y > HY - 1.01f)
                        break;
                    int u = x, v = y;
                    float p = x - u, q = y - v;
                    const float *g = sleeper_grid + v * HX + u;
                    float z = (g[0] * (1 - p) + g[1] * p) * (1 - q) + (g[HX] * (1 - p) + g[HX + 1] * p) * q;
                    top = fmaxf(top, (z - z0) / r);
                }
                top /= HQ;
                sleeper_hor[(size_t)k * DIRS + a] = 255 * top / sqrtf(1 + top * top);
            }
    }
}
static void sleeper_view(void) {
    int w = sleeper_w, h = sleeper_h;
    for (int k = 0; k < w * h; k++)
        sleeper_s[k].kind = -1;
    for (int c = 0; c < w; c++) {
        float slope = ((c + .5f) * CW * .5f - sleeper_cx) / sleeper_f, y0 = fmaxf(60, fminf(250, sleeper_f * (EYEZ - 70) / (PH - sleeper_hy))), r0 = 1e6f, z0 = 0;
        int row = h - 1;
        for (float y = y0 + 4; y < FAR && row >= 0; y += .75f * sq(y / MID)) {
            float tr = 0, id = 0, z = sleeper_land(y * slope, y, &tr, &id), r = (sleeper_hy + sleeper_f * (EYEZ - z) / y) / (CH / 3.f) - .5f;
            while (row >= 0 && row >= r) {
                float a = r0 > r ? sat((r0 - row) / (r0 - r)) : 1;
                sleeper_S *s = &sleeper_s[row * w + c];
                s->y = mixf(y0, y, a), s->x = s->y * slope, s->z = mixf(z0, z, a), s->kind = tr > .6f ? id > 8 ? 2 : 1 : 0;
                float w0 = .5f * s->y / MID, t1, i1, zx = sleeper_land(s->x + w0, s->y, &t1, &i1) - sleeper_land(s->x - w0, s->y, &t1, &i1), zy = sleeper_land(s->x, s->y + w0, &t1, &i1) - sleeper_land(s->x, s->y - w0, &t1, &i1);
                V3 n = sleeper_unit((V3){-zx, -zy, 2 * w0});
                s->nx = n.x, s->ny = n.y, s->nz = n.z;
                float st, tt, patch = fbm(s->x * .017f + 5, s->y * .017f + 60), blade = noise(s->x * 1.1f + 300, (s->y + s->z) * .7f + 200), tuft = noise(s->x * .36f + 50, (s->y + s->z) * .36f + 80), l = .42f + .74f * patch + .13f * (blade - .5f) + .20f * (tuft - .5f);
                sleeper_st(s->x, s->y, &st, &tt);
                s->nx += .10f * (blade - .5f), s->ny += .15f * (tuft - .5f);
                float way = sleeper_way(s->x, s->y), hx = s->x - HOMEX, hy = s->y - HOMEY, hd = hypotf(hx, hy + 5);
                if (!s->kind)
                    l = mixf(l, .98f, step3(2.0f, 1.0f, way) * .75f);
                if (s->kind == 1)
                    l = id > 2 ? .66f : .30f + .24f * id;
                if (s->kind == 2)
                    l = hy < -5.6f && fabsf(hx) < 6.6f && s->z - sleeper_home < 14.0f - 1.25f * fabsf(hx) ? .62f : .85f;
                s->alb = l;
                patch = .55f * noise((s->x * .82f + s->y * .57f) * .011f + 3, (s->y * .82f - s->x * .57f) * .030f + 50) + .45f * noise(s->x * .034f + 8, (s->y + .5f * s->z) * .038f + 20);
                s->field = s->kind == 2 ? 1 : (s->kind ? 1.05f : 1) * mixf(.50f, 1.10f, step3(.40f, .54f, patch));
                s->warm = s->kind != 2 && hy < -3.5f ? .55f / (1 + sq(hd / 6)) * step3(0, 5, -hy - 1.5f + .5f * (5 - fabsf(hx))) : 0;
                V3 e = sleeper_unit((V3){-s->x, -s->y, EYEZ - s->z});
                s->rim = sat(1 - sleeper_dot(e, n)), s->rim *= s->rim * s->rim * .7f;
                if (row < h - 1 && s[w].kind >= 0 && s->y - s[w].y > .034f * s->y && !s[w].kind)
                    s[w].rim += 2.2f;
                s->far = step3(520, 860, s->y) * .72f + .20f * step3(780, 830, s->y);
                s->mist = sat(step3(-36, -58, s->z + .0021f * sq(fmaxf(0, s->y - 575)) - 16 * (fbm(s->x * .014f + 90, s->y * .022f + 31) - .5f)) * step3(0, 40, hypotf(hx, hy) - 10)) * (s->kind ? .45f : .85f);
                float gx = fminf(fmaxf((s->x - HX0) / HQ, 0), HX - 1.01f), gy = fminf(fmaxf((s->y - HY0) / HQ, 0), HY - 1.01f), open = 0;
                int u = gx, v = gy;
                gx -= u, gy -= v;
                const unsigned char *q = sleeper_hor + ((size_t)v * HX + u) * DIRS;
                for (int k = 0; k < DIRS; k++) {
                    float o = (q[k] * (1 - gx) + q[k + DIRS] * gx) * (1 - gy) + (q[k + HX * DIRS] * (1 - gx) + q[k + HX * DIRS + DIRS] * gx) * gy;
                    s->h[k] = o, open += 1 - o / 255;
                }
                s->ao = open / DIRS;
                row--;
            }
            y0 = y, r0 = r, z0 = z;
        }
    }
}
static float sleeper_open(float t) { return t < 0 ? 0 : step3(.12f, .66f, t) * step3(2.24f, 1.70f, t); }
static void sleeper_moon(void) {
    float u = sleeper_at[0], v = sleeper_at[1], line = .345f, *m = sleeper_sun;
    float sky = sat((line - v) / line), depth = 212000 * .001f * sleeper_f / fmaxf(1, v * PH - sleeper_hy);
    float x = u * PW * .5f / sleeper_f, low = sat((v - line) / (1 - line)), mid = 1 - step3(.15f, .75f, fabsf(u));
    float near = sat(low / .34f), y = mixf(720, fminf(depth, 720), near * (2 - near));
    m[0] = x * y * (1 + .9f * sat(sky / .35f) * (2 - sat(sky / .35f))), m[1] = y + 260 * sky, m[2] = 58 - 22 * step3(.45f, .9f, u) * step3(0, .2f, low) + 10 * step3(-.45f, -.9f, u) + 760 * sq(sky) + 120 * sky + 130 * mid * step3(.55f, 1, low);
    m[3] = sat(step3(.42f, .82f, sky) + mid * step3(.52f, .90f, low)) * (1 - .8f * sleeper_open(sleeper_q.act));
    m[4] = mixf(330, 1600, step3(0, .35f, sky)), m[5] = step3(.20f, .0f, low);
}
static inline float sleeper_turn(float y, float x) {
    float a = fabsf(x), b = fabsf(y), r = fminf(a, b) / (fmaxf(a, b) + 1e-9f), t = r * (.7853982f + .273f * (1 - r));
    t = b > a ? LG_PI * .5f - t : t, t = x < 0 ? LG_PI - t : t;
    return y < 0 ? -t : t;
}
static void sleeper_light(void) {
    const float *m = sleeper_sun, flat = m[3], reach = 1 / sq(m[4]), gain = mixf(1 / (1 + .75f * sleeper_gauss((m[0] - 10) / 110, (m[1] - 410) / 110)), 1.12f, flat);
    V3 f = sleeper_unit(add3(sleeper_unit((V3){m[0], m[1] - MID, m[2] + 20}), (V3){0, -.15f, .75f}, 1));
    for (int k = 0; k < sleeper_w * sleeper_h; k++) {
        const sleeper_S *s = sleeper_s + k;
        if (s->kind < 0)
            continue;
        V3 l = {m[0] - s->x, m[1] - s->y, m[2] - s->z};
        float d2 = sleeper_dot(l, l), in = 1 / sqrtf(d2), a = sleeper_turn(l.y, l.x) * (DIRS / tau) + DIRS;
        int i = a;
        a -= i;
        float hor = mixf(s->h[i & (DIRS - 1)], s->h[(i + 1) & (DIRS - 1)], a) * (1 / 255.f), high = l.z * in;
        float vis = sat((high - hor) * 8 + .35f), nl = fmaxf(0, (l.x * s->nx + l.y * s->ny + l.z * s->nz) * in), fall = gain / (1 + d2 * reach);
        vis = mixf(vis, 1, flat * .85f), nl = mixf(nl, .29f + .08f * nl, flat);
        float back = sat(l.y * in * 1.2f) * (1 - flat), fill = sat(.5f + .5f * (f.x * s->nx + f.y * s->ny + f.z * s->nz));
        float sun = ((.24f + .76f * vis) * nl * 1.75f + vis * s->rim * back * 2.2f) * fall, sky = (.05f + .28f * fill * fill * (1 + .15f * flat)) * mixf(s->ao, .9f, flat * .75f);
        float o = s->alb * mixf(1, s->field, flat) * (sun + sky), lit = fall * (.10f + (.24f + .42f * back) * (.35f + .65f * vis) * (1 - .6f * flat)) + .06f;
        o = mixf(o, lit, s->mist), o = mixf(o, .10f + .24f * fall, s->far);
        o = sat(1.60f * o / (o + .74f)), sleeper_lit[k] = o * (.52f + o * (1.44f - .96f * o));
    }
}
static float sleeper_lash(float v) { return 85.5f - 78 - .021f * v * v - .03f * v; }
static void sleeper_find(void) {
    sleeper_lids = 0;
    for (int k = 0; k < sleeper_w * sleeper_h; k++) {
        float s, t;
        if (sleeper_s[k].kind < 0)
            continue;
        sleeper_st(sleeper_s[k].x, sleeper_s[k].y, &s, &t);
        if (fabsf(s - 78) < 24 && fabsf(fabsf(t) - 31) < 24)
            sleeper_lid[sleeper_lids++] = (sleeper_Lid){k, s - 78, fabsf(t) - 31, t > 0 ? 1 : -1};
    }
}
static void sleeper_wake(float t) {
    float open = sleeper_open(t), wind = t * 330, fade = step3(0, .3f, t) * step3(2.3f, 1.3f, t);
    float dark = 1 - step3(.05f, .30f, t) * step3(2.36f, 2.10f, t);
    for (int k = 0; k < sleeper_w * sleeper_h; k++) {
        if (sleeper_s[k].kind < 0)
            continue;
        float d = hypotf(sleeper_s[k].x - 5, sleeper_s[k].y - 390) - wind;
        sleeper_glow[k] = sleeper_s[k].warm * dark;
        if (d > -70 && d < 30)
            sleeper_lit[k] = sat(sleeper_lit[k] + .15f * fade * sleeper_bump(d < 0 ? d / 70 : d / 30));
    }
    float ex = (mx - sleeper_cx - .012f * sleeper_f) / (PW * .5f), ey = (my / PH - .56f) * 2;
    V3 aim = {.02f + .25f * tanhf(1.6f * ex), .19f + .20f * tanhf(1.4f * ey), 0};
    aim.z = sqrtf(1 - aim.x * aim.x - aim.y * aim.y);
    V3 hot = sleeper_unit(add3(aim, (V3){-.20f, .10f, 0}, 1));
    for (int k = 0; k < sleeper_lids && open > .002f; k++) {
        const sleeper_Lid *q = sleeper_lid + k;
        float v = q->v, rest = sleeper_lash(v), low = mixf(rest, 8.8f - .023f * v * v, open), edge = mixf(rest, -8.6f + .010f * v * v, open), r2 = q->u * q->u + sq(v * .70f);
        float *o = sleeper_lit + q->k;
        if (fabsf(v) < 24 && q->u > edge && q->u < low) {
            float in = sat((q->u - edge) / .8f) * sat((low - q->u) / .8f), z = sqrtf(fmaxf(1, 330 - r2));
            V3 w = {q->u / 18.17f, q->side * v * .70f / 18.17f, z / 18.17f};
            float a = acosf(fminf(1, sleeper_dot(sleeper_unit(w), aim))), iris = step3(.45f, .40f, a), pupil = step3(.205f, .165f, a), ring = step3(.28f, .42f, a), shine = step3(.992f, .996f, sleeper_dot(sleeper_unit(w), hot));
            float shadow = .45f + .55f * step3(0, 6, q->u - edge), white = (1.06f - .34f * sq(v / 23)) * shadow, l = mixf(white, (.34f - .26f * ring) * shadow, iris);
            l = mixf(l, .02f, pupil), l = mixf(l, 1, shine);
            *o = mixf(*o, l, in), sleeper_glow[q->k] = in * iris * (1 - pupil) * (1 - shine) * (.50f - .36f * ring) * (.5f + .5f * shadow) * open;
        } else if (fabsf(v) < 24 && q->u >= low && q->u < low + 1.6f) {
            *o *= mixf(1, .30f, step3(0, .3f, open));
        } else if (fabsf(v) < 24 && q->u <= edge && q->u > edge - 1.9f - 1.6f * rand1((int)(v * .9f + 90))) {
            *o *= mixf(1, .25f, step3(0, .2f, open));
        } else if (fabsf(v) < 19 && q->u <= edge)
            *o *= 1 - .35f * open * step3(9, 2, edge - q->u);
    }
}
static void sleeper_birds(float t) {
    for (int n = 0; n < 15; n++) {
        float a = (t - .10f - .30f * rand1(n * 9 + 5)) / (1.55f + .3f * rand1(n * 9 + 6));
        if (a <= 0 || a >= 1)
            continue;
        float x0 = -620 + 330 * rand1(n * 9 + 1), y0 = 130 + 130 * rand1(n * 9 + 2), e = a * a * (1.6f - .6f * a);
        float x = x0 + (430 + 330 * rand1(n * 9 + 3)) * e + 26 * sinf(a * 5 + n), y = y0 - (560 + 170 * rand1(n * 9 + 4)) * (1 - sq(1 - a)) + 20 * sinf(a * 4 + n * 2);
        int i = (int)floorf((PW * .5f + x * sleeper_u) / CW), j = (int)floorf((PH * .5f + y * sleeper_u) / CH);
        float f = sinf(a * 34 + n * 1.9f), l = step3(0, .08f, a) * step3(1, .8f, a);
        if (l < .1f || (unsigned)(i - 1) >= (unsigned)(GW - 2) || (unsigned)j >= (unsigned)GH || j < GH * .05f)
            continue;
        float r = .42f + .40f * l, z = .55f + .38f * l, b = .62f + .36f * l;
        cell(i - 1, j, f > .3f ? '\\' : f > -.3f ? '-' : '/', r, z, b);
        cell(i, j, f > .3f ? '.' : '-', r, z, b);
        cell(i + 1, j, f > .3f ? '/' : f > -.3f ? '-' : '\\', r, z, b);
    }
}
static void sleeper_type(void) {
    for (int k = 0; k < (int)sizeof sleeper_set - 1; k++) {
        sleeper_ink[k][6] = 0;
        for (int z = 0; z < 6; z++) {
            int sum = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    sum += font[sleeper_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
            sleeper_ink[k][z] = .172f + .828f * sum / (16 * 255.f), sleeper_ink[k][6] += sleeper_ink[k][z] / 6;
        }
    }
    for (int k = 0; k < (int)sizeof sleeper_even - 1; k++) {
        int sum = 0;
        for (int z = 0; z < CW * CH; z++)
            sum += font[sleeper_even[k] - 32][z / CW][z % CW];
        sleeper_ramp[k] = .172f + .828f * sum / (CW * CH * 255.f);
    }
    for (int q = 0; q < 256; q++) {
        float best = 9, d = .172f + q / 255.f * .5f;
        for (int k = 0; k < (int)sizeof sleeper_even - 1; k++)
            if (fabsf(sleeper_ramp[k] - d) < best)
                best = fabsf(sleeper_ramp[k] - d), sleeper_pick[q] = k;
    }
}
static void sleeper_dye(void) {
    static const float k[] = {0, .14f, .32f, .55f, .80f, 1}, c[6][3] = {{.004f, .012f, .026f}, {.014f, .048f, .074f}, {.044f, .130f, .155f}, {.095f, .210f, .240f}, {.28f, .42f, .465f}, {.68f, .80f, .86f}};
    for (int i = 0; i < 257; i++)
        for (int q = 0; q < 3; q++)
            sleeper_tint[i][q] = sleeper_curve(k, c[0] + q, 6, 3, i / 256.f);
}
static void sleeper_print(int i, int j) {
    int k = j * GW + i, land = 0;
    float lum[6], C[3], mean = 0, high = 0, low = 9, up = 0, warm = 0, hot[6];
    for (int z = 0; z < 6; z++) {
        int n = (j * 3 + z / 2) * sleeper_w + i * 2 + z % 2;
        lum[z] = sleeper_lit[n], up += lum[z], hot[z] = 0;
        if (sleeper_s[n].kind >= 0)
            land++, hot[z] = sleeper_glow[n], warm += hot[z] / 6;
    }
    const float *tint = sleeper_tint[(int)(sat(up / 6) * 256)];
    for (int z = 0; z < 6; z++)
        lum[z] = sleeper_tint[(int)(sat(lum[z]) * 256)][1], mean += lum[z] / 6, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
    for (int q = 0; q < 3; q++)
        C[q] = tint[q] * mean / (tint[1] + 1e-4f) * (land < 6 ? mixf((const float[]){.80f, .80f, 1.45f}[q], 1, sat(land / 6.f + 3 * mean)) : 1);
    if (warm > .004f) {
        C[0] += warm, C[1] += warm * .62f, C[2] += warm * .30f, mean = 0, high = 0, low = 9;
        for (int z = 0; z < 6; z++)
            lum[z] += .62f * hot[z], mean += lum[z] / 6, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
    }
    float want = .185f + .44f * sqrtf(mean), R, G, B;
    if (high - low < .34f * high + .012f) {
        if (land == 0 && up / 6 < .62f) {
            float l = up / 6;
            cell(i, j, ' ', .02f + 1.6f * l * l, .05f + .55f * l + 1.9f * l * l, .16f + 2.0f * l + 1.6f * l * l);
            return;
        }
        int g = sleeper_pick[(int)(sat((want + .12f * (grain[k] - .5f) - .172f) * 2) * 255)];
        g += (int)(grain[(k * 7 + 3) % (GW * GH)] * 3) - 1, g = MAX(0, MIN(g, (int)sizeof sleeper_even - 2));
        up = 1 / sleeper_ramp[g];
        R = C[0] * up, G = C[1] * up, B = C[2] * up;
        up = fmaxf(1, fmaxf(R, fmaxf(G, B))), R /= up, G /= up, B /= up;
        cell(i, j, sleeper_even[g], R, G, B);
        return;
    }
    float best = 1e9f, gain = 1, cap = 1.15f * mean / (fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f);
    int pick = 0;
    for (int q = 0; q < (int)sizeof sleeper_set - 1; q++) {
        float u = 0, v = 0, w = 0;
        const float *ink = sleeper_ink[q];
        for (int z = 0; z < 6; z++)
            u += lum[z] * ink[z], v += ink[z] * ink[z];
        float t = fminf(u / v, cap);
        for (int z = 0; z < 6; z++)
            w += sq(lum[z] - t * ink[z]);
        w = w / (6 * mean * mean + 1e-5f) + .30f * sq(ink[6] - want);
        if (w < best)
            best = w, pick = q, gain = t;
    }
    up = gain / (mean + 1e-4f), R = C[0] * up, G = C[1] * up, B = C[2] * up;
    up = fmaxf(1, fmaxf(R, fmaxf(G, B))), R /= up, G /= up, B /= up;
    cell(i, j, sleeper_set[pick], R, G, B);
}
static void sleeper_star(int n) {
    int i = (int)(rand1(n * 5 + 900) * (GW - 1)), j = (int)((.07f + .27f * rand1(n * 5 + 901)) * GH);
    for (int z = 0; z < 6; z++)
        if (sleeper_s[(MIN(j + 1, GH - 1) * 3 + z / 2) * sleeper_w + i * 2 + z % 2].kind >= 0)
            return;
    float d = hypotf((i + .5f) * CW - sleeper_at[0] * PW * .5f - PW * .5f, (j + .5f) * CH - sleeper_at[1] * PH) / sleeper_u, l = (.35f + .65f * sq(rand1(n * 5 + 902))) * (sleeper_at[1] < .4f ? step3(60, 420, d) : 1);
    if (l > .1f)
        cell(i, j, l > .62f ? '+' : '.', .16f + .62f * l, .22f + .68f * l, .32f + .66f * l);
}
static void sleeper_sky(void) {
    float x0 = sleeper_at[0] * PW * .5f + PW * .5f, y0 = sleeper_at[1] * PH, u = 1 / sleeper_u, on = step3(.42f, .33f, sleeper_at[1]);
    for (int j = 0, k = 0; j < sleeper_h; j++)
        for (int i = 0; i < sleeper_w; i++, k++) {
            if (sleeper_s[k].kind >= 0)
                continue;
            float x = (i + .5f) * CW * .5f, y = (j + .5f) * CH / 3.f, d = hypotf(x - x0, y - y0) * u, low = sat(y / (PH * .36f));
            float glow = .22f / (1 + sq(d / 85)) + .17f / (1 + sq(d / 330)), disc = sat((29 - d) / 3) * on;
            glow = .055f + .10f * low * low + glow * (.25f + .75f * on);
            sleeper_lit[k] = disc > 0 ? mixf(glow, 1 - .10f * noise((x - x0) * u * .10f + 40, (y - y0) * u * .10f + 40), disc) : glow;
        }
}
static void sleeper_window(float on) {
    float x = sleeper_cx + sleeper_f * (HOMEX - 1.5f) / (HOMEY - 4.4f), y = sleeper_hy + sleeper_f * (EYEZ - sleeper_home - 3.4f) / (HOMEY - 4.4f);
    int i = (int)floorf(x / CW), j = (int)floorf(y / CH), n = MAX(1, (int)(sleeper_u * 2 + .5f));
    for (int b = 0; b < MAX(1, n / 2); b++)
        for (int a = 0; a < n; a++)
            if ((unsigned)(i + a) < (unsigned)GW && (unsigned)(j + b) < (unsigned)GH)
                cell(i + a, j + b, '#', mixf(.05f, 1, on), mixf(.09f, .79f, on), mixf(.12f, .54f, on));
}
static bool sleeper_shake(float dt) {
    sleeper_State *q = &sleeper_q;
    bool fast = lg_flick(1e9f, 0);
    float dx = mx - q->last[0], dy = my - q->last[1], step = hypotf(dx, dy);
    q->last[0] = mx, q->last[1] = my, q->slow = step < .15f * PW * dt ? q->slow + dt : 0;
    if (q->slow > .10f)
        q->home[0] = mx, q->home[1] = my, q->path = q->wide = 0;
    float net = hypotf(mx - q->home[0], my - q->home[1]);
    q->path += step, q->wide = fmaxf(q->wide, net), q->wait = fast ? .4f : q->wait - dt;
    for (int k = 0; k < 3; k++)
        q->turn[k] += dt;
    if (step > .012f * PW && dx * q->way[0] + dy * q->way[1] < -.5f * step * hypotf(q->way[0], q->way[1]))
        q->turn[2] = q->turn[1], q->turn[1] = q->turn[0], q->turn[0] = 0;
    if (step > .012f * PW)
        q->way[0] = dx, q->way[1] = dy;
    bool back = q->path > .11f * PW && net < .25f * q->path && q->wide < .30f * PW;
    if (q->wait <= 0 || !(back || q->turn[2] < .55f))
        return false;
    q->wait = q->path = 0, q->turn[0] = q->turn[1] = q->turn[2] = 9;
    return true;
}
static bool sleeper_step(float dt) {
    sleeper_State *q = &sleeper_q;
    float stiff = 10.5f + 22 * step3(.40f, .85f, q->calm), far = 0, speed = 0;
    q->calm += dt;
    for (int k = 0; k < 2; k++) {
        q->v[k] += ((q->goal[k] - q->at[k]) * stiff * stiff - 1.75f * stiff * q->v[k]) * dt, q->at[k] += q->v[k] * dt;
        far = fmaxf(far, fabsf(q->goal[k] - q->at[k])), speed = fmaxf(speed, fabsf(q->v[k]));
    }
    if (q->act >= 0 && (q->act += dt) > 2.4f)
        q->act = -1;
    if (q->act >= 0 || far > .0006f || speed > .010f)
        return false;
    q->at[0] = q->goal[0], q->at[1] = q->goal[1], q->v[0] = q->v[1] = 0;
    return true;
}
static void sleeper(bool first) {
    float dt = lg_clock(first);
    sleeper_State *q = &sleeper_q;
    if (first) {
        sleeper_w = GW * 2, sleeper_h = GH * 3;
        size_t n = (size_t)sleeper_w * sleeper_h;
        free(sleeper_s), free(sleeper_lit), free(sleeper_grid), free(sleeper_hor), free(sleeper_glow), free(sleeper_lid);
        sleeper_s = malloc(n * sizeof *sleeper_s), sleeper_lit = malloc(n * sizeof(float)), sleeper_grid = malloc(HX * HY * sizeof(float)), sleeper_hor = malloc((size_t)HX * HY * DIRS), sleeper_glow = malloc(n * sizeof(float)), sleeper_lid = malloc(n * sizeof *sleeper_lid);
        if (!sleeper_s || !sleeper_lit || !sleeper_grid || !sleeper_hor || !sleeper_glow || !sleeper_lid)
            exit(1);
        sleeper_u = fminf(PW / 1920.f, PH / 1080.f), sleeper_f = 2000 * sleeper_u, sleeper_cx = PW * .5f;
        sleeper_hy = PH * .40f - 897 * sleeper_u;
        sleeper_type(), sleeper_dye(), sleeper_build(), sleeper_view(), sleeper_find();
        for (size_t k = 0; k < n; k++)
            sleeper_glow[k] = sleeper_s[k].kind < 0 ? 0 : sleeper_s[k].warm;
        *q = (sleeper_State){.act = -1, .calm = 9, .turn = {9, 9, 9}, .was = {mx, my}, .last = {mx, my}, .home = {mx, my}};
        q->at[0] = q->goal[0] = (mx - sleeper_cx) / (PW * .5f), q->at[1] = q->goal[1] = my / PH;
    }
    bool moved = mx != q->was[0] || my != q->was[1];
    if (moved)
        q->calm = 0, q->goal[0] = (mx - sleeper_cx) / (PW * .5f), q->goal[1] = my / PH, q->was[0] = mx, q->was[1] = my;
    if (sleeper_shake(dt) && q->act < 0)
        q->act = 0;
    if (q->done && !moved && q->act < 0 && !first)
        return;
    bool still = first;
    for (float left = dt; left > 1e-5f && !first; left -= .0084f)
        still = sleeper_step(fminf(left, .0084f));
    q->done = still && !moved && !first;
    sleeper_moon(), sleeper_light(), sleeper_sky();
    if (q->act >= 0)
        sleeper_wake(q->act);
    else if (sleeper_awake)
        for (int k = 0; k < sleeper_w * sleeper_h; k++)
            sleeper_glow[k] = sleeper_s[k].kind < 0 ? 0 : sleeper_s[k].warm;
    sleeper_awake = q->act >= 0;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++)
            sleeper_print(i, j);
    for (int n = 0; n < 34; n++)
        sleeper_star(n);
    sleeper_window(q->act < 0 ? 1 : 1 - step3(.05f, .30f, q->act) * step3(2.36f, 2.10f, q->act));
    if (q->act >= 0)
        sleeper_birds(q->act);
}
#undef DIRS
#undef NS
#undef NT
#undef HX
#undef HY
#undef HQ
#undef HX0
#undef HY0
#undef FAR
#undef MID
#undef EYEZ
#undef YAW
#undef sleeper_at
#undef HOMEX
#undef HOMEY
