#define CUTTLEFISH_F .76f
#define CUTTLEFISH_K .65f
#define CUTTLEFISH_D .72f
#define CUTTLEFISH_TS 320
#define CUTTLEFISH_TA 256
#define CUTTLEFISH_H .19f
enum { CUTTLEFISH_MANTLE, CUTTLEFISH_FIN, CUTTLEFISH_HEAD, CUTTLEFISH_LID, CUTTLEFISH_BALL, CUTTLEFISH_TENT, CUTTLEFISH_CLUB, CUTTLEFISH_ARM };
typedef struct {
    float nx, ny, nz, a, b, x;
    int id;
} cuttlefish_Px;
typedef struct {
    V3 p, n;
    float a, b, u, x, y, z;
} cuttlefish_Vx;
typedef struct {
    float zeb, mot, ga, gs, wart, dot;
} cuttlefish_Tx;
static struct {
    float x, y, vx, vy, a, w, bank, pitch, head, arm, fin[2], amp, cloud, calm, still, wish, hit, jet, raise, close, ox, oy, sx, sy, side, dist, err, quiet, tx, ty;
} cuttlefish_s;
static cuttlefish_Px *cuttlefish_px;
static float *cuttlefish_z, cuttlefish_L, cuttlefish_shape[NG][6], cuttlefish_ink[NG];
static cuttlefish_Tx cuttlefish_tex[2][CUTTLEFISH_TS][CUTTLEFISH_TA];
static int cuttlefish_box[4];
static Point cuttlefish_eye[2];
static V3 cuttlefish_fw, cuttlefish_rt, cuttlefish_up;
static cuttlefish_Vx cuttlefish_m[72 * 48];

static float cuttlefish_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float cuttlefish_lim(float a, float m) { return fmaxf(-m, fminf(m, a)); }
static float cuttlefish_ease(float dt, float tc) { return 1 - expf(-dt / tc); }
static float cuttlefish_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 cuttlefish_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(cuttlefish_dot(a, a) + 1e-12f)); }
static V3 cuttlefish_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static float cuttlefish_tab(const float *t, int n, float u) {
    float f = sat(u) * (n - 1) * .99999f;
    int i = f;
    f -= i;
    float a = i ? t[i - 1] : 2 * t[0] - t[1], b = t[i], c = t[i + 1], d = i + 2 < n ? t[i + 2] : 2 * c - b;
    return b + .5f * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
}
static float cuttlefish_wide(float s) {
    static const float w[] = {.110f, .129f, .141f, .148f, .151f, .151f, .147f, .137f, .120f, .094f, .060f};
    return cuttlefish_tab(w, 11, s) * sqrtf(sat((1.004f - s) * 14));
}
static float cuttlefish_high(float s) {
    static const float h[] = {.058f, .070f, .077f, .080f, .080f, .077f, .071f, .062f, .050f, .036f, .022f};
    return cuttlefish_tab(h, 11, s) * sqrtf(sat((1.004f - s) * 14));
}
static V3 cuttlefish_world(V3 q) { return add3(add3(add3((V3){0}, cuttlefish_fw, q.x), cuttlefish_rt, q.y), cuttlefish_up, q.z); }
static V3 cuttlefish_bend(V3 q) {
    float t = cuttlefish_s.head * step3(.06f, .21f, q.x), c = cosf(t), s = sinf(t), x = q.x - .11f;
    return (V3){.11f + x * c - q.y * s, x * s + q.y * c, q.z};
}
static void cuttlefish_axes(void) {
    float ca = cosf(cuttlefish_s.a), sa = sinf(cuttlefish_s.a), cp = cosf(cuttlefish_s.pitch), sp = sinf(cuttlefish_s.pitch), cr = cosf(cuttlefish_s.bank), sr = sinf(cuttlefish_s.bank);
    V3 r = {-sa, ca, 0}, u = {-ca * sp, -sa * sp, cp};
    cuttlefish_fw = (V3){ca * cp, sa * cp, sp};
    cuttlefish_rt = add3(add3((V3){0}, r, cr), u, -sr);
    cuttlefish_up = add3(add3((V3){0}, u, cr), r, sr);
}
static bool cuttlefish_fits(float a, float least, Point *at, Point q) {
    static const float mark[9][2] = {{.60f, 0}, {.42f, .10f}, {.42f, -.10f}, {.25f, .15f}, {.25f, -.15f}, {-.48f, .10f}, {-.48f, -.10f}, {-.18f, .24f}, {-.18f, -.24f}};
    float c = cosf(a), s = sinf(a), L = cuttlefish_L, x = q.x - c * CUTTLEFISH_D * L, y = q.y - s * CUTTLEFISH_D * L, m = PH * .012f;
    *at = P(x, y);
    if (fabsf(s) > .74f || fabsf(s) < least)
        return false;
    for (int k = 0; k < 9; k++) {
        float u = x + (c * mark[k][0] - s * mark[k][1]) * L, v = (y + (s * mark[k][0] + c * mark[k][1]) * L) * CUTTLEFISH_F;
        if (u < m || u > PW - m || v < PH * .05f + m || v > PH * .94f)
            return false;
    }
    return true;
}
static void cuttlefish_step(float h) {
    float L = cuttlefish_L, F = CUTTLEFISH_F, ex = PW * .012f;
    Point real = P(mx, my / F), q = P(fminf(fmaxf(mx, ex), PW - ex), fminf(fmaxf(my, PH * .035f), PH * .905f) / F), goal = P(cuttlefish_s.x, cuttlefish_s.y);
    float dx = real.x - cuttlefish_s.x, dy = real.y - cuttlefish_s.y, d = hypotf(dx, dy) / L, err = cuttlefish_wrap(atan2f(dy, dx) - cuttlefish_s.a);
    float move = hypotf(mx - cuttlefish_s.ox, my - cuttlefish_s.oy);
    cuttlefish_s.ox = mx, cuttlefish_s.oy = my;
    cuttlefish_s.quiet = move > PH * .006f ? 0 : cuttlefish_s.quiet + h;
    float base = atan2f(q.y - cuttlefish_s.y, q.x - cuttlefish_s.x);
    for (int k = 0; k < 146; k++) {
        int n = k % 73 / 2 + (k % 73 & 1), sgn = k % 73 & 1 ? cuttlefish_s.side : -cuttlefish_s.side;
        if (cuttlefish_fits(base + sgn * n * .0873f, k < 73 ? .26f : 0, &goal, q)) {
            if (n > 3)
                cuttlefish_s.side = sgn;
            break;
        }
    }
    float gx0 = goal.x - cuttlefish_s.x, gy0 = goal.y - cuttlefish_s.y, off = hypotf(gx0, gy0) / L;
    bool still = cuttlefish_s.quiet > .5f && off < .05f && fabsf(err) < .12f;
    cuttlefish_s.still = still ? cuttlefish_s.still + h : fmaxf(0, fminf(cuttlefish_s.still, 1.5f) - h * 2);
    cuttlefish_s.calm += ((cuttlefish_s.still > 1.6f && cuttlefish_s.hit < 0) - cuttlefish_s.calm) * cuttlefish_ease(h, cuttlefish_s.still > 1.6f ? 1.5f : .45f);
    cuttlefish_s.wish -= h;
    bool rush = cuttlefish_s.wish > 0 && cuttlefish_s.hit < 0;
    if (rush && cuttlefish_s.quiet > .10f && d < 1.25f && d > .36f && fabsf(err) < .6f)
        cuttlefish_s.hit = 0, cuttlefish_s.wish = 0, rush = false;
    rush &= d > 1.1f;
    cuttlefish_s.jet += (rush - cuttlefish_s.jet) * cuttlefish_ease(h, .12f);
    bool strike = cuttlefish_s.hit >= 0;
    float top = mixf(1.75f, 3.1f, cuttlefish_s.jet), v = fminf(top, 1.25f * off + 2.3f * off * off);
    v = fmaxf(v, fminf(.11f, off * 3)) * (.30f + .70f * step3(-.3f, .8f, cosf(err)));
    if (strike)
        v *= .15f;
    float k = off > 1e-4f ? v / off : 0, ac = cuttlefish_ease(h, rush ? .13f : .20f);
    cuttlefish_s.vx += (gx0 * k - cuttlefish_s.vx) * ac, cuttlefish_s.vy += (gy0 * k - cuttlefish_s.vy) * ac;
    cuttlefish_s.x += cuttlefish_s.vx * h, cuttlefish_s.y += cuttlefish_s.vy * h;
    float turn = cuttlefish_lim(err * (strike ? 2.5f : 5.0f), 3.8f) * sat(d * 3.2f);
    cuttlefish_s.w += (turn - cuttlefish_s.w) * cuttlefish_ease(h, .10f);
    cuttlefish_s.a = cuttlefish_wrap(cuttlefish_s.a + cuttlefish_s.w * h);
    float c = cosf(cuttlefish_s.a), s = sinf(cuttlefish_s.a), ahead = (c * cuttlefish_s.vx + s * cuttlefish_s.vy) / L, across = (c * cuttlefish_s.vy - s * cuttlefish_s.vx) / L;
    cuttlefish_s.bank += (cuttlefish_lim(cuttlefish_s.w * .10f + across * .16f, .34f) - cuttlefish_s.bank) * cuttlefish_ease(h, .22f);
    cuttlefish_s.pitch += (cuttlefish_lim(-ahead * .07f, .14f) + .020f * sinf(lg_time * .9f) - cuttlefish_s.pitch) * cuttlefish_ease(h, .25f);
    float bx = cuttlefish_s.x + c * .29f * L, by = cuttlefish_s.y + s * .29f * L, rel = cuttlefish_wrap(atan2f(real.y - by, real.x - bx) - cuttlefish_s.a);
    float nigh = hypotf(real.x - bx, real.y - by) / L;
    rel = cuttlefish_lim(rel, 1.35f) * step3(3.13f, 2.6f, fabsf(rel)) * sat(nigh * 5);
    cuttlefish_s.head += (rel * .36f - cuttlefish_s.head) * cuttlefish_ease(h, .10f);
    cuttlefish_s.arm += (rel * .72f - cuttlefish_s.arm) * cuttlefish_ease(h, .08f);
    for (int n = 0; n < 2; n++)
        cuttlefish_s.fin[n] = fmodf(cuttlefish_s.fin[n] + h * tau * cuttlefish_lim(.55f + 1.9f * ahead + (n ? -.42f : .42f) * cuttlefish_s.w, 2.6f), tau);
    float work = sat(hypotf(ahead, across) * 1.3f + fabsf(cuttlefish_s.w) * .3f);
    cuttlefish_s.amp += (.72f + .42f * work - .3f * cuttlefish_s.jet - cuttlefish_s.amp) * cuttlefish_ease(h, .3f);
    cuttlefish_s.cloud = fmodf(cuttlefish_s.cloud + h * tau * mixf(.62f, .15f, cuttlefish_s.calm), tau);
    cuttlefish_s.raise += (cuttlefish_s.calm * (.88f + .12f * sinf(lg_time * .6f)) - cuttlefish_s.raise) * cuttlefish_ease(h, .5f);
    float hunt = step3(1.6f, .9f, d) * (1 - cuttlefish_s.calm);
    cuttlefish_s.close += (hunt - cuttlefish_s.close) * cuttlefish_ease(h, .4f);
    if (strike) {
        if (cuttlefish_s.hit < .20f)
            cuttlefish_s.tx = mx, cuttlefish_s.ty = my / F;
        if ((cuttlefish_s.hit += h) > 1.15f)
            cuttlefish_s.hit = -1, cuttlefish_s.still = 0;
    }
    cuttlefish_s.dist = d, cuttlefish_s.err = err;
}

static void cuttlefish_tri(const cuttlefish_Vx *p, const cuttlefish_Vx *q, const cuttlefish_Vx *r, int id) {
    int w = GW * 2, h = GH * 3;
    int x0 = MAX(0, (int)ceilf(fminf(p->x, fminf(q->x, r->x)))), x1 = MIN(w - 1, (int)floorf(fmaxf(p->x, fmaxf(q->x, r->x))));
    int y0 = MAX(0, (int)ceilf(fminf(p->y, fminf(q->y, r->y)))), y1 = MIN(h - 1, (int)floorf(fmaxf(p->y, fmaxf(q->y, r->y))));
    float area = (q->x - p->x) * (r->y - p->y) - (q->y - p->y) * (r->x - p->x);
    if (x0 > x1 || y0 > y1 || fabsf(area) < 1e-7f)
        return;
    area = 1 / area;
    cuttlefish_box[0] = MIN(cuttlefish_box[0], x0 / 2), cuttlefish_box[1] = MIN(cuttlefish_box[1], y0 / 3);
    cuttlefish_box[2] = MAX(cuttlefish_box[2], x1 / 2), cuttlefish_box[3] = MAX(cuttlefish_box[3], y1 / 3);
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            float v = ((i - p->x) * (r->y - p->y) - (j - p->y) * (r->x - p->x)) * area;
            float t = ((q->x - p->x) * (j - p->y) - (q->y - p->y) * (i - p->x)) * area, u = 1 - v - t;
            if (u < -1e-4f || v < -1e-4f || t < -1e-4f)
                continue;
            float z = u * p->z + v * q->z + t * r->z;
            int k = j * w + i;
            if (z <= cuttlefish_z[k])
                continue;
            cuttlefish_z[k] = z;
            cuttlefish_px[k] = (cuttlefish_Px){u * p->n.x + v * q->n.x + t * r->n.x, u * p->n.y + v * q->n.y + t * r->n.y, u * p->n.z + v * q->n.z + t * r->n.z,
                                               u * p->a + v * q->a + t * r->a, u * p->b + v * q->b + t * r->b, u * p->u + v * q->u + t * r->u, id};
        }
}
static void cuttlefish_mesh(cuttlefish_Vx *m, int nu, int nv, int id, bool loop) {
    float L = cuttlefish_L;
    for (int j = 0; j < nv; j++)
        for (int i = 0; i < nu; i++) {
            cuttlefish_Vx *p = m + j * nu + i;
            int i0 = i ? i - 1 : loop ? nu - 2 : 0, i1 = i < nu - 1 ? i + 1 : loop ? 1 : nu - 1;
            V3 a = add3(m[j * nu + i1].p, m[j * nu + i0].p, -1), d = add3(m[MIN(j + 1, nv - 1) * nu + i].p, m[MAX(j - 1, 0) * nu + i].p, -1);
            p->n = cuttlefish_unit(add3(cuttlefish_cross(a, d), (V3){0, 0, 1}, 1e-9f));
            p->x = (cuttlefish_s.sx + p->p.x * L) * 2 / CW - .5f, p->y = (cuttlefish_s.sy + (p->p.y * CUTTLEFISH_F - p->p.z * CUTTLEFISH_K) * L) * 3 / CH - .5f;
            p->z = p->p.y * CUTTLEFISH_K + p->p.z * CUTTLEFISH_F;
        }
    for (int j = 0; j + 1 < nv; j++)
        for (int i = 0; i + 1 < nu; i++) {
            cuttlefish_Vx *p = m + j * nu + i;
            cuttlefish_tri(p, p + 1, p + nu, id), cuttlefish_tri(p + 1, p + nu + 1, p + nu, id);
        }
}
static float cuttlefish_flap(float t) { return sinf(t) + .16f * sinf(2 * t + .7f); }
static void cuttlefish_trunk(void) {
    enum { NA = 41, NS = 46, FU = 70, FV = 9 };
    float breath = 1 + .022f * sinf(lg_time * 1.7f) - .13f * cuttlefish_s.jet, deep = 1 + .035f * sinf(lg_time * 1.7f);
    cuttlefish_Vx *m = cuttlefish_m;
    for (int j = 0; j < NS; j++) {
        float t = j / (NS - 1.f), s = 1 - (1 - t) * (1 - t) * .35f - (1 - t) * .65f, w = cuttlefish_wide(s) * breath, h = cuttlefish_high(s) * deep;
        float lip = 1 - .16f * sq(sat(1 - s * 28));
        for (int i = 0; i < NA; i++) {
            float a = (i / (NA - 1.f) * 2 - 1) * LG_PI, c = cosf(a), n = sinf(a);
            float y = (n < 0 ? -1 : 1) * powf(fabsf(n), .86f) * w * lip, z = c > 0 ? powf(c, .88f) * h * lip : c * h * .62f;
            float x = .135f - .555f * s + (.034f * expf(-sq(a / .42f)) - .016f * step3(.5f, 1.4f, fabsf(a))) * step3(.22f, 0, s);
            m[j * NA + i] = (cuttlefish_Vx){.p = cuttlefish_world((V3){x, y, z}), .a = s, .b = a / LG_PI, .u = x};
        }
    }
    cuttlefish_mesh(m, NA, NS, CUTTLEFISH_MANTLE, true);
    for (int side = -1; side <= 1; side += 2) {
        float arc = 0;
        V3 was = {0};
        for (int j = 0; j < FU; j++) {
            float t = j / (FU - 1.f), s = .025f + .973f * (1 - sq(1 - t)), e = .004f;
            float w0 = cuttlefish_wide(s) * breath, wb = cuttlefish_wide(fminf(s + e, 1.0039f)) * breath, wa = cuttlefish_wide(s - e) * breath;
            V3 o = {.135f - .555f * s, w0, 0}, n = cuttlefish_unit((V3){wa - wb, .555f * 2 * e, 0});
            if (j)
                arc += hypotf(o.x - was.x, o.y - was.y);
            was = o;
            float wide = (.045f + .036f * step3(.10f, .75f, s)) * step3(-.03f, .13f, s) * (1 - .45f * step3(.985f, 1, s)) * (1 - .45f * cuttlefish_s.jet);
            float q = arc * tau * 5.2f - cuttlefish_s.fin[side > 0] + side * .5f, f = cuttlefish_flap(q), amp = .031f * cuttlefish_s.amp * step3(0, .10f, arc);
            for (int i = 0; i < FV; i++) {
                float v = i / (FV - 1.f), r = v * wide * (1 + .13f * cuttlefish_flap(q + 1.3f)) - .006f, sway = .012f * v * cuttlefish_flap(q + 1.57f);
                V3 p = {o.x + n.x * r + n.y * sway, side * (o.y + n.y * r - n.x * sway), -.006f - .012f * v + amp * powf(v, 1.25f) * f};
                m[j * FV + i] = (cuttlefish_Vx){.p = cuttlefish_world(p), .a = arc, .b = side * v, .u = p.x};
            }
        }
        cuttlefish_mesh(m, FV, FU, CUTTLEFISH_FIN, false);
    }
}
static void cuttlefish_skull(void) {
    enum { NA = 33, NS = 24, EN = 15 };
    static const float wide[] = {.082f, .088f, .093f, .095f, .096f, .097f, .096f, .093f, .086f}, high[] = {.044f, .050f, .056f, .060f, .060f, .056f, .050f, .043f, .036f};
    cuttlefish_Vx *m = cuttlefish_m;
    for (int j = 0; j < NS; j++) {
        float t = j / (NS - 1.f), w = cuttlefish_tab(wide, 9, t), h = cuttlefish_tab(high, 9, t), x = .085f + .235f * t;
        for (int i = 0; i < NA; i++) {
            float a = (i / (NA - 1.f) * 2 - 1) * LG_PI, c = cosf(a), n = sinf(a);
            float dent = 1 - .10f * expf(-sq((fabsf(a) - .55f) / .3f)) * step3(.2f, .5f, t) * step3(1, .7f, t);
            V3 p = {x, n * w, (c > 0 ? c * h : c * h * .8f) * dent - .004f};
            m[j * NA + i] = (cuttlefish_Vx){.p = cuttlefish_world(cuttlefish_bend(p)), .a = t, .b = a / LG_PI, .u = x};
        }
    }
    cuttlefish_mesh(m, NA, NS, CUTTLEFISH_HEAD, true);
    float px = (mx - cuttlefish_s.sx) / cuttlefish_L, py = (my - cuttlefish_s.sy) / cuttlefish_L / CUTTLEFISH_F, ca = cosf(cuttlefish_s.a + cuttlefish_s.head), sa = sinf(cuttlefish_s.a + cuttlefish_s.head);
    V3 to = cuttlefish_unit((V3){px * ca + py * sa - .2f, py * ca - px * sa, .1f});
    V3 seen = {CUTTLEFISH_K * sa, CUTTLEFISH_K * ca, 0};
    for (int side = -1; side <= 1; side += 2)
        for (int part = 0; part < 2; part++) {
            V3 o = {.190f, side * .087f, .024f}, axis = cuttlefish_unit((V3){.06f + .18f * to.x + .30f * seen.x, side * .56f + .20f * to.y + .30f * seen.y, .74f + .25f});
            V3 level = {.55f + ca * (ca < 0 ? -1 : 1), sa * (ca < 0 ? 1 : -1), 0}, ex = cuttlefish_unit(add3(level, axis, -cuttlefish_dot(level, axis))), ey = cuttlefish_cross(axis, ex);
            float r = part ? .0450f : .0505f, tall = part ? 1 : .96f;
            if (part)
                o = add3(o, axis, .0100f);
            if (ey.z < 0)
                ey = add3((V3){0}, ey, -1);
            for (int j = 0; j < EN; j++)
                for (int i = 0; i < EN + 6; i++) {
                    float a = j / (EN - 1.f) * (part ? 1.45f : 2.2f), w = i / (EN + 5.f) * tau, sn = sinf(a), u = sn * cosf(w), v = sn * sinf(w);
                    V3 p = add3(add3(add3(o, ex, u * r * (part ? 1.12f : 1.28f)), ey, v * r * tall), axis, cosf(a) * r);
                    m[j * (EN + 6) + i] = (cuttlefish_Vx){.p = cuttlefish_world(cuttlefish_bend(p)), .a = u, .b = v, .u = p.x};
                }
            V3 iris = cuttlefish_world(cuttlefish_bend(add3(o, axis, r * .86f)));
            cuttlefish_eye[side > 0] = P(cuttlefish_s.sx + iris.x * cuttlefish_L, cuttlefish_s.sy + (iris.y * CUTTLEFISH_F - iris.z * CUTTLEFISH_K) * cuttlefish_L);
            cuttlefish_mesh(m, EN + 6, EN, part ? CUTTLEFISH_BALL : CUTTLEFISH_LID, true);
        }
}
static void cuttlefish_limbs(void) {
    enum { NA = 11, NS = 24 };
    static const float root[4][5] = {{.0200f, .024f, .0200f, .245f, .30f}, {.056f, .012f, .0225f, .268f, .52f}, {.085f, -.010f, .0225f, .285f, .74f}, {.036f, -.032f, .0260f, .315f, .62f}};
    cuttlefish_Vx *m = cuttlefish_m;
    float hit = cuttlefish_s.hit, open = hit < 0 ? 0 : step3(0, .10f, hit) * step3(.85f, .42f, hit), t0 = lg_time;
    for (int n = 0; n < 8; n++) {
        int k = n / 2, side = n & 1 ? 1 : -1;
        float len = root[k][3], ang = 0, up = k ? 0 : cuttlefish_s.raise, x = .292f, y = 0, step = len / (NS - 1), gather = mixf(.22f, .80f, cuttlefish_s.close);
        float beat = sinf(t0 * (.8f + .13f * k) + n * 1.9f), pit = 0, z = 0;
        for (int j = 0; j < NS; j++) {
            float t = j / (NS - 1.f);
            ang = cuttlefish_s.arm * sat(.25f + 1.3f * t) + side * (open * (.30f + .22f * k) * (1 - 1.1f * t) + up * (.12f + .62f * t * t)) + beat * .10f * t * (1 - .5f * cuttlefish_s.close);
            pit = -.42f * t + up * (1.55f - .75f * t) * step3(0, .35f, t) + open * (k < 2 ? .35f : -.25f) * (1 - t);
            if (j)
                x += cosf(ang) * cosf(pit) * step, y += sinf(ang) * cosf(pit) * step, z += sinf(pit) * step;
            float bow = root[k][0] * (1 - gather * step3(.10f, 1.05f, t)) * (1 + .22f * sinf(LG_PI * sat(t * 1.5f)));
            float r = root[k][2] * (1 - .30f * t) * powf(1 - t * .985f, .62f) * step3(-.12f, .06f, t) * (1 + .10f * sinf(LG_PI * t));
            float ca = cosf(ang), sa = sinf(ang), flat = k == 3 ? 1.30f : 1.10f, oz = root[k][1] * (1 - .55f * t);
            for (int i = 0; i < NA; i++) {
                float a = (i / (NA - 1.f) * 2 - 1) * LG_PI, c = cosf(a) * r * .95f, w = sinf(a) * r * flat + side * bow;
                V3 p = {x - sa * w - c * sinf(pit) * ca, y + ca * w - c * sinf(pit) * sa, z + oz + c * cosf(pit)};
                m[j * NA + i] = (cuttlefish_Vx){.p = cuttlefish_world(cuttlefish_bend(p)), .a = t, .b = side * a / LG_PI, .u = .29f + t * len};
            }
        }
        cuttlefish_mesh(m, NA, NS, CUTTLEFISH_ARM + k, true);
    }
    float out = hit < 0 ? 0 : step3(.10f, .19f, hit) * step3(.80f, .32f, hit);
    if (out < .02f)
        return;
    V3 a = cuttlefish_world(cuttlefish_bend((V3){.30f, 0, -.006f})), b = {(cuttlefish_s.tx - cuttlefish_s.x) / cuttlefish_L, (cuttlefish_s.ty - cuttlefish_s.y) / cuttlefish_L, 0};
    V3 d = add3(b, a, -1), x = cuttlefish_unit(d), n = cuttlefish_unit((V3){-x.y, x.x, 0}), u = cuttlefish_cross(x, n);
    float far = sqrtf(cuttlefish_dot(d, d)) * out, slack = step3(.30f, .55f, hit) * (1 - out) * .10f;
    for (int side = -1; side <= 1; side += 2)
        for (int part = 0; part < 2; part++) {
            float l0 = part ? fmaxf(0, far - .075f) : 0, l1 = part ? far : fmaxf(.01f, far - .070f);
            for (int j = 0; j < NS; j++) {
                float t = j / (NS - 1.f), l = mixf(l0, l1, t), f = l / fmaxf(far, 1e-3f);
                float r = part ? .0065f + .0125f * powf(sinf(LG_PI * powf(t * .97f + .015f, .8f)), .7f) : .0082f, off = side * (.011f + .012f * f + .02f * sinf(LG_PI * f)) + slack * sinf(f * 9 + side + lg_time * 6) * f;
                V3 o = add3(add3(add3(a, x, l), n, off), u, -.03f * sinf(LG_PI * f) * (1 - out));
                for (int i = 0; i < NA; i++) {
                    float w = i / (NA - 1.f) * tau;
                    m[j * NA + i] = (cuttlefish_Vx){.p = add3(add3(o, n, cosf(w) * r), u, sinf(w) * r), .a = t, .b = w, .u = .6f};
                }
            }
            cuttlefish_mesh(m, NA, NS, part ? CUTTLEFISH_CLUB : CUTTLEFISH_TENT, true);
        }
}

static void cuttlefish_bake(void) {
    for (int g = 0; g < NG; g++) {
        cuttlefish_ink[g] = 0;
        for (int q = 0; q < 6; q++) {
            float a = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    a += font[g][(q / 2) * 4 + y][(q & 1) * 3 + x];
            cuttlefish_shape[g][q] = fminf(1.15f, a / (16 * 255.f) * 1.9f), cuttlefish_ink[g] += a / (96 * 255.f);
        }
    }
    static float bump[CUTTLEFISH_TS][CUTTLEFISH_TA];
    for (int part = 0; part < 2; part++) {
        memset(bump, 0, sizeof bump);
        for (int j = 0; j < CUTTLEFISH_TS; j++)
            for (int i = 0; i < CUTTLEFISH_TA; i++) {
                cuttlefish_Tx *c = &cuttlefish_tex[part][j][i];
                float s = j / (CUTTLEFISH_TS - 1.f), a = (i / (CUTTLEFISH_TA - 1.f) * 2 - 1) * LG_PI, w = part ? .09f : cuttlefish_wide(s), y = sinf(a) * w, x = (part ? .235f : .555f) * s;
                float side = a > 0 ? 0 : 37, u = x * 100, v = fabsf(a);
                float warp = 1.25f * (noise(u * .10f + 5 + side, v * 1.5f + 3) - .5f) + .42f * (noise(u * .23f + 50 + side, v * 4.3f + 9) - .5f);
                float f = u * (part ? .20f : .195f) + warp - 1.1f * sq(v / 1.57f) + (part ? .4f : 0), l = .5f + .5f * cosf(f * tau);
                float cut = noise(u * .17f + 80 + side, v * 3.7f + 60), thin = .44f + .22f * (cut - .5f);
                c->zeb = step3(thin - .10f, thin + .16f, l) * (.80f + .20f * step3(.15f, .40f, cut));
                c->mot = .55f * noise(u * .21f + 9 + part * 40, y * 21 + 70) + .45f * noise(u * .62f + 9, y * 60 + 70);
                float gx0 = x * 118, gy0 = a * w * 118, best = 9;
                for (int b = -1; b <= 1; b++)
                    for (int e = -1; e <= 1; e++) {
                        int p = (int)floorf(gx0) + b + 300, q = (int)floorf(gy0) + e + 300;
                        float r = hypotf(p - 300 + .2f + .6f * rand1(p * 911 + q * 37) - gx0, q - 300 + .2f + .6f * rand1(p * 57 + q * 733) - gy0);
                        best = fminf(best, r + .16f * rand1(p * 77 + q * 191));
                    }
                c->dot = best, c->wart = 0;
            }
        for (int k = 0; k < (part ? 16 : 46); k++) {
            float s0 = part ? .12f + .70f * rand1(k * 5 + 3) : .05f + .88f * (k + rand1(k * 5 + 400)) / 46, a0 = (rand1(k * 7 + 11) * 2 - 1) * 1.45f, r = .0095f + .0055f * rand1(k * 3 + 2);
            if (!part && k % 4 == 0)
                a0 = (k % 8 ? 1 : -1) * 1.18f, r = .014f;
            for (int j = 0; j < CUTTLEFISH_TS; j++)
                for (int i = 0; i < CUTTLEFISH_TA; i++) {
                    float s = j / (CUTTLEFISH_TS - 1.f), a = (i / (CUTTLEFISH_TA - 1.f) * 2 - 1) * LG_PI, w = part ? .09f : cuttlefish_wide(s);
                    float d = hypotf((s - s0) * (part ? .235f : .555f) * .75f, (a - a0) * w) / r;
                    if (d < 2)
                        bump[j][i] += expf(-d * d * 1.8f), cuttlefish_tex[part][j][i].wart = fmaxf(cuttlefish_tex[part][j][i].wart, expf(-d * d * 2.2f));
                }
        }
        for (int j = 0; j < CUTTLEFISH_TS; j++)
            for (int i = 0; i < CUTTLEFISH_TA; i++) {
                int j0 = MAX(j - 2, 0), j1 = MIN(j + 2, CUTTLEFISH_TS - 1), i0 = MAX(i - 2, 0), i1 = MIN(i + 2, CUTTLEFISH_TA - 1);
                cuttlefish_tex[part][j][i].gs = (bump[j1][i] - bump[j0][i]) * (part ? 1.6f : 3.2f), cuttlefish_tex[part][j][i].ga = (bump[j][i1] - bump[j][i0]) * 2.6f;
            }
    }
}
static float cuttlefish_skin(int k, float sx, float sy, float *out) {
    const cuttlefish_Px *p = cuttlefish_px + k;
    V3 n = cuttlefish_unit((V3){p->nx, p->ny, p->nz});
    float face = n.y * CUTTLEFISH_K + n.z * CUTTLEFISH_F, calm = cuttlefish_s.calm, t = lg_time, alpha = 1;
    if (face < 0)
        n = (V3){-n.x, -n.y, -n.z}, face = -face;
    float zeb = .5f, mot = .5f, dot0 = .3f, ir = 0, wet = 1, ao = 1, glowy = 0, v = fabsf(p->b), belly = 0;
    static const V3 dark = {.185f, .060f, .180f}, sand = {.80f, .43f, .235f}, pale = {1.12f, .96f, .74f};
    V3 c;
    int id = MIN(p->id, CUTTLEFISH_ARM);
    if (id == CUTTLEFISH_MANTLE || id == CUTTLEFISH_HEAD) {
        const cuttlefish_Tx *x = &cuttlefish_tex[id == CUTTLEFISH_HEAD][(int)(sat(p->a) * (CUTTLEFISH_TS - 1) + .5f)][(int)(sat(p->b * .5f + .5f) * (CUTTLEFISH_TA - 1) + .5f)];
        zeb = x->zeb, mot = x->mot, dot0 = x->dot;
        n = cuttlefish_unit(add3(add3(n, cuttlefish_fw, x->gs * .55f), cuttlefish_rt, -x->ga * .55f));
        zeb = fmaxf(zeb, x->wart * .85f), belly = step3(.52f, .66f, v);
        ir = 1.5f * step3(.24f, .42f, v) * step3(.58f, .50f, v) + .34f * (1 - zeb);
        if (id == CUTTLEFISH_HEAD) {
            zeb = zeb * .75f * step3(.0f, .35f, p->a) + .12f, ao = 1 - .60f * step3(.36f, .10f, p->a);
            ir += .35f * step3(.6f, .9f, p->a);
        } else
            ao = 1 - .30f * step3(.40f, .52f, v), glowy = .7f * step3(.030f, .008f, p->a);
    } else if (id == CUTTLEFISH_ARM) {
        int arm = p->id - CUTTLEFISH_ARM;
        zeb = arm == 3 ? .5f + .5f * sinf(p->a * 44) : (.16f + .84f * step3(.27f, .10f, v)) * (arm == 1 ? .80f : 1) + .15f * sinf(p->a * 38 + arm);
        zeb = sat(zeb + .35f * step3(.75f, 1, p->a)), ir = .55f * step3(.12f, .28f, v) * step3(.55f, .40f, v) + .1f;
        ao = (.34f + .66f * step3(.50f, .22f, v)) * (.62f + .38f * step3(0, .22f, p->a)) * (arm == 3 ? .8f : 1);
        mot = .5f + .5f * sinf(p->a * 61 + arm * 2);
    } else if (id == CUTTLEFISH_LID)
        zeb = .25f + .5f * step3(.55f, .9f, fabsf(p->a)), ir = .5f;
    float wob = noise(p->x * 9 + 40, p->b * 3 + 7 * (id == CUTTLEFISH_MANTLE) + 20), wave = sinf(p->x * tau * 1.75f - cuttlefish_s.cloud + 2.2f * (wob - .5f) - 1.2f * v);
    float shade0 = step3(.25f, .95f, wave), lift = step3(.25f, .95f, -wave), fl = 0;
    if (cuttlefish_s.hit >= 0) {
        float h = cuttlefish_s.hit, front = -.55f + 4.2f * fmaxf(0, h - .04f);
        fl = step3(front + .10f, front - .10f, p->x) * step3(.62f, .16f, h - .24f * (p->x + .45f));
    }
    float r2 = (sq(sx - mx) + sq(sy - my)) / sq(cuttlefish_L), warm = expf(-r2 * 6.5f), hot = expf(-r2 * 22);
    float con = mixf(1, .62f, calm);
    zeb = mixf(.40f + .16f * (mot - .5f), zeb, con);
    float m = zeb * 2;
    c = m < 1 ? add3(add3((V3){0}, dark, 1 - m), sand, m) : add3(add3((V3){0}, sand, 2 - m), pale, m - 1);
    float cell0 = step3(.62f, .34f, dot0 - .10f * shade0) * (1 - .55f * zeb);
    c = add3((V3){0}, c, (.80f + .42f * mot) * (1 - .30f * cell0));
    float down = mixf(.62f, .42f, calm) * shade0;
    c = (V3){c.x * (1 - down), c.y * (1 - down * 1.05f), c.z * (1 - down * .62f)};
    float gold = lift * mixf(.55f, .22f, calm);
    c = (V3){c.x * (1 + gold * .85f) + gold * .10f, c.y * (1 + gold * .52f) + gold * .02f, c.z * (1 + gold * .95f) + gold * .10f};
    if (belly > 0)
        c = (V3){mixf(c.x, .62f, belly), mixf(c.y, .60f, belly), mixf(c.z, .66f, belly)};
    if (calm > .01f) {
        float g = c.x * .35f + c.y * .45f + c.z * .2f, e = calm * .60f, a = .5f + .5f * sinf(wave * 1.3f + wob * 7 + p->x * 5);
        c = (V3){mixf(c.x, g * mixf(.48f, .86f, a) + .02f, e), mixf(c.y, g * mixf(1.10f, .80f, a) + .04f, e), mixf(c.z, g * mixf(1.10f, 1.30f, a) + .07f, e)};
        c = add3((V3){0}, c, 1 - .20f * calm);
    }
    float shim = .5f + .5f * sinf(p->x * 23 + v * 9 + 3.0f * n.x - 2 * n.y + t * .8f + wob * 5), hue = .5f + .5f * sinf(p->x * 11 + t * .33f + n.x * 2.5f + wob * 4);
    ir *= (.30f + .70f * shim) * (1 - .35f * calm);
    V3 gem = {mixf(.06f, .62f, hue), mixf(.82f, .26f, hue), mixf(.86f, 1.10f, hue)};

    if (id == CUTTLEFISH_FIN) {
        float base = step3(.33f, .22f, v), rim0 = step3(.74f, .90f, v), spots = step3(.55f, .85f, sinf(p->a * 88) * .5f + .5f) * expf(-sq((v - .40f) / .13f));
        V3 film = {.20f + .16f * lift, .27f, .46f};
        film = add3(film, c, .16f), film = add3(film, gem, .26f * shim);
        c = add3(add3((V3){0}, film, 1 - base), (V3){1.15f, 1.12f, 1.02f}, base);
        c = add3(c, (V3){.55f, .95f, 1.05f}, rim0 * .75f), c = add3(c, (V3){.7f, .7f, .65f}, spots * .6f);
        alpha = mixf(.55f, .95f, fmaxf(base, rim0)), ir = .10f, wet = 1.2f, ao = .55f + .45f * step3(0, .10f, v) + .1f * rim0;
        c = add3((V3){0}, c, 1 - .30f * calm);
    } else if (id == CUTTLEFISH_BALL) {
        float r = hypotf(p->a, p->b), arc = expf(-sq((r - .80f) / .10f)) * step3(.05f, -.35f, p->b);
        c = (V3){.98f, .80f - .1f * r, .44f}, c = add3(c, gem, .22f * step3(.45f, .75f, r));
        c = add3((V3){0}, c, .55f + .5f * step3(.9f, .4f, r)), c = add3(c, (V3){.9f, 1.0f, .95f}, arc * .9f);
        c = add3((V3){0}, c, 1 - .7f * step3(.92f, .99f, r));
        float gl = expf(-(sq(p->a + .30f) + sq(p->b - .38f)) / .014f);
        out[0] = c.x * 1.05f + gl, out[1] = c.y * 1.05f + gl, out[2] = c.z * 1.05f + gl;
        return 1;
    } else if (id == CUTTLEFISH_TENT || id == CUTTLEFISH_CLUB) {
        float suck = id == CUTTLEFISH_CLUB ? step3(.2f, .8f, sinf(p->a * 26) * .5f + .5f) * .3f : 0;
        c = (V3){1.15f - suck, .90f - suck, .84f - suck * .7f}, ir = .1f, fl = 0;
    }
    fl *= .80f + .14f * zeb, c = (V3){mixf(c.x, 1.16f, fl), mixf(c.y, 1.20f, fl), mixf(c.z, 1.25f, fl)};
    static const V3 moon = {-.5414f, -.3760f, .7520f}, half = {-.3097f, .1567f, .9379f};
    float nl = fmaxf(0, cuttlefish_dot(n, moon)), nh = fmaxf(0, cuttlefish_dot(n, half)), sheen = sq(sq(nh)), spark, rim = sq(1 - face) * (1 - face);
    sheen *= sheen, sheen *= sheen, spark = sheen * sheen * sheen;
    float light = (.34f + .22f * n.z + 1.02f * nl) * ao;
    if (id == CUTTLEFISH_FIN)
        light = (.42f + .85f * nl * nl + .22f * (1 - face)) * ao;
    float R = c.x * light, G = c.y * light, B = c.z * light * 1.04f;
    R += gem.x * ir * (.10f + .34f * light), G += gem.y * ir * (.10f + .34f * light), B += gem.z * ir * (.12f + .36f * light);
    float g = wet * (.10f * sheen + .34f * spark) * ao;
    R += g * .85f + rim * .16f, G += g * .95f + rim * .34f, B += g * 1.1f + rim * .52f;
    R += glowy * .30f, G += glowy * .26f, B += glowy * .22f;
    float pk = sat(.5f + 1.1f * (wob - .5f) + .35f * sinf(p->x * 14 - t * 1.4f));
    float q = (.62f * warm + .35f * hot) * (.30f + .70f * face) * (.16f + .84f * zeb + .20f * lift) * ao * (1 - .3f * calm);
    R += q * 1.05f, G += q * mixf(.66f, .26f, pk), B += q * mixf(.12f, .50f, pk);
    out[0] = R, out[1] = G, out[2] = B;
    return alpha;
}
static char cuttlefish_glyph(const float *v) {
    static const char set[] = " .'`,:;-_=+/\\|()<>^\"~!?*x7%#$&8@M";
    float best = 1e9f;
    char ch = ' ';
    for (const char *c = set; *c; c++) {
        const float *g = cuttlefish_shape[*c - 32];
        float e = sq(v[0] - g[0]) + sq(v[1] - g[1]) + sq(v[2] - g[2]) + sq(v[3] - g[3]) + sq(v[4] - g[4]) + sq(v[5] - g[5]);
        if (e < best)
            best = e, ch = *c;
    }
    return ch;
}
static bool cuttlefish_pupil(int i, int j) {
    float size = cuttlefish_L / 777, x = (i + .5f) * CW, y = (j + .5f) * CH;
    Point e = fabsf(cuttlefish_eye[0].x - x) + fabsf(cuttlefish_eye[0].y - y) < fabsf(cuttlefish_eye[1].x - x) + fabsf(cuttlefish_eye[1].y - y) ? cuttlefish_eye[0] : cuttlefish_eye[1];
    int ci = (int)floorf(e.x / CW), cj = (int)floorf(e.y / CH + .22f * size);
    if (size < .7f)
        return j == cj && abs(i - ci) <= (size > .4f);
    float u = (i - ci) * CW / (17 * size), v = (j - cj) * CH / size;
    return sq(u) + sq(v / 9) < 1;
}
static void cuttlefish(bool first) {
    float dt = lg_clock(first);
    size_t n6 = (size_t)GW * GH * 6;
    const int wide = GW * 2;
    if (first) {
        cuttlefish_L = fminf(PH * .74f, PW * .405f);
        free(cuttlefish_px), free(cuttlefish_z);
        cuttlefish_px = calloc(n6, sizeof *cuttlefish_px), cuttlefish_z = malloc(n6 * sizeof(float));
        if (!cuttlefish_px || !cuttlefish_z)
            exit(1);
        cuttlefish_bake();
        memset(&cuttlefish_s, 0, sizeof cuttlefish_s);
        float way = mx < PW * .5f ? -1 : 1;
        cuttlefish_s.x = mx - way * cuttlefish_L * 1.2f, cuttlefish_s.y = (my * .7f + PH * .15f) / CUTTLEFISH_F, cuttlefish_s.a = way > 0 ? .1f : 3.04f;
        cuttlefish_s.hit = -1, cuttlefish_s.side = 1, cuttlefish_s.amp = .8f, cuttlefish_s.fin[1] = 1.4f, cuttlefish_s.ox = mx, cuttlefish_s.oy = my;
        for (int k = 0; k < 60; k++)
            cuttlefish_step(.0167f);
        for (size_t k = 0; k < n6; k++)
            cuttlefish_z[k] = -1e9f;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float a = (i + .5f) * CW / PH, b = (j + .5f) * CH / PH / CUTTLEFISH_F, big = fbm(a * 1.5f + 7, b * 1.5f + 3);
                float f = (b * .96f - a * .27f) * 15 + 4.5f * fbm(a * 1.2f + 30, b * 1.2f + 11) + .5f * noise(a * 7, b * 7);
                f -= floorf(f);
                float crest = f < .66f ? step3(0, .66f, f) : step3(1, .66f, f), soft = step3(.32f, .62f, fbm(a * 1.9f + 60, b * 1.9f + 5));
                field[1][k] = .5f + .55f * (big - .5f) + (crest - .5f) * .34f * (.25f + .75f * soft);
            }
    } else
        for (int j = cuttlefish_box[1] * 3; j < (cuttlefish_box[3] + 1) * 3; j++)
            for (int i = cuttlefish_box[0] * 2; i < (cuttlefish_box[2] + 1) * 2; i++)
                cuttlefish_z[j * wide + i] = -1e9f;
    if (lg_flick(40, 1.6f) && cuttlefish_s.hit < 0)
        cuttlefish_s.wish = 3;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        cuttlefish_step(fminf(left, .0167f));
    float L = cuttlefish_L, t = lg_time, heave = .007f * sinf(t * .8f) + .003f * sinf(t * 1.7f);
    cuttlefish_s.sx = cuttlefish_s.x, cuttlefish_s.sy = cuttlefish_s.y * CUTTLEFISH_F - heave * L * CUTTLEFISH_K;
    cuttlefish_box[0] = GW, cuttlefish_box[1] = GH, cuttlefish_box[2] = cuttlefish_box[3] = -1;
    cuttlefish_axes();
    cuttlefish_trunk(), cuttlefish_skull(), cuttlefish_limbs();

    float ca = cosf(cuttlefish_s.a), sa = sinf(cuttlefish_s.a);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], r2 = (sq(x - mx) + sq(y - my)) / sq((float)PH);
            float wx0 = (x - cuttlefish_s.x) / L - CUTTLEFISH_H * .62f, wy0 = (y / CUTTLEFISH_F - cuttlefish_s.y) / L - CUTTLEFISH_H * (CUTTLEFISH_K / CUTTLEFISH_F + .42f);
            float lx0 = wx0 * ca + wy0 * sa, ly0 = wy0 * ca - wx0 * sa, dark = 0;
            if (fabsf(lx0) < .9f && fabsf(ly0) < .5f) {
                dark = step3(1.30f, .55f, hypotf((lx0 + .15f) / .33f, ly0 / .22f));
                dark = fmaxf(dark, step3(1.6f, .3f, hypotf(fmaxf(0, fabsf(lx0 - .28f) - .15f) / .10f, ly0 / .10f)) * .85f);
            }
            float u = x / PW - .42f, v = y / PH - .42f, vig = 1 - .85f * (u * u + v * v), drift = noise(x / PH * 2.1f + t * .05f, y / PH * 2.6f - t * .03f + 9);
            float l = field[1][k] * (.80f + .80f * drift) * vig * (1 - .80f * dark), near = expf(-r2 * 26) * (1 - .4f * dark), core = expf(-r2 * 260);
            float R = .012f + .050f * l + near * (.17f + .24f * l) + core * .16f, G = .055f + .175f * l + near * (.085f + .12f * l) + core * .10f, B = (.135f + .36f * l) * (1 - .38f * near) + core * .03f;
            float d = .10f + .42f * l + near * .16f + core * .10f;
            if (i < cuttlefish_box[0] || i > cuttlefish_box[2] || j < cuttlefish_box[1] || j > cuttlefish_box[3]) {
                cell(i, j, shade(d, g), R, G, B);
                continue;
            }
            float w[6], sr = 0, sg = 0, sb = 0, sum = 0, lo = 9, hi = 0, mean = 0;
            int n = 0, ball = 0;
            for (int q = 0; q < 6; q++) {
                int s = (j * 3 + q / 2) * wide + i * 2 + (q & 1);
                float c[3] = {R * .6f, G * .6f, B * .6f};
                if (cuttlefish_z[s] > -1e8f) {
                    float o[3], al = cuttlefish_skin(s, (i + .25f + .5f * (q & 1)) * CW, (j + (q / 2 + .5f) / 3) * CH, o), over = -1e9f;
                    ball += cuttlefish_px[s].id == CUTTLEFISH_BALL;
                    if (i > 0 && i < GW - 1 && j > 0 && j < GH - 1)
                        over = fmaxf(fmaxf(cuttlefish_z[s - 1], cuttlefish_z[s + 1]), fmaxf(cuttlefish_z[s - wide], cuttlefish_z[s + wide]));
                    float cut = over > cuttlefish_z[s] + .016f && cuttlefish_px[s].id != CUTTLEFISH_BALL ? .45f : 1;
                    tone(&o[0], &o[1], &o[2]);
                    c[0] = mixf(R, o[0] * cut, al), c[1] = mixf(G, o[1] * cut, al), c[2] = mixf(B, o[2] * cut, al), n++;
                }
                float lum = .30f * c[0] + .50f * c[1] + .20f * c[2], h = lum + .02f;
                w[q] = fminf(1.12f, .06f + 1.12f * sqrtf(lum)), lo = fminf(lo, w[q]), hi = fmaxf(hi, w[q]), mean += w[q] / 6;
                sr += c[0] * h, sg += c[1] * h, sb += c[2] * h, sum += h;
            }
            if (!n) {
                cell(i, j, shade(d, g), R, G, B);
                continue;
            }
            if (ball > 2 && cuttlefish_pupil(i, j)) {
                cell(i, j, ' ', .02f, .02f, .05f);
                continue;
            }
            char ch = ball > 4 ? (mean > .8f ? '@' : '8') : n < 6 || hi - lo > .17f ? cuttlefish_glyph(w) : shade(mean, g * .8f);
            ch = ch == 'M' && g < .72f ? g < .3f ? '8' : '@' : ch;
            float want = .17f + .83f * mixf(.10f, .46f, sat(mean)), lift = want / (.17f + .83f * cuttlefish_ink[ch - 32]);
            lift = fminf(1.45f, fmaxf(.80f, lift)) / sum, sr *= lift, sg *= lift, sb *= lift;
            tone(&sr, &sg, &sb);
            cell(i, j, ch, sr, sg, sb);
        }
    int motes = MIN(150, GW * GH / 170);
    for (int k = 0; k < motes; k++) {
        float s = rand1(k * 31 + 9), x = rand1(k * 3 + 1) + .006f * t * (s - .4f) + .010f * sinf(t * .23f + k), y = rand1(k * 7919 + 2) + t * .0045f * (.4f + s);
        int i = (x - floorf(x)) * GW, j = (y - floorf(y)) * GH;
        if (i < 0 || j < GH * .06f || i >= GW || j >= GH || (cuttlefish_z[(j * 3 + 1) * wide + i * 2] > -1e8f && s < .8f))
            continue;
        float hot = expf(-(sq((i + .5f) * CW - mx) + sq((j + .5f) * CH - my)) / sq(PH * .16f)), e = (.26f + .20f * s) * (.8f + .2f * sinf(t * .9f + k * 1.7f));
        cell(i, j, s > .75f ? 'o' : '*', e * .75f + hot * .45f, e * 1.15f + hot * .35f, e * 1.45f + hot * .15f);
    }
}
#undef CUTTLEFISH_F
#undef CUTTLEFISH_K
#undef CUTTLEFISH_D
#undef CUTTLEFISH_TS
#undef CUTTLEFISH_TA
#undef CUTTLEFISH_H
