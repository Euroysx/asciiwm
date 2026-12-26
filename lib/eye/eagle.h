// ---- eagle: a bald eagle over a moonlit sea of clouds, hunting your pointer.
// A real 3D bird: bones, closed cambered wings with fingered primaries and skinned body rings, rasterised into a
// buffer of 2x3 samples per cell; the glyph whose own shape fits the samples best is drawn.
// Body space in wingspans: x forward, y to the right, z out of the back. The world plane is the
// ground seen from above; the camera leans eagle_tilt out of the vertical, so no heading is edge-on.
#define EAGLE_TW 512
#define EAGLE_TH 256
#define EAGLE_RING 20
static const float eagle_tilt = .26f;
// Adult bald eagle, span 2.1 m = 1. Primaries P1 (inner) to P10 (outer).
static const float eagle_prim[10] = {.116f, .130f, .150f, .172f, .196f, .216f, .230f, .230f, .214f, .182f};
// Rows on the wing as shares of the chord: lesser, median and greater coverts, then the secondaries.
static const float eagle_rows[6] = {0, .13f, .27f, .42f, .60f, 1};
#define EAGLE_COLS 47 // stations along a wing, two per flight feather
#define EAGLE_CHORD 10
// Trunk: x, half width, half height, centre z.
static const float eagle_trunk[8][4] = {{-.158f, .014f, .008f, .000f}, {-.128f, .026f, .018f, .000f}, {-.090f, .036f, .029f, -.003f}, {-.040f, .044f, .038f, -.005f}, {.010f, .047f, .041f, -.004f}, {.045f, .043f, .039f, -.001f}, {.072f, .035f, .034f, .003f}, {.092f, .030f, .030f, .007f}};
// Head from the nape to the hook of the bill: along, half width, top, bottom.
static const float eagle_skull[12][4] = {{-.034f, .021f, .020f, -.018f}, {-.018f, .0245f, .0235f, -.020f}, {-.002f, .0245f, .0240f, -.0185f}, {.011f, .0215f, .0215f, -.0155f}, {.0205f, .0165f, .0170f, -.0125f}, {.0215f, .0130f, .0150f, -.0120f}, {.030f, .0110f, .0145f, -.0110f}, {.039f, .0085f, .0120f, -.0105f}, {.047f, .0058f, .0070f, -.0110f}, {.053f, .0036f, -.0010f, -.0150f}, {.056f, .0020f, -.0090f, -.0200f}, {.0565f, .0004f, -.0190f, -.0215f}};
enum { EAGLE_REMEX, EAGLE_WING, EAGLE_COVERT, EAGLE_TAIL, EAGLE_TCOV, EAGLE_BODY, EAGLE_HEAD, EAGLE_LEG, EAGLE_CLAW, EAGLE_IRIS, EAGLE_DARK };
typedef struct {
    float x, y, z, t, s, l, w;
} eagle_vert;
static struct {
    float x, y, a, v, om, bank, pitch, side, phase, beat, fold, fan, twist, hy, hp, alt, dive, brake, eager;
} eagle_s;
static float eagle_S, eagle_ct, eagle_st, eagle_hx, eagle_hy; // span in px, camera, ground scroll
static V3 eagle_F, eagle_R, eagle_U;                          // body axes in the world
static float *eagle_px, *eagle_land;
static eagle_vert eagle_eye[2];
static struct {
    int mat;
    float seed, cover, mir, way; // way: which run of eagle_part fits the shaft, 0 = none
} eagle_m;
// Glyphs for any place, then for shafts running level, falling, upright and rising on the screen.
static const char eagle_set[] = ".:+?x*o$#%&8@M-=_~\"\\`,|!()/',";
static const unsigned char eagle_part[6] = {0, 14, 19, 22, 26, 29};
static float eagle_gl[sizeof eagle_set][6];

static float eagle_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 eagle_x(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 eagle_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(eagle_dot(a, a) + 1e-12f)); }
static V3 eagle_mix(V3 a, V3 b, float t) { return (V3){mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)}; }
static float eagle_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static V3 eagle_world(V3 p) { return add3(add3(add3((V3){0}, eagle_F, p.x), eagle_R, p.y), eagle_U, p.z); }
// Body point and normal to a lit vertex on the screen.
static eagle_vert eagle_out(V3 p, V3 n, float t, float s) {
    p.y *= eagle_m.mir, n.y *= eagle_m.mir;
    V3 q = eagle_world(p), m = eagle_unit(eagle_world(n));
    float up = -q.y * eagle_ct + q.z * eagle_st, z = q.y * eagle_st + q.z * eagle_ct, k = eagle_S / (1 - z * .30f);
    eagle_vert v = {eagle_s.x + q.x * k, eagle_s.y * eagle_ct + PH * .5f - up * k, z, t, s, 0, 0};
    float back = m.y * eagle_st + m.z * eagle_ct < 0 ? -1 : 1; // the far side of a thin feather
    m = add3((V3){0}, m, back);
    float key = sat(m.x * .46f - m.y * .52f + m.z * .72f);
    v.l = (.34f + 1.05f * key * key) * (back < 0 ? .55f : 1);
    float dx = mx - v.x, dy = my - v.y, r = hypotf(dx, dy) + 1, sy = m.y * eagle_ct - m.z * eagle_st, sz = m.y * eagle_st + m.z * eagle_ct;
    v.w = r > PH * .6f ? 0 : expf(-sq(r / (PH * .21f))) * (.15f + .75f * sat((m.x * dx + sy * dy) / r * .7f + sz * .55f));
    return v;
}
// Overlapping body feathers as a pattern: rows of round tips, each row shifted by half a feather.
static float eagle_scale(float a, float b) {
    float row = floorf(a), f = a - row, c = b + .5f * ((int)row & 1), g = c - floorf(c) - .5f, e = f + 1.5f * g * g;
    return .78f + .42f * step3(.45f, .85f, e) - .50f * step3(.88f, 1.0f, e) + .22f * (lattice((int)row, (int)floorf(c)) - .5f);
}
static void eagle_ink(float t, float s, float l, float w, float *o) {
    float r, g, b, a0, k = 1, as = fabsf(s);
    switch (eagle_m.mat) {
    case EAGLE_REMEX: // primary: slightly pale shaft, darker trailing vane and tip
        k = (.92f + .16f * eagle_m.seed) * (1 - .36f * step3(.30f, -.75f, s)) * (1 - .12f * step3(.55f, 1, t)) + .16f * step3(.70f, .95f, s);
        r = .190f, g = .140f, b = .104f;
        break;
    case EAGLE_WING: { // t is the place on the chord, s counts flight feathers from the tip
        int n = 0;
        while (n < 4 && t > eagle_rows[n + 1])
            n++;
        float f = (t - eagle_rows[n]) / (eagle_rows[n + 1] - eagle_rows[n]), c = s / (n < 4 ? 1.5f : 1) + .5f * (n & 1), q = floorf(c), d = c - q - .5f, pale;
        float one = lattice((int)q + 40 * n, n * 7 + 3) - .5f;
        if (n < 4) // roof tiles: round, worn tips over the shadow they cast on the next row
            pale = step3(.50f, .80f, f + 1.1f * d * d), k = .92f + .22f * one - .34f * step3(.30f, 0, f) * (n > 0);
        else
            pale = .35f * step3(.80f, 1, f), k = (.80f + .16f * one) * (1 - .36f * step3(.45f, 0, f)) * (1 - .30f * step3(.28f, .5f, fabsf(d)));
        r = mixf(.186f, .340f, pale), g = mixf(.130f, .258f, pale), b = mixf(.089f, .182f, pale);
        break;
    }
    case EAGLE_COVERT: // scapulars
        k = (.84f + .2f * eagle_m.seed) * (.70f + .30f * step3(0, .4f, t));
        a0 = step3(.72f, .92f, t + .16f * s * s), r = mixf(.186f, .320f, a0), g = mixf(.130f, .243f, a0), b = mixf(.089f, .172f, a0);
        break;
    case EAGLE_TAIL:
        k = (.88f + .16f * eagle_m.seed) * (1 - .62f * step3(.62f, .95f, as)) * (.55f + .45f * step3(eagle_m.cover - .05f, eagle_m.cover + .2f, t)) - .16f * step3(.12f, .03f, as);
        r = .80f, g = .82f, b = .87f;
        break;
    case EAGLE_TCOV:
        k = (.84f + .2f * eagle_m.seed) * (1 - .40f * step3(.6f, 1, as)) + .10f * step3(.8f, .95f, t);
        r = .80f, g = .81f, b = .85f;
        break;
    case EAGLE_BODY: { // t is x in the body, s the way around in half turns, 0 on the back
        float white = step3(.056f, .068f, t + .010f * sinf(s * 34) + .006f * sinf(s * 71 + 2)), tail = step3(-.108f, -.122f, t + .006f * sinf(s * 40));
        k = eagle_scale(-t * 58, s * 7.5f);
        white = fmaxf(white, tail), k = mixf(k, .86f + .16f * sinf(s * 60 + sinf(t * 260)), white);
        r = mixf(.200f, .80f, white), g = mixf(.140f, .80f, white), b = mixf(.096f, .83f, white);
        break;
    }
    case EAGLE_HEAD: { // t along the head
        float bill = step3(.0200f, .0212f, t), lore = expf(-sq((t - .0165f) / .0035f)) * step3(.12f, .25f, as) * step3(.62f, .5f, as);
        k = mixf(.90f + .13f * sinf(s * 44 + 3 * sinf(t * 300)), 1, bill) * (1 - .30f * lore);
        k *= 1 - .55f * bill * expf(-sq((as - .66f) / .05f)) * step3(.046f, .036f, t); // gape
        k *= 1 - .45f * bill * expf(-sq((t - .0245f) / .0016f));                        // edge of the cere
        r = mixf(.80f, 1.0f, bill), g = mixf(.80f, .66f, bill), b = mixf(.83f, .12f, bill);
        break;
    }
    case EAGLE_LEG: r = 1.05f, g = .72f, b = .14f, k = .82f + .22f * sinf(t * 40); break;
    case EAGLE_IRIS: r = 1.05f, g = .80f, b = .20f, l = fmaxf(l, .9f); break;
    case EAGLE_DARK: r = .10f, g = .08f, b = .09f; break;
    default: r = .16f, g = .15f, b = .17f; break;
    }
    if (k < .06f)
        k = .06f;
    // Cool moon, warm lamp.
    o[1] = r * k * (l * .95f + w * .72f), o[2] = g * k * (l * 1.0f + w * .61f), o[3] = b * k * (l * 1.14f + w * .48f), o[4] = eagle_m.way;
}
static void eagle_tri(const eagle_vert *a, const eagle_vert *b, const eagle_vert *c) {
    const float kx = 2.f / CW, ky = 3.f / CH;
    float ax = a->x * kx, ay = a->y * ky, bx = b->x * kx, by = b->y * ky, cx = c->x * kx, cy = c->y * ky;
    float area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    if (fabsf(area) < 1e-4f)
        return;
    int w = GW * 2, h = GH * 3;
    int x0 = (int)ceilf(fminf(w, fmaxf(0, fminf(ax, fminf(bx, cx)) - .5f))), x1 = (int)floorf(fminf(w - 1, fmaxf(-1, fmaxf(ax, fmaxf(bx, cx)) - .5f)));
    int y0 = (int)ceilf(fminf(h, fmaxf(0, fminf(ay, fminf(by, cy)) - .5f))), y1 = (int)floorf(fminf(h - 1, fmaxf(-1, fmaxf(ay, fmaxf(by, cy)) - .5f)));
    float in = 1 / area;
    for (int y = y0; y <= y1; y++)
        for (int x = x0; x <= x1; x++) {
            float px = x + .5f, py = y + .5f, v = ((px - ax) * (cy - ay) - (py - ay) * (cx - ax)) * in, q = ((bx - ax) * (py - ay) - (by - ay) * (px - ax)) * in, u = 1 - v - q;
            if (u < -1e-3f || v < -1e-3f || q < -1e-3f)
                continue;
            float z = u * a->z + v * b->z + q * c->z, *o = eagle_px + (y * w + x) * 5;
            if (o[0] >= z)
                continue;
            o[0] = z;
            eagle_ink(u * a->t + v * b->t + q * c->t, u * a->s + v * b->s + q * c->s, u * a->l + v * b->l + q * c->l, u * a->w + v * b->w + q * c->w, o);
        }
}
static float eagle_vane(float t, float slot) { // half width along a feather; slotted fingers are cut narrow
    float w = mixf(1, .56f, slot * step3(.50f, .70f, t)) * (.62f + .38f * step3(0, .2f, t));
    return t > .84f ? w * sqrtf(fmaxf(0, 1 - sq((t - .84f) / .16f))) : w;
}
// One feather: a bent strip. `up` bends it along the normal, `back` towards its trailing side.
static void eagle_feather(V3 p, V3 d, V3 n, float len, float wide, float up, float back, float slot, int seg) {
    n = eagle_unit(add3(n, d, -eagle_dot(n, d)));
    V3 w = eagle_x(d, n);
    eagle_vert l0 = {0}, r0 = {0};
    for (int k = 0; k <= seg; k++) {
        float t = 1 - powf(1 - k / (float)seg, 1.35f), v = eagle_vane(t, slot) * wide * .5f;
        V3 c = add3(add3(add3(p, d, len * t), n, up * len * t * t), w, -back * len * t * t);
        V3 m = add3(n, d, -2 * up * t);
        eagle_vert l = eagle_out(add3(c, w, -v), add3(m, w, -.22f), t, -1), r = eagle_out(add3(c, w, v), add3(m, w, .22f), t, 1);
        if (k) {
            float dx = l.x + r.x - l0.x - r0.x, dy = l.y + r.y - l0.y - r0.y, steep = fabsf(dy) / (fabsf(dx) + 1e-3f);
            eagle_m.way = steep < .60f ? 1 : steep > 3.7f ? 3 : dx * dy > 0 ? 2 : 4;
            eagle_tri(&l0, &r0, &l), eagle_tri(&r0, &r, &l);
        }
        l0 = l, r0 = r;
    }
    eagle_m.way = 0;
}
// Skin over rings of points.
static void eagle_skin(V3 (*p)[EAGLE_RING], const V3 *c, const float *t, int n) {
    static eagle_vert v[40][EAGLE_RING + 1];
    for (int i = 0; i < n; i++)
        for (int k = 0; k <= EAGLE_RING; k++) {
            int q = k % EAGLE_RING;
            V3 a = add3(p[i][(q + 1) % EAGLE_RING], p[i][(q + EAGLE_RING - 1) % EAGLE_RING], -1), b = add3(p[MIN(n - 1, i + 1)][q], p[MAX(0, i - 1)][q], -1), m = eagle_unit(eagle_x(a, b));
            if (eagle_dot(m, m) < .5f)
                m = eagle_unit(add3(c[n - 1], c[0], -1));
            else if (eagle_dot(m, add3(p[i][q], c[i], -1)) < 0)
                m = add3((V3){0}, m, -1);
            float s = k * 2.f / EAGLE_RING;
            v[i][k] = eagle_out(p[i][q], m, t[i], s > 1 ? s - 2 : s);
        }
    for (int i = 0; i + 1 < n; i++)
        for (int k = 0; k < EAGLE_RING; k++) {
            eagle_vert a = v[i][k], b = v[i][k + 1], d = v[i + 1][k], e = v[i + 1][k + 1];
            if (b.s < a.s) // the seam under the belly
                a.s = d.s = -1;
            eagle_tri(&a, &b, &d), eagle_tri(&b, &e, &d);
        }
}
static void eagle_limb(V3 a, V3 b, float r0, float r1, int mat) {
    V3 d = eagle_unit(add3(b, a, -1)), u = eagle_unit(eagle_x(d, (V3){.1f, .9f, .3f})), w = eagle_x(d, u), p[5][EAGLE_RING], c[5];
    float t[5];
    for (int i = 0; i < 5; i++) { // the last ring closes the end
        float q = fminf(1, i / 3.f), r = i < 4 ? mixf(r0, r1, q) : 0;
        c[i] = eagle_mix(a, b, q), t[i] = mat == EAGLE_BODY ? -.03f - .06f * q : q;
        for (int k = 0; k < EAGLE_RING; k++)
            p[i][k] = add3(add3(c[i], u, r * cosf(k * tau / EAGLE_RING)), w, r * sinf(k * tau / EAGLE_RING));
    }
    eagle_m.mat = mat;
    eagle_skin(p, c, t, 5);
}
static V3 eagle_dir(float az, float el) { return (V3){sinf(az), cosf(az) * cosf(el), cosf(az) * sinf(el)}; }
// Feather direction and normal on a wing that is raised by `el` and turned nose-up by `twist`.
static V3 eagle_aim(float az, float el, float twist, V3 *n) {
    V3 d = eagle_dir(az, el);
    d.z += d.x * twist, *n = (V3){-twist, -sinf(el), cosf(el)};
    return eagle_unit(d);
}
// How far a primary (0 = outermost) bends up under load.
static float eagle_curl(float k, float load, float rise, float calm, float fold) {
    float outer = 1 - k / 9;
    return ((.07f + .20f * outer) * (calm * .85f + .15f) + .24f * load * (.3f + outer) - .08f * rise) * (1 - .5f * fold);
}
static void eagle_wing(int side) {
    float amp = eagle_s.beat, ph = eagle_s.phase, rise = sat(-sinf(ph)) * amp, load = sinf(ph) * amp, calm = 1 - amp;
    // Small corrections of a soaring bird, different on both sides.
    float fix = calm * (.05f * sinf(lg_time * .83f + side * 1.9f) + .035f * sinf(lg_time * 1.71f + side));
    float fold = sat(eagle_s.fold + .15f * rise + .06f * fix), flare = eagle_s.brake;
    float e1 = .08f + .3f * fix + amp * (.01f + .36f * cosf(ph)) + .04f * flare, e2 = e1 - .05f + amp * .17f * cosf(ph - .6f) - .12f * fold, e3 = e2 - .02f + .5f * fix + amp * .24f * cosf(ph - 1.1f);
    float a1 = mixf(-.36f, -.95f, fold) + .10f * flare, a2 = mixf(.34f, .92f, fold) + .06f * flare, a3 = mixf(-.10f, -.98f, fold) + .08f * flare;
    eagle_m.mir = side;
    V3 S = {.042f, .036f, .014f}, E = add3(S, eagle_dir(a1, e1), .092f), W = add3(E, eagle_dir(a2, e2), .112f), H = add3(W, eagle_dir(a3, e3), .074f), d, n;
    float twist = .10f - .20f * load + .16f * flare; // angle of the chord: front edge up
    // Flight feathers: P10 to P1, then S1 to S14 on the forearm and up to the shoulder.
    V3 base[24];
    float az[24], el[24];
    for (int k = 0; k < 24; k++) {
        float q;
        if (k < 10)
            q = k / 9.f, base[k] = eagle_mix(H, W, q), az[k] = a3 + mixf(mixf(.16f, -.16f, fold), mixf(-1.18f, -.42f, fold), powf(q, .92f)), el[k] = mixf(e3, (e2 + e3) * .5f, q);
        else
            q = (k - 9.3f) / 14, base[k] = q < .56f ? eagle_mix(W, E, q / .56f) : eagle_mix(E, S, (q - .56f) / .50f), az[k] = mixf(mixf(-1.34f, -1.42f, fold), -1.63f, sqrtf(q)), el[k] = q < .56f ? mixf((e2 + e3) * .5f, (e1 + e2) * .5f, q / .56f) : e1;
    }
    // The front edge: tendon from shoulder to wrist, then the hand; rounded at the wrist.
    V3 A = add3(S, (V3){.016f, .002f, -.004f}, 1), B = add3(W, (V3){.013f, 0, -.003f}, 1), D = add3(H, (V3){.004f, 0, -.002f}, 1);
    static V3 g[EAGLE_COLS][EAGLE_CHORD], nn[EAGLE_COLS];
    for (int j = 0; j < EAGLE_COLS; j++) {
        float q = j * .5f, inner = sat((q - 9) / 14);
        int i = MIN((int)q, 22);
        V3 front = {0}, bone = eagle_mix(base[i], base[i + 1], q - i);
        for (int o = -1; o <= 1; o++) {
            float u = fminf(23, fmaxf(0, q + o * 2.2f * sat(q * .5f) * sat((23 - q) * .5f)));
            front = add3(front, u < 9 ? eagle_mix(D, B, u / 9) : eagle_mix(B, A, (u - 9) / 14), o ? .27f : .46f);
        }
        d = eagle_aim(mixf(az[i], az[i + 1], q - i), mixf(el[i], el[i + 1], q - i), twist, &n);
        nn[j] = n;
        float L, reach = 1, bend, thick = mixf(.010f, .021f, sqrtf(inner));
        if (q < 9)
            L = mixf(eagle_prim[9 - i], eagle_prim[MAX(0, 8 - i)], q - i), reach = mixf(.36f, .96f, sq(q / 9)), bend = eagle_curl(q, load, rise, calm, fold);
        else
            L = mixf(.110f, .100f, sq(inner)) * (j & 1 ? .955f : 1), bend = eagle_curl(9, load, rise, calm, fold);
        for (int c = 0; c < EAGLE_CHORD; c++) { // closer together at the front, where the wing is round
            float u = c / (EAGLE_CHORD - 1.f), a = u * (.45f + .55f * u);
            V3 back = add3(add3(bone, d, L * reach * a), n, bend * L * sq(reach * a));
            g[j][c] = add3(eagle_mix(front, back, step3(0, .45f, a)), n, .0025f + thick * 2.6f * sqrtf(a) * (1 - a));
        }
    }
    static eagle_vert v[EAGLE_COLS][EAGLE_CHORD];
    eagle_m.mat = EAGLE_WING;
    for (int j = 0; j < EAGLE_COLS; j++)
        for (int c = 0; c < EAGLE_CHORD; c++) {
            float u = c / (EAGLE_CHORD - 1.f);
            V3 m = eagle_unit(eagle_x(add3(g[MIN(j + 2, EAGLE_COLS - 1)][c], g[MAX(j - 2, 0)][c], -1), add3(g[j][MIN(c + 1, EAGLE_CHORD - 1)], g[j][MAX(c - 1, 0)], -1)));
            if (eagle_dot(m, nn[j]) < 0)
                m = add3((V3){0}, m, -1);
            v[j][c] = eagle_out(g[j][c], m, u * (.45f + .55f * u), j * .5f);
        }
    for (int j = 0; j + 1 < EAGLE_COLS; j++)
        for (int c = 0; c + 1 < EAGLE_CHORD; c++)
            eagle_tri(&v[j][c], &v[j + 1][c], &v[j][c + 1]), eagle_tri(&v[j + 1][c], &v[j + 1][c + 1], &v[j][c + 1]);
    for (int r = 0; r < 3; r++) // scapulars close the gap between back and wing
        for (int k = 0; k < 6; k++) {
            float q = k / 5.f;
            V3 p = {mixf(.048f, -.045f, q), mixf(.030f, .020f, r / 2.f) + .012f * (1 - q), .030f + .006f * r - .0006f * k};
            d = eagle_unit((V3){-1, .30f - .10f * r - .12f * q, -.10f});
            eagle_m.mat = EAGLE_COVERT, eagle_m.seed = rand1(k * 41 + r * 13 + 900);
            eagle_feather(p, d, (V3){0, .35f - .1f * r, 1}, .058f, .027f, -.06f, 0, 0, 4);
        }
    for (int k = 0; k < 10; k++) { // primaries, each a little over its outer neighbour
        d = eagle_aim(az[k], el[k], twist, &n);
        eagle_m.mat = EAGLE_REMEX, eagle_m.seed = rand1(k * 77 + 5);
        eagle_feather(add3(base[k], n, k * .00022f), d, n, eagle_prim[9 - k], .0350f, eagle_curl(k, load, rise, calm, fold), .05f, k < 6 ? 1 - .05f * k : 0, 10);
    }
}
static void eagle_bird(void) {
    static V3 p[40][EAGLE_RING], c[40];
    static float t[40];
    float a = eagle_s.a, b = eagle_s.bank, q = eagle_s.pitch;
    eagle_F = (V3){cosf(a) * cosf(q), sinf(a) * cosf(q), sinf(q)};
    V3 R0 = {-sinf(a), cosf(a), 0}, U0 = {-cosf(a) * sinf(q), -sinf(a) * sinf(q), cosf(q)};
    eagle_R = add3(add3((V3){0}, R0, cosf(b)), U0, -sinf(b)), eagle_U = add3(add3((V3){0}, U0, cosf(b)), R0, sinf(b));
    eagle_m.mir = 1, eagle_m.seed = .5f;
    // Head: it leads every turn and stays nearly level while the body rolls.
    V3 hx = {cosf(eagle_s.hy) * cosf(eagle_s.hp), sinf(eagle_s.hy) * cosf(eagle_s.hp), sinf(eagle_s.hp)}, hz = {0, -sinf(b * .75f), cosf(b * .75f)};
    hz = eagle_unit(add3(hz, hx, -eagle_dot(hz, hx)));
    V3 hy = eagle_x(hz, hx), root = {.092f, 0, .007f}, head = add3(add3(root, (V3){.024f, 0, .004f}, 1), hx, .024f), nape = add3(head, hx, -.034f);
    int n = 0;
    for (int i = 0; i < 15; i++, n++) { // trunk
        float f = i * .5f, o[4];
        int k = MIN(6, (int)f);
        f -= k;
        for (int j = 0; j < 4; j++) {
            float s0 = eagle_trunk[MAX(0, k - 1)][j], s1 = eagle_trunk[k][j], s2 = eagle_trunk[k + 1][j], s3 = eagle_trunk[MIN(7, k + 2)][j];
            o[j] = s1 + .5f * f * (s2 - s0 + f * (2 * s0 - 5 * s1 + 4 * s2 - s3 + f * (3 * (s1 - s2) + s3 - s0)));
        }
        c[n] = (V3){o[0], 0, o[3]}, t[n] = o[0];
        for (int e = 0; e < EAGLE_RING; e++) {
            float w = e * tau / EAGLE_RING;
            p[n][e] = (V3){o[0], sinf(w) * o[1], o[3] + cosf(w) * o[2]};
        }
    }
    for (int i = 1; i <= 5; i++, n++) { // neck, bending towards the head
        float f = i / 5.f, r = mixf(.030f, .0265f, f);
        V3 mid = {.108f, 0, .010f}, y1 = eagle_unit(eagle_mix((V3){0, 1, 0}, hy, f)), z1 = eagle_unit(eagle_mix((V3){0, 0, 1}, hz, f));
        c[n] = add3(add3(add3((V3){0}, root, sq(1 - f)), mid, 2 * f * (1 - f)), nape, f * f), t[n] = .092f + .03f * f;
        for (int k = 0; k < EAGLE_RING; k++) {
            float w = k * tau / EAGLE_RING;
            p[n][k] = add3(add3(c[n], y1, r * sinf(w)), z1, r * cosf(w));
        }
    }
    eagle_m.mat = EAGLE_BODY;
    eagle_skin(p, c, t, n);
    for (n = 0; n < 12; n++) {
        const float *o = eagle_skull[n], big = 1.17f; // a touch larger than life, or the face is lost
        c[n] = add3(add3(head, hx, o[0] * big), hz, (o[2] + o[3]) * .5f * big), t[n] = o[0];
        for (int k = 0; k < EAGLE_RING; k++) {
            float w = k * tau / EAGLE_RING;
            p[n][k] = add3(add3(c[n], hy, o[1] * big * sinf(w)), hz, (o[2] - o[3]) * .5f * big * cosf(w));
        }
    }
    eagle_m.mat = EAGLE_HEAD;
    eagle_skin(p, c, t, n);
    for (int s = -1; s <= 1; s += 2) { // eyes under a hard brow
        V3 e = add3(add3(add3(head, hx, -.0005f), hy, .0225f * s), hz, .0190f), m = eagle_unit(add3(add3((V3){0}, hy, .78f * s), hz, .62f)), w = eagle_world(m);
        eagle_vert *look = eagle_eye + (s > 0);
        *look = eagle_out(add3(e, m, .004f), m, 0, 0);
        look->l = w.y * eagle_st + w.z * eagle_ct;
        if (look->l < .08f)
            continue;
        eagle_limb(add3(add3(add3(e, m, .001f), hx, -.0110f), hz, .0075f), add3(add3(add3(e, m, .001f), hx, .0140f), hz, .0040f), .0030f, .0045f, EAGLE_DARK);
        eagle_limb(add3(e, m, -.004f), add3(e, m, .0012f), .0100f, .0090f, EAGLE_DARK);
        eagle_limb(add3(e, m, -.003f), add3(e, m, .0026f), .0066f, .0060f, EAGLE_IRIS);
        eagle_limb(add3(e, m, .001f), add3(e, m, .0036f), .0030f, .0028f, EAGLE_DARK);
    }
    // Tail: twelve broad feathers, the middle pair on top, fanned and twisted as a rudder.
    float ct = cosf(eagle_s.twist), st = sinf(eagle_s.twist), dip = -.05f - .30f * eagle_s.brake;
    for (int r = 0; r < 2; r++)
        for (int k = r ? 8 : 11; k >= 0; k--) {
            float u = r ? (k - 4) / 4.f : (k - 5.5f) / 5.5f, au = fabsf(u), g = u * eagle_s.fan * (r ? .75f : 1);
            V3 o = {-.128f - .012f * au * !r, u * (r ? .017f : .014f), (r ? .015f : .006f) - .004f * au}, d = eagle_unit((V3){-cosf(g), sinf(g) * ct - dip * st, sinf(g) * st + dip * ct});
            eagle_m.mat = r ? EAGLE_TCOV : EAGLE_TAIL, eagle_m.seed = rand1(k * 19 + r * 7 + 60), eagle_m.cover = .32f;
            eagle_feather((V3){o.x, o.y * ct - o.z * st, o.y * st + o.z * ct}, d, (V3){0, .25f * u * ct - st, .25f * u * st + ct}, r ? .056f : .148f - .012f * au, r ? .020f : .0315f, .03f + .10f * eagle_s.brake, 0, 0, r ? 4 : 7);
        }
    // Legs: tucked under the tail, swung forward to strike.
    float dv = eagle_s.dive, grab = dv < 0 ? 0 : step3(.46f, .78f, dv) * (1 - step3(1.20f, 1.70f, dv)), shut = dv < 0 ? 0 : step3(.90f, 1.0f, dv);
    for (int s = -1; s <= 1; s += 2) {
        float th = mixf(3.02f, .30f, grab), rr = mixf(.088f, .150f, grab);
        V3 hip = {-.040f + .03f * grab, .018f * s, -.024f}, knee = add3(hip, (V3){cosf(th) * .4f, 0, -sinf(th) * .55f - .1f}, rr), foot = {hip.x + rr * cosf(th), mixf(.014f, .034f, grab) * s, hip.z - rr * sinf(th)};
        eagle_limb(hip, knee, .019f, .010f, EAGLE_BODY), eagle_limb(knee, foot, .0075f, .0065f, EAGLE_LEG);
        for (int k = 0; k < 4; k++) {
            float g = k == 3 ? 3.14f : (k - 1) * .55f, open = mixf(.35f, 1, grab) * (1 - .55f * shut * grab);
            V3 way = eagle_unit(grab > .02f ? (V3){cosf(g) * .8f, sinf(g) * open, -.35f + .5f * shut} : (V3){-1, sinf(g) * .3f, -.05f});
            V3 toe = add3(foot, way, .030f), tip = add3(add3(toe, way, .010f), (V3){0, 0, -1}, .014f);
            eagle_limb(foot, toe, .0060f, .0050f, EAGLE_LEG), eagle_limb(toe, tip, .0042f, .0010f, EAGLE_CLAW);
        }
    }
    eagle_wing(1), eagle_wing(-1);
}
// ---- ground
static float eagle_noise(float x, float y, int px, int py) { // gradient noise, repeats after px, py
    int i = floorf(x), j = floorf(y);
    float u = x - i, v = y - j, e[4];
    for (int k = 0; k < 4; k++) {
        float a = lattice((((i + (k & 1)) % px) + px) % px, (((j + (k >> 1)) % py) + py) % py) * tau;
        e[k] = cosf(a) * (u - (k & 1)) + sinf(a) * (v - (k >> 1));
    }
    u = u * u * u * (u * (u * 6 - 15) + 10), v = v * v * v * (v * (v * 6 - 15) + 10);
    return mixf(mixf(e[0], e[1], u), mixf(e[2], e[3], u), v);
}
static void eagle_ground(void) { // per texel: thickness of the cloud, moonlight on it
    float *h = malloc(EAGLE_TW * EAGLE_TH * sizeof *h);
    eagle_land = malloc(EAGLE_TW * EAGLE_TH * 2 * sizeof *h);
    if (!h || !eagle_land)
        exit(1);
    for (int j = 0, k = 0; j < EAGLE_TH; j++)
        for (int i = 0; i < EAGLE_TW; i++, k++) {
            float x = i * 5.f / EAGLE_TW, y = j * 4.f / EAGLE_TH, a = 1, c = 0;
            for (int o = 0, f = 1; o < 4; o++, f *= 2, a *= .40f)
                c += a * eagle_noise(x * f + o * 1.7f, y * f + o * 2.9f, 5 * f, 4 * f);
            h[k] = c;
        }
    for (int j = 0, k = 0; j < EAGLE_TH; j++)
        for (int i = 0; i < EAGLE_TW; i++, k++) { // moon from the upper right
            int e = j * EAGLE_TW + (i + 3) % EAGLE_TW, w = j * EAGLE_TW + (i + EAGLE_TW - 3) % EAGLE_TW, n = (j + EAGLE_TH - 2) % EAGLE_TH * EAGLE_TW + i, z = (j + 2) % EAGLE_TH * EAGLE_TW + i;
            eagle_land[k * 2] = h[k], eagle_land[k * 2 + 1] = sat(.45f - (h[e] - h[w]) * 1.5f + (h[z] - h[n]) * 1.2f);
        }
    free(h);
}
static void eagle_look(float x, float y, float *o) {
    x -= floorf(x / EAGLE_TW) * EAGLE_TW, y -= floorf(y / EAGLE_TH) * EAGLE_TH;
    int i = MIN((int)x, EAGLE_TW - 1), j = MIN((int)y, EAGLE_TH - 1), i1 = (i + 1) % EAGLE_TW, j1 = (j + 1) % EAGLE_TH;
    float u = x - i, v = y - j;
    const float *a = eagle_land + (j * EAGLE_TW + i) * 2, *b = eagle_land + (j * EAGLE_TW + i1) * 2, *c = eagle_land + (j1 * EAGLE_TW + i) * 2, *d = eagle_land + (j1 * EAGLE_TW + i1) * 2;
    for (int k = 0; k < 2; k++)
        o[k] = (a[k] * (1 - u) + b[k] * u) * (1 - v) + (c[k] * (1 - u) + d[k] * u) * v;
}
// ---- flight
static float eagle_to(float dt, float rate) { return 1 - expf(-dt * rate); }
static void eagle_fly(float dt) {
    float S = eagle_S, ax = mx, ay = (my - PH * .5f) / eagle_ct;
    // The middle of the circle leaves room for the wings, less so if the pointer itself goes to the edge.
    float ex = step3(.30f, .46f, fabsf(mx / PW - .5f)), ey = step3(.30f, .46f, fabsf(my / PH - .5f));
    float ix = fminf(S * mixf(.60f, .24f, ex), PW * .5f), iy = fminf(S * mixf(.54f, .28f, ey), PH * .5f) / eagle_ct, top = PH * .5f / eagle_ct;
    float gx = fminf(fmaxf(ax, ix), PW - ix), gy = fminf(fmaxf(ay, iy - top), top - iy), R = S * (.18f - .07f * sat(hypotf(gx - ax, gy - ay) / (S * .2f)));
    eagle_s.eager = fmaxf(0, eagle_s.eager - dt);
    float reach = hypotf(ax - eagle_s.x, ay - eagle_s.y) / S;
    if (eagle_s.eager > 0 && eagle_s.eager < 2.85f && energy < .3f && eagle_s.dive < 0 && reach < .75f)
        eagle_s.dive = eagle_s.eager = 0;
    bool hunt = eagle_s.dive >= 0 && eagle_s.dive < 1.05f;
    float dx = gx - eagle_s.x, dy = gy - eagle_s.y, d = hypotf(dx, dy), be = atan2f(dy, dx), wind = LG_PI * .5f - atanf(2.0f * (d - R) / R);
    float e1 = eagle_wrap(be + wind - eagle_s.a), e2 = eagle_wrap(be - wind - eagle_s.a);
    if (d > R * 1.35f && (eagle_s.side > 0 ? fabsf(e2) + .35f < fabsf(e1) : fabsf(e1) + .35f < fabsf(e2)))
        eagle_s.side = -eagle_s.side;
    float err = eagle_s.side > 0 ? e1 : e2, far = sat((d - R * 1.2f) / (S * .5f)), slow = S * .105f, most = 1.0f + 2.1f * far;
    float want = fmaxf(slow, fminf((d - R) * 2.6f, S * 1.45f)) * mixf(1, .30f + .70f * sat(cosf(err)), far);
    if (hunt) {
        float hx = ax - eagle_s.x, hy = ay - eagle_s.y, hd = hypotf(hx, hy);
        if (hd > S * .06f)
            err = eagle_wrap(atan2f(hy, hx) - eagle_s.a);
        most = 4.4f * sat(hd / (S * .12f)), want = fminf(fmaxf(hd - S * .10f, S * .02f) / fmaxf(.92f - eagle_s.dive, .14f), S * 1.7f) * (.12f + .88f * sat(cosf(err)));
    } else if (eagle_s.dive >= 0)
        want = fmaxf(want, S * .30f);
    float om = fmaxf(-most, fminf(most, err * 3.4f));
    eagle_s.om += (om - eagle_s.om) * eagle_to(dt, 8);
    eagle_s.a = eagle_wrap(eagle_s.a + eagle_s.om * dt);
    float effort = sat((want - eagle_s.v) / (S * .42f) - .06f), brake = sat((eagle_s.v - want) / (S * .40f) - .10f);
    eagle_s.v += (want - eagle_s.v) * eagle_to(dt, want > eagle_s.v ? 3.4f : 4.2f);
    eagle_s.x += cosf(eagle_s.a) * eagle_s.v * dt, eagle_s.y += sinf(eagle_s.a) * eagle_s.v * dt;
    // Roll into the turn; less when that would turn the back away from the camera.
    float bank = .62f * tanhf(eagle_s.om / .95f);
    float away = -bank * cosf(eagle_s.a);
    if (away > .16f)
        bank *= .16f / away;
    float dv = eagle_s.dive, stoop = dv < 0 ? 0 : step3(0, .20f, dv) * (1 - step3(.58f, .80f, dv)), flare = dv < 0 ? 0 : step3(.64f, .86f, dv) * (1 - step3(1.05f, 1.35f, dv)), climb = dv < 0 ? 0 : step3(1.02f, 1.16f, dv) * (1 - step3(1.8f, 2.2f, dv));
    bank *= 1 - .65f * flare;
    eagle_s.bank += (bank - eagle_s.bank) * eagle_to(dt, 5.5f);
    effort = fmaxf(effort * (1 - stoop) * (1 - flare), climb), brake = fmaxf(brake * .8f, flare);
    eagle_s.beat += (effort - eagle_s.beat) * eagle_to(dt, effort > eagle_s.beat ? 7 : 2.6f);
    if (eagle_s.beat > .02f)
        eagle_s.phase = fmodf(eagle_s.phase + dt * tau * (1.55f + .5f * eagle_s.beat), tau); // about two beats a second
    else
        eagle_s.phase = .5f * LG_PI; // level, ready for the next down stroke
    float fast = sat(eagle_s.v / (S * 1.3f));
    eagle_s.fold += (fmaxf(.85f * stoop, .05f * fast) - eagle_s.fold) * eagle_to(dt, 11);
    eagle_s.brake += (brake - eagle_s.brake) * eagle_to(dt, 9);
    eagle_s.fan += (.40f + .42f * eagle_s.brake - .20f * fast - .26f * stoop + .10f * sat(fabsf(eagle_s.om)) + .02f * sinf(lg_time * 1.1f) - eagle_s.fan) * eagle_to(dt, 7);
    eagle_s.twist += (.42f * tanhf(err * 1.1f) + .05f * sinf(lg_time * .9f) - eagle_s.twist) * eagle_to(dt, 6);
    eagle_s.pitch += (.05f - .34f * stoop + .58f * flare + .16f * climb + .12f * brake * (1 - flare) - eagle_s.pitch) * eagle_to(dt, 9);
    eagle_s.alt += (-stoop - .8f * flare + .35f * climb - eagle_s.alt) * eagle_to(dt, 5);
    // The head turns first.
    float bx = eagle_s.x + cosf(eagle_s.a) * S * .115f, by = eagle_s.y + sinf(eagle_s.a) * S * .115f, look = eagle_wrap(atan2f(ay - by, ax - bx) - eagle_s.a), near = hypotf(ax - bx, ay - by) / S;
    if (fabsf(look) > 2.2f && look * eagle_s.hy < 0) // behind: do not swing from shoulder to shoulder
        look = -look;
    look = fmaxf(-1.95f, fminf(1.95f, look)) * sat(near * 14);
    float turn = (look - eagle_s.hy) * eagle_to(dt, 13), cap = dt * 9;
    eagle_s.hy += fmaxf(-cap, fminf(cap, turn));
    eagle_s.hp += (-.12f - .38f * expf(-sq(near * 4)) - eagle_s.pitch * .7f - eagle_s.hp) * eagle_to(dt, 8);
    if (eagle_s.dive >= .40f && eagle_s.dive < .46f && reach > .36f) // still falling: the talons wait
        eagle_s.dive += dt * .08f;
    else if (eagle_s.dive >= 0 && (eagle_s.dive += dt) > 2.3f)
        eagle_s.dive = -1;
    // The ground slides by under the bird, much slower than the bird crosses the screen.
    float glide = (S * .010f + eagle_s.v * .035f) * dt;
    eagle_hx += cosf(eagle_s.a) * glide, eagle_hy += sinf(eagle_s.a) * glide * eagle_ct;
}
static void eagle(bool first) {
    float dt = lg_clock(first);
    if (first) {
        eagle_ct = cosf(eagle_tilt), eagle_st = sinf(eagle_tilt);
        free(eagle_px);
        if (!(eagle_px = malloc((size_t)GW * GH * 6 * 5 * sizeof *eagle_px)))
            exit(1);
        if (!eagle_land)
            eagle_ground();
        for (int k = 0; k < (int)sizeof eagle_set - 1; k++)
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[eagle_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                eagle_gl[k][z] = sum / (16 * 255.f);
            }
        memset(&eagle_s, 0, sizeof eagle_s);
        eagle_S = fminf(PW * .66f, PH * .76f);
        eagle_s.dive = -1, eagle_s.side = 1, eagle_s.phase = .5f * LG_PI, eagle_s.fan = .42f, eagle_s.v = eagle_S * .105f, eagle_s.bank = .30f, eagle_s.om = .5f;
        eagle_s.a = -1.05f, eagle_s.hy = .9f;
        eagle_s.x = mx - eagle_S * .17f, eagle_s.y = (my - PH * .5f) / eagle_ct + eagle_S * .10f;
        eagle_hx = 60, eagle_hy = 40;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++)
                field[7][k] = .45f + .80f * expf(-1.5f * (sq(((i + .5f) * CW - PW * .80f) / PH) + sq(((j + .5f) * CH) / PH - .18f)));
    }
    if (lg_flick(45, 2.6f))
        eagle_s.eager = 3; // seconds: strike once the pointer is within reach
    for (float left = dt; left > 1e-5f; left -= .02f)
        eagle_fly(fminf(left, .02f));
    for (int k = 0, n = GW * GH * 6; k < n; k++)
        eagle_px[k * 5] = -1e9f;
    float span = eagle_S;
    eagle_S = span * (1 + .09f * eagle_s.alt);
    eagle_bird();
    eagle_S = span;
    float unit = 1080.f / PH;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            const float *p = eagle_px + (j * 3 * GW * 2 + i * 2) * 5;
            float lum[6], C[3] = {0}, mean = 0, g = grain[k];
            int have = 0;
            for (int z = 0; z < 6; z++) {
                const float *o = p + (z / 2 * GW * 2 + z % 2) * 5;
                lum[z] = 0;
                if (o[0] < -1e8f)
                    continue;
                lum[z] = o[1] * .35f + o[2] * .5f + o[3] * .15f, mean += lum[z], C[0] += o[1], C[1] += o[2], C[2] += o[3], have++;
            }
            float x = (i + .5f) * CW, y = (j + .5f) * CH, r = hypotf(x - mx, y - my) / PH;
            if (have > 1) {
                float in = 1.f / have, best = 1e9f, want[6];
                int pick = 0, way = 0;
                mean *= in;
                for (int z = 0; z < 6; z++) {
                    way = MAX(way, (int)p[(z / 2 * GW * 2 + z % 2) * 5 + 4] * (lum[z] > 0));
                    want[z] = lum[z] > 0 ? fmaxf(.03f, .17f + .52f * sqrtf(mean) * (1 + 2.0f * (lum[z] / (mean + .02f) - 1)) + .06f * (g - .5f)) : 0;
                }
                for (int q = 0; q < (int)sizeof eagle_set - 1; q++) {
                    if (q == eagle_part[1])
                        q = eagle_part[MAX(1, way)];
                    if (q >= eagle_part[1] && (!way || q >= eagle_part[way + 1]))
                        break;
                    float e = q >= eagle_part[1] ? -.016f : 0;
                    for (int z = 0; z < 6; z++)
                        e += sq(want[z] - eagle_gl[q][z]);
                    if (e < best)
                        best = e, pick = q;
                }
                float up = 3.4f / (1 + .4f * mean + 1.3f * mean * mean) * in, R = C[0] * up, G = C[1] * up, B = C[2] * up;
                if (r < .06f) { // the lure still shines through the feathers
                    float core = expf(-r * r * 3200);
                    R += core, G += core * .86f, B += core * .5f;
                }
                tone(&R, &G, &B);
                cell(i, j, eagle_set[pick], R + .012f, G + .014f, B + .024f);
                continue;
            }
            float o[2];
            eagle_look((x + eagle_hx) * unit / CW, (y + eagle_hy) * unit / CH, o);
            // A quiet sea of clouds; where it thins out the dark valley shows.
            float moon = field[7][k], thick = .25f + .75f * step3(-.38f, .16f, o[0]), fog = thick * (.20f + .98f * o[1]) * moon;
            float orb = r < .5f ? expf(-r * r * 30) : 0, core = r < .06f ? expf(-r * r * 3200) : 0;
            float R = .016f + .125f * fog + orb * .14f + core, G = .028f + .200f * fog + orb * .10f + core * .86f, B = .060f + .345f * fog + orb * .04f + core * .5f;
            cell(i, j, shade(.10f + .34f * fog + orb * .20f + core, .5f + .4f * (g - .5f)), R, G, B);
        }
    // On a small screen an eye is one cell: a yellow ring in a dark socket under the brow.
    for (int k = 0; k < 2 && span < 1900; k++) {
        const eagle_vert *e = eagle_eye + k;
        int i = (int)floorf(e->x / CW), j = (int)floorf(e->y / CH), inside = 0;
        if (e->l < .35f || i < 1 || j < 1 || i >= GW - 1 || j >= GH)
            continue;
        for (int z = 0; z < 6; z++) { // whole on the head, with nothing in front
            float o = eagle_px[((j * 3 + z / 2) * GW * 2 + i * 2 + z % 2) * 5];
            inside += o > -1e8f && o < e->z + .012f;
        }
        if (inside < 6)
            continue;
        cell(i, j, span > 700 ? 'o' : '.', 1, .74f, .16f);
        for (int q = -1; q <= 1; q++)
            if (eagle_px[((j * 3 - 2) * GW * 2 + (i + q) * 2) * 5] > -1e8f)
                cell(i + q, j - 1, '=', .42f, .40f, .42f);
    }
}
#undef EAGLE_TW
#undef EAGLE_TH
#undef EAGLE_RING
#undef EAGLE_COLS
#undef EAGLE_CHORD
