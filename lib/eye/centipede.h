#define CENTIPEDE_CT .91f
#define CENTIPEDE_TILT .41f
#define CENTIPEDE_LX .62f
#define CENTIPEDE_LY .46f
#define CENTIPEDE_N 136
#define CENTIPEDE_GAP .25f
#define CENTIPEDE_LONG 23.f
#define CENTIPEDE_SEG 21
#define CENTIPEDE_STOP 3.5f
#define CENTIPEDE_STRIDE 3.3f
#define CENTIPEDE_RING 6.0f
typedef struct {
    float x, y, z, h, r, g, b, gl;
} centipede_S;
typedef struct {
    Point at, from, to;
    float g;
    int lap;
} centipede_Foot;
typedef struct {
    V3 c, x, n, u;
} centipede_Rib;
enum { centipede_LEG, centipede_HIND, centipede_FEELER, centipede_CLAW };

static float centipede_u, centipede_q, *centipede_z, *centipede_sh, *centipede_bl, centipede_grit[128][128], centipede_ink[NG][6], centipede_full[NG];
static centipede_S *centipede_s;
static char centipede_set[32], centipede_ramp[] = " .:-=+*%#&@";
static int centipede_w, centipede_h, centipede_box[4], centipede_sets;
static Point centipede_path[CENTIPEDE_N + 2], centipede_head, centipede_ref, centipede_mid, centipede_mouse, centipede_prey, centipede_lean;
static V3 centipede_at[CENTIPEDE_N], centipede_eye[2], centipede_pivot;
static float centipede_dir[CENTIPEDE_N], centipede_ca[CENTIPEDE_N], centipede_sa[CENTIPEDE_N], centipede_dz[CENTIPEDE_N], centipede_up[CENTIPEDE_N];
static float centipede_rem, centipede_ang, centipede_course, centipede_way, centipede_v, centipede_amp, centipede_rel, centipede_look, centipede_t, centipede_still, centipede_wound, centipede_side, centipede_wish, centipede_hit, centipede_lift, centipede_open, centipede_fuss, centipede_beat, centipede_spin, centipede_shy;
static float centipede_feel[2][5], centipede_start[CENTIPEDE_SEG + 1], centipede_len[CENTIPEDE_SEG + 1];
static int centipede_mode;
static bool centipede_over;
static centipede_Foot centipede_foot[CENTIPEDE_SEG * 2];

static float centipede_wrap(float a) { return a - tau * roundf(a / tau); }
static float centipede_clip(float x, float a) { return fmaxf(-a, fminf(a, x)); }
static inline float centipede_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static inline V3 centipede_unit(V3 a) {
    float l = 1 / sqrtf(centipede_dot(a, a) + 1e-12f);
    return (V3){a.x * l, a.y * l, a.z * l};
}
static inline V3 centipede_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static inline V3 centipede_mix(V3 a, V3 b, float t) { return (V3){mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)}; }

static void centipede_advance(float ang, float d) {
    const float gap = CENTIPEDE_GAP * centipede_u;
    centipede_head = P(centipede_head.x + cosf(ang) * d, centipede_head.y + sinf(ang) * d), centipede_rem += d;
    while (centipede_rem >= gap) {
        centipede_rem -= gap;
        memmove(centipede_path + 1, centipede_path, sizeof(Point) * (CENTIPEDE_N + 1));
        centipede_path[0] = P(centipede_head.x - cosf(ang) * centipede_rem, centipede_head.y - sinf(ang) * centipede_rem);
    }
}
static Point centipede_goal(void) {
    const float u = centipede_u, a = 4.2f * u, b = 3.7f * u;
    return P(fmaxf(a, fminf(PW - a, mx)), fmaxf(b + .035f * PH, fminf(PH / CENTIPEDE_CT - a, my / CENTIPEDE_CT)));
}
static float centipede_soft(float d) { return .5f * (d + sqrtf(d * d + sq(1.1f * centipede_u))); }
static float centipede_near(void) {
    const float u = centipede_u, a = fminf(fminf(centipede_head.x, PW - centipede_head.x), fminf(centipede_head.y, PH / CENTIPEDE_CT - centipede_head.y)) / u;
    return mixf(2.1f, 2.9f, step3(4.5f, 9, a));
}
static float centipede_wall(float side) {
    const float u = centipede_u, r = 4.9f * u, x = centipede_head.x - sinf(centipede_course) * side * 2.9f * u, y = centipede_head.y + cosf(centipede_course) * side * 2.9f * u;
    return (fmaxf(0, r - x) + fmaxf(0, x + r - PW) + fmaxf(0, r - y) + fmaxf(0, y + r - PH / CENTIPEDE_CT)) / u;
}
static bool centipede_blocked(void) {
    const float u = centipede_u, x = centipede_head.x + cosf(centipede_course) * 3.4f * u, y = centipede_head.y + sinf(centipede_course) * 3.4f * u;
    for (int k = 8 / CENTIPEDE_GAP; k < (int)(27 / CENTIPEDE_GAP); k += 2)
        if (hypotf(centipede_at[k].x - x, centipede_at[k].y - y) < 3.2f * u)
            return true;
    return false;
}
static void centipede_steer(float dt, Point goal) {
    const float u = centipede_u;
    float dx = goal.x - centipede_head.x, dy = goal.y - centipede_head.y, far = hypotf(dx, dy) / u, want, to = atan2f(dy, dx), amp, err, tight = centipede_near(), bend = 0, halt = fmaxf(.5f, CENTIPEDE_STOP - separation(goal, P(mx, my / CENTIPEDE_CT)) / u);
    centipede_still = separation(goal, centipede_mouse) > .06f * u ? 0 : centipede_still + dt;
    centipede_mouse = goal;
    if (centipede_mode && separation(goal, centipede_ref) > 1.7f * u)
        centipede_mode = 0, centipede_fuss = 0;
    if (!centipede_mode && centipede_still > .30f && far < 7.5f && centipede_hit < 0) {
        float a = (CENTIPEDE_RING + 3.1f) * u, w = fminf(a, PW * .5f), h = fminf(a, PH / CENTIPEDE_CT * .5f);
        Point m = P(fmaxf(w, fminf(PW - w, goal.x)), fminf(PH / CENTIPEDE_CT - h, fmaxf(h + .06f * PH, goal.y)));
        if (separation(m, P(mx, my / CENTIPEDE_CT)) < 3.0f * u) {
            centipede_mode = 1, centipede_ref = goal, centipede_mid = m, centipede_wound = 0;
            centipede_side = cosf(centipede_course) * (m.y - centipede_head.y) - sinf(centipede_course) * (m.x - centipede_head.x) > 0 ? 1 : -1;
        }
    }
    if (centipede_mode) {
        float ex = centipede_head.x - centipede_mid.x, ey = centipede_head.y - centipede_mid.y, a = atan2f(ey, ex), r = hypotf(ex, ey) / u;
        float curl = 0, old = a;
        for (int k = 5; k <= (int)(CENTIPEDE_LONG / CENTIPEDE_GAP); k += 5) {
            float b = atan2f(centipede_at[k].y - centipede_mid.y, centipede_at[k].x - centipede_mid.x);
            curl += centipede_wrap(old - b) * centipede_side, old = b;
        }
        to = a + centipede_side * (tau / 4 + centipede_clip((r - CENTIPEDE_RING) / 2.6f, 1.2f));
        float left = fminf(fmaxf(centipede_over ? 3 : 0, (3.35f - curl) * CENTIPEDE_RING), 34 - centipede_wound);
        if (centipede_mode == 1 && (left < .1f || (!centipede_over && curl > 1.9f && centipede_blocked())))
            centipede_mode = 2;
        want = centipede_mode == 2 ? 0 : fminf(13, 1.2f + left * 2.2f), amp = .10f, tight = 2.7f;
        centipede_wound += centipede_v * dt;
    } else {
        err = centipede_wrap(to - centipede_course);
        float hand = err > 0 ? 1 : -1;
        if (fabsf(err) > .9f && centipede_wall(hand) > centipede_wall(-hand) + .25f)
            bend = -hand * tau / 4;
        err = fabsf(err);
        want = fminf(fmaxf(0, far - halt) * 3.6f, 22) * mixf(.68f, 1, step3(2.0f, .5f, err));
        centipede_fuss = centipede_still > .3f ? centipede_fuss + dt : 0;
        if (err > 1.0f && centipede_fuss < 2.5f && far > (centipede_still < .3f ? 1.6f : halt + 1))
            want = fmaxf(want, 10);
        amp = .40f * sat(centipede_v / 13) * (1 - .8f * sat(err));
    }
    if (centipede_hit >= 0)
        want = 0;
    centipede_v += (want - centipede_v) * (1 - expf(-dt * (want > centipede_v ? 11 : 10)));
    if (want <= 0 && centipede_v < .04f)
        centipede_v = 0;
    centipede_amp += (amp - centipede_amp) * (1 - expf(-dt * 5));
    centipede_course = centipede_wrap(centipede_course + centipede_clip(bend != 0 ? bend : centipede_wrap(to - centipede_course), centipede_v / tight * dt));
    float d = centipede_v * dt;
    centipede_way += d;
    centipede_ang = centipede_wrap(centipede_ang + centipede_clip(centipede_wrap(centipede_course + centipede_amp * sinf(centipede_way * tau / 10.5f) - centipede_ang), d / 2.3f));
    centipede_advance(centipede_ang, d * u);
}
static void centipede_pose(float dt) {
    const float u = centipede_u, gap = CENTIPEDE_GAP * u, f = 1 - centipede_rem / gap;
    const int neck = 5.0f / CENTIPEDE_GAP, skull = 1.1f / CENTIPEDE_GAP;
    Point at[CENTIPEDE_N];
    for (int k = 0; k < CENTIPEDE_N; k++)
        at[k] = k ? lerp(centipede_path[k - 1], centipede_path[k], f) : centipede_head;
    float was = centipede_ang;
    for (int k = 0; k < CENTIPEDE_N; k++) {
        int a = MAX(0, k - 2), b = MIN(CENTIPEDE_N - 1, k + 2);
        centipede_dir[k] = was = was + centipede_wrap(atan2f(at[a].y - at[b].y, at[a].x - at[b].x) - was);
    }
    float ex = mx - centipede_at[4].x, ey = my / CENTIPEDE_CT - centipede_at[4].y;
    if (hypotf(ex, ey) > .5f * u)
        centipede_look += centipede_wrap(atan2f(ey, ex) - centipede_look) * (1 - expf(-dt * 16));
    float rel = centipede_look - centipede_dir[neck / 2];
    rel -= tau * roundf((rel - centipede_rel) / tau);
    if (fabsf(rel) > 3.7f)
        rel = centipede_wrap(rel);
    rel = centipede_clip(rel, 1.95f) - centipede_rel;
    centipede_spin = centipede_clip(centipede_spin + centipede_clip(rel * 220 - centipede_spin * 29, 120) * fminf(dt, .0167f), 7.5f), centipede_rel += centipede_spin * dt;
    float gaze = centipede_dir[neck / 2] + centipede_rel;
    Point p = at[neck];
    for (int k = neck - 1; k >= 0; k--) {
        float a = centipede_dir[k] + (gaze - centipede_dir[k]) * step3(neck, skull, k);
        p = P(p.x + cosf(a) * gap, p.y + sinf(a) * gap), at[k] = p, centipede_dir[k] = a;
    }
    const float edge = 1.9f * u, low = PH / CENTIPEDE_CT;
    Point nose = P(at[0].x + centipede_lean.x, at[0].y + centipede_lean.y), push = P(centipede_soft(edge - nose.x) - centipede_soft(nose.x + edge - PW), centipede_soft(edge + .03f * PH - nose.y) - centipede_soft(nose.y + edge - low));
    const float H = 4.1f * centipede_lift;
    bool over = false;
    for (int k = CENTIPEDE_N - 1; k >= 0; k--) {
        float c = 0;
        for (int j = k + (int)(6 / CENTIPEDE_GAP); j < (int)(CENTIPEDE_LONG / CENTIPEDE_GAP); j += 2) {
            float d2 = (sq(at[k].x - at[j].x) + sq(at[k].y - at[j].y)) / (u * u * 4.4f);
            if (d2 < 1)
                c = fmaxf(c, centipede_up[j] + .80f * sqrtf(1 - d2)), over = true;
        }
        centipede_up[k] = c;
    }
    centipede_over = over;
    for (int k = 1; over && k < CENTIPEDE_N; k++)
        centipede_up[k] = fmaxf(centipede_up[k], centipede_up[k - 1] - .10f);
    for (int k = CENTIPEDE_N - 2; over && k >= 0; k--)
        centipede_up[k] = fmaxf(centipede_up[k], centipede_up[k + 1] - .10f);
    for (int k = 0; k < CENTIPEDE_N; k++) {
        float s = k * CENTIPEDE_GAP, w = step3(9.5f, 1.0f, s);
        centipede_at[k] = (V3){at[k].x + (centipede_lean.x + push.x) * w, at[k].y + (centipede_lean.y + push.y) * w, (centipede_up[k] + H * step3(9.0f, 1.6f, s)) * u};
    }
    for (int k = 0; k < CENTIPEDE_N; k++) {
        int a = MAX(0, k - 1), b = MIN(CENTIPEDE_N - 1, k + 1);
        float dx = centipede_at[a].x - centipede_at[b].x, dy = centipede_at[a].y - centipede_at[b].y, l = hypotf(dx, dy) + 1e-6f;
        centipede_ca[k] = dx / l, centipede_sa[k] = dy / l, centipede_dz[k] = (centipede_at[a].z - centipede_at[b].z) / l;
    }
    centipede_pivot = centipede_at[(int)(5 / CENTIPEDE_GAP)];
}
static centipede_Rib centipede_rib(float s) {
    float f = s / CENTIPEDE_GAP;
    int k = MAX(0, MIN(CENTIPEDE_N - 2, (int)f));
    float t = fminf(f - k, 1);
    centipede_Rib r = {.c = centipede_mix(centipede_at[k], centipede_at[k + 1], t)};
    r.x = centipede_unit((V3){mixf(centipede_ca[k], centipede_ca[k + 1], t), mixf(centipede_sa[k], centipede_sa[k + 1], t), mixf(centipede_dz[k], centipede_dz[k + 1], t)});
    r.n = centipede_unit((V3){-r.x.y, r.x.x, 0}), r.u = centipede_cross(r.x, r.n);
    return r;
}
static V3 centipede_spot(float s, float side, float z) {
    centipede_Rib r = centipede_rib(s);
    return add3(add3(r.c, r.n, side * centipede_u), r.u, z * centipede_u);
}
static float centipede_hip(int q) { return centipede_start[q] + centipede_len[q] * .52f; }
static float centipede_girth(float s) { return (.80f + .20f * step3(.8f, 5, s)) * (1 - .34f * step3(14, 23, s)); }
static Point centipede_home(int n, float lead) {
    int q = n >> 1, side = n & 1 ? 1 : -1;
    float f = q / (CENTIPEDE_SEG - 1.f), s = centipede_hip(q) - lead - mixf(.85f, -1.05f, f), out = 3.0f - .35f * sq(2 * f - 1);
    centipede_Rib r = centipede_rib(fmaxf(s, 0));
    float on = fmaxf(0, -s) * centipede_u;
    const float in = .3f * centipede_u;
    return P(fmaxf(in, fminf(PW - in, r.c.x + r.x.x * on + r.n.x * side * out * centipede_u)), fmaxf(in, fminf(PH / CENTIPEDE_CT - in, r.c.y + r.x.y * on + r.n.y * side * out * centipede_u)));
}
static void centipede_walk(float dt) {
    const float u = centipede_u, part = .36f, reach = CENTIPEDE_STRIDE * (1 - part) * .5f;
    float take = fmaxf(.062f, fminf(.20f, part * CENTIPEDE_STRIDE / fmaxf(centipede_v, .1f))), run = sat(centipede_v / 3);
    for (int n = 0; n < CENTIPEDE_SEG * 2 - 2; n++) {
        centipede_Foot *f = &centipede_foot[n];
        int q = n >> 1, at = (int)(centipede_hip(q) / CENTIPEDE_GAP);
        float ph = centipede_way / CENTIPEDE_STRIDE - q / 6.5f + (n & 1) * .5f + 40;
        int lap = (int)floorf(ph);
        if (centipede_at[at].z > (centipede_up[at] + .55f) * u) {
            f->at = f->from = f->to = centipede_home(n, 0), f->g = 1, f->lap = lap;
            continue;
        }
        if (f->g >= 1) {
            float off = separation(f->at, centipede_home(n, 0)) / u;
            if ((lap != f->lap && (run > .1f || off > .5f)) || off > (centipede_v > .5f ? 1.75f : .95f))
                f->from = f->at, f->g = 0;
            f->lap = lap;
        }
        if (f->g < 1) {
            f->g = fminf(1, f->g + dt / take);
            if (f->g < .8f)
                f->to = centipede_home(n, reach * run + centipede_v * take * (1 - f->g));
            f->at = lerp(f->from, f->to, step3(0, 1, f->g));
        }
    }
}
static void centipede_mind(float dt) {
    const float u = centipede_u;
    Point real = P(mx, my / CENTIPEDE_CT);
    V3 h0 = centipede_at[2];
    float far = hypotf(real.x - h0.x, real.y - h0.y) / u, T = centipede_hit;
    centipede_wish -= dt;
    if (centipede_wish > 0 && T < 0 && centipede_still > .12f && centipede_v < 14 && far < 6.8f)
        T = centipede_hit = 0, centipede_wish = 0, centipede_prey = real;
    float open = .16f + .07f * sinf(centipede_t * 1.3f), lift = 0;
    Point lean = P(0, 0);
    if (T >= 0) {
        if (T < .5f)
            centipede_prey = lerp(centipede_prey, real, 1 - expf(-dt * 10));
        centipede_hit = T = T + dt;
        float go = step3(.60f, .72f, T) * step3(1.75f, 1.0f, T), back = step3(.05f, .45f, T) * step3(.70f, .60f, T);
        lift = step3(0, .46f, T) * (1 - .84f * step3(.60f, .73f, T)) * step3(1.85f, 1.05f, T);
        float dx = centipede_prey.x - (h0.x - centipede_lean.x), dy = centipede_prey.y - (h0.y - centipede_lean.y), l = hypotf(dx, dy) + 1e-3f, d = fmaxf(0, fminf(l / u - .8f, 3.3f)) * u;
        lean = P(dx / l * (d * go - 1.5f * u * back), dy / l * (d * go - 1.5f * u * back));
        open = T < .66f ? mixf(.16f, 1.1f, step3(.05f, .40f, T)) : mixf(-.05f, .16f, step3(1.0f, 1.6f, T));
        if (T > 1.9f)
            centipede_hit = -1;
    }
    float soft = 1 - expf(-dt * 45), bare = hypotf(real.x - h0.x + centipede_lean.x, real.y - h0.y + centipede_lean.y) / u;
    centipede_shy += (fmaxf(0, fminf(2.4f - bare, 2.4f)) - centipede_shy) * (1 - expf(-dt * 6));
    lean.x -= cosf(centipede_dir[0]) * centipede_shy * u * (T < 0), lean.y -= sinf(centipede_dir[0]) * centipede_shy * u * (T < 0);
    centipede_lean = lerp(centipede_lean, lean, soft), centipede_lift += (lift - centipede_lift) * soft, centipede_open += (open - centipede_open) * (1 - expf(-dt * 26));
    centipede_beat += dt * mixf(1, 1.9f, sat(centipede_v / 10));
    float bear = centipede_clip(centipede_wrap(atan2f(real.y - h0.y, real.x - h0.x) - centipede_dir[0]), 1.0f), b = centipede_beat;
    for (int k = 0; k < 2; k++) {
        float sgn = k ? 1 : -1, *q = centipede_feel[k], reach = fmaxf(2.7f, fminf(4.9f, far + .35f)), rate = 1 - expf(-dt * 11);
        reach += .28f * sinf(b * 2.1f + k * 2.4f), reach -= centipede_lift * .8f;
        float tip = bear + sgn * (.24f + .13f * (4.9f - reach) + .20f * sinf(b * 1.45f + k * 1.9f) + .10f * sinf(b * 3.7f + k * 4)), root = bear * .35f + sgn * (.62f + .22f * (4.9f - reach) + .12f * sinf(b * 1.1f + k * 2.6f));
        float tap = sat(sinf(b * 5.2f + k * 2.2f)) * sat(.5f + sinf(b * .9f + k));
        const float next[5] = {cosf(tip) * reach, sinf(tip) * reach, cosf(root) * reach * .56f, sinf(root) * reach * .56f, .05f + .75f * tap + .5f * centipede_lift};
        for (int c = 0; c < 5; c++)
            q[c] += (next[c] - q[c]) * rate;
    }
    centipede_t += dt;
}
static void centipede_step(float dt, Point goal) {
    centipede_steer(dt, goal), centipede_mind(dt), centipede_pose(dt), centipede_walk(dt);
}

static inline centipede_S *centipede_put(V3 p, V3 n) {
    const float per = 1 / centipede_q;
    bool seen = n.y * CENTIPEDE_TILT + n.z * CENTIPEDE_CT > -.05f;
    int i = (int)((p.x + p.z * CENTIPEDE_LX) * per) + 8, j = (int)((p.y + p.z * CENTIPEDE_LY) * per) + 8;
    if (i >= 0 && j >= 0 && i < centipede_w && j < centipede_h && centipede_sh[j * centipede_w + i] < p.z)
        centipede_sh[j * centipede_w + i] = p.z;
    if (!seen)
        return NULL;
    float big = .125f * fmaxf(0, p.z / centipede_u - 1.1f);
    if (big > 0)
        p.x += (p.x - centipede_pivot.x) * big, p.y += (p.y - centipede_pivot.y) * big;
    i = (int)floorf(p.x * 2 / CW), j = (int)floorf((p.y * CENTIPEDE_CT - p.z * CENTIPEDE_TILT) * 3 / CH);
    float z = p.y * CENTIPEDE_TILT + p.z * CENTIPEDE_CT;
    int k = j * GW * 2 + i;
    if (i < 0 || j < 0 || i >= GW * 2 || j >= GH * 3 || centipede_z[k] >= z)
        return NULL;
    centipede_z[k] = z;
    centipede_box[0] = MIN(centipede_box[0], i / 2), centipede_box[1] = MIN(centipede_box[1], j / 3);
    centipede_box[2] = MAX(centipede_box[2], i / 2), centipede_box[3] = MAX(centipede_box[3], j / 3);
    return &centipede_s[k];
}
static inline void centipede_blend(float *c, float r, float g, float b, float t) { c[0] = mixf(c[0], r, t), c[1] = mixf(c[1], g, t), c[2] = mixf(c[2], b, t); }
static void centipede_limb(const V3 *p, const float *r, int m, int kind) {
    const float u = centipede_u, step = 2.6f / (1 + .48f * centipede_lift);
    for (int e = 0; e < m - 1; e++) {
        V3 d = add3(p[e + 1], p[e], -1), x = centipede_unit(d), n = centipede_unit(centipede_cross((V3){.05f, .08f, 1}, x)), w = centipede_cross(x, n);
        float l = sqrtf(centipede_dot(d, d)), ra = r[e] * u, rb = r[e + 1] * u, over = fminf(.35f * ra, .3f * l);
        int rows = 1 + (int)((l + over) / step), around = 5 + (int)(tau * fmaxf(ra, rb) / 2.9f);
        float cs = cosf(tau / around), sn = sinf(tau / around);
        for (int i = 0; i <= rows; i++) {
            float t = i / (float)rows, a = t * (l + over) - over, bulge = kind == centipede_FEELER ? .82f + .30f * sinf(t * LG_PI) : kind == centipede_CLAW ? 1 : .88f + .19f * sinf(t * LG_PI), rad = fmaxf(mixf(ra, rb, t) * bulge, 1.0f), cu = 1, su = 0, c0;
            V3 o = add3(p[e], x, a);
            for (int k = 0; k < around; k++, c0 = cu, cu = cu * cs - su * sn, su = su * cs + c0 * sn) {
                V3 nn = add3(add3((V3){0}, n, cu), w, su);
                centipede_S *hit = centipede_put(add3(o, nn, rad), nn);
                if (!hit)
                    continue;
                float g = (e + t) / (m - 1), c[3], gl = .8f, ring = step3(.80f, .97f, t) + step3(.12f, 0, t);
                if (kind == centipede_LEG) {
                    c[0] = 1.0f, c[1] = .60f, c[2] = .115f;
                    centipede_blend(c, .92f, .33f, .06f, step3(.36f, .0f, g) * .75f);
                    centipede_blend(c, .55f, .17f, .04f, sat(ring) * .65f);
                    centipede_blend(c, .42f, .13f, .04f, step3(.86f, .97f, g));
                } else if (kind == centipede_HIND) {
                    c[0] = .95f, c[1] = .36f, c[2] = .07f;
                    centipede_blend(c, .72f, .12f, .04f, step3(.45f, .05f, g));
                    centipede_blend(c, 1.0f, .58f, .12f, step3(.55f, .85f, g) * .8f);
                    centipede_blend(c, .30f, .06f, .03f, sat(ring) * .7f), centipede_blend(c, .13f, .05f, .03f, step3(.93f, .98f, g)), gl = 1.1f;
                } else if (kind == centipede_FEELER) {
                    c[0] = 1.0f, c[1] = .47f, c[2] = .12f;
                    centipede_blend(c, .86f, .62f, .34f, step3(.22f, .65f, g)), centipede_blend(c, .34f, .15f, .07f, sat(ring) * .62f), gl = .5f;
                } else {
                    c[0] = .86f, c[1] = .23f, c[2] = .05f;
                    centipede_blend(c, 1.0f, .45f, .10f, step3(.10f, .45f, g) * .6f), centipede_blend(c, .17f, .055f, .040f, step3(.70f, .84f, g)), gl = 1.3f - .9f * step3(.70f, .84f, g);
                }
                *hit = (centipede_S){nn.x, nn.y, nn.z, o.z + nn.z * rad, c[0], c[1], c[2], gl};
            }
        }
    }
}
static void centipede_shell(int k) {
    const float u = centipede_u, step = 2.5f / (1 + .48f * centipede_lift), s0 = centipede_start[k], len = centipede_len[k];
    const float puff = 1 + .022f * sinf(centipede_t * 1.8f - k * .28f);
    int rows = 2 + (int)(len * 1.16f * u / step);
    for (int i = 0; i <= rows; i++) {
        float t = i * 1.16f / rows, s = s0 + t * len, w = centipede_girth(s0 + len * .5f + (t - .5f) * len * .8f) * puff * (.88f + .13f * step3(0, .42f, t) - .10f * sq(sat((t - .86f) / .30f)));
        centipede_Rib r = centipede_rib(s);
        int cols = 2 + (int)(2 * w * u / step);
        float zs = mixf(-.34f, .40f, t) - .55f * step3(1.02f, 1.16f, t) , rise = .27f + .15f * t - .05f * sq(sat((t - 1.0f) / .16f));
        float rear = step3(.90f, 1.02f, t), front = step3(.34f, .16f, t);
        for (int j = -3; j <= cols + 3; j++) {
            float v = centipede_clip(-1 + 2.f * j / cols, 1), a = fabsf(v), a2 = a * a, z = rise + .20f * (1 - a2 * a2), side = v > 0 ? 1 : -1, zv = -.80f * a2 * a * side / w;
            int skirt = j < 0 ? -j : j > cols ? j - cols : 0;
            V3 n;
            if (skirt) {
                z -= skirt * (rise - .06f) / 3;
                n = add3(add3((V3){0}, r.n, side), r.u, .25f);
            } else {
                float g = (a - .40f) / .085f;
                zv += (1.05f * g * expf(-g * g) - .45f * a) * side;
                n = add3(add3(r.u, r.n, -zv), r.x, zs);
            }
            centipede_S *hit = centipede_put(add3(add3(r.c, r.n, v * w * u), r.u, z * u), n);
            if (!hit)
                continue;
            float grit = centipede_grit[(int)(v * 30 + 64 + k * 17) & 127][(int)(s * 26) & 127], edge = step3(.68f, .93f, a), dent = expf(-sq((a - .40f) / .095f));
            float c[3] = {.47f + .10f * grit, .034f + .02f * grit, .026f};
            centipede_blend(c, .66f, .070f, .035f, step3(.35f, .75f, a) * .6f);
            centipede_blend(c, 1.0f, .33f, .06f, edge * .9f);
            centipede_blend(c, .10f, .008f, .010f, dent * .88f);
            centipede_blend(c, .070f, .010f, .014f, rear * (1 - .25f * edge) * .95f);
            centipede_blend(c, .14f, .012f, .012f, front * .70f);
            if (skirt)
                c[0] *= .55f, c[1] *= .5f, c[2] *= .5f;
            n = centipede_unit(add3(add3(n, r.x, grit * .10f), r.n, grit * .08f));
            *hit = (centipede_S){n.x, n.y, n.z, r.c.z + z * u, c[0], c[1], c[2], skirt ? .3f : 1.15f * (1 - .55f * rear) * (1 - .8f * dent)};
        }
    }
}
static void centipede_skull(void) {
    const float u = centipede_u, step = 2.4f / (1 + .48f * centipede_lift), len = 1.42f, s0 = -.10f;
    int rows = 2 + (int)(len * u / step);
    centipede_Rib o = centipede_rib(0);
    for (int i = 0; i <= rows; i++) {
        float t = i / (float)rows, s = s0 + t * len, q = 2 * t - 1.12f, w = .77f * powf(fmaxf(0, 1 - powf(fabsf(q) / 1.13f, 2.7f)), .46f) + .02f, e = 1 - sq(sq(2 * t - 1)), es = -8 * sq(2 * t - 1) * (2 * t - 1) / len;
        centipede_Rib r = centipede_rib(fmaxf(s, 0));
        if (s < 0)
            r.c = add3(r.c, o.x, -s * u);
        int cols = 2 + (int)(2 * w * u / step);
        for (int j = -2; j <= cols + 2; j++) {
            float v = centipede_clip(-1 + 2.f * j / cols, 1), a = fabsf(v), side = v > 0 ? 1 : -1, z = .36f + .24f * (1 - a * a * a) * e, zv = -.72f * a * v * e / w, zs = .24f * (1 - a * a * a) * es;
            int skirt = j < 0 ? -j : j > cols ? j - cols : 0;
            V3 n = add3(add3(r.u, r.n, -zv + .25f * v), r.x, zs);
            if (skirt)
                z -= skirt * .12f, n = add3(add3((V3){0}, r.n, side), r.u, .3f);
            centipede_S *hit = centipede_put(add3(add3(r.c, r.n, v * w * u), r.u, z * u), n);
            if (!hit)
                continue;
            float grit = centipede_grit[(int)(v * 30 + 40) & 127][(int)(s * 26 + 40) & 127], c[3] = {.90f, .24f + .05f * grit, .045f};
            centipede_blend(c, .62f, .085f, .03f, step3(.45f, .98f, t) * .85f);
            centipede_blend(c, .45f, .08f, .03f, expf(-sq(v * w / .045f)) * step3(.10f, .0f, fabsf(t - .16f)) * .8f);
            centipede_blend(c, .16f, .02f, .015f, fmaxf(step3(.93f, .99f, t), .60f * step3(.86f, 1.0f, a)));
            n = centipede_unit(add3(n, r.n, grit * .08f));
            *hit = (centipede_S){n.x, n.y, n.z, r.c.z + z * u, c[0], c[1], c[2], .75f};
        }
    }
    for (int k = 0; k < 2; k++)
        centipede_eye[k] = centipede_spot(.30f, k ? .46f : -.46f, .54f);
}
static void centipede_bow(V3 a, V3 b, V3 c, float r0, float r1, float bend, int m, int kind) {
    V3 p[24];
    float r[24];
    for (int i = 0; i < m; i++) {
        float t = i / (m - 1.f), v = 1 - t;
        p[i] = add3(add3(add3((V3){0}, a, v * v), b, 2 * v * t), c, t * t), r[i] = mixf(r0, r1, powf(t, bend));
    }
    centipede_limb(p, r, m, kind);
}
static V3 centipede_local(centipede_Rib r, float ahead, float side, float z) {
    float u = centipede_u;
    return (V3){r.c.x + (r.x.x * ahead + r.n.x * side) * u, r.c.y + (r.x.y * ahead + r.n.y * side) * u, r.c.z + z * u};
}
static void centipede_face(void) {
    centipede_Rib r = centipede_rib(0), b = centipede_rib(1.35f);
    for (int k = 0; k < 2; k++) {
        float sgn = k ? 1 : -1, o = centipede_open, *q = centipede_feel[k], ground = r.c.z / centipede_u;
        V3 a = centipede_local(r, -.02f, sgn * .27f, .42f);
        float tz = fmaxf(q[4], .05f - ground);
        centipede_bow(a, centipede_local(r, q[2], sgn * .27f + q[3], .95f + .3f * tz), centipede_local(r, q[0], sgn * .27f + q[1], tz), .120f, .036f, .8f, 19, centipede_FEELER);
        const V3 hook[7] = {centipede_local(b, -.5f, sgn * .30f, .16f), centipede_local(b, 0, sgn * .60f, .20f), centipede_local(r, -.62f, sgn * (.98f + .15f * o), .22f), centipede_local(r, .06f, sgn * (1.14f + .42f * o), .22f), centipede_local(r, .60f, sgn * (.88f + .66f * o), .19f), centipede_local(r, .92f - .06f * o, sgn * (.20f + .72f * o), .14f), centipede_local(r, .96f - .20f * o, sgn * (-.30f + .60f * o), .10f)};
        V3 p[17];
        float fat[17];
        for (int e = 0; e < 17; e++) {
            float f = e * .25f, t;
            int c = MIN(3, (int)f);
            t = f - c;
            float t2 = t * t, t3 = t2 * t;
            p[e] = add3(add3(add3(add3((V3){0}, hook[c], -.5f * t3 + t2 - .5f * t), hook[c + 1], 1.5f * t3 - 2.5f * t2 + 1), hook[c + 2], -1.5f * t3 + 2 * t2 + .5f * t), hook[c + 3], .5f * t3 - .5f * t2), fat[e] = mixf(.31f, .05f, powf(e / 16.f, 1.6f));
        }
        centipede_limb(p, fat, 17, centipede_CLAW);
    }
}
static float centipede_floor(Point p, float s) {
    float z = 0;
    for (int j = 0; centipede_over && j < (int)(CENTIPEDE_LONG / CENTIPEDE_GAP); j += 2) {
        if (fabsf(j * CENTIPEDE_GAP - s) < 5)
            continue;
        float d = hypotf(p.x - centipede_at[j].x, p.y - centipede_at[j].y) / centipede_u;
        if (d < 1.15f)
            z = fmaxf(z, (centipede_up[j] + .45f) * step3(1.15f, .80f, d));
    }
    return z;
}
static void centipede_legs(void) {
    const float u = centipede_u;
    for (int n = 0; n < CENTIPEDE_SEG * 2 - 2; n++) {
        const centipede_Foot *f = &centipede_foot[n];
        int q = n >> 1, side = n & 1 ? 1 : -1;
        float s = centipede_hip(q), w = centipede_girth(s), g = f->g < 1 ? sinf(f->g * LG_PI) : 0, pos = q / (CENTIPEDE_SEG - 1.f);
        centipede_Rib r = centipede_rib(s);
        int k = (int)(s / CENTIPEDE_GAP);
        float up = r.c.z / u - centipede_up[k], air = step3(.25f, .85f, up), base = centipede_floor(f->at, s);
        base = fminf(base, r.c.z / u + .15f);
        V3 hip = add3(add3(r.c, r.n, side * w * .84f * u), r.u, .20f * u), tip = {f->at.x, f->at.y, (base + .03f + .50f * g) * u};
        if (air > 0) {
            float wave = sinf(centipede_t * 13 - q * .9f + n % 2 * 2);
            V3 hang = add3(add3(add3(r.c, r.n, side * (2.45f + .1f * wave) * u), r.x, (.45f + .30f * wave) * u), (V3){0, 0, 1}, -.35f * u);
            tip = centipede_mix(tip, hang, air);
        }
        V3 d = add3(tip, hip, -1);
        float l = sqrtf(centipede_dot(d, d)), most = 2.95f * u;
        if (l > most)
            tip = add3(hip, d, most / l), d = add3(tip, hip, -1), l = most;
        float arch = sqrtf(fmaxf(.04f, 1 - sq(l / (3.12f * u)))) * 1.25f + .10f * g, bow = mixf(.42f, -.42f, pos) * (.5f + arch * .5f);
        static const float at[] = {0, .13f, .40f, .66f, .86f, 1}, high[] = {0, .30f, .84f, .74f, .34f, 0}, fat[] = {.125f, .145f, .125f, .098f, .066f, .028f};
        V3 p[6];
        for (int e = 0; e < 6; e++) {
            p[e] = add3(hip, d, at[e]);
            p[e] = add3(p[e], r.x, high[e] * bow * u), p[e].z += high[e] * arch * .72f * u;
        }
        centipede_limb(p, fat, 6, centipede_LEG);
    }
    centipede_Rib r = centipede_rib(CENTIPEDE_LONG - .35f);
    for (int k = 0; k < 2; k++) {
        float sgn = k ? 1 : -1, sway = .10f * sinf(centipede_t * .9f + k * 1.6f) * (1 - .6f * sat(centipede_v / 6));
        static const float back[] = {0, .95f, 1.85f, 2.65f, 3.40f, 4.05f, 4.45f}, out[] = {.36f, .66f, .98f, 1.16f, 1.20f, 1.12f, 1.02f}, high[] = {.26f, .46f, .56f, .50f, .34f, .16f, .05f}, fat[] = {.20f, .245f, .225f, .190f, .150f, .105f, .035f};
        V3 p[7];
        for (int e = 0; e < 7; e++) {
            centipede_Rib b = centipede_rib(CENTIPEDE_LONG - .35f + back[e]);
            V3 line = centipede_local(r, -back[e], sgn * out[e] + sway * back[e] * .4f, high[e]), bent = centipede_local(b, 0, sgn * out[e] + sway * back[e] * .4f, high[e]);
            p[e] = centipede_mix(line, bent, .6f);
        }
        centipede_limb(p, fat, 7, centipede_HIND);
    }
}

static void centipede_earth(void) {
    float sx[16], sy[16], sr[16];
    for (int n = 0; n < 16; n++)
        sx[n] = PW * rand1(n * 3 + 411), sy[n] = PH / CENTIPEDE_CT * (.05f + .93f * rand1(n * 3 + 412)), sr[n] = PH * (.006f + .013f * sq(rand1(n * 3 + 413)));
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH / CENTIPEDE_CT, a = x / PH, b = y / PH;
            float warp = fbm(a * 2.2f + 3, b * 2.2f + 8), h = fbm(a * 5 + warp * 2, b * 7.5f + warp * 2.4f + 30), hx = fbm((x + 9) / PH * 5 + warp * 2, (y + 9) / PH * 7.5f + warp * 2.4f + 30);
            float big = fbm(a * 1.2f + 40, b * 1.5f + 7), l = .80f + .55f * (big - .5f) + (h - hx) * 3.2f + (h - .5f) * .35f + (grain[k] - .5f) * .10f;
            float wet = step3(.50f, .68f, fbm(a * 1.9f + 70, b * 2.3f + 11));
            l *= 1 - .16f * wet;
            float R = .150f * l, G = .170f * l, B = .194f * l + .010f * wet;
            for (int n = 0; n < 16; n++) {
                float u = (x - sx[n]) / sr[n], v = (y - sy[n]) / sr[n] * 1.25f;
                if (fabsf(u) > 3.5f || fabsf(v) > 3.5f)
                    continue;
                float r = hypotf(u, v) * (1 + .25f * (noise(u * 1.3f + n * 9 + 9, v * 1.3f + 30) - .5f)), t = fmaxf(0, fminf(1.2f, (u * CENTIPEDE_LX + v * CENTIPEDE_LY) / .596f)), away = hypotf(u - t * CENTIPEDE_LX, v - t * CENTIPEDE_LY);
                float dark = r > 1 ? 1 - .5f * step3(1.15f, .7f, away) : (.62f + .75f * sat(-u * .5f - v * .42f + .62f * sqrtf(1 - r * r * .95f)));
                R *= dark, G *= dark, B *= dark;
            }
            float veil = 1 - .55f * step3(.35f, 1.0f, hypotf((x - PW * .5f) / PW * 1.25f, (y * CENTIPEDE_CT - PH * .5f) / PH * 1.35f));
            field[1][k] = R * veil, field[2][k] = G * veil, field[3][k] = B * veil, field[4][k] = .015f + .09f * sat(l * .8f) + .25f * (h - .5f);
        }
}
static void centipede_blur(float *f, int r) {
    const int w = centipede_w, h = centipede_h;
    float *t = centipede_bl + (size_t)2 * w * h, *sum = centipede_bl + (size_t)3 * w * h, k = 1.f / (2 * r + 1);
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
static void centipede_light(const centipede_S *s, float x, float y, float *out) {
    static const V3 eye = {0, CENTIPEDE_TILT, CENTIPEDE_CT}, moon = {-.4903f, -.3638f, .7920f}, half = {-.2741f, .0258f, .9514f};
    V3 n = {s->x, s->y, s->z};
    const float u = centipede_u;
    float gx0 = (x + s->h * CENTIPEDE_LX) / centipede_q + 8, gy0 = (y + s->h * CENTIPEDE_LY) / centipede_q + 8, sun = 0, high = s->h + .16f * u;
    for (int k = 0; k < 5; k++) {
        int i = (int)(gx0 + (k == 1) * 1.5f - (k == 2) * 1.5f), j = (int)(gy0 + (k == 3) * 1.5f - (k == 4) * 1.5f);
        sun += i < 0 || j < 0 || i >= centipede_w || j >= centipede_h || centipede_sh[j * centipede_w + i] < high ? .2f : 0;
    }
    float nl = fmaxf(0, centipede_dot(n, moon)), nh = fmaxf(0, centipede_dot(n, half)), rim = 1 - fmaxf(0, centipede_dot(n, eye)), sheen = sq(sq(sq(nh)));
    sheen *= sheen;
    float spark = sq(sheen) * sheen, sky = .20f + .16f * n.z;
    rim *= rim * rim;
    V3 l = {mx - x, my / CENTIPEDE_CT - y, 1.6f * u - s->h};
    float near = 1 / (1 + centipede_dot(l, l) / sq(3.0f * u));
    l = centipede_unit(l);
    float pl = fmaxf(0, centipede_dot(n, l)), ph = sq(sq(sq(fmaxf(0, centipede_dot(n, centipede_unit(add3(l, eye, 1)))))));
    float m = nl * (.22f + .78f * sun) * .78f, g = s->gl * (.25f + .75f * sun) * (.030f * sheen + .52f * spark), w = near * pl * .62f, q = near * s->gl * .07f * ph * ph, e = rim * .05f * s->gl;
    out[0] = s->r * (sky + m + w * 1.15f) + g * .94f + q + e * .8f;
    out[1] = s->g * (sky + m + w) + g * .84f + q * .78f + e * .9f;
    out[2] = s->b * (sky * 1.15f + m * 1.05f + w * .5f) + g * .88f + q * .48f + e * 1.2f;
}
static char centipede_tone(float d, float rough) { return centipede_ramp[(int)(sat(d) * 9.9f + rough * .95f)]; }
static char centipede_glyph(const float *lum, float dense, float rough) {
    float top = 1e-4f, want[6], best = 1e9f;
    int pick = 0;
    for (int k = 0; k < 6; k++)
        top = fmaxf(top, lum[k]);
    for (int k = 0; k < 6; k++)
        want[k] = lum[k] / top * dense;
    for (int c = 0; c < centipede_sets; c++) {
        int g = centipede_set[c] - 32;
        float e = 0;
        for (int k = 0; k < 6; k++)
            e += sq(centipede_ink[g][k] - want[k]);
        e *= 1 + .25f * rand1((uint32_t)(rough * 65535) * 101u + g);
        if (e < best)
            best = e, pick = g;
    }
    return pick + 32;
}
static void centipede_begin(void) {
    const float u = centipede_u = fminf(PH * 1.07f, PW * .66f) / CENTIPEDE_LONG;
    centipede_q = fmaxf(4, u / 11);
    centipede_w = (int)(PW / centipede_q) + 16, centipede_h = (int)(PH / CENTIPEDE_CT / centipede_q) + 16;
    size_t n = (size_t)GW * 2 * GH * 3, m = (size_t)centipede_w * centipede_h;
    free(centipede_z), free(centipede_s), free(centipede_sh), free(centipede_bl);
    centipede_z = malloc(n * sizeof(float)), centipede_s = malloc(n * sizeof *centipede_s), centipede_sh = malloc(m * sizeof(float)), centipede_bl = malloc((m * 3 + centipede_w) * sizeof(float));
    if (!centipede_z || !centipede_s || !centipede_sh || !centipede_bl)
        exit(1);
    for (int g = 0; g < NG; g++) {
        centipede_full[g] = 0;
        for (int k = 0; k < 6; k++) {
            float t = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    t += font[g][k / 2 * 4 + y][k % 2 * 3 + x] * (x == (k % 2 ? 0 : 3) ? .5f : 1);
            centipede_ink[g][k] = t / (14 * 255), centipede_full[g] += t / (14 * 255 * 6);
        }
    }
    static const char glyphs[] = " .:-=+#%&@/\\|',\"^_*";
    _Static_assert(sizeof glyphs <= sizeof centipede_set, "glyphs");
    memcpy(centipede_set, glyphs, sizeof glyphs);
    centipede_sets = sizeof glyphs - 1;
    for (int a = 1; a < 11; a++)
        for (int b = a; b > 0 && centipede_full[centipede_ramp[b] - 32] < centipede_full[centipede_ramp[b - 1] - 32]; b--) {
            char c = centipede_ramp[b];
            centipede_ramp[b] = centipede_ramp[b - 1], centipede_ramp[b - 1] = c;
        }
    for (int k = 0; k < 128 * 128; k++)
        centipede_grit[k / 128][k % 128] = noise(k % 128 * .25f, k / 128 * .25f) - .5f;
    float s = 1.12f, sum = 0;
    for (int k = 0; k < CENTIPEDE_SEG; k++)
        sum += centipede_len[k] = k == 0 ? .95f : k == 6 || k == 7 || k == 20 ? 1.12f : (k & 1) == (k > 6) ? 1.12f : .90f;
    for (int k = 0; k < CENTIPEDE_SEG; k++)
        centipede_len[k] *= (CENTIPEDE_LONG - 1.12f) / sum, centipede_start[k] = s, s += centipede_len[k];
    centipede_earth();
    float flip = mx > PW * .5f ? 1 : -1, high = PH / CENTIPEDE_CT;
    centipede_head = P(PW * .5f - flip * PW * .30f, high * .35f), centipede_course = centipede_ang = centipede_look = tau / 4;
    for (int k = 0; k < CENTIPEDE_N + 2; k++)
        centipede_path[k] = P(centipede_head.x, centipede_head.y - k * CENTIPEDE_GAP * u);
    centipede_rem = centipede_way = centipede_v = centipede_amp = centipede_rel = centipede_t = centipede_still = centipede_wound = centipede_wish = centipede_lift = centipede_open = centipede_fuss = centipede_beat = centipede_spin = centipede_shy = 0;
    centipede_side = 1, centipede_hit = -1, centipede_mode = 0, centipede_lean = P(0, 0), centipede_mouse = centipede_goal();
    memset(centipede_up, 0, sizeof centipede_up), memset(centipede_feel, 0, sizeof centipede_feel);
    for (int k = 0; k < CENTIPEDE_N; k++)
        centipede_at[k] = (V3){centipede_path[k].x, centipede_path[k].y, 0};
    centipede_pose(.01f);
    for (int k = 0; k < CENTIPEDE_SEG * 2; k++)
        centipede_foot[k] = (centipede_Foot){.at = centipede_home(k, 0), .g = 1};
    Point via[2] = {P(PW * .5f - flip * PW * .22f, high * .72f), P(PW * .5f, high * .40f)};
    for (int q = 0; q < 2; q++)
        for (int k = 0; k < 150 && separation(centipede_head, via[q]) > 3.8f * u; k++)
            centipede_still = 0, centipede_step(.0167f, via[q]);
    for (int k = 0; k < 90; k++)
        centipede_step(.0167f, centipede_goal());
}
static void centipede(bool first) {
    float dt = lg_clock(first);
    if (first)
        centipede_begin();
    const float u = centipede_u;
    if (lg_flick(40, 1.8f) && centipede_hit < 0)
        centipede_wish = 3;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        centipede_step(fminf(left, .0167f), centipede_goal());

    const int wide = GW * 2;
    if (first || centipede_box[2] < centipede_box[0])
        centipede_box[0] = centipede_box[1] = 0, centipede_box[2] = GW - 1, centipede_box[3] = GH - 1;
    for (int j = centipede_box[1] * 3; j < (centipede_box[3] + 1) * 3; j++)
        for (int i = centipede_box[0] * 2; i < (centipede_box[2] + 1) * 2; i++)
            centipede_z[j * wide + i] = -1e9f;
    centipede_box[0] = GW, centipede_box[1] = GH, centipede_box[2] = centipede_box[3] = -1;
    size_t count = (size_t)centipede_w * centipede_h;
    memset(centipede_sh, 0, count * sizeof(float));
    for (int k = 0; k < CENTIPEDE_SEG; k++)
        centipede_shell(k);
    centipede_skull(), centipede_face(), centipede_legs();

    float *low = centipede_bl, *high = centipede_bl + count;
    for (size_t k = 0; k < count; k++)
        high[k] = centipede_sh[k] > 1.15f * u, low[k] = (centipede_sh[k] > .01f * u) - high[k];
    centipede_blur(low, 1), centipede_blur(low, 1), centipede_blur(high, 2), centipede_blur(high, 3);

    const float lamp = 1 / sq(PH * .16f);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, sy = (j + .5f) * CH, y = sy / CENTIPEDE_CT;
            int si = MIN((int)(x / centipede_q) + 8, centipede_w - 1), sj = MIN((int)(y / centipede_q) + 8, centipede_h - 1);
            size_t q = (size_t)sj * centipede_w + si;
            float r2 = (sq(x - mx) + sq(sy - my)) * lamp, near = 1 / (1 + r2) / (1 + .3f * r2), lit = (1 - .80f * low[q]) * (1 - .62f * high[q]), warm = near * (.25f + .75f * lit);
            float R = field[1][k] * (lit + warm * 1.0f), G = field[2][k] * (lit + warm * .58f), B = field[3][k] * (lit + warm * .12f), c[3] = {R, G, B};
            bool any = false;
            int at = j * 3 * wide + i * 2;
            if (i >= centipede_box[0] && i <= centipede_box[2] && j >= centipede_box[1] && j <= centipede_box[3])
                for (int z = 0; z < 6; z++)
                    any |= centipede_z[at + z / 2 * wide + z % 2] > -1e8f;
            char ch;
            if (!any)
                ch = ".:;+x%#"[(int)(sat((field[4][k] * 3.2f + .10f) * (.45f + .55f * lit) + .12f * near) * 5.0f + grain[k] * 1.4f)];
            else {
                float lum[6], bright = 0, least = 9, most = 0;
                c[0] = c[1] = c[2] = 0;
                for (int e = 0; e < 6; e++) {
                    int z = at + e / 2 * wide + e % 2;
                    float o[3] = {R, G, B};
                    if (centipede_z[z] > -1e8f) {
                        const centipede_S *s = centipede_s + z;
                        float px = (i + (e % 2 + .5f) / 2) * CW, py = ((j + (e / 2 + .5f) / 3) * CH + s->h * CENTIPEDE_TILT) / CENTIPEDE_CT;
                        centipede_light(s, px, py, o);
                        if (i > 0 && i < GW - 1 && j > 0 && j < GH - 1) {
                            float over = fmaxf(fmaxf(centipede_z[z - 1], centipede_z[z + 1]), fmaxf(centipede_z[z - wide], centipede_z[z + wide]));
                            if (over > centipede_z[z] + .13f * u)
                                o[0] *= .5f, o[1] *= .5f, o[2] *= .5f;
                        }
                    }
                    lum[e] = o[0] * .4f + o[1] * .5f + o[2] * .1f;
                    float weigh = lum[e] + .02f;
                    c[0] += o[0] * weigh, c[1] += o[1] * weigh, c[2] += o[2] * weigh, bright += lum[e] / 6, least = fminf(least, lum[e]), most = fmaxf(most, lum[e]);
                }
                float even = bright / fmaxf(1e-4f, c[0] * .4f + c[1] * .5f + c[2] * .1f);
                c[0] *= even, c[1] *= even, c[2] *= even;
                ch = least < .52f * most ? centipede_glyph(lum, .50f + .25f * sat(bright * 2), grain[k]) : centipede_tone(.26f + 2.1f * bright, grain[k]);
            }
            float gain = 1 / (.172f + .828f * centipede_full[ch - 32]);
            c[0] *= gain, c[1] *= gain, c[2] *= gain;
            tone(c, c + 1, c + 2);
            cell(i, j, ch, c[0], c[1], c[2]);
        }
    for (int k = 0; k < 2; k++) {
        V3 e = centipede_eye[k];
        float big = .125f * fmaxf(0, e.z / u - 1.1f);
        e.x += (e.x - centipede_pivot.x) * big, e.y += (e.y - centipede_pivot.y) * big;
        int i = (int)floorf(e.x / CW), j = (int)floorf((e.y * CENTIPEDE_CT - e.z * CENTIPEDE_TILT) / CH);
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
            for (int b = -(int)(u * .13f / CH); b <= (int)(u * .13f / CH); b++)
                for (int a = -(int)(u * .13f / CW); a <= (int)(u * .13f / CW); a++)
                    if ((unsigned)(i + a) < (unsigned)GW && (unsigned)(j + b) < (unsigned)GH)
                        cell(i + a, j + b, a || b ? ' ' : '.', a || b ? .06f : .30f, a || b ? .05f : .28f, a || b ? .06f : .30f);
    }
}
#undef CENTIPEDE_CT
#undef CENTIPEDE_TILT
#undef CENTIPEDE_LX
#undef CENTIPEDE_LY
#undef CENTIPEDE_N
#undef CENTIPEDE_GAP
#undef CENTIPEDE_LONG
#undef CENTIPEDE_SEG
#undef CENTIPEDE_STOP
#undef CENTIPEDE_STRIDE
#undef CENTIPEDE_RING
