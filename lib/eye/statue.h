#include <stddef.h>
#define LOCKS 320
#define KNOTS 13
#define HEAD .88f
#define SHARDS 170
#define PLACES 5
#define WIDE 520
#define VIEW 208.f
#define BIG 52
#define NX 112
#define NY 96
#define NZ 74
#define PER 44.f
#define X0 -1.10f
#define Y0 -1.02f
#define Z0 -.72f
#define FAR 5.f
#define BACK -.35f
#define MIDX .17f
#define MIDY .03f
#define ROAR .80f
#define TILT .32f
#define BURST 1.12f
#define SX 4
#define SY 3
#define QEDGE 10
#define QJAW 12
#define OX 13
#define QROWS 18
#define DOT statue_dot
#define UNIT statue_unit
#define CROSS statue_cross
typedef struct {
    V3 k[KNOTS], g[KNOTS], n[KNOTS], c;
    float w, h, r;
} statue_Lock;
typedef struct {
    V3 p, n, home;
    float ao, sh, al, eye, edge, wall, jaw, soft, f1, f2;
    int id;
} statue_V;
typedef float statue_S __attribute__((vector_size(16)));
typedef struct {
    statue_S s;
    float x, y, pad[2];
} statue_P;
typedef struct {
    statue_V *v;
    float *q;
    int *t, nv, nt, capv, capt, from[SHARDS + 1][2];
} statue_Mesh;
typedef struct {
    V3 c, axis, way;
    float w, deep, size, spin, u[PLACES];
} statue_Shard;
typedef struct {
    V3 at;
    float cy, sy, cp, sp, far, loose, gold;
} statue_Eye;
static const float statue_spot[PLACES][2] = {{.62f, .45f}, {.27f, .58f}, {.80f, .62f}, {.42f, .30f}, {.16f, .36f}};
static statue_Mesh statue_mesh[2];
static statue_Shard statue_shard[SHARDS];
static float *statue_grid;
static short *statue_who;
static const char statue_set[] = " .:-=+*o$#%&8@'`,;\"~^_/\\|!()<>";
static const char statue_even[] = " .,:;+*%$#&8@";
static float statue_ink[sizeof statue_set][7], statue_ramp[sizeof statue_even], statue_tint[SHARDS];
static unsigned char statue_pick[256];
static statue_S *statue_s;
static unsigned char *statue_of;
static float *statue_bent;
static statue_P *statue_p;
static int statue_box[4], statue_place;
static float statue_was[2], statue_last[2], statue_home[2], statue_way[2], statue_turn[3], statue_slow, statue_path, statue_wide, statue_wait, statue_calm, statue_act;
static bool statue_done;
static float statue_u, statue_cy, statue_hx, statue_hy, statue_at[2], statue_v[2], statue_grip, statue_blow, statue_jaw, statue_gold, statue_loose;
static uint32_t statue_seed;
static const V3 statue_key = {-.55f, .62f, .56f}, statue_rim = {.84f, .25f, -.48f};
static statue_Lock statue_lock[LOCKS];
static int statue_locks, statue_beard;
static float statue_yaw[2];

static float statue_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 statue_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(statue_dot(a, a) + 1e-12f)); }
static V3 statue_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static float statue_cap(V3 p, V3 a, V3 b, float ra, float rb) {
    V3 d = add3(b, a, -1), q = add3(p, a, -1);
    float t = sat(DOT(q, d) / DOT(d, d));
    q = add3(q, d, -t);
    return sqrtf(DOT(q, q)) - mixf(ra, rb, t);
}
static V3 statue_out(V3 p) {
    p = add3((V3){0}, p, HEAD);
    return (V3){p.x * statue_yaw[0] + p.z * statue_yaw[1] - .04f, p.y + .22f, -p.x * statue_yaw[1] + p.z * statue_yaw[0]};
}
static V3 statue_in(V3 p) {
    p.x += .04f, p.y -= .22f;
    return add3((V3){0}, (V3){p.x * statue_yaw[0] - p.z * statue_yaw[1], p.y, p.x * statue_yaw[1] + p.z * statue_yaw[0]}, 1 / HEAD);
}
static V3 statue_hinge(V3 p, float open) {
    float c = cosf(open), s = sinf(open), y = p.y + .50f, z = p.z + .12f;
    return (V3){p.x, y * c + z * s - .50f, -y * s + z * c - .12f};
}
static float statue_chin(V3 p, float open) {
    V3 j = statue_hinge(p, open);
    float X = fabsf(p.x), low = ell(fmaxf(X - .035f, 0), j.y + .760f, j.z - .49f, .120f, .135f, .235f);
    j.x = X;
    return smin(low, statue_cap(j, (V3){.14f, -.72f, .42f}, (V3){.34f, -.44f, -.02f}, .12f, .17f), .12f);
}
static float statue_mask(V3 at, float open) {
    V3 p = open > 0 ? statue_hinge(at, -TILT) : at;
    float X = fabsf(p.x), y = p.y, z = p.z;
    V3 m = {X, y, z}, f = {fmaxf(X - .065f, 0), y, z};
    float d = ell(X, y - .13f, z + .16f, .455f, .37f, .48f);
    d = smin(d, statue_cap(f, (V3){0, .26f, .18f}, (V3){0, -.30f, .70f}, .15f, .105f), .16f);
    d = smin(d, ell(X - .30f, y + .10f, z - .08f, .21f, .25f, .32f), .10f);
    d = smin(d, statue_cap(m, (V3){.12f, .105f, .455f}, (V3){.37f, .18f, .23f}, .075f, .075f), .07f);
    d = smin(d, statue_cap(m, (V3){.16f, -.38f, .50f}, (V3){.32f, -.24f, .05f}, .17f, .20f), .10f);
    d = smin(d, ell(X, y + .45f, z - .42f, .29f, .20f, .40f), .10f);
    d = smin(d, ell(X - .140f, y + .490f, z - .60f, .172f, .135f, .235f), .06f);
    d = smax(d, -ell(X - .240f, y - .005f, z - .50f, .115f, .062f, .12f), .06f);
    V3 e = {X - .232f, y - .004f, z - .335f};
    float ball = sqrtf(DOT(e, e)), u = e.x * .95f + e.y * .30f, v = e.y * .95f - e.x * .30f;
    float lid = smax(ball - .114f - .018f * step3(-.02f, .05f, v), .044f * (1 - hypotf(u / .108f, v / .047f)), .012f);
    d = smin(d, lid, .05f);
    d = fminf(d, smax(ball - .090f, .030f - hypotf(u + .006f, v - .006f), .012f));
    float t = (y + .45f) / .15f, nose = smax(smax(X - mixf(.040f, .165f, sat(t)), fabsf(y + .345f) - .090f, .05f), fabsf(z - .755f - (y + .345f) * .42f) - .085f, .06f);
    d += .012f * expf(-sq((y + .245f) / .022f)) * step3(.24f, .15f, X) * step3(.5f, .65f, z);
    d = smin(d, nose, .035f);
    d = smax(d, -ell(X - .085f, y + .365f - .25f * (X - .085f), z - .87f, .046f, .026f, .07f), .02f);
    d += .030f * expf(-sq(X / .020f)) * step3(-.40f, -.44f, y) * step3(.5f, .6f, z);
    float low = statue_chin(at, open > 0 ? open - TILT : 0);
    d = smin(d, low, .018f);
    if (open > 0) {
        V3 h = statue_hinge(at, open * .5f - TILT), j = statue_hinge(at, open - TILT);
        h.x = j.x = X;
        d = smax(d, -ell(X, h.y + .65f, h.z - .44f, .155f, .03f + .24f * open, .44f), .03f);
        d = smin(d, ell(X, j.y + .665f - .10f * sq(X / .09f) * .3f, j.z - .42f, .095f, .032f, .25f), .02f);
        d = fminf(d, fminf(statue_cap(m, (V3){.105f, -.56f, .735f}, (V3){.098f, -.745f, .755f}, .036f, .007f), statue_cap(j, (V3){.088f, -.69f, .665f}, (V3){.088f, -.545f, .69f}, .032f, .007f)));
    }
    d += .022f * expf(-sq((X - .035f) / .02f)) * step3(.02f, .12f, y) * step3(.32f, .2f, y);
    V3 r = {X - .50f, y - .47f, z + .02f};
    r = (V3){r.x * .8f - r.z * .6f, r.y, r.x * .6f + r.z * .8f};
    float ear = smax(ell(r.x, r.y, r.z, .15f, .17f, .09f), -ell(r.x + .01f, r.y + .02f, r.z - .10f, .10f, .12f, .08f), .03f);
    return smin(d, ear, .06f);
}
static float statue_mass(V3 p) {
    V3 q = statue_in(p);
    float d = ell(q.x, q.y + .04f, q.z + .46f, .90f, .80f, .56f) * HEAD;
    d = smin(d, ell(p.x - .08f, p.y + .26f, p.z + .22f, .80f, .54f, .36f), .22f);
    return smin(d, ell(p.x - .08f, p.y + .72f, p.z + .06f, .56f, .52f, .36f), .22f);
}
static V3 statue_grad(V3 p) {
    const float e = .01f;
    float a = statue_mass((V3){p.x + e, p.y - e, p.z - e}), b = statue_mass((V3){p.x - e, p.y - e, p.z + e}), c = statue_mass((V3){p.x - e, p.y + e, p.z - e}), d = statue_mass((V3){p.x + e, p.y + e, p.z + e});
    return UNIT((V3){a - b - c + d, -a - b + c + d, -a + b - c + d});
}
static void statue_hair(V3 a, V3 d, float len, float w, float h, float curl, float fall, float lift) {
    if (statue_locks >= LOCKS)
        return;
    statue_Lock *l = statue_lock + statue_locks++;
    V3 lo = a, hi = a, p = a;
    d = UNIT(d), l->w = w, l->h = h;
    for (int i = 0; i < KNOTS; i++) {
        float t = i / (KNOTS - 1.f), up = h * (.15f + .75f * sinf(t * 2.7f)) + lift * t * t;
        V3 n = statue_grad(p);
        for (int k = 0; k < 2; k++)
            p = add3(p, n, up - statue_mass(p));
        l->k[i] = p, l->n[i] = n;
        lo = (V3){fminf(lo.x, p.x), fminf(lo.y, p.y), fminf(lo.z, p.z)}, hi = (V3){fmaxf(hi.x, p.x), fmaxf(hi.y, p.y), fmaxf(hi.z, p.z)};
        V3 g = add3(d, (V3){0, -1, 0}, fall * t * 1.6f), s;
        g = UNIT(add3(g, n, -DOT(g, n))), s = CROSS(g, n);
        g = UNIT(add3(g, s, curl * cosf(t * 5.2f - .3f)));
        p = add3(p, g, len / (KNOTS - 1));
    }
    for (int i = 0; i < KNOTS; i++)
        l->g[i] = UNIT(add3(l->k[MIN(i + 1, KNOTS - 1)], l->k[MAX(i - 1, 0)], -1));
    l->c = add3(add3((V3){0}, lo, .5f), hi, .5f), l->r = 0;
    for (int i = 0; i < KNOTS; i++) {
        V3 q = add3(l->k[i], l->c, -1);
        l->r = fmaxf(l->r, sqrtf(DOT(q, q)));
    }
    l->r += fmaxf(w, h);
}
static void statue_plan(void) {
    statue_locks = 0, statue_yaw[0] = cosf(-.46f), statue_yaw[1] = sinf(-.46f);
    static const float ring[5][6] = {{17, .46f, .10f, .46f, .120f, .085f}, {18, .64f, 0, .56f, .140f, .100f}, {19, .80f, -.14f, .62f, .155f, .110f}, {19, .92f, -.38f, .64f, .160f, .110f}, {15, .96f, -.66f, .62f, .16f, .10f}};
    V3 o = statue_out((V3){0});
    for (int r = 4; r >= 0; r--)
        for (int i = 0; i < (int)ring[r][0]; i++) {
            const float *q = ring[r];
            int id = r * 40 + i;
            float f = (i + .5f * (r & 1) + .45f * (rand1(id * 5 + 1) - .5f)) * tau / q[0], s = sinf(f), c = cosf(f), side = s > 0 ? 1 : -1;
            if (r == 0 && fabsf(fabsf(s) - .72f) < .14f && c > 0)
                continue;
            float up = step3(.2f, .9f, c);
            V3 a = statue_out((V3){q[1] * s, c > 0 ? q[1] * c * .84f : (q[1] + .20f) * c, q[2]}), d = add3(statue_out((V3){s + .45f * side * up, c, -.5f}), o, -1);
            statue_hair(a, d, q[3] * HEAD * (.80f + .45f * rand1(id * 5 + 2)), q[4] * HEAD * (.70f + .6f * rand1(id * 5 + 3)), q[5] * HEAD, side * (.55f + .6f * rand1(id * 5 + 4)) * (i % 4 == 1 ? -1 : 1), .30f + 1.0f * (1 - up), (const float[]){.06f, .10f, .15f, .22f, .28f}[r] * (.5f + rand1(id * 7)));
        }
    for (int r = 3; r >= 0; r--)
        for (int i = 0; i < 6; i++) {
            int id = 220 + r * 12 + i;
            float u = (i + .5f * (r & 1) + .4f * (rand1(id * 5) - .5f)) / 5.5f * 2 - .95f;
            V3 a = {.08f + u * .62f, -.36f - .17f * r - .05f * u * u, .40f};
            statue_hair(a, (V3){u * .35f, -1, .02f}, .46f + .16f * rand1(id * 5 + 1), .095f + .035f * rand1(id * 5 + 2), .100f, (u > 0 ? 1 : -1) * (.7f + .8f * rand1(id * 5 + 3)), .2f, .09f);
        }
    statue_beard = statue_locks;
    for (int i = 0; i < 7; i++) {
        float u = (i - 3) / 3.f;
        statue_Lock *l = statue_lock + statue_locks;
        V3 a = {u * .17f, -.86f - .02f * (i & 1), .62f - .16f * u * u};
        statue_hair(statue_out(a), (V3){0, -1, 0}, .2f, .040f, .034f, 0, 0, 0);
        for (int k = 0; k < KNOTS; k++) {
            float t = k / (KNOTS - 1.f), g = .30f + .10f * (1 - u * u);
            l->k[k] = statue_out((V3){a.x + u * .06f * t + .03f * sinf(t * 5 + i * 2.1f), a.y - g * t, a.z - .22f * t * t});
            l->n[k] = UNIT(add3(statue_out((V3){u, 0, 1}), o, -1));
        }
        for (int k = 0; k < KNOTS; k++)
            l->g[k] = UNIT(add3(l->k[MIN(k + 1, KNOTS - 1)], l->k[MAX(k - 1, 0)], -1));
        l->c = l->k[KNOTS / 2], l->r = .22f;
    }
    for (int i = 0; i < 700 && statue_locks < LOCKS; i++) {
        float y = 1 - (i * 7 % 700 + .5f) / 350, a = i * 2.39996f, r = sqrtf(1 - y * y), near = 9;
        V3 p = {.05f + r * cosf(a) * 1.1f, y * 1.1f - .05f, fabsf(r * sinf(a))}, c = statue_out((V3){0, -.1f, 0}), n = {0};
        for (int k = 0; k < 6; k++)
            n = statue_grad(p), p = add3(p, n, -statue_mass(p));
        if (n.z < -.35f || p.y < -.85f || statue_mask(statue_in(p), 0) < .05f)
            continue;
        for (int q = 0; q < statue_locks; q++)
            for (int k = 0; k < KNOTS - 3; k++) {
                V3 e = add3(p, statue_lock[q].k[k], -1);
                near = fminf(near, sqrtf(DOT(e, e)) - statue_lock[q].w);
            }
        if (near < .022f)
            continue;
        V3 d = add3(UNIT(add3(p, c, -1)), (V3){0, -1, 0}, .2f + .8f * step3(.5f, -.1f, p.y));
        statue_hair(add3(p, UNIT(d), -.10f), d, .40f + .2f * rand1(i), .105f + .04f * rand1(i + 9), .080f, (p.x > 0 ? 1 : -1) * (.4f + .7f * rand1(i + 5)), .6f, .05f);
    }
}
static float statue_curl(const statue_Lock *l, V3 p) {
    float best = 1e9f, at = 0;
    V3 o = {0}, g = {0};
    V3 m = {0};
    for (int i = 0; i < KNOTS - 1; i++) {
        V3 d = add3(l->k[i + 1], l->k[i], -1), q = add3(p, l->k[i], -1);
        float t = sat(DOT(q, d) / DOT(d, d));
        q = add3(q, d, -t);
        float e = DOT(q, q);
        if (e < best)
            best = e, at = (i + t) / (KNOTS - 1), o = q, g = add3(add3((V3){0}, l->g[i], 1 - t), l->g[i + 1], t), m = add3(add3((V3){0}, l->n[i], 1 - t), l->n[i + 1], t);
    }
    g = UNIT(g);
    V3 n = UNIT(add3(m, g, -DOT(m, g))), s = CROSS(g, n);
    float in = at > 0 && at < 1 ? 0 : 1, u = DOT(o, s), v = DOT(o, n), e = DOT(o, g) * in, w = l->w * (.45f + .55f * step3(0, .35f, at)) * powf(fmaxf(0, 1 - at), .62f) * 1.2f + .005f, h = l->h * (.6f + .4f * step3(0, .2f, at)) * (1 - .7f * at * at);
    float a = u / w, k = sqrtf(a * a + sq(v / h) + sq(e / .01f) * .02f);
    return (k - 1) * fminf(w, h) * (k > 1 ? .9f : .7f) + .08f * h * cosf(a * 6.6f + sinf(at * 5)) * sat(v / h * 2) * (1 - at);
}
static float statue_lion(V3 p, float open) {
    V3 q = statue_in(p);
    V3 b = open > 0 ? statue_out(statue_hinge(q, open - TILT)) : p;
    float d = statue_mass(p), face = statue_mask(q, open) * HEAD, near = fminf(d, face), hair = 1e9f;
    for (int i = 0; i < statue_locks; i++) {
        const statue_Lock *l = statue_lock + i;
        V3 at = i >= statue_beard && i < statue_beard + 7 ? b : p, o = add3(at, l->c, -1);
        float far = sqrtf(DOT(o, o)) - l->r;
        if (far > .02f + fminf(hair, near))
            continue;
        hair = smin(hair, statue_curl(l, at), .008f);
    }
    d = smin(d, hair, .012f);
    if (open > 0)
        d = smax(d, .06f - statue_chin(q, open - TILT) * HEAD, .04f), d = smax(d, .02f - ell(q.x, q.y + .72f, q.z - .62f, .20f, .30f, .40f) * HEAD, .04f);
    d = smin(d, face, .02f);
    float rough = .05f * (noise(p.x * 5 + 9, p.z * 5 + 9) - .5f) + .025f * (noise(p.x * 14 + 9, p.z * 14 + 5) - .5f);
    return smax(d, -.93f - p.y + rough + .06f * p.x, .015f);
}

static float statue_look(V3 p) {
    float x = fminf(fmaxf((p.x - X0) * PER, 0), NX - 1.01f), y = fminf(fmaxf((p.y - Y0) * PER, 0), NY - 1.01f), z = fminf(fmaxf((p.z - Z0) * PER, 0), NZ - 1.01f);
    int i = x, j = y, k = z;
    x -= i, y -= j, z -= k;
    const float *a = statue_grid + ((size_t)k * NY + j) * NX + i, *b = a + NX * NY;
    float c = (a[0] * (1 - x) + a[1] * x) * (1 - y) + (a[NX] * (1 - x) + a[NX + 1] * x) * y;
    return mixf(c, (b[0] * (1 - x) + b[1] * x) * (1 - y) + (b[NX] * (1 - x) + b[NX + 1] * x) * y, z);
}
static void statue_bake(float open) {
    const float half = 2 / PER * 2.4f;
    V3 mouth = statue_out((V3){0, -.75f, .35f});
    for (int c = 0; c < NZ; c += 4)
        for (int b = 0; b < NY; b += 4)
            for (int a = 0; a < NX; a += 4) {
                V3 m = {X0 + (a + 1.5f) / PER, Y0 + (b + 1.5f) / PER, Z0 + (c + 1.5f) / PER}, q = add3(m, mouth, -1);
                if (open > 0 && DOT(q, q) > sq(1.15f))
                    continue;
                float d = statue_lion(m, open);
                bool near = fabsf(d) < half + .02f;
                for (int k = c; k < MIN(c + 4, NZ); k++)
                    for (int j = b; j < MIN(b + 4, NY); j++)
                        for (int i = a; i < MIN(a + 4, NX); i++)
                            statue_grid[((size_t)k * NY + j) * NX + i] = near ? statue_lion((V3){X0 + i / PER, Y0 + j / PER, Z0 + k / PER}, open) : d;
            }
}
static float statue_fit(const statue_Shard *s, V3 p) {
    V3 d = add3(p, s->c, -1);
    return sqrtf(DOT(d, d)) - s->w;
}
static V3 statue_warp(V3 p) {
    float a = p.x * 6 + p.z * 3 + 20, b = p.y * 6 - p.z * 2 + 20;
    return (V3){p.x + .075f * (noise(a, b) - .5f) + .03f * (noise(a * 3, b * 3) - .5f), p.y + .075f * (noise(a + 40, b) - .5f) + .03f * (noise(a * 3 + 40, b * 3) - .5f), p.z};
}
static void statue_rate(statue_V *v) {
    V3 p = statue_warp(v->home);
    int two = 0;
    v->f1 = v->f2 = 1e9f;
    for (int i = 0; i < SHARDS; i++) {
        float f = statue_fit(statue_shard + i, p);
        if (f < v->f1)
            v->f2 = v->f1, v->f1 = f, two = v->id, v->id = i;
        else if (f < v->f2)
            v->f2 = f, two = i;
    }
    v->soft = mixf(v->id < BIG && two < BIG ? 0 : .014f, .03f, step3(.50f, .62f, noise(v->home.x * 4 + 30, v->home.y * 4 + 70)));
}
static void statue_finish(statue_V *v, float open) {
    const float e = .006f;
    V3 p = v->p;
    float a = statue_lion((V3){p.x + e, p.y - e, p.z - e}, open), b = statue_lion((V3){p.x - e, p.y - e, p.z + e}, open), c = statue_lion((V3){p.x - e, p.y + e, p.z - e}, open), d = statue_lion((V3){p.x + e, p.y + e, p.z + e}, open);
    v->n = UNIT((V3){a - b - c + d, -a - b + c + d, -a + b - c + d});
    float ao = 0, w = 0, sh = 1;
    for (int k = 1; k <= 5; k++) {
        float h = .018f * k * k;
        ao += sat(statue_look(add3(p, v->n, h)) / h) / k, w += 1.f / k;
    }
    for (float h = .03f; h < 1.1f && sh > .01f;) {
        float q = statue_look(add3(add3(p, v->n, .012f), statue_key, h));
        sh = fminf(sh, q / h * 8), h += fmaxf(q * .8f, .015f);
    }
    v->ao = .16f + .84f * ao / w, v->sh = .20f + .80f * sat(sh), v->home = p;
    V3 q = statue_in(p);
    if (open > 0) {
        float low = step3(.12f, .02f, statue_chin(q, open - TILT)) * step3(-.12f, .15f, q.z), top = step3(.10f, .02f, statue_mask(q, open));
        low *= step3(.10f, -.02f, statue_hinge(q, open * .5f - TILT).y + .62f);
        v->jaw = open * low - TILT * fmaxf(top, low), v->home = statue_out(statue_hinge(q, v->jaw)), q = statue_hinge(q, -TILT);
    }
    float deep = 0;
    if (open > 0) {
        V3 h = statue_hinge(statue_in(p), open * .5f - TILT);
        deep = step3(.05f, -.02f, ell(h.x, h.y + .64f, h.z - .30f, .20f, .22f, .42f));
    }
    float vein = fbm(p.x * 1.7f + p.z + 9, p.y * 1.7f - p.z * .7f + 9), fine = fbm(p.x * 3.4f + 3, p.y * 3.4f + p.z * 2 + 3);
    v->al = 1 - .34f * expf(-fabsf(vein - .5f) * 26) * step3(.35f, .6f, fine) - .10f * step3(.4f, .75f, fine);
    float skin = step3(.05f, 0, statue_mask(statue_in(p), open) * HEAD), X = fabsf(q.x), top = sat((q.y + .45f) / .15f);
    v->al *= mixf(.70f, 1.12f, skin) * (1 - .52f * step3(.03f, -.02f, X - mixf(.045f, .165f, top)) * step3(-.245f, -.28f, q.y) * step3(-.47f, -.43f, q.y) * step3(.66f, .74f, q.z));
    v->al *= 1 - .45f * expf(-sq(X / .025f)) * step3(-.42f, -.45f, q.y) * step3(-.66f, -.60f, q.y) * step3(.5f, .6f, q.z);
    v->al *= 1 - .75f * deep;
    float ex = X - .232f, ey = q.y - .004f, eu = ex * .95f + ey * .30f, ev = ey * .95f - ex * .30f, almond = hypotf(eu / .112f, ev / .050f), iris = hypotf(eu + .004f, ev);
    v->eye = .10f * deep;
    if (q.z > .28f && q.z < .56f && almond < 3) {
        v->al *= 1 - .62f * step3(1.45f, 1.0f, almond);
        v->eye = step3(.062f, .026f, iris) * step3(1.15f, .9f, almond) + .06f * expf(-sq(almond / 1.5f));
    }
}
static int statue_add(statue_Mesh *m, statue_V v) {
    if (m->nv == m->capv && !(m->v = realloc(m->v, sizeof v * (size_t)(m->capv = m->capv * 2 + 4096))))
        exit(1);
    m->v[m->nv] = v;
    return m->nv++;
}
static void statue_face(statue_Mesh *m, int a, int b, int c) {
    if (m->nt + 3 > m->capt && !(m->t = realloc(m->t, sizeof(int) * (size_t)(m->capt = m->capt * 2 + 8192))))
        exit(1);
    m->t[m->nt++] = a, m->t[m->nt++] = b, m->t[m->nt++] = c;
}
static statue_V statue_blend(const statue_V *a, const statue_V *b, float t) {
    statue_V o = *a;
    const float *x = (const float *)a, *y = (const float *)b;
    float *z = (float *)&o;
    for (int i = 0; i < (int)(offsetof(statue_V, id) / sizeof(float)); i++)
        z[i] = mixf(x[i], y[i], t);
    return o;
}
static V3 statue_flat(V3 p) {
    float k = FAR / (FAR - p.z) * VIEW;
    return (V3){(p.x - MIDX) * k + WIDE / 2, (p.y - MIDY) * k + WIDE / 2, p.z};
}
static bool statue_span(const V3 *p, int *b, float *area) {
    *area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
    b[0] = MAX(0, (int)ceilf(fminf(p[0].x, fminf(p[1].x, p[2].x)))), b[1] = MIN(WIDE - 1, (int)floorf(fmaxf(p[0].x, fmaxf(p[1].x, p[2].x))));
    b[2] = MAX(0, (int)ceilf(fminf(p[0].y, fminf(p[1].y, p[2].y)))), b[3] = MIN(WIDE - 1, (int)floorf(fmaxf(p[0].y, fmaxf(p[1].y, p[2].y))));
    return fabsf(*area) > 1e-6f;
}
static void statue_view(const statue_Mesh *m) {
    float *z = malloc(sizeof(float) * WIDE * WIDE);
    if (!statue_who)
        statue_who = malloc(sizeof(short) * WIDE * WIDE);
    if (!z || !statue_who)
        exit(1);
    for (int k = 0; k < WIDE * WIDE; k++)
        z[k] = -1e9f, statue_who[k] = -1;
    for (int t = 0; t < m->nt; t += 3) {
        const statue_V *v[3] = {m->v + m->t[t], m->v + m->t[t + 1], m->v + m->t[t + 2]};
        V3 p[3] = {statue_flat(v[0]->p), statue_flat(v[1]->p), statue_flat(v[2]->p)};
        int b[4];
        float area;
        if (!statue_span(p, b, &area) || area < 0)
            continue;
        for (int j = b[2]; j <= b[3]; j++)
            for (int i = b[0]; i <= b[1]; i++) {
                float e0 = ((p[2].x - p[1].x) * (j - p[1].y) - (p[2].y - p[1].y) * (i - p[1].x)) / area, e1 = ((p[0].x - p[2].x) * (j - p[2].y) - (p[0].y - p[2].y) * (i - p[2].x)) / area, e2 = 1 - e0 - e1, h = e0 * p[0].z + e1 * p[1].z + e2 * p[2].z;
                if (e0 < 0 || e1 < 0 || e2 < 0 || h <= z[j * WIDE + i])
                    continue;
                z[j * WIDE + i] = h, statue_who[j * WIDE + i] = e0 > e1 && e0 > e2 ? v[0]->id : e1 > e2 ? v[1]->id : v[2]->id;
            }
    }
    free(z);
}
static int statue_owner(V3 p) {
    p = statue_flat(p);
    int i = p.x + .5f, j = p.y + .5f;
    return i < 0 || j < 0 || i >= WIDE || j >= WIDE ? -1 : statue_who[j * WIDE + i];
}
static int statue_rib(statue_Mesh *m, const statue_V *a, const statue_Shard *s) {
    statue_V v = *a;
    V3 back = UNIT(add3(v.p, (V3){MIDX, MIDY, FAR}, -1)), in = add3(s->c, v.p, -1);
    in = add3(in, back, -DOT(in, back));
    float g = noise(v.home.x * 17 + 40, v.home.y * 17 + s->w * 90), h = noise(v.home.x * 23 + 9, v.home.y * 23 + 60);
    v.eye = 0, v.ao = .55f + .45f * v.ao, v.sh = 1, v.wall = 1;
    v.n = UNIT(add3(add3(UNIT(in), back, .25f + 1.5f * (g - .5f)), (V3){h - .5f, g - .5f, 0}, 1.6f)), v.n = add3((V3){0}, v.n, -1);
    v.al = .60f;
    int first = statue_add(m, v);
    V3 p = add3(a->p, back, s->deep * (.35f + .3f * h)), q = add3(a->p, back, s->deep * (.8f + .4f * g));
    v.p = add3(p, in, .04f + .18f * g), v.p = statue_owner(v.p) == a->id ? v.p : add3(p, in, .03f), v.al = .45f + .30f * g;
    if (a->id < BIG)
        statue_add(m, v);
    v.p = add3(q, in, .30f + .25f * h), v.p = statue_owner(v.p) == a->id ? v.p : add3(q, in, .03f), v.al = .28f;
    statue_add(m, v);
    return first;
}
static void statue_wall(statue_Mesh *m, int a, int b, const statue_Shard *s) {
    V3 p = m->v[a].p, n = CROSS(add3(m->v[b].p, p, -1), add3(m->v[a + 1].p, p, -1));
    bool turn = DOT(n, add3(p, s->c, -1)) < 0;
    for (int j = 0; j < 1 + (m->v[a].id < BIG); j++)
        if (turn)
            statue_face(m, a + j, a + j + 1, b + j), statue_face(m, b + j, a + j + 1, b + j + 1);
        else
            statue_face(m, a + j, b + j, a + j + 1), statue_face(m, b + j, b + j + 1, a + j + 1);
}
static int *statue_find_seam(int *table, uint32_t a, uint32_t b) {
    uint32_t lo = MIN(a, b) + 1, hi = MAX(a, b) + 1, h = (lo * 73856093u ^ hi * 19349663u) >> 7;
    for (;; h++) {
        int *q = table + (h & 16383) * 4;
        if (!q[0])
            q[0] = lo, q[1] = hi;
        if (q[0] == (int)lo && q[1] == (int)hi)
            return q + 2;
    }
}
static float statue_dice(void) { return rand1(statue_seed++ * 7919u + 13); }
static void statue_seeds(const statue_V *v, int n) {
    static const float face[][4] = {{.235f, .04f, .40f, .115f}, {-.235f, .04f, .40f, .105f}, {0, -.33f, .80f, .10f}, {.15f, -.50f, .70f, .085f}, {-.15f, -.50f, .70f, .075f}, {0, -.80f, .60f, .10f}, {.02f, .30f, .30f, .10f}, {.36f, -.25f, .25f, .11f}, {0, .02f, .52f, .055f}, {-.36f, -.25f, .25f, .09f}, {.50f, .48f, .05f, .08f}};
    int have = 0;
    for (; have < (int)(sizeof face / sizeof *face); have++)
        statue_shard[have] = (statue_Shard){.c = statue_out((V3){face[have][0], face[have][1], face[have][2]}), .w = face[have][3]};
    for (int k = have; k < SHARDS; k++) {
        float big = k < BIG ? .085f + .05f * statue_dice() : k < 110 ? .035f + .03f * statue_dice() : 0, best = -1e9f;
        statue_Shard pick = {.w = big};
        for (int q = 0; q < 60; q++) {
            const statue_V *a = v + (int)(statue_dice() * (n - 1));
            if (a->n.z < .0f)
                continue;
            statue_Shard s = {.c = a->p, .w = big};
            float near = 9;
            for (int i = 0; i < k; i++)
                near = fminf(near, statue_fit(statue_shard + i, s.c) - big);
            near = k < 110 ? near : -fabsf(near - .05f);
            if (near > best)
                best = near, pick = s;
        }
        statue_shard[k] = pick;
    }
    for (int k = 0; k < SHARDS; k++)
        statue_shard[k].deep = .10f + .9f * statue_shard[k].w + .05f * statue_dice();
}
static bool statue_mine(const statue_V *a, const statue_V *b, const statue_V *c, int n, int need) {
    V3 p[3] = {statue_flat(a->p), statue_flat(b->p), statue_flat(c->p)};
    int q[4], own = 0, all = 0;
    float area;
    if (statue_span(p, q, &area))
        for (int j = q[2]; j <= q[3]; j++)
            for (int i = q[0]; i <= q[1]; i++) {
                float e0 = ((p[2].x - p[1].x) * (j - p[1].y) - (p[2].y - p[1].y) * (i - p[1].x)) / area, e1 = ((p[0].x - p[2].x) * (j - p[2].y) - (p[0].y - p[2].y) * (i - p[2].x)) / area;
                if (e0 >= 0 && e1 >= 0 && e0 + e1 <= 1)
                    all++, own += statue_who[j * WIDE + i] == n;
            }
    if (all < 2)
        return statue_owner(a->p) == n || statue_owner(b->p) == n || statue_owner(c->p) == n;
    return own * need >= all;
}
static void statue_prune(statue_Mesh *m) {
    enum { N = 260 };
    const float per = PER * 2;
    float *z = malloc(sizeof(float) * N * N);
    int *who = malloc(sizeof(int) * N * N), *map = malloc(sizeof(int) * (size_t)m->nv);
    unsigned char *seen = calloc(m->nt, 1);
    statue_V *keep = malloc(sizeof *keep * (size_t)m->nv);
    if (!z || !who || !map || !seen || !keep)
        exit(1);
    int nv = 0, nt = 0;
    for (int k = 0; k < N * N; k++)
        z[k] = -1e9f, who[k] = -1;
    for (int n = 0; n < SHARDS; n++) {
        const statue_Shard *s = statue_shard + n;
        int t0 = m->from[n][1], t1 = m->from[n + 1][1], v0 = m->from[n][0], v1 = m->from[n + 1][0];
        for (int w = 0; w < 21; w++) {
            float a = (w % 7 - 3) * .33f, b = (w / 7 - 1) * .55f, ca = cosf(a), sa = sinf(a), cb = cosf(b), sb = sinf(b);
            V3 r = {ca, 0, -sa}, f = {sa * cb, sb, ca * cb}, u = CROSS(f, r);
            int lo[2] = {N, N}, hi[2] = {-1, -1};
            for (int t = t0; t < t1; t += 3) {
                float x[3], y[3], d[3];
                for (int k = 0; k < 3; k++) {
                    V3 q = add3(m->v[m->t[t + k]].p, s->c, -1);
                    x[k] = DOT(q, r) * per + N / 2, y[k] = DOT(q, u) * per + N / 2, d[k] = DOT(q, f);
                }
                float area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
                if (area <= 1e-6f)
                    continue;
                int i0 = MAX(0, (int)ceilf(fminf(x[0], fminf(x[1], x[2])))), i1 = MIN(N - 1, (int)floorf(fmaxf(x[0], fmaxf(x[1], x[2]))));
                int j0 = MAX(0, (int)ceilf(fminf(y[0], fminf(y[1], y[2])))), j1 = MIN(N - 1, (int)floorf(fmaxf(y[0], fmaxf(y[1], y[2]))));
                lo[0] = MIN(lo[0], i0), lo[1] = MIN(lo[1], j0), hi[0] = MAX(hi[0], i1), hi[1] = MAX(hi[1], j1);
                for (int j = j0; j <= j1; j++)
                    for (int i = i0; i <= i1; i++) {
                        float e0 = (x[2] - x[1]) * (j - y[1]) - (y[2] - y[1]) * (i - x[1]), e1 = (x[0] - x[2]) * (j - y[2]) - (y[0] - y[2]) * (i - x[2]), e2 = area - e0 - e1;
                        if (e0 < 0 || e1 < 0 || e2 < 0)
                            continue;
                        float h = (e0 * d[0] + e1 * d[1] + e2 * d[2]) / area;
                        if (h > z[j * N + i])
                            z[j * N + i] = h, who[j * N + i] = t;
                    }
            }
            for (int j = lo[1]; j <= hi[1]; j++)
                for (int i = lo[0], k = j * N + i; i <= hi[0]; i++, k++) {
                    if (who[k] >= 0)
                        seen[who[k]] = 1;
                    z[k] = -1e9f, who[k] = -1;
                }
        }
        memset(map + v0, -1, sizeof(int) * (size_t)(v1 - v0));
        m->from[n][0] = nv, m->from[n][1] = nt;
        for (int t = t0; t < t1; t += 3)
            for (int k = 0; seen[t] && k < 3; k++) {
                int c = m->t[t + k];
                if (map[c] < 0)
                    keep[nv] = m->v[c], map[c] = nv++;
                m->t[nt++] = map[c];
            }
    }
    m->from[SHARDS][0] = nv, m->from[SHARDS][1] = nt;
    free(z), free(who), free(map), free(seen), free(m->v);
    m->v = keep, m->nv = nv, m->nt = nt, m->capv = 0;
}
static void statue_cut(statue_Mesh *o, float open) {
    static const int e3[3][3] = {{1, NX, NX * NY}, {NX, NX * NY, 1}, {NX * NY, 1, NX}};
    int *at = malloc(sizeof(int) * NX * NY * NZ);
    statue_Mesh m = {0};
    if (!at)
        exit(1);
    for (int k = 0, q = 0; k < NZ; k++)
        for (int j = 0; j < NY; j++)
            for (int i = 0; i < NX; i++, q++) {
                at[q] = -1;
                if (i == NX - 1 || j == NY - 1 || k == NZ - 1)
                    continue;
                float g[8];
                int in = 0;
                for (int c = 0; c < 8; c++)
                    g[c] = statue_grid[q + (c & 1) + (c >> 1 & 1) * NX + (c >> 2) * NX * NY], in += g[c] < 0;
                if (!in || in == 8)
                    continue;
                V3 p = {0};
                int hits = 0;
                for (int c = 0; c < 8; c++)
                    for (int d = 1; d < 8; d <<= 1)
                        if (!(c & d) && (g[c] < 0) != (g[c | d] < 0)) {
                            float t = g[c] / (g[c] - g[c | d]);
                            p.x += (c & 1) + (d == 1) * t, p.y += (c >> 1 & 1) + (d == 2) * t, p.z += (c >> 2) + (d == 4) * t, hits++;
                        }
                statue_V v = {.p = {X0 + (i + p.x / hits) / PER, Y0 + (j + p.y / hits) / PER, Z0 + (k + p.z / hits) / PER}};
                at[q] = statue_add(&m, v);
            }
    for (int i = 0; i < m.nv; i++)
        statue_finish(m.v + i, open);
    if (!(open > 0))
        statue_seeds(m.v, m.nv);
    for (int i = 0; i < m.nv; i++)
        statue_rate(m.v + i);
    for (int k = 1; k < NZ - 1; k++)
        for (int j = 1; j < NY - 1; j++)
            for (int i = 1; i < NX - 1; i++) {
                size_t q = ((size_t)k * NY + j) * NX + i;
                for (int d = 0; d < 3; d++) {
                    float a = statue_grid[q], b = statue_grid[q + e3[d][0]];
                    if ((a < 0) == (b < 0))
                        continue;
                    int c[4] = {at[q - e3[d][1] - e3[d][2]], at[q - e3[d][2]], at[q], at[q - e3[d][1]]};
                    if (c[0] < 0 || c[1] < 0 || c[2] < 0 || c[3] < 0)
                        continue;
                    if (m.v[c[0]].n.z < BACK && m.v[c[1]].n.z < BACK && m.v[c[2]].n.z < BACK && m.v[c[3]].n.z < BACK)
                        continue;
                    if (a < 0)
                        statue_face(&m, c[0], c[1], c[2]), statue_face(&m, c[0], c[2], c[3]);
                    else
                        statue_face(&m, c[0], c[2], c[1]), statue_face(&m, c[0], c[3], c[2]);
                }
            }
    free(at);
    statue_view(&m);
    int *map = malloc(sizeof(int) * (size_t)m.nv), *seams = malloc(sizeof(int) * 4 * 16384);
    if (!map || !seams)
        exit(1);
    free(o->v), free(o->t), *o = (statue_Mesh){0};
    for (int n = 0; n < SHARDS; n++) {
        const statue_Shard *s = statue_shard + n;
        o->from[n][0] = o->nv, o->from[n][1] = o->nt;
        memset(map, -1, sizeof(int) * (size_t)m.nv), memset(seams, 0, sizeof(int) * 4 * 16384);
        for (int t = 0; t < m.nt; t += 3) {
            const int *c = m.t + t;
            int own = (m.v[c[0]].id == n) + (m.v[c[1]].id == n) + (m.v[c[2]].id == n);
            if (!own)
                continue;
            if (own == 3 && !statue_mine(m.v + c[0], m.v + c[1], m.v + c[2], n, 2))
                continue;
            if (own == 3) {
                for (int k = 0; k < 3; k++)
                    if (map[c[k]] < 0)
                        map[c[k]] = statue_add(o, m.v[c[k]]), o->v[o->nv - 1].edge = m.v[c[k]].f2 - m.v[c[k]].f1;
                statue_face(o, map[c[0]], map[c[1]], map[c[2]]);
                continue;
            }
            int np = 0, nw = 0, id[4], w[2];
            for (int k = 0; k < 3; k++) {
                statue_V a = m.v[c[k]], b = m.v[c[(k + 1) % 3]];
                a.edge = a.id == n ? a.f2 - a.f1 : a.f1 - statue_fit(s, statue_warp(a.home)), b.edge = b.id == n ? b.f2 - b.f1 : b.f1 - statue_fit(s, statue_warp(b.home));
                bool ia = a.id == n, ib = b.id == n;
                if (ia && map[c[k]] < 0)
                    map[c[k]] = statue_add(o, a);
                if (ia)
                    id[np++] = map[c[k]];
                if (ia != ib) {
                    int *seam = statue_find_seam(seams, c[k], c[(k + 1) % 3]);
                    if (!seam[0]) {
                        statue_V x = statue_blend(&a, &b, sat(a.edge / (a.edge - b.edge + (a.edge == b.edge))));
                        x.id = n, x.edge = 0, seam[0] = statue_add(o, x) + 1, seam[1] = statue_rib(o, &x, s);
                    }
                    if (np < 4)
                        id[np++] = seam[0] - 1;
                    if (nw < 2)
                        w[nw++] = seam[1];
                }
            }
            bool shown = false;
            for (int k = 2; k < np; k++)
                if (statue_mine(o->v + id[0], o->v + id[k - 1], o->v + id[k], n, 9))
                    statue_face(o, id[0], id[k - 1], id[k]), shown = true;
            if (!shown)
                continue;
            if (m.v[c[0]].id == n && m.v[c[1]].id != m.v[c[2]].id && m.v[c[1]].id != n && m.v[c[2]].id != n) {
                for (int k = 0; k < 3; k++)
                    id[k] = statue_add(o, m.v[c[k]]), o->v[id[k]].edge = 0;
                statue_face(o, id[0], id[1], id[2]);
            }
            if (nw == 2)
                statue_wall(o, w[0], w[1], s);
        }
    }
    o->from[SHARDS][0] = o->nv, o->from[SHARDS][1] = o->nt;
    free(seams), free(map), free(m.v), free(m.t);
    statue_prune(o);
}
static void statue_pack(statue_Mesh *m) {
    free(m->q);
    if (!(m->q = calloc((size_t)m->nv * QROWS, sizeof(float))))
        exit(1);
    for (int n = 0; n < SHARDS; n++)
        for (int i = m->from[n][0]; i < m->from[n + 1][0]; i++) {
            const statue_V *v = m->v + i;
            V3 p = add3(v->p, statue_shard[n].c, -1);
            const float a[] = {p.x, p.y, p.z, v->n.x, v->n.y, v->n.z, v->ao, v->sh, v->al, v->eye, v->wall > 0 ? 9 : v->edge + v->soft, v->wall, v->jaw};
            for (int k = 0; k < OX; k++)
                m->q[(size_t)k * m->nv + i] = a[k];
        }
    free(m->v), m->v = NULL;
}
static statue_Eye statue_eye(float x, float y, float hx, float hy, float hold) {
    float ox = (x - hx) / statue_u, oy = (hy - y) / statue_u, l = hypotf(ox, oy), d = l * statue_u / PW, go = step3(.030f, .27f, d) * hold * (l > .01f ? 2.1f * tanhf(l / 2.1f) / l : 1), far = step3(.10f, .60f, d) * hold;
    float ya = ox * .10f * hold, pa = -oy * .09f * hold;
    return (statue_Eye){{ox * go, oy * go * .74f, FAR - 1.05f * far}, cosf(ya), sinf(ya), cosf(pa), sinf(pa), far, step3(.03f, .25f, d) * hold, 1 - step3(.010f, .075f, d)};
}
static V3 statue_spin(const statue_Eye *e, V3 c) {
    c = (V3){c.x, c.y * e->cp - c.z * e->sp, c.y * e->sp + c.z * e->cp};
    return (V3){c.x * e->cy - c.z * e->sy, c.y, c.x * e->sy + c.z * e->cy};
}
static V3 statue_put(const statue_Eye *e, const statue_Shard *s, float u) {
    float k = 1 / (1 - u);
    V3 c = statue_spin(e, (V3){s->c.x - MIDX, s->c.y - MIDY, s->c.z});
    return (V3){c.x * k, c.y * k, FAR + (c.z - FAR) * k};
}
static void statue_lay(int place) {
    static const float at[7][2] = {{.04f, .5f}, {.96f, .5f}, {.30f, .15f}, {.70f, .90f}, {.5f, .5f}, {.80f, .20f}, {.20f, .85f}};
    const float wide = PW * .5f / statue_u, high = statue_cy / statue_u, low = (statue_cy - PH) / statue_u;
    static float spot[SHARDS][7][3];
    statue_Eye eye[7];
    statue_seed = 4000 + place * 7777;
    for (int t = 0; t < 7; t++)
        eye[t] = statue_eye(at[t][0] * PW, at[t][1] * PH, statue_spot[place][0] * PW, statue_spot[place][1] * PH, 1);
    for (int i = 0; i < SHARDS; i++) {
        statue_Shard *a = statue_shard + i;
        float best = -1e9f, span = i < 11 ? .74f : 1, now0[7][3];
        for (int q = 0; q < 32; q++) {
            float u = mixf(-.56f, .54f, statue_dice()) * span, score = 9;
            for (int t = 0; t < 7; t++) {
                V3 o = statue_put(eye + t, a, u);
                float f = eye[t].at.z / fmaxf(.5f, eye[t].at.z - o.z), x = eye[t].at.x + (o.x - eye[t].at.x) * f, y = eye[t].at.y + (o.y - eye[t].at.y) * f, r = a->size * f / (1 - u);
                now0[t][0] = x, now0[t][1] = y, now0[t][2] = r;
                score = fminf(score, 1.2f + 4 * fminf(wide - r - fabsf(x), fminf(high - .20f - r - y, y - r - low)) - 1.5f * fmaxf(0, r - .42f));
                for (int j = 0; j < i; j++)
                    score = fminf(score, hypotf(x - spot[j][t][0], y - spot[j][t][1]) / (r + spot[j][t][2]));
            }
            if (score > best)
                best = score, a->u[place] = u, memcpy(spot[i], now0, sizeof now0);
        }
    }
}
static void statue_light(const float *restrict q, float *restrict o, size_t nv, int n, const float *g) {
    const float *px = q, *py = q + nv, *pz = q + nv * 2, *nx = q + nv * 3, *ny = q + nv * 4, *nz = q + nv * 5, *ao = q + nv * 6, *sh = q + nv * 7, *al = q + nv * 8, *ey = q + nv * 9, *wa = q + nv * 11;
    float *ox = o, *oy = o + nv, *oz = o + nv * 2, *oc = o + nv * 3, *ow = o + nv * 4;
    const float a0 = g[0], a1 = g[1], a2 = g[2], b0 = g[3], b1 = g[4], b2 = g[5], c0 = g[6], c1 = g[7], c2 = g[8], cz = g[9], dx = g[10], dy = g[11], ux = g[12], uy = g[13], tx0 = g[14], ty0 = g[15];
    const float lx0 = g[16], ly0 = g[17], lz0 = g[18], mx0 = g[19], my0 = g[20], mz0 = g[21], hx0 = g[22], hy0 = g[23], hz0 = g[24], tx1 = g[25], ty1 = g[26], tz1 = g[27], open = g[28], fade = g[29], shine = g[30];
    for (int i = 0; i < n; i++) {
        float x = a0 * px[i] + a1 * py[i] + a2 * pz[i], y = b0 * px[i] + b1 * py[i] + b2 * pz[i], z = c0 * px[i] + c1 * py[i] + c2 * pz[i], in = 1 / (cz - z > .3f ? cz - z : .3f);
        ox[i] = tx0 + dx * in + ux * x * in, oy[i] = ty0 + dy * in + uy * y * in, oz[i] = in;
        float key = lx0 * nx[i] + ly0 * ny[i] + lz0 * nz[i], rim = mx0 * nx[i] + my0 * ny[i] + mz0 * nz[i], hot = hx0 * nx[i] + hy0 * ny[i] + hz0 * nz[i], up = .5f + .5f * (tx1 * nx[i] + ty1 * ny[i] + tz1 * nz[i]);
        key = key > 0 ? key : 0, rim = rim > 0 ? rim : 0, hot = hot > 0 ? hot : 0;
        float a = ao[i] + (1 - ao[i]) * open * .5f, s = sh[i] + (1 - sh[i]) * open;
        hot *= hot, hot *= hot, hot *= hot, hot *= hot, key *= .30f + .70f * key;
        oc[i] = (al[i] * (key * s * (.15f + .85f * a) * 1.08f + a * (.05f + .17f * up)) + hot * s * a * .34f * (1 - wa[i])) * fade;
        ow[i] = al[i] * rim * rim * a * (.80f - .45f * wa[i]) * fade + ey[i] * shine * 1.5f;
    }
}
static void statue_tri(const statue_P *a, const statue_P *b, const statue_P *c, int id) {
    float ax = a->x, ay = a->y, bx = b->x - ax, by = b->y - ay, cx = c->x - ax, cy = c->y - ay, area = bx * cy - by * cx;
    if (!(area < -1e-4f))
        return;
    int w = GW * SX, h = GH * SY;
    float x0 = ax + fminf(0, fminf(bx, cx)), x1 = ax + fmaxf(0, fmaxf(bx, cx)), y0 = ay + fminf(0, fminf(by, cy)), y1 = ay + fmaxf(0, fmaxf(by, cy));
    if (x1 < 0 || y1 < 0 || x0 > w - 1 || y0 > h - 1)
        return;
    int i0 = x0 > 0 ? (int)x0 + (x0 > (int)x0) : 0, i1 = x1 < w - 1 ? (int)x1 : w - 1, j0 = y0 > 0 ? (int)y0 + (y0 > (int)y0) : 0, j1 = y1 < h - 1 ? (int)y1 : h - 1;
    if (i0 > i1 || j0 > j1)
        return;
    float in = 1 / area, vx = cy * in, vy = -cx * in, qx = -by * in, qy = bx * in, px = i0 - ax;
    const statue_S A = a->s, B = b->s - A, D = c->s - A, across = vx * B + qx * D;
    statue_box[0] = MIN(statue_box[0], i0), statue_box[1] = MIN(statue_box[1], j0), statue_box[2] = MAX(statue_box[2], i1), statue_box[3] = MAX(statue_box[3], j1);
    for (int j = j0; j <= j1; j++) {
        float dy = j - ay, v = px * vx + dy * vy, q = px * qx + dy * qy;
        size_t at = (size_t)j * w;
        int i = i0;
        if (i1 - i0 > 5) {
            float skip = 0, sum = vx + qx;
            if (v < 0 && vx > 0)
                skip = fmaxf(skip, -v / vx);
            if (q < 0 && qx > 0)
                skip = fmaxf(skip, -q / qx);
            if (v + q > 1 && sum < 0)
                skip = fmaxf(skip, (1 - v - q) / sum);
            int n = fminf(skip, i1 - i0 + 1);
            i += n, v += vx * n, q += qx * n;
        }
        while (i <= i1 && (v < -1e-4f || q < -1e-4f || v + q > 1.0001f)) {
            if ((v < 0 && vx <= 0) || (q < 0 && qx <= 0))
                i = i1;
            i++, v += vx, q += qx;
        }
        statue_S now0 = A + v * B + q * D;
        for (; i <= i1 && v >= -1e-4f && q >= -1e-4f && v + q <= 1.0001f; i++, v += vx, q += qx, now0 += across)
            if (now0[0] > statue_s[at + i][0])
                statue_s[at + i] = now0, statue_of[at + i] = id;
    }
}
static void statue_draw(void) {
    statue_Mesh *m = statue_mesh + (statue_jaw > 0);
    const statue_Eye E = statue_eye(statue_at[0], statue_at[1], statue_hx, statue_hy, 1 - statue_grip);
    const V3 eye = E.at;
    float far = E.far, blow = statue_blow;
    statue_gold = fmaxf(E.gold, statue_grip), statue_loose = E.loose;
    V3 hinge = statue_out((V3){0, -.50f, -.12f}), side = add3(statue_out((V3){1, -.50f, -.12f}), hinge, -1);
    side = UNIT(side);
    V3 half = UNIT(add3(statue_key, (V3){0, 0, 1}, 1));
    for (int n = 0; n < SHARDS; n++) {
        const statue_Shard *s = statue_shard + n;
        float u = s->u[statue_place], k = 1 / (1 - u), turn = (.55f * far + .18f * statue_loose) * s->spin * (n < 11 ? .4f : 1) + blow * s->spin * 1.6f, ct = cosf(turn), st = sinf(turn);
        V3 a = s->axis, r[3];
        for (int i = 0; i < 3; i++) {
            V3 e = statue_spin(&E, (V3){i == 0, i == 1, i == 2}), c = CROSS(a, e);
            r[i] = add3(add3(add3((V3){0}, e, ct), c, st), a, DOT(a, e) * (1 - ct));
        }
        V3 o = add3(statue_put(&E, s, u), s->way, blow * k);
        V3 L = {DOT(r[0], statue_key), DOT(r[1], statue_key), DOT(r[2], statue_key)}, M = {DOT(r[0], statue_rim), DOT(r[1], statue_rim), DOT(r[2], statue_rim)}, T = {r[0].y, r[1].y, r[2].y}, N = {DOT(r[0], half), DOT(r[1], half), DOT(r[2], half)};
        float deep = eye.z - o.z, fade = mixf(1.02f, fmaxf(.30f, 1.02f - .62f * step3(3.2f, 8.0f, deep) - .12f * step3(7, 12, deep)), statue_loose);
        statue_tint[n] = statue_loose * step3(4.0f, 8.2f, deep);
        if (deep < .8f)
            continue;
        float fc = eye.z / deep, skew = mixf(1, .4f, statue_loose), open = .42f * statue_loose, shine = statue_gold * statue_gold;
        int v0 = m->from[n][0], nv = m->from[n + 1][0] - v0;
        const float *q = m->q + v0;
        float *out = m->q + (size_t)m->nv * OX;
        if (statue_jaw > 0) {
            float *bent = statue_bent;
            for (int i = 0; i < nv; i++) {
                float a1 = -(1 - statue_jaw) * q[(size_t)m->nv * QJAW + i], cj = cosf(a1), sj = sinf(a1);
                V3 p = {q[i], q[(size_t)m->nv + i], q[(size_t)m->nv * 2 + i]}, w = {q[(size_t)m->nv * 3 + i], q[(size_t)m->nv * 4 + i], q[(size_t)m->nv * 5 + i]};
                p = add3(add3(p, s->c, 1), hinge, -1);
                float d0 = DOT(side, p) * (1 - cj), d1 = DOT(side, w) * (1 - cj);
                p = add3(add3(add3((V3){0}, p, cj), CROSS(side, p), sj), side, d0), w = add3(add3(add3((V3){0}, w, cj), CROSS(side, w), sj), side, d1), p = add3(add3(p, hinge, 1), s->c, -1);
                const float b[] = {p.x, p.y, p.z, w.x, w.y, w.z};
                for (int j = 0; j < OX; j++)
                    bent[(size_t)m->nv * j + i] = j < 6 ? b[j] : q[(size_t)m->nv * j + i];
            }
            q = bent;
        }
        float kx = statue_u * (SX / (float)CW), ky = -statue_u * (SY / (float)CH), px = o.x - eye.x, py = o.y - eye.y, hold1 = fc * (1 - skew);
        const float g[] = {r[0].x * k, r[1].x * k, r[2].x * k, r[0].y * k, r[1].y * k, r[2].y * k, r[0].z * k, r[1].z * k, r[2].z * k, eye.z - o.z, px * skew * eye.z * kx, py * skew * eye.z * ky, eye.z * kx, eye.z * ky, (eye.x + px * hold1) * kx + PW * .5f * SX / CW - .5f, (eye.y + py * hold1) * ky + statue_cy * SY / CH - .5f, L.x, L.y, L.z, M.x, M.y, M.z, N.x, N.y, N.z, T.x, T.y, T.z, open, fade, shine};
        statue_light(q, out + v0, m->nv, nv, g);
        const float *cut = m->q + (size_t)m->nv * QEDGE;
        size_t row = m->nv;
        float low[2] = {1e9f, 1e9f}, top[2] = {-1e9f, -1e9f};
        for (int i = v0; i < v0 + nv; i++) {
            statue_P *g0 = statue_p + i;
            float x = out[i], y = out[row + i];
            g0->x = x, g0->y = y, g0->s = (statue_S){out[row * 2 + i], out[row * 3 + i], out[row * 4 + i], cut[i]};
            low[0] = x < low[0] ? x : low[0], low[1] = y < low[1] ? y : low[1], top[0] = x > top[0] ? x : top[0], top[1] = y > top[1] ? y : top[1];
        }
        if (low[0] > GW * SX || low[1] > GH * SY || top[0] < 0 || top[1] < 0)
            continue;
        for (int t = m->from[n][1]; t < m->from[n + 1][1]; t += 3)
            statue_tri(statue_p + m->t[t], statue_p + m->t[t + 1], statue_p + m->t[t + 2], n);
    }
    statue_box[0] /= SX, statue_box[1] /= SY, statue_box[2] /= SX, statue_box[3] /= SY;
}
static void statue_room(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = ((i + .5f) * CW - PW * .5f) / PH, y = ((j + .5f) * CH - statue_cy) / PH, g = expf(-(sq(x * .85f) + sq(y * 1.15f)) * 5.0f), n = fbm(x * 2.2f + 9, y * 2.6f + 9);
            field[0][k] = (.014f + .125f * g * (.65f + .7f * n)) * (.9f + .2f * grain[k]);
        }
}
static void statue_color(float l, float w, float cr, float v, float *o) {
    float au = cr * statue_gold * statue_gold;
    l = fminf(1, 1.62f * l / (1 + .62f * l)), l = .56f * l * (.62f + .38f * l) * (1 - mixf(.55f, .92f, statue_gold) * cr);
    o[0] = l * mixf(1.0f, .60f, v) + w * .58f + au * .66f, o[1] = l * mixf(.97f, .76f, v) + w * .37f + au * .37f, o[2] = l * mixf(.93f, 1.05f, v) + w * .15f + au * .06f;
}
static void statue_compose(void) {
    const int w = GW * SX;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float b = field[0][k], back[3] = {b * .42f, b * .62f, b * 1.12f}, lum[6], C[3] = {0}, mean = 0, high = 0, low = 9;
            int hit = 0;
            if (i >= statue_box[0] && i <= statue_box[2] && j >= statue_box[1] && j <= statue_box[3])
                for (int z = 0; z < 6; z++) {
                    float c[3], l = 0, warm = 0, cr = 0, v = 0;
                    int own = 0;
                    size_t at = (size_t)(j * SY + z / 2 * (SY / 3)) * w + i * SX + z % 2 * (SX / 2);
                    for (int t = 0; t < SX * SY / 6; t++) {
                        size_t g = at + t / (SX / 2) * w + t % (SX / 2);
                        const float *a = (const float *)(statue_s + g);
                        if (a[0] <= 0)
                            continue;
                        own++, l += a[1], warm += a[2], v += statue_tint[statue_of[g]], cr += a[3] < .017f ? sq(1 - a[3] / .017f) : 0;
                    }
                    const float in = 6.f / (SX * SY), q = own ? 1.f / own : 0, more = own * 2 >= SX * SY / 6 ? 1 : own * in;
                    statue_color(l * q, warm * q, cr * q, v * q, c), hit += own;
                    c[0] = mixf(back[0], c[0], more), c[1] = mixf(back[1], c[1], more), c[2] = mixf(back[2], c[2], more);
                    lum[z] = c[0] * .32f + c[1] * .52f + c[2] * .16f, mean += lum[z] / 6, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
                    C[0] += c[0] / 6, C[1] += c[1] / 6, C[2] += c[2] / 6;
                }
            if (!hit) {
                int g = statue_pick[(int)(sat((.172f + .9f * b + .05f * (grain[k] - .5f) - .172f) * 2) * 255)];
                float up = 1 / statue_ramp[g];
                cell(i, j, statue_even[g], back[0] * up, back[1] * up, back[2] * up);
                continue;
            }
            float R, G, B, top = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f, want = fmaxf(.172f + .40f * powf(sat(mean * 2.1f), .55f), top * 1.04f), best = 1e9f;
            int pick = 0;
            if (high - low < .30f * high + .012f) {
                pick = statue_pick[(int)(sat((want - .172f) * 2) * 255)];
                float up = 1 / statue_ramp[pick];
                R = C[0] * up, G = C[1] * up, B = C[2] * up;
                tone(&R, &G, &B);
                cell(i, j, statue_even[pick], R, G, B);
                continue;
            }
            for (int q = 0; q < (int)sizeof statue_set - 1; q++) {
                const float *ink = statue_ink[q];
                float e = 0, t = mean / ink[6];
                for (int z = 0; z < 6; z++)
                    e += sq(lum[z] - t * ink[z]);
                e = e / (6 * mean * mean + 1e-5f) + 1.1f * sq(ink[6] - want) + 9 * sq(fmaxf(0, top / ink[6] - 1.05f));
                if (e < best)
                    best = e, pick = q;
            }
            float up = 1 / statue_ink[pick][6];
            R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, statue_set[pick], R, G, B);
        }
}
static void statue_find(int place) {
    statue_place = place, statue_hx = statue_spot[place][0] * PW, statue_hy = statue_spot[place][1] * PH;
}
static void statue_build(void) {
    statue_plan();
    free(statue_grid);
    if (!(statue_grid = malloc(sizeof(float) * NX * NY * NZ)))
        exit(1);
    for (int m = 0; m < 2; m++)
        statue_bake(m * ROAR), statue_cut(statue_mesh + m, m * ROAR);
    free(statue_grid), free(statue_who), statue_grid = NULL, statue_who = NULL;
    statue_seed = 99;
    for (int n = 0; n < SHARDS; n++) {
        statue_Shard *s = statue_shard + n;
        float far = 0;
        for (int i = statue_mesh->from[n][0]; i < statue_mesh->from[n + 1][0]; i++) {
            V3 d = add3(statue_mesh->v[i].p, s->c, -1);
            far += (d.x * d.x + d.y * d.y) / (statue_mesh->from[n + 1][0] - statue_mesh->from[n][0]);
        }
        s->size = 1.25f * sqrtf(far) + .01f, s->axis = UNIT((V3){statue_dice() - .5f, statue_dice() - .5f, .6f * statue_dice() - .3f}), s->spin = statue_dice() > .5f ? 1 : -1;
        s->way = UNIT((V3){s->c.x - MIDX + .5f * (statue_dice() - .5f), s->c.y - MIDY + .5f * (statue_dice() - .5f), .3f + .8f * statue_dice()}), s->way = add3((V3){0}, s->way, .5f + .9f * statue_dice());
    }
    for (int m = 0; m < 2; m++)
        statue_pack(statue_mesh + m);
    free(statue_bent), free(statue_p);
    statue_bent = malloc(sizeof(float) * OX * (size_t)statue_mesh[1].nv), statue_p = aligned_alloc(32, sizeof *statue_p * (size_t)MAX(statue_mesh[0].nv, statue_mesh[1].nv));
    if (!statue_bent || !statue_p)
        exit(1);
    for (int k = 0; k < (int)sizeof statue_set - 1; k++) {
        statue_ink[k][6] = 0;
        for (int z = 0; z < 6; z++) {
            int sum = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    sum += font[statue_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
            statue_ink[k][z] = .172f + .828f * sum / (16 * 255.f), statue_ink[k][6] += statue_ink[k][z] / 6;
        }
    }
    for (int k = 0; k < (int)sizeof statue_even - 1; k++) {
        int sum = 0;
        for (int z = 0; z < CW * CH; z++)
            sum += font[statue_even[k] - 32][z / CW][z % CW];
        statue_ramp[k] = .172f + .828f * sum / (CW * CH * 255.f);
    }
    for (int q = 0; q < 256; q++) {
        float best = 9, d = .172f + q / 255.f * .5f;
        for (int k = 0; k < (int)sizeof statue_even - 1; k++)
            if (fabsf(statue_ramp[k] - d) < best)
                best = fabsf(statue_ramp[k] - d), statue_pick[q] = k;
    }
}
static bool statue_shake(float dt) {
    bool fast = lg_flick(1e9f, 0);
    float dx = mx - statue_last[0], dy = my - statue_last[1], step = hypotf(dx, dy);
    statue_last[0] = mx, statue_last[1] = my, statue_slow = step < .15f * PW * dt ? statue_slow + dt : 0;
    if (statue_slow > .10f)
        statue_home[0] = mx, statue_home[1] = my, statue_path = statue_wide = 0;
    float net = hypotf(mx - statue_home[0], my - statue_home[1]);
    statue_path += step, statue_wide = fmaxf(statue_wide, net), statue_wait = fast ? .4f : statue_wait - dt;
    for (int k = 0; k < 3; k++)
        statue_turn[k] += dt;
    if (step > .012f * PW && dx * statue_way[0] + dy * statue_way[1] < -.5f * step * hypotf(statue_way[0], statue_way[1]))
        statue_turn[2] = statue_turn[1], statue_turn[1] = statue_turn[0], statue_turn[0] = 0;
    if (step > .012f * PW)
        statue_way[0] = dx, statue_way[1] = dy;
    bool back = statue_path > .11f * PW && net < .25f * statue_path && statue_wide < .30f * PW;
    if (statue_wait <= 0 || !(back || statue_turn[2] < .55f))
        return false;
    statue_wait = statue_path = 0, statue_turn[0] = statue_turn[1] = statue_turn[2] = 9;
    return true;
}
static bool statue_step(float dt) {
    float stiff = 10 + 20 * step3(.40f, .90f, statue_calm), far = 0, sp = 0, t = statue_act;
    statue_calm += dt;
    for (int k = 0; k < 2; k++) {
        float goal = k ? my : mx;
        statue_v[k] += ((goal - statue_at[k]) * stiff * stiff - 2 * stiff * statue_v[k]) * dt, statue_at[k] += statue_v[k] * dt;
        far = fmaxf(far, fabsf(goal - statue_at[k])), sp = fmaxf(sp, fabsf(statue_v[k]));
    }
    if (t >= 0) {
        statue_act = t += dt;
        if (t >= BURST && t - dt < BURST)
            for (int k = 1; k < PLACES; k++) {
                statue_find((statue_place + 1) % PLACES);
                if (hypotf(mx - statue_hx, my - statue_hy) > .24f * PW)
                    break;
            }
        float q = fmaxf(0, t - BURST);
        statue_grip = t < BURST ? sq(sat(t / .42f)) * (3 - 2 * sat(t / .42f)) : 1 - step3(0, .75f, q);
        statue_jaw = step3(.34f, .56f, t) * step3(BURST, BURST - .16f, t);
        statue_blow = t < BURST ? 0 : .62f * step3(0, .16f, q) * step3(1.15f, .12f, q);
        if (q >= 1.15f)
            statue_act = -1, statue_grip = statue_jaw = statue_blow = 0;
    }
    if (statue_act >= 0 || far > .35f || sp > 6)
        return false;
    statue_at[0] = mx, statue_at[1] = my, statue_v[0] = statue_v[1] = 0;
    return true;
}
static void statue(bool first) {
    float dt = lg_clock(first);
    if (first) {
        statue_u = fminf(PH * .382f, PW * .30f), statue_cy = PH * .525f;
        if (!statue_mesh[0].q)
            statue_build();
        for (int p = 0; p < PLACES; p++)
            statue_lay(p);
        free(statue_s), free(statue_of);
        statue_s = aligned_alloc(16, sizeof *statue_s * GW * SX * GH * SY), statue_of = malloc((size_t)GW * SX * GH * SY);
        if (!statue_s || !statue_of)
            exit(1);
        statue_find(0), statue_room();
        statue_at[0] = statue_was[0] = statue_last[0] = statue_home[0] = mx, statue_at[1] = statue_was[1] = statue_last[1] = statue_home[1] = my;
        statue_v[0] = statue_v[1] = statue_grip = statue_blow = statue_jaw = statue_wait = statue_way[0] = statue_way[1] = statue_slow = statue_path = statue_wide = 0;
        statue_turn[0] = statue_turn[1] = statue_turn[2] = statue_calm = 9, statue_act = -1, statue_done = false;
    }
    bool moved = mx != statue_was[0] || my != statue_was[1], still = true;
    if (moved)
        statue_calm = 0, statue_was[0] = mx, statue_was[1] = my;
    if (statue_shake(dt) && statue_act < 0)
        statue_act = 0, statue_done = false;
    if (statue_done && !moved && !first)
        return;
    for (float left = dt; left > 1e-5f && !first; left -= .0084f)
        still = statue_step(fminf(left, .0084f));
    statue_done = still && !moved;
    size_t n = (size_t)GW * SX * GH * SY;
    memset(statue_s, 0, n * sizeof *statue_s);
    statue_box[0] = GW * SX, statue_box[1] = GH * SY, statue_box[2] = statue_box[3] = -1;
    statue_draw(), statue_compose();
}
#undef LOCKS
#undef KNOTS
#undef HEAD
#undef SHARDS
#undef PLACES
#undef WIDE
#undef VIEW
#undef BIG
#undef NX
#undef NY
#undef NZ
#undef PER
#undef X0
#undef Y0
#undef Z0
#undef FAR
#undef BACK
#undef MIDX
#undef MIDY
#undef ROAR
#undef TILT
#undef BURST
#undef SX
#undef SY
#undef QEDGE
#undef QJAW
#undef OX
#undef QROWS
#undef DOT
#undef UNIT
#undef CROSS
