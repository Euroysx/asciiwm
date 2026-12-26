// ---- scorpion: a black scorpion on moonlit sand, hunting the light on your pointer.
// It lives on a ground plane (x right, y towards you, z up) seen from above at a slight
// tilt. All lengths are in carapace lengths; every part is a lofted solid that goes into
// a buffer with 2x3 samples per glyph cell and into a shadow map, and is lit afterwards.
#define CT .91f // cosine and sine of the camera tilt
#define TILT .41f
#define LX .72f // shadow offset per unit of height: the moon stands low, upper left
#define LY .50f
#define SX 2
#define SY 3
#define REST 3.10f // pivot to pointer when the claws are at it
typedef struct {
    float t, a, b, s; // place along the axis, half width, half height, sideways shift
} scorpion_R;
typedef struct {
    float x, y, z, h, r, g, b, gl; // normal, height, colour, gloss
} scorpion_S;
typedef struct {
    Point at, from, to;
    float g; // 1 = planted, below that on its way
} scorpion_Foot;
#define M(x) scorpion_mat_##x
enum { M(SHELL), M(HEAD), M(SKIN), M(TAIL), M(HAND), M(FINGER), M(LIMB), M(TOE), M(BULB), M(STING), M(GLASS), M(TOOTH) };

// Real proportions. Tergites I-VII, then half width and half height along the back.
static const float scorpion_plate[8] = {0, .19f, .42f, .70f, 1.02f, 1.37f, 1.76f, 2.20f};
static const float scorpion_wide[8] = {.54f, .60f, .655f, .69f, .69f, .645f, .54f, .27f};
static const float scorpion_high[8] = {.25f, .26f, .275f, .285f, .285f, .27f, .235f, .19f};
static const float scorpion_ring[6] = {.61f, .68f, .75f, .83f, 1.0f, .97f}; // tail I-V, bulb with sting
static const float scorpion_fat[6] = {.245f, .240f, .235f, .230f, .215f, .205f};
static const float scorpion_hip[4][2] = {{.64f, .40f}, {.42f, .46f}, {.18f, .48f}, {-.06f, .46f}};
static const float scorpion_home[4][2] = {{1.48f, 1.58f}, {.40f, 2.20f}, {-.92f, 2.22f}, {-2.05f, 1.80f}};
static const float scorpion_leg[4] = {2.15f, 2.38f, 2.68f, 3.22f};

static float scorpion_grit[128][128]; // grain of the armour
static float scorpion_u, *scorpion_z, *scorpion_sh, *scorpion_bl, scorpion_q; // unit in px, depth, shadow map
static scorpion_S *scorpion_s;
static int scorpion_w, scorpion_h, scorpion_box[4];
static Point scorpion_p, scorpion_spine[24];
static float scorpion_a, scorpion_v, scorpion_vy, scorpion_turn, scorpion_rear, scorpion_calm, scorpion_t, scorpion_hit, scorpion_lunge;
static float scorpion_claw[2][4], scorpion_aim, scorpion_lean, scorpion_side, scorpion_walk, scorpion_wish;
static bool scorpion_go;
static scorpion_Foot scorpion_foot[8];

static float scorpion_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float scorpion_clamp(float x, float a) { return fmaxf(-a, fminf(a, x)); }
static float scorpion_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 scorpion_unit(V3 a) {
    float l = 1 / sqrtf(scorpion_dot(a, a) + 1e-12f);
    return (V3){a.x * l, a.y * l, a.z * l};
}
static V3 scorpion_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 scorpion_mix(V3 a, V3 b, float t) { return (V3){mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)}; }
#define DOT scorpion_dot
#define UNIT scorpion_unit
#define CROSS scorpion_cross
#define MIX3 scorpion_mix
#define U scorpion_u

// One surface point: into the shadow map always, into the picture if it faces us and
// nothing is in front. Returns its sample, still without colour, or null.
static scorpion_S *scorpion_put(V3 p, V3 n) {
    bool seen = n.y * TILT + n.z * CT > -.03f * (fabsf(n.x) + fabsf(n.y) + fabsf(n.z));
    if (!seen && n.z < n.x * LX + n.y * LY)
        return NULL; // turned away from the moon as well
    float per = 1 / scorpion_q;
    int i = (int)((p.x + p.z * LX) * per) + 8, j = (int)((p.y + p.z * LY) * per) + 8;
    if (i >= 0 && j >= 0 && i < scorpion_w && j < scorpion_h && scorpion_sh[j * scorpion_w + i] < p.z)
        scorpion_sh[j * scorpion_w + i] = p.z;
    if (!seen)
        return NULL;
    i = (int)floorf(p.x * SX / CW), j = (int)floorf((p.y * CT - p.z * TILT) * SY / CH);
    float z = p.y * TILT + p.z * CT;
    int k = j * GW * SX + i;
    if (i < 0 || j < 0 || i >= GW * SX || j >= GH * SY || scorpion_z[k] >= z)
        return NULL;
    scorpion_z[k] = z;
    scorpion_box[0] = MIN(scorpion_box[0], i / SX), scorpion_box[1] = MIN(scorpion_box[1], j / SY);
    scorpion_box[2] = MAX(scorpion_box[2], i / SX), scorpion_box[3] = MAX(scorpion_box[3], j / SY);
    return &scorpion_s[k];
}
// Colour and relief of the armour at t (0..1 along), x (units along), and angle w.
static void scorpion_skin(scorpion_S *hit, int mat, float t, float x, float cu, float su, float seed, V3 m, V3 along0, V3 across, float z) {
    static const float amber[] = {.56f, .29f, .085f};
    static const float base[][4] = {
        {.066f, .086f, .134f, 1.3f}, {.070f, .088f, .132f, 1.3f}, {.30f, .180f, .095f, .35f}, {.066f, .084f, .128f, 1.35f},
        {.150f, .080f, .080f, 1.2f}, {.105f, .064f, .072f, 1.3f}, {.165f, .128f, .130f, 1.2f}, {.52f, .290f, .110f, .6f},
        {.34f, .155f, .060f, 1.1f},  {.50f, .250f, .070f, 1.1f},  {.020f, .022f, .030f, .25f}, {.62f, .50f, .34f, .7f}};
    float c[3], bx, by;
    int gu = (int)(x * 84 + seed * 53 + 160), gv = (int)(cu * 36 + seed * 29 + 160);
    float grit = scorpion_grit[gv & 127][gu & 127], edge = 0, lit = 1 + grit * .5f;
    bx = grit * .22f, by = scorpion_grit[(gu + 61) & 127][(gv + 17) & 127] * .22f;
    if (mat == M(SHELL)) {
        edge = step3(.93f, 1, t) * .45f, lit *= (.62f + .75f * step3(.25f, .90f, t)) * (1 - .65f * step3(.12f, .0f, t));
        by += .30f * (cu > 0 ? 1 : -1) * expf(-sq(cu / .10f)); // low keel down the middle
    } else if (mat == M(HEAD)) {
        float in = t < .36f || t > .62f;
        by -= .55f * (cu > 0 ? 1 : -1) * expf(-sq((fabsf(cu) - .07f) / .07f)) * in; // furrow
        lit *= 1 - .45f * expf(-sq(cu / .05f)) * in, edge = step3(.95f, 1, t) * .7f, lit *= 1.15f;
    } else if (mat == M(TAIL)) {
        float w = atan2f(su, cu) / .7854f, d = (w - floorf(w) - .5f) * .7854f, keel = expf(-sq(d / .10f)); // eight of them
        by -= d / .10f * expf(-sq(d / .13f)) * .42f;
        lit *= .85f + .75f * keel * (.55f + .45f * sinf(x * 62)); // beaded keels
        edge = step3(.10f, .02f, t) + step3(.92f, .99f, t);
    } else if (mat == M(HAND))
        lit *= 1 + grit * .9f, bx *= 1.8f, by *= 1.8f, edge = step3(.10f, 0, t);
    else if (mat == M(FINGER))
        edge = step3(.80f, 1, t) * .8f;
    else if (mat == M(LIMB))
        edge = step3(.14f, .03f, t) + step3(.88f, .98f, t);
    else if (mat == M(STING))
        lit *= 1 - .86f * step3(.45f, .95f, t);
    for (int k = 0; k < 3; k++)
        c[k] = mixf(base[mat][k] * lit, amber[k], sat(edge) * .9f);
    m = UNIT(add3(add3(m, along0, bx), across, by));
    *hit = (scorpion_S){m.x, m.y, m.z, z, c[0], c[1], c[2], base[mat][3]};
}
// Solid along `x` from `o`: elliptic sections from a table, smooth in between.
static void scorpion_loft(V3 o, V3 x, V3 n, V3 u, const scorpion_R *r, int m, float len, float fat, int mat, float seed) {
    float t0 = r[0].t, span = r[m - 1].t - t0, l = span * len * U;
    if (o.x < -4 * U || o.x > PW + 4 * U || o.y < -4 * U || o.y > PH / CT + 4 * U)
        return;
    int rows = 3 + (int)(l / 3.1f), k = 0;
    for (int i = 0; i <= rows; i++) {
        float t = t0 + span * i / rows;
        while (k < m - 2 && r[k + 1].t < t)
            k++;
        const scorpion_R *p = r + k, *q = p + 1, *e = k ? p - 1 : p, *f = k < m - 2 ? q + 1 : q;
        const float P0[] = {p->a, p->b, p->s}, Q0[] = {q->a, q->b, q->s}, E0[] = {e->a, e->b, e->s}, F0[] = {f->a, f->b, f->s};
        float h = q->t - p->t, v = sat((t - p->t) / h), v2 = v * v, v3 = v2 * v, g[3], d[3];
        for (int z = 0; z < 3; z++) { // Hermite through the stations
            float a = P0[z], b = Q0[z], ta = (b - E0[z]) / (q->t - e->t) * h, tb = (F0[z] - a) / (f->t - p->t) * h;
            g[z] = (a * (2 * v3 - 3 * v2 + 1) + ta * (v3 - 2 * v2 + v) + b * (3 * v2 - 2 * v3) + tb * (v3 - v2)) * fat;
            d[z] = (a * (6 * v2 - 6 * v) + ta * (3 * v2 - 4 * v + 1) + b * (6 * v - 6 * v2) + tb * (3 * v2 - 2 * v)) / h / len * fat;
        }
        float a = fmaxf(g[0], .004f), b = fmaxf(g[1], .004f);
        V3 c0 = add3(add3(o, x, t * len * U), n, g[2] * U);
        int around = 6 + (int)(tau * fmaxf(a, b) * U / 3.2f);
        float cu = 1, su = 0, cs = cosf(tau / around), sn = sinf(tau / around), was;
        for (int w = 0; w < around; w++, was = cu, cu = cu * cs - su * sn, su = su * cs + was * sn) {
            V3 nn = add3(add3(add3((V3){0}, n, cu * b), u, su * a), x, -(cu * d[2] * b + cu * cu * d[0] * b + su * su * d[1] * a));
            scorpion_S *hit = scorpion_put(add3(add3(c0, n, cu * a * U), u, su * b * U), nn);
            if (hit)
                scorpion_skin(hit, mat, (t - t0) / span, t * len, cu, su, seed, UNIT(nn), x, n, c0.z + (u.z * su * b + n.z * cu * a) * U);
        }
    }
}
// Frame around an axis with `up` as the wanted upper side.
static void scorpion_frame(V3 x, V3 up, V3 *n, V3 *u) { *n = UNIT(CROSS(up, x)), *u = CROSS(x, *n); }
#define LOFT(o, x, n, u, r, len, fat, mat, seed) scorpion_loft(o, x, n, u, r, sizeof(r) / sizeof *(r), len, fat, mat, seed)
static void scorpion_ball(V3 o, float r, int mat) {
    static const scorpion_R ball[] = {{-1, .01f, .01f, 0}, {-.94f, .34f, .34f, 0}, {-.7f, .71f, .71f, 0}, {0, 1, 1, 0}, {.7f, .71f, .71f, 0}, {.94f, .34f, .34f, 0}, {1, .01f, .01f, 0}};
    LOFT(o, ((V3){1, 0, 0}), ((V3){0, 1, 0}), ((V3){0, 0, 1}), ball, r, r, mat, 0);
}
static void scorpion_bone(V3 a, V3 b, V3 up, const scorpion_R *r, int m, float fat, int mat, float seed) {
    V3 d = add3(b, a, -1), x = UNIT(d), n, u;
    scorpion_frame(x, up, &n, &u);
    scorpion_loft(a, x, n, u, r, m, sqrtf(DOT(d, d)) / U, fat, mat, seed);
}
static void scorpion_tube(V3 a, V3 b, V3 d, float r0, float r1, int mat) {
    int m = 3 + (int)((hypotf(b.x - a.x, b.y - a.y) + hypotf(d.x - b.x, d.y - b.y) + fabsf(d.z - a.z)) / 2.4f);
    for (int i = 0; i <= m; i++) {
        float t = i / (float)m, v = 1 - t, r = mixf(r0, r1, t) * U;
        V3 p = add3(add3(add3((V3){0}, a, v * v), b, 2 * v * t), d, t * t), x = UNIT(add3(add3((V3){0}, add3(b, a, -1), v), add3(d, b, -1), t)), n, u;
        scorpion_frame(x, (V3){.1f, .1f, 1}, &n, &u);
        int around = 5 + (int)(tau * r / 2.7f);
        for (int w = 0; w < around; w++) {
            float cu = cosf(w * tau / around), su = sinf(w * tau / around);
            V3 nn = add3(add3((V3){0}, n, cu), u, su);
            scorpion_S *hit = scorpion_put(add3(p, nn, r), nn);
            if (hit)
                scorpion_skin(hit, mat, t, t, cu, su, 3, nn, x, n, p.z + nn.z * r);
        }
    }
}
static void scorpion_hair(V3 a, V3 d, float len) {
    int m = 2 + (int)(len * U / 2.4f);
    for (int i = 0; i <= m; i++) {
        V3 p = add3(a, d, len * U * i / m);
        p.z -= sq(i / (float)m) * len * .3f * U;
        scorpion_S *hit = scorpion_put(p, (V3){0, 0, 1});
        if (hit)
            *hit = (scorpion_S){0, 0, 1, p.z, .17f, .095f, .05f, .1f};
    }
}
// Two bones from a to b; the joint goes towards `hint`.
static V3 scorpion_knee(V3 a, V3 *b, float l1, float l2, V3 hint) {
    V3 d = add3(*b, a, -1), x = UNIT(d);
    float l = sqrtf(DOT(d, d)), most = (l1 + l2) * .995f, least = fabsf(l1 - l2) * 1.05f;
    if (l > most || l < least)
        l = l > most ? most : least, *b = add3(a, x, l);
    float s = (l * l + l1 * l1 - l2 * l2) / (2 * l), h = sqrtf(fmaxf(0, l1 * l1 - s * s));
    return add3(add3(a, x, s), UNIT(add3(hint, x, -DOT(hint, x))), h);
}
// Point of the trunk: s units ahead of the pivot, y to its right, z up. The back bends.
static V3 scorpion_at(float s, float y, float z, V3 *ahead) {
    float a = scorpion_a, f = fminf(fmaxf(-s, 0) * 10, 22.99f);
    int k = f;
    Point p = lerp(scorpion_spine[k], scorpion_spine[k + 1], f - k);
    a += scorpion_rear * step3(0, 2.3f, -s);
    float c = cosf(a), n = sinf(a);
    if (s > 0)
        p = P(p.x + c * s * U, p.y + n * s * U);
    if (ahead)
        *ahead = (V3){c, n, 0};
    return (V3){p.x - n * y * U, p.y + c * y * U, z * U};
}

static void scorpion_stamp(Point p, float deep) { // footprint: a dent with a lit far rim
    int i = (int)floorf(p.x / CW), j = (int)floorf(p.y * CT / CH);
    static const float dent[3][4] = {{-.25f, -.5f, -.2f, 0}, {-.6f, -1, -.3f, .35f}, {0, .15f, .45f, .25f}};
    for (int b = 0; b < 3; b++)
        for (int a = 0; a < 4; a++)
            if ((unsigned)(i + a - 1) < (unsigned)GW && (unsigned)(j + b - 1) < (unsigned)GH) {
                float *f = &field[7][(j + b - 1) * GW + i + a - 1], v = dent[b][a] * deep;
                *f = fabsf(v) > fabsf(*f) ? v : *f;
            }
}
static Point scorpion_goal(int n, float ahead) { // where foot n belongs, `ahead` seconds from now
    int q = n % 4, side = n < 4 ? -1 : 1;
    float a = scorpion_a + scorpion_turn * ahead, c = cosf(a), s = sinf(a), m = scorpion_a + scorpion_turn * ahead * .5f;
    float x = scorpion_home[q][0] * U, y = side * scorpion_home[q][1] * U, vx = scorpion_v * ahead, vy = scorpion_vy * ahead;
    return P(scorpion_p.x + cosf(m) * vx - sinf(m) * vy + c * x - s * y, scorpion_p.y + sinf(m) * vx + cosf(m) * vy + s * x + c * y);
}
// Tetrapod gait: 1,3 of one side swing with 2,4 of the other, the rear ones a touch earlier.
static int scorpion_group(int n) { return (n % 4 + n / 4) & 1; }
static void scorpion_feet(float dt) {
    float speed = (hypotf(scorpion_v, scorpion_vy) + fabsf(scorpion_turn) * 1.7f * U) / U, take = mixf(.26f, .076f, sat(speed / 9.5f)), worst[2] = {0, 0};
    bool busy = false;
    for (int n = 0; n < 8; n++) {
        busy |= scorpion_foot[n].g < 1;
        float e = separation(scorpion_foot[n].at, scorpion_goal(n, 0)) / U;
        worst[scorpion_group(n)] = fmaxf(worst[scorpion_group(n)], e);
    }
    int g = worst[1] > worst[0];
    if (!busy && worst[g] > (speed > .3f ? .26f : .15f))
        for (int n = 0; n < 8; n++)
            if (scorpion_group(n) == g)
                scorpion_foot[n].from = scorpion_foot[n].at, scorpion_foot[n].g = -.10f * (3 - n % 4);
    for (int n = 0; n < 8; n++) {
        scorpion_Foot *f = &scorpion_foot[n];
        if (f->g >= 1)
            continue;
        f->g = fminf(1, f->g + dt / take);
        if (f->g < .75f) // aim for the middle of the coming stance, then commit
            f->to = scorpion_goal(n, (1 - f->g) * take + take * .62f);
        f->at = lerp(f->from, f->to, step3(0, 1, f->g));
        if (f->g >= 1)
            scorpion_stamp(f->at, .9f);
    }
}
static void scorpion_step(float dt) {
    float dx = mx - scorpion_p.x, dy = my / CT - scorpion_p.y, far = hypotf(dx, dy) / U, err = scorpion_wrap(atan2f(dy, dx) - scorpion_a);
    float off = far - REST, top = 9.8f, want = 0, side = 0, turn = 0, h = scorpion_hit;
    if (fabsf(off) > .34f || fabsf(err) > .22f)
        scorpion_go = true;
    if (fabsf(off) < .06f && fabsf(err) < .05f)
        scorpion_go = false;
    scorpion_calm = scorpion_go ? 0 : scorpion_calm + dt;
    scorpion_wish -= dt;
    if (scorpion_wish > 0 && far < REST + .7f && far > 1.9f && fabsf(err) < .45f)
        h = scorpion_hit = scorpion_wish = 0;
    bool sting = h >= 0 && h < .6f;
    if (scorpion_go && !sting) {
        turn = scorpion_clamp(err * 7.5f, 5.0f) * sat(far * 1.2f);
        want = off > 0 ? fminf(off * 4.2f, top) * step3(-.10f, .80f, cosf(err)) : fmaxf(off * 3, -3.2f);
    } else if (sting) { // the last stretch of a rush goes on into the sting
        turn = scorpion_clamp(err * 5, 3.0f), want = off > .1f ? off * 4.2f : 0;
    } else { // at rest: now and then a few slow steps round the prey
        float beat = fmodf(scorpion_calm, 7.5f);
        side = scorpion_calm > 5 && beat < 1.5f ? .42f * sinf(beat / 1.5f * LG_PI) * ((int)(scorpion_calm / 7.5f) & 1 ? 1 : -1) : 0;
        turn = err * 2.5f, want = off * .8f;
    }
    // keep the body on the screen: circle round the pointer, away from an edge
    float ca = cosf(scorpion_a), sa = sinf(scorpion_a), x = scorpion_p.x - ca * U, y = scorpion_p.y - sa * U, m = 2.7f * U;
    float ex = fmaxf(0, m - x) - fmaxf(0, x - PW + m), ey = fmaxf(0, m - y) - fmaxf(0, y - PH / CT + m);
    if (far < REST + 2 && !sting)
        side += scorpion_clamp((ca * ey - sa * ex) / U * 2.2f, 3.0f);
    if (want < 0 && !sting) // never backs out of the picture
        want = fminf(want + fmaxf(0, ca * ex + sa * ey) / U * 4, 1.5f);
    scorpion_turn += (turn - scorpion_turn) * (1 - expf(-dt * 15));
    scorpion_v += (want * U - scorpion_v) * (1 - expf(-dt * (want * U > scorpion_v ? 9 : 13)));
    scorpion_vy += (side * U - scorpion_vy) * (1 - expf(-dt * 6));
    scorpion_a = scorpion_wrap(scorpion_a + scorpion_turn * dt);
    float c = cosf(scorpion_a), s = sinf(scorpion_a);
    scorpion_p = P(scorpion_p.x + (c * scorpion_v - s * scorpion_vy) * dt, scorpion_p.y + (s * scorpion_v + c * scorpion_vy) * dt);
    scorpion_rear = scorpion_clamp(scorpion_rear - scorpion_turn * dt, .62f) * expf(-dt * 5.5f);
    scorpion_walk += (sat((fabsf(scorpion_v) + fabsf(scorpion_vy)) / U / 5) - scorpion_walk) * (1 - expf(-dt * 6));
    scorpion_feet(dt);

    // The sting: draw back, whip over the head, hold, relax.
    if (h >= 0 && (scorpion_hit += dt) > 1.6f)
        scorpion_hit = -1;
    float grab = h < 0 ? 0 : step3(.20f, .32f, h) * step3(1.15f, .70f, h);
    scorpion_lunge = h < 0 ? 0 : (step3(.16f, .30f, h) * step3(1.4f, .62f, h) * .80f - .18f * step3(0, .14f, h) * step3(.24f, .15f, h)) * sat((far - 1.4f) / 1.6f);

    float bear = scorpion_clamp(err, .85f), d = fminf(fmaxf(far - scorpion_lunge, 2.3f), 3.35f), near = step3(4.6f, 3.3f, far);
    for (int k = 0; k < 2; k++) {
        float sgn = k ? 1 : -1, *q = scorpion_claw[k], spread = mixf(mixf(.74f, .46f, near), .13f, grab), toe = mixf(mixf(.10f, .24f, near), .30f, grab);
        float idle = sinf(scorpion_t * .9f + k * 1.7f), aim0 = bear - sgn * toe + .05f * sinf(scorpion_t * .7f + k * 2);
        float px = cosf(bear) * d - sinf(bear) * sgn * spread, py = sinf(bear) * d + cosf(bear) * sgn * spread;
        float open = h >= 0 && h < 1.1f ? (h < .24f ? .72f : .03f) : mixf(.55f, .30f + .24f * idle, near), rate = 1 - expf(-dt * (h >= 0 ? 20 : 9));
        q[0] += (px - cosf(aim0) * 1.66f - q[0]) * rate, q[1] += (py - sinf(aim0) * 1.66f - q[1]) * rate;
        q[2] += (aim0 - q[2]) * rate, q[3] += (open - q[3]) * rate;
    }
    scorpion_aim += (scorpion_clamp(err, 1.35f) - scorpion_aim) * (1 - expf(-dt * 11));
    if (fabsf(ca) > .25f) // the tail leans to the far side of the body, where its arch shows best
        scorpion_side = ca > 0 ? -1 : 1;
    scorpion_lean += (scorpion_side - scorpion_lean) * (1 - expf(-dt * 2.6f));
    scorpion_t += dt;
}

static void scorpion_trunk(void) {
    static const scorpion_R shield[] = {{0, .04f, .02f, 0}, {.03f, .30f, .12f, 0}, {.09f, .385f, .165f, 0}, {.30f, .45f, .215f, 0}, {.62f, .53f, .25f, 0}, {.90f, .565f, .265f, 0}, {1.0f, .55f, .25f, 0}, {1.03f, .40f, .18f, 0}};
    static const scorpion_R jaw[] = {{0, .06f, .06f, 0}, {.3f, .115f, .10f, 0}, {.7f, .11f, .095f, 0}, {1, .04f, .04f, 0}};
    float breath = 1 + .035f * sinf(scorpion_t * 1.9f), z0 = .40f + .012f * sinf(scorpion_t * 1.9f);
    V3 f, o = scorpion_at(1.0f, 0, z0, &f), n = {-f.y, f.x, 0}, up = {0, 0, 1};
    LOFT(o, add3((V3){0}, f, -1), n, up, shield, 1, 1, M(HEAD), 1);
    for (int k = -1; k <= 1; k += 2) { // jaws in front of the brow, working slowly
        float w = .03f * sinf(scorpion_t * 2.3f + k);
        V3 a = scorpion_at(.90f, k * .14f, z0 - .02f, 0), b = scorpion_at(1.19f + w, k * .135f, z0 - .07f, 0);
        scorpion_bone(a, b, up, jaw, 4, 1, M(TOE), 5 + k);
        scorpion_tube(b, scorpion_at(1.27f + w, k * .19f, z0 - .08f, 0), scorpion_at(1.33f + w, k * .10f, z0 - .1f, 0), .040f, .012f, M(FINGER));
        scorpion_tube(b, scorpion_at(1.26f + w, k * .08f, z0 - .08f, 0), scorpion_at(1.32f + w, k * .06f, z0 - .1f, 0), .036f, .012f, M(FINGER));
        scorpion_ball(scorpion_at(.54f, k * .090f, z0 + .275f, 0), .050f, M(TOOTH)); // median eyes
        for (int e = 0; e < 3; e++)
            scorpion_ball(scorpion_at(.90f - .055f * e, k * (.335f + .022f * e), z0 + .085f, 0), .028f, M(GLASS));
    }
    scorpion_ball(scorpion_at(.54f, 0, z0 + .16f, 0), .165f, M(GLASS));
    for (int k = 0; k < 7; k++) {
        float s0 = scorpion_plate[k], s1 = scorpion_plate[k + 1], w0 = scorpion_wide[k], w1 = scorpion_wide[k + 1], h0 = scorpion_high[k] * breath, h1 = scorpion_high[k + 1] * breath, l = s1 - s0, in = k == 6 ? .90f : .97f;
        V3 a = scorpion_at(-s0 + .02f, 0, z0 - .012f, &f), b = scorpion_at(-s1, 0, z0 + .022f, 0), x = UNIT(add3(b, a, -1)), side = {-f.y, f.x, 0}, u = UNIT(CROSS(side, x));
        u = u.z < 0 ? add3((V3){0}, u, -1) : u;
        scorpion_R r[] = {{0, w0 * .90f, h0 * .90f, 0}, {.25f, mixf(w0, w1, .2f) * .955f, mixf(h0, h1, .25f) * .97f, 0}, {.75f, mixf(w0, w1, .75f) * .97f, mixf(h0, h1, .75f), 0}, {.97f, w1 * in, h1 * 1.02f, 0}, {1.04f, w1 * .84f, h1 * .86f, 0}};
        LOFT(a, x, side, u, r, l, 1, M(SHELL), k + 2);
        // soft skin along the flank and in the folds
        scorpion_R s[] = {{0, w0 * .99f, h0 * .72f, 0}, {.5f, (w0 + w1) * .505f, (h0 + h1) * .36f, 0}, {1.02f, w1, h1 * .72f, 0}};
        LOFT(add3(a, up, -.045f * U), x, side, u, s, l, breath, M(SKIN), k + 20);
    }
}
static void scorpion_tail(void) {
    static const scorpion_R bead[] = {{0, .50f, .50f, 0}, {.05f, .74f, .72f, 0}, {.20f, .93f, .90f, 0}, {.60f, 1.03f, 1.0f, 0}, {.86f, .98f, .95f, 0}, {.96f, .72f, .72f, 0}, {1.02f, .42f, .42f, 0}};
    static const scorpion_R bulb[] = {{0, .30f, .30f, 0}, {.06f, .52f, .50f, 0}, {.25f, .92f, .92f, 0}, {.52f, 1.02f, 1.04f, 0}, {.80f, .72f, .74f, 0}, {1, .30f, .32f, 0}};
    static const float rest[] = {.45f, 1.08f, 1.72f, 2.34f, 2.92f, 3.40f}, reach[] = {1.10f, 1.75f, 2.30f, 2.75f, 3.10f, 3.6f}, see[] = {0, 0, .10f, .34f, .66f, 1};
    V3 f, base = scorpion_at(-2.12f, 0, .42f, &f), way[6], j[7], up = {0, 0, 1}, right = {-f.y, f.x, 0};
    float h = scorpion_hit, whip = h < 0 ? 0 : step3(.15f, .29f, h) * step3(1.45f, .50f, h), draw = h < 0 ? 0 : step3(0, .14f, h) * step3(.30f, .16f, h);
    float roll = scorpion_lean * (.86f - .25f * draw - .30f * whip) + .10f * sinf(scorpion_t * .8f) + .05f * sinf(scorpion_t * 2.1f), a = scorpion_a + scorpion_aim, d = fminf(hypotf(mx - scorpion_p.x, my / CT - scorpion_p.y), 5 * U);
    V3 rise = add3(add3((V3){0}, up, cosf(roll)), right, sinf(roll)), axis = CROSS(f, rise), prey = {scorpion_p.x + cosf(a) * d, scorpion_p.y + sinf(a) * d, .05f * U};
    j[0] = base;
    for (int k = 0; k < 6; k++) {
        float p = rest[k] - .05f * scorpion_walk * k - .10f * draw * k + .035f * sinf(scorpion_t * 1.1f - k * .5f);
        way[k] = add3(add3((V3){0}, f, -cosf(p)), rise, sinf(p));
        way[k] = UNIT(MIX3(way[k], UNIT(add3(prey, j[k], -1)), see[k]));
        j[k + 1] = add3(j[k], way[k], scorpion_ring[k] * U);
    }
    if (whip > 0) { // bend the chain until the sting is on the prey
        V3 g[7] = {base};
        for (int k = 0; k < 6; k++)
            g[k + 1] = add3(g[k], add3(add3((V3){0}, f, -cosf(reach[k])), rise, sinf(reach[k])), scorpion_ring[k] * U);
        for (int pass = 0; pass < 12; pass++) {
            g[6] = prey;
            for (int k = 5; k >= 0; k--)
                g[k] = add3(g[k + 1], UNIT(add3(g[k], g[k + 1], -1)), scorpion_ring[k] * U);
            g[0] = base;
            for (int k = 0; k < 6; k++)
                g[k + 1] = add3(g[k], UNIT(add3(g[k + 1], g[k], -1)), scorpion_ring[k] * U);
        }
        for (int k = 0; k < 6; k++) {
            way[k] = UNIT(MIX3(way[k], UNIT(add3(g[k + 1], g[k], -1)), whip));
            j[k + 1] = add3(j[k], way[k], scorpion_ring[k] * U);
        }
    }
    for (int k = 0; k < 6; k++) {
        V3 n = UNIT(add3(axis, way[k], -DOT(axis, way[k]))), u = CROSS(way[k], n);
        float fat = scorpion_fat[k] * (1 + .10f * sat(j[k].z / U)); // nearer to the eye when raised
        scorpion_ball(j[k], fat * .62f, M(SKIN));
        if (k < 5)
            LOFT(j[k], way[k], n, u, bead, scorpion_ring[k], fat, M(TAIL), k + 9);
        else {
            LOFT(j[k], way[k], n, u, bulb, .54f, fat, M(BULB), 4);
            // the sting hooks to the inner side of the arch
            V3 in = UNIT(add3(add3((V3){0}, up, -1), way[k], way[k].z)), hook = UNIT(add3(add3((V3){0}, in, .75f), right, -.55f * scorpion_lean)), o = add3(j[k], way[k], .50f * U);
            scorpion_tube(o, add3(add3(o, way[k], .26f * U), hook, -.10f * U), add3(add3(o, way[k], .45f * U), hook, .12f * U), .082f, .012f, M(STING));
        }
        for (int q = 0; q < (k > 2 ? 7 : 3); q++) {
            float w = rand1(k * 31 + q) * tau, t = .15f + .7f * rand1(k * 17 + q + 5);
            V3 out = add3(add3((V3){0}, n, cosf(w)), u, sinf(w));
            scorpion_hair(add3(add3(j[k], way[k], t * scorpion_ring[k] * (k == 5 ? .55f : 1) * U), out, fat * .9f * U), UNIT(add3(out, way[k], .4f)), .17f);
        }
    }
}
static void scorpion_arms(void) {
    static const scorpion_R femur[] = {{0, .06f, .06f, 0}, {.08f, .115f, .11f, 0}, {.30f, .135f, .125f, 0}, {.70f, .155f, .14f, 0}, {.92f, .135f, .12f, 0}, {1, .07f, .07f, 0}};
    static const scorpion_R patella[] = {{0, .06f, .06f, 0}, {.08f, .13f, .12f, 0}, {.32f, .19f, .165f, .02f}, {.65f, .20f, .175f, .02f}, {.90f, .145f, .13f, 0}, {1, .07f, .07f, 0}};
    static const scorpion_R hand[] = {{0, .06f, .06f, 0}, {.05f, .135f, .125f, 0}, {.17f, .25f, .19f, 0}, {.37f, .375f, .25f, -.02f}, {.60f, .415f, .265f, -.03f}, {.80f, .37f, .235f, -.03f}, {.95f, .25f, .17f, -.06f}, {1.03f, .05f, .04f, -.10f}};
    static const scorpion_R fixed[] = {{0, .15f, .14f, -.19f}, {.20f, .135f, .12f, -.205f}, {.45f, .108f, .095f, -.185f}, {.68f, .075f, .07f, -.125f}, {.85f, .042f, .042f, -.055f}, {.93f, .008f, .008f, -.01f}};
    static const scorpion_R moving[] = {{0, .07f, .07f, 0}, {.06f, .125f, .11f, .02f}, {.26f, .118f, .10f, .065f}, {.50f, .096f, .085f, .05f}, {.74f, .064f, .06f, -.02f}, {.90f, .035f, .035f, -.095f}, {.97f, .008f, .008f, -.14f}};
    float c = cosf(scorpion_a), d = sinf(scorpion_a);
    for (int k = 0; k < 2; k++) {
        float sgn = k ? 1 : -1, *q = scorpion_claw[k], a = scorpion_a + q[2], o = q[3];
        V3 up = {0, 0, 1}, s = scorpion_at(.80f, sgn * .36f, .38f, 0), w = scorpion_at(0, 0, 0, 0), e, x, n, u;
        w = (V3){w.x + (c * q[0] - d * q[1]) * U, w.y + (d * q[0] + c * q[1]) * U, (.50f + .03f * scorpion_walk * sinf(scorpion_t * 9 + k * 3)) * U};
        e = scorpion_knee(s, &w, .84f * U, .92f * U, (V3){-d * sgn - c * .10f, c * sgn - d * .10f, .30f});
        scorpion_ball(s, .125f, M(SKIN));
        scorpion_bone(s, e, up, femur, 6, 1, M(LIMB), 30 + k);
        scorpion_ball(e, .105f, M(SKIN));
        scorpion_bone(e, w, up, patella, 6, 1, M(LIMB), 33 + k);
        scorpion_ball(w, .115f, M(SKIN));
        x = UNIT((V3){cosf(a), sinf(a), -.13f}), n = (V3){-sinf(a) * sgn, cosf(a) * sgn, 0}, u = CROSS(x, n), u = u.z < 0 ? add3((V3){0}, u, -1) : u;
        LOFT(w, x, n, u, hand, 1, 1, M(HAND), 36 + k);
        V3 r = add3(w, x, .80f * U), hinge0 = add3(add3(w, x, .82f * U), n, .20f * U);
        LOFT(r, x, n, u, fixed, 1, 1, M(FINGER), 39 + k);
        V3 x1 = add3(add3((V3){0}, x, cosf(o)), n, sinf(o)), n1 = add3(add3((V3){0}, n, cosf(o)), x, -sinf(o));
        scorpion_ball(hinge0, .085f, M(SKIN));
        LOFT(hinge0, x1, n1, u, moving, 1, 1, M(FINGER), 42 + k);
        for (int t = 0; t < 7; t++) { // teeth on the inner edges
            float v = .22f + .095f * t, fat = .024f - .0015f * t;
            scorpion_ball(add3(add3(r, x, v * U), n, (-.060f + .20f * sq(fmaxf(0, v - .42f))) * U), fat, M(TOOTH));
            scorpion_ball(add3(add3(hinge0, x1, v * U), n1, (-.052f + .02f * v - .28f * sq(fmaxf(0, v - .45f))) * U), fat, M(TOOTH));
        }
        for (int t = 0; t < 9; t++) {
            float v = .2f + 1.2f * rand1(t * 7 + k + 60), out = t & 1 ? 1 : -1;
            scorpion_hair(add3(add3(w, x, v * U), n, out * (v < .9f ? .36f : .30f) * U), UNIT(add3(add3((V3){0}, n, out), x, .5f)), .16f);
        }
    }
}
static void scorpion_legs(void) {
    static const scorpion_R thigh[] = {{0, .05f, .05f, 0}, {.07f, .095f, .09f, 0}, {.35f, .125f, .105f, 0}, {.75f, .118f, .10f, 0}, {.94f, .085f, .08f, 0}, {1, .05f, .05f, 0}};
    static const scorpion_R shin[] = {{0, .045f, .045f, 0}, {.10f, .085f, .08f, 0}, {.45f, .098f, .085f, 0}, {.85f, .078f, .07f, 0}, {1, .04f, .04f, 0}};
    static const scorpion_R toe[] = {{0, .045f, .045f, 0}, {.12f, .060f, .058f, 0}, {.55f, .046f, .045f, 0}, {.92f, .028f, .028f, 0}, {1, .012f, .012f, 0}};
    float c = cosf(scorpion_a), s = sinf(scorpion_a);
    for (int n = 0; n < 8; n++) {
        int q = n % 4, side = n < 4 ? -1 : 1;
        float g = scorpion_foot[n].g, lift = g < 1 ? .26f * sinf(sat(g) * LG_PI) : 0, l = scorpion_leg[q], bow = (const float[]){.62f, .10f, -.42f, -.50f}[q];
        V3 up = {0, 0, 1}, hip = scorpion_at(scorpion_hip[q][0], side * scorpion_hip[q][1], .32f, 0), e = {scorpion_foot[n].at.x, scorpion_foot[n].at.y, (.02f + lift) * U};
        V3 hint = {c * bow - s * side * .25f, s * bow + c * side * .25f, .80f}, k = scorpion_knee(hip, &e, l * .42f * U, l * .62f * U, hint), d = add3(e, k, -1);
        V3 out = UNIT(add3(hint, d, -DOT(hint, d) / DOT(d, d))), a = add3(add3(k, d, .36f), out, .13f * U), b = add3(add3(k, d, .70f), out, .075f * U);
        scorpion_ball(hip, .10f, M(SKIN));
        scorpion_bone(hip, k, up, thigh, 6, 1, M(LIMB), 50 + n);
        scorpion_bone(k, a, up, shin, 5, 1, M(LIMB), 60 + n);
        scorpion_bone(a, b, up, shin, 5, .82f, M(LIMB), 70 + n);
        scorpion_bone(b, e, up, toe, 5, 1, M(TOE), 80 + n);
        V3 x = UNIT(add3(e, a, -1)), y = UNIT(CROSS(up, x));
        for (int t = 0; t < 8; t++) { // bristles that brush the sand
            float v = .15f + .1f * t, o = t & 1 ? 1 : -1;
            V3 root = v < .5f ? MIX3(a, b, v * 2) : MIX3(b, e, v * 2 - 1);
            scorpion_hair(add3(root, y, o * .045f * U), UNIT(add3(add3((V3){0}, y, o), x, .8f)), .13f);
        }
    }
}

// Sand, baked once: field 1 light, field 2 how much of a stone it is.
static void scorpion_sand(void) {
    float wave0 = PH * .040f, sx[9], sy[9], sr[9];
    for (int n = 0; n < 9; n++)
        sx[n] = PW * (.05f + .9f * rand1(n * 3 + 811)), sy[n] = PH / CT * (.06f + .88f * rand1(n * 3 + 812)), sr[n] = PH * (.008f + .016f * sq(rand1(n * 3 + 813)));
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH / CT, a = x / PH, b = y / PH;
            float q = fbm(a * 1.6f + 3, b * 1.6f + 8), big = fbm(a * .9f + 20, b * 1.3f + 4), f = (x * -.34f + y * .94f) / wave0 + q * 7 + .5f * noise(a * 9, b * 9);
            f -= floorf(f);
            float crest = f < .68f ? step3(0, .68f, f) : step3(1, .68f, f), soft = .35f + .65f * step3(.30f, .62f, fbm(a * 2.4f + 50, b * 2.4f));
            float l = .50f + .26f * (big - .5f) + (crest - .5f) * .20f * soft + (grain[k] - .5f) * .07f, stone = 0;
            for (int n = 0; n < 9; n++) {
                float u = (x - sx[n]) / sr[n], v = (y - sy[n]) / sr[n] * 1.25f;
                if (fabsf(u) > 4 || fabsf(v) > 4)
                    continue;
                float r = hypotf(u, v) * (1 + .22f * (noise(u * 1.3f + n * 9 + 9, v * 1.3f + 30) - .5f));
                float t = fmaxf(0, fminf(1.5f, (u * LX + v * LY) / (LX * LX + LY * LY))), away = hypotf(u - t * LX, v - t * LY);
                l *= 1 - .52f * step3(1.10f, .65f, away) * (r > 1);
                if (r < 1) {
                    float z = sqrtf(1 - r * r * .95f);
                    stone = 1, l = .22f + .52f * sat(-u * .50f - v * .42f + z * .62f) + .12f * (noise(u * 4 + 60, v * 4 + n * 7) - .5f);
                }
            }
            field[1][k] = l, field[2][k] = stone, field[7][k] = 0;
        }
}
static void scorpion_blur(float *f, int r) { // box, both ways, row by row for the cache
    const int w = scorpion_w, h = scorpion_h;
    float *t = scorpion_bl + (size_t)2 * w * h, *sum = scorpion_bl + (size_t)3 * w * h, k = 1.f / (2 * r + 1);
    for (int j = 0; j < h; j++) {
        float *a = f + j * w, *b = t + j * w, s = 0;
        for (int i = 0; i < r; i++)
            s += a[i];
        for (int i = 0; i < w; i++) {
            s += (i + r < w ? a[i + r] : 0) - (i > r ? a[i - r - 1] : 0);
            b[i] = s * k;
        }
    }
    memset(sum, 0, w * sizeof(float));
    for (int j = -r; j < h; j++) {
        const float *in = j + r < h ? t + (j + r) * w : NULL, *out = j > r ? t + (j - r - 1) * w : NULL;
        for (int i = 0; in && i < w; i++)
            sum[i] += in[i];
        for (int i = 0; out && i < w; i++)
            sum[i] -= out[i];
        for (int i = 0; j >= 0 && i < w; i++)
            f[j * w + i] = sum[i] * k;
    }
}
// Light on one sample of the animal.
static void scorpion_light(const scorpion_S *s, float x, float y, float *out) {
    static const V3 eye = {0, TILT, CT}, moon = {-.5414f, -.3760f, .7520f}, half = {-.3097f, .0194f, .9506f};
    V3 n = {s->x, s->y, s->z};
    float gx0 = (x + s->h * LX) / scorpion_q + 8, gy0 = (y + s->h * LY) / scorpion_q + 8, sun = 0, high = s->h + .13f * U;
    for (int k = 0; k < 5; k++) {
        int i = (int)(gx0 + (k == 1) * 1.6f - (k == 2) * 1.6f), j = (int)(gy0 + (k == 3) * 1.6f - (k == 4) * 1.6f);
        sun += i < 0 || j < 0 || i >= scorpion_w || j >= scorpion_h || scorpion_sh[j * scorpion_w + i] < high ? .2f : 0;
    }
    float nl = fmaxf(0, DOT(n, moon)), nh = fmaxf(0, DOT(n, half)), rim = 1 - fmaxf(0, DOT(n, eye)), sheen = nh * nh;
    sheen *= sheen, sheen *= sheen;
    sheen *= sheen;
    float spark = sq(sheen) * sheen, sky = .42f + .30f * n.z + .10f * n.y;
    rim = rim * rim * rim;
    V3 l = {mx - x, my / CT - y, .75f * U - s->h};
    float r2 = DOT(l, l), near = 1 / (1 + r2 / sq(1.15f * U));
    l = UNIT(l);
    float pl = fmaxf(0, DOT(n, l)), ph = fmaxf(0, DOT(n, UNIT(add3(l, eye, 1))));
    ph *= ph, ph *= ph, ph *= ph;
    float glint = near * s->gl * (.18f * ph + .60f * sq(sq(ph)));
    float m = nl * sun * 1.55f, g = s->gl * (sun * (.34f * sheen + .62f * spark) + .015f), e = rim * s->gl * .17f;
    // the pale quarter of the sky, mirrored in the armour
    float nv = 2 * DOT(n, eye), up = -.50f * nv * n.x - .58f * (nv * n.y - TILT) + .64f * (nv * n.z - CT);
    g += s->gl * .13f * step3(.45f, .95f, up) * (.45f + .55f * sun);
    out[0] += s->r * (sky + m + near * pl * 1.8f) + g * .74f + e * .55f + glint * 1.0f;
    out[1] += s->g * (sky + m + near * pl * 1.55f) + g * .88f + e * .85f + glint * .90f + near * rim * .05f;
    out[2] += s->b * (sky * 1.1f + m + near * pl * 1.2f) + g * 1.08f + e * 1.25f + glint * .68f + near * rim * .04f;
}

static void scorpion(bool first) {
    float dt = lg_clock(first);
    if (first) {
        U = fminf(PH * .118f, PW * .092f), scorpion_q = fmaxf(4, U / 22);
        scorpion_w = (int)(PW / scorpion_q) + 16, scorpion_h = (int)(PH / CT / scorpion_q) + 16;
        size_t n = (size_t)GW * SX * GH * SY, m = (size_t)scorpion_w * scorpion_h;
        free(scorpion_z), free(scorpion_s), free(scorpion_sh), free(scorpion_bl);
        scorpion_z = malloc(n * sizeof(float)), scorpion_s = malloc(n * sizeof *scorpion_s), scorpion_sh = malloc(m * sizeof(float)), scorpion_bl = malloc((m * 3 + scorpion_w) * sizeof(float));
        if (!scorpion_z || !scorpion_s || !scorpion_sh || !scorpion_bl)
            exit(1);
        scorpion_sand();
        for (int k = 0; k < 128 * 128; k++)
            scorpion_grit[k / 128][k % 128] = noise(k % 128 * .25f, k / 128 * .25f) - .5f;
        // It has just walked in: the first picture already has a real stance and tracks.
        float dx = mx - PW * .47f, dy = (my - PH * .56f) / CT, a = hypotf(dx, dy) > .5f * U ? atan2f(dy, dx) : -.5f;
        scorpion_p = P(mx - cosf(a) * U * 11, my / CT - sinf(a) * U * 11), scorpion_a = a;
        scorpion_v = scorpion_vy = scorpion_turn = scorpion_rear = scorpion_calm = scorpion_t = scorpion_lunge = scorpion_aim = scorpion_walk = scorpion_wish = 0;
        scorpion_hit = -1, scorpion_go = true, scorpion_side = scorpion_lean = cosf(a) > 0 ? -1 : 1;
        for (int k = 0; k < 2; k++)
            scorpion_claw[k][0] = 1.5f, scorpion_claw[k][1] = k ? .8f : -.8f, scorpion_claw[k][2] = 0, scorpion_claw[k][3] = .4f;
        for (int k = 0; k < 8; k++)
            scorpion_foot[k] = (scorpion_Foot){.at = scorpion_goal(k, 0), .g = 1};
        for (int k = 0; k < 130; k++)
            scorpion_step(.018f);
    }
    if (lg_flick(40, 1.5f) && scorpion_hit < 0)
        scorpion_wish = 2.5f; // stings as soon as the prey is in reach
    for (float left = dt; left > 1e-5f; left -= .0167f)
        scorpion_step(fminf(left, .0167f));

    const int wide = GW * SX;
    if (first || scorpion_box[2] < scorpion_box[0])
        scorpion_box[0] = scorpion_box[1] = 0, scorpion_box[2] = GW - 1, scorpion_box[3] = GH - 1;
    for (int j = scorpion_box[1] * SY; j < (scorpion_box[3] + 1) * SY; j++)
        for (int i = scorpion_box[0] * SX; i < (scorpion_box[2] + 1) * SX; i++)
            scorpion_z[j * wide + i] = -1e9f;
    scorpion_box[0] = GW, scorpion_box[1] = GH, scorpion_box[2] = scorpion_box[3] = -1;
    size_t count = (size_t)scorpion_w * scorpion_h;
    memset(scorpion_sh, 0, count * sizeof(float));

    float a0 = scorpion_a;
    scorpion_spine[0] = P(scorpion_p.x + cosf(a0) * scorpion_lunge * U, scorpion_p.y + sinf(a0) * scorpion_lunge * U);
    for (int k = 1; k < 24; k++) {
        float b = a0 + scorpion_rear * step3(0, 2.3f, k * .1f - .05f);
        scorpion_spine[k] = P(scorpion_spine[k - 1].x - cosf(b) * .1f * U, scorpion_spine[k - 1].y - sinf(b) * .1f * U);
    }
    scorpion_tail(), scorpion_arms(), scorpion_trunk(), scorpion_legs(); // top first: hidden points are cheap

    // Shadow on the sand: crisp under low parts, soft under the raised tail.
    float *low = scorpion_bl, *high = scorpion_bl + count;
    for (size_t k = 0; k < count; k++)
        high[k] = scorpion_sh[k] > .85f * U, low[k] = (scorpion_sh[k] > .01f * U) - high[k];
    scorpion_blur(low, 1), scorpion_blur(low, 1), scorpion_blur(high, 2), scorpion_blur(high, 3);

    float fade = expf(-dt / 9), lamp0 = 1 / sq(PH * .17f);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, sy = (j + .5f) * CH, y = sy / CT, *print = &field[7][k];
            *print *= fade;
            int si = MIN((int)(x / scorpion_q) + 8, scorpion_w - 1), sj = MIN((int)(y / scorpion_q) + 8, scorpion_h - 1);
            size_t q = (size_t)sj * scorpion_w + si;
            float dark = 1 - (1 - .58f * low[q]) * (1 - .48f * high[q]), r2 = (sq(x - mx) + sq(sy - my)) * lamp0, near = 1 / (1 + r2) / (1 + .25f * r2);
            float v = (sq((x - PW * .5f) / PW) + sq((sy - PH * .46f) / PH)) * 1.5f, l = field[1][k] * (1.04f - v) * (1 + .75f * *print);
            float m = l * (1 - dark), R = m * 1.22f + l * .06f, G = m * 1.30f + l * .10f, B = m * 1.44f + l * .19f, d = .10f + .88f * (m + .10f * l);
            R += near * l * .52f, G += near * l * .40f, B += near * l * .16f, d += near * .20f * l;
            if (field[2][k] > 0)
                R *= .80f, G *= .84f, B *= .92f;
            if (i >= scorpion_box[0] && i <= scorpion_box[2] && j >= scorpion_box[1] && j <= scorpion_box[3]) {
                float c[3] = {0}, n = 0;
                for (int z0 = 0; z0 < SX * SY; z0++) {
                    int b = z0 / SX, e = z0 % SX, z = (j * SY + b) * wide + i * SX + e;
                    if (scorpion_z[z] < -1e8f)
                        continue;
                    const scorpion_S *s = scorpion_s + z;
                    float px = (i + (e + .5f) / SX) * CW, py = ((j + (b + .5f) / SY) * CH + s->h * TILT) / CT, over = -1e9f, o[3] = {0};
                    if (i > 0 && i < GW - 1 && j > 0 && j < GH - 1)
                        over = fmaxf(fmaxf(scorpion_z[z - 1], scorpion_z[z + 1]), fmaxf(scorpion_z[z - wide], scorpion_z[z + wide]));
                    scorpion_light(s, px, py, o);
                    float cut = over > scorpion_z[z] + .16f * U ? .45f : 1; // parts stand off from what lies below
                    c[0] += o[0] * cut, c[1] += o[1] * cut, c[2] += o[2] * cut, n++;
                }
                if (n > 0) {
                    c[0] /= n, c[1] /= n, c[2] /= n, n /= SX * SY;
                    tone(&c[0], &c[1], &c[2]);
                    float lum = c[0] * .3f + c[1] * .5f + c[2] * .2f;
                    R = mixf(R, c[0], n), G = mixf(G, c[1], n), B = mixf(B, c[2], n), d = mixf(d, .50f + .62f * lum, n);
                }
            }
            cell(i, j, shade(d, grain[k]), R, G, B);
        }
}
#undef CT
#undef TILT
#undef LX
#undef LY
#undef SX
#undef SY
#undef REST
#undef M
#undef DOT
#undef UNIT
#undef CROSS
#undef MIX3
#undef U
#undef LOFT
