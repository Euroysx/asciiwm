#define U ferro_u
#define SP .6820f
#define CP .7314f
#define GS .21f
#define RIM .95f
#define REACH 2.3f
#define RINGS 9
#define ARCS 12
#define FERRO_N 64
#define FERRO_D 44
typedef struct {
    float x, y, w, nx, ny, nz, h, o, f;
} ferro_V;
typedef struct {
    float w, x, y, z, h, o;
} ferro_G;
typedef struct {
    float f, m, t, s, h, gx, gy;
} ferro_C;
typedef struct {
    Point lat, p, v, l, lv, land;
    float jit, g, h, hv, m, a, z, vz, at, fly, gone, r;
    int st;
} ferro_S;

static const char ferro_set[] = " .,:;!+*o%$#&8@'`^_-=~/\\|\"";
static float ferro_ink[32][8];
static ferro_S ferro_s[FERRO_N], ferro_b[FERRO_D];
static ferro_G *ferro_g, *ferro_r;
static ferro_C *ferro_c;
static ferro_V *ferro_v;
static float ferro_u, ferro_d, ferro_f, ferro_cx, ferro_cy, ferro_x0, ferro_y0, ferro_lo, ferro_hi, ferro_rest, ferro_act, ferro_end, ferro_power, ferro_wish, ferro_clock;
static int ferro_n, ferro_q, ferro_gw, ferro_gh, ferro_box[4], ferro_old[4], ferro_burst, ferro_trail_n;
static Point ferro_was, ferro_goal, ferro_e;
static struct {
    float t;
    Point p;
} ferro_trail[64];
static bool ferro_done;

static float ferro_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 ferro_unit(V3 a) {
    float l = 1 / sqrtf(ferro_dot(a, a) + 1e-12f);
    return (V3){a.x * l, a.y * l, a.z * l};
}
static V3 ferro_spot(V3 p) {
    float w = 1 / (p.y * CP - p.z * SP + ferro_d);
    return (V3){ferro_cx + ferro_f * p.x * w, ferro_cy - ferro_f * (p.y * SP + p.z * CP) * w, w};
}
static Point ferro_ground(float x, float y, float z) {
    float a = (x - ferro_cx) / ferro_f, b = (ferro_cy - y) / ferro_f, gy0 = (b * (ferro_d - z * SP) - z * CP) / (SP - b * CP);
    return P(a * (gy0 * CP - z * SP + ferro_d), gy0);
}
static Point ferro_keep(Point m) {
    float y = fminf(fmaxf(m.y, ferro_lo), ferro_hi), z = (y - 3.4f) * CP + ferro_d, most = PW * .49f * z / ferro_f - 3.6f;
    most = fmaxf(most, 0);
    return P(fminf(fmaxf(m.x, -most), most), y);
}

static void ferro_step(float dt) {
    ferro_rest += dt;
    float act = ferro_act, power = 1, late = step3(.50f, .88f, ferro_rest) * .35f * dt * 60;
    if (act >= 0) {
        act = ferro_act += dt;
        power = act < .10f ? 1 + .35f * act / .10f : 1.35f * step3(.24f, .10f, act) + step3(.80f, 1.50f, act);
        if (act < ferro_end)
            ferro_rest = 0, late = 0;
    }
    Point m = ferro_ground(mx, my, .95f), c = ferro_goal = ferro_keep(m), mid = {0, 0};
    float dx = m.x - c.x, dy = m.y - c.y, d = hypotf(dx, dy) + 1e-5f, k = 1.3f * tanhf(d * .4f) / d, all = 1e-3f;
    Point e = ferro_e = P(c.x + dx * k, c.y + dy * k);
    for (int i = 0; i < ferro_n; i++)
        if (ferro_s[i].st != 1)
            mid.x += ferro_s[i].p.x, mid.y += ferro_s[i].p.y, all++;
    dx = c.x - mid.x / all, dy = c.y - mid.y / all, d = hypotf(dx, dy);
    if (all < 1)
        dx = dy = d = 0;
    float firm = 1 + .8f * step3(.05f, .6f, ferro_rest);
    for (int i = 0; i < ferro_n; i++) {
        ferro_S *s = ferro_s + i;
        Point home = P(c.x + s->lat.x, c.y + s->lat.y);
        if (act >= 0 && s->fly > 0 && !s->st && act >= s->at && !s->gone) {
            float t = s->fly;
            s->st = 1, s->z = .5f + s->m, s->v = P((s->land.x - s->p.x) / t, (s->land.y - s->p.y) / t), s->vz = (20 * t * t - s->z) / t;
        }
        if (s->st == 1) {
            s->p.x += s->v.x * dt, s->p.y += s->v.y * dt, s->z += s->vz * dt - 20 * dt * dt, s->vz -= 40 * dt;
            s->a = fmaxf(0, s->a - dt * 14), s->h *= expf(-dt * 30), s->m *= expf(-dt * 20), s->gone += dt;
            if (s->z < .12f && s->vz < 0)
                s->st = 2, s->z = 0, s->v = P(s->v.x * .22f, s->v.y * .22f), s->g = 0;
            continue;
        }
        s->g += dt;
        s->a = fminf(1, s->a + dt * 6);
        float ex = e.x - s->p.x, ey = e.y - s->p.y, r2 = ex * ex + ey * ey, near = 1 / (1 + r2 * .25f), lead = (s->lat.x * dx + s->lat.y * dy) / (d + .3f) / 2.65f;
        float w = (7.6f + 3 * lead * sat(d * .3f) + 6 * near) * firm;
        if (act >= 0)
            w *= .30f + .70f * step3(0, .45f, s->g);
        s->v.x += (w * w * (home.x - s->p.x) - 2 * w * s->v.x) * dt, s->v.y += (w * w * (home.y - s->p.y) - 2 * w * s->v.y) * dt;
        s->p.x += s->v.x * dt, s->p.y += s->v.y * dt;
        s->p.x += (home.x - s->p.x) * late, s->p.y += (home.y - s->p.y) * late;
        ex = e.x - s->p.x, ey = e.y - s->p.y, r2 = ex * ex + ey * ey;
        float f = 1 / (1 + r2 / 5.6f), h = 2.05f * s->jit * powf(sat((f - .23f) / .77f), 1.15f) * power * (1 + .28f * lead * sat(d * .5f));
        float bulk = 1.35f * (.38f * expf(-(sq(s->lat.x) + sq(s->lat.y)) * .16f) + .62f * powf(f, 1.7f)) * (.3f + .7f * fminf(power, 1.2f)) + .75f * step3(2.9f, 4.6f, sqrtf(r2));
        s->hv += (400 * (h - s->h) - 24 * s->hv) * dt, s->h += s->hv * dt + (h - s->h) * late;
        s->h = fmaxf(s->h, 0);
        s->m += (bulk - s->m) * (1 - expf(-dt * 16)) + (bulk - s->m) * late;
        float far = sqrtf(r2) + 1e-4f, pull = tanhf(far * .20f) * .62f / far;
        s->lv.x += (300 * (ex * pull - s->l.x) - 19 * s->lv.x) * dt, s->lv.y += (300 * (ey * pull - s->l.y) - 19 * s->lv.y) * dt;
        s->l.x += s->lv.x * dt + (ex * pull - s->l.x) * late, s->l.y += s->lv.y * dt + (ey * pull - s->l.y) * late;
    }
    for (int i = 0; act >= 0 && i < FERRO_D; i++) {
        ferro_S *s = ferro_b + i, *q = ferro_s + i % ferro_n;
        if (!s->st && !s->gone && act >= s->at) {
            float t = s->fly;
            s->st = 1, s->p = q->st ? ferro_goal : q->p, s->z = 1, s->v = P((s->land.x - s->p.x) / t, (s->land.y - s->p.y) / t), s->vz = (20 * t * t - s->z) / t;
        }
        if (s->st == 1) {
            s->p.x += s->v.x * dt, s->p.y += s->v.y * dt, s->z += s->vz * dt - 20 * dt * dt, s->vz -= 40 * dt, s->gone += dt;
            if (s->z < s->r * .6f && s->vz < 0)
                s->st = 2, s->z = s->r * .5f, s->v = P(s->v.x * .25f, s->v.y * .25f), s->vz = 0, s->g = 0;
        } else if (s->st == 2) {
            float w = 9 * step3(0, .4f, s->g += dt);
            s->v.x += (w * w * (c.x - s->p.x) - (2 * w + 1) * s->v.x) * dt, s->v.y += (w * w * (c.y - s->p.y) - (2 * w + 1) * s->v.y) * dt;
            s->p.x += s->v.x * dt, s->p.y += s->v.y * dt;
            if (hypotf(s->p.x - c.x, s->p.y - c.y) < 2.4f || ferro_rest > .85f)
                s->st = 3;
        }
    }
    if (ferro_rest < .90f)
        return;
    for (int i = 0; i < ferro_n; i++) {
        ferro_S *s = ferro_s + i;
        s->p = P(c.x + s->lat.x, c.y + s->lat.y), s->v = s->lv = P(0, 0), s->hv = 0, s->st = 0, s->a = 1, s->gone = 0, s->z = 0, s->g = 9;
        float ex = e.x - s->p.x, ey = e.y - s->p.y, r2 = ex * ex + ey * ey, f = 1 / (1 + r2 / 5.6f), far = sqrtf(r2) + 1e-4f, pull = tanhf(far * .20f) * .62f / far;
        s->h = 2.05f * s->jit * powf(sat((f - .23f) / .77f), 1.15f), s->l = P(ex * pull, ey * pull);
        s->m = 1.35f * (.38f * expf(-(sq(s->lat.x) + sq(s->lat.y)) * .16f) + .62f * powf(f, 1.7f));
    }
    ferro_act = -1, ferro_done = true;
}
static Point ferro_inside(Point p) {
    V3 q = ferro_spot((V3){p.x, p.y, 0});
    return ferro_ground(fminf(fmaxf(q.x, PW * .04f), PW * .96f), fminf(fmaxf(q.y, PH * .13f), PH * .95f), 0);
}
static void ferro_throw(ferro_S *s, float a, float out, float seed) {
    s->land = ferro_inside(P(ferro_goal.x + cosf(a) * out, ferro_goal.y + sinf(a) * out));
    s->at = .09f + .10f * rand1(seed * 977 + 5), s->fly = .52f + .30f * rand1(seed * 977 + 6), s->gone = 0, s->st = 0;
    float b = (ferro_cy - PH * .02f) / ferro_f, y = fminf(ferro_goal.y, s->land.y), room = (b * (y * CP + ferro_d) - y * SP) / (CP + b * SP);
    s->fly = fminf(s->fly, sqrtf(fmaxf(1.4f, room - .3f) * 8 / 40));
    ferro_end = fmaxf(ferro_end, s->at + s->fly);
}
static void ferro_boom(void) {
    ferro_burst++, ferro_act = 0, ferro_end = 0, ferro_done = false;
    for (int i = 0; i < ferro_n; i++) {
        ferro_S *s = ferro_s + i;
        float q = i + ferro_burst * 131.f, r = hypotf(s->lat.x, s->lat.y);
        s->fly = 0, s->gone = 0, s->g = 9;
        if (rand1(q * 7 + 1) < (r < 1.1f ? .4f : .72f))
            ferro_throw(s, atan2f(s->lat.y, s->lat.x) + .5f * (rand1(q * 7 + 2) - .5f), 3.4f + 1.1f * r * rand1(q * 7 + 3) + 1.6f * rand1(q * 7 + 4), q);
    }
    for (int i = 0; i < FERRO_D; i++) {
        float q = i + ferro_burst * 57.f + 900;
        ferro_b[i].r = .09f + .15f * sq(rand1(q * 11 + 1));
        ferro_throw(ferro_b + i, tau * rand1(q * 11 + 2), 3.2f + 5.2f * rand1(q * 11 + 3), q);
    }
}
static bool ferro_shaken(float dt) {
    float half = .5f, path = 0;
    ferro_clock += dt;
    if (ferro_trail_n < 64)
        ferro_trail_n++;
    memmove(ferro_trail + 1, ferro_trail, sizeof ferro_trail - sizeof *ferro_trail);
    ferro_trail[0].t = ferro_clock, ferro_trail[0].p = P(mx, my);
    int k = 1;
    for (; k < ferro_trail_n && ferro_clock - ferro_trail[k].t < half; k++)
        path += separation(ferro_trail[k].p, ferro_trail[k - 1].p);
    if (lg_flick(1e9f, .25f))
        ferro_wish = .40f;
    ferro_wish -= dt;
    if (ferro_wish <= 0 || path < .10f * PW || separation(ferro_trail[0].p, ferro_trail[k - 1].p) > .25f * path || ferro_act >= 0)
        return false;
    ferro_wish = 0;
    return true;
}

static void ferro_tri(ferro_G *g, int w, int h, const ferro_V *a, const ferro_V *b, const ferro_V *c) {
    float x1 = b->x - a->x, y1 = b->y - a->y, x2 = c->x - a->x, y2 = c->y - a->y, area = x1 * y2 - x2 * y1;
    if (area < 1e-5f)
        return;
    int i0 = MAX(0, (int)ceilf(fminf(a->x, fminf(b->x, c->x)) - .5f)), i1 = MIN(w - 1, (int)floorf(fmaxf(a->x, fmaxf(b->x, c->x)) - .5f));
    int j0 = MAX(0, (int)ceilf(fminf(a->y, fminf(b->y, c->y)) - .5f)), j1 = MIN(h - 1, (int)floorf(fmaxf(a->y, fmaxf(b->y, c->y)) - .5f));
    if (i0 > i1 || j0 > j1)
        return;
    float k = 1 / area, ux = y2 * k, uy = -x2 * k, vx = -y1 * k, vy = x1 * k, zu = b->w - a->w, zv = c->w - a->w, zx = ux * zu + vx * zv, fu = b->f - a->f, fv = c->f - a->f;
    bool whole = a->f >= 0 && b->f >= 0 && c->f >= 0;
    for (int j = j0; j <= j1; j++) {
        float x = i0 + .5f - a->x, y = j + .5f - a->y, u = x * ux + y * uy, v = x * vx + y * vy, z = a->w + u * zu + v * zv;
        ferro_G *o = g + j * w + i0;
        for (int i = i0; i <= i1; i++, o++, u += ux, v += vx, z += zx) {
            if (u < -1e-4f || v < -1e-4f || u + v > 1.0001f || z <= o->w || (!whole && a->f + u * fu + v * fv < 0))
                continue;
            float t = 1 - u - v;
            *o = (ferro_G){z, t * a->nx + u * b->nx + v * c->nx, t * a->ny + u * b->ny + v * c->ny, t * a->nz + u * b->nz + v * c->nz, t * a->h + u * b->h + v * c->h, t * a->o + u * b->o + v * c->o};
        }
    }
}
static ferro_V ferro_vert(V3 p, V3 n, float occ, float f, float flip) {
    V3 s = ferro_spot((V3){p.x, p.y, p.z * flip});
    float q = flip > 0 ? ferro_q : 1;
    return (ferro_V){s.x * 2 * q / CW, s.y * 3 * q / CH, s.z, n.x, n.y, n.z, p.z, occ, f};
}
static ferro_C ferro_look(float x, float y) {
    x = fminf(fmaxf((x - ferro_x0) / GS, 0), ferro_gw - 1.001f), y = fminf(fmaxf((y - ferro_y0) / GS, 0), ferro_gh - 1.001f);
    int i = x, j = y;
    float u = x - i, v = y - j, a = (1 - u) * (1 - v), b = u * (1 - v), c = (1 - u) * v, d = u * v;
    const ferro_C *p = ferro_c + j * ferro_gw + i, *q = p + ferro_gw;
#define MIXC(e) (p[0].e * a + p[1].e * b + q[0].e * c + q[1].e * d)
    return (ferro_C){MIXC(f), MIXC(m), MIXC(t), MIXC(s), MIXC(h), MIXC(gx), MIXC(gy)};
#undef MIXC
}
static void ferro_pour(float x, float y, float a, float m, float t, float dark, int *box) {
    int i0 = MAX(0, (int)((x - REACH - ferro_x0) / GS) + 1), i1 = MIN(ferro_gw - 1, (int)((x + REACH - ferro_x0) / GS));
    int j0 = MAX(0, (int)((y - REACH - ferro_y0) / GS) + 1), j1 = MIN(ferro_gh - 1, (int)((y + REACH - ferro_y0) / GS));
    box[0] = MIN(box[0], i0), box[1] = MIN(box[1], j0), box[2] = MAX(box[2], i1), box[3] = MAX(box[3], j1);
    for (int j = j0; j <= j1; j++) {
        ferro_C *c = ferro_c + j * ferro_gw;
        for (int i = i0; i <= i1; i++) {
            float r2 = sq(ferro_x0 + i * GS - x) + sq(ferro_y0 + j * GS - y), k = fmaxf(0, 1 - r2 / (REACH * REACH)), f = fmaxf(0, 1 - r2 / 2.3f), g = fmaxf(0, 1 - r2 / 3.6f);
            c[i].s += dark * k * k, c[i].f += a * f * f, c[i].m += m * g * g * g, c[i].t += t * g * g;
        }
    }
}
static void ferro_mesh(void) {
    static const float ring[RINGS] = {0, .04f, .12f, .22f, .34f, .48f, .64f, .82f, 1};
    static float cs[ARCS + 1][2], hump[RINGS], fall[RINGS];
    if (cs[0][0] == 0) {
        for (int k = 0; k <= ARCS; k++)
            cs[k][0] = cosf(k * tau / ARCS), cs[k][1] = sinf(k * tau / ARCS);
        for (int k = 0; k < RINGS; k++)
            hump[k] = powf(1 - ring[k], 1.55f), fall[k] = -1.55f * powf(1 - ring[k], .55f);
    }
    int b[4] = {ferro_gw, ferro_gh, -1, -1};
    for (int j = ferro_box[1]; j <= ferro_box[3]; j++)
        memset(ferro_c + j * ferro_gw + ferro_box[0], 0, (ferro_box[2] - ferro_box[0] + 1) * sizeof(ferro_C));
    for (int i = 0; i < ferro_n; i++) {
        ferro_S *s = ferro_s + i;
        ferro_pour(s->p.x, s->p.y, s->a, s->m * s->a * .285f / .866f, s->h * s->a * .30f, .19f * (s->st == 1 ? fmaxf(.25f, 1 - s->z * .22f) : 1), b);
    }
    for (int i = 0; ferro_act >= 0 && i < FERRO_D; i++)
        if (ferro_b[i].st == 1 || ferro_b[i].st == 2)
            ferro_pour(ferro_b[i].p.x, ferro_b[i].p.y, 0, 0, 0, ferro_b[i].r * .35f, b);
    memcpy(ferro_box, b, sizeof b);
    const int gw = ferro_gw;
    for (int j = b[1]; j <= b[3]; j++)
        for (int i = b[0]; i <= b[2]; i++) {
            ferro_C *c = ferro_c + j * gw + i;
            float in = c->f - RIM;
            c->h = in > 0 ? .17f * sqrtf(sat(in * 2.2f)) + c->m * step3(0, .8f, in) : 0;
        }
    for (int j = b[1]; j <= b[3]; j++)
        for (int i = b[0]; i <= b[2]; i++) {
            ferro_C *c = ferro_c + j * gw + i;
            c->gx = ((i < gw - 1 ? c[1].h : c->h) - (i ? c[-1].h : c->h)) / (2 * GS), c->gy = ((j < ferro_gh - 1 ? c[gw].h : c->h) - (j ? c[-gw].h : c->h)) / (2 * GS);
        }
    for (int flip = 0; flip < 2; flip++) {
        ferro_G *g = flip ? ferro_r : ferro_g;
        int q = flip ? 1 : ferro_q, w = GW * 2 * q, h = GH * 3 * q;
        float side = flip ? -1 : 1;
        for (int n = 0; n < ferro_n; n++) {
            const ferro_S *s = ferro_s + n;
            float H = s->h * s->a, R = .60f;
            if (H < .03f || s->st == 1)
                continue;
            int step = flip ? 2 : 1;
            if (flip) {
                V3 tip = ferro_spot((V3){s->p.x + s->l.x * H, s->p.y + s->l.y * H, -H - s->m});
                int x = tip.x * 2 * ferro_q / CW, y = tip.y * 3 * ferro_q / CH - 2;
                if (x < 0 || y < 0 || x >= GW * 2 * ferro_q || y >= GH * 3 * ferro_q || ferro_g[y * GW * 2 * ferro_q + x].w > 0)
                    continue;
            }
            ferro_V v[RINGS][ARCS + 1];
            for (int a = 0; a < RINGS; a += step)
                for (int k = 0; k < ARCS; k += step) {
                    float ux = cs[k][0], uy = cs[k][1], x = s->p.x + ux * ring[a] * R, y = s->p.y + uy * ring[a] * R, z = H * hump[a], dz = H * fall[a] / R;
                    ferro_C c = ferro_look(x, y);
                    float zx = dz * ux, zy = dz * uy, bend = z * (.45f + .55f * z / H), slope = .45f + 1.1f * z / H;
                    V3 tx0 = {1 + s->l.x * slope * zx, s->l.y * slope * zx, c.gx + zx}, ty0 = {s->l.x * slope * zy, 1 + s->l.y * slope * zy, c.gy + zy};
                    V3 nn = {tx0.y * ty0.z - tx0.z * ty0.y, tx0.z * ty0.x - tx0.x * ty0.z, tx0.x * ty0.y - tx0.y * ty0.x};
                    if (!a)
                        nn = (V3){s->l.x, s->l.y, 1};
                    float base = 1 / (1 + 1.5f * c.t);
                    v[a][k] = ferro_vert((V3){x + s->l.x * bend, y + s->l.y * bend, c.h + z + .004f}, ferro_unit(nn), mixf(base, 1, sat(z / (.75f * c.t + .15f))), c.f - RIM, side);
                }
            for (int a = 0; a < RINGS; a += step)
                v[a][ARCS] = v[a][0];
            for (int a = 0; a < RINGS - 1; a += step)
                for (int k = 0; k < ARCS; k += step) {
                    const ferro_V *p = &v[a][k], *r = &v[a + step][k];
                    if (flip)
                        ferro_tri(g, w, h, p, r, r + step), ferro_tri(g, w, h, p, r + step, p + step);
                    else
                        ferro_tri(g, w, h, p, r + step, r), ferro_tri(g, w, h, p, p + step, r + step);
                }
        }
        for (int j = b[1]; j <= b[3]; j++)
            for (int i = b[0]; i <= b[2]; i++) {
                const ferro_C *c = ferro_c + j * gw + i;
                if (c->f > 0)
                    ferro_v[j * gw + i] = ferro_vert((V3){ferro_x0 + i * GS, ferro_y0 + j * GS, c->h}, ferro_unit((V3){-c->gx, -c->gy, 1}), 1 / (1 + 1.5f * c->t), c->f - RIM, side);
            }
        for (int j = b[1]; j < b[3]; j++)
            for (int i = b[0]; i < b[2]; i++) {
                int k = j * gw + i;
                if (ferro_c[k].f <= 0 || ferro_c[k + 1].f <= 0 || ferro_c[k + gw].f <= 0 || ferro_c[k + gw + 1].f <= 0)
                    continue;
                const ferro_V *v = ferro_v + k;
                if (flip)
                    ferro_tri(g, w, h, v, v + 1, v + gw), ferro_tri(g, w, h, v + 1, v + gw + 1, v + gw);
                else
                    ferro_tri(g, w, h, v, v + gw, v + 1), ferro_tri(g, w, h, v + 1, v + gw, v + gw + 1);
            }
    }
}
static void ferro_bead(V3 c, float r, V3 v, float flat) {
    V3 o = ferro_spot(c), e = ferro_spot(add3(c, v, .02f));
    float px = ferro_f * o.z * r, dx = e.x - o.x, dy = e.y - o.y, l = hypotf(dx, dy), str = 1 + fminf(.55f, l / (px + 1) * .5f), kx = 2.f * ferro_q / CW, ky = 3.f * ferro_q / CH;
    dx = l > .01f ? dx / l : 1, dy = l > .01f ? dy / l : 0;
    float a = px * str, b = px / sqrtf(str), up = 1 - .35f * flat;
    int w = GW * 2 * ferro_q, h = GH * 3 * ferro_q, i0 = MAX(0, (int)((o.x - a) * kx)), i1 = MIN(w - 1, (int)((o.x + a) * kx)), j0 = MAX(0, (int)((o.y - a) * ky)), j1 = MIN(h - 1, (int)((o.y + a) * ky));
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float x = (i + .5f) / kx - o.x, y = ((j + .5f) / ky - o.y) / up, s = (x * dx + y * dy) / a, t = (y * dx - x * dy) / b, z = 1 - s * s - t * t;
            ferro_G *g = ferro_g + j * w + i;
            if (z <= 0 || g->w >= o.z)
                continue;
            z = sqrtf(z);
            float nx = s * dx - t * dy, ny = -(s * dy + t * dx);
            *g = (ferro_G){o.z, nx, ny * SP - z * CP, ny * CP + z * SP, c.z + r * ny + .4f, 1.5f};
        }
}

static void ferro_sky(V3 r, float tight, float key0, float *c) {
    static const V3 key = {.6335f, -.5340f, .5598f}, fill = {-.3470f, .8570f, .3810f};
    float up = r.z, glow = 1 / sq(1 + sq((up - .10f) / .20f)), high = step3(.1f, .9f, up);
    float floor0 = step3(.02f, -.10f, up) * (.10f + .09f * r.x * r.x - .05f * r.y);
    c[0] = .012f + .10f * glow + .05f * high + floor0 * .74f, c[1] = .016f + .125f * glow + .065f * high + floor0 * .92f, c[2] = .026f + .17f * glow + .095f * high + floor0 * 1.25f;
    float a = fabsf(r.x * key.x + r.y * key.y + r.z * key.z), m = (1 - .55f * step3(-.05f, .55f, up)) * tight, in = step3(.10f, -.30f, r.x + .35f * r.z - .20f), k = key0 * step3(.36f * m, .21f * m, a) * in + .36f * step3(1.0f, .15f, a) * step3(.50f, -.70f, r.x) * tight;
    c[0] += k * 1.30f, c[1] += k * 1.46f, c[2] += k * 1.68f;
    a = fabsf(r.x * fill.x + r.y * fill.y + r.z * fill.z), k = tight * step3(.25f * tight, .12f * tight, a) * step3(.35f, .70f, r.x) * step3(.75f, .35f, up);
    c[0] += k * .84f, c[1] += k * .47f, c[2] += k * .25f;
}
static void ferro_light(const ferro_G *g, V3 v, float *out) {
    V3 n = ferro_unit((V3){g->x, g->y, g->z});
    float open = fminf(g->o, 1);
    float nv = ferro_dot(n, v), k = 2 * nv;
    V3 r = {k * n.x - v.x, k * n.y - v.y, k * n.z - v.z};
    float fr = 1 - sat(nv), f2 = fr * fr, c[3];
    ferro_sky(r, (.16f + .84f * step3(.30f, .95f, g->h)) * (g->o > 1 ? .62f : 1), .15f + .85f * step3(.20f, .70f, g->h), c);
    float gain = (.66f + .34f * f2 * f2 * fr) * (.05f + .95f * open * open) * (.24f + .76f * step3(.20f, 1.35f, g->h)), rim = f2 * f2 * .30f * open + .55f * step3(.16f, .05f, g->h) * sat(.25f - .75f * n.x + .45f * n.y), dif = .035f * sat(-.55f * n.x - .25f * n.y + .70f * n.z) * open;
    c[0] = c[0] * gain + rim * .62f + dif * .8f, c[1] = c[1] * gain + rim * .71f + dif, c[2] = c[2] * gain + rim * .85f + dif * 1.3f;
    float l = c[0] * .32f + c[1] * .52f + c[2] * .16f, up = 1.05f / sqrtf(sqrtf(l + 1e-4f));
    out[0] += c[0] * up, out[1] += c[1] * up, out[2] += c[2] * up;
}
static V3 ferro_view(float x, float y) {
    float a = (x - ferro_cx) / ferro_f, b = (ferro_cy - y) / ferro_f;
    return ferro_unit((V3){-a, -(b * SP + CP), SP - b * CP});
}
static int ferro_pick(const float *lum, float mean, bool even, bool free0, int most, float want, float *gain) {
    float best = 1e9f, all = 0, per = 1 / (6 * mean * mean + 1e-4f);
    int pick = 1;
    for (int z = 0; z < 6; z++)
        all += lum[z] * lum[z];
    if (even) {
        for (int q = 2; q < most; q++)
            if (fabsf(ferro_ink[q][6] - want) < fabsf(ferro_ink[pick][6] - want))
                pick = q;
        *gain = 1 / ferro_ink[pick][6];
        return pick;
    }
    for (int q = 1; q < (free0 ? (int)sizeof ferro_set - 1 : most); q++) {
        const float *ink = ferro_ink[q];
        float a = 0;
        for (int z = 0; z < 6; z++)
            a += lum[z] * ink[z];
        float e = (all - a * a * ink[7]) * per + 2.2f * sq(ink[6] - want);
        if (e < best)
            best = e, pick = q;
    }
    *gain = 1 / ferro_ink[pick][6];
    return pick;
}
static void ferro_plane(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, a = (x - PW * .5f) / PW, b = (y - PH * .5f) / PH;
            Point g = ferro_ground(x, y, 0);
            float v = expf(-(sq((a + .03f) / .36f) + sq((b + .02f) / .42f))), band = expf(-sq((a * .80f + b * .42f + .26f) / .13f)) * step3(.52f, .10f, fabsf(b)), l = .050f + .27f * v + .13f * band;
            field[0][k] = l * .74f, field[1][k] = l * .92f, field[2][k] = l * 1.22f;
            field[3][k] = g.x, field[4][k] = g.y;
        }
}
static void ferro_paint(bool all) {
    const int q = ferro_q, wide = GW * 2 * q;
    int box[4] = {0, 0, GW - 1, GH - 1};
    float x0 = 1e9f, y0 = 1e9f, x1 = -1e9f, y1 = -1e9f, top = 4.6f;
    ferro_S *lists[2] = {ferro_s, ferro_b};
    for (int k = 0; k < 2; k++)
        for (int i = 0; i < (k ? ferro_act >= 0 ? FERRO_D : 0 : ferro_n); i++) {
            const ferro_S *s = lists[k] + i;
            if (k && s->st != 1 && s->st != 2)
                continue;
            for (int c = 0; c < 6; c++) {
                V3 p = ferro_spot((V3){s->p.x + (c & 1 ? REACH + .8f : -REACH - .8f), s->p.y + (c & 2 ? REACH + .6f : -REACH - .6f), c < 4 ? 0 : s->z + top});
                x0 = fminf(x0, p.x), x1 = fmaxf(x1, p.x), y0 = fminf(y0, p.y), y1 = fmaxf(y1, p.y);
            }
        }
    int now0[4] = {MAX(0, MIN(GW - 1, (int)(x0 / CW))), MAX(0, MIN(GH - 1, (int)(y0 / CH))), MAX(0, MIN(GW - 1, (int)(x1 / CW))), MAX(0, MIN(GH - 1, (int)(y1 / CH)))};
    if (!all)
        for (int k = 0; k < 4; k++)
            box[k] = k < 2 ? MIN(now0[k], ferro_old[k]) : MAX(now0[k], ferro_old[k]);
    memcpy(ferro_old, now0, sizeof now0);
    for (int j = box[1] * 3 * q; j < (box[3] + 1) * 3 * q; j++)
        memset(ferro_g + j * wide + box[0] * 2 * q, 0, (box[2] - box[0] + 1) * 2 * q * sizeof(ferro_G));
    for (int j = box[1] * 3; j < (box[3] + 1) * 3; j++)
        memset(ferro_r + j * GW * 2 + box[0] * 2, 0, (box[2] - box[0] + 1) * 2 * sizeof(ferro_G));
    ferro_mesh();
    for (int k = 0; ferro_act >= 0 && k < 2; k++)
        for (int i = 0; i < (k ? FERRO_D : ferro_n); i++) {
            const ferro_S *s = lists[k] + i;
            float grow = k ? 1 : 1 - s->a;
            if ((k ? s->st == 1 || s->st == 2 : s->st == 1 || (s->st == 2 && s->a < 1)) && grow > .02f)
                ferro_bead((V3){s->p.x, s->p.y, s->z}, k ? s->r : (.27f + .20f * s->r) * powf(grow, .4f), (V3){s->v.x, s->v.y, s->st == 1 ? s->vz : 0}, s->st == 2);
        }
    for (int j = box[1]; j <= box[3]; j++)
        for (int i = box[0]; i <= box[2]; i++) {
            int k = j * GW + i, hit = 0;
            float base[3] = {field[0][k], field[1][k], field[2][k]}, s[6][3], lum[6], C[3] = {0}, mean = 0;
            V3 v = ferro_view((i + .5f) * CW, (j + .5f) * CH);
            float n[6];
            for (int z = 0; z < 6; z++) {
                n[z] = 0, s[z][0] = s[z][1] = s[z][2] = 0;
                const ferro_G *g = ferro_g + (j * 3 + z / 2) * q * wide + (i * 2 + z % 2) * q;
                bool full = q == 2 && g[0].w > 0 && g[1].w > 0 && g[wide].w > 0 && g[wide + 1].w > 0;
                const ferro_G *far = g + wide + 1;
                if (full && fabsf(g->w - far->w) * ferro_d * ferro_d < .15f && g->x * far->x + g->y * far->y + g->z * far->z > .90f) {
                    ferro_G one = {g->w, g->x + far->x, g->y + far->y, g->z + far->z, (g->h + far->h) * .5f, (g->o + far->o) * .5f};
                    int x = (i * 2 + z % 2) * q, y = (j * 3 + z / 2) * q;
                    float over = one.w;
                    if (x > 2 && x < wide - 3 && y > 1 && y < GH * 3 * q - 3)
                        over = fmaxf(fmaxf(g[-3].w, g[3].w), fmaxf(g[-2 * wide].w, g[2 * wide].w));
                    ferro_light(&one, v, s[z]);
                    float cut = 1 - .80f * step3(.25f, .60f, (over - one.w) * ferro_d * ferro_d);
                    s[z][0] *= cut, s[z][1] *= cut, s[z][2] *= cut, n[z] = 1, hit++;
                    continue;
                }
                for (int e = 0; e < q * q; e += full ? 3 : 1) {
                    const ferro_G *h = g + e / q * wide + e % q;
                    if (h->w <= 0)
                        continue;
                    float c[3] = {0}, over = h->w;
                    int at = (int)(h - ferro_g), x = at % wide, y = at / wide;
                    if (x > 2 && x < wide - 3 && y > 1 && y < GH * 3 * q - 3)
                        over = fmaxf(fmaxf(h[-3].w, h[3].w), fmaxf(h[-2 * wide].w, h[2 * wide].w));
                    ferro_light(h, v, c);
                    float cut = 1 - .80f * step3(.25f, .60f, (over - h->w) * ferro_d * ferro_d);
                    s[z][0] += c[0] * cut, s[z][1] += c[1] * cut, s[z][2] += c[2] * cut, n[z]++;
                }
                if (n[z] > 0) {
                    float in = 1 / n[z];
                    s[z][0] *= in, s[z][1] *= in, s[z][2] *= in, n[z] = full ? 1 : n[z] / (q * q), hit++;
                }
            }
            if (hit < 6 || n[0] + n[1] + n[2] + n[3] + n[4] + n[5] < 5.9f) {
                ferro_C c = ferro_look(field[3][k] - .45f, field[4][k] + .30f);
                float dark = 1 - .82f * step3(0, 1.15f, c.s), o[3] = {0}, m = 0;
                for (int z = 0; z < 6; z++) {
                    const ferro_G *h = ferro_r + (j * 3 + z / 2) * GW * 2 + i * 2 + z % 2;
                    if (h->w <= 0)
                        continue;
                    float c0[3] = {0}, fade = .62f * expf(-h->h * .75f);
                    ferro_light(h, (V3){v.x, v.y, -v.z}, c0);
                    m += 1 / 6.f, o[0] += c0[0] * fade / 6, o[1] += c0[1] * fade / 6, o[2] += c0[2] * fade / 6;
                }
                dark *= 1 - .45f * m;
                for (int z = 0; z < 3; z++)
                    base[z] = base[z] * dark + fminf(o[z], .5f);
            }
            float most = 0, least = 9;
            for (int z = 0; z < 6; z++) {
                for (int e = 0; e < 3; e++)
                    s[z][e] = mixf(base[e], s[z][e], n[z]);
                tone(&s[z][0], &s[z][1], &s[z][2]);
                lum[z] = s[z][0] * .32f + s[z][1] * .52f + s[z][2] * .16f, mean += lum[z] / 6, most = fmaxf(most, lum[z]), least = fminf(least, lum[z]);
                for (int e = 0; e < 3; e++)
                    C[e] += s[z][e] / 6;
            }
            bool even = most - least < .40f * mean + .02f;
            float gain, want = hit ? .20f + (.13f + .20f * sqrtf(mean)) * hit / 6 : .185f + .22f * mean + .012f * (grain[k] - .5f);
            int pick = ferro_pick(lum, mean, even, hit && !even, hit ? 15 : 3, want, &gain);
            gain *= hit ? .85f : .60f;
            float R = C[0] * gain, G = C[1] * gain, B = C[2] * gain;
            tone(&R, &G, &B);
            cell(i, j, ferro_set[pick], R, G, B);
        }
}

static void ferro(bool first) {
    float dt = lg_clock(first);
    if (first) {
        U = fminf(PH * .108f, PW * .066f), ferro_f = PH * 2.57f, ferro_d = ferro_f / U, ferro_cx = PW * .5f, ferro_cy = PH * .5f, ferro_q = U > 120 ? 1 : 2;
        Point a = ferro_ground(0, 0, 0), b = ferro_ground(PW, PH, 0);
        ferro_x0 = a.x - 1.5f, ferro_y0 = b.y - 1.5f, ferro_gw = (int)(-2 * ferro_x0 / GS) + 2, ferro_gh = (int)((a.y + 1.5f - ferro_y0) / GS) + 2;
        size_t n = (size_t)GW * GH * 6, m = (size_t)ferro_gw * ferro_gh;
        free(ferro_g), free(ferro_r), free(ferro_c), free(ferro_v);
        ferro_g = calloc(n * ferro_q * ferro_q, sizeof *ferro_g), ferro_r = calloc(n, sizeof *ferro_r), ferro_c = calloc(m, sizeof *ferro_c), ferro_v = calloc(m, sizeof *ferro_v);
        if (!ferro_g || !ferro_r || !ferro_c || !ferro_v)
            exit(1);
        ferro_box[0] = ferro_box[1] = 0, ferro_box[2] = ferro_gw - 1, ferro_box[3] = ferro_gh - 1;
        for (int k = 0; k < (int)sizeof ferro_set - 1; k++) {
            ferro_ink[k][6] = ferro_ink[k][7] = 0;
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[ferro_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                ferro_ink[k][z] = .172f + .828f * sum / (16 * 255.f), ferro_ink[k][6] += ferro_ink[k][z] / 6, ferro_ink[k][7] += sq(ferro_ink[k][z]);
            }
            ferro_ink[k][7] = 1 / ferro_ink[k][7];
        }
        ferro_n = 0;
        memset(ferro_s, 0, sizeof ferro_s), memset(ferro_b, 0, sizeof ferro_b);
        for (int j = -4; j <= 4; j++)
            for (int i = -6; i <= 6; i++) {
                float x = i + .5f * j, y = j * .866f, r = hypotf(x, y), s = 1, c = cosf(.10f), d = sinf(.10f), w = rand1(ferro_n * 5 + 3) * tau, e = .05f * sat(r);
                if (r > 2.7f)
                    continue;
                if (r > 2.2f) {
                    float a = atan2f(y, x), b = (floorf(a / (tau / 12)) + .5f) * tau / 12;
                    a = mixf(a, b, .6f), x = cosf(a) * 2.6f, y = sinf(a) * 2.6f;
                }
                ferro_S *t = ferro_s + ferro_n++;
                t->lat = P((x * c - y * d) * s + cosf(w) * e, (x * d + y * c) * s + sinf(w) * e), t->jit = 1 + .16f * (rand1(ferro_n * 5 + 4) - .5f) * sat(r), t->r = rand1(ferro_n * 5 + 6), t->a = 1;
            }
        ferro_lo = -20, ferro_hi = 20;
        for (float y = 20; y > -20; y -= .01f) {
            if (ferro_spot((V3){0, y - 3.5f, 0}).y < PH * .985f)
                ferro_lo = y;
            if (fminf(ferro_spot((V3){0, y + 3.55f, 0}).y, fminf(ferro_spot((V3){0, y + .2f, 3.45f}).y, ferro_spot((V3){0, y + 1.7f, 2.3f}).y)) < PH * .07f)
                ferro_hi = y;
        }
        ferro_hi = fmaxf(ferro_hi, ferro_lo);
        ferro_was = P(mx, my), ferro_act = -1, ferro_end = ferro_wish = ferro_clock = 0, ferro_trail_n = 0, ferro_burst = 0, ferro_rest = 5;
        ferro_plane(), ferro_step(.001f), ferro_paint(true);
        return;
    }
    bool shake = ferro_shaken(dt);
    if (mx != ferro_was.x || my != ferro_was.y)
        ferro_was = P(mx, my), ferro_rest = 0, ferro_done = false;
    if (shake)
        ferro_boom();
    if (ferro_done)
        return;
    for (float left = dt; left > 1e-5f && !ferro_done; left -= .0167f)
        ferro_step(fminf(left, .0167f));
    ferro_paint(false);
}
#undef U
#undef SP
#undef CP
#undef GS
#undef RIM
#undef REACH
#undef RINGS
#undef ARCS
#undef FERRO_N
#undef FERRO_D
