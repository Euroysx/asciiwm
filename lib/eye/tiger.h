// ---- tiger: a Bengal tiger seen by a tilted drone at night. It stalks the light on your pointer.
// World: px on the ground, x right, y towards the viewer, z up. All body measures are in units of
// L, nose to rump (1.85 m in a grown male), x counted forward from the rump. The skin is a set of
// lofted tubes, drawn as triangles into 2x3 samples per cell, lit by the moon with a shadow map.
#define TIGER_SX 2
#define TIGER_SY 3
#define TIGER_SM 340  // shadow map
#define TIGER_VM 8200 // vertices
#define TIGER_TN 30   // joints of the tail
#define TIGER_SE .545f // camera 33 degrees above the horizon
#define TIGER_CE .839f
#define TIGER_EYE .22f // height of the light over the ground, in L
enum { TIGER_TRUNK, TIGER_HEAD, TIGER_FORE, TIGER_HIND, TIGER_PAW, TIGER_TAIL, TIGER_EAR, TIGER_TEX };
typedef struct {
    V3 p, n, s; // world, normal, screen samples + depth
    float u, v, hx, hy;
} TigerVert;
typedef struct {
    V3 c, a, b;          // centre, unit axes for angle 0 and 90 degrees
    float up, dn, side;  // half sizes along +a, -a, b
} TigerRing;
typedef struct {
    float c[3], glow, n[3], hx, hy;
    int id;
} TigerPix;
static struct {
    Point w, seen, old, from, to;  // withers on the ground, pointer on the ground, pounce
    float a, h, v, vs, om;         // heading of chest and hips, speed ahead and sideways, turn rate
    float nk, np, hz, low, lie, phase, still, act, zf, zh, wig, ear[2], blade[2], shove[2];
    float pb, ps;                  // plan: body heading at the goal, side of the bent neck
    bool parked;
    struct { Point p, from, to; float u, z, yaw; bool up; } f[4]; // LH LF RH RF
    Point print[2];
    float ta[TIGER_TN];
} tg;
static TigerVert tg_v[TIGER_VM];
static struct { int at, n, m, tex, id; float k; } tg_part[24];
static float tg_dim[16]; // legs on the far side are darker
static int tg_vn, tg_pn, tg_w, tg_h;
static float tg_L, *tg_z, tg_sm[TIGER_SM][TIGER_SM];
static TigerPix *tg_px;
static const int tg_tw[TIGER_TEX] = {640, 224, 160, 160, 64, 256, 48}, tg_th[TIGER_TEX] = {320, 224, 72, 72, 72, 32, 72};
static unsigned char *tg_tex[TIGER_TEX];
static const V3 tg_moon = {-.50f, .33f, .80f};

static float tiger_bell(float x) { return expf(-x * x); }
static float tiger_arc(float a) { return atan2f(sinf(a), cosf(a)); }
static float tiger_tab(const float *t, int n, float x) { // smooth curve through evenly spaced values
    x = sat(x) * (n - 1.001f);
    int i = x;
    x -= i;
    float a = t[MAX(0, i - 1)], b = t[i], c = t[i + 1], d = t[MIN(n - 1, i + 2)];
    return b + .5f * x * (c - a + x * (2 * a - 5 * b + 4 * c - d + x * (3 * (b - c) + d - a)));
}
static V3 tiger_v(float x, float y, float z) { return (V3){x, y, z}; }
static V3 tiger_cross(V3 a, V3 b) { return tiger_v(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
static float tiger_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 tiger_unit(V3 a) { return add3(tiger_v(0, 0, 0), a, 1 / sqrtf(tiger_dot(a, a) + 1e-12f)); }

// ---- coat. Baked once; every texture runs along the part (u) and around it (v, 0 = back or outside).
static float tiger_line(float d, float w) { return step3(w + .0024f, w - .0024f, fabsf(d)) * (w > .0006f); }
static float tiger_stripes(float x, float ap, int side) {
    float dark = 0;
    x += .006f * (noise(x * 90, ap * 16 + side * 9) - .5f);
    for (int n = -1; n < 20; n++)
        for (int kind = 0; kind < 2; kind++) {
            uint32_t s = 900 + n * 7 + side * 1310 + kind * 9770;
            float r1 = rand1(s), r2 = rand1(s + 1), r3 = rand1(s + 2), r4 = rand1(s + 3), r5 = rand1(s + 4), r6 = rand1(s + 5);
            // close together on the hips, wider apart towards the neck
            float x0 = .036f + n * (.0335f + .00062f * n) + .030f * (r1 - .5f), a0 = .16f * r2, a1 = 1.60f + .9f * r3, w = .0072f + .0085f * r4 * r4 + .0026f * tiger_bell((x0 - .12f) / .12f);
            if (kind) {
                x0 += .019f, w *= .60f;
                if (r5 < .5f)
                    a0 = .85f + .6f * r2, a1 = 2.0f + .6f * r3;
                else
                    a0 = .06f + .3f * r2, a1 = .55f + .6f * r3;
            }
            if (fabsf(x - x0) > .11f)
                continue;
            float sh = tiger_bell((x0 - .60f) / .060f); // nearly plain shoulders
            w *= 1 - .42f * sh, a1 -= (a1 - a0) * .25f * sh;
            if (sh > .75f && kind)
                continue;
            float t = (ap - a0) / (a1 - a0);
            if (t <= 0 || t >= 1)
                continue;
            float cx = x0 + (r1 - .62f) * .045f * t + .022f * (noise(t * 2.8f + n * 3.1f, s * .37f) - .5f) + .055f * t * t * step3(.30f, .08f, x0);
            w *= kind ? powf(4 * t * (1 - t), .55f) : powf(fminf(1, 6 * t), .6f) * sqrtf(1 - t) * 1.12f;
            float sep = 0;
            w *= 1 - 1.1f * (r6 > .45f && !kind) * tiger_bell((t - .25f - .5f * r3) / .07f); // broken
            if (r4 > .70f)
                sep = (.009f + .006f * r6) * sinf(t * 3.14f); // a doubled stripe closes at both ends
            else if (r5 > .52f && t > .45f)
                sep = .034f * (t - .45f); // a fork
            dark = fmaxf(dark, sep > .001f ? fmaxf(tiger_line(x - cx - sep, w * .66f), tiger_line(x - cx + sep, w * .60f)) : tiger_line(x - cx, w));
        }
    return dark;
}
static void tiger_mix(float *c, float r, float g, float b, float t) {
    t = sat(t);
    c[0] = mixf(c[0], r, t), c[1] = mixf(c[1], g, t), c[2] = mixf(c[2], b, t);
}
static void tiger_dye(int tex, float u, float v, float *c) {
    float p = v * tau, ap = p > 3.14159f ? tau - p : p, dark = 0, hair = 1;
    int side = p > 3.14159f;
    c[0] = .84f, c[1] = .42f, c[2] = .12f, c[3] = 0;
    if (tex == TIGER_TRUNK) {
        float x = u * .86f;
        tiger_mix(c, .66f, .28f, .06f, tiger_bell(ap / .40f) * .8f);
        tiger_mix(c, .90f, .60f, .28f, step3(.8f, 1.6f, ap) * .85f);
        tiger_mix(c, .93f, .87f, .74f, step3(1.60f, 2.05f, ap + .25f * noise(x * 14, side * 5) - .12f));
        dark = tiger_stripes(x, ap, side);
        dark *= .74f + .26f * step3(.10f, .55f, ap); // brown-black along the spine, so the outline stays whole
        float q = ap - x * 2.2f;
        hair = .76f + .30f * noise(x * 26 + side * 50, q * 21) + .20f * noise(x * 60 + 9, q * 44);
    } else if (tex == TIGER_FORE || tex == TIGER_HIND) {
        bool hind = tex == TIGER_HIND; // angle 0 outside, 90 degrees in front
        tiger_mix(c, .92f, .60f, .27f, step3(.45f, .85f, u) * .75f);
        tiger_mix(c, .90f, .74f, .52f, step3(1.7f, 2.4f, ap));
        for (int n = 0; n < (hind ? 11 : 9); n++) {
            float r = rand1(n * 5 + hind * 90 + 40), r2 = rand1(n * 5 + hind * 90 + 41);
            float s0 = hind ? .06f + n * .078f : .40f + n * .062f, w = hind ? .0165f - n * .0006f : .0095f;
            float mid = hind ? 5.0f + 1.6f * r : 3.6f + 2.4f * r, d = tiger_arc(p - mid), reach = hind ? 1.7f + .8f * r2 : 1.1f + .7f * r2;
            float t = 1 - sq(d / reach);
            if (t > 0)
                dark = fmaxf(dark, step3(1.35f, .65f, fabsf(u - s0 - .030f * d * (r2 - .3f) - .016f * (noise(d * 2 + n * 4, 3) - .5f)) / (w * sqrtf(t))));
        }
        hair = .78f + .30f * noise(u * 16, p * 5) + .20f * noise(u * 34, p * 11);
    } else if (tex == TIGER_PAW) {
        tiger_mix(c, .92f, .66f, .36f, .8f), tiger_mix(c, .93f, .82f, .64f, step3(.45f, .9f, u) * .7f + .5f * step3(.8f, 1.6f, ap));
        for (int n = -1; n <= 1; n++) // toes
            dark = fmaxf(dark, .85f * step3(.09f, .03f, fabsf(sinf(p) - n * .46f)) * step3(.55f, .72f, u) * (ap < 1.7f));
        hair = .85f + .25f * noise(u * 9, p * 5);
    } else if (tex == TIGER_TAIL) {
        tiger_mix(c, .93f, .84f, .68f, step3(1.5f, 2.2f, ap) + step3(.5f, .9f, u) * .55f);
        float k = u * 11.5f, f = k - floorf(k), wide = .15f + .12f * u;
        dark = step3(wide + .06f, wide - .03f, fabsf(f - .5f + .05f * sinf(p * 2 + k))) * step3(3.0f, 2.3f, ap - u * 1.5f);
        dark = fmaxf(dark, step3(.925f, .94f, u));
        hair = .8f + .35f * noise(u * 60, p * 4);
    } else if (tex == TIGER_EAR) { // angle 0 is the back of the ear
        float y = sinf(p);
        if (ap < 1.57f) {
            tiger_mix(c, .13f, .10f, .095f, step3(.30f, .45f, u) * step3(.90f, .70f, fabsf(y)) * step3(.95f, .86f, u));
            tiger_mix(c, 1.0f, .97f, .90f, step3(1.0f, .72f, hypotf((u - .56f) / .19f, y / .40f)));
        } else {
            tiger_mix(c, .95f, .90f, .80f, 1);
            tiger_mix(c, .34f, .19f, .13f, step3(1, .5f, hypotf((u - .42f) / .30f, y / .50f)) * .85f), tiger_mix(c, .40f, .20f, .08f, step3(.80f, .90f, u) + step3(.88f, .95f, fabsf(y)));
        }
    } else { // head, u from the back of the skull to the nose
        float f = u;
        tiger_mix(c, .95f, .90f, .80f, step3(1.25f, 1.62f, ap + .22f * step3(.66f, .74f, f)));              // cheeks, jaw
        tiger_mix(c, .96f, .92f, .84f, step3(.62f, .85f, ap) * step3(.69f, .77f, f));                      // muzzle
        tiger_mix(c, .97f, .93f, .84f, 2.0f * tiger_bell(hypotf((f - .500f) / .070f, (ap - .62f) / .28f))); // brow
        tiger_mix(c, .97f, .93f, .84f, 1.4f * tiger_bell(hypotf((f - .62f) / .08f, (ap - 1.40f) / .24f)));        // under the eye
        for (int n = 0; n < 4; n++) { // forehead: arched bars, closer to the brow
            float f0 = .08f + n * .108f + .08f * sq(ap / .8f) * (n < 2 ? -1 : .3f), w = .031f * sqrtf(sat(1 - sq((ap - .30f) / (.62f - .05f * n))));
            dark = fmaxf(dark, step3(1.3f, .7f, fabsf(f - f0) / fmaxf(w, 1e-4f)) * (w > .003f));
        }
        dark = fmaxf(dark, step3(.19f, .11f, ap) * step3(.04f, .08f, f) * step3(.47f, .38f, f));
        for (int n = 0; n < 3; n++) { // cheek bars sweep back into the ruff
            float t = (ap - .98f - .10f * n) / 1.35f, f0 = .10f + n * .145f + .08f * t * (n - 1.2f), w = .032f * sqrtf(sat(4 * t * (1 - t)));
            dark = fmaxf(dark, step3(1.3f, .7f, fabsf(f - f0) / fmaxf(w, 1e-4f)) * (w > .003f));
        }
        float e = hypotf((f - .620f) / .056f, (ap - .96f) / .22f);
        dark = fmaxf(dark, step3(2.25f, 1.8f, e));
        dark = fmaxf(dark, step3(.13f, .07f, fabsf(ap - 1.02f + (f - .66f) * 2.4f)) * step3(.64f, .67f, f) * step3(.80f, .72f, f) * .9f); // tear line
        dark = fmaxf(dark, step3(.17f, .09f, fabsf(ap - 1.95f + (f - .7f) * .8f)) * step3(.70f, .76f, f));                       // lips
        for (int n = 0; n < 9; n++) // whisker spots
            dark = fmaxf(dark, .55f * step3(1, .5f, hypotf((f - .80f - .04f * (n % 3)) / .010f, (ap - 1.05f - .18f * (n / 3)) / .05f)));
        hair = .82f + .26f * noise(f * 16, p * 7) + .14f * noise(f * 40, p * 14);
        if (f > .925f && ap < 1.12f) // nose
            c[0] = .66f, c[1] = .36f, c[2] = .30f, dark = step3(.85f, 1.05f, ap), hair = 1;
        if (e < 1.12f) // eye
            c[0] = 1.0f, c[1] = .66f, c[2] = .12f, dark = 0, hair = 1, c[3] = 1;
    }
    tiger_mix(c, .035f, .028f, .030f, dark * .96f);
    for (int k = 0; k < 3; k++)
        c[k] *= hair;
}
static void tiger_bake(void) {
    for (int t = 0; t < TIGER_TEX; t++) {
        if (!(tg_tex[t] = malloc(4 * tg_tw[t] * tg_th[t])))
            exit(1);
        for (int j = 0; j < tg_th[t]; j++)
            for (int i = 0; i < tg_tw[t]; i++) {
                float c[4];
                tiger_dye(t, (i + .5f) / tg_tw[t], (j + .5f) / tg_th[t], c);
                for (int k = 0; k < 4; k++)
                    tg_tex[t][4 * (j * tg_tw[t] + i) + k] = sat(c[k]) * 255;
            }
    }
}

// ---- skeleton
static float tiger_yaw(float x) { // direction of the spine at x: the back bends between hips and shoulders, the neck ahead of them
    return x < .60f ? tg.a + tiger_arc(tg.h - tg.a) * step3(.56f, .16f, x) : tg.a + tg.nk * .80f * step3(.62f, .84f, x);
}
static Point tiger_spine(float x, float *ang) { // ground point under the spine
    Point p = tg.w;
    float dx = (x - .60f) / 12, th = tiger_yaw(x), sway = tg.wig * step3(.45f, .10f, x) * tg_L;
    for (int k = 0; k < 12; k++) {
        float q = tiger_yaw(.60f + (k + .5f) * dx);
        p.x += cosf(q) * dx * tg_L, p.y += sinf(q) * dx * tg_L;
    }
    if (ang)
        *ang = th;
    return P(p.x - sinf(th) * sway, p.y + cosf(th) * sway);
}
static Point tiger_home(int n, float *ang) { // where paw n wants to stand
    bool fore = n & 1;
    float th, s = (n < 2 ? -1 : 1) * (fore ? .064f : .068f) * tg_L * (1 + .12f * tg.lie);
    // at rest no leg hides another: the far fore paw stands ahead, the far hind paw behind
    float split = cosf(tg.a) * (n < 2 ? .080f : -.080f) * (fore ? 1 : -1) * (1 - tg.lie) * (1 - sat(3 * fabsf(tg.v) / tg_L));
    Point p = tiger_spine((fore ? .635f + .20f * tg.lie : .075f + .06f * tg.lie) + split, &th);
    if (ang)
        *ang = th;
    return P(p.x - sinf(th) * s, p.y + cosf(th) * s);
}
static float tiger_cost(float b, float s) { // how badly a body with heading b would sit at the pointer
    float L = tg_L, r = (.67f - .05f * fabsf(s)) * L, out = 0;
    Point w = P(tg.seen.x - cosf(b + s) * r, tg.seen.y - sinf(b + s) * r);
    for (int k = 0; k < 4; k++) {
        float q = (.12f - .36f * k) * L, x = w.x + cosf(b) * q, y = (w.y + sinf(b) * q) * TIGER_SE;
        out += (k < 3 ? 1 : .5f) * (fmaxf(0, .10f * L - x) + fmaxf(0, x - PW + .10f * L) + fmaxf(0, (k < 3 ? .43f : .22f) * L - y) + fmaxf(0, y - PH + .11f * L));
    }
    return 7 * out / L + .55f * separation(w, tg.w) / L + .30f * fabsf(tiger_arc(b - tg.a)) + .42f * fabsf(s);
}
static Point tiger_inside(Point p) { // the nearest place where the whole animal is in the picture
    return P(fmaxf(.14f * tg_L, fminf(PW - .14f * tg_L, p.x)), fmaxf(.44f * tg_L / TIGER_SE, fminf((PH - .12f * tg_L) / TIGER_SE, p.y)));
}
static Point tiger_goal(void) { // where the withers should stand: near the light, but with the rump in the picture too
    float r = (.67f - .05f * fabsf(tg.ps)) * tg_L;
    Point g = tiger_inside(P(tg.seen.x - cosf(tg.pb + tg.ps) * r, tg.seen.y - sinf(tg.pb + tg.ps) * r));
    Point hip = P(g.x - cosf(tg.pb) * .66f * tg_L, g.y - sinf(tg.pb) * .66f * tg_L), in = tiger_inside(hip);
    return shift2(g, in.x - hip.x, in.y - hip.y);
}
static void tiger_step(float dt) {
    float L = tg_L, top = fmaxf(1.35f * L, .43f * (PW + PH / TIGER_SE)), best = tiger_cost(tg.pb, tg.ps) - .15f;
    bool plan = separation(tg.seen, tg.old) > .03f * L; // a new plan only for a new place, or it would dither
    if (plan)
        tg.old = tg.seen;
    for (int k = 0; plan && k < 24; k++)
        for (int s = -2; s <= 2; s++) {
            float b = k * tau / 24, c = tiger_cost(b, s * .52f);
            if (c < best)
                best = c, tg.pb = b, tg.ps = s * .52f;
        }
    Point g = tiger_goal();
    float far = separation(g, tg.w), carrot = fminf(.5f * far, .55f * L), want = 0, side = 0, turn = 0, off = tiger_arc(tg.pb - tg.a);
    float lure = separation(tg.seen, tg.w) / L, lowto = step3(1.5f, .85f, lure), lieto = 0;
    tg.parked = tg.parked ? far < .17f * L && fabsf(off) < .75f : far < .05f * L && fabsf(off) < .30f;
    if (tg.act < 0) {
        if (!tg.parked) {
            // never lose sight of the light: the body stays within reach of the neck, and backs off when too close
            float sight = atan2f(tg.seen.y - tg.w.y, tg.seen.x - tg.w.x), miss = tiger_arc(sight - tg.a), rest = tiger_arc(tg.pb - sight);
            Point via = tiger_inside(P(g.x - cosf(tg.pb) * carrot, g.y - sinf(tg.pb) * carrot));
            float path = tiger_arc(atan2f(via.y - tg.w.y, via.x - tg.w.x) - sight), err;
            if (far < .45f * L || (fabsf(path) > 1.9f && far < .9f * L)) { // close: small steps to any side while the body comes round
                float go = fminf(2.4f * far, .46f * L) / fmaxf(far, 1), gx0 = (g.x - tg.w.x) * go, gy0 = (g.y - tg.w.y) * go;
                err = tiger_arc(sight + fmaxf(-1.25f, fminf(1.25f, rest)) - tg.a);
                want = gx0 * cosf(tg.a) + gy0 * sinf(tg.a), side = fmaxf(-.30f * L, fminf(.30f * L, gy0 * cosf(tg.a) - gx0 * sinf(tg.a)));
            } else if (fabsf(miss) > 1.45f) { // it is behind: round in a tight bow, on the side where there is room
                float room = cosf(tg.a) * (PH * .5f / TIGER_SE - tg.w.y) - sinf(tg.a) * (PW * .5f - tg.w.x);
                err = fabsf(miss) > 2.4f && fabsf(tg.om) < 1 ? copysignf(3, room) : miss, want = .42f * L;
            } else {
                err = tiger_arc(sight + fmaxf(-1.2f, fminf(1.2f, path)) - tg.a);
                want = fminf(2.1f * far, top) * fmaxf(.16f, cosf(fminf(1.45f, fabsf(err))));
            }
            turn = fmaxf(-2.7f, fminf(2.7f, err * 4.2f));
            tg.still = 0;
        } else {
            tg.still += dt;
            lowto = tg.still < .3f ? 1 : .8f, lieto = step3(7, 10, tg.still);
        }
        want *= 1 - .85f * sat(tg.lie * 1.5f);
    } else { // pounce: crouch and wiggle, leap, hold it down, stand up
        float before = tg.act;
        tg.act += dt, tg.still = 0, lowto = tg.act < .55f ? 1.25f : tg.act < 1.35f ? .75f : .2f;
        if (tg.act < .55f)
            turn = fmaxf(-5, fminf(5, tiger_arc(atan2f(tg.seen.y - tg.w.y, tg.seen.x - tg.w.x) - tg.a) * 9));
        else if (before < .55f) {
            float go = fmaxf(.05f * L, fminf(separation(tg.seen, tg.w) - .17f * L, 1.0f * L)), c = cosf(tg.a), s = sinf(tg.a);
            tg.from = tg.w, tg.to = tiger_inside(P(tg.w.x + c * go, tg.w.y + s * go));
            Point hip = P(tg.to.x - c * .66f * L, tg.to.y - s * .66f * L), in = tiger_inside(hip);
            tg.to = shift2(tg.to, in.x - hip.x, in.y - hip.y);
            for (int n = 0; n < 4; n++) {
                float q = n & 1 ? .17f : -.40f, o = (n < 2 ? -1 : 1) * .055f;
                tg.f[n].from = tg.f[n].p, tg.f[n].up = true, tg.f[n].u = 0, tg.f[n].yaw = tg.a;
                tg.f[n].to = P(tg.to.x + (c * q - s * o) * L, tg.to.y + (s * q + c * o) * L);
            }
        }
        if (tg.act >= .55f && before < 1.0f) {
            float u = sat((tg.act - .55f) / .42f);
            tg.w = lerp(tg.from, tg.to, u * (1.25f - .25f * u));
            for (int n = 0; n < 4; n++) {
                float q = n & 1 ? sat(u * 1.25f) : sat((u - .30f) / .70f);
                tg.f[n].p = lerp(tg.f[n].from, tg.f[n].to, step3(0, 1, q) * .6f + .4f * q), tg.f[n].z = (n & 1 ? .30f : .17f) * L * sinf(3.14159f * q);
                if (q >= 1)
                    tg.f[n].up = false, tg.f[n].z = 0, tg.print[n > 1] = tg.f[n].p;
            }
        }
        if (tg.act > 1.75f)
            tg.act = -1, tg.pb = tg.a, tg.ps = 0;
    }
    bool leap = tg.act >= .55f && tg.act < .97f;
    float air = leap ? sinf((tg.act - .55f) / .42f * 3.14159f) : 0, rear = leap ? sinf((tg.act - .55f) / .42f * tau) : 0;
    tg.wig = tg.act >= .08f && tg.act < .55f ? .016f * sinf((tg.act - .08f) * 24) : tg.wig * expf(-dt * 12);
    tg.v += (want - tg.v) * (1 - expf(-dt * (fabsf(want) < fabsf(tg.v) ? 7 : 5)));
    tg.vs += (side * (1 - .85f * sat(tg.lie * 1.5f)) - tg.vs) * (1 - expf(-dt * 6));
    if (tg.act >= .55f)
        tg.v = tg.vs = 0;
    tg.om += (turn - tg.om) * (1 - expf(-dt * 9));
    tg.a = tiger_arc(tg.a + tg.om * dt);
    tg.w.x += (cosf(tg.a) * tg.v - sinf(tg.a) * tg.vs) * dt, tg.w.y += (sinf(tg.a) * tg.v + cosf(tg.a) * tg.vs) * dt;
    if (tg.act < .55f) { // the edge of the picture turns it back gently, withers first, then the rump
        tg.w = lerp(tg.w, tiger_inside(tg.w), 1 - expf(-dt * 5));
        Point hip = tiger_spine(-.06f, NULL), in = tiger_inside(hip);
        float q = 1 - expf(-dt * (tg.act < 0 ? 2.6f : 7));
        tg.w = shift2(tg.w, (in.x - hip.x) * q, (in.y - hip.y) * q);
    }
    // the hips are towed, and step round when the back is bent too far
    float bend = tiger_arc(tg.a - tg.h), over = fabsf(bend) - .62f;
    tg.h = tiger_arc(tg.h + (sinf(bend) * fabsf(tg.v) / (.42f * L) + (over > 0 ? copysignf(over * 6, bend) : 0) + bend * 1.3f * (1 - tg.lie) + (tg.act >= .55f ? bend * 6 : 0)) * dt);
    tg.low += (lowto - tg.low) * (1 - expf(-dt * (tg.act >= 0 ? 9 : 2.6f)));
    tg.lie += (lieto - tg.lie) * (1 - expf(-dt * (lieto > tg.lie ? 2.2f : 7)));
    // walk: left hind, left fore, right hind, right fore, a quarter of a stride apart
    float quick = sat(fabsf(tg.v) / L), stride = (.50f + .16f * fabsf(tg.v) / L) * L, duty = mixf(.76f, .62f, quick) - .14f * sat(fabsf(tg.v) / L - 1.4f), go = fabsf(tg.v) + fabsf(tg.vs) * 1.4f + fabsf(tg.om) * .20f * L;
    float beat = go > .02f * L ? fminf(go / stride, 2.9f) : 0;
    tg.phase += beat * dt, tg.phase -= floorf(tg.phase);
    int flying = 0;
    for (int n = 0; n < 4; n++)
        flying += tg.f[n].up;
    for (int n = 0; n < 4 && tg.act < .55f; n++) {
        float pl = tg.phase - n * .25f, th;
        pl -= floorf(pl);
        Point home = tiger_home(n, &th);
        float gap = separation(tg.f[n].p, home) / L;
        if (!tg.f[n].up && flying < 2 && (beat > 0 ? pl > duty || gap > .27f : gap > .055f && !flying && (tg.lie < .4f || gap > .15f)))
            tg.f[n].up = true, tg.f[n].u = 0, tg.f[n].from = tg.f[n].p, flying++;
        if (tg.f[n].up) {
            float rate = fmaxf(beat / (1 - duty), 2.6f), left = (1 - tg.f[n].u) / rate, ahead = left + (beat > 0 ? .5f * duty / beat : 0);
            float th2 = th + tg.om * left * .7f, go2 = fmaxf(-.19f * L, fminf(.165f * L + tg.v * left, tg.v * ahead));
            float slip = tg.vs * fminf(ahead, .5f);
            Point to = P(home.x + cosf(th2) * go2 - sinf(th2) * slip, home.y + sinf(th2) * go2 + cosf(th2) * slip);
            if (!(n & 1) && separation(to, tg.print[n > 1]) < .11f * L)
                to = lerp(to, tg.print[n > 1], .85f); // the hind paw takes the print of the fore paw
            float u = tg.f[n].u = fminf(1, tg.f[n].u + rate * dt), e = u * u * (3 - 2 * u);
            tg.f[n].to = u < .15f ? to : lerp(tg.f[n].to, to, 1 - expf(-dt * 14 * (1 - u)));
            tg.f[n].p = lerp(tg.f[n].from, tg.f[n].to, e);
            tg.f[n].z = (n & 1 ? .062f : .046f) * L * powf(sat(sinf(3.14159f * u)), 1.2f) * (.55f + .45f * quick);
            tg.f[n].yaw += tiger_arc(th2 - tg.f[n].yaw) * e;
            if (u >= 1) {
                tg.f[n].up = false, tg.f[n].z = 0;
                if (n & 1)
                    tg.print[n > 1] = tg.f[n].p;
            }
        }
    }
    // shoulder blades: the loaded leg pushes its blade above the line of the back
    for (int s = 0; s < 2; s++) {
        int n = s * 2 + 1;
        float th, load = tg.f[n].up ? 0 : 1;
        Point home = tiger_home(n, &th);
        float ahead = ((tg.f[n].p.x - home.x) * cosf(th) + (tg.f[n].p.y - home.y) * sinf(th)) / L;
        load *= .45f + .55f * tiger_bell(ahead / .12f);
        tg.blade[s] += (load - tg.blade[s]) * (1 - expf(-dt * 11));
        tg.shove[s] += (fmaxf(-.2f, fminf(.2f, ahead)) - tg.shove[s]) * (1 - expf(-dt * 20));
    }
    float bob = .006f * cosf(tg.phase * tau * 2) * quick, dz = -.050f * tg.low * (1 - tg.lie) - .215f * tg.lie;
    float zf = dz + bob + air * .24f + rear * .11f, zh = dz - bob + air * .20f - rear * .10f + (tg.act >= 0 && tg.act < .55f ? .035f : 0);
    tg.zf += (zf - tg.zf) * (1 - expf(-dt * 22)), tg.zh += (zh - tg.zh) * (1 - expf(-dt * 22));
    // the head turns first, stays level, and looks at the light
    Point hd = tiger_spine(.84f, NULL);
    float dx = tg.seen.x - hd.x, dy = tg.seen.y - hd.y, d = hypotf(dx, dy), yaw = fmaxf(-1.35f, fminf(1.35f, tiger_arc(atan2f(dy, dx) - tg.a)));
    if (d < .12f * L)
        yaw = tg.nk;
    if (tg.parked) // never quite still
        yaw += .035f * sinf(lg_time * .53f) + .025f * sinf(lg_time * 1.21f);
    float most = 5.5f * dt;
    tg.nk += fmaxf(-most, fminf(most, (yaw - tg.nk) * (1 - expf(-dt * 9))));
    float calm = tg.parked ? 1 : 0, hz = .425f + calm * (.0035f * sinf(lg_time * 2.2f) + .004f * sinf(lg_time * .7f)) + dz * mixf(1.0f, .72f, tg.lie) - .015f * tg.low + air * .24f + rear * .10f + (tg.act > .97f && tg.act < 1.4f ? -.05f : 0);
    tg.hz += (hz - tg.hz) * (1 - expf(-dt * 10));
    float pitch = fmaxf(-.55f, atan2f(TIGER_EYE - .01f - tg.hz, d / L)) + .38f * sat(sinf(tg.a + tg.nk)); // towards the viewer it lifts its face
    tg.np += (pitch - tg.np) * (1 - expf(-dt * 8));
    // the tail trails: every joint lags behind the one before, so a turn throws it to the outside
    tg.ta[0] += tiger_arc(tg.h + 3.14159f - tg.wig * 9 - tg.ta[0]) * (1 - expf(-dt * 12));
    float lash = .045f + .025f * sat(tg.v / L);
    for (int k = 1; k < TIGER_TN; k++) {
        float t = k / (TIGER_TN - 1.f), tip = tiger_bell((t - 1) / .22f) * sat(tg.lie + tg.low * .5f) * powf(.5f + .5f * sinf(lg_time * 2.1f), 3) * .15f * sinf(lg_time * 5.5f);
        float to = tg.ta[k - 1] + lash * sinf(lg_time * 1.5f - t * 4.6f) + .012f * sinf(t * 5) + tip + .10f * tg.lie * step3(.2f, .9f, t);
        tg.ta[k] += tiger_arc(to - tg.ta[k]) * (1 - expf(-dt * mixf(16, 9, t)));
    }
    for (int s = 0; s < 2; s++) {
        float tw = powf(.5f + .5f * sinf(lg_time * (.9f + .23f * s) + s * 2), 24) * sinf(lg_time * 30) * .25f, to = -.25f * tg.nk * (s ? 1 : -1) + tw + (tg.act >= 0 ? -.7f : 0);
        tg.ear[s] += (to - tg.ear[s]) * (1 - expf(-dt * 14));
    }
}

// ---- skin
static float tiger_trunk_puff(float u, float p) {
    float x = u * .86f, ap = p > 3.14159f ? tau - p : p, d = .0050f * tiger_bell(ap / .13f) * step3(.80f, .6f, x);
    int s = p < 3.14159f;
    float f = .5f * tg.shove[s], hip = tg.f[s * 2].up ? 0 : 1;
    if (x > .44f)
        d += .016f * tiger_bell((x - .625f - f * .5f) / .062f) * tiger_bell((ap - 1.10f) / .50f) + (.002f + .026f * tg.blade[s] + .010f * tg.low) * tiger_bell((x - .590f + f * .5f) / .046f) * tiger_bell((ap - .50f) / .28f);
    if (x < .46f)
        d += .012f * tiger_bell((x - .115f) / .06f) * tiger_bell((ap - 1.2f) / .55f) + (.004f + .008f * hip) * tiger_bell((x - .145f) / .035f) * tiger_bell((ap - .55f) / .22f) - .009f * tiger_bell((x - .27f) / .07f) * tiger_bell((ap - 1.35f) / .5f);
    return d * tg_L;
}
static float tiger_head_puff(float f, float p) {
    float ap = p > 3.14159f ? tau - p : p, ruff = tiger_bell((f - .24f) / .15f) * tiger_bell((ap - 1.85f) / .50f);
    return tg_L * (.024f * ruff + .005f * tiger_bell((f - .53f) / .06f) * tiger_bell((ap - .75f) / .25f) - .006f * tiger_bell((f - .63f) / .05f) * tiger_bell((ap - 1.02f) / .22f) + .007f * tiger_bell((f - .84f) / .08f) * tiger_bell((ap - 1.25f) / .35f));
}
static float tiger_paw_puff(float f, float p) { return tg_L * .0045f * step3(.5f, .8f, f) * cosf(sinf(p) * 13.6f) * (cosf(p) > -.2f); }
static void tiger_tube(const TigerRing *r, int n, int m, int tex, int id, float k, float comb, float (*puff)(float, float)) {
    int at = tg_vn, st = m + 1;
    if (at + n * st > TIGER_VM || tg_pn >= 24)
        return;
    TigerVert *v = tg_v + at;
    for (int i = 0; i < n; i++)
        for (int j = 0; j <= m; j++) {
            float p = j * tau / m, c = cosf(p), s = sinf(p), f = i / (n - 1.f), d = puff ? puff(f, p) * sinf(fminf(1, 8 * fminf(f, 1 - f) + .02f) * 1.57f) : 0;
            TigerVert *q = v + i * st + j;
            q->p = add3(add3(r[i].c, r[i].a, c * ((c > 0 ? r[i].up : r[i].dn) + d)), r[i].b, s * (r[i].side + d));
            q->u = f, q->v = j / (float)m;
        }
    for (int i = 0; i < n; i++)
        for (int j = 0; j <= m; j++) {
            TigerVert *q = v + i * st + j;
            int j0 = j ? j - 1 : m - 1, j1 = j < m ? j + 1 : 1;
            V3 du = add3(v[MIN(n - 1, i + 1) * st + j].p, v[MAX(0, i - 1) * st + j].p, -1), dv = add3(v[i * st + j1].p, v[i * st + j0].p, -1);
            V3 nn = tiger_unit(tiger_cross(du, dv)), h = tiger_unit(du);
            if (tiger_dot(nn, add3(q->p, r[i].c, -1)) < 0)
                nn = add3(tiger_v(0, 0, 0), nn, -1);
            q->n = nn;
            h = tiger_v(h.x * comb, h.y * comb, h.z * comb - .85f * (1 - fabsf(nn.z))); // hair lies along the part and hangs a little
            q->hx = h.x, q->hy = h.y * TIGER_SE - h.z * TIGER_CE;
            q->s = tiger_v(q->p.x * TIGER_SX / CW, (q->p.y * TIGER_SE - q->p.z * TIGER_CE) * TIGER_SY / CH, q->p.y * TIGER_CE + q->p.z * TIGER_SE);
        }
    tg_part[tg_pn].at = at, tg_part[tg_pn].n = n, tg_part[tg_pn].m = m, tg_part[tg_pn].tex = tex, tg_part[tg_pn].id = id, tg_part[tg_pn++].k = k * tg_L;
    tg_vn += n * st;
}
static V3 tiger_joint(V3 a, V3 b, float l1, float l2, V3 bend) { // elbow or knee between a and b
    V3 d = add3(b, a, -1);
    float len = sqrtf(tiger_dot(d, d)) + 1e-3f, c = fminf(len, (l1 + l2) * .995f);
    d = tiger_unit(d);
    float q = (l1 * l1 - l2 * l2 + c * c) / (2 * c), h = sqrtf(fmaxf(0, l1 * l1 - q * q));
    return add3(add3(a, d, q * len / c), tiger_unit(add3(bend, d, -tiger_dot(bend, d))), h);
}
static void tiger_leg(int n) {
    bool fore = n & 1;
    int side = n < 2 ? -1 : 1, sn = n > 1;
    float L = tg_L, th, fz = tg.f[n].z, lie = tg.lie, u = tg.f[n].up ? tg.f[n].u : 0;
    Point c = tiger_spine(fore ? .615f + .28f * tg.shove[sn] : .115f, &th);
    V3 F = {cosf(th), sinf(th), 0}, O = {-sinf(th) * side, cosf(th) * side, 0}, Z = {0, 0, 1}, base = {c.x, c.y, (fore ? tg.zf : tg.zh) * L};
    float yaw = tg.f[n].yaw, hang = tg.f[n].up ? sinf(3.14159f * u) * (fore ? 1.0f : .8f) : 0;
    V3 G = {cosf(yaw), sinf(yaw), 0}, paw = {tg.f[n].p.x, tg.f[n].p.y, fz + .024f * L}, J[5];
    float rel = ((paw.x - c.x) * F.x + (paw.y - c.y) * F.y) / L, heel = sat(-rel * 3.2f) * (1 - lie);
    // half sizes at blade, shoulder, elbow, wrist, ball (fore) and hip bone, hip, knee, hock, ball (hind): along and across
    static const float ra[2][5] = {{.066f, .092f, .062f, .034f, .033f}, {.048f, .070f, .053f, .038f, .036f}}, rb[2][5] = {{.026f, .056f, .049f, .030f, .034f}, {.022f, .050f, .045f, .035f, .037f}};
    if (fore) {
        J[0] = add3(add3(add3(base, Z, .44f * L), O, .048f * L), F, -.02f * L);
        J[1] = add3(add3(add3(base, Z, .335f * L), O, .066f * L), F, .035f * L);
        J[3] = add3(add3(paw, Z, mixf(.066f, .016f, lie) * L), G, (-.012f - .035f * heel - .045f * hang - .07f * lie) * L);
        J[2] = tiger_joint(J[1], J[3], .160f * L, .185f * L, add3(add3(tiger_v(0, 0, 0), F, -1), O, .15f + .15f * lie));
        J[2].z = fmaxf(J[2].z, .034f * L);
    } else {
        J[0] = add3(add3(add3(base, Z, .435f * L), O, .040f * L), F, .015f * L);
        J[1] = add3(add3(add3(base, Z, .355f * L), O, .056f * L), F, .012f * L);
        J[3] = add3(add3(paw, Z, (mixf(.100f, .022f, lie) + .02f * heel) * L), G, (-.052f + .012f * heel - .030f * hang - .06f * lie) * L);
        J[2] = tiger_joint(J[1], J[3], .165f * L, .190f * L, add3(add3(tiger_v(0, 0, 0), F, 1), O, .22f + .10f * lie));
    }
    J[4] = add3(paw, Z, .004f * L);
    tg_dim[4 + n] = tg_dim[8 + n] = 1 - .34f * step3(.15f, -.7f, O.y);
    float jx[5], jy[5], jz[5];
    for (int j = 0; j < 5; j++)
        jx[j] = J[j].x, jy[j] = J[j].y, jz[j] = J[j].z;
    TigerRing r[25];
    for (int i = 0; i < 25; i++)
        r[i].c = tiger_v(tiger_tab(jx, 5, i / 24.f), tiger_tab(jy, 5, i / 24.f), tiger_tab(jz, 5, i / 24.f));
    for (int i = 0; i < 25; i++) {
        V3 T = tiger_unit(add3(r[MIN(24, i + 1)].c, r[MAX(0, i - 1)].c, -1)), A = tiger_unit(add3(O, T, -tiger_dot(O, T))), B = tiger_cross(T, A);
        if (tiger_dot(B, F) < 0)
            B = add3(tiger_v(0, 0, 0), B, -1);
        r[i].a = A, r[i].b = B, r[i].up = r[i].dn = tiger_tab(rb[fore], 5, i / 24.f) * L, r[i].side = tiger_tab(ra[fore], 5, i / 24.f) * L;
    }
    tiger_tube(r, 25, 16, fore ? TIGER_FORE : TIGER_HIND, 4 + n, .030f, 1, NULL);
    static const float hi[] = {.004f, .023f, .029f, .029f, .024f, .017f, .003f}, wd[] = {.005f, .027f, .034f, .039f, .041f, .036f, .008f};
    V3 D = tiger_unit(add3(G, Z, -.9f * hang - .5f * heel * (fz > 0))), S0 = {-G.y, G.x, 0}, U = tiger_cross(D, S0);
    if (U.z < 0)
        U = add3(tiger_v(0, 0, 0), U, -1);
    for (int i = 0; i < 11; i++) {
        float t = i / 10.f, big = fore ? 1.24f : 1.12f;
        r[i].c = add3(paw, D, (-.036f + .095f * t) * L * big), r[i].a = U, r[i].b = S0;
        r[i].up = tiger_tab(hi, 7, t) * L * big, r[i].dn = fminf(r[i].up, .020f * L), r[i].side = tiger_tab(wd, 7, t) * L * big;
    }
    tiger_tube(r, 11, 20, TIGER_PAW, 8 + n, .012f, -1, tiger_paw_puff);
}
static V3 tg_H, tg_HF, tg_HS, tg_HU; // head: origin at the back of the skull, forward, right, up
// half width, height above and below the axis, from the back of the skull to the nose
static const float tg_hw[] = {.050f, .096f, .120f, .125f, .117f, .101f, .084f, .073f, .068f, .065f, .055f, .008f};
static const float tg_ht[] = {.046f, .078f, .090f, .092f, .087f, .077f, .062f, .049f, .042f, .038f, .029f, .004f};
static const float tg_hb[] = {.040f, .076f, .094f, .098f, .094f, .086f, .080f, .076f, .072f, .064f, .048f, .005f};
static V3 tiger_face(float f, float p, float lift) { // a point on the head
    float c = cosf(p), L = tg_L;
    return add3(add3(add3(tg_H, tg_HF, .240f * L * f), tg_HU, c * (tiger_tab(c > 0 ? tg_ht : tg_hb, 12, f) + lift) * L), tg_HS, sinf(p) * (tiger_tab(tg_hw, 12, f) + lift) * L);
}
static void tiger_skin(void) {
    // top line, belly line and half width at 14 places from the tail root to the skull (x = 0 to .86)
    static const float top[] = {.415f, .452f, .468f, .470f, .464f, .457f, .454f, .458f, .468f, .478f, .480f, .480f, .480f, .474f};
    static const float bot[] = {.345f, .285f, .262f, .262f, .264f, .254f, .236f, .218f, .208f, .208f, .222f, .252f, .278f, .296f};
    static const float wide[] = {.020f, .066f, .090f, .088f, .076f, .072f, .078f, .087f, .096f, .101f, .100f, .097f, .097f, .090f};
    float L = tg_L, breath = .5f + .5f * sinf(lg_time * 2.2f);
    TigerRing r[54];
    tg_vn = tg_pn = 0, tg_dim[0] = tg_dim[1] = tg_dim[2] = tg_dim[3] = tg_dim[12] = 1;
    for (int i = 0; i < 54; i++) {
        float u = i / 53.f, x = u * .86f, th, t = tiger_tab(top, 14, u), b = tiger_tab(bot, 14, u), w = tiger_tab(wide, 14, u), mid = t - (t - b) * .46f;
        Point p = tiger_spine(x, &th);
        float z = mid + mixf(tg.zh, tg.zf, step3(.08f, .60f, x)), nk = step3(.62f, .84f, x);
        z = mixf(z, tg.hz - .006f, nk) - .010f * sinf(nk * 3.14159f);
        w *= 1 + .030f * breath * tiger_bell((x - .42f) / .13f) + .10f * tg.lie * step3(.70f, .4f, x);
        r[i].c = tiger_v(p.x, p.y, z * L), r[i].a = tiger_v(0, 0, 1), r[i].b = tiger_v(-sinf(th), cosf(th), 0);
        r[i].up = (t - mid) * L, r[i].dn = (mid - b) * L * (1 - .16f * tg.lie * (1 - nk)), r[i].side = w * L;
    }
    r[0].up = r[0].dn = r[0].side = .002f * L;
    tiger_tube(r, 54, 36, TIGER_TRUNK, 0, .03f, -1, tiger_trunk_puff);
    for (int n = 0; n < 4; n++)
        tiger_leg(n);
    // tail: hangs from the rump, sweeps low and lifts its tip
    static const float tz[] = {.425f, .370f, .290f, .215f, .165f, .140f, .140f, .165f, .205f};
    Point p = tiger_spine(.02f, NULL);
    float len = .60f * L / TIGER_TN, lie = tg.lie;
    for (int k = 0; k < TIGER_TN; k++) {
        float t = k / (TIGER_TN - 1.f), z = mixf(tiger_tab(tz, 9, t) + tg.zh * .8f * (1 - t), .022f + .20f * tiger_bell(t / .22f) + .03f * tiger_bell((t - 1) / .12f) * (1 + sinf(lg_time * 3)), sat(lie * 1.1f));
        r[k].c = tiger_v(p.x, p.y, fmaxf(.024f, z) * L);
        r[k].up = r[k].dn = r[k].side = (t > .97f ? .008f : mixf(.0235f, .0165f, t)) * L;
        float drop = (tiger_tab(tz, 9, t + 1.f / TIGER_TN) - tiger_tab(tz, 9, t)) * L * (1 - lie), go = sqrtf(fmaxf(len * len * .2f, len * len - drop * drop));
        p.x += cosf(tg.ta[k]) * go, p.y += sinf(tg.ta[k]) * go;
    }
    for (int k = 0; k < TIGER_TN; k++) {
        V3 T = tiger_unit(add3(r[MIN(TIGER_TN - 1, k + 1)].c, r[MAX(0, k - 1)].c, -1));
        r[k].b = tiger_unit(tiger_v(-T.y, T.x, 0)), r[k].a = tiger_cross(T, r[k].b);
        if (r[k].a.z < 0)
            r[k].a = add3(tiger_v(0, 0, 0), r[k].a, -1);
    }
    tiger_tube(r, TIGER_TN, 12, TIGER_TAIL, 12, .022f, 1, NULL);
    // head
    float th = tg.a + tg.nk, cp = cosf(tg.np), sp = sinf(tg.np);
    p = tiger_spine(.80f, NULL);
    tg_HF = tiger_v(cosf(th) * cp, sinf(th) * cp, sp), tg_HS = tiger_v(-sinf(th), cosf(th), 0), tg_HU = tiger_v(-cosf(th) * sp, -sinf(th) * sp, cp);
    tg_H = tiger_v(p.x, p.y, (tg.hz + .010f) * L);
    for (int i = 0; i < 36; i++) {
        float f = i / 35.f;
        r[i].c = add3(tg_H, tg_HF, .240f * L * f), r[i].a = tg_HU, r[i].b = tg_HS;
        r[i].up = tiger_tab(tg_ht, 12, f) * L, r[i].dn = tiger_tab(tg_hb, 12, f) * L, r[i].side = tiger_tab(tg_hw, 12, f) * L;
    }
    tiger_tube(r, 36, 32, TIGER_HEAD, 1, .022f, -1, tiger_head_puff);
    for (int s = 0; s < 2; s++) {
        float q = s ? 1 : -1, turn = tg.ear[s];
        V3 O = tiger_face(.23f, .86f * q, -.016f), up = tiger_unit(add3(add3(tg_HU, tg_HS, .78f * q), tg_HF, -.30f + .4f * fminf(0, turn)));
        V3 back = add3(add3(tiger_v(0, 0, 0), tg_HF, -1), tg_HS, q * (-1.25f + turn));
        back = tiger_unit(add3(back, up, -tiger_dot(back, up)));
        V3 across = tiger_cross(up, back);
        for (int i = 0; i < 10; i++) {
            float t = i / 9.f, w = .046f * sqrtf(1 - powf(t, 2.6f)) * (.86f + .3f * sinf(t * 2.6f));
            r[i].c = add3(add3(O, up, .056f * L * t), back, -.010f * L * t * t), r[i].a = back, r[i].b = across;
            r[i].up = (.036f * sqrtf(1 - powf(t, 3.2f)) + .001f) * L, r[i].dn = .009f * L, r[i].side = (w + .001f) * L;
        }
        tiger_tube(r, 10, 14, TIGER_EAR, 2 + s, .004f, 1, NULL);
    }
}

// ---- drawing
static V3 tg_l1, tg_l2;
static void tiger_moon_at(V3 p, float *x, float *y, float *z) {
    float k = TIGER_SM / (2.7f * tg_L);
    p.x -= tg.w.x - cosf(tg.a) * .35f * tg_L, p.y -= tg.w.y - sinf(tg.a) * .35f * tg_L;
    *x = tiger_dot(p, tg_l1) * k + TIGER_SM * .5f, *y = tiger_dot(p, tg_l2) * k + TIGER_SM * .5f, *z = tiger_dot(p, tg_moon);
}
static float tiger_shade(V3 p, float bias, int wide) { // 0 in the shadow, 1 in the light
    float x, y, z, l = 0;
    tiger_moon_at(p, &x, &y, &z);
    z += bias * tg_L;
    for (int k = 0; k < 5; k++) {
        int i = (int)(x + "\1\2\0\1\1"[k] * wide - wide), j = (int)(y + "\1\1\1\2\0"[k] * wide - wide);
        l += (unsigned)i >= TIGER_SM || (unsigned)j >= TIGER_SM || tg_sm[j][i] < z;
    }
    return l / 5;
}
static void tiger_tri(V3 a, V3 b, V3 c, const TigerVert *A, const TigerVert *B, const TigerVert *C, int part) { // no A: into the shadow map
    int w = A ? tg_w : TIGER_SM, h = A ? tg_h : TIGER_SM;
    float area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if (fabsf(area) < 1e-5f)
        return;
    int x0 = (int)fmaxf(0, ceilf(fminf(a.x, fminf(b.x, c.x)) - .5f)), x1 = (int)fminf(w - 1, floorf(fmaxf(a.x, fmaxf(b.x, c.x)) - .5f));
    int y0 = (int)fmaxf(0, ceilf(fminf(a.y, fminf(b.y, c.y)) - .5f)), y1 = (int)fminf(h - 1, floorf(fmaxf(a.y, fmaxf(b.y, c.y)) - .5f));
    float inv = 1 / area, d1 = (c.y - a.y) * inv, d2 = -(b.y - a.y) * inv;
    for (int y = y0; y <= y1; y++) {
        float px = x0 + .5f - a.x, py = y + .5f - a.y, w1 = (px * (c.y - a.y) - py * (c.x - a.x)) * inv, w2 = ((b.x - a.x) * py - (b.y - a.y) * px) * inv;
        bool in = false;
        for (int x = x0; x <= x1; x++, w1 += d1, w2 += d2) {
            float w0 = 1 - w1 - w2;
            if (w0 < -1e-4f || w1 < -1e-4f || w2 < -1e-4f) {
                if (in)
                    break;
                continue;
            }
            in = true;
            float z = w0 * a.z + w1 * b.z + w2 * c.z;
            if (!A) {
                if (z > tg_sm[y][x])
                    tg_sm[y][x] = z;
                continue;
            }
            int k = y * w + x, tex = tg_part[part].tex, id = tg_part[part].id;
            float old = tg_z[k], soft = tg_part[part].k, m = 1;
            TigerPix *o = tg_px + k;
            if (old > -1e8f && o->id != id) { // different parts melt into each other
                float d = (z - old) / soft;
                if (d <= -1)
                    continue;
                if (d < 1)
                    m = .5f + .5f * d, m = m * m * (3 - 2 * m), z = fmaxf(z, old) + soft * .22f * sq(1 - fabsf(d));
            } else if (z <= old)
                continue;
            float u = w0 * A->u + w1 * B->u + w2 * C->u, v = w0 * A->v + w1 * B->v + w2 * C->v;
            int tw = tg_tw[tex], th = tg_th[tex], ti = MAX(0, MIN(tw - 1, (int)(u * tw))), tj = MAX(0, MIN(th - 1, (int)(v * th)));
            const unsigned char *t = tg_tex[tex] + 4 * (tj * tw + ti);
            TigerPix n = {{t[0] / 255.f, t[1] / 255.f, t[2] / 255.f}, t[3] / 255.f, {w0 * A->n.x + w1 * B->n.x + w2 * C->n.x, w0 * A->n.y + w1 * B->n.y + w2 * C->n.y, w0 * A->n.z + w1 * B->n.z + w2 * C->n.z}, w0 * A->hx + w1 * B->hx + w2 * C->hx, w0 * A->hy + w1 * B->hy + w2 * C->hy, id};
            if (m < 1) {
                for (int q = 0; q < 3; q++)
                    n.c[q] = mixf(o->c[q], n.c[q], m), n.n[q] = mixf(o->n[q], n.n[q], m);
                n.hx = mixf(o->hx, n.hx, m), n.hy = mixf(o->hy, n.hy, m), n.glow = mixf(o->glow, n.glow, m);
                if (m < .5f)
                    n.id = o->id;
            }
            tg_z[k] = z, *o = n;
        }
    }
}
static void tiger_draw(void) {
    static V3 lit[TIGER_VM];
    for (int k = 0; k < tg_w * tg_h; k++)
        tg_z[k] = -1e9f;
    for (int j = 0; j < TIGER_SM; j++)
        for (int i = 0; i < TIGER_SM; i++)
            tg_sm[j][i] = -1e9f;
    for (int k = 0; k < tg_vn; k++)
        tiger_moon_at(tg_v[k].p, &lit[k].x, &lit[k].y, &lit[k].z);
    for (int q = 0; q < tg_pn; q++) {
        int st = tg_part[q].m + 1;
        for (int i = 0; i < tg_part[q].n - 1; i++)
            for (int j = 0; j < tg_part[q].m; j++) {
                int a = tg_part[q].at + i * st + j, b = a + 1, c = a + st, d = c + 1;
                const TigerVert *A = tg_v + a, *B = tg_v + b, *C = tg_v + c, *D = tg_v + d;
                if (tiger_dot(A->n, tg_moon) > 0 || tiger_dot(D->n, tg_moon) > 0)
                    tiger_tri(lit[a], lit[b], lit[c], NULL, NULL, NULL, q), tiger_tri(lit[b], lit[d], lit[c], NULL, NULL, NULL, q);
                if (fmaxf(fmaxf(A->n.y, B->n.y), fmaxf(C->n.y, D->n.y)) * TIGER_CE + fmaxf(fmaxf(A->n.z, B->n.z), fmaxf(C->n.z, D->n.z)) * TIGER_SE < 0)
                    continue;
                tiger_tri(A->s, B->s, C->s, A, B, C, q), tiger_tri(B->s, D->s, C->s, B, D, C, q);
            }
    }
}
static float tiger_ink(char ch) { // how bright a cell gets with this glyph
    static float ink[NG];
    if (ink[ch - 32] == 0) {
        float s = 0;
        for (int y = 0; y < CH; y++)
            for (int x = 0; x < CW; x++)
                s += font[ch - 32][y][x];
        ink[ch - 32] = .172f + .824f * s / (255.f * CW * CH);
    }
    return ink[ch - 32];
}
static void tiger(bool first) {
    float dt = lg_clock(first), L = tg_L = fminf(PW * .42f, PH * .80f);
    Point seen = P(mx, (my + TIGER_EYE * L * TIGER_CE) / TIGER_SE); // the light floats at nose height
    if (first) {
        if (!tg_tex[0])
            tiger_bake();
        tg_w = GW * TIGER_SX, tg_h = GH * TIGER_SY;
        free(tg_z), free(tg_px);
        tg_z = malloc(sizeof *tg_z * tg_w * tg_h), tg_px = malloc(sizeof *tg_px * tg_w * tg_h);
        if (!tg_z || !tg_px)
            exit(1);
        memset(&tg, 0, sizeof tg);
        tg_l1 = tiger_unit(tiger_v(-tg_moon.y, tg_moon.x, 0)), tg_l2 = tiger_cross(tg_moon, tg_l1);
        tg.act = -1, tg.hz = .4f, tg.seen = seen, tg.a = tg.pb = mx > PW * .5f ? .12f : 3.02f;
        tg.w = P(seen.x - cosf(tg.a) * L, seen.y - sinf(tg.a) * L);
        tiger_step(0);
        tg.a = tg.h = tg.pb;
        float c = cosf(tg.a), d = sinf(tg.a);
        Point to = P(seen.x - cosf(tg.pb + tg.ps) * .66f * L - c * .04f * L, seen.y - sinf(tg.pb + tg.ps) * .66f * L - d * .04f * L);
        tg.w = P(to.x - c * 1.4f * L, to.y - d * 1.4f * L);
        for (int k = 0; k < TIGER_TN; k++)
            tg.ta[k] = tg.a + 3.14159f;
        for (int n = 0; n < 4; n++)
            tg.f[n].p = tiger_home(n, &tg.f[n].yaw), tg.print[n > 1] = tg.f[n].p;
        for (int k = 0; k < 52; k++) // the first picture already shows it in its stride
            tiger_step(.016f);
        to = P(to.x - tg.w.x, to.y - tg.w.y), tg.w = shift2(tg.w, to.x, to.y), tg.v = .3f * L;
        for (int n = 0; n < 4; n++)
            tg.f[n].p = shift2(tg.f[n].p, to.x, to.y), tg.f[n].from = shift2(tg.f[n].from, to.x, to.y), tg.f[n].to = shift2(tg.f[n].to, to.x, to.y), tg.print[n > 1] = tg.f[n].p;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float x = i * CW, y = j * CH;
                field[5][k] = fbm(x / 230 + 4, y / 150 + 8), field[6][k] = .6f * noise(x / 12, y / 40) + .4f * noise(x / 31 + 40, y / 26), field[7][k] = 0;
                float edge = 1 - .62f * sat(sq((x / PW - .5f) * 1.75f) + sq((y / PH - .5f) * 1.7f)), pool = expf(-sq((x / PW - .42f) * 1.7f) - sq((y / PH - .46f) * 1.9f));
                field[0][k] = edge * (.092f + .20f * pool * (.35f + field[5][k]) + .13f * step3(.45f, .8f, field[5][k])) * (.35f + 1.3f * field[6][k]), field[1][k] = step3(.42f, .75f, field[5][k]);
            }
    }
    tg.seen = seen;
    if (tg.act < 0 && lg_flick(40, 1.2f))
        tg.act = 0;
    int sub = MAX(1, (int)ceilf(dt / .02f));
    for (int k = 0; k < sub && dt > 0; k++)
        tiger_step(dt / sub);
    tiger_skin();
    tiger_draw();

    Point sp[7];
    for (int k = 0; k < 7; k++)
        sp[k] = tiger_spine(.05f + k * .13f, NULL);
    float blink = sat(sinf(lg_time * 1.37f) * 30 - 29), low = sat(-tg.zf * 4), fade = expf(-dt * .22f), wind = lg_time * .35f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], patch = field[5][k], tuft = field[6][k];
            float r2 = (sq(x - mx) + sq(y - my)) / sq(PH), orb = r2 < .2f ? expf(-r2 * 30) : 0, core = r2 < .002f ? expf(-r2 * 4200) : 0;
            // ground: dry grass under the moon, brighter in an open pool, dark at the borders
            V3 q = {x, y / TIGER_SE, 0};
            float near = 1e9f, sh = 1, *press = &field[7][k];
            for (int n = 0; n < 7; n++)
                near = fminf(near, sq(q.x - sp[n].x) + sq(q.y - sp[n].y));
            near = sqrtf(near) / L;
            if (near < .62f)
                sh = tiger_shade(q, .004f, 4) * (near < .4f ? 1 - (.62f + .3f * low) * expf(-sq(near / .13f)) : 1);
            *press *= fade;
            if (near < .06f)
                *press = fmaxf(*press, .9f * low);
            for (int n = 0; n < 4 && near < .5f; n++) {
                float d = (sq(q.x - tg.f[n].p.x) + sq(q.y - tg.f[n].p.y)) / (L * L);
                if (d < .0056f && tg.f[n].z <= 0)
                    *press = 1, sh *= .45f + .55f * step3(.030f, .070f, sqrtf(d));
            }
            float l = field[0][k] * (.20f + .80f * sh), dry = field[1][k], R = l * mixf(.62f, 1.05f, dry), G = l * mixf(.86f, .98f, dry), B = l * mixf(.92f, .66f, dry);
            float warm = orb * (.10f + .55f * tuft) * (.5f + .5f * sh);
            R += warm * .50f, G += warm * .33f, B += warm * .09f;
            bool tall = tuft + g * .5f > .72f;
            float lean = tall ? (patch - .5f) * 3 + .5f * sinf(wind * 3 + x / PH * 5 + patch * 9) + (g - .5f) * 1.2f : 0;
            char ch = tall ? *press > .35f ? "_-~="[(int)(g * 3.99f)] : lean < -.35f ? '\\' : lean > .45f ? '/' : '|' : tuft + g * .4f > .52f ? "',.`"[(int)(g * 3.99f)] : g > .5f ? '.' : ' ';
            float gain = ch == ' ' ? 1.5f : fminf(3.2f, .40f / tiger_ink(ch)) * 1.25f;
            R *= gain, G *= gain, B *= gain;
            // tiger
            int hits = 0, top = -1;
            float C[3] = {0}, zb = -1e9f, glow = 0;
            for (int b = 0; b < TIGER_SY; b++)
                for (int a = 0; a < TIGER_SX; a++) {
                    int s = (j * TIGER_SY + b) * tg_w + i * TIGER_SX + a;
                    float z = tg_z[s];
                    if (z < -1e8f)
                        continue;
                    const TigerPix *o = tg_px + s;
                    V3 n = tiger_unit(tiger_v(o->n[0], o->n[1], o->n[2]));
                    float sx = (i * TIGER_SX + a + .5f) * CW / TIGER_SX, sy = (j * TIGER_SY + b + .5f) * CH / TIGER_SY;
                    V3 p = {sx, sy * TIGER_SE + z * TIGER_CE, z * TIGER_SE - sy * TIGER_CE};
                    float key = sat((tiger_dot(n, tg_moon) + .10f) / 1.10f);
                    key *= .45f + .55f * key;
                    if (key > 0)
                        key *= tiger_shade(add3(p, n, .012f * L), .006f, 1);
                    float rim = sat(1 - n.y * TIGER_CE - n.z * TIGER_SE), sky = .5f + .5f * n.z;
                    rim *= rim * rim * 1.5f;
                    key *= tg_dim[o->id];
                    V3 t = {tg.seen.x - p.x, tg.seen.y - p.y, TIGER_EYE * L - p.z};
                    float dl = sqrtf(tiger_dot(t, t)) + 1, warm0 = dl < 1.1f * L ? sat(tiger_dot(n, t) / dl * .8f + .3f) * expf(-sq(dl / (.55f * L))) * .55f : 0;
                    float far = tg_dim[o->id], amb = far * (o->id == 1 ? 1.45f : 1) * (.12f + .22f * sky * sky * (.4f + .6f * sat(p.z / (.3f * L)))), e = o->glow > .5f && blink < .5f;
                    C[0] += o->c[0] * (amb * 1.0f + key * 1.10f + warm0 * 1.1f) + rim * .10f + e * .35f;
                    C[1] += o->c[1] * (amb * 1.0f + key * 1.06f + warm0 * .75f) + rim * .115f + e * .22f;
                    C[2] += o->c[2] * (amb * 1.15f + key * 1.06f + warm0 * .4f) + rim * .14f;
                    hits++, glow += e;
                    if (z > zb)
                        zb = z, top = s;
                }
            if (hits) {
                const TigerPix *o = tg_px + top;
                float cover = hits / (float)(TIGER_SX * TIGER_SY), zw = (zb * TIGER_SE - y * TIGER_CE) / L;
                bool blade = zw < .020f && o->id >= 8 && o->id < 12 && lattice(i, j + 700) > .82f; // grass in front of the paws
                if (!blade && cover > .15f) {
                    for (int n = 0; n < 3; n++)
                        C[n] = C[n] / hits * .94f * (.55f + .45f * cover);
                    float need = fmaxf(C[0], fmaxf(C[1], C[2])), deep = (.50f + .55f * step3(.04f, .30f, need)) / (1 + .85f * need * need); // stripes stay black, lights keep their form
                    for (int n = 0; n < 3; n++)
                        C[n] *= deep;
                    need *= deep * 1.15f;
                    // hair: a stroke along the coat, denser where it is brighter
                    static const char *stroke[4] = {"-~=#8", "\\\\x%&", "|!t$8", "//7%&"};
                    int d = (int)floorf(atan2f(o->hy, o->hx) / .785398f + .5f + (g - .5f) * .7f) & 3, m = 0;
                    while (m < (cover < .34f ? 0 : g > .70f && o->id != 1 ? 2 : 4) && tiger_ink(stroke[d][m]) < need) // some lie on top as single hairs
                        m++;
                    ch = glow > 1 ? '@' : m == 4 ? "8&#@"[(int)(lattice(i, j) * 3.99f)] : stroke[d][m];
                    float in = 1 / tiger_ink(ch);
                    R = C[0] * in, G = C[1] * in, B = C[2] * in;
                    float over = fmaxf(1, fmaxf(R, fmaxf(G, B))), gold = sat(over - 1) * .45f; // highlights turn to gold, not to white
                    R /= over, G = mixf(G / over, fmaxf(G / over, .74f), gold), B = mixf(B / over, fmaxf(B / over, .42f), gold);
                }
            }
            if (core > .25f)
                ch = core > .7f ? '@' : '*', R += core * 1.1f, G += core * .85f, B += core * .45f;
            cell(i, j, ch, R, G, B);
        }
    for (int s = -1; s <= 1; s += 2) // whiskers
        for (int n = 0; n < 3; n++) {
            V3 a = tiger_face(.84f - .02f * n, s * (1.05f + .17f * n), .006f), b = add3(add3(add3(a, tg_HS, s * .036f * L), tg_HF, (.004f - .014f * n) * L), tg_HU, (.012f - .012f * n) * L);
            V3 pt[3] = {a, b, add3(add3(add3(b, tg_HS, s * .026f * L), tg_HF, -.024f * L), tg_HU, -.016f * L)};
            for (int m = 0; m < 2; m++) {
                Point u = P(pt[m].x, pt[m].y * TIGER_SE - pt[m].z * TIGER_CE), v = P(pt[m + 1].x, pt[m + 1].y * TIGER_SE - pt[m + 1].z * TIGER_CE);
                int si = (int)floorf(v.x * TIGER_SX / CW), sj = (int)floorf(v.y * TIGER_SY / CH);
                if ((unsigned)si < (unsigned)tg_w && (unsigned)sj < (unsigned)tg_h && tg_z[sj * tg_w + si] < pt[m + 1].y * TIGER_CE + pt[m + 1].z * TIGER_SE)
                    thread(u, v, .24f, .24f, .23f, .6f);
            }
        }
}
#undef TIGER_SX
#undef TIGER_SY
#undef TIGER_SM
#undef TIGER_VM
#undef TIGER_TN
#undef TIGER_SE
#undef TIGER_CE
#undef TIGER_EYE
