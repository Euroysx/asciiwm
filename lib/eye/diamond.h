#define N 76
#define NODES 7000
#define DOT diamond_dot
#define UNIT diamond_unit
#define FANS 160
#define HUES 7
typedef struct {
    int n;
    float x[N], y[N], z[N], w[N];
    unsigned char cut[N];
    V3 at, out, axis, far[150], tip[150][2];
    unsigned char side[150][2];
    int edges, corners;
    float r;
} diamond_Solid;
typedef struct {
    float m[9];
    V3 o;
} diamond_Pose;
typedef struct {
    V3 d;
    float c[3], left;
    int deep, n;
    short kid[N];
    unsigned char id[N];
    float x[N], y[N], z[N], w[N];
} diamond_Node;
typedef struct {
    float r, g, b, t;
    short id;
} diamond_Px;
typedef struct {
    uint32_t key;
    float w, goal, sum, len, a[HUES], p[HUES];
    V3 at;
} diamond_Fan;
static const float diamond_hue[HUES][3] = {{1, .07f, .05f}, {1, .38f, .02f}, {1, .84f, .05f}, {.10f, 1, .22f}, {.05f, .80f, 1}, {.12f, .28f, 1}, {.62f, .12f, 1}};
static const char diamond_set[] = " .:-=+*%#&8@'`,;\"~^/\\|!";
static float diamond_ink[sizeof diamond_set][7], diamond_norm[sizeof diamond_set];
static diamond_Solid diamond_solid[18];
static diamond_Node *diamond_pool;
static int diamond_used, diamond_wide, diamond_fans, diamond_goals, diamond_past;
static diamond_Px *diamond_px;
static float *diamond_ray6, *diamond_rgb, *diamond_line;
static char *diamond_mark;
static diamond_Fan diamond_fan[FANS], diamond_aim[FANS];
static float diamond_u, diamond_cx, diamond_cy, diamond_pose[3], diamond_vel[3], diamond_wish, diamond_burst, diamond_x, diamond_y, diamond_front, diamond_now;
static float diamond_log[128][3], diamond_in[2];
static V3 diamond_lamp;
static bool diamond_calm;
static int diamond_box[4];

static float diamond_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 diamond_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(DOT(a, a) + 1e-14f)); }
static V3 diamond_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 diamond_polar(float a, float r, float z) { return (V3){r * cosf(a), r * sinf(a), z}; }
static V3 diamond_to(const float *m, V3 v) { return (V3){m[0] * v.x + m[1] * v.y + m[2] * v.z, m[3] * v.x + m[4] * v.y + m[5] * v.z, m[6] * v.x + m[7] * v.y + m[8] * v.z}; }
static V3 diamond_from(const float *m, V3 v) { return (V3){m[0] * v.x + m[3] * v.y + m[6] * v.z, m[1] * v.x + m[4] * v.y + m[7] * v.z, m[2] * v.x + m[5] * v.y + m[8] * v.z}; }
static void diamond_plane(diamond_Solid *s, V3 a, V3 b, V3 c, V3 in, int cut) {
    V3 n = UNIT(diamond_cross(add3(b, a, -1), add3(c, a, -1)));
    float w = DOT(n, a);
    if (DOT(n, in) > w)
        n = (V3){-n.x, -n.y, -n.z}, w = -w;
    int k = s->n++;
    s->x[k] = n.x, s->y[k] = n.y, s->z[k] = n.z, s->w[k] = w, s->cut[k] = cut;
}
static void diamond_corners(diamond_Solid *s) {
    V3 sum = {0}, *far = s->far;
    int m = 0;
    for (int a = 0; a < s->n; a++)
        for (int b = a + 1; b < s->n; b++)
            for (int c = b + 1; c < s->n; c++) {
                V3 A = {s->x[a], s->y[a], s->z[a]}, B = {s->x[b], s->y[b], s->z[b]}, C = {s->x[c], s->y[c], s->z[c]}, q = diamond_cross(B, C);
                float d = DOT(A, q);
                if (fabsf(d) < 1e-4f)
                    continue;
                V3 p = add3(add3(add3((V3){0}, q, s->w[a] / d), diamond_cross(C, A), s->w[b] / d), diamond_cross(A, B), s->w[c] / d);
                bool in = true;
                for (int k = 0; in && k < s->n; k++)
                    in = s->x[k] * p.x + s->y[k] * p.y + s->z[k] * p.z < s->w[k] + 1e-4f;
                for (int k = 0; in && k < m; k++)
                    in = fabsf(far[k].x - p.x) + fabsf(far[k].y - p.y) + fabsf(far[k].z - p.z) > 1e-3f;
                if (!in || m >= 150)
                    continue;
                far[m++] = p, sum = add3(sum, p, 1);
            }
    s->at = add3((V3){0}, sum, 1.f / MAX(m, 1)), s->r = 0, s->corners = m;
    for (int k = 0; k < m; k++) {
        V3 d = add3(far[k], s->at, -1);
        s->r = fmaxf(s->r, sqrtf(DOT(d, d)));
    }
    for (int a = 0; a < s->n; a++)
        for (int b = a + 1; b < s->n; b++) {
            int got = 0;
            V3 e[2];
            for (int k = 0; k < m && got < 2; k++)
                if (s->x[a] * far[k].x + s->y[a] * far[k].y + s->z[a] * far[k].z > s->w[a] - 1e-3f && s->x[b] * far[k].x + s->y[b] * far[k].y + s->z[b] * far[k].z > s->w[b] - 1e-3f)
                    e[got++] = far[k];
            if (got == 2 && s->edges < 150)
                s->tip[s->edges][0] = e[0], s->tip[s->edges][1] = e[1], s->side[s->edges][0] = a, s->side[s->edges++][1] = b;
        }
}
static void diamond_cut(void) {
    const float q = tau / 16, g = .032f, hc = .355f, rt = .56f, rs = .765f, hp = .875f, rq = .235f;
    const float tb = (hc - g) / (1 - rt), zs = hc - tb * (rs * cosf(q) - rt), zq = -hp + (hp - g) * rq * cosf(q);
    V3 o = {0, 0, 0}, top = {0, 0, hc}, low = {0, 0, -hp};
    memset(diamond_solid, 0, sizeof diamond_solid);
    diamond_Solid *all = diamond_solid;
    diamond_plane(all, diamond_polar(0, rt, hc), diamond_polar(2 * q, rt, hc), diamond_polar(5 * q, rt, hc), o, 0);
    diamond_plane(all + 1, diamond_polar(0, rt, hc), diamond_polar(2 * q, rt, hc), diamond_polar(5 * q, rt, hc), o, 0);
    all[1].out = (V3){0, 0, .52f}, all[1].axis = UNIT((V3){1, .3f, .2f});
    for (int k = 0; k < 8; k++) {
        float a = 2 * k * q, b = a + q;
        V3 T0 = diamond_polar(a, rt, hc), T1 = diamond_polar(a + 2 * q, rt, hc), S = diamond_polar(b, rs, zs), G0 = diamond_polar(a, 1, g), G1 = diamond_polar(b, 1, g), G2 = diamond_polar(a + 2 * q, 1, g);
        V3 D0 = diamond_polar(a, 1, -g), D1 = diamond_polar(b, 1, -g), D2 = diamond_polar(a - q, 1, -g), Q = diamond_polar(b, rq, zq), Q0 = diamond_polar(a - q, rq, zq);
        diamond_Solid *c = all + 2 + k, *p = all + 10 + k;
        V3 ci = diamond_polar(b, .6f, .12f), pi = diamond_polar(a, .4f, -.2f);
        for (int w = 0; w < 2; w++) {
            diamond_Solid *s = w ? c : all;
            diamond_plane(s, T0, T1, S, w ? ci : o, 0);
            diamond_plane(s, T0, S, G0, w ? ci : o, 0);
            diamond_plane(s, S, G0, G1, w ? ci : o, 0);
            diamond_plane(s, S, G1, G2, w ? ci : o, 0);
            diamond_plane(s, G0, G1, D0, w ? ci : o, 0);
            diamond_plane(s, G1, G2, D1, w ? ci : o, 0);
            s = w ? p : all;
            diamond_plane(s, low, D0, Q, w ? pi : o, 0);
            diamond_plane(s, D0, D1, Q, w ? pi : o, 0);
            diamond_plane(s, D0, D2, Q0, w ? pi : o, 0);
        }
        diamond_plane(c, T1, S, G2, ci, 0);
        diamond_plane(c, o, top, T0, ci, 1), diamond_plane(c, o, top, T1, ci, 1), diamond_plane(c, o, T0, T1, ci, 1);
        diamond_plane(c, o, (V3){1, 0, 0}, (V3){0, 1, 0}, ci, 1);
        diamond_plane(p, G0, G1, D0, pi, 0), diamond_plane(p, G0, diamond_polar(a - q, 1, g), D0, pi, 0);
        diamond_plane(p, o, low, D1, pi, 1), diamond_plane(p, o, low, D2, pi, 1), diamond_plane(p, o, (V3){1, 0, 0}, (V3){0, 1, 0}, pi, 1);
        diamond_plane(all + 1, o, T0, T1, (V3){0, 0, .3f}, 1);
        c->out = add3(diamond_polar(b, .50f, 0), (V3){0, 0, 1}, .17f), p->out = add3(diamond_polar(a, .36f, 0), (V3){0, 0, 1}, -.30f);
        c->axis = UNIT((V3){rand1(k * 5 + 1) - .5f, rand1(k * 5 + 2) - .5f, .4f}), p->axis = UNIT((V3){rand1(k * 7 + 61) - .5f, rand1(k * 7 + 62) - .5f, -.4f});
    }
    for (int k = 0; k < 18; k++)
        diamond_corners(all + k);
}

static void diamond_turned(float *m, float spin, float tilt, float roll) {
    float c = cosf(spin), s = sinf(spin), a = cosf(tilt), b = sinf(tilt), p = cosf(roll), q = sinf(roll);
    const float x[3] = {c, -s, 0}, y[3] = {s * b, c * b, a}, z[3] = {-s * a, -c * a, b};
    for (int k = 0; k < 3; k++)
        m[k] = p * x[k] + q * y[k], m[3 + k] = p * y[k] - q * x[k], m[6 + k] = z[k];
}
static void diamond_place(diamond_Pose *to, const float *m, const diamond_Solid *s, float open, float turn) {
    float c = cosf(turn), n = sinf(turn), v = 1 - c, r[9];
    V3 a = s->axis;
    const float k[9] = {c + a.x * a.x * v, a.x * a.y * v - a.z * n, a.x * a.z * v + a.y * n, a.y * a.x * v + a.z * n, c + a.y * a.y * v, a.y * a.z * v - a.x * n, a.z * a.x * v - a.y * n, a.z * a.y * v + a.x * n, c + a.z * a.z * v};
    for (int i = 0; i < 3; i++)
        for (int j = 0; j < 3; j++)
            r[i * 3 + j] = m[i * 3] * k[j] + m[i * 3 + 1] * k[3 + j] + m[i * 3 + 2] * k[6 + j];
    memcpy(to->m, r, sizeof r);
    to->o = add3(diamond_to(m, add3(s->at, s->out, open)), diamond_to(r, s->at), -1);
}
static float diamond_bar(float x, float a, float b, float soft) { return step3(a - soft, a + soft, x) * step3(b + soft, b - soft, x); }
static float diamond_env(V3 d, int hue) {
    static const float cool[3] = {.80f, .97f, 1.04f}, white[3] = {1, 1, 1}, cyan[3] = {.56f, .90f, 1.03f};
    float a = fmaxf(0, DOT(d, diamond_lamp)), a2 = a * a, a4 = a2 * a2, a8 = a4 * a4, a16 = a8 * a8, a64 = sq(sq(a16));
    float key = 2.4f * a64 + (.95f + .4f * diamond_front) * a8 + (.16f + .34f * diamond_front) * a2;
    float left = diamond_bar(d.x, -.90f, -.42f, .10f) * diamond_bar(d.y, -.55f, .75f, .2f) * step3(-.3f, .1f, d.z);
    float over = diamond_bar(d.y, .42f, .90f, .10f) * diamond_bar(d.x, -.35f, .70f, .15f) * step3(-.4f, .0f, d.z);
    float room = .06f + .17f * sat(-d.y * 1.2f) + .20f * sq(sat(d.y * .5f + .5f)) + .10f * sat(d.z) * step3(.97f, .85f, d.z);
    return key * white[hue] + left * .85f * cyan[hue] + over * 1.15f * cool[hue] + room * cyan[hue];
}
static float diamond_out(V3 d, V3 n, float ior, V3 *to) {
    float c = DOT(d, n), k = 1 - ior * ior * (1 - c * c);
    if (k <= 0)
        return 0;
    k = sqrtf(k);
    *to = add3(add3((V3){0}, d, ior), n, k - ior * c);
    float f = 1 - k, f2 = f * f;
    return .828f * (1 - f2 * f2 * f);
}
static V3 diamond_enter(V3 d, V3 n, float ior, float *pass) {
    float c = -DOT(d, n), e = 1 / ior, k = sqrtf(1 - e * e * (1 - c * c)), f = 1 - sat(c), f2 = f * f;
    *pass = .828f * (1 - f2 * f2 * f);
    return add3(add3((V3){0}, d, e), n, e * c - k);
}
static void diamond_face(const diamond_Solid *s, V3 d, diamond_Node *o) {
    int n = 0;
    for (int k = 0; k < s->n; k++) {
        float v = s->x[k] * d.x + s->y[k] * d.y + s->z[k] * d.z;
        if (v > 1e-5f)
            v = 1 / v, o->x[n] = s->x[k] * v, o->y[n] = s->y[k] * v, o->z[n] = s->z[k] * v, o->w[n] = s->w[k] * v, o->id[n++] = k;
    }
    while (n & 3 || !n)
        o->x[n] = o->y[n] = o->z[n] = 0, o->w[n] = 1e8f, o->id[n++] = 0;
    o->n = n;
}
static int diamond_node(const diamond_Solid *s, V3 d, const float *c, float left, int deep) {
    if (diamond_used >= NODES)
        return -1;
    diamond_Node *o = diamond_pool + diamond_used;
    o->d = d, o->left = left, o->deep = deep;
    memcpy(o->c, c, sizeof o->c);
    if (deep < 9) {
        memset(o->kid, -1, sizeof o->kid);
        diamond_face(s, d, o);
    }
    return diamond_used++;
}
static int diamond_hit(const diamond_Node *o, V3 p, float *t) {
    float v[N], best = 1e9f;
    const int m = o->n;
    for (int k = 0; k < m; k++)
        v[k] = o->w[k] - o->x[k] * p.x - o->y[k] * p.y - o->z[k] * p.z;
    for (int k = 0; k < m; k++)
        best = fminf(best, v[k]);
    int at = 0;
    while (at < m - 1 && v[at] != best)
        at++;
    *t = best;
    return o->id[at];
}
static const float *diamond_inside(const diamond_Solid *s, const diamond_Pose *f, short *root, V3 p, int k, float glow) {
    static const float ior[3] = {2.33f, 2.42f, 2.54f}, none[3] = {0};
    V3 n = {s->x[k], s->y[k], s->z[k]}, d = {-f->m[6], -f->m[7], -f->m[8]};
    if (root[k] < 0) {
        float c[3], pass;
        V3 in = diamond_enter(d, n, ior[1], &pass), back = diamond_to(f->m, add3(d, n, -2 * DOT(d, n)));
        for (int h = 0; h < 3; h++)
            c[h] = (1 - pass) * diamond_env(back, h);
        root[k] = diamond_node(s, in, c, pass, 0);
        if (root[k] < 0)
            return none;
    }
    diamond_Node *o = diamond_pool + root[k];
    while (o->deep < 9) {
        float t;
        int q = diamond_hit(o, p, &t);
        p = add3(p, o->d, t);
        if (o->kid[q] < 0) {
            V3 m = {s->x[q], s->y[q], s->z[q]}, back = add3(o->d, m, -2 * DOT(o->d, m)), to;
            float c[3], keep = 1;
            for (int h = 0; h < 3; h++) {
                float pass = diamond_out(o->d, m, ior[h], &to);
                c[h] = o->c[h] + (pass > 0 ? o->left * pass * diamond_env(diamond_to(f->m, to), h) : 0);
                if (s->cut[q])
                    c[h] += o->left * glow * (.25f + 1.9f * diamond_hue[((int)(s - diamond_solid) * 3 + q * 2) % HUES][h]);
                if (h == 1)
                    keep = 1 - pass;
            }
            float left = o->left * keep;
            bool end = o->deep >= 3 || left < .07f;
            if (end)
                c[0] += left * .20f, c[1] += left * .32f, c[2] += left * .37f;
            int kid = diamond_node(s, back, c, left, end ? 9 : o->deep + 1);
            if (kid < 0)
                return o->c;
            o->kid[q] = kid;
        }
        o = diamond_pool + o->kid[q];
    }
    return o->c;
}
static float diamond_curve(float l) { return l < 1e-4f ? 1 : 2.4f * powf(l, .40f); }
static void diamond_draw(int which, const diamond_Pose *f, float open, float part, int *box) {
    const diamond_Solid *s = diamond_solid + which;
    V3 at = add3(diamond_to(f->m, s->at), f->o, 1);
    float u = diamond_u, r = s->r * u + 2, cx = diamond_cx + at.x * u, cy = diamond_cy - at.y * u;
    int i0 = MAX(0, (int)((cx - r) * 2 / CW)), i1 = MIN(GW * 2 - 1, (int)((cx + r) * 2 / CW)), j0 = MAX(0, (int)((cy - r) * 3 / CH)), j1 = MIN(GH * 3 - 1, (int)((cy + r) * 3 / CH));
    if (i1 < i0 || j1 < j0)
        return;
    box[0] = MIN(box[0], i0 / 2), box[1] = MIN(box[1], j0 / 3), box[2] = MAX(box[2], i1 / 2), box[3] = MAX(box[3], j1 / 3);
    float c0[2][N], gx0[2][N], gy0[2][N], glow = open * .062f;
    int id[2][N], n[2] = {0, 0};
    short root[N];
    V3 lamp = diamond_from(f->m, diamond_lamp), ex = {f->m[0], f->m[1], f->m[2]}, ey = {f->m[3], f->m[4], f->m[5]}, ez = {-f->m[6], -f->m[7], -f->m[8]}, o = diamond_from(f->m, (V3){-f->o.x, -f->o.y, -f->o.z});
    for (int k = 0; k < s->n; k++) {
        V3 q = {s->x[k], s->y[k], s->z[k]};
        float d = DOT(q, ez);
        d = fabsf(d) < 1e-4f ? 1e-4f : d;
        int b = d > 0, e = n[b]++;
        id[b][e] = k, c0[b][e] = (s->w[k] - DOT(q, o)) / d, gx0[b][e] = -DOT(q, ex) / d / u, gy0[b][e] = DOT(q, ey) / d / u;
        root[k] = -1;
    }
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float X = (i + .5f) * CW * .5f - diamond_cx, Y = (j + .5f) * CH / 3.f - diamond_cy, in = -1e9f, out = 1e9f, t[N];
            if (sq(X + diamond_cx - cx) + sq(Y + diamond_cy - cy) > r * r)
                continue;
            for (int k = 0; k < n[1]; k++)
                out = fminf(out, c0[1][k] + gx0[1][k] * X + gy0[1][k] * Y);
            for (int k = 0; k < n[0]; k++)
                t[k] = c0[0][k] + gx0[0][k] * X + gy0[0][k] * Y;
            int a = 0;
            for (int k = 0; k < n[0]; k++)
                if (t[k] > in)
                    in = t[k], a = k;
            diamond_Px *p = diamond_px + j * diamond_wide + i;
            if (in >= out || (part >= 1 && p->id >= 0 && p->t <= in))
                continue;
            float wx0 = X / u, wy0 = -Y / u;
            V3 q = add3(add3(add3(o, ex, wx0), ey, wy0), ez, in);
            int k = id[0][a];
            const float *c = diamond_inside(s, f, root, q, k, glow);
            float rim = sat(1 - (out - in) * 7) * .22f, face = .10f * sat(s->x[k] * lamp.x + s->y[k] * lamp.y + s->z[k] * lamp.z), l = .3f * c[0] + .45f * c[1] + .25f * c[2];
            float up = diamond_curve(l);
            diamond_Px v = {fmaxf(0, l + (c[0] - l) * 1.45f) * up + rim * .72f + face * .7f, fmaxf(0, l + (c[1] - l) * 1.45f) * up + rim * .96f + face, fmaxf(0, l + (c[2] - l) * 1.45f) * up + rim * 1.04f + face * 1.1f, in, which ? N + which * 14 + k : k};
            if (s->cut[k])
                v.r += glow * .3f, v.g += glow * .5f, v.b += glow * .6f;
            if (part < 1)
                v.r = mixf(p->r, v.r, part), v.g = mixf(p->g, v.g, part), v.b = mixf(p->b, v.b, part), v.id = p->id >= 0 ? p->id : v.id;
            *p = v;
        }
}

static void diamond_score(float x0, float y0, float x1, float y1, float s0, float s1, const diamond_Pose *f, float z0, float z1) {
    static const char way[] = "/|\\";
    float dx = x1 - x0, dy = y1 - y0, l = hypotf(dx, dy);
    if (l < 2)
        return;
    bool flat = fabsf(dy) < fabsf(dx) * .62f;
    char ch = fabsf(dx) < fabsf(dy) * .22f ? way[1] : dx * dy < 0 ? way[0] : way[2];
    float lo = flat ? fminf(x0, x1) / CW : fminf(y0, y1) / CH, hi = flat ? fmaxf(x0, x1) / CW : fmaxf(y0, y1) / CH;
    int a0 = MAX(0, (int)ceilf(lo - .5f)), a1 = MIN((flat ? GW : GH) - 1, (int)floorf(hi - .5f));
    for (int a = a0; a <= a1; a++) {
        float t = flat ? ((a + .5f) * CW - x0) / dx : ((a + .5f) * CH - y0) / dy, y = y0 + dy * t, x = x0 + dx * t;
        int i = flat ? a : (int)floorf(x / CW), j = flat ? (int)floorf((y + (f ? -.6f : 1.5f)) / CH) : a;
        char c = ch;
        if (flat) {
            float in = y + 1.5f - j * CH;
            c = f ? '-' : in < 6.2f ? '"' : s0 > 2 ? '=' : '-';
        }
        if (i < 0 || j < 0 || i >= GW || j >= GH)
            continue;
        int k = j * GW + i;
        float s = mixf(s0, s1, t);
        const diamond_Px *p = diamond_px + (size_t)(j * 3 + 1) * diamond_wide + i * 2, *q = p + 1;
        if (f ? p->id < 0 || q->id < 0 || p->t < mixf(z0, z1, t) - .06f : s0 <= 2 && (p->id >= 0 || q->id >= 0))
            continue;
        if (s > diamond_line[k])
            diamond_line[k] = s, diamond_mark[k] = c;
    }
}
static void diamond_edges(int which, const diamond_Pose *f, float part) {
    const diamond_Solid *s = diamond_solid + which;
    for (int e = 0; e < s->edges; e++) {
        V3 n[2], p[2];
        for (int k = 0; k < 2; k++) {
            int q = s->side[e][k];
            n[k] = diamond_to(f->m, (V3){s->x[q], s->y[q], s->z[q]}), p[k] = add3(diamond_to(f->m, s->tip[e][k]), f->o, 1);
        }
        if (n[0].z <= 0 && n[1].z <= 0)
            continue;
        bool rim = n[0].z <= 0 || n[1].z <= 0;
        float bend = 1 - DOT(n[0], n[1]), l = (rim ? .62f : .34f + .5f * sat(bend * 5)) * part;
        V3 h = UNIT(add3(add3(n[0], n[1], 1), (V3){0, 0, 1}, 0));
        l *= .72f + .75f * sq(sat(DOT(h, diamond_lamp)));
        diamond_score(diamond_cx + p[0].x * diamond_u, diamond_cy - p[0].y * diamond_u, diamond_cx + p[1].x * diamond_u, diamond_cy - p[1].y * diamond_u, l, l, f, -p[0].z, -p[1].z);
    }
}

static void diamond_streak(float x, float y, float dx, float dy, float len, float wide, float grow, const float *rgb, float amp, float fall) {
    float ax = fabsf(dx) / CW, ay = fabsf(dy) / CH;
    bool flat = ax > ay;
    float x1 = x + dx * len, y1 = y + dy * len, most = wide + grow * len + 6;
    int a0 = flat ? (int)floorf(fminf(x, x1) / CW) - 1 : (int)floorf(fminf(y, y1) / CH) - 1, a1 = flat ? (int)(fmaxf(x, x1) / CW) + 1 : (int)(fmaxf(y, y1) / CH) + 1;
    a0 = MAX(a0, 0), a1 = MIN(a1, (flat ? GW : GH) - 1);
    float reach = flat ? most / fabsf(dx) / CH + .5f : most / fabsf(dy) / CW + .5f;
    for (int a = a0; a <= a1; a++) {
        float mid = flat ? (y + ((a + .5f) * CW - x) * dy / dx) / CH - .5f : (x + ((a + .5f) * CH - y) * dx / dy) / CW - .5f;
        int b0 = MAX(0, (int)ceilf(mid - reach)), b1 = MIN((flat ? GH : GW) - 1, (int)floorf(mid + reach));
        for (int b = b0; b <= b1; b++) {
            int i = flat ? a : b, j = flat ? b : a, k = j * GW + i;
            float px = (i + .5f) * CW - x, py = (j + .5f) * CH - y, s = px * dx + py * dy, d = px * dy - py * dx;
            if (s < -8 || s > len)
                continue;
            float w = wide + grow * fmaxf(s, 0), z = 1 - fmaxf(s, 0) / len, f = amp * (fall > 0 ? z : 1) * wide / w * 1.0f, all = 0, inv = 1 / (w * w);
            for (int q = 0; q < 6; q++) {
                float ox = (q & 1 ? 1.75f : -1.75f), oy = (q / 2 - 1) * 4.f, e = d + ox * dy - oy * dx, l = s + ox * dx + oy * dy, v = 1 - e * e * inv;
                if (v <= 0 || l < 0)
                    continue;
                v = f * v * v, all += v;
                diamond_ray6[k * 6 + q] += v * (.30f * rgb[0] + .45f * rgb[1] + .25f * rgb[2] + .15f);
            }
            all /= 6;
            diamond_rgb[k * 3] += rgb[0] * all, diamond_rgb[k * 3 + 1] += rgb[1] * all, diamond_rgb[k * 3 + 2] += rgb[2] * all;
        }
    }
}

static void diamond_goal(float *g) {
    float x = tanhf(1.5f * (mx - PW * .5f) / (PW * .5f)) / .905f, y = tanhf(1.4f * (my - PH * .5f) / (PH * .5f)) / .885f;
    g[0] = .20f + .436f * x, g[1] = .40f + .13f * y, g[2] = .17f * x;
}
static void diamond_look(void) {
    float x = mx - diamond_cx, y = diamond_cy + .10f * diamond_u - my, r = hypotf(x, y) + 1e-3f, s = .955f * step3(0, 1.12f, r / diamond_u);
    diamond_lamp = (V3){x / r * s, y / r * s, sqrtf(1 - s * s)};
    diamond_front = 1 - step3(.35f, 1.15f, r / diamond_u);
}
static void diamond_trace(const float *m) {
    static const float ior[HUES] = {2.26f, 2.31f, 2.365f, 2.42f, 2.48f, 2.55f, 2.63f};
    const diamond_Solid *s = diamond_solid;
    V3 way = {-diamond_lamp.x, -diamond_lamp.y, -diamond_lamp.z}, d = diamond_from(m, way), a = UNIT(fabsf(d.z) < .9f ? diamond_cross(d, (V3){0, 0, 1}) : diamond_cross(d, (V3){1, 0, 0})), b = diamond_cross(d, a);
    float wide = mixf(.20f, .74f, diamond_front), flat = hypotf(way.x, way.y) + 1e-4f;
    static diamond_Node way0;
    diamond_goals = 0;
    bool set = false;
    float rim[64][4];
    int rims = 0;
    for (int e = 0; e < s->edges && rims < 64; e++) {
        int p = s->side[e][0], q = s->side[e][1];
        if ((m[6] * s->x[p] + m[7] * s->y[p] + m[8] * s->z[p] > 0) == (m[6] * s->x[q] + m[7] * s->y[q] + m[8] * s->z[q] > 0))
            continue;
        V3 a0 = diamond_to(m, s->tip[e][0]), b0 = diamond_to(m, s->tip[e][1]);
        rim[rims][0] = a0.x, rim[rims][1] = a0.y, rim[rims][2] = b0.x - a0.x, rim[rims++][3] = b0.y - a0.y;
    }
    for (int n = 0; n < 40; n++) {
        float r = sqrtf((n + .5f) / 40), w0 = expf(-1.6f * r * r), g = n * 2.39996f, in = -1e9f, out = 1e9f, pass;
        V3 p = add3(add3(add3((V3){0, 0, .02f}, d, -3), a, wide * r * cosf(g)), b, wide * r * sinf(g));
        int path[6], at = 0;
        for (int k = 0; k < s->n; k++) {
            float v = s->x[k] * d.x + s->y[k] * d.y + s->z[k] * d.z, t = (s->w[k] - s->x[k] * p.x - s->y[k] * p.y - s->z[k] * p.z) / (fabsf(v) < 1e-5f ? 1e-5f : v);
            if (v < 0 && t > in)
                in = t, at = k;
            else if (v >= 0)
                out = fminf(out, t);
        }
        if (in >= out)
            continue;
        p = add3(p, d, in), path[0] = at;
        if (!set) {
            V3 e = diamond_to(m, p);
            diamond_in[0] = diamond_cx + e.x * diamond_u, diamond_in[1] = diamond_cy - e.y * diamond_u, set = true;
        }
        V3 v = diamond_enter(d, (V3){s->x[at], s->y[at], s->z[at]}, ior[3], &pass);
        float left = w0 * pass;
        uint32_t key = 2166136261u ^ at;
        for (int q = 1; q < 6 && left > .02f; q++) {
            float t;
            diamond_face(s, v, &way0);
            at = diamond_hit(&way0, p, &t), p = add3(p, v, t), path[q] = at, key = (key ^ at) * 16777619u;
            V3 nn = {s->x[at], s->y[at], s->z[at]}, to;
            pass = diamond_out(v, nn, ior[3], &to);
            if (pass > 0) {
                int f = 0;
                while (f < diamond_goals && diamond_aim[f].key != key)
                    f++;
                if (f == diamond_goals && f < FANS) {
                    diamond_Fan *z = &diamond_aim[diamond_goals++];
                    *z = (diamond_Fan){.key = key};
                    V3 e = diamond_to(m, to);
                    float base = atan2f(e.y, e.x), first = 0, last = 0;
                    for (int h = 0; h < HUES; h++) {
                        float ok;
                        V3 c = diamond_enter(d, (V3){s->x[path[0]], s->y[path[0]], s->z[path[0]]}, ior[h], &ok), o;
                        for (int k = 1; k < q; k++) {
                            V3 nk = {s->x[path[k]], s->y[path[k]], s->z[path[k]]};
                            c = add3(c, nk, -2 * DOT(c, nk));
                        }
                        ok = diamond_out(c, nn, ior[h], &o);
                        z->p[h] = ok > 0 ? sat(ok * 1.6f) : 0;
                        if (ok > 0) {
                            o = diamond_to(m, o);
                            float g0 = atan2f(o.y, o.x) - base;
                            z->a[h] = g0 - tau * roundf(g0 / tau);
                        } else
                            z->a[h] = h ? z->a[h - 1] : 0;
                        if (h < 3)
                            first += z->a[h] / 3;
                        if (h > 3)
                            last += z->a[h] / 3;
                    }
                    float top = 1e-3f;
                    for (int h = 0; h < HUES; h++)
                        top = fmaxf(top, z->p[h]);
                    for (int h = 0; h < HUES; h++)
                        z->p[h] = sqrtf(z->p[h] / top);
                    float m0 = fabsf(last - first) + 1e-4f, gain = (.18f + .50f * (1 - expf(-m0 / .22f))) / m0, planar = hypotf(e.x, e.y);
                    gain = fminf(gain, 6);
                    float ahead = (e.x * way.x + e.y * way.y) / (planar * flat + 1e-4f), aside = (e.y * way.x - e.x * way.y) / (planar * flat + 1e-4f);
                    ahead = mixf(fabsf(ahead), ahead, diamond_front);
                    base = atan2f(way.y, way.x) + atan2f(aside, ahead);
                    z->len = planar;
                    z->w = planar * planar * step3(0, .06f, m0) * mixf(.12f + .88f * step3(0, .8f, ahead), 1, diamond_front);
                    for (int h = 0; h < HUES; h++)
                        z->a[h] = base + fmaxf(-.6f, fminf(.6f, z->a[h] * gain));
                }
                if (f < FANS)
                    diamond_aim[f].sum += left * pass, diamond_aim[f].at = add3(diamond_aim[f].at, p, left * pass);
            }
            left *= 1 - pass;
            v = add3(v, nn, -2 * DOT(v, nn));
        }
    }
    float most = 1e-6f;
    for (int f = 0; f < diamond_goals; f++)
        diamond_aim[f].w *= diamond_aim[f].sum, most = fmaxf(most, diamond_aim[f].w), diamond_aim[f].at = add3((V3){0}, diamond_aim[f].at, 1 / diamond_aim[f].sum);
    int keep = 0;
    float total = 0;
    for (int f = 0; f < diamond_goals; f++)
        total += step3(.03f, .30f, diamond_aim[f].w / most) * sqrtf(diamond_aim[f].w / most);
    for (int f = 0; f < diamond_goals; f++) {
        float dim = 1;
        for (int g = 0; g < diamond_goals; g++) {
            float a = diamond_aim[f].a[3] - diamond_aim[g].a[3], over = (diamond_aim[g].w - diamond_aim[f].w) / most;
            a -= tau * roundf(a / tau);
            if (over > 0)
                dim *= 1 - .92f * step3(.005f, .12f, over) * step3(.62f, .30f, fabsf(a));
        }
        diamond_aim[f].sum = dim;
    }
    total = fminf(1, mixf(4.6f, 11, diamond_front) / fmaxf(total, .1f));
    for (int f = 0; f < diamond_goals; f++) {
        float v = diamond_aim[f].w / most;
        v = step3(.03f, .30f, v) * sqrtf(v) * total * diamond_aim[f].sum;
        if (v < .01f)
            continue;
        V3 e = diamond_to(m, diamond_aim[f].at);
        float along = (e.x * way.x + e.y * way.y) / flat, aside = (e.y * way.x - e.x * way.y) / flat, c = cosf(diamond_aim[f].a[3]), h = sinf(diamond_aim[f].a[3]), far = 0;
        along = mixf(fabsf(along), along, diamond_front);
        e = (V3){.45f * (along * way.x - aside * way.y) / flat, .45f * (along * way.y + aside * way.x) / flat - .06f, 0};
        for (int k = 0; k < rims; k++) {
            float det = c * rim[k][3] - h * rim[k][2], x = rim[k][0] - e.x, y = rim[k][1] - e.y;
            if (fabsf(det) < 1e-6f)
                continue;
            float t = (x * rim[k][3] - y * rim[k][2]) / det, q = (x * h - y * c) / det;
            if (q >= -.001f && q <= 1.001f)
                far = fmaxf(far, t);
        }
        far = fmaxf(0, far - .05f);
        diamond_aim[f].at = (V3){e.x + c * far, e.y + h * far, 0};
        diamond_aim[keep] = diamond_aim[f], diamond_aim[keep].goal = v, diamond_aim[keep++].w = v;
    }
    diamond_goals = keep;
}
static bool diamond_blend(float dt, bool jump) {
    float k = 1 - expf(-dt * 15);
    bool rest = true;
    if (jump) {
        memcpy(diamond_fan, diamond_aim, sizeof(diamond_Fan) * diamond_goals), diamond_fans = diamond_goals;
        return true;
    }
    for (int f = 0; f < diamond_fans; f++)
        diamond_fan[f].goal = 0;
    for (int g = 0; g < diamond_goals; g++) {
        int f = 0;
        while (f < diamond_fans && diamond_fan[f].key != diamond_aim[g].key)
            f++;
        if (f == FANS)
            continue;
        float w = f < diamond_fans ? diamond_fan[f].w : 0;
        diamond_fans = MAX(diamond_fans, f + 1);
        diamond_fan[f] = diamond_aim[g], diamond_fan[f].w = w;
    }
    int keep = 0;
    for (int f = 0; f < diamond_fans; f++) {
        diamond_Fan z = diamond_fan[f];
        z.w += (z.goal - z.w) * k;
        rest &= fabsf(z.goal - z.w) < .012f;
        if (z.goal > 0 || z.w > .006f)
            diamond_fan[keep++] = z;
    }
    diamond_fans = keep;
    return rest;
}
static bool diamond_step(float dt) {
    float g[3];
    diamond_goal(g);
    bool rest = true;
    for (int k = 0; k < 3; k++) {
        const float w = 11.5f;
        float x = diamond_pose[k] - g[k], v = diamond_vel[k], e = expf(-w * dt), c = (v + w * x) * dt;
        diamond_pose[k] = g[k] + (x + c) * e, diamond_vel[k] = (v - w * c) * e;
        rest &= fabsf(diamond_pose[k] - g[k]) < .0016f && fabsf(diamond_vel[k]) < .03f;
    }
    if (diamond_burst >= 0 && (diamond_burst += dt) > 1.85f)
        diamond_burst = -1;
    return rest && diamond_burst < 0;
}
static bool diamond_shaken(float dt) {
    diamond_now += dt;
    int k = diamond_past++ & 127;
    diamond_log[k][0] = mx, diamond_log[k][1] = my, diamond_log[k][2] = diamond_now;
    if (lg_flick(1e9f, .3f) && diamond_burst < 0)
        diamond_wish = .6f;
    if (diamond_wish <= 0)
        return false;
    diamond_wish -= dt;
    float path = 0, x = mx, y = my;
    for (int n = 1; n < MIN(diamond_past, 128); n++) {
        const float *q = diamond_log[(k - n) & 127];
        if (diamond_now - q[2] > .55f)
            break;
        path += hypotf(q[0] - x, q[1] - y), x = q[0], y = q[1];
    }
    if (path < .12f * PW || hypotf(mx - x, my - y) > .22f * path)
        return false;
    diamond_wish = 0;
    return true;
}

static void diamond_rays(float open) {
    float u = diamond_u, size = fmaxf(1, u / 380), x = diamond_in[0] - mx, y = diamond_in[1] - my, l = hypotf(x, y) + 1e-3f;
    static const float white[3] = {1, 1, 1}, ice[3] = {.45f, .85f, 1};
    if (l > 4) {
        diamond_streak(mx, my, x / l, y / l, l, 7.5f * size, 0, white, fabsf(y) < fabsf(x) * .62f ? .55f : .85f, 0), diamond_score(mx, my, diamond_in[0], diamond_in[1], 3, 3, NULL, 0, 0);
        diamond_streak(mx, my, x / l, y / l, l, 20 * size, 0, ice, .16f, 0);
    }
    for (int f = 0; f < diamond_fans; f++) {
        const diamond_Fan *z = diamond_fan + f;
        float x0 = diamond_cx + z->at.x * u, y0 = diamond_cy - z->at.y * u, w = z->w * (1 - .6f * open);
        for (int h = 0; h < HUES; h++) {
            float q = rand1(z->key + h * 977), a = z->a[h], amp = w * z->p[h] * (.45f + .75f * q);
            if (amp < .012f)
                continue;
            float len = u * (1.2f + 3.2f * z->w) * (.45f + .55f * z->len) * (.72f + .34f * rand1(z->key * 3 + h * 131)) * mixf(1, .40f, diamond_front);
            diamond_streak(x0, y0, cosf(a), -sinf(a), len, 5.2f * size, .005f, diamond_hue[h], amp * 1.7f, 1);
            diamond_score(x0, y0, x0 + cosf(a) * len, y0 - sinf(a) * len, amp, 0, NULL, 0, 0);
        }
    }
    if (open > .01f)
        for (int k = 0; k < 26; k++) {
            float a = (k + .7f * rand1(k + 5)) * tau / 26 + .25f * open, q = rand1(k * 3 + 90);
            diamond_streak(diamond_cx, diamond_cy, cosf(a), sinf(a), u * (.9f + 1.3f * q) * (.3f + open), 5 * size, .012f, diamond_hue[k * 3 % HUES], open * (.8f + .8f * q), 1);
            diamond_score(diamond_cx, diamond_cy, diamond_cx + cosf(a) * u * (.9f + 1.3f * q) * (.3f + open), diamond_cy + sinf(a) * u * (.9f + 1.3f * q) * (.3f + open), open, 0, NULL, 0, 0);
        }
}
static int diamond_match(const float *lum, float mean, float *gain) {
    float best = 1e9f, want = .24f + .46f * sqrtf(sat(mean)), all = 0;
    int pick = 0;
    for (int z = 0; z < 6; z++)
        all += lum[z] * lum[z];
    for (int q = 1; q < (int)sizeof diamond_set - 1; q++) {
        const float *k = diamond_ink[q];
        float a = lum[0] * k[0] + lum[1] * k[1] + lum[2] * k[2] + lum[3] * k[3] + lum[4] * k[4] + lum[5] * k[5], l = a * diamond_norm[q];
        if (mean < .3f && q > 5 && q < 12)
            continue;
        float e = (all - a * l) / (6 * mean * mean + 1e-5f) + .40f * sq(k[6] - want);
        if (e < best)
            best = e, pick = q, *gain = l;
    }
    return pick;
}
static void diamond_beam(int i, int j, float l, char ch) {
    if (i < 0 || j < 0 || i >= GW || j >= GH || l < .03f)
        return;
    uint32_t was = cells[j * GW + i];
    float r = (was >> 16 & 255) / 255.f, g = (was >> 8 & 255) / 255.f, b = (was & 255) / 255.f;
    int old = was >> 24;
    bool dense = strchr("*%#&8@", old) != NULL;
    cell(i, j, dense ? old : ch, fmaxf(r, l * .88f), fmaxf(g, l), fmaxf(b, l));
}
static void diamond_star(float x, float y, float s) {
    float size = fmaxf(1, diamond_u / 380), a = 8.5f * s * size + .5f, b = 3.0f * s * size + .5f;
    int i = (int)floorf(x / CW), j = (int)floorf(y / CH);
    if (s < .06f)
        return;
    for (int k = 1; k < a; k++)
        diamond_beam(i - k, j, (1 - k / a) * (.45f + s), '-'), diamond_beam(i + k, j, (1 - k / a) * (.45f + s), '-');
    for (int k = 1; k < b; k++)
        diamond_beam(i, j - k, (1 - k / b) * (.45f + s), '|'), diamond_beam(i, j + k, (1 - k / b) * (.45f + s), '|');
    diamond_beam(i, j, .5f + s, s > .3f ? '@' : '*');
}

static void diamond(bool first) {
    float dt = lg_clock(first);
    if (first) {
        size_t n = (size_t)GW * GH;
        free(diamond_px), free(diamond_line), free(diamond_mark), free(diamond_ray6), free(diamond_rgb), free(diamond_pool);
        diamond_px = malloc(n * 6 * sizeof *diamond_px), diamond_ray6 = malloc(n * 6 * sizeof(float)), diamond_rgb = malloc(n * 3 * sizeof(float)), diamond_pool = malloc(NODES * sizeof *diamond_pool), diamond_line = malloc(n * sizeof(float)), diamond_mark = malloc(n);
        if (!diamond_line || !diamond_mark || !diamond_px || !diamond_ray6 || !diamond_rgb || !diamond_pool)
            exit(1);
        diamond_wide = GW * 2, diamond_u = fminf(PH * .325f, PW * .235f), diamond_cx = PW * .5f, diamond_cy = PH * .5f - .10f * diamond_u;
        diamond_cut();
        diamond_box[0] = diamond_box[1] = 0, diamond_box[2] = GW - 1, diamond_box[3] = GH - 1;
        for (int k = 0; k < (int)sizeof diamond_set - 1; k++) {
            float b = 0;
            diamond_ink[k][6] = 0;
            for (int z = 0; z < 6; z++) {
                int sum = 0;
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                        sum += font[diamond_set[k] - 32][z / 2 * 4 + y][z % 2 * 3 + x];
                diamond_ink[k][z] = .172f + .828f * sum / (16 * 255.f), diamond_ink[k][6] += diamond_ink[k][z] / 6, b += sq(diamond_ink[k][z]);
            }
            diamond_norm[k] = 1 / b;
        }
        diamond_goal(diamond_pose);
        memset(diamond_vel, 0, sizeof diamond_vel);
        diamond_wish = 0, diamond_burst = -1, diamond_past = 0, diamond_now = 0, diamond_fans = 0, diamond_calm = false, diamond_x = mx, diamond_y = my;
    }
    if (diamond_shaken(dt) && diamond_burst < 0)
        diamond_burst = 0;
    bool still = mx == diamond_x && my == diamond_y;
    if (diamond_calm && still && diamond_burst < 0 && !first)
        return;
    diamond_x = mx, diamond_y = my;
    bool rest = first;
    for (float left = first ? 0 : dt; left > 1e-5f; left -= .0167f)
        rest = diamond_step(fminf(left, .0167f));
    rest &= still || first;
    if (rest)
        diamond_goal(diamond_pose), memset(diamond_vel, 0, sizeof diamond_vel);
    float m[9], t = diamond_burst, open = 0, flash = 0;
    diamond_turned(m, diamond_pose[0], diamond_pose[1], diamond_pose[2]);
    if (t >= 0)
        open = t < .34f ? 1 - powf(1 - t / .34f, 3) : t < 1.12f ? 1 + .10f * (t - .34f) : t < 1.55f ? 1.078f * (1 - powf((t - 1.12f) / .43f, 2.4f)) : 0, flash = t >= 1.55f ? sq(1 - (t - 1.55f) / .30f) : 0;
    diamond_look(), diamond_trace(m);
    diamond_calm = diamond_blend(dt, first) && rest;
    if (diamond_calm)
        diamond_blend(0, true);

    size_t cells0 = (size_t)GW * GH;
    memset(diamond_line, 0, cells0 * sizeof(float)), memset(diamond_mark, 0, cells0);
    memset(diamond_ray6, 0, cells0 * 6 * sizeof(float)), memset(diamond_rgb, 0, cells0 * 3 * sizeof(float));
    for (int j = diamond_box[1] * 3; j < (diamond_box[3] + 1) * 3; j++)
        for (int i = diamond_box[0] * 2; i < (diamond_box[2] + 1) * 2; i++)
            diamond_px[(size_t)j * diamond_wide + i].id = -1;
    diamond_used = 0;
    int *box = diamond_box;
    box[0] = GW, box[1] = GH, box[2] = box[3] = -1;
    diamond_Pose pose = {.o = {0}};
    memcpy(pose.m, m, sizeof m);
    float part = step3(.0f, .14f, open);
    if (part < 1)
        diamond_draw(0, &pose, 0, 1, box), diamond_edges(0, &pose, 1);
    for (int lap = 0; part >= 1 && lap < 2; lap++)
        for (int k = 1; k < 18; k++) {
            float side = rand1(k * 13 + 3) < .5f ? -1 : 1;
            diamond_place(&pose, m, diamond_solid + k, open * 1.10f, side * open * (.20f + .32f * fmaxf(t, 0)));
            if (lap)
                diamond_edges(k, &pose, 1);
            else
                diamond_draw(k, &pose, open, 1, box);
        }
    diamond_rays(open);

    float mean[N + 18 * 14][4] = {0};
    for (int j = box[1] * 3; j < (box[3] + 1) * 3; j++)
        for (int i = box[0] * 2; i < (box[2] + 1) * 2; i++) {
            const diamond_Px *p = diamond_px + j * diamond_wide + i;
            if (p->id >= 0)
                mean[p->id][0] += p->r, mean[p->id][1] += p->g, mean[p->id][2] += p->b, mean[p->id][3]++;
        }
    for (int k = 0; k < N + 18 * 14; k++)
        for (int h = 0; h < 3 && mean[k][3] > 0; h++)
            mean[k][h] /= mean[k][3];
    static const float cut[9] = {1.12f, 1.02f, .82f, .82f, 1.2f, 1.2f, 1.45f, 1.12f, 1.12f};
    for (int k = 0; k < N + 18 * 14; k++)
        if (mean[k][3] > 0)
            mean[k][3] = (1 + flash) * (k >= N ? 1 : (k ? cut[(k - 1) % 9] : .82f) * (.84f + .34f * sat(DOT(diamond_to(m, (V3){diamond_solid[0].x[k], diamond_solid[0].y[k], diamond_solid[0].z[k]}), diamond_lamp))));
    float lamp0 = 1 / sq(PH * .055f);
    for (int j = 0, k = 0; j < GH; j++) {
        float top = step3(.02f, .13f, (j + .5f) * CH / PH);
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], *ray = diamond_ray6 + k * 6, *tint = diamond_rgb + k * 3;
            float v = sq((x - PW * .5f) / PW) + sq((y - PH * .5f) / PH), r2 = (sq(x - mx) + sq(y - my)) * lamp0, orb = r2 < 30 ? .55f / (1 + r2 * r2 * 2.5f + r2) - .0005f : 0, dust = g > .955f ? 1.9f : 1, core = open > 0 ? open * .95f / (1 + (sq(x - diamond_cx) + sq(y - diamond_cy)) * 9 / sq(diamond_u)) : 0;
            core = fmaxf(0, core - .10f * open);
            orb = fmaxf(0, orb);
            float base = .030f * sat(1 - 2.3f * v), C[3], lum[6], solid = 0, S0[3] = {0}, all = 0, hi = 0, lo = 9;
            C[0] = base * .50f + (tint[0] * dust + orb * .85f + core * .62f) * top, C[1] = base * .85f + (tint[1] * dust + orb * .97f + core * .92f) * top, C[2] = base * 1.15f + (tint[2] * dust + orb + core) * top;
            bool in = i >= box[0] && i <= box[2] && j >= box[1] && j <= box[3];
            for (int z = 0; z < 6; z++) {
                const diamond_Px *p = diamond_px + (j * 3 + z / 2) * diamond_wide + i * 2 + (z & 1);
                if (in && p->id >= 0) {
                    const float *q = mean[p->id];
                    float R = mixf(q[0], p->r, .70f) * q[3], G = mixf(q[1], p->g, .70f) * q[3], B = mixf(q[2], p->b, .70f) * q[3];
                    S0[0] += R, S0[1] += G, S0[2] += B, solid++;
                    lum[z] = .30f * R + .45f * G + .25f * B;
                } else
                    lum[z] = base * .8f + (ray[z] * dust + orb * .95f + core * .9f) * top;
                all += lum[z] / 6, hi = fmaxf(hi, lum[z]), lo = fminf(lo, lum[z]);
            }
            if (solid > 0) {
                solid /= 6;
                for (int h = 0; h < 3; h++)
                    C[h] = C[h] * (1 - solid) + S0[h] / 6;
            }
            float gain = 0;
            int pick;
            if (all < .035f) {
                float d = all * 34 + (g - .5f) * 1.1f;
                pick = d < .55f ? 0 : 1;
            } else if (diamond_line[k] > .04f && (solid > 0 || all < 1.5f || diamond_line[k] > 2)) {
                pick = (int)(strchr(diamond_set, solid > .5f && all > .34f && diamond_mark[k] == '-' ? '=' : diamond_mark[k]) - diamond_set);
                if (solid == 0 && diamond_line[k] > 2)
                    C[0] = C[1] = C[2] = 1;
                else if (solid > 0) {
                    float l = diamond_line[k] * (1 + flash) + .55f * all;
                    C[0] = C[0] * .5f + l * .50f, C[1] = C[1] * .5f + l * .68f, C[2] = C[2] * .5f + l * .74f;
                }
            } else if (solid == 0 || solid == 1 || hi - lo < .16f * hi + .01f) {
                float d = sqrtf(sat(all * .92f)) * 11.2f + (g - .5f) * .35f;
                pick = MAX(1, MIN(solid == 0 && all < 1.1f ? 2 : 11, (int)d));
            } else
                pick = diamond_match(lum, all, &gain);
            float up = .62f / diamond_ink[pick][6];
            up = fminf(up, solid > 0 && diamond_line[k] > .04f ? 1.25f : 1.6f);
            float R = C[0] * up, G = C[1] * up, B = C[2] * up;
            tone(&R, &G, &B);
            cell(i, j, diamond_set[pick], R, G, B);
        }
    }
    float high[5] = {0}, spark[150];
    const diamond_Solid *all = diamond_solid;
    V3 half = UNIT((V3){diamond_lamp.x, diamond_lamp.y, diamond_lamp.z + 1});
    for (int k = 0; k < all->corners; k++) {
        const V3 *c = all->far + k;
        V3 n = {0}, w;
        float lit = 0, many = 0;
        for (int q = 0; q < all->n; q++)
            if (all->x[q] * c->x + all->y[q] * c->y + all->z[q] * c->z > all->w[q] - 1e-3f) {
                n = add3(n, (V3){all->x[q], all->y[q], all->z[q]}, 1), many++;
                lit += mean[q][3] > 0 ? .30f * mean[q][0] + .45f * mean[q][1] + .25f * mean[q][2] : 0;
            }
        w = diamond_to(m, UNIT(n)), lit /= many;
        spark[k] = step3(-.05f, .15f, w.z) * (sq(lit) + .55f * powf(sat(DOT(w, half)), 12)) * (hypotf(diamond_to(m, *c).x, diamond_to(m, *c).y * 1.9f) > .80f ? 1.25f : .55f);
        for (int q = 0; q < 5; q++)
            if (spark[k] > high[q]) {
                memmove(high + q + 1, high + q, (4 - q) * sizeof(float)), high[q] = spark[k];
                break;
            }
    }
    for (int k = 0; k < all->corners && part < 1; k++) {
        V3 w = diamond_to(m, all->far[k]);
        if (spark[k] > high[4])
            diamond_star(diamond_cx + w.x * diamond_u, diamond_cy - w.y * diamond_u, sat((spark[k] - high[4]) * 5 + .12f * sat((spark[k] - high[4]) * 20)) * (1 - part));
    }
    diamond_star(diamond_in[0], diamond_in[1], .75f * (1 - diamond_front) * (1 - part));
}
#undef N
#undef NODES
#undef DOT
#undef UNIT
#undef FANS
#undef HUES
