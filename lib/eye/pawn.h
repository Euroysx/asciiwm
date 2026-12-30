#define TW 552
#define TH 472
#define TR 360.f
#define TX 270.f
#define TY 14.f
#define NX 40
#define EYEH .45f
#define EYEZ 3.f
#define DEEP .5f
#define TALL .182f
#define LINE .832f
typedef struct {
    V3 p, n;
    float ao;
} pawn_S;
typedef struct {
    float x[NX];
    signed char w[NX];
    int n;
} pawn_Row;
static const char pawn_set[] = " .:-=+*o$#%&8@'`,;\"~^_/\\|!()<>";
static const char pawn_even[] = " .,:;+*%$#&8@";
static float pawn_ink[sizeof pawn_set][7], pawn_ramp[sizeof pawn_even];
static unsigned char pawn_pick[256];
static float pawn_u, pawn_cx, pawn_cy, *pawn_tex, *pawn_tmp, *pawn_sum;
static pawn_Row *pawn_row;
static pawn_S *pawn_s;
static int pawn_box[4];
static float pawn_goal[2], pawn_at[2], pawn_v[2], pawn_cape, pawn_capev, pawn_lean, pawn_act, pawn_calm, pawn_was[2];
static float pawn_shift, pawn_high, pawn_mag, pawn_lx, pawn_ly, pawn_near;
static float pawn_last[2], pawn_home[2], pawn_way[2], pawn_turn[3], pawn_slow, pawn_path, pawn_wide, pawn_wait;
static bool pawn_done;

static float pawn_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 pawn_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(pawn_dot(a, a) + 1e-12f)); }
static float pawn_clamp(float x, float a) { return fmaxf(-a, fminf(a, x)); }

static float pawn_lathe(float y) {
    static const float k[][2] = {{0, .300f}, {.016f, .322f}, {.045f, .336f}, {.080f, .330f}, {.108f, .306f}, {.120f, .278f}, {.132f, .276f}, {.142f, .292f}, {.162f, .296f}, {.180f, .280f}, {.192f, .252f}, {.225f, .218f}, {.280f, .176f}, {.350f, .143f}, {.440f, .120f}, {.530f, .107f}, {.590f, .104f}, {.612f, .110f}, {.620f, .150f}, {.632f, .196f}, {.648f, .212f}, {.664f, .200f}, {.678f, .160f}, {.690f, .118f}, {.704f, .104f}};
    const int n = sizeof k / sizeof *k;
    float r = 0, b = y - .828f;
    if (y >= 0 && y < k[n - 1][0]) {
        int i = 0;
        while (i < n - 2 && k[i + 1][0] <= y)
            i++;
        r = mixf(k[i][1], k[i + 1][1], (y - k[i][0]) / (k[i + 1][0] - k[i][0]));
    }
    return fabsf(b) < .172f ? fmaxf(r, sqrtf(sq(.172f) - b * b)) : r;
}
static float pawn_solid(V3 p) {
    float y = p.y / TALL;
    if (y < 0 || y > 1)
        return .1f;
    return hypotf(p.x, p.z - DEEP) - TALL * pawn_lathe(y);
}
static void pawn_carve(void) {
    float q = EYEZ / (EYEZ - DEEP), r = .36f * TALL * q * pawn_u, foot = pawn_cy + EYEH * (q - 1) * pawn_u;
    pawn_box[0] = MAX(0, (int)((pawn_cx - r) / CW) - 1), pawn_box[2] = MIN(GW - 1, (int)((pawn_cx + r) / CW) + 1);
    pawn_box[1] = MAX(0, (int)((foot - (TALL + .02f) * q * pawn_u) / CH) - 1), pawn_box[3] = MIN(GH - 1, (int)((foot + .05f * pawn_u) / CH) + 1);
    int w = pawn_box[2] - pawn_box[0] + 1, h = pawn_box[3] - pawn_box[1] + 1;
    free(pawn_s);
    if (!(pawn_s = calloc((size_t)w * h * 24, sizeof *pawn_s)))
        exit(1);
    for (int b = 0; b < h * 6; b++)
        for (int a = 0; a < w * 4; a++) {
            float x = ((pawn_box[0] + (a + .5f) / 4) * CW - pawn_cx) / pawn_u, y = -((pawn_box[1] + (b + .5f) / 6) * CH - pawn_cy) / pawn_u, z0 = 0, z1 = 0;
            V3 p = {0};
            bool hit = false;
            for (int i = 0; i <= 70 && !hit; i++) {
                float z = DEEP + TALL * .35f * (1 - i / 35.f), f = (EYEZ - z) / EYEZ;
                p = (V3){x * f, EYEH + (y - EYEH) * f, z};
                hit = pawn_solid(p) < 0, z1 = hit ? z : z1, z0 = hit ? z0 : z;
            }
            if (!hit)
                continue;
            for (int i = 0; i < 12; i++) {
                float z = (z0 + z1) * .5f, f = (EYEZ - z) / EYEZ;
                p = (V3){x * f, EYEH + (y - EYEH) * f, z};
                if (pawn_solid(p) < 0)
                    z1 = z;
                else
                    z0 = z;
            }
            float v = p.y / TALL, e = .008f, sl = (pawn_lathe(fminf(v + e, .9995f)) - pawn_lathe(fmaxf(v - e, 0))) / (fminf(v + e, .9995f) - fmaxf(v - e, 0)), l = 1 / (hypotf(p.x, p.z - DEEP) + 1e-6f);
            V3 n = pawn_unit((V3){p.x * l, -sl, (p.z - DEEP) * l});
            float open = 0;
            for (int k = 0; k < 24; k++) {
                float c = 1 - (k + .5f) / 12, s = sqrtf(1 - c * c), t = k * 2.39996f;
                V3 d = pawn_unit(add3((V3){s * cosf(t), c, s * sinf(t)}, n, 1.02f));
                bool free1 = true;
                for (int i = 1; i <= 9 && free1; i++) {
                    V3 m = add3(add3(p, n, .012f * TALL), d, TALL * .055f * i);
                    free1 = m.y > 0 && pawn_solid(m) > 0;
                }
                open += free1 / 24.f;
            }
            pawn_s[b * w * 4 + a] = (pawn_S){p, n, open};
        }
}

static void pawn_poly(const Point *p, int n, float hole) {
    float area = 0;
    for (int i = 0, j = n - 1; i < n; j = i++)
        area += p[j].x * p[i].y - p[i].x * p[j].y;
    int turn = (area > 0 ? 1 : -1) * (hole > 0 ? -1 : 1);
    for (int i = 0, j = n - 1; i < n; j = i++) {
        float x0 = p[j].x * TR + TX, y0 = (p[j].y * TR + TY) * 4 - .5f, x1 = p[i].x * TR + TX, y1 = (p[i].y * TR + TY) * 4 - .5f;
        int way = turn;
        if (y0 > y1) {
            float x = x0, y = y0;
            x0 = x1, y0 = y1, x1 = x, y1 = y, way = -turn;
        }
        int a = MAX(0, (int)ceilf(y0)), b = MIN(TH * 4 - 1, (int)ceilf(y1) - 1);
        float k = (x1 - x0) / fmaxf(y1 - y0, 1e-6f);
        for (int r = a; r <= b; r++) {
            pawn_Row *q = pawn_row + r;
            if (q->n < NX)
                q->x[q->n] = x0 + (r - y0) * k, q->w[q->n++] = way;
        }
    }
}
static void pawn_curve(const Point *p, int n) {
    Point o[256];
    int m = 0;
    for (int i = 0; i < n; i++) {
        Point a = p[(i + n - 1) % n], b = p[i], c = p[(i + 1) % n], d = p[(i + 2) % n];
        for (int k = 0; k < 6 && m < 256; k++) {
            float t = k / 6.f, u = t * t, v = u * t;
            float e = -.5f * v + u - .5f * t, f = 1.5f * v - 2.5f * u + 1, g = -1.5f * v + 2 * u + .5f * t, h = .5f * v - .5f * u;
            o[m++] = P(a.x * e + b.x * f + c.x * g + d.x * h, a.y * e + b.y * f + c.y * g + d.y * h);
        }
    }
    pawn_poly(o, m, 0);
}
static void pawn_limb(Point a, Point b, float ra, float rb) {
    Point o[20];
    float t = atan2f(b.y - a.y, b.x - a.x);
    for (int k = 0; k < 10; k++) {
        float s = t + LG_PI * (.5f + k / 9.f), u = s + LG_PI;
        o[k] = P(a.x + cosf(s) * ra, a.y + sinf(s) * ra), o[k + 10] = P(b.x + cosf(u) * rb, b.y + sinf(u) * rb);
    }
    pawn_poly(o, 20, 0);
}
static void pawn_bar(Point o, float a, float s0, float s1, float w0, float w1) {
    float c = cosf(a), s = sinf(a);
    pawn_poly((Point[]){{o.x + c * s0 - s * w0, o.y + s * s0 + c * w0}, {o.x + c * s1 - s * w1, o.y + s * s1 + c * w1}, {o.x + c * s1 + s * w1, o.y + s * s1 - c * w1}, {o.x + c * s0 + s * w0, o.y + s * s0 - c * w0}}, 4, 0);
}
static void pawn_king(void) {
    static const Point robe[] = {{.040f, .690f}, {.085f, .676f}, {.150f, .656f}, {.196f, .618f}, {.210f, .566f}, {.180f, .532f}, {.140f, .500f}, {.126f, .455f}, {.146f, .385f}, {.176f, .285f}, {.208f, .150f}, {.240f, .040f}, {.255f, -.040f},
                                 {-.385f, -.040f}, {-.360f, .020f}, {-.308f, .120f}, {-.270f, .250f}, {-.246f, .380f}, {-.228f, .480f}, {-.206f, .526f}, {-.224f, .572f}, {-.198f, .620f}, {-.150f, .652f}, {-.085f, .668f}, {-.040f, .684f}};
    static const Point face[] = {{-.070f, .858f}, {-.073f, .838f}, {-.072f, .824f}, {-.090f, .812f}, {-.128f, .792f}, {-.124f, .781f}, {-.099f, .774f}, {-.104f, .763f}, {-.112f, .752f}, {-.126f, .730f}, {-.138f, .698f}, {-.122f, .688f}, {-.090f, .716f}, {-.052f, .714f}, {-.046f, .690f}, {-.050f, .630f},
                                 {.070f, .630f}, {.076f, .680f}, {.120f, .690f}, {.134f, .708f}, {.108f, .728f}, {.098f, .770f}, {.092f, .815f}, {.078f, .855f}};
    static const Point crown[] = {{-.080f, .846f}, {-.136f, .955f}, {-.092f, .912f}, {-.070f, .975f}, {-.034f, .915f}, {0, .980f}, {.034f, .915f}, {.070f, .975f}, {.092f, .912f}, {.136f, .955f}, {.084f, .842f}, {.040f, .834f}, {0, .832f}, {-.040f, .836f}};
    Point p[40];
    const int n = sizeof robe / sizeof *robe;
    float t = pawn_act, draw = 0, swing = 0, brace = 0;
    if (t >= 0)
        draw = step3(.10f, .46f, t) * step3(2.24f, 1.84f, t), swing = step3(.40f, .82f, t) * step3(1.92f, 1.46f, t), brace = step3(0, .3f, t) * step3(2.3f, 1.9f, t);
    for (int k = 0; k < TH * 4; k++)
        pawn_row[k].n = 0;
    float dip = -.014f * brace, lean = pawn_lean;
#define AT(X, Y) P((X) + lean * (Y), (Y) + dip * step3(0, .5f, (Y)))
    for (int k = 0; k < n; k++) {
        float w = powf(step3(.68f, -.05f, robe[k].y), 1.3f) * (robe[k].x < 0 ? 1 : .62f), wave = pawn_cape * .16f * sinf(robe[k].y * 13 + 1);
        p[k] = AT(robe[k].x + pawn_cape * w + wave * w, robe[k].y);
    }
    pawn_curve(p, n);
    for (int k = 0; k < (int)(sizeof face / sizeof *face); k++)
        p[k] = AT(face[k].x, face[k].y);
    pawn_curve(p, sizeof face / sizeof *face);
    for (int k = 0; k < (int)(sizeof crown / sizeof *crown); k++)
        p[k] = AT(crown[k].x, crown[k].y);
    pawn_poly(p, sizeof crown / sizeof *crown, 0);
    static const float ball[][3] = {{-.137f, .960f, .014f}, {-.071f, .980f, .013f}, {.071f, .980f, .013f}, {.137f, .960f, .014f}, {0, .972f, .017f}};
    for (int k = 0; k < 5; k++)
        pawn_limb(AT(ball[k][0], ball[k][1]), AT(ball[k][0], ball[k][1] + .001f), ball[k][2], ball[k][2]);
    Point c = AT(0, .975f);
    pawn_bar(c, LG_PI * .5f, 0, .082f, .0095f, .0125f), pawn_bar(P(c.x, c.y + .050f), 0, -.036f, .036f, .0100f, .0100f);

    const float hang = -.84f, up = 1.31f;
    Point hip = AT(.196f + .1f * pawn_cape, .432f), out = P(hip.x - cosf(hang) * .36f, hip.y - sinf(hang) * .36f), top = AT(.388f, .785f), arm = AT(.166f, .614f);
    float bow = sinf(LG_PI * sat(draw)) * (1 - swing) * .05f, a = mixf(hang, up, swing);
    Point hand = lerp(lerp(hip, out, draw), top, swing);
    hand.x += bow, hand.y += .07f * sinf(LG_PI * swing) + .012f * sinf(LG_PI * step3(.8f, 1.4f, t)) * (t >= 0);
    float dx = hand.x - arm.x, dy = hand.y - arm.y, l = fmaxf(hypotf(dx, dy), .02f), side = mixf(1, -1, step3(.15f, .75f, swing)), l1 = .165f, l2 = .160f;
    float s = pawn_clamp((l * l + l1 * l1 - l2 * l2) / (2 * l), l1), h = sqrtf(fmaxf(0, l1 * l1 - s * s)) * side;
    if (l > .323f)
        hand = P(arm.x + dx / l * .323f, arm.y + dy / l * .323f), s = l1, h = 0;
    Point elbow = P(arm.x + dx / l * s - dy / l * h, arm.y + dy / l * s + dx / l * h);
    pawn_limb(arm, elbow, .050f, .037f), pawn_limb(elbow, hand, .037f, .025f);
    pawn_limb(hand, P(hand.x + .001f, hand.y), .027f, .027f);
    pawn_limb(AT(.100f, .462f), P(hip.x + cosf(hang) * .075f, hip.y + sinf(hang) * .075f), .016f, .012f);
    pawn_bar(hip, hang, .035f, .385f, .0165f, .0135f), pawn_bar(hip, hang, .372f, .402f, .019f, .012f);
    pawn_bar(hand, a, -.055f, .040f, .010f, .010f), pawn_bar(hand, a, .030f, .047f, .060f, .064f);
    pawn_bar(hand, a, .04f, .375f, .0130f, .0100f), pawn_bar(hand, a, .375f, .415f, .0100f, .001f);
    Point knob = P(hand.x - cosf(a) * .062f, hand.y - sinf(a) * .062f);
    pawn_limb(knob, P(knob.x + .001f, knob.y), .016f, .016f);
#undef AT

    memset(pawn_tex, 0, sizeof(float) * TW * TH);
    for (int r = 0; r < TH * 4; r++) {
        pawn_Row *q = pawn_row + r;
        float *o = pawn_tex + r / 4 * TW;
        for (int i = 1; i < q->n; i++) {
            float x = q->x[i];
            signed char w = q->w[i];
            int j = i - 1;
            for (; j >= 0 && q->x[j] > x; j--)
                q->x[j + 1] = q->x[j], q->w[j + 1] = q->w[j];
            q->x[j + 1] = x, q->w[j + 1] = w;
        }
        for (int i = 0, w = 0; i + 1 < q->n; i++) {
            w += q->w[i];
            if (!w)
                continue;
            float x0 = fmaxf(q->x[i], 0), x1 = fminf(q->x[i + 1], TW - 1.01f);
            if (x1 <= x0)
                continue;
            int i0 = x0, i1 = x1;
            if (i0 == i1) {
                o[i0] += (x1 - x0) * .25f;
                continue;
            }
            o[i0] += (i0 + 1 - x0) * .25f, o[i1] += (x1 - i1) * .25f;
            for (int k = i0 + 1; k < i1; k++)
                o[k] += .25f;
        }
    }
    float add[TW + 40];
    for (int r = 0; r < TH; r++) {
        float *o = pawn_tex + r * TW, *m = pawn_tmp + r * TW, rad = .5f + 2.7f * fmaxf(0, r - TY) / TR, in = 1 / (2 * rad + 1), run = 0;
        for (int i = 0; i < TW + 40; i++)
            run += i >= 20 && i < TW + 20 ? o[i - 20] : 0, add[i] = run;
        int whole = rad;
        float f = rad - whole;
        const float *hi = add + 20 + whole, *lo = add + 19 - whole;
        for (int i = 0; i < TW; i++)
            m[i] = (hi[i] + (hi[i + 1] - hi[i]) * f - lo[i] - (lo[i - 1] - lo[i]) * f) * in;
    }
    memset(pawn_sum, 0, sizeof(float) * TW);
    for (int r = 0; r < TH; r++) {
        const float *a1 = pawn_sum + r * TW, *m = pawn_tmp + r * TW;
        float *b1 = pawn_sum + (r + 1) * TW;
        for (int i = 0; i < TW; i++)
            b1[i] = a1[i] + m[i];
    }
    for (int r = 0; r < TH; r++) {
        float rad = .5f + 2.7f * fmaxf(0, r - TY) / TR, in = 1 / (2 * rad + 1), hi = fminf(r + 1 + rad, TH - .001f), lo = fmaxf(r - rad, 0);
        int a1 = hi, b1 = lo;
        float fa = hi - a1, fb = lo - b1, *o = pawn_tex + r * TW;
        const float *p0 = pawn_sum + a1 * TW, *p1 = p0 + TW, *q0 = pawn_sum + b1 * TW, *q1 = q0 + TW;
        for (int i = 0; i < TW; i++)
            o[i] = (p0[i] + (p1[i] - p0[i]) * fa - q0[i] - (q1[i] - q0[i]) * fb) * in;
    }
}
static float pawn_mask(float u, float v) {
    float x = u * TR + TX - .5f, y = v * TR + TY - .5f;
    if (!(x >= 0 && y >= 0 && x < TW - 1 && y < TH - 1))
        return 0;
    int i = x, j = y;
    float a = x - i, b = y - j;
    const float *t = pawn_tex + j * TW + i;
    return sat((t[0] * (1 - a) + t[1] * a) * (1 - b) + (t[TW] * (1 - a) + t[TW + 1] * a) * b);
}
static float pawn_dark(float x, float y) {
    if (y <= 0)
        return pawn_mask((x - pawn_shift) / (pawn_mag * TALL), (-y + (pawn_mag - 1) * pawn_ly) / (pawn_mag * TALL));
    float q = 1 + y / EYEH, z = EYEZ * (1 - 1 / q);
    if (z >= DEEP)
        return 0;
    float g = pawn_near + DEEP - z, t = pawn_ly * (DEEP - z) / g, xo = pawn_lx + (x / q - pawn_lx) * pawn_near / g;
    return pawn_mask(xo / TALL, t / TALL);
}
static void pawn_cast(void) {
    float u = pawn_at[0], v = sat(pawn_at[1]), side = fminf(.42f, PW * .5f / pawn_u - .43f), calm = pawn_act < 0 ? 0 : step3(.2f, .6f, pawn_act) * step3(2.2f, 1.8f, pawn_act);
    pawn_shift = -side * (1.25f * u - .25f * u * u * u), pawn_high = mixf(.535f, .712f, v);
    pawn_high = mixf(pawn_high, fminf(pawn_high, .640f), calm);
    pawn_mag = mixf(.585f, .738f, v) / TALL, pawn_mag *= mixf(1, fminf(1, (pawn_high + .025f) / (pawn_mag * TALL)), calm);
    pawn_near = DEEP / (pawn_mag - 1), pawn_lx = -pawn_shift / (pawn_mag - 1), pawn_ly = fmaxf(.001f, (pawn_mag * TALL - pawn_high) / (pawn_mag - 1));
}
static bool pawn_step(float dt) {
    float stiff = 9.5f + 22 * step3(.45f, .95f, pawn_calm), far = 0, sp = 0;
    pawn_calm += dt;
    for (int k = 0; k < 2; k++) {
        float e = pawn_goal[k] - pawn_at[k];
        pawn_v[k] += (e * stiff * stiff - 1.6f * stiff * pawn_v[k]) * dt, pawn_at[k] += pawn_v[k] * dt;
        far = fmaxf(far, fabsf(pawn_goal[k] - pawn_at[k])), sp = fmaxf(sp, fabsf(pawn_v[k]));
    }
    float t = pawn_act, gust = 0, w = 13 + 14 * step3(.6f, 1, pawn_calm) * (t < 0);
    if (t >= 0) {
        gust = -.16f * step3(.1f, .4f, t) * step3(.8f, .5f, t) + .20f * step3(.55f, .8f, t) * step3(1.25f, .9f, t) + .13f * step3(1.45f, 1.7f, t) * step3(2.1f, 1.8f, t);
        if ((pawn_act += dt * 1.07f) > 2.32f)
            pawn_act = -1, pawn_calm = fminf(pawn_calm, .5f);
    }
    float want = pawn_clamp(pawn_v[0] * .085f, .20f) + gust;
    pawn_capev += ((want - pawn_cape) * w * w - 1.0f * w * pawn_capev) * dt, pawn_cape += pawn_capev * dt;
    pawn_lean += (pawn_clamp(pawn_v[0] * .055f, .12f) + gust * .10f - pawn_lean) * (1 - expf(-dt * 16));
    if (pawn_act < 0 && far < .0007f && sp < .012f && fabsf(pawn_cape) < .0012f && fabsf(pawn_capev) < .03f && fabsf(pawn_lean) < .0015f) {
        pawn_at[0] = pawn_goal[0], pawn_at[1] = pawn_goal[1];
        pawn_v[0] = pawn_v[1] = pawn_cape = pawn_capev = pawn_lean = 0;
        return true;
    }
    return false;
}
static bool pawn_shake(float dt) {
    bool fast = lg_flick(1e9f, 0);
    float dx = mx - pawn_last[0], dy = my - pawn_last[1], step = hypotf(dx, dy);
    pawn_last[0] = mx, pawn_last[1] = my, pawn_slow = step < .15f * PW * dt ? pawn_slow + dt : 0;
    if (pawn_slow > .10f)
        pawn_home[0] = mx, pawn_home[1] = my, pawn_path = pawn_wide = 0;
    float net = hypotf(mx - pawn_home[0], my - pawn_home[1]);
    pawn_path += step, pawn_wide = fmaxf(pawn_wide, net), pawn_wait = fast ? .4f : pawn_wait - dt;
    for (int k = 0; k < 3; k++)
        pawn_turn[k] += dt;
    if (step > .012f * PW && dx * pawn_way[0] + dy * pawn_way[1] < -.5f * step * hypotf(pawn_way[0], pawn_way[1]))
        pawn_turn[2] = pawn_turn[1], pawn_turn[1] = pawn_turn[0], pawn_turn[0] = 0;
    if (step > .012f * PW)
        pawn_way[0] = dx, pawn_way[1] = dy;
    bool back = pawn_path > .11f * PW && net < .25f * pawn_path && pawn_wide < .30f * PW;
    if (pawn_wait <= 0 || !(back || pawn_turn[2] < .55f))
        return false;
    pawn_wait = pawn_path = 0, pawn_turn[0] = pawn_turn[1] = pawn_turn[2] = 9;
    return true;
}

static void pawn_room(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = ((i + .5f) * CW - pawn_cx) / pawn_u, y = ((j + .5f) * CH - pawn_cy) / pawn_u, l, bx = 0, by = 0;
            if (y < 0) {
                float e = .02f, a = x * 3.1f + 40, b = y * 4.6f + 40;
#define COAT(a, b) (.7f * fbm(a, b) + .3f * noise((a) * 5.1f + (b) * 2.2f, (b) * 6.3f))
                float c = COAT(a, b);
                bx = (COAT(a + e, b) - c) / e, by = (COAT(a, b + e) - c) / e;
#undef COAT
                l = .86f + .36f * (fbm(x * 1.3f + 9, y * 1.5f + 30) - .5f) + .16f * (c - .5f);
            } else {
                float q = 1 + y / EYEH, X = x / q / .165f + 20.5f, z = EYEZ * (1 - 1 / q), n = floorf(X), f = X - n, edge = fminf(f, 1 - f) * .165f * q * pawn_u / CW;
                l = .52f + .16f * (rand1((int)n * 7 + 3) - .5f) + .24f * (noise(X * 9, z * 3.4f + n * 13) - .5f);
                l *= 1 - .55f * step3(1.0f, .15f, edge);
                bx = (noise(X * 5, z * 3 + 7) - .5f) * .6f;
            }
            l *= 1 - .50f * expf(-fabsf(y) * pawn_u / (y < 0 ? 9 : 16));
            field[0][k] = l, field[1][k] = bx, field[2][k] = by;
        }
}
static void pawn_shine(const pawn_S *s, V3 lamp, float power, float *o) {
    V3 d = add3(lamp, s->p, -1), l = pawn_unit(d), e = pawn_unit((V3){-s->p.x, EYEH - s->p.y, EYEZ - s->p.z}), n = s->n, h = pawn_unit(add3(l, e, 1));
    float nl = pawn_dot(n, l), nh = fmaxf(0, pawn_dot(n, h)), ne = fmaxf(0, pawn_dot(n, e)), open = 1;
    if (nl > -.22f) {
        V3 p = add3(s->p, n, .016f * TALL);
        for (int i = 1; i <= 9; i++)
            open = fminf(open, pawn_solid(add3(p, l, TALL * .05f * i)) / (TALL * .012f * i) * .7f + .35f);
        open = sat(open);
    }
    float wrap = powf(sat((nl + .22f) / 1.22f), 1.5f), key = .58f * power * wrap * (.12f + .88f * open) * (.35f + .65f * s->ao), a = nh * nh, rim = sq(1 - ne) * (1 - ne);
    a *= a, a *= a, a *= a, a *= a;
    float gloss = a * a * a, sheen = a, r = s->ao, up = .5f + .5f * n.y;
    float spec = open * power * (1.25f * gloss + .13f * sheen) * (nl > 0);
    float grain0 = 1 + .05f * sinf((s->p.y / TALL * 9 + s->p.x / TALL * 1.3f) * 7);
    o[0] = .98f * grain0 * (key * 1.22f + r * (.105f + .050f * up)) + spec + rim * r * .55f;
    o[1] = .90f * grain0 * (key * 1.06f + r * (.098f + .050f * up)) + spec * .93f + rim * r * .41f;
    o[2] = .74f * grain0 * (key * .92f + r * (.112f + .062f * up)) + spec * .80f + rim * r * .30f;
}
static void pawn(bool first) {
    float dt = lg_clock(first);
    if (first) {
        pawn_u = fminf(PH, PW * .75f), pawn_cx = PW * .5f, pawn_cy = PH * LINE;
        free(pawn_tex), free(pawn_tmp), free(pawn_sum), free(pawn_row);
        pawn_tex = malloc(sizeof(float) * TW * TH), pawn_tmp = malloc(sizeof(float) * TW * TH), pawn_sum = malloc(sizeof(float) * TW * (TH + 1)), pawn_row = calloc(TH * 4, sizeof *pawn_row);
        if (!pawn_tex || !pawn_tmp || !pawn_sum || !pawn_row)
            exit(1);
        for (int k = 0; k < (int)sizeof pawn_set - 1; k++) {
            pawn_ink[k][6] = 0;
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[pawn_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                pawn_ink[k][z] = .172f + .828f * sum / (16 * 255.f), pawn_ink[k][6] += pawn_ink[k][z] / 6;
            }
        }
        for (int k = 0; k < (int)sizeof pawn_even - 1; k++) {
            int sum = 0;
            for (int z = 0; z < CW * CH; z++)
                sum += font[pawn_even[k] - 32][z / CW][z % CW];
            pawn_ramp[k] = .172f + .828f * sum / (CW * CH * 255.f);
        }
        for (int q = 0; q < 256; q++) {
            float best = 9, d = .172f + q / 255.f * .5f;
            for (int k = 0; k < (int)sizeof pawn_even - 1; k++)
                if (fabsf(pawn_ramp[k] - d) < best)
                    best = fabsf(pawn_ramp[k] - d), pawn_pick[q] = k;
        }
        pawn_carve(), pawn_room();
        pawn_way[0] = pawn_way[1] = 0, pawn_turn[0] = pawn_turn[1] = pawn_turn[2] = 9, pawn_last[0] = pawn_home[0] = mx, pawn_last[1] = pawn_home[1] = my;
        pawn_was[0] = mx, pawn_was[1] = my, pawn_goal[0] = pawn_at[0] = (mx - pawn_cx) / (PW * .5f), pawn_goal[1] = pawn_at[1] = my / PH;
        pawn_v[0] = pawn_v[1] = pawn_cape = pawn_capev = pawn_lean = pawn_wait = 0, pawn_act = -1, pawn_calm = 9, pawn_slow = pawn_path = pawn_wide = 0, pawn_done = false;
    }
    bool moved = mx != pawn_was[0] || my != pawn_was[1];
    if (moved)
        pawn_calm = 0, pawn_goal[0] = (mx - pawn_cx) / (PW * .5f), pawn_goal[1] = my / PH, pawn_was[0] = mx, pawn_was[1] = my;
    if (pawn_shake(dt) && pawn_act < 0)
        pawn_act = 0;
    if (pawn_done && !moved && pawn_act < 0 && !first)
        return;
    pawn_done = first || moved ? false : pawn_done;
    bool still = first;
    for (float left = dt; left > 1e-5f && !first; left -= .0084f)
        still = pawn_step(fminf(left, .0084f));
    pawn_done = still && !moved && !first;
    pawn_cast(), pawn_king();

    float px = (mx - pawn_cx) / pawn_u, py = (my - pawn_cy) / pawn_u, zl = DEEP + .22f, back = (EYEZ - zl) / EYEZ;
    V3 lamp = {px * back, fmaxf(.02f, EYEH + (-py - EYEH) * back) + .045f, zl};
    float reach = sqrtf(sq(lamp.x) + sq(lamp.y - TALL * .5f) + .09f), power = 1.30f / (1 + .55f * reach);
    float sx = pawn_shift * .80f - px, sy = fminf(-.44f - py * .92f, 0) + py * -.08f, sl = 1 / (sx * sx + sy * sy + .02f), wide0 = 1 / sq(.52f), wide1 = 1 / sq(.27f), wide2 = 1 / sq(.47f), dot0 = sq(pawn_u / fmaxf(10, pawn_u * .0115f)), halo0 = 1 / sq(.046f), size = pawn_mag * TALL;
    int bw0 = (pawn_box[2] - pawn_box[0] + 1) * 4;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = ((i + .5f) * CW - pawn_cx) / pawn_u, y = ((j + .5f) * CH - pawn_cy) / pawn_u, r2 = sq(x - px) + sq(y - py), way = sat(((x - px) * sx + (y - py) * sy) * sl), w2 = sq(x - px - sx * way) + sq((y - py - sy * way) * 1.12f);
            float a = 1 / (1 + w2 * wide0), b = 1 / (1 + r2 * wide1), in = 1 / sqrtf(r2 + .01f), l = field[0][k];
            float c = 1 / (1 + (sq(x - pawn_shift * .92f) + sq(y + .40f)) * wide2), e = .33f * a * a + .11f * b * b + .27f * c * c;
            l *= 1 + (y < 0 ? .11f : .5f) * (field[1][k] * (x - px) + field[2][k] * (y - py)) * in;
            l *= .93f + .14f * grain[k];
            if (y > 0) {
                float q = 1 + y / EYEH, z = EYEZ * (1 - 1 / q), rr = hypotf(x / q, z - DEEP) / (TALL * .336f);
                e *= 1.35f - 1.6f * y, l *= 1 - .62f * step3(1.75f, .95f, rr);
            }
            e = .66f * (1 - expf(-e * 1.95f));
            float lit = l * e, dim = l * (.010f + .030f * a);
            float hot[3] = {lit * 1.02f + dim * .60f, lit * .72f + dim * .74f, lit * .435f + dim * 1.05f}, cold[3] = {dim * .60f + lit * .012f, dim * .66f + lit * .011f, dim * .95f + lit * .013f};
            float orb = r2 < .06f ? expf(-r2 * halo0) * .42f + expf(-r2 * halo0 * .13f) * .11f : 0, core = r2 < .004f ? expf(-r2 * dot0) : 0;
            float s[6][3], lum[6] = {0}, C[3] = {0}, mean = 0, high = 0, low = 9;
            bool king = y < .10f && (y > 0 || (fabsf(x - pawn_shift) < .77f * size && -y < 1.28f * size)), body = i >= pawn_box[0] && i <= pawn_box[2] && j >= pawn_box[1] && j <= pawn_box[3];
            for (int z = 0; z < ((king || body) ? 6 : 1); z++) {
                float dark = king ? pawn_dark(x + (z % 2 - .5f) * .5f * CW / pawn_u, y + (z / 2 - 1) * CH / 3.f / pawn_u) : 0;
                for (int q = 0; q < 3; q++)
                    s[z][q] = mixf(hot[q], cold[q], dark);
            }
            bool solid = false;
            for (int z = 0; body && z < 6; z++) {
                float sum[3] = {0};
                int hit = 0;
                for (int t = 0; t < 4; t++) {
                    const pawn_S *g = pawn_s + ((j - pawn_box[1]) * 6 + z / 2 * 2 + t / 2) * bw0 + (i - pawn_box[0]) * 4 + z % 2 * 2 + t % 2;
                    if (g->n.x == 0 && g->n.y == 0 && g->n.z == 0)
                        continue;
                    float o[3];
                    pawn_shine(g, lamp, power, o), hit++;
                    for (int q = 0; q < 3; q++)
                        sum[q] += o[q];
                }
                for (int q = 0; q < 3; q++)
                    s[z][q] = (sum[q] + s[z][q] * (4 - hit)) * .25f;
                solid |= hit > 0;
            }
            if (king || body)
                for (int z = 0; z < 6; z++) {
                    lum[z] = s[z][0] * .32f + s[z][1] * .52f + s[z][2] * .16f, mean += lum[z] / 6, high = fmaxf(high, lum[z]), low = fminf(low, lum[z]);
                    for (int q = 0; q < 3; q++)
                        C[q] += s[z][q] / 6;
                }
            else
                C[0] = s[0][0], C[1] = s[0][1], C[2] = s[0][2], mean = high = low = C[0] * .32f + C[1] * .52f + C[2] * .16f;
            float R, G, B, want = .19f + .46f * sqrtf(mean) + .30f * core;
            if (high - low < .16f * high + .006f) {
                int g = pawn_pick[(int)(sat((want + (y < 0 && !body ? .085f : .06f) * (grain[k] - .5f) - .172f) * 2) * 255)];
                float up = 1 / pawn_ramp[g];
                R = C[0] * up, G = C[1] * up, B = C[2] * up;
                R += orb * 1.7f, G += orb * 1.10f, B += orb * .42f;
                tone(&R, &G, &B);
                R = mixf(R, 1, core), G = mixf(G, .92f, core), B = mixf(B, .70f, core);
                cell(i, j, pawn_even[g], R, G, B);
                continue;
            }
            float best = 1e9f, gain = 1, topc = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f, cap = 1.1f * mean / topc;
            int pick = 0;
            for (int q = 0; q < (int)sizeof pawn_set - 1; q++) {
                float u = 0, v = 0, w = 0;
                const float *ink = pawn_ink[q];
                for (int z = 0; z < 6; z++)
                    u += lum[z] * ink[z], v += ink[z] * ink[z];
                float t = fminf(u / v, cap);
                for (int z = 0; z < 6; z++)
                    w += sq(lum[z] - t * ink[z]);
                w = w / (6 * mean * mean + 1e-5f) + .30f * sq(ink[6] - want);
                if (w < best)
                    best = w, pick = q, gain = t;
            }
            float up = gain / (mean + 1e-4f);
            R = C[0] * up + orb * 1.7f, G = C[1] * up + orb * 1.10f, B = C[2] * up + orb * .42f;
            tone(&R, &G, &B);
            R = mixf(R, 1, core), G = mixf(G, .92f, core), B = mixf(B, .70f, core);
            cell(i, j, pawn_set[pick], R, G, B);
        }
}
#undef TW
#undef TH
#undef TR
#undef TX
#undef TY
#undef NX
#undef EYEH
#undef EYEZ
#undef DEEP
#undef TALL
#undef LINE
