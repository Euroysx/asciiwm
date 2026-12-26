// ---- crocodile: seen straight from above in black swamp water, stalking the light on your pointer.
// The body is a height map around a bending spine, sampled 2 x 3 per cell in screen space. The water
// is a damped wave equation that nose, trunk, tail and pointer push around. Lengths are in body lengths.
#define CROCODILE_N 81      // spine points from the neck joint to the tail tip
#define CROCODILE_HL .178f  // snout tip to neck joint: the rigid head
#define CROCODILE_HK .89f   // body lengths to head table units
#define CROCODILE_SX 2      // samples per cell
#define CROCODILE_SY 3
#define CROCODILE_SS 6
#define CROCODILE_WEED 1500
#define CROCODILE_PADS 8
#define CROCODILE_DROPS 110
#define CROCODILE_GLYPHS 29
typedef struct { float z, base, r, g, b; } crocodile_px; // height over the water in px, the same without relief, own colour
static crocodile_px *crocodile_buf;
static float *crocodile_u, *crocodile_v, *crocodile_sky; // water height, its speed; still reflections per cell
static int crocodile_bw, crocodile_bh, crocodile_wx, crocodile_wy, crocodile_box[4];
static float crocodile_h, crocodile_ink[CROCODILE_GLYPHS][CROCODILE_SS + 1]; // water grid step in px; glyph coverage per sample and mean
static const char crocodile_set[CROCODILE_GLYPHS + 1] = " .,:;'`-_=+*/\\|<>^xoezs$#%&8@";
static Point crocodile_p[CROCODILE_N], crocodile_q[CROCODILE_N], crocodile_t[CROCODILE_N], crocodile_old[CROCODILE_N], crocodile_nose;
static float crocodile_a[CROCODILE_N], crocodile_wave[CROCODILE_N];
static int crocodile_plants; // duckweed in use
static int crocodile_side; // which way round a wide turn goes
static float crocodile_len, crocodile_ba, crocodile_ha, crocodile_s, crocodile_w, crocodile_ph, crocodile_calm, crocodile_act, crocodile_gape, crocodile_ring, crocodile_pend, crocodile_swing, crocodile_rest, crocodile_think, crocodile_open[2], crocodile_dir;
static struct { float x, y, hx, hy, u, v, tint; } crocodile_weed[CROCODILE_WEED];
static struct { float x, y, hx, hy, u, v, r, a; } crocodile_pad[CROCODILE_PADS];
static struct { float x, y, z, u, v, w; } crocodile_drop[CROCODILE_DROPS];

// The library versions of these are calls, and a frame needs a million of them.
static inline float crocodile_lo(float a, float b) { return a < b ? a : b; }
static inline float crocodile_hi(float a, float b) { return a > b ? a : b; }
static inline float crocodile_sat(float x) { return x < 0 ? 0 : x > 1 ? 1 : x; }
static inline float crocodile_hyp(float x, float y) { return sqrtf(x * x + y * y); }
static inline float crocodile_step(float a, float b, float x) { return x = crocodile_sat((x - a) / (b - a)), x * x * (3 - 2 * x); }
static float crocodile_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float crocodile_lim(float x, float m) { return crocodile_hi(-m, crocodile_lo(m, x)); }
// Smooth curve through evenly spaced stations.
static float crocodile_tab(const float *t, int n, float x) {
    x = crocodile_lo(crocodile_hi(x, 0), n - 1.001f);
    int i = x;
    float f = x - i, a = t[MAX(i - 1, 0)], b = t[i], c = t[i + 1], d = t[MIN(i + 2, n - 1)];
    return b + .5f * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
}
// Half width of the head every .01 from the snout tip: nostrils, notch, tooth bulge, waist, jaw corner.
static float crocodile_head_w(float s) {
    static const float w[] = {.0150f, .0195f, .0195f, .0158f, .0168f, .0194f, .0204f, .0200f, .0216f, .0254f, .0306f, .0364f, .0406f, .0440f, .0464f, .0472f, .0462f, .0446f};
    return crocodile_tab(w, 18, s * 100) * sqrtf(crocodile_sat(s / .010f));
}
// Half width and height of neck, trunk and tail, every .05 from .15 on.
static float crocodile_body_w(float s) {
    static const float w[] = {.0470f, .0465f, .0550f, .0655f, .0700f, .0670f, .0565f, .0535f, .0410f, .0335f, .0285f, .0240f, .0200f, .0165f, .0130f, .0098f, .0066f, .0028f};
    return crocodile_tab(w, 18, (s - .15f) * 20);
}
static float crocodile_body_h(float s) {
    static const float h[] = {.022f, .024f, .029f, .033f, .035f, .034f, .032f, .029f, .027f, .025f, .023f, .021f, .019f, .017f, .015f, .013f, .010f, .006f};
    return crocodile_tab(h, 18, (s - .15f) * 20);
}
static float crocodile_bump(float x, float r) { return x = sq(x / r), x > 9 ? 0 : expf(-x); }
static float crocodile_saw(float x) { return x - (int)x; } // these three take x, y >= 0 only: no floorf in the inner loops
static float crocodile_tex[64][64];
static float crocodile_noise(float x, float y) {
    int i = x, j = y;
    float u = x - i, v = y - j;
    u = u * u * (3 - 2 * u), v = v * v * (3 - 2 * v);
    const float *a = crocodile_tex[j & 63], *b = crocodile_tex[(j + 1) & 63];
    float p = mixf(a[i & 63], a[(i + 1) & 63], u), q = mixf(b[i & 63], b[(i + 1) & 63], u);
    return p + (q - p) * v;
}
static float crocodile_sin(float turns) { // a cheap wave for the background, period 1
    float x = crocodile_saw(turns) * 2 - 1;
    return 4 * x * (1 - fabsf(x));
}
static void crocodile_put(int i, int j, float z, float base, float r, float g, float b) {
    if ((unsigned)i >= (unsigned)crocodile_bw || (unsigned)j >= (unsigned)crocodile_bh)
        return;
    crocodile_px *p = crocodile_buf + j * crocodile_bw + i;
    if (p->z >= z)
        return;
    *p = (crocodile_px){z, base, r, g, b};
    crocodile_box[0] = MIN(crocodile_box[0], i), crocodile_box[1] = MIN(crocodile_box[1], j);
    crocodile_box[2] = MAX(crocodile_box[2], i), crocodile_box[3] = MAX(crocodile_box[3], j);
}
// Skin of neck, trunk and tail at station s, v to the side. False beside the body.
static bool crocodile_skin(float s, float v, float w, float hh, float lean, float *z, float *base, float *c) {
    float a = fabsf(v), q = a / w, relief = 0, tan0, dark;
    float n = crocodile_noise(s * 90 + 7, v * 90 + 40), big = crocodile_noise(s * 26 + 3, v * 30 + 9);
    *base = hh * sqrtf(crocodile_hi(1 - q * q * sqrtf(q), 0));
    if (q >= 1) {
        if (s < .54f || q > 1.5f)
            return false;
        *base = -.02f;
    }
    tan0 = .12f + .62f * crocodile_step(.68f, 1, q) * (s < .58f) + .30f * (n - .5f); // paler flanks
    // Crossbands are old and washed out: blotches that come up from the flanks and thin out over the spine.
    float band = .5f + .5f * sinf((s - .19f) * tau / (s < .55f ? .088f : .068f) + 5 * (big - .5f) + 1.1f * q);
    dark = crocodile_step(.50f, .95f, band + .45f * (n - .5f)) * (s < .24f ? .2f : s < .55f ? .25f + .55f * crocodile_step(.10f, .75f, q) : .75f);
    float keel = 0, groove = 0;
    if (s < .235f) { // neck shield: two rows of two big plates, one outrigger each side, small ones behind the skull
        static const float plate[][4] = {{.208f, .0092f, .0092f, .0084f}, {.225f, .0088f, .0085f, .0078f}, {.216f, .0265f, .0085f, .0068f}, {.193f, .0070f, .0042f, .0042f}, {.194f, .0190f, .0042f, .0044f}};
        for (int k = 0; k < 5; k++) {
            float x = (s - plate[k][0]) / plate[k][2], y = (a - plate[k][1]) / plate[k][3], r = sq(x * x) + sq(y * y);
            if (r < 2.2f) {
                float in = crocodile_step(1.25f, .55f, r);
                relief = crocodile_hi(relief, in * (.0048f + .0062f * crocodile_bump(y, .30f) * (.5f - .4f * x)));
                keel = crocodile_hi(keel, in * (.35f + crocodile_bump(y, .34f))), groove = crocodile_hi(groove, crocodile_step(2.2f, 1.2f, r) * crocodile_step(.7f, 1.1f, r));
            }
        }
    } else {
        // Eight long rows of keeled plates follow the outline of the trunk; on the tail they run together into two crests.
        float wide = w * mixf(.88f, .80f, crocodile_step(.46f, .54f, s)) * crocodile_step(.215f, .27f, s) + .0001f;
        float rows = s < .52f ? 4 : 2, step = .0225f, b = crocodile_saw((s - .235f) / step), r = a / wide * rows;
        if (r < rows) {
            float f = crocodile_saw(r) - .5f, in = crocodile_step(.0f, .16f, .5f - fabsf(f)), joint = crocodile_step(.12f, .02f, crocodile_lo(b, 1 - b));
            float ridge = crocodile_bump(f, .20f) * (1 - .22f * joint), fade = s < .53f ? 1 : .35f;
            relief = (in * .0014f + ridge * (s < .52f ? .0042f : .0034f + .0016f * b)) * fade, keel = ridge * fade * (.75f + .5f * n), groove = crocodile_hi((1 - in) * .75f, joint * .12f) * (s < .53f ? 1 : .7f);
        } else { // small round scales on the flanks
            float x = crocodile_saw(s / .0093f) - .5f, y = crocodile_saw(a / .0085f + .5f * ((int)(s / .0093f) & 1)) - .5f;
            relief = .0012f * crocodile_step(.30f, .05f, x * x + y * y), groove = crocodile_step(.12f, .30f, x * x + y * y) * .5f;
        }
        if (s > .47f) { // upright serrations: two rows that close into one
            float at = .62f * w * sqrtf(crocodile_sat((.765f - s) / .20f)), t = crocodile_saw((s - .235f) / step), tall = .0135f * crocodile_step(.47f, .60f, s) * (s > .765f ? 1.25f * (1 - .65f * crocodile_step(.80f, 1, s)) : 1);
            float tip = t < .78f ? t / .78f : (1 - t) / .22f, side = v - lean * tip * .9f, e = at > .0012f ? fabsf(fabsf(side) - at) : fabsf(side), k = crocodile_bump(e, .0024f + .0024f * (1 - tip));
            float up = tall * tip * k;
            if (up > relief)
                relief = up;
            keel = crocodile_hi(keel, k * tip * 1.15f), groove = crocodile_hi(groove, .8f * crocodile_bump(e, .0028f) * crocodile_step(.25f, .05f, tip));
        }
    }
    if (q >= 1 && relief < .003f)
        return false;
    *z = crocodile_hi(*base, 0) + relief + .0007f * n;
    float m = (.56f + .42f * n) * (.86f + .28f * big) * (1 - .66f * groove) * (1 + 1.05f * keel) * (1 - .60f * dark);
    c[0] = m * mixf(.245f, .46f, tan0), c[1] = m * mixf(.262f, .445f, tan0), c[2] = m * mixf(.190f, .32f, tan0);
    return true;
}
// Top of the head. lookx, looky: where the pupils go, along and across.
static bool crocodile_face(float s, float v, float gape, float *z, float *base, float *c, float look) {
    float w = crocodile_head_w(s) + .0007f * sinf(s * 560), a = fabsf(v), q = a / crocodile_hi(w, 1e-4f), n = crocodile_noise(s * 170 + 9, v * 170 + 60);
    if (s < -.001f || s > .175f)
        return false;
    if (q >= 1) { // teeth stand out along the wavy jaw line, big ones at the bulge and in the notch
        if (s > .112f || s < .007f || a > w + .0100f)
            return false;
        float t = s / .0112f, f = fabsf(crocodile_saw(t) - .5f) * 2, big = .0052f + .0036f * crocodile_bump(s - .052f, .012f) + .0040f * crocodile_bump(s - .030f, .006f) + .0014f * (((int)t & 1) == 0);
        if ((a - w) > big * (1.25f - 1.5f * f) + gape * .001f)
            return false;
        *z = .0135f, *base = .006f, c[0] = 1.10f, c[1] = 1.02f, c[2] = .76f;
        return true;
    }
    float hh = .0165f + .0135f * crocodile_step(.045f, .115f, s), h0 = .0105f + (hh - .0105f) * powf(1 - powf(q, 2.4f), .6f), up = 0, dark = 0, pale = 0;
    up += .0110f * crocodile_step(1.25f, .55f, (sq((s - .0135f) / .0105f) + sq(v / .0125f)));                                      // nose bump
    up += .0028f * crocodile_bump(a - (.004f + .085f * (s - .03f)), .0028f) * crocodile_step(.030f, .045f, s) * crocodile_step(.105f, .09f, s); // two low ridges
    up += .0062f * crocodile_bump(a - .0118f - .05f * fabsf(s - .104f), .0030f) * crocodile_step(.082f, .094f, s) * crocodile_step(.126f, .115f, s); // brows
    up += .0042f * crocodile_step(.0275f, .0235f, a - .05f * (s - .12f)) * crocodile_step(.114f, .122f, s) * crocodile_step(.158f, .152f, s);         // flat skull table
    up += .0018f * (n - .5f) + .0012f * crocodile_noise(s * 75, v * 75 + 20);
    dark += .65f * crocodile_bump(crocodile_hyp(s - .134f, a - .0098f), .0042f);                    // openings in the skull
    dark += .95f * crocodile_step(1.5f, .7f, sq((s - .0125f) / .0042f) + sq((a - .0048f - .25f * (s - .0125f)) / .0021f)); // nostrils
    dark += .55f * crocodile_step(.90f, .97f, q) * (s < .115f) + .45f * crocodile_bump(a - .0265f, .0015f) * crocodile_step(.116f, .124f, s) * crocodile_step(.156f, .150f, s);
    pale += .55f * crocodile_step(.62f, .90f, q) * crocodile_step(.97f, .92f, q) + .5f * crocodile_step(.105f, .125f, s) * crocodile_step(.70f, .92f, q);
    float spots = crocodile_step(.52f, .70f, crocodile_noise(s * 62 + 11, v * 62 + 30)) * .55f, plates = .22f * crocodile_step(.13f, 0, fabsf(crocodile_saw(s / .0125f + .35f * crocodile_noise(s * 90, v * 60 + 20)) - .5f)) * (s < .1f);
    float m = (.49f + .34f * n) * (1 - crocodile_sat(dark)) * (1 - spots) * (1 - plates) * (1 + .85f * crocodile_sat(up / .008f));
    c[0] = m * mixf(.37f, .70f, pale), c[1] = m * mixf(.375f, .64f, pale), c[2] = m * mixf(.26f, .43f, pale);
    float ex = (s - .1035f) / .0104f, ey = (a - .0205f) / .0084f, e = ex * ex + ey * ey; // eyes on top, pupil across
    up += .0160f * crocodile_step(2.1f, .3f, e);
    if (e < 1) {
        float slit = fabsf(ex + .30f * look) / (.30f * sqrtf(crocodile_hi(1 - sq(ey * .92f), 0)) + .01f), iris = 1.15f - .45f * e;
        bool black = slit < 1 || e > .80f;
        c[0] = black ? .02f : 1.25f * iris, c[1] = black ? .03f : 1.02f * iris, c[2] = black ? .02f : .22f * iris;
    } else if (e < 1.7f)
        c[0] *= .45f, c[1] *= .45f, c[2] *= .45f;
    *base = h0 + up * .6f, *z = h0 + up;
    return true;
}
// Lower jaw from inside: pale rim with teeth, pink and yellow lining.
static bool crocodile_jaw(float s, float v, float *z, float *c) {
    float w = crocodile_head_w(s) * .90f - .0008f, a = fabsf(v), q = a / crocodile_hi(w, 1e-4f), n = crocodile_noise(s * 120, v * 120 + 19);
    if (s < .002f || s > .150f || a > w + .009f)
        return false;
    float t = s / .0125f + .5f, f = fabsf(crocodile_saw(t) - .5f) * 2, rim = crocodile_step(.66f, .76f, q);
    bool tooth = q > .86f && a < w + .0085f * (1 - f) && f < .75f && s < .108f;
    if (q > 1 && !tooth)
        return false;
    float m = (.70f + .4f * n - .30f * crocodile_bump(a, .003f) * (s > .03f)) * (1 - .75f * crocodile_step(.085f, .135f, s));
    *z = .010f + .004f * rim + .006f * tooth;
    c[0] = mixf(.86f * m, .17f, rim), c[1] = mixf(.56f * m, .16f, rim), c[2] = mixf(.38f * m, .10f, rim);
    if (tooth)
        c[0] = 1.15f, c[1] = 1.08f, c[2] = .84f;
    return true;
}
// Tapering limb segment under water.
static void crocodile_limb(Point a, Point b, float r0, float r1, float z0, float z1, float gain) {
    const float px = CW / (float)CROCODILE_SX, py = CH / (float)CROCODILE_SY, m = crocodile_hi(r0, r1), dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy + 1e-3f;
    int x0 = MAX(0, (int)((crocodile_lo(a.x, b.x) - m) / px)), x1 = MIN(crocodile_bw - 1, (int)((crocodile_hi(a.x, b.x) + m) / px)), y0 = MAX(0, (int)((crocodile_lo(a.y, b.y) - m) / py)), y1 = MIN(crocodile_bh - 1, (int)((crocodile_hi(a.y, b.y) + m) / py));
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            float x = (i + .5f) * px - a.x, y = (j + .5f) * py - a.y, t = crocodile_sat((x * dx + y * dy) / l2), r = mixf(r0, r1, t), d = crocodile_hyp(x - dx * t, y - dy * t) / r;
            if (d >= 1)
                continue;
            float n = crocodile_noise(t * 9 + r0, (x * dy - y * dx) / sqrtf(l2) * .22f + 50), k = gain * (.62f + .75f * n), z = mixf(z0, z1, t) + r * .8f * sqrtf(1 - d * d);
            crocodile_put(i, j, z, z, .52f * k, .50f * k, .28f * k);
        }
}
static void crocodile_splash(float x, float y, float r, float amp) {
    float cx = x / crocodile_h, cy = y / crocodile_h, q = crocodile_hi(r / crocodile_h, 1.2f);
    int m = (int)(q * 2) + 1;
    for (int j = MAX(1, (int)cy - m); j <= MIN(crocodile_wy - 2, (int)cy + m); j++)
        for (int i = MAX(1, (int)cx - m); i <= MIN(crocodile_wx - 2, (int)cx + m); i++)
            crocodile_u[j * crocodile_wx + i] += amp * expf(-(sq(i - cx) + sq(j - cy)) / (q * q));
}
// A moving thing lifts the water in front and leaves a hollow behind.
static void crocodile_push(Point p, Point from, float r, float gain) {
    float x = p.x - from.x, y = p.y - from.y, l = crocodile_hyp(x, y);
    if (l < .02f || l > PH * .2f)
        return;
    x *= r * .55f / l, y *= r * .55f / l;
    float amp = gain * crocodile_lo(l, r * .7f) * 1080 / PH;
    crocodile_splash(p.x + x, p.y + y, r, amp), crocodile_splash(p.x - x, p.y - y, r, -amp);
}
static void crocodile_water(float dt) {
    static float acc;
    int X = crocodile_wx, Y = crocodile_wy;
    for (acc = crocodile_lo(acc + dt, .1f); acc >= .01f; acc -= .01f) {
        const float k = sq(.27f * PH * .01f / crocodile_h);
        float *u = crocodile_u, *v = crocodile_v;
        for (int j = 1; j < Y - 1; j++)
            for (int i = 1, q = j * X + 1; i < X - 1; i++, q++)
                v[q] = (v[q] + k * (u[q - 1] + u[q + 1] + u[q - X] + u[q + X] - 4 * u[q])) * .988f;
        for (int q = X; q < X * (Y - 1); q++)
            u[q] = (u[q] + v[q]) * .994f;
        for (int j = 0; j < Y; j++) // soft shores
            u[j * X] = u[j * X + 1] * .9f, u[j * X + X - 1] = u[j * X + X - 2] * .9f;
        for (int i = 0; i < X; i++)
            u[i] = u[X + i] * .9f, u[(Y - 1) * X + i] = u[(Y - 2) * X + i] * .9f;
    }
}
static float crocodile_level(float x, float y, float *sx, float *sy) {
    x = crocodile_lo(crocodile_hi(x / crocodile_h, 1), crocodile_wx - 2.01f), y = crocodile_lo(crocodile_hi(y / crocodile_h, 1), crocodile_wy - 2.01f);
    int i = x, j = y, X = crocodile_wx;
    float f = x - i, g = y - j;
    const float *u = crocodile_u + j * X + i;
    if (sx) {
        float a = u[1] - u[0], b = u[X + 1] - u[X], c = u[X] - u[0], d = u[X + 1] - u[1];
        *sx = a + (b - a) * g, *sy = c + (d - c) * f;
    }
    return (u[0] * (1 - f) + u[1] * f) * (1 - g) + (u[X] * (1 - f) + u[X + 1] * f) * g;
}
// Drawn spine: the towed one plus the swimming wave of the tail and the turned head.
static void crocodile_pose(void) {
    const float L = crocodile_len, gap = L * (1 - CROCODILE_HL) / (CROCODILE_N - 1);
    float fast = crocodile_sat(crocodile_s / (.55f * L)), amp = .13f + .42f * fast, off = crocodile_wrap(crocodile_ha - crocodile_ba);
    crocodile_q[0] = crocodile_p[0];
    for (int k = 0; k < CROCODILE_N; k++) {
        float s = CROCODILE_HL + (1 - CROCODILE_HL) * k / (CROCODILE_N - 1.f), g = crocodile_step(.40f, 1.02f, s);
        crocodile_wave[k] = amp * g * sinf(crocodile_ph - (s - .4f) * 12.5f);
        float a = crocodile_a[k] + crocodile_wave[k] + .025f * fast * sinf(crocodile_ph + 1.2f) + off * (1 - crocodile_step(.165f, .265f, s));
        crocodile_t[k] = P(cosf(a), sinf(a));
        if (k)
            crocodile_q[k] = P(crocodile_q[k - 1].x - crocodile_t[k].x * gap, crocodile_q[k - 1].y - crocodile_t[k].y * gap);
    }
    crocodile_nose = P(crocodile_q[0].x + cosf(crocodile_ha) * L * CROCODILE_HL, crocodile_q[0].y + sinf(crocodile_ha) * L * CROCODILE_HL);
}
static void crocodile_place(void) { // spine points from the angles
    const float gap = crocodile_len * (1 - CROCODILE_HL) / (CROCODILE_N - 1);
    for (int k = 1; k < CROCODILE_N; k++)
        crocodile_p[k] = P(crocodile_p[k - 1].x - cosf(crocodile_a[k]) * gap, crocodile_p[k - 1].y - sinf(crocodile_a[k]) * gap);
}
static void crocodile_burst(float x, float y, float vx, float vy) {
    for (int k = 0; k < MIN(CROCODILE_DROPS, GW * GH / 100); k++) {
        float a = rand1(k * 7 + 1) * tau, f = .25f + .75f * rand1(k * 13 + 5), up = .25f + .75f * rand1(k * 31 + 2);
        crocodile_drop[k].x = x + cosf(a) * PH * .02f, crocodile_drop[k].y = y + sinf(a) * PH * .02f, crocodile_drop[k].z = 1;
        crocodile_drop[k].u = cosf(a) * f * PH * .42f + vx * .12f, crocodile_drop[k].v = sinf(a) * f * PH * .42f + vy * .12f, crocodile_drop[k].w = up * PH * .62f;
    }
    crocodile_splash(x, y, PH * .035f, 26);
}
// How far a body lying at the pointer with this heading and bend would hang out of the picture, on average, in PH.
static float crocodile_miss(float a, float curl) {
    float l = crocodile_len, x = mx - cosf(a) * l * (CROCODILE_HL + .03f), y = my - sinf(a) * l * (CROCODILE_HL + .03f), m = PH * .05f, miss = 0;
    l *= (1 - CROCODILE_HL) / 14;
    for (int k = 1; k <= 14; k++) {
        float b = a + curl * k / 14;
        x -= cosf(b) * l, y -= sinf(b) * l, miss += crocodile_hi(0, crocodile_hi(m - x, x - PW + m)) + crocodile_hi(0, crocodile_hi(m - y, y - PH + m));
    }
    return miss / (14 * PH);
}
// The heading to rest with: the whole animal in view, and not far from the way it comes.
static float crocodile_lie(float from, float last, float turn) {
    float best = 1e9f, pick = from;
    for (int h = 0; h < 40; h++)
        for (int c = -3; c <= 3; c++) {
            float a = h * tau / 40, miss = 7 * crocodile_miss(a, c * .5f) + turn * fabsf(crocodile_wrap(a - from)) + .05f * fabsf(crocodile_wrap(a - last)) + .05f * abs(c);
            if (miss < best)
                best = miss, pick = a;
        }
    return pick;
}
static void crocodile_first(void) {
    int n = GW * GH;
    crocodile_plants = MIN(CROCODILE_WEED, n / 17);
    crocodile_len = crocodile_lo(PH * 1.10f, PW * .60f);
    crocodile_bw = GW * CROCODILE_SX, crocodile_bh = GH * CROCODILE_SY, crocodile_h = PH / 180.f;
    crocodile_wx = (int)(PW / crocodile_h) + 3, crocodile_wy = 183;
    free(crocodile_buf), free(crocodile_u), free(crocodile_v), free(crocodile_sky);
    crocodile_buf = malloc(sizeof *crocodile_buf * crocodile_bw * crocodile_bh);
    crocodile_u = calloc(crocodile_wx * crocodile_wy, 4), crocodile_v = calloc(crocodile_wx * crocodile_wy, 4), crocodile_sky = malloc(n * 4);
    if (!crocodile_buf || !crocodile_u || !crocodile_v || !crocodile_sky)
        exit(1);
    for (int q = 0; q < crocodile_bw * crocodile_bh; q++)
        crocodile_buf[q].z = -1e9f;
    crocodile_box[0] = crocodile_box[1] = 1 << 20, crocodile_box[2] = crocodile_box[3] = -1;
    for (int g = 0; g < CROCODILE_GLYPHS; g++)
        for (int k = 0; k < CROCODILE_SS; k++) {
            float t = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    t += font[crocodile_set[g] - 32][k / 2 * 4 + y][(k & 1) * 3 + x] / 255.f;
            crocodile_ink[g][k] = t /= 16, crocodile_ink[g][CROCODILE_SS] = (k ? crocodile_ink[g][CROCODILE_SS] : 0) + t / CROCODILE_SS;
        }
    for (int k = 0; k < 64 * 64; k++)
        crocodile_tex[k >> 6][k & 63] = rand1(k * 31 + 5);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = i * CW / (float)PH, y = j * CH / (float)PH;
            crocodile_sky[k] = fbm(x * 2.1f + 4 + 1.4f * fbm(x * 1.7f, y * 2.2f + 8), y * 3.1f + 2);
        }
    // The opening pose keeps the whole animal in view with the snout near the pointer.
    float best = 1e9f, L = crocodile_len, pa = 0, pc = 0;
    for (int h = 0; h < 48; h++)
        for (int c = -4; c <= 4; c++) {
            float a = h * tau / 48, miss = 9 * crocodile_miss(a, c * .4f) + .06f * abs(c) + .12f * fabsf(sinf(a)) + (c == 0 ? .1f : 0); // a gentle bend, more level than upright
            if (miss < best)
                best = miss, pa = a, pc = c * .4f;
        }
    for (int k = 0; k < CROCODILE_N; k++)
        crocodile_a[k] = pa + pc * k / (CROCODILE_N - 1.f);
    crocodile_p[0] = P(mx - cosf(pa) * L * (CROCODILE_HL + .03f), my - sinf(pa) * L * (CROCODILE_HL + .03f));
    crocodile_place();
    crocodile_ba = crocodile_ha = crocodile_rest = pa, crocodile_think = 0, crocodile_s = crocodile_w = crocodile_gape = crocodile_ring = crocodile_pend = crocodile_swing = 0, crocodile_ph = 1, crocodile_side = 0, crocodile_calm = .3f, crocodile_act = -1, crocodile_open[0] = crocodile_open[1] = .5f;
    crocodile_pose();
    memcpy(crocodile_old, crocodile_q, sizeof crocodile_old);
    for (int k = 0; k < CROCODILE_DROPS; k++)
        crocodile_drop[k].z = -1;
    for (int k = 0; k < CROCODILE_PADS; k++) { // lily pads keep to the rim
        static const float at[][3] = {{.06f, .12f, .058f}, {.125f, .045f, .040f}, {.93f, .86f, .062f}, {.865f, .945f, .044f}, {.965f, .70f, .036f}, {.04f, .90f, .046f}, {.90f, .07f, .042f}, {.025f, .27f, .034f}};
        crocodile_pad[k].x = crocodile_pad[k].hx = at[k][0] * PW, crocodile_pad[k].y = crocodile_pad[k].hy = at[k][1] * PH, crocodile_pad[k].r = at[k][2] * PH, crocodile_pad[k].a = k * 2.1f, crocodile_pad[k].u = crocodile_pad[k].v = 0;
    }
    for (int k = 0; k < CROCODILE_WEED; k++) { // duckweed drifts in rafts
        float x = 0, y = 0;
        for (int tries = 0; tries < 24; tries++) {
            x = rand1(k * 97 + tries * 7919 + 3), y = rand1(k * 57 + tries * 104729 + 11);
            float raft = fbm(x * PW / PH * 2.6f + 20, y * 2.6f + 5), rim = crocodile_hi(fabsf(x - .5f), fabsf(y - .5f)) * 2;
            if (raft + .16f * rim > .70f)
                break;
        }
        crocodile_weed[k].x = crocodile_weed[k].hx = x * PW, crocodile_weed[k].y = crocodile_weed[k].hy = y * PH, crocodile_weed[k].u = crocodile_weed[k].v = 0, crocodile_weed[k].tint = rand1(k + 900);
    }
}
static void crocodile_move(float dt) {
    const float L = crocodile_len, gap = L * (1 - CROCODILE_HL) / (CROCODILE_N - 1);
    Point *c = crocodile_p;
    float dx = mx - c->x, dy = my - c->y, d = crocodile_hyp(dx, dy) + 1e-3f, stop = L * (CROCODILE_HL + .030f + .006f * sinf(lg_time * .31f));
    if ((crocodile_think -= dt) < 0) {
        float from = d > stop * 1.6f ? atan2f(dy, dx) : crocodile_ba;
        crocodile_think = .1f, crocodile_rest = crocodile_lie(from, crocodile_rest, d > stop * 1.6f ? .07f : .04f);
    }
    // It swims for a spot behind the light first, so that it arrives with the heading it wants to rest with.
    float lead = crocodile_lo(crocodile_hi(d - stop, 0) * .80f, L * .60f), rim = PH * .13f;
    float ax = crocodile_hi(crocodile_lo(mx, rim), crocodile_lo(crocodile_hi(mx, PW - rim), mx - cosf(crocodile_rest) * lead)), ay = crocodile_hi(crocodile_lo(my, rim), crocodile_lo(crocodile_hi(my, PH - rim), my - sinf(crocodile_rest) * lead));
    float e = crocodile_wrap(atan2f(ay - c->y, ax - c->x) - crocodile_ba);
    if (fabsf(e) < 1.3f)
        crocodile_side = 0;
    else {
        float cx = PW * .5f - c->x, cy = PH * .5f - c->y, in = (cosf(crocodile_ba) * cy - sinf(crocodile_ba) * cx) / PH;
        if (!crocodile_side && fabsf(e) > 1.9f)
            crocodile_side = fabsf(in) > .16f ? (in > 0 ? 1 : -1) : e > 0 ? 1 : -1;
        if (crocodile_side * e < 0)
            e += crocodile_side * tau;
    }
    float want = crocodile_lim((d - stop) * 3.4f, crocodile_hi(L * 1.05f, crocodile_hyp(PW, PH) * .72f)), gape = 0, quick = 5;
    if (want > 0) // slow down for a turn, so that it fits
        want *= mixf(1, .34f, crocodile_step(.5f, 1.7f, fabsf(e)));
    want = crocodile_hi(want, -.20f * L);
    if (crocodile_act >= 0) {
        float t = crocodile_act += dt;
        if (t < .24f)
            want = -.22f * L, gape = .25f, quick = 9;
        else if (t < .56f)
            want = crocodile_lim((d - L * .138f) * 11, L * 2.4f), gape = 1, quick = 16;
        else if (t < 1.0f)
            want = -.05f * L, quick = 7;
        else
            want = crocodile_lim(want, .12f * L);
        if (t - dt < .54f && t >= .54f)
            crocodile_burst(crocodile_nose.x, crocodile_nose.y, cosf(crocodile_ha) * crocodile_s, sinf(crocodile_ha) * crocodile_s);
        if (t > 1.7f)
            crocodile_act = -1;
    }
    if (crocodile_act >= 0 && crocodile_act < .40f && fabsf(e) > .7f)
        crocodile_act = -1; // it slipped away
    crocodile_gape += (gape - crocodile_gape) * (1 - expf(-dt * (gape > crocodile_gape ? 13 : 24)));
    crocodile_s += (want - crocodile_s) * (1 - expf(-dt * quick));
    float still = crocodile_step(.10f, .02f, fabsf(crocodile_s) / L), turnby = e - crocodile_lim(e, .22f * still); // at rest the head alone does the small corrections
    float most = 1.5f + 1.7f * crocodile_sat(fabsf(crocodile_s) / (.45f * L));
    crocodile_w += (crocodile_lim(turnby * 5, most) - crocodile_w) * (1 - expf(-dt * 9));
    crocodile_ba = crocodile_wrap(crocodile_ba + crocodile_w * dt);
    e = crocodile_wrap(atan2f(dy, dx) - crocodile_ba);
    float off = crocodile_wrap(crocodile_ha - crocodile_ba), aim0 = crocodile_lim(e, .62f) + .030f * sinf(lg_time * .47f) * still;
    crocodile_ha = crocodile_wrap(crocodile_ba + off + crocodile_lim((aim0 - off) * 9, 5) * dt);
    crocodile_calm += ((fabsf(crocodile_s) < .06f * L && fabsf(e) < .4f && crocodile_act < 0) - crocodile_calm) * (1 - expf(-dt * (crocodile_calm > .5f ? 1.6f : 1.3f)));
    crocodile_ph = fmodf(crocodile_ph + dt * tau * (.16f + 1.45f * crocodile_sat(fabsf(crocodile_s) / L) + .25f * fabsf(crocodile_w)), tau * 64);
    // At rest it swings slowly round the light until all of it lies in the picture.
    int out = 0;
    for (int k = 0; k < CROCODILE_N; k++)
        out += c[k].x < 0 || c[k].y < 0 || c[k].x > PW || c[k].y > PH;
    crocodile_swing += ((out > 2 && crocodile_calm > .3f) - crocodile_swing) * (1 - expf(-dt * 1.2f));
    if (crocodile_swing > .02f) {
        float by = crocodile_lim(crocodile_wrap(crocodile_rest - crocodile_ba) * .9f, .42f) * crocodile_swing * dt;
        for (int k = 0; k < CROCODILE_N; k++) {
            float a = by * (1 - .4f * k / CROCODILE_N), x = c[k].x - mx, y = c[k].y - my;
            c[k] = P(mx + x * cosf(a) - y * sinf(a), my + x * sinf(a) + y * cosf(a)), crocodile_a[k] += a;
        }
        crocodile_ba += by, crocodile_ha += by;
    }
    // Whatever hangs out of the picture is drawn in by a bend of the whole back: torque of an inward pull on every joint.
    float in = PH * .05f, fx = 0, fy = 0, mo = 0, bend[CROCODILE_N], sum = 0;
    for (int k = CROCODILE_N - 1; k > 0; k--) {
        float x = crocodile_lim((crocodile_hi(in - c[k].x, 0) - crocodile_hi(c[k].x - PW + in, 0)) / in, 3), y = crocodile_lim((crocodile_hi(in - c[k].y, 0) - crocodile_hi(c[k].y - PH + in, 0)) / in, 3);
        fx += x, fy += y, mo += c[k].x * y - c[k].y * x;
        bend[k] = crocodile_lim((mo - c[k - 1].x * fy + c[k - 1].y * fx) / (L * CROCODILE_N), .30f) * dt * 10 / CROCODILE_N;
    }
    if (fx || fy) {
        for (int k = 1; k < CROCODILE_N; k++)
            crocodile_a[k] += sum += bend[k];
        crocodile_place();
    }
    // The body slides along its own line; joints bend only so far and slowly straighten.
    c[0] = P(c[0].x + cosf(crocodile_ba) * crocodile_s * dt, c[0].y + sinf(crocodile_ba) * crocodile_s * dt);
    crocodile_a[0] = crocodile_ba;
    for (int k = 1; k < CROCODILE_N; k++) {
        float a = crocodile_a[k], s = CROCODILE_HL + (1 - CROCODILE_HL) * k / (CROCODILE_N - 1.f), x = c[k].x + cosf(a) * crocodile_s * dt, y = c[k].y + sinf(a) * crocodile_s * dt;
        a = atan2f(c[k - 1].y - y, c[k - 1].x - x);
        float r = crocodile_wrap(a - crocodile_a[k - 1]) * expf(-dt * (s < .5f ? 3 : 1.2f) * mixf(1, .04f, still)), lim = gap / (L * (s < .24f ? .17f : s < .52f ? .40f : .19f));
        crocodile_a[k] = a = crocodile_a[k - 1] + crocodile_lim(r, lim);
        c[k] = P(c[k - 1].x - cosf(a) * gap, c[k - 1].y - sinf(a) * gap);
    }
    // Feet: folded back at speed, spread at rest, and the one inside a turn reaches out as a brake.
    for (int k = 0; k < 2; k++) {
        float o = .16f + .62f * crocodile_step(.30f, .04f, fabsf(crocodile_s) / L) + .75f * crocodile_sat(crocodile_w * (k ? 1 : -1) * .6f);
        crocodile_open[k] += (crocodile_lo(o, 1) - crocodile_open[k]) * (1 - expf(-dt * 3.5f));
    }
    Point nose = crocodile_nose;
    crocodile_pose();
    crocodile_push(crocodile_nose, nose, L * .017f, .42f);
    for (int k = 4; k < CROCODILE_N; k += 6) {
        float s = CROCODILE_HL + (1 - CROCODILE_HL) * k / (CROCODILE_N - 1.f);
        crocodile_push(crocodile_q[k], crocodile_old[k], crocodile_hi(L * crocodile_body_w(s) * .85f, 6), s < .5f ? .10f : .17f);
    }
    memcpy(crocodile_old, crocodile_q, sizeof crocodile_old);
    crocodile_ring -= dt;
    if (crocodile_ring < 0) { // the light touches the water; nostrils and eyes breathe
        static int odd;
        crocodile_ring = .75f, odd++;
        crocodile_splash(mx, my, PH * .008f, 1.9f);
        float x = crocodile_nose.x, y = crocodile_nose.y, u = cosf(crocodile_ha), w = sinf(crocodile_ha);
        if (odd & 1)
            crocodile_splash(x - u * L * .012f, y - w * L * .012f, L * .010f, 2.2f * crocodile_calm);
        else
            for (int k = -1; k <= 1; k += 2)
                crocodile_splash(x - u * L * .116f - w * L * .023f * k, y - w * L * .116f + u * L * .023f * k, L * .007f, 1.3f * crocodile_calm);
    }
    crocodile_water(dt);
}
static void crocodile_float(float dt) { // weed and pads: carried by waves, shoved by the body, slowly home again
    const float L = crocodile_len, drag = expf(-dt * 1.7f);
    Point c[22];
    float r[22], u[22], w[22];
    static Point was[22];
    int m = 0;
    c[m] = lerp(crocodile_nose, crocodile_q[0], .15f), r[m++] = L * .026f, c[m] = lerp(crocodile_nose, crocodile_q[0], .45f), r[m++] = L * .030f, c[m] = lerp(crocodile_nose, crocodile_q[0], .8f), r[m++] = L * .043f;
    for (int k = 3; k < CROCODILE_N && m < 22; k += 4)
        c[m] = crocodile_q[k], r[m++] = L * crocodile_body_w(CROCODILE_HL + (1 - CROCODILE_HL) * k / (CROCODILE_N - 1.f)) * .92f + 3;
    for (int k = 0; k < m; k++) {
        u[k] = c[k].x - was[k].x, w[k] = c[k].y - was[k].y, was[k] = c[k];
        if (crocodile_hyp(u[k], w[k]) > PH * .15f || dt <= 0)
            u[k] = w[k] = 0;
    }
    for (int q = 0; q < CROCODILE_WEED + CROCODILE_PADS; q++) {
        if (q == crocodile_plants)
            q = CROCODILE_WEED;
        bool pad = q >= CROCODILE_WEED;
        int o = q - CROCODILE_WEED;
        float *x = pad ? &crocodile_pad[o].x : &crocodile_weed[q].x, *v = pad ? &crocodile_pad[o].u : &crocodile_weed[q].u, own = pad ? crocodile_pad[o].r * .8f : 0, sx, sy;
        crocodile_level(x[0], x[1], &sx, &sy);
        v[0] = v[0] * drag - sx * PH * dt * (pad ? .10f : .34f) + (x[2] - x[0]) * dt * .10f, v[1] = v[1] * drag - sy * PH * dt * (pad ? .10f : .34f) + (x[3] - x[1]) * dt * .10f;
        for (int k = 0; k < m; k++) {
            float dx = x[0] - c[k].x, dy = x[1] - c[k].y, R = r[k] + own, d2 = dx * dx + dy * dy;
            if (d2 >= R * R)
                continue;
            float d = sqrtf(d2) + 1e-3f, by = (R - d) * crocodile_lo(1, dt * 9) / d;
            x[0] += dx * by, x[1] += dy * by, v[0] += dx / d * PH * dt * .5f + u[k] * .10f, v[1] += dy / d * PH * dt * .5f + w[k] * .10f;
        }
        float fast = crocodile_hyp(v[0], v[1]), top = PH * .30f;
        if (fast > top)
            v[0] *= top / fast, v[1] *= top / fast;
        x[0] += v[0] * dt, x[1] += v[1] * dt;
    }
    for (int k = 0; k < CROCODILE_DROPS; k++)
        if (crocodile_drop[k].z > 0) {
            crocodile_drop[k].w -= PH * 1.7f * dt, crocodile_drop[k].z += crocodile_drop[k].w * dt, crocodile_drop[k].x += crocodile_drop[k].u * dt, crocodile_drop[k].y += crocodile_drop[k].v * dt;
            if (crocodile_drop[k].z <= 0)
                crocodile_splash(crocodile_drop[k].x, crocodile_drop[k].y, PH * .006f, 3.2f);
        }
}
static void crocodile_legs(void) {
    const float L = crocodile_len;
    for (int hind = 0; hind < 2; hind++)
        for (int side = 0; side < 2; side++) {
            int n = (int)(((hind ? .495f : .272f) - CROCODILE_HL) / (1 - CROCODILE_HL) * (CROCODILE_N - 1));
            float o = crocodile_open[side], sg = side ? 1 : -1, stroke = .10f * sinf(crocodile_ph * .5f + side * 3.14f + hind * 1.6f) * (.4f + o);
            Point t = crocodile_t[n], h = crocodile_q[n];
            float back = atan2f(-t.y, -t.x), a0 = (hind ? .42f + .78f * o : .50f + .85f * o) + stroke, a1 = (hind ? .12f + .10f * o : .16f + .42f * o) - stroke, a2 = (hind ? .10f + .75f * o : .06f + .75f * o) + stroke;
            float r = L * (hind ? .040f : .046f), l0 = L * (hind ? .062f : .046f), l1 = L * (hind ? .052f : .044f), ft = L * (hind ? .050f : .031f);
#define CROCODILE_AT(p0, a, l) P((p0).x + cosf(back - sg * (a)) * (l), (p0).y + sinf(back - sg * (a)) * (l))
            h = CROCODILE_AT(h, 1.5708f, r);
            Point knee = CROCODILE_AT(h, a0, l0), heel = CROCODILE_AT(knee, a1, l1);
            crocodile_limb(h, knee, L * (hind ? .0245f : .0180f), L * (hind ? .0155f : .0118f), -L * .018f, -L * .020f, 1.0f);
            crocodile_limb(knee, heel, L * (hind ? .0155f : .0118f), L * .0080f, -L * .020f, -L * .021f, 1.0f);
            int toes = hind ? 4 : 5;
            Point last0 = heel;
            for (int k = 0; k < toes; k++) {
                float w = (k / (toes - 1.f) - .5f) * (hind ? .95f : 1.7f), l = ft * (1 - .5f * sq(w * (hind ? 1 : .6f)));
                Point tip = CROCODILE_AT(heel, a2 + w, l);
                crocodile_limb(heel, tip, L * .0052f, L * .0026f, -L * .016f, -L * .015f, 1.35f);
                if (hind && k) // web between the toes
                    for (int z = 1; z < 4; z++)
                        crocodile_limb(heel, lerp(last0, tip, z * .25f), L * .004f, L * .0045f, -L * .021f, -L * .021f, .62f);
                last0 = tip;
            }
#undef CROCODILE_AT
        }
}
static void crocodile_draw(void) {
    const float L = crocodile_len, px = CW / (float)CROCODILE_SX, py = CH / (float)CROCODILE_SY;
    for (int j = crocodile_box[1]; j <= crocodile_box[3]; j++)
        for (int i = crocodile_box[0]; i <= crocodile_box[2]; i++)
            crocodile_buf[j * crocodile_bw + i].z = -1e9f;
    crocodile_box[0] = crocodile_box[1] = 1 << 20, crocodile_box[2] = crocodile_box[3] = -1;
    float breath = .0010f * sinf(lg_time * 1.1f), lunge = crocodile_act >= 0 ? crocodile_step(.2f, .4f, crocodile_act) * crocodile_step(1.1f, .6f, crocodile_act) : 0, sunk = crocodile_act > .8f ? crocodile_step(.8f, 1.1f, crocodile_act) * crocodile_step(1.7f, 1.3f, crocodile_act) : 0;
    float deep = .0150f + .0055f * crocodile_calm + breath - .009f * lunge + .010f * sunk;
    crocodile_legs();
    for (int k = 0; k < CROCODILE_N - 1; k++) {
        Point a = crocodile_q[k], b = crocodile_q[k + 1], ta = crocodile_t[k], tb = crocodile_t[k + 1];
        if (k + 2 < CROCODILE_N)
            tb = lerp(tb, crocodile_t[k + 2], .5f);
        if (k)
            ta = lerp(ta, crocodile_t[k + 1], .5f);
        float s0 = CROCODILE_HL + (1 - CROCODILE_HL) * k / (CROCODILE_N - 1.f), ds = (1 - CROCODILE_HL) / (CROCODILE_N - 1.f), w0 = crocodile_body_w(s0), w1 = crocodile_body_w(s0 + ds), m = crocodile_hi(w0, w1) * L * (s0 > .5f ? 1.45f : 1) + 6;
        int x0 = MAX(0, (int)((crocodile_lo(a.x, b.x) - m) / px)), x1 = MIN(crocodile_bw - 1, (int)((crocodile_hi(a.x, b.x) + m) / px)), y0 = MAX(0, (int)((crocodile_lo(a.y, b.y) - m) / py)), y1 = MIN(crocodile_bh - 1, (int)((crocodile_hi(a.y, b.y) + m) / py));
        float lean = .010f * sinf(crocodile_ph - (s0 - .4f) * 12.5f + .8f) * crocodile_step(.5f, .7f, s0) * (.5f + crocodile_sat(crocodile_s / (.4f * L)));
        float h0 = crocodile_body_h(s0), h1 = crocodile_body_h(s0 + ds);
        for (int j = y0; j <= y1; j++) {
            float e0 = x0, e1 = x1, yy = (j + .5f) * py; // the part of this row between both joints
            for (int z = 0; z < 2; z++) {
                float nx = z ? tb.x : -ta.x, c0 = z ? (yy - b.y) * tb.y - b.x * tb.x : a.x * ta.x - (yy - a.y) * ta.y, at = fabsf(nx) > 1e-4f ? -c0 / nx / px - .5f : -1;
                if (nx > 1e-4f)
                    e0 = crocodile_hi(e0, at - 1);
                else if (nx < -1e-4f)
                    e1 = crocodile_lo(e1, at + 1);
            }
            for (int i = (int)e0; i <= (int)e1; i++) {
                float x = (i + .5f) * px, y = yy, d0 = -((x - a.x) * ta.x + (y - a.y) * ta.y), d1 = (x - b.x) * tb.x + (y - b.y) * tb.y;
                if (d0 < 0 || d1 < 0)
                    continue;
                float t = d0 / (d0 + d1 + 1e-6f), nx = mixf(ta.x, tb.x, t), ny = mixf(ta.y, tb.y, t), v = ((y - mixf(a.y, b.y, t)) * nx - (x - mixf(a.x, b.x, t)) * ny) / (L * crocodile_hyp(nx, ny) + 1e-6f), s = s0 + ds * t, w = mixf(w0, w1, t), z, base, c[3];
                if (fabsf(v) > w * 1.5f || !crocodile_skin(s, v, w, mixf(h0, h1, t), lean, &z, &base, c))
                    continue;
                float lift = .0045f * crocodile_step(.55f, .75f, s) - deep; // the tail rides a little higher
                crocodile_put(i, j, (z + lift) * L, (base + lift) * L, c[0], c[1], c[2]);
            }
        }
    }
    // Head: one rigid piece; for the bite it rolls aside, so the jaws open flat like scissors.
    Point o = crocodile_q[0];
    float m = L * (CROCODILE_HL + .02f), g = crocodile_gape, look = crocodile_lim(crocodile_wrap(atan2f(my - crocodile_nose.y, mx - crocodile_nose.x) - crocodile_ha), 1);
    int x0 = MAX(0, (int)((o.x - m) / px)), x1 = MIN(crocodile_bw - 1, (int)((o.x + m) / px)), y0 = MAX(0, (int)((o.y - m) / py)), y1 = MIN(crocodile_bh - 1, (int)((o.y + m) / py));
    float up = crocodile_ha - .40f * g * crocodile_dir, low = crocodile_ha + .46f * g * crocodile_dir, cu = cosf(up), su = sinf(up), cl = cosf(low), sl = sinf(low), headup = .0085f + .010f * lunge;
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            float x = ((i + .5f) * px - o.x) / L, y = ((j + .5f) * py - o.y) / L, z, base, c[3];
            if (x * x + y * y > sq(CROCODILE_HL + .02f))
                continue;
            if (crocodile_face((CROCODILE_HL - (x * cu + y * su)) * CROCODILE_HK, (y * cu - x * su) * CROCODILE_HK, g, &z, &base, c, look))
                crocodile_put(i, j, (z - deep + headup + .004f) * L, (base - deep + headup + .004f) * L, c[0], c[1], c[2]);
            if (g > .03f && crocodile_jaw((CROCODILE_HL - (x * cl + y * sl)) * CROCODILE_HK, (y * cl - x * sl) * CROCODILE_HK, &z, c))
                crocodile_put(i, j, (z - deep + headup) * L, (z - deep + headup) * L, c[0], c[1], c[2]);
        }
    for (int k = 0; k < CROCODILE_PADS; k++) {
        float R = crocodile_pad[k].r, X = crocodile_pad[k].x, Y = crocodile_pad[k].y, a0 = crocodile_pad[k].a + .3f * sinf(lg_time * .13f + k) + (X - crocodile_pad[k].hx) / R * .4f;
        for (int j = MAX(0, (int)((Y - R) / py)); j <= MIN(crocodile_bh - 1, (int)((Y + R) / py)); j++)
            for (int i = MAX(0, (int)((X - R) / px)); i <= MIN(crocodile_bw - 1, (int)((X + R) / px)); i++) {
                float x = (i + .5f) * px - X, y = (j + .5f) * py - Y, d = crocodile_hyp(x, y) / R, a = crocodile_wrap(atan2f(y, x) - a0);
                if (d > 1 || (fabsf(a) < .17f && d > .08f))
                    continue;
                float vein = crocodile_step(.10f, .02f, fabsf(crocodile_saw(a * 13 / tau + 13.5f) - .5f) * d), rim = crocodile_step(.90f, .97f, d), n = .75f + .5f * crocodile_noise(x / R * 4 + k * 9 + 30, y / R * 4 + 30), l = n * (.72f + .45f * vein + .40f * rim);
                crocodile_put(i, j, 1.2f + rim * 2, 9, .15f * l + .10f * rim, .36f * l, .13f * l);
            }
    }
}
static void crocodile(bool first) {
    if (first)
        crocodile_first();
    float dt = lg_clock(first);
    if (lg_flick(45, 2.6f))
        crocodile_pend = 1.8f;
    crocodile_pend -= dt;
    if (crocodile_pend > 0 && crocodile_act < 0) { // the bite waits until the light is within reach and ahead
        float dx = mx - crocodile_p[0].x, dy = my - crocodile_p[0].y, e = crocodile_wrap(atan2f(dy, dx) - crocodile_ha);
        if (crocodile_hyp(mx - lx, my - ly) < PH * .02f && crocodile_hyp(dx, dy) < crocodile_len * .42f && fabsf(e) < .35f)
            crocodile_act = 0, crocodile_pend = 0, crocodile_dir = sinf(lg_time * 9) > 0 ? 1 : -1;
    }
    int steps = MAX(1, (int)ceilf(dt / .0170f));
    for (int k = 0; k < steps && dt > 0; k++)
        crocodile_move(dt / steps);
    crocodile_float(dt);
    crocodile_draw();
    const float L = crocodile_len;
    float *weed = field[6];
    memset(weed, 0, sizeof *weed * GW * GH);
    for (int k = 0; k < crocodile_plants; k++) {
        int i = (int)floorf(crocodile_weed[k].x / CW), j = (int)floorf(crocodile_weed[k].y / CH);
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
            weed[j * GW + i] += .55f + .6f * crocodile_weed[k].tint;
    }
    const float px = CW / (float)CROCODILE_SX, py = CH / (float)CROCODILE_SY, clock0 = fmodf(lg_time, 100) * 7;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], sx, sy, r = crocodile_hyp(x - mx, y - my) / PH, glow = r < .4f ? expf(-sq(r / .13f)) : 0, core = r < .05f ? expf(-sq(r / .012f)) : 0;
            float lvl = crocodile_level(x, y, &sx, &sy);
            float t0 = (int)(clock0 + g) / 7.f; // each cell shimmers seven times a second at its own moment: cheap to redraw
            // Open water: black-green, a dull sky lying on it, and every slope that faces the light glints.
            float fx = x / PH, fy = y / PH, sky = crocodile_sky[k], s1 = crocodile_sin(fx * 4.9f + fy * 7.5f + t0 * .14f + sky * 2.2f), s2 = crocodile_sin(fx * 9.1f + (1 - fy) * 13.2f + t0 * .19f + sky * 1.4f);
            float qx = sx + .030f * s1 + .018f * s2, qy = sy + .045f * s1 - .030f * s2, face = -(qx * .55f + qy * .83f);
            float sheen = crocodile_step(.32f, .76f, sky + face * .30f), glint = crocodile_sat(face * .80f - .055f), hollow = crocodile_sat(-face * .55f);
            float toward = r > 1e-3f ? ((mx - x) * qx + (my - y) * qy) / (r * PH) : 0, warm = glow * (.20f + 1.5f * crocodile_sat(-toward) + .5f * glint) + core;
            float R = .040f + .050f * sheen + glint * .50f, G = .148f + .110f * sheen + glint * .72f, B = .146f + .098f * sheen + glint * .62f, d = .27f + .18f * sheen + glint * .85f;
            R *= 1 - .6f * hollow, G *= 1 - .6f * hollow, B *= 1 - .6f * hollow, d *= 1 - .5f * hollow;
            R += warm * .62f, G += warm * .60f, B += warm * .30f, d += warm * .55f;
            float slope = crocodile_hyp(sx, sy);
            char ch = 0;
            if (weed[k] > 0) {
                float w = weed[k], l = (.55f + .30f * w) * (.85f + face) + glow * .5f;
                ch = w > 2.4f ? '%' : w > 1.5f ? '8' : w > .85f ? 'o' : '.', R = .15f * l, G = .40f * l, B = .10f * l, d = .5f;
            }
            const crocodile_px *p = crocodile_buf + j * CROCODILE_SY * crocodile_bw + i * CROCODILE_SX;
            float lum[CROCODILE_SS], sr = 0, sg = 0, sb = 0, top = 0, wl = R * .35f + G * .5f + B * .25f;
            int hit = 0;
            float near = r < .6f ? expf(-sq(r / .20f)) : 0;
            for (int q = 0; q < CROCODILE_SS; q++) {
                const crocodile_px *o = p + (q >> 1) * crocodile_bw + (q & 1);
                if (o->z < -1e8f) {
                    lum[q] = wl, sr += R, sg += G, sb += B;
                    continue;
                }
                int ix = i * CROCODILE_SX + (q & 1), iy = j * CROCODILE_SY + (q >> 1);
                float zl = ix > 0 ? o[-1].z : o->z, zr = ix < crocodile_bw - 1 ? o[1].z : o->z, zu = iy > 0 ? o[-crocodile_bw].z : o->z, zd = iy < crocodile_bh - 1 ? o[crocodile_bw].z : o->z;
                float nx = -crocodile_lim((zr - o->z), 6) * .5f + crocodile_lim(zl - o->z, 6) * .5f, ny = crocodile_lim(zu - o->z, 6) * .5f - crocodile_lim(zd - o->z, 6) * .5f;
                nx /= px, ny /= py;
                float il = 1 / sqrtf(nx * nx + ny * ny + 1);
                float light = .20f + 1.10f * crocodile_sat((-nx * .42f - ny * .62f + .66f) * il) + near * .50f * crocodile_sat((nx * (mx - x) + ny * (my - y)) / (r * PH + 1) * il + .45f);
                float wet = sq(sq(sq(crocodile_sat((-nx * .24f - ny * .36f + .90f) * il))));
                wet *= sq(wet);
                float under = -(o->z - lvl * .35f), cr = o->r * light, cg = o->g * light, cb = o->b * light;
                if (under > 0) { // below the surface: dimmer, greener, veiled by the ripples above
                    float see = 1 / (1 + under / L * (40 + 900 * under / L)) * (.86f - .35f * hollow + .5f * glint), murk = .55f + .5f * sheen;
                    cr = cr * see * .60f + .014f * murk + glint * .45f, cg = cg * see * .74f + .055f * murk + glint * .62f, cb = cb * see * .66f + .042f * murk + glint * .50f;
                    if (ch)
                        cr = mixf(cr, R, .75f), cg = mixf(cg, G, .75f), cb = mixf(cb, B, .75f);
                } else
                    cr += wet * .30f, cg += wet * .33f, cb += wet * .30f;
                float line = crocodile_bump((o->base - lvl * .35f) / L, .0011f) * (o->base < 5);
                cr += line * .26f, cg += line * .36f, cb += line * .32f;
                hit++, lum[q] = cr * .35f + cg * .5f + cb * .25f, sr += cr, sg += cg, sb += cb;
            }
            if (hit) {
                sr /= CROCODILE_SS, sg /= CROCODILE_SS, sb /= CROCODILE_SS;
                float bot = 1e9f;
                for (int q = 0; q < CROCODILE_SS; q++)
                    top = crocodile_hi(top, lum[q]), bot = crocodile_lo(bot, lum[q]);
                float rr = sr * 1.9f, gg = sg * 1.9f, bb = sb * 1.9f, plain = sr * .35f + sg * .5f + sb * .25f;
                tone(&rr, &gg, &bb);
                if (hit == CROCODILE_SS && top - bot < plain * 1.15f) { // even skin: the usual ramp
                    cell(i, j, shade(.10f + 1.02f * powf(crocodile_sat(plain), .66f), g * .6f), rr, gg, bb);
                    continue;
                }
                // An edge, tooth, eye or keel: the glyph whose ink sits where the light is; its colour carries the rest.
                float mean = plain, full = .05f + .60f * powf(crocodile_sat(mean), .72f), err = 1e9f;
                int pick = 0;
                for (int q = 0; q < CROCODILE_SS; q++)
                    lum[q] = full * mixf(1, lum[q] / (mean + 1e-4f), .85f);
                for (int n = 0; n < CROCODILE_GLYPHS; n++) {
                    float e = crocodile_set[n] == '|' ? .035f : 0;
                    if (sq(crocodile_ink[n][CROCODILE_SS] - full) * CROCODILE_SS > err)
                        continue;
                    for (int q = 0; q < CROCODILE_SS; q++)
                        e += sq(crocodile_ink[n][q] - lum[q]);
                    if (e < err)
                        err = e, pick = n;
                }
                cell(i, j, crocodile_set[pick], rr, gg, bb);
                continue;
            }
            if (!ch && slope > .10f && glint > .05f)
                ch = along(sx, sy);
            tone(&R, &G, &B); // few steps, dithered: a cell that keeps its colour costs nothing
            cell(i, j, ch ? ch : shade(d, g), ((int)(R * 40 + g) + .1f) / 40, ((int)(G * 40 + g) + .1f) / 40, ((int)(B * 40 + g) + .1f) / 40);
        }
    for (int k = 0; k < CROCODILE_DROPS; k++)
        if (crocodile_drop[k].z > 0) {
            float z = crocodile_drop[k].z / PH;
            put((int)floorf(crocodile_drop[k].x / CW), (int)floorf((crocodile_drop[k].y - crocodile_drop[k].z * .25f) / CH), z > .07f ? 'O' : z > .03f ? 'o' : '*', .66f, .84f, .74f);
        }
}
#undef CROCODILE_N
#undef CROCODILE_HL
#undef CROCODILE_HK
#undef CROCODILE_SX
#undef CROCODILE_SY
#undef CROCODILE_SS
#undef CROCODILE_WEED
#undef CROCODILE_PADS
#undef CROCODILE_DROPS
#undef CROCODILE_GLYPHS
