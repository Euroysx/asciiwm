#define U worlds_u
#define SX 2
#define SY 3
#define NMAX 12000
#define AMAX 2200
#define GXN 128
#define GYN 60
#define GZN 48
#define GRID .0125f
#define NODES 25
#define HANG 260
#define SPARK 230
#define MOTES (HANG + SPARK)
typedef struct {
    V3 p;
    float r, s, heat;
    int up, kids;
} worlds_Node;
typedef struct {
    float z;
    signed char n[3];
    unsigned char c[3], e;
} worlds_G;
typedef struct {
    float a[3], b[3], off, leaf, wave, body;
} worlds_S;
typedef struct {
    float a[3], b[3], nx, ny, tree;
    char ga, gb;
    float calm;
} worlds_C;
static const char worlds_set[] = " .,:;-~+=*o%#@'`^/\\|!<>\"&$";
static const char worlds_ramp[] = " .,:;~+=*%$&#@";
static float worlds_ink[sizeof worlds_set][7];
static bool worlds_even[sizeof worlds_set];
static float worlds_u, worlds_ox, worlds_oy, worlds_yh, worlds_q, *worlds_fog;
static worlds_Node *worlds_n;
static int worlds_count, worlds_w, worlds_h;
static worlds_G *worlds_bark, *worlds_bloom;
static worlds_S *worlds_s;
static worlds_C *worlds_c;
static struct {
    float hx, hy, x, y, vx, vy, size, life;
} worlds_m[MOTES];
static float worlds_px, worlds_py, worlds_bx[NODES], worlds_bv[NODES], worlds_calm, worlds_sign, worlds_act, worlds_cx, worlds_cy, worlds_r, worlds_far;
static float worlds_past[64][3], worlds_now, worlds_wish;
static int worlds_at;
static bool worlds_rest;

static float worlds_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 worlds_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(worlds_dot(a, a) + 1e-14f)); }
#define DOT worlds_dot
#define UNIT worlds_unit
static const V3 worlds_moon = {-.52f, .84f, .15f}, worlds_side0 = {-.66f, .58f, .48f};

static int worlds_add(V3 p, float r, int up) {
    if (worlds_count >= NMAX)
        return up;
    float s = 0;
    if (up >= 0) {
        V3 d = add3(p, worlds_n[up].p, -1);
        s = worlds_n[up].s + sqrtf(DOT(d, d)), worlds_n[up].kids++;
    }
    worlds_n[worlds_count] = (worlds_Node){p, r, s, 0, up, 0};
    return worlds_count++;
}
static void worlds_limb(const float (*c)[4], int n, float wild, int seed) {
    int up = -1;
    float best = 1e9f;
    for (int i = 0; i < worlds_count; i++) {
        V3 d = add3(worlds_n[i].p, (V3){c[0][0], c[0][1], c[0][2]}, -1);
        if (DOT(d, d) < best)
            best = DOT(d, d), up = i;
    }
    for (int k = 0; k + 1 < n; k++) {
        const float *a = c[k ? k - 1 : 0], *b = c[k], *d = c[k + 1], *e = c[k + 2 < n ? k + 2 : n - 1];
        float len = hypotf(hypotf(d[0] - b[0], d[1] - b[1]), d[2] - b[2]);
        int m = 1 + (int)(len / .007f);
        for (int i = k || !worlds_count ? 0 : 1; i < m; i++) {
            float t = i / (float)m, v[4];
            for (int z = 0; z < 4; z++)
                v[z] = .5f * (2 * b[z] + (d[z] - a[z]) * t + (2 * a[z] - 5 * b[z] + 4 * d[z] - e[z]) * t * t + (3 * b[z] - a[z] - 3 * d[z] + e[z]) * t * t * t);
            float q = (k + t) * 2.3f, g = wild * sat((k + t) * 2);
            v[0] += g * (noise(q, seed + 3) - .5f), v[1] += g * (noise(q + 40, seed + 3) - .5f);
            up = worlds_add((V3){v[0], v[1], v[2]}, fmaxf(v[3], .0012f), up);
        }
    }
}
static const float worlds_pad[][6] = {
    {-.215f, .480f, .00f, .135f, .062f, .09f}, {-.03f, .545f, -.02f, .145f, .058f, .09f}, {.165f, .510f, .02f, .130f, .062f, .09f}, {-.375f, .385f, .02f, .125f, .058f, .09f},
    {-.150f, .405f, .08f, .105f, .046f, .07f}, {.050f, .440f, .08f, .115f, .048f, .07f}, {.310f, .425f, -.02f, .125f, .056f, .09f}, {-.490f, .285f, .03f, .095f, .044f, .07f},
    {-.290f, .295f, .08f, .090f, .036f, .06f}, {.465f, .340f, .00f, .115f, .050f, .08f}, {.255f, .335f, .08f, .085f, .034f, .06f}, {.590f, .245f, .02f, .095f, .040f, .07f},
    {.425f, .232f, .07f, .070f, .028f, .05f}, {-.575f, .195f, .02f, .060f, .030f, .05f}, {.700f, .165f, .02f, .052f, .030f, .05f}, {-.060f, .335f, .10f, .060f, .024f, .04f}};
static void worlds_grow(void) {
    static const float trunk[][4] = {{0, -.020f, 0, .058f}, {-.012f, .030f, 0, .047f}, {-.006f, .075f, .005f, .041f}, {.020f, .120f, .01f, .038f}, {.024f, .165f, .005f, .040f}, {.012f, .205f, 0, .034f}};
    static const float a[][4] = {{.014f, .180f, 0, .033f}, {-.050f, .222f, .03f, .029f}, {-.115f, .222f, .05f, .025f}, {-.190f, .264f, .05f, .021f}, {-.270f, .258f, .04f, .017f}, {-.350f, .305f, .03f, .013f}, {-.440f, .283f, .03f, .009f}, {-.540f, .222f, .02f, .004f}};
    static const float b[][4] = {{.010f, .195f, 0, .029f}, {-.028f, .262f, -.02f, .024f}, {-.095f, .305f, -.03f, .020f}, {-.106f, .368f, -.02f, .017f}, {-.182f, .415f, 0, .012f}, {-.215f, .485f, 0, .006f}};
    static const float c[][4] = {{.018f, .200f, -.01f, .027f}, {.046f, .260f, -.02f, .022f}, {.026f, .325f, -.03f, .019f}, {.058f, .395f, -.02f, .015f}, {.018f, .465f, -.02f, .010f}, {-.012f, .535f, -.02f, .005f}};
    static const float d[][4] = {{.024f, .172f, 0, .033f}, {.084f, .203f, .02f, .028f}, {.132f, .260f, .03f, .025f}, {.210f, .272f, .02f, .021f}, {.268f, .332f, 0, .016f}, {.360f, .328f, 0, .012f}, {.460f, .348f, 0, .006f}};
    static const float e[][4] = {{.190f, .270f, .02f, .017f}, {.275f, .246f, .05f, .015f}, {.355f, .270f, .06f, .012f}, {.450f, .222f, .05f, .009f}, {.550f, .234f, .03f, .006f}, {.680f, .172f, .02f, .003f}};
    static const float f[][4] = {{.046f, .255f, -.02f, .019f}, {.112f, .318f, -.03f, .016f}, {.124f, .390f, -.02f, .013f}, {.200f, .430f, 0, .009f}, {.235f, .505f, .01f, .004f}};
    static const float g[][4] = {{-.090f, .302f, -.03f, .014f}, {-.142f, .330f, .04f, .011f}, {-.212f, .338f, .06f, .008f}, {-.345f, .392f, .03f, .004f}};
    static const float h[][4] = {{.030f, .118f, .02f, .020f}, {.060f, .138f, .04f, .015f}, {.074f, .160f, .045f, .012f}};
    static const float root[][5][4] = {
        {{.015f, .040f, .02f, .034f}, {.062f, .012f, .03f, .024f}, {.108f, .003f, .04f, .016f}, {.150f, -.010f, .05f, .009f}, {.205f, -.008f, .05f, .003f}},
        {{-.020f, .040f, .02f, .034f}, {-.066f, .010f, .03f, .023f}, {-.105f, .004f, .04f, .014f}, {-.160f, -.006f, .05f, .008f}, {-.200f, -.016f, .05f, .003f}},
        {{.010f, .020f, .04f, .032f}, {.040f, -.010f, .06f, .023f}, {.062f, -.026f, .08f, .014f}, {.105f, -.034f, .09f, .007f}, {.130f, -.046f, .09f, .002f}},
        {{-.018f, .020f, .04f, .030f}, {-.034f, -.012f, .06f, .022f}, {-.072f, -.024f, .08f, .013f}, {-.092f, -.042f, .09f, .007f}, {-.130f, -.044f, .09f, .002f}},
        {{.026f, .060f, .00f, .026f}, {.060f, .032f, .00f, .018f}, {.115f, .022f, .00f, .011f}, {.170f, .020f, 0, .006f}, {.215f, .014f, 0, .002f}},
        {{-.030f, .050f, .00f, .026f}, {-.075f, .028f, .00f, .016f}, {-.130f, .020f, .00f, .009f}, {-.175f, .016f, 0, .004f}, {-.215f, .018f, 0, .002f}}};
    worlds_count = 0;
#define LIMB(l, w, s) worlds_limb(l, sizeof(l) / sizeof *(l), w, s)
    LIMB(trunk, .004f, 1), LIMB(a, .026f, 2), LIMB(b, .024f, 3), LIMB(c, .024f, 4), LIMB(d, .024f, 5), LIMB(e, .024f, 6), LIMB(f, .022f, 7), LIMB(g, .02f, 8);
    int stem = worlds_count;
    static float (*at)[4];
    static int *near0;
    at = malloc(AMAX * sizeof *at), near0 = malloc(AMAX * sizeof *near0);
    V3 *pull = malloc(NMAX * sizeof *pull);
    if (!at || !near0 || !pull)
        exit(1);
    const int pads = sizeof worlds_pad / sizeof *worlds_pad;
    int m = 0;
    for (int i = 0; m < 1250 && i < 20000; i++) {
        const float *p = worlds_pad[i % pads];
        float x = rand1(i * 3 + 2214) * 2 - 1, y = rand1(i * 3 + 2225) * 2 - 1, z = rand1(i * 3 + 2236) * 2 - 1;
        if (x * x + y * y + z * z > 1 || rand1(i + 777) > p[3] / .13f)
            continue;
        at[m][0] = p[0] + x * p[3], at[m][1] = p[1] + y * p[4] * 1.15f, at[m][2] = p[2] + z * p[5], at[m++][3] = 1e9f;
    }
    int seen = 0;
    for (int pass = 0; pass < 90; pass++) {
        for (int k = 0; k < m; k++)
            for (int i = seen; i < worlds_count && at[k][3] >= 0; i++) {
                if (i < stem && (rand1(i + 2000) > .20f || (worlds_n[i].p.y < .21f && worlds_n[i].s < .25f)))
                    continue;
                V3 d = add3((V3){at[k][0], at[k][1], at[k][2]}, worlds_n[i].p, -1);
                float l = DOT(d, d);
                if (l < at[k][3])
                    at[k][3] = l, near0[k] = i;
            }
        seen = worlds_count;
        memset(pull, 0, NMAX * sizeof *pull);
        for (int k = 0; k < m; k++) {
            if (at[k][3] < 0)
                continue;
            if (at[k][3] < sq(.017f)) {
                at[k][3] = -1;
                continue;
            }
            if (at[k][3] < sq(.115f))
                pull[near0[k]] = add3(pull[near0[k]], UNIT(add3((V3){at[k][0], at[k][1], at[k][2]}, worlds_n[near0[k]].p, -1)), 1);
        }
        int now0 = worlds_count, grew = 0;
        for (int i = 0; i < now0; i++) {
            if (DOT(pull[i], pull[i]) < 1e-6f || worlds_n[i].kids > 3)
                continue;
            V3 dir = UNIT(pull[i]), was = worlds_n[i].up >= 0 ? UNIT(add3(worlds_n[i].p, worlds_n[worlds_n[i].up].p, -1)) : dir;
            uint32_t id = i * 31 + pass * 7 + 2203;
            dir = add3(add3(dir, was, i < stem ? .5f : .70f), (V3){worlds_n[i].p.x > .02f ? 1 : -1, .1f, 0}, i < stem ? .55f : .16f);
            dir = add3(dir, (V3){rand1(id) - .5f, rand1(id + 1) - .5f, rand1(id + 2) - .5f}, .95f);
            worlds_add(add3(worlds_n[i].p, UNIT(dir), .0095f), 0, i), grew++;
        }
        if (!grew)
            break;
    }
    free(at), free(near0), free(pull);
    for (int i = stem, was = worlds_count; i < was; i++) {
        if (rand1(i * 13 + 5) > .20f || worlds_n[i].up < 0)
            continue;
        V3 d = UNIT(add3(worlds_n[i].p, worlds_n[worlds_n[i].up].p, -1));
        float turn1 = (rand1(i * 13 + 6) < .5f ? -1 : 1) * (.55f + .6f * rand1(i * 13 + 7)), c = cosf(turn1), n = sinf(turn1), bend = (rand1(i * 13 + 8) - .5f) * .5f;
        d = (V3){d.x * c - d.y * n, d.x * n + d.y * c, d.z + rand1(i * 13 + 9) - .5f};
        int up = i, long0 = 3 + (int)(5 * rand1(i * 13 + 10));
        for (int k = 0; k < long0; k++) {
            up = worlds_add(add3(worlds_n[up].p, UNIT(d), .0088f), 0, up);
            d = (V3){d.x - d.y * bend * .5f, d.y + d.x * bend * .5f + .06f, d.z};
        }
    }
    float *sum = calloc(NMAX, sizeof *sum);
    if (!sum)
        exit(1);
    for (int i = worlds_count - 1; i >= stem; i--) {
        worlds_Node *n = worlds_n + i;
        n->r = fmaxf(.00125f, powf(sum[i] + 2.2e-7f, 1 / 2.25f));
        sum[n->up] += powf(n->r, 2.25f);
    }
    free(sum);
    for (int i = stem; i < worlds_count; i++)
        worlds_n[i].r = fminf(worlds_n[i].r, worlds_n[worlds_n[i].up].r * .93f), worlds_n[i].r = fmaxf(worlds_n[i].r, .0011f);
    LIMB(h, .0f, 9);
    for (int k = 0; k < 6; k++)
        worlds_limb(root[k], 5, .014f, 20 + k);
#undef LIMB
    for (int i = 0; i < worlds_count; i++) {
        worlds_Node *n = worlds_n + i;
        n->heat = step3(.38f, .66f, fbm(n->p.x * 7 + 30, n->p.y * 7 + 11));
        if (!n->kids && i >= stem)
            n->heat = 1 + rand1(i + 5);
    }
    for (int i = worlds_count - 1; i > stem; i--)
        if (worlds_n[i].heat > 1 && worlds_n[i].up >= stem)
            worlds_n[worlds_n[i].up].heat = fmaxf(worlds_n[worlds_n[i].up].heat, 1 + (worlds_n[i].heat - 1) * .55f);
}
static inline worlds_G *worlds_put(worlds_G *g, int i, int j, float z) {
    g += (size_t)j * worlds_w + i;
    return g->z < z ? g->z = z, g : NULL;
}
static void worlds_wood(int k) {
    const worlds_Node *b = worlds_n + k, *a = worlds_n + b->up;
    const float per = .25f * CW, down = CH / 6.f;
    float ax = worlds_ox + a->p.x * U, ay = worlds_oy - a->p.y * U, bx = worlds_ox + b->p.x * U, by = worlds_oy - b->p.y * U, ra = a->r * U, rb = b->r * U;
    if (ra > rb * 2.2f && b->kids < 40 && rb < .012f * U)
        ra = rb * 1.25f;
    ra = fmaxf(ra, .0019f * U), rb = fmaxf(rb, .0017f * U);
    float dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy + 1e-6f, l = sqrtf(l2), most = fmaxf(ra, rb) * 1.2f + 1.5f;
    int i0 = MAX(0, (int)((fminf(ax, bx) - most) / per)), i1 = MIN(worlds_w - 1, (int)((fmaxf(ax, bx) + most) / per)), j0 = MAX(0, (int)((fminf(ay, by) - most) / down)), j1 = MIN(worlds_h - 1, (int)((fmaxf(ay, by) + most) / down));
    float ux = dx / l, uy = dy / l;
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float x = (i + .5f) * per - ax, y = (j + .5f) * down - ay, t = sat((x * dx + y * dy) / l2), ox = x - dx * t, oy = y - dy * t, d = hypotf(ox, oy), side = ox * uy - oy * ux > 0 ? 1 : -1, r = mixf(ra, rb, t), s = mixf(a->s, b->s, t);
            bool thick = r > .0055f * U;
            if (thick)
                r *= 1 + .26f * (noise(side * 3 + 9, s * 26 + side * 7 + 20) - .5f);
            if (d > r)
                continue;
            float v = d / r, up = sqrtf(1 - v * v * .985f), z = mixf(a->p.z, b->p.z, t) * U + r * up;
            worlds_G *g = worlds_bark + (size_t)j * worlds_w + i;
            if (g->z >= z)
                continue;
            V3 n = {ox / r, -oy / r, up};
            float relief = .5f, crack = 0;
            if (thick) {
                float an = side * asinf(v * .999f), wide = 1.5f + 85 * r / U, turn1 = an * wide * .62f + s * 16, len = s * 15;
                float n0 = noise(turn1 + 60, len + 30), n1 = noise(turn1 + 60.12f, len + 30), n2 = noise(turn1 * 2.1f + 20, len * 2.4f + 70);
                float bump = (fabsf(n1 - .5f) - fabsf(n0 - .5f)) * 14 * side;
                crack = step3(.085f, .015f, fabsf(n0 - .5f)) * step3(1, .75f, v), relief = sat(fabsf(n0 - .5f) * 2.4f + (n2 - .5f) * .5f + .15f);
                n = add3(n, (V3){uy, ux, 0}, -bump * .30f);
            }
            n = UNIT(n);
            float close = g->z > -1e8f ? sat((z - g->z) / (r * .55f)) : 1;
            if (close < 1 && thick)
                n = UNIT(add3(n, (V3){g->n[0] / 127.f, g->n[1] / 127.f, g->n[2] / 127.f}, .8f * (1 - close)));
            *g = (worlds_G){z, {n.x * 127, n.y * 127, n.z * 127}, {relief * 255, crack * 255, sat(mixf(a->heat, b->heat, t) * .5f) * 255}, thick ? 2 : 1};
        }
}
static float worlds_mist(V3 p) {
    int i = (int)((p.x + .80f) / GRID), j = (int)(p.y / GRID), k = (int)((p.z + .30f) / GRID);
    return (unsigned)i < GXN && (unsigned)j < GYN && (unsigned)k < GZN ? worlds_fog[(k * GYN + j) * GXN + i] : 0;
}
static float worlds_block(V3 p, V3 d) {
    float sum = 0;
    for (int k = 0; k < 14; k++)
        sum += worlds_mist(add3(p, d, GRID * (1.2f + k * 1.15f)));
    return sum;
}
static void worlds_flowers(void) {
    const int puffs = 2300, each = 20, all = puffs * each;
    V3 *f = malloc(all * sizeof *f);
    float *tone0 = malloc(all * sizeof *tone0);
    if (!f || !tone0)
        exit(1);
    int m = 0;
    memset(worlds_fog, 0, GXN * GYN * GZN * sizeof *worlds_fog);
    for (int q = 0, tries = 0; q < puffs && tries < puffs * 40; tries++) {
        int k = (int)(rand1(tries * 5 + 31) * (worlds_count - 1));
        const worlds_Node *n = worlds_n + k;
        if (n->r > .0042f || n->p.y < .12f || n->up < 0)
            continue;
        float big = .008f + .016f * sq(rand1(tries * 5 + 32)), hue = rand1(tries * 5 + 33);
        for (int e = 0; e < each; e++) {
            uint32_t id = m * 4 + 40001;
            float w = rand1(id) * tau, c = rand1(id + 1) * 2 - 1, r = big * powf(rand1(id + 2), .42f), s = sqrtf(1 - c * c);
            f[m] = add3(n->p, (V3){cosf(w) * s * 1.2f, c * .85f + .15f, sinf(w) * s}, r), tone0[m] = hue * .6f + .4f * rand1(id + 3);
            int i = (int)((f[m].x + .80f) / GRID), j = (int)(f[m].y / GRID), z = (int)((f[m].z + .30f) / GRID);
            if ((unsigned)i < GXN && (unsigned)j < GYN && (unsigned)z < GZN)
                worlds_fog[(z * GYN + j) * GXN + i] += .30f;
            m++;
        }
        q++;
    }
    const float per = .25f * CW, down = CH / 6.f;
    static const V3 up = {.10f, .97f, .2f}, front = {0, .1f, 1};
    for (int k = 0; k < m; k++) {
        V3 p = f[k];
        float lit = expf(-.30f * worlds_block(p, worlds_moon)), sky = expf(-.24f * worlds_block(p, up)), open = expf(-.20f * worlds_block(p, front));
        V3 g = {worlds_mist(add3(p, (V3){-1, 0, 0}, GRID * 1.3f)) - worlds_mist(add3(p, (V3){1, 0, 0}, GRID * 1.3f)), worlds_mist(add3(p, (V3){0, -1, 0}, GRID * 1.3f)) - worlds_mist(add3(p, (V3){0, 1, 0}, GRID * 1.3f)), .8f};
        V3 n = UNIT(g);
        float t = tone0[k], face = sat(.30f + .85f * DOT(n, worlds_moon)), l = .92f * lit * (.35f + .65f * face) + .30f * sky * (.35f + .65f * open) + .07f * open, v = rand1(k + 91);
        l *= .95f + .36f * v;
        float white = sat(l * 1.25f - .35f + (t - .5f) * .55f);
        float c[3] = {.075f + l * 1.04f, .012f + l * mixf(.34f, .77f, white), .070f + l * mixf(.60f, .89f, white)};
        float x = worlds_ox + p.x * U, y = worlds_oy - p.y * U, r = (.0040f + .0022f * rand1(k + 17)) * U;
        r = fmaxf(r, 1.6f);
        for (int j = MAX(0, (int)((y - r) / down)); j <= MIN(worlds_h - 1, (int)((y + r) / down)); j++)
            for (int i = MAX(0, (int)((x - r) / per)); i <= MIN(worlds_w - 1, (int)((x + r) / per)); i++) {
                float a = ((i + .5f) * per - x) / r, b = ((j + .5f) * down - y) / r, d = a * a + b * b;
                if (d > 1)
                    continue;
                worlds_G *o = worlds_put(worlds_bloom, i, j, p.z * U + r * (1 - d) * .5f);
                if (!o)
                    continue;
                float s = d < .10f ? .74f : 1.06f - .22f * d - .12f * b - .06f * a;
                o->n[0] = n.x * 127, o->n[1] = n.y * 127, o->n[2] = n.z * 127, o->e = 1 + 254 * rand1(k / each * 3 + 7) * .55f + 254 * .44f * rand1(k + 55);
                for (int z = 0; z < 3; z++)
                    o->c[z] = 255 * sat(c[z] * s);
            }
    }
    free(f), free(tone0);
}
static float worlds_shore(float x, float *top) {
    float u = (x - worlds_ox) / U - .02f, m = u / (u < 0 ? .60f : .66f), h = fmaxf(0, 1 - m * m), n = noise(x / PH * 9 + 4, 8) - .5f;
    *top = worlds_yh - PH * h * (.016f + .006f * n);
    return h > 0 ? worlds_yh + PH * (.112f * powf(h, .62f) + .016f * n * sqrtf(h)) : worlds_yh;
}
static void worlds_grass(void) {
    const float per = .25f * CW, down = CH / 6.f;
    int many = 5200;
    for (int k = 0; k < many; k++) {
        float t = powf(rand1(k * 7 + 500), .8f), x = worlds_ox + (rand1(k * 7 + 501) * 1.30f - .60f) * U, top, low = worlds_shore(x, &top), y = mixf(top, low, t);
        float l = (.006f + .022f * t * (.4f + .6f * rand1(k * 7 + 502))) * PH, lean = (rand1(k * 7 + 503) - .45f) * .9f, away = (x - worlds_ox) / U, g = noise(x / PH * 7 + 5, y / PH * 30);
        float lit = (.35f + .65f * g) * (1 - .55f * expf(-sq((away - .05f) / .42f))) * (.55f + .6f * rand1(k * 7 + 504));
        if (low - top < .012f * PH || rand1(k * 7 + 505) > .35f + .9f * g)
            continue;
        int m = 2 + (int)(l / down);
        for (int s = 0; s <= m; s++) {
            float v = s / (float)m, px = x + lean * l * v * v, py = y - l * v;
            int i = (int)(px / per), j = (int)(py / down);
            if (i < 0 || j < 0 || i + 1 >= worlds_w || j >= worlds_h)
                continue;
            for (int w = 0; w < 1 + (v < .6f); w++) {
                worlds_G *o = worlds_put(worlds_bloom, i + w, j, (t * .30f - .16f) * U);
                if (!o)
                    continue;
                float c = lit * (.25f + .85f * v);
                o->n[0] = 0, o->n[1] = 100, o->n[2] = 70, o->e = 1 + 200 * rand1(k + 5), o->c[0] = 255 * sat(.02f + .19f * c), o->c[1] = 255 * sat(.040f + .34f * c), o->c[2] = 255 * sat(.060f + .40f * c);
            }
        }
    }
}
static float worlds_plate(float x, float y, float *id) {
    int i = floorf(x), j = floorf(y);
    float a = 9, b = 9;
    for (int q = -1; q <= 1; q++)
        for (int p = -1; p <= 1; p++) {
            uint32_t h = (uint32_t)(i + p + 500) * 7919u + (uint32_t)(j + q + 500) * 104729u;
            float dx = i + p + .12f + .76f * rand1(h) - x, dy = j + q + .12f + .76f * rand1(h + 1) - y, d = dx * dx + dy * dy;
            if (d < a)
                b = a, a = d, *id = rand1(h + 2);
            else if (d < b)
                b = d;
        }
    return sqrtf(b) - sqrtf(a);
}
static void worlds_back(float x, float y, float *a, float *b, float *off) {
    float u = (x - worlds_ox) / PH, v = y / PH, h = (worlds_yh - y) / PH, mxx = (x - PW * .165f) / PH, myy = v - .225f, r = hypotf(mxx, myy);
    float wisp = fbm(u * 1.4f + 9, v * 5 + 3), g = expf(-r * 4.2f) * .34f + expf(-r * 1.5f) * .11f, low = expf(-fmaxf(h, 0) * 5.5f) * 1.5f, disc = step3(.064f, .030f, r);
    a[0] = .018f + .030f * low + g * .62f + disc * .50f, a[1] = .028f + .048f * low + g * .74f + disc * .52f, a[2] = .074f + .100f * low + g * 1.08f + disc * .50f;
    float soft = .80f + .40f * wisp;
    a[0] *= soft, a[1] *= soft, a[2] *= soft;
    float smoke = fbm(u * 1.1f + 40, v * 3.2f + 20), red = expf(-fmaxf(h, 0) * 6.2f) * (.55f + .45f * expf(-sq(u / .75f))), mid = expf(-sq((u - .05f) / .72f) - sq((v - .36f) / .30f));
    float fire = (.50f * red + .34f * mid) * (.38f + 1.3f * smoke);
    b[0] = .014f + fire * 1.0f, b[1] = .009f + fire * .20f, b[2] = .012f + fire * .065f;
    *off = (fbm(x / PH * 9 + 5, v * 9 + 5) - .5f) * 2;
}
static void worlds_floor(float x, float y, float top, float *a, float *b, float *off) {
    float u = (x - worlds_ox) / PH, t = sat((y - top) / (.12f * PH)), g = fbm(u * 6 + 9, y / PH * 32), shade0 = 1 - .60f * expf(-sq((u - .04f) / .46f)), hill = 1;
    float l = (.35f + .65f * g) * shade0 * (1 - .25f * t), drift = step3(.50f, .72f, fbm(u * 5 + 70, y / PH * 26 + 9)) * expf(-sq((u - .06f) / .55f));
    a[0] = .014f + .040f * l, a[1] = .026f + .085f * l, a[2] = .042f + .085f * l;
    a[0] += drift * .42f, a[1] += drift * .20f, a[2] += drift * .29f;
    float rim = expf(-t * 9), ash = step3(.42f, .75f, g);
    for (int z = 0; z < 3; z++)
        a[z] = mixf(a[z], (const float[]){.070f, .115f, .200f}[z], expf(-t * 12) * .55f);
    b[0] = (.060f + .085f * ash) * hill + rim * .34f, b[1] = (.040f + .056f * ash) * hill + rim * .070f, b[2] = (.038f + .050f * ash) * hill + rim * .020f;
    *off = (g - .5f) * 2;
}
static void worlds_deep(int i, int j, float x, float y, float near, float *a, float *b, float *off) {
    float t = (y - worlds_yh) / (PH - worlds_yh), up = worlds_yh - (y - worlds_yh) * 1.82f - .004f * PH, u = (x - worlds_ox) / PH, v = y / PH;
    float rip = noise(u * 5 + 30, (v - .6f) * (190 - 110 * t)) - .5f, fine = noise(u * 16 + 9, (v - .6f) * (330 - 190 * t)) - .5f, sway = (rip * .030f + fine * .010f) * (.10f + 1.1f * t) * PH;
    int si = MAX(0, MIN(GW * SX - 1, (int)((x + sway) * SX / CW))), sj = MAX(0, MIN(j - 1, (int)((up + rip * .030f * PH) * SY / CH)));
    const float *m = worlds_s[(size_t)sj * GW * SX + si].a;
    float glint = step3(.24f, .46f, rip + fine * .5f) * .5f, k = .66f - .22f * t;
    a[0] = m[0] * k * .88f + .008f, a[1] = m[1] * k * .90f + .014f, a[2] = m[2] * k * 1.02f + .034f;
    a[0] += glint * .030f, a[1] += glint * .042f, a[2] += glint * .070f;
    float edge = expf(-t * 20), bank = 1 - .62f * expf(-near / (.022f * PH));
    a[0] = (a[0] + .035f * edge) * bank, a[1] = (a[1] + .056f * edge) * bank, a[2] = (a[2] + .085f * edge) * bank;
    float z = .16f / (v - worlds_yh / PH + .012f), id = 0, id1, wx0 = u * z * 4.6f + 40 + .34f * noise(u * z * 11 + 60, z * 14), wy0 = z * 5.2f + .34f * noise(u * z * 11 + 90, z * 14), d = worlds_plate(wx0, wy0, &id), d1 = worlds_plate(wx0, wy0 + .16f, &id1), clear = step3(.012f, .075f, v - worlds_yh / PH);
    float crack = step3(.115f, .045f, d) * clear, deep = expf(-sq(d / .050f)) * clear, curl = (expf(-d * 7) - expf(-d1 * 7)) * clear, home = expf(-sq((u - .03f) / .52f)), warm = fminf(1.15f, .10f + home * (.35f + .85f * step3(.30f, .70f, noise(u * 4 + 11, z * 3 + 5))));
    float l = (.150f + .075f * id * clear) * (1 + 1.1f * curl) * (1.20f - .45f * t) * (.80f + .4f * noise(u * z * 30 + 90, z * 34)) * (.62f + .38f * home), sheen = expf(-t * 7) * .26f + .055f * fmaxf(0, curl);
    b[0] = (l + sheen) * (1 - crack * .90f) + (deep * .95f + crack * .20f) * warm, b[1] = (l * .60f + sheen * .22f) * (1 - crack * .92f) + (deep * .34f + crack * .030f) * warm, b[2] = (l * .49f + sheen * .075f) * (1 - crack * .92f) + deep * .045f * warm;
    *off = 1 - 2 * sat(d * 2.2f);
}
static void worlds_paint(int i, int j, worlds_S *s, float *tree, float *nx, float *ny) {
    const float per = .25f * CW, down = CH / 6.f;
    float x = (i + .5f) * CW / SX, y = (j + .5f) * CH / SY, top, bank = worlds_shore(x, &top), A[3], B[3];
    if (y < top)
        worlds_back(x, y, A, B, &s->off);
    else if (y < bank)
        worlds_floor(x, y, top, A, B, &s->off);
    else
        worlds_deep(i, j, x, y, y - bank, A, B, &s->off);
    float base = s->off, off = 0;
    memset(s->a, 0, sizeof s->a), memset(s->b, 0, sizeof s->b), s->leaf = 0, s->body = y >= top;
    for (int e = 0; e < 4; e++) {
        size_t at = (size_t)(j * 2 + e / 2) * worlds_w + i * 2 + e % 2;
        const worlds_G *w = worlds_bark + at, *f = worlds_bloom + at;
        float ca[3] = {A[0], A[1], A[2]}, cb[3] = {B[0], B[1], B[2]}, o = base;
        if (w->z > -1e8f) {
            V3 n = {w->n[0] / 127.f, w->n[1] / 127.f, w->n[2] / 127.f}, p = {((i * 2 + e % 2 + .5f) * per - worlds_ox) / U, (worlds_oy - (j * 2 + e / 2 + .5f) * down) / U, w->z / U};
            float relief = w->c[0] / 255.f, crack = w->c[1] / 255.f, heat = w->c[2] / 255.f * 2, lit = expf(-.26f * worlds_block(add3(p, n, .01f), worlds_moon)), nl = fmaxf(0, DOT(n, worlds_side0)), rim = 1 - fmaxf(0, n.z);
            float l = (nl * (.18f + .82f * lit) * 1.25f + .16f + .12f * fmaxf(0, n.y) + .35f * rim * rim * fmaxf(0, -n.x)) * (.50f + .70f * relief) * (1 - .72f * crack);
            ca[0] = .022f + .36f * l, ca[1] = .015f + .262f * l, ca[2] = .030f + .31f * l;
            float under = fmaxf(0, -n.y * .75f + .25f * n.z) * sat(1.15f - p.y * 1.5f), edge = rim * rim, c = (.030f + .10f * relief * fmaxf(0, n.y * .6f + n.z * .3f)) * (1 - crack);
            cb[0] = c + .26f * under * (.3f + .7f * relief) * (1 - crack) + .20f * edge * under, cb[1] = c * .82f + .050f * under * relief, cb[2] = c * .86f + .014f * under;
            if (w->e == 2) {
                float g = crack * (.10f + 1.0f * sat(heat));
                cb[0] += g * 1.25f, cb[1] += g * (.18f + .34f * sat(heat)), cb[2] += g * .05f;
            } else if (heat > 1) {
                float g = sq(heat - 1);
                cb[0] += g * 1.1f, cb[1] += g * .36f, cb[2] += g * .06f;
            }
            o = 1 - 2 * relief, s->body = fminf(1, s->body + .25f);
            *tree += .25f, *nx += n.x * .25f, *ny += n.y * .25f;
        }
        if (f->z > w->z) {
            for (int z = 0; z < 3; z++)
                ca[z] = f->c[z] / 255.f;
            o = f->e / 127.5f - 1, s->leaf += .25f, s->body = w->z > -1e8f ? s->body : fminf(1, s->body + .25f);
            if (w->z < -1e8f)
                *tree += .25f, *nx += f->n[0] / 508.f, *ny += f->n[1] / 508.f;
        }
        for (int z = 0; z < 3; z++)
            s->a[z] += ca[z] * .25f, s->b[z] += cb[z] * .25f;
        off += o * .25f;
    }
    s->off = off;
    s->wave = (fbm(x / PH * 2.7f + 60, y / PH * 2.7f + 60) - .5f) * 200 + (noise(x / PH * 13 + 5, y / PH * 11) - .5f) * 40 + (noise(x / PH * 38 + 5, y / PH * 30) - .5f) * 14;
}
static char worlds_glyph(const float (*s)[3], float g, float calm, float *out) {
    float lum[6], mean = 0, high = 0, low = 9, c[3] = {0};
    for (int q = 0; q < 6; q++) {
        lum[q] = s[q][0] * .34f + s[q][1] * .50f + s[q][2] * .16f + .002f, mean += lum[q] / 6, high = fmaxf(high, lum[q]), low = fminf(low, lum[q]);
        for (int z = 0; z < 3; z++)
            c[z] += s[q][z] / 6;
    }
    float top = fmaxf(c[0], fmaxf(c[1], c[2])), want = .205f + .235f * powf(sat(top * 1.05f), .62f), best = 1e9f, gain = 1;
    int pick = 1;
    want = mixf(want, .190f + .24f * top, calm);
    if (high - low < .020f + .34f * mean) {
        want += (g - .5f) * (.030f + .025f * calm);
        for (int k = 1; k < (int)sizeof worlds_set - 1; k++)
            if (worlds_even[k] && fabsf(worlds_ink[k][6] - want) < best)
                best = fabsf(worlds_ink[k][6] - want), pick = k;
        gain = 1 / worlds_ink[pick][6];
    } else {
        for (int k = 1; k < (int)sizeof worlds_set - 1; k++) {
            const float *ink = worlds_ink[k];
            float a = 0, b = 0, e = 0;
            for (int z = 0; z < 6; z++)
                a += lum[z] * ink[z], b += ink[z] * ink[z];
            a /= b;
            for (int z = 0; z < 6; z++)
                e += sq(lum[z] - a * ink[z]);
            e = e / (6 * mean * mean + 1e-5f) + 2.2f * sq(ink[6] - want);
            if (e < best)
                best = e, pick = k, gain = a / mean;
        }
    }
    for (int z = 0; z < 3; z++)
        out[z] = c[z] * gain * .66f;
    return worlds_set[pick];
}
static void worlds_bake(void) {
    size_t n = (size_t)GW * GH;
    U = fminf(PH, PW * .64f), worlds_q = PH / 1080.f;
    worlds_ox = PW * .5f - .055f * U, worlds_yh = PH * .672f, worlds_oy = PH * .712f;
    worlds_w = GW * 4, worlds_h = GH * 6;
    free(worlds_s), free(worlds_c);
    worlds_s = malloc(n * SX * SY * sizeof *worlds_s), worlds_c = calloc(n, sizeof *worlds_c);
    worlds_bark = malloc(n * 24 * sizeof *worlds_bark), worlds_bloom = malloc(n * 24 * sizeof *worlds_bloom);
    worlds_n = malloc(NMAX * sizeof *worlds_n), worlds_fog = malloc(GXN * GYN * GZN * sizeof *worlds_fog);
    if (!worlds_s || !worlds_c || !worlds_bark || !worlds_bloom || !worlds_n || !worlds_fog)
        exit(1);
    for (size_t k = 0; k < n * 24; k++)
        worlds_bark[k].z = worlds_bloom[k].z = -1e9f;
    for (int k = 0; k < (int)sizeof worlds_set - 1; k++) {
        worlds_ink[k][6] = 0, worlds_even[k] = strchr(worlds_ramp, worlds_set[k]) != NULL;
        for (int z = 0; z < 6; z++) {
            int sum = 0;
            for (int y = 0; y < 4; y++)
                for (int x = z % 2 * 7; x < z % 2 * 7 + 7; x++)
                    sum += font[worlds_set[k] - 32][z / 2 * 4 + y][x / 2];
            worlds_ink[k][z] = .172f + .828f * sum / (28 * 255.f), worlds_ink[k][6] += worlds_ink[k][z] / 6;
        }
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++)
            field[0][k] = .50f + 1.3f * sq(fbm((i + .5f) * CW / PH * 13 + 7, (j + .5f) * CH / PH * 13 + 3)) * 1.6f;
    worlds_grow();
    for (int k = 0; k < worlds_count; k++)
        if (worlds_n[k].up >= 0)
            worlds_wood(k);
    worlds_flowers(), worlds_grass();
    float *sum = calloc(n * 3, sizeof *sum);
    if (!sum)
        exit(1);
    for (int j = 0; j < GH * SY; j++)
        for (int i = 0; i < GW * SX; i++) {
            float *t = sum + ((size_t)(j / SY) * GW + i / SX) * 3;
            worlds_paint(i, j, worlds_s + (size_t)j * GW * SX + i, t, t + 1, t + 2);
        }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float a[6][3], b[6][3];
            for (int q = 0; q < 6; q++) {
                const worlds_S *s = worlds_s + (size_t)(j * SY + q / SX) * GW * SX + i * SX + q % SX;
                memcpy(a[q], s->a, sizeof s->a), memcpy(b[q], s->b, sizeof s->b);
            }
            worlds_C *c = worlds_c + k;
            c->tree = sum[k * 3] / 6, c->calm = (1 - sat(c->tree)) * ((j + 1) * CH < worlds_yh - .02f * PH);
            c->ga = worlds_glyph((const float(*)[3])a, grain[k], c->calm, c->a), c->gb = worlds_glyph((const float(*)[3])b, grain[k], c->calm, c->b);
            c->nx = sum[k * 3 + 1] / 6, c->ny = sum[k * 3 + 2] / 6;
        }
    free(sum), free(worlds_bark), free(worlds_bloom), free(worlds_n), free(worlds_fog);
}
static float worlds_goal(float y) {
    float u = worlds_px / PW, v = (worlds_py / PH - .5f) * 2, fade = step3(0, .24f, fminf(u, 1 - u)), push = .20f * PH;
    float lean = tanf(.70f * v * sqrtf(fabsf(v) + .02f)) * fade;
    return worlds_px - push * step3(.12f, 0, u) + push * step3(.88f, 1, u) + lean * (y - worlds_py);
}
static float worlds_row(int k) { return PH * (-.1f + 1.2f * k / (NODES - 1)); }
static float worlds_seam(float y, float *speed) {
    float f = fminf(fmaxf((y / PH + .1f) / 1.2f * (NODES - 1), 0), NODES - 1.001f), t, x, tight = expf(-sq((y - worlds_py) / (.13f * PH)));
    int k = f;
    t = f - k;
    const float *b = worlds_bx;
    float a0 = b[k ? k - 1 : 0], a1 = b[k], a2 = b[k + 1], a3 = b[MIN(k + 2, NODES - 1)];
    x = .5f * (2 * a1 + (a2 - a0) * t + (2 * a0 - 5 * a1 + 4 * a2 - a3) * t * t + (3 * a1 - a0 - 3 * a2 + a3) * t * t * t);
    if (speed)
        *speed = mixf(worlds_bv[k], worlds_bv[k + 1], t);
    return mixf(x, worlds_goal(y), tight);
}
static float worlds_side(float x, float y, float edge, float slope) {
    float d = (x - edge) * slope * worlds_sign;
    if (worlds_act < 0)
        return d;
    float e = hypotf(x - worlds_cx, y - worlds_cy) - worlds_r;
    return (d * e > 0 ? 1 : -1) * fminf(fabsf(d), fabsf(e));
}
static void worlds_motes(void) {
    for (int k = 0; k < MOTES; k++) {
        typeof(&worlds_m[0]) p = &worlds_m[k];
        float a = rand1(k * 5 + 61), b = rand1(k * 5 + 62), c = rand1(k * 5 + 63), d = rand1(k * 5 + 64);
        memset(p, 0, sizeof *p), p->size = rand1(k * 5 + 65);
        if (k < HANG) {
            float g = sqrtf(-2 * logf(a + 1e-4f));
            p->hx = worlds_ox + (.06f + g * cosf(b * tau) * .46f) * U, p->hy = worlds_oy - (.24f + .30f * (c - .5f) * 2 - .10f * d) * U;
            if (k % 4 == 0)
                p->hx = b * PW, p->hy = (.10f + .84f * c) * PH;
        } else
            p->hy = (-.02f + 1.04f * a) * PH, p->hx = (b < .42f ? -1 : 1) * (6 + 150 * powf(c, 2.0f)) * worlds_q, p->life = -.02f + .34f * d * d;
    }
}
static void worlds_step(float dt) {
    float hard = 1 + 1.8f * step3(.14f, .58f, worlds_calm), was[NODES];
    worlds_calm += dt;
    for (int k = 0; k < NODES; k++) {
        float y = worlds_row(k), g = worlds_goal(y), w = mixf(26, 7.5f, step3(0, .62f, fabsf(y - worlds_py) / PH)) * hard, z = hard > 1.2f ? 1 : .80f;
        w = fminf(w, 34), was[k] = worlds_bx[k];
        worlds_bv[k] += ((g - worlds_bx[k]) * w * w - 2 * z * w * worlds_bv[k]) * dt, worlds_bx[k] += worlds_bv[k] * dt;
    }
    if (worlds_act >= 0) {
        worlds_act += dt;
        float t = worlds_act / 1.95f;
        worlds_r = -70 * worlds_q + (worlds_far + 260 * worlds_q) * powf(sat(t), 1.45f);
        if (t >= 1)
            worlds_act = -1, worlds_sign = -worlds_sign;
        worlds_calm = fminf(worlds_calm, .5f);
    }
    for (int k = 0; k < MOTES; k++) {
        typeof(&worlds_m[0]) p = &worlds_m[k];
        float gx0 = p->hx, gy0 = p->hy, w = mixf(5, 8, p->size) * hard, v = 0, edge = worlds_seam(k < HANG ? p->y : p->hy, &v);
        v = fminf(fmaxf(v, -3.2f * PH), 3.2f * PH);
        if (k < HANG) {
            float near = expf(-sq((p->x - edge) / (70 * worlds_q)));
            p->vx += v * near * dt * (10 + 14 * p->size), p->vy += fabsf(v) * near * dt * 5 * (rand1(k + 900) - .62f);
            if (worlds_act >= 0) {
                float dx = p->x - worlds_cx, dy = p->y - worlds_cy, r = hypotf(dx, dy) + 1;
                near = expf(-sq((r - worlds_r) / (70 * worlds_q))) * PH * 9 * dt, p->vx += dx / r * near, p->vy += dy / r * near;
            }
        } else
            gx0 = edge + p->hx + v * p->life, gy0 -= fabsf(v) * p->life * (.2f + .5f * p->size), w *= 2.1f;
        p->vx += ((gx0 - p->x) * w * w - 2 * w * p->vx) * dt, p->vy += ((gy0 - p->y) * w * w - 2 * w * p->vy) * dt;
        p->x += p->vx * dt, p->y += p->vy * dt;
    }
}
static bool worlds_settle(void) {
    if (worlds_act >= 0 || worlds_calm < .1f)
        return false;
    float worst = 0;
    for (int k = 0; k < NODES; k++)
        worst = fmaxf(worst, fmaxf(fabsf(worlds_bx[k] - worlds_goal(worlds_row(k))), fabsf(worlds_bv[k]) * .05f));
    for (int k = 0; k < MOTES; k++) {
        typeof(&worlds_m[0]) p = &worlds_m[k];
        float gx0 = k < HANG ? p->hx : worlds_seam(p->hy, NULL) + p->hx;
        worst = fmaxf(worst, fmaxf(.3f * hypotf(p->x - gx0, p->y - p->hy), .02f * hypotf(p->vx, p->vy)));
    }
    if (worst > .7f && worlds_calm < .90f)
        return false;
    for (int k = 0; k < NODES; k++)
        worlds_bx[k] = worlds_goal(worlds_row(k)), worlds_bv[k] = 0;
    for (int k = 0; k < MOTES; k++) {
        typeof(&worlds_m[0]) p = &worlds_m[k];
        p->x = k < HANG ? p->hx : worlds_seam(p->hy, NULL) + p->hx, p->y = p->hy, p->vx = p->vy = 0;
    }
    return true;
}
static bool worlds_shake(float dt) {
    worlds_now += dt;
    int now0 = worlds_at++ & 63;
    worlds_past[now0][0] = worlds_now, worlds_past[now0][1] = worlds_px, worlds_past[now0][2] = worlds_py;
    if (lg_flick(1e9f, .2f))
        worlds_wish = .6f;
    if (worlds_wish <= 0 || worlds_act >= 0)
        return false;
    worlds_wish -= dt;
    float path = 0, x = worlds_px, y = worlds_py, px = 0, py = 0;
    int turns = 0, n = MIN(worlds_at, 63);
    for (int k = 1; k < n; k++) {
        const float *p = worlds_past[(now0 - k) & 63];
        if (worlds_now - p[0] > .50f)
            break;
        float dx = x - p[1], dy = y - p[2], l = hypotf(dx, dy);
        if (l > PW * .004f) {
            turns += px * dx + py * dy < -.3f * l, px = dx / l, py = dy / l;
            path += l;
        }
        x = p[1], y = p[2];
    }
    const float *last1 = worlds_past[(now0 - 1) & 63], net = hypotf(worlds_px - x, worlds_py - y);
    bool calm = hypotf(worlds_px - last1[1], worlds_py - last1[2]) < PW * .004f;
    if (path < PW * .10f || net > path * .25f || !((calm && turns > 0) || turns > 1))
        return false;
    worlds_wish = 0;
    return true;
}
static void worlds_burn(const worlds_S *s, float d, float hot, float *o) {
    float e = d + s->off * mixf(12, 52, s->leaf), hard = step3(-4, 5, e), out = mixf(step3(-46, 4, e), hard, s->body), in = mixf(step3(-6, 14, e) * (.34f + .66f * step3(20, 170, e)), hard, s->body), lum = s->a[0] * .4f + s->a[1] * .45f + s->a[2] * .15f;
    float core = expf(-sq(e / mixf(4.2f, 3.0f, s->body))), mid = expf(-fabsf(e) / 8.5f), halo = expf(-fabsf(d) / 40), sear = e < 0 ? expf(e / mixf(12, 24, s->leaf)) * (.35f + .65f * s->leaf) : 0, soot = e > 0 ? 1 - .72f * expf(-e / 36) : 1, live = e > 0 ? expf(-e / 42) * (.12f + .88f * s->leaf) * sat(.65f - s->off) : 0;
    static const float burnt[] = {1.35f, .55f, .16f}, white[] = {1.55f, 1.06f, .42f}, flame[] = {.80f, .23f, .03f}, red[] = {.10f, .022f, .005f}, pink[] = {.115f, .040f, .034f}, coal[] = {.66f, .16f, .02f};
    hot *= .85f + .15f * s->body;
    for (int z = 0; z < 3; z++) {
        float a = mixf(s->a[z], lum * burnt[z], sear), b = s->b[z] * soot + live * coal[z];
        o[z] = a * (1 - out) + b * in + (core * white[z] + mid * flame[z]) * hot + halo * (e > 0 ? red[z] : pink[z]);
    }
}
static void worlds(bool first) {
    float dt = lg_clock(first);
    if (first) {
        worlds_bake(), worlds_motes();
        worlds_px = mx, worlds_py = my, worlds_sign = 1, worlds_act = -1, worlds_calm = 9, worlds_wish = worlds_now = 0, worlds_at = 0, worlds_rest = false;
        worlds_settle();
    }
    float part = ease(.53f), px = first ? mx : lx + (mx - lx) / part, py = first ? my : ly + (my - ly) / part, move = hypotf(px - worlds_px, py - worlds_py);
    if (mx == lx && my == ly)
        px = mx, py = my;
    if (move > 0) {
        worlds_rest = false;
        if (move > .2f)
            worlds_calm = 0;
    }
    worlds_px = px, worlds_py = py;
    if (worlds_shake(dt)) {
        worlds_act = 0, worlds_calm = 0, worlds_rest = false, worlds_cx = px, worlds_cy = py, worlds_r = -70 * worlds_q;
        worlds_far = hypotf(fmaxf(px, PW - px), fmaxf(py, PH - py));
    }
    if (worlds_act >= 0 && worlds_act < .30f)
        worlds_cx += (px - worlds_cx) * (1 - expf(-dt * 14)), worlds_cy += (py - worlds_cy) * (1 - expf(-dt * 14));
    if (worlds_rest && !first)
        return;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        worlds_step(fminf(left, .0167f));
    worlds_rest = worlds_settle();
    const float q = worlds_q, reach = 1 / sq(.17f * PH), here = 1 / sq(.13f * PH);
#define WAVE(i, j) worlds_s[(size_t)((j) * SY + 1) * GW * SX + (i) * SX].wave
    float tx0 = fminf(fmaxf(px / CW - .25f, 0), GW - 1.001f), ty0 = fminf(fmaxf(py / CH - .5f, 0), GH - 1.001f);
    int ti = tx0, tj = ty0;
    tx0 -= ti, ty0 -= tj;
    float calm0 = mixf(mixf(WAVE(ti, tj), WAVE(MIN(ti + 1, GW - 1), tj), tx0), mixf(WAVE(ti, MIN(tj + 1, GH - 1)), WAVE(MIN(ti + 1, GW - 1), MIN(tj + 1, GH - 1)), tx0), ty0);
    for (int j = 0, k = 0; j < GH; j++) {
        float y = (j + .5f) * CH, edge = worlds_seam(y, NULL), k0 = (worlds_seam(y + CH, NULL) - worlds_seam(y - CH, NULL)) / (2 * CH), slope = 1 / sqrtf(1 + k0 * k0);
        for (int i = 0; i < GW; i++, k++) {
            const worlds_C *c = worlds_c + k;
            float x = (i + .5f) * CW, d = worlds_side(x, y, edge, slope) / q, r1 = (sq(x - px) + sq(y - py)) * here, shift = r1 < 9 ? calm0 * expf(-r1) : 0, away, o[3];
            char g;
            d = fabsf(d) > 420 ? d : d + WAVE(i, j) - shift, away = fabsf(d);
            if (away > 210) {
                const float *v = d > 0 ? c->b : c->a;
                g = d > 0 ? c->gb : c->ga, o[0] = v[0], o[1] = v[1], o[2] = v[2];
            } else {
                float s[6][3];
                for (int e = 0; e < 6; e++) {
                    const worlds_S *w = worlds_s + (size_t)(j * SY + e / SX) * GW * SX + i * SX + e % SX;
                    float ex = (e % 2 - .5f) * .5f * CW, ey = (e / 2 - 1) * CH / 3.f;
                    worlds_burn(w, worlds_side(x + ex, y + ey, edge + ey * k0, slope) / q + w->wave - shift, field[0][k], s[e]);
                }
                g = worlds_glyph((const float(*)[3])s, grain[k], c->calm, o);
            }
            float glow = expf(-away / 95) * (d > 0 ? .30f + .4f * c->tree : .85f), r2 = (sq(x - px) + sq(y - py)) * reach, near = 1 / ((1 + r2) * (1 + r2)), l = 1 / sqrtf(1 + r2);
            float turn1 = ((px - x) * c->nx - (py - y) * c->ny) / (.17f * PH) * l, lamp0 = near * (.45f + c->tree * (.35f + .9f * fmaxf(0, turn1))), dust = (grain[k] - .5f) * .012f;
            o[0] = o[0] * (1 + glow * 1.15f + lamp0) + dust, o[1] = o[1] * (1 + glow * .50f + lamp0 * .85f) + dust, o[2] = o[2] * (1 + glow * .22f + lamp0 * .80f) + dust;
            float top = fmaxf(o[0], fmaxf(o[1], o[2])), over = top > 1 ? 1 / top : 1, pale = .12f * sat(top - 1);
            for (int z = 0; z < 3; z++)
                o[z] = mixf(o[z] * over, 1, pale);
            cell(i, j, g, o[0], o[1], o[2]);
        }
    }
    for (int k = 0; k < MOTES; k++) {
        if (rand1(k + 4000) * 13000 > GW * GH)
            continue;
        const typeof(worlds_m[0]) *p = &worlds_m[k];
        float fast = hypotf(p->vx, p->vy), b = .55f + .45f * p->size;
        for (int t = fast > .30f * PH ? 3 : 0; t >= 0; t--) {
            float x = p->x - p->vx * .010f * t, y = p->y - p->vy * .010f * t, f = b * (1 - .22f * t);
            int i = (int)floorf(x / CW), j = (int)floorf(y / CH);
            if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH || y < .07f * PH || (k < HANG && worlds_c[j * GW + i].tree > .3f && p->size < .6f))
                continue;
            float d = worlds_side(x, y, worlds_seam(y, NULL), 1) / q + WAVE(i, j) - calm0 * expf(-(sq(x - px) + sq(y - py)) * here), heat = expf(-fabsf(d) / 60);
            float c[3] = {f, f * mixf(.64f, .62f, heat), f * mixf(.82f, .26f, heat)};
            if (d >= 0 && (k >= HANG || k % 5 == 0))
                c[0] = f * 1.1f + heat * .3f, c[1] = f * .42f + heat * .32f, c[2] = f * .08f + heat * .08f;
            else if (d >= 0)
                c[0] = f * .66f + heat * .4f, c[1] = f * .50f + heat * .14f, c[2] = f * .44f;
            if (t) {
                uint32_t old = cells[j * GW + i];
                for (int z = 0; z < 3; z++)
                    c[z] = c[z] * .55f + (old >> (16 - 8 * z) & 255) / 255.f;
                tone(c, c + 1, c + 2), cell(i, j, (char)(old >> 24), c[0], c[1], c[2]);
            } else
                cell(i, j, "*o*+"[k & 3], c[0], c[1], c[2]);
        }
    }
}
#undef WAVE
#undef U
#undef SX
#undef SY
#undef NMAX
#undef AMAX
#undef GXN
#undef GYN
#undef GZN
#undef GRID
#undef DOT
#undef UNIT
#undef NODES
#undef HANG
#undef SPARK
#undef MOTES
