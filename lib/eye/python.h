// ---- python: a Burmese python from above that hunts the pointer over moonlit leaf litter.
// The head leaves a path and every joint of the body lies on that path at its own arc length,
// so nothing slides sideways. Only the raised neck is free: it turns the head and it strikes.
// Drawn on a grid of 2x3 samples per cell; the glyph is the one whose ink fits the samples best.
#define python_N 330    // joints, snout to tail tip
#define python_LONG 2.7f // body length in units; all sizes are in units of python_u px
#define python_FAT .055f
#define python_HEAD .170f
#define python_TS 1500 // skin texture, along and across
#define python_TV 48
#define python_COLS 2
#define python_ROWS 3
typedef struct {
    float s, v; // body: arc length px, -1..1 across; head: 0..1 from the snout, -1..1 across
    int kind;   // 0 ground, 1 body, 2 head, 3 lower jaw
} python_hit;
static Point python_path[python_N + 2], python_at[python_N];
static float python_ca[python_N], python_sa[python_N], python_dir[python_N], python_rad[python_N], python_mid[python_N]; // heading, radius, height of the axis
static float python_u, python_gap, python_rem, python_ang, python_course, python_way, python_v, python_amp;
static float python_look, python_rel, python_wish, python_shy, python_grip, python_fold, python_bend[3], python_still, python_turned, python_side, python_hit_t, python_w, python_gape, python_lick;
static Point python_prey, python_pull, python_head, python_mouse, python_ref, python_mid0;
static int python_mode; // 0 hunting, 1 coiling round the pointer, 2 settled
static float *python_z, (*python_ground)[3], (*python_skin)[3], python_ink[NG][python_COLS * python_ROWS], python_full[NG];
static python_hit *python_q;
static char *python_leaf;
// Half width along the body, fraction of the thickest part (python_FAT), by s / length.
static const float python_girth[][2] = {{0, .50f}, {.055f, .47f}, {.09f, .53f}, {.15f, .72f}, {.24f, .89f}, {.36f, .98f}, {.50f, 1}, {.62f, .96f}, {.74f, .80f}, {.83f, .60f}, {.88f, .44f}, {.94f, .25f}, {.98f, .12f}, {1, .05f}};
// Half width of the head in head lengths: blunt snout, eyes at .31, jaw angle at .80, neck.
static const float python_skull[][2] = {{0, .045f}, {.02f, .088f}, {.07f, .122f}, {.18f, .152f}, {.31f, .185f}, {.48f, .225f}, {.66f, .274f}, {.80f, .292f}, {.90f, .262f}, {1, .205f}, {1.12f, .165f}};
#define python_TAB(t, x) python_tab(t, sizeof t / sizeof *t, x)
static float python_tab(const float (*t)[2], int n, float x) {
    if (x <= t[0][0])
        return t[0][1];
    for (int k = 1; k < n; k++)
        if (x < t[k][0]) {
            float f = (x - t[k - 1][0]) / (t[k][0] - t[k - 1][0]);
            return mixf(t[k - 1][1], t[k][1], f * f * (3 - 2 * f) * .5f + f * .5f);
        }
    return t[n - 1][1];
}
static float python_wrap(float a) { return a - tau * roundf(a / tau); }
static float python_clip(float a, float m) { return fmaxf(-m, fminf(m, a)); }
static void python_mix(float *c, float r, float g, float b, float t) { c[0] = mixf(c[0], r, t), c[1] = mixf(c[1], g, t), c[2] = mixf(c[2], b, t); }

// Saddles with dark rims on golden tan, smaller flank blotches between them, pale belly edge.
static void python_dye(void) {
    const float P0 = 1 / 26.f;
    for (int i = 0; i < python_TS; i++)
        for (int k = 0; k < python_TV; k++) {
            float s = i / (float)python_TS, a = (k + .5f) / python_TV * 2 - 1, *c = python_skin[i * python_TV + k], f = 9, pick = 0;
            float wob = (fbm(s * 150 + 3, a * 3.2f + 7) - .5f) * .85f, spot = noise(s * 420, a * 9 + 40);
            int n0 = (int)floorf(s / P0);
            for (int n = n0 - 1; n <= n0 + 1; n++) {
                uint32_t q = (uint32_t)(n + 9) * 977u;
                float ds = s / P0 - n - .5f - .16f * (rand1(q) - .5f), da = a - .22f * (rand1(q + 1) - .5f);
                float x = fabsf(ds + da * .5f * (rand1(q + 2) - .5f)) / (.38f + .12f * rand1(q + 3)), y = fabsf(da) / (.44f + .18f * rand1(q + 4));
                float d = powf(x * x * x + y * y * y, 1 / 3.f);
                if (d < f)
                    f = d, pick = rand1(q + 5);
                for (int e = -1; e <= 1; e += 2) {
                    q = (uint32_t)(n + 9) * 1931u + e * 7;
                    x = fabsf(s / P0 - n - .02f - .3f * (rand1(q) - .5f)) / (.26f + .12f * rand1(q + 1)), y = fabsf(a * e - .78f) / (.15f + .06f * rand1(q + 2));
                    d = sqrtf(x * x + y * y);
                    if (d < f)
                        f = d, pick = .9f;
                }
            }
            f += wob;
            c[0] = .92f, c[1] = .70f, c[2] = .31f;
            python_mix(c, .96f, .80f, .50f, step3(.62f, .95f, fabsf(a)) * .8f);
            python_mix(c, .60f, .40f, .17f, step3(.60f, .85f, spot) * .35f);
            python_mix(c, 1.0f, .84f, .48f, step3(1.32f, 1.12f, f) * .6f);
            python_mix(c, .060f, .036f, .024f, step3(1.10f, .98f, f));
            python_mix(c, .265f, .165f, .090f, step3(.88f, .70f, f));
            python_mix(c, .47f, .315f, .150f, step3(.44f, .10f, f) * (pick > .45f) * .7f);
        }
}
// Fallen leaves, painted once: colour per sample, then the best glyph per cell.
static void python_litter(void) {
    int w = GW * python_COLS, h = GH * python_ROWS;
    const float sx = CW / (float)python_COLS, sy = CH / (float)python_ROWS;
    for (int j = 0, k = 0; j < h; j++)
        for (int i = 0; i < w; i++, k++) {
            float a = .35f + .5f * fbm(i * sx / 26, j * sy / 26);
            python_ground[k][0] = .062f * a, python_ground[k][1] = .056f * a, python_ground[k][2] = .050f * a;
        }
    int n = (int)(PW * (float)PH / sq(python_u) * 330);
    static const float hue[5][3] = {{.098f, .066f, .044f}, {.084f, .066f, .050f}, {.112f, .073f, .042f}, {.070f, .062f, .054f}, {.064f, .069f, .048f}};
    for (int q = 0; q < n; q++) {
        uint32_t id = (uint32_t)q * 6151u + 5;
        float x0 = rand1(id) * PW, y0 = rand1(id + 1) * PH, a = rand1(id + 2) * tau, l = python_u * (.024f + .028f * rand1(id + 3)), wide = .30f + .16f * rand1(id + 4), ca = cosf(a), sa = sinf(a), lit = (.40f + .75f * rand1(id + 6)) * mixf(.45f, 1, q / (float)n);
        const float *c = hue[(int)(rand1(id + 5) * 4.99f)];
        float curl = (rand1(id + 7) - .5f) * .5f;
        for (int j = MAX(0, (int)((y0 - l) / sy)); j <= MIN(h - 1, (int)((y0 + l * 1.3f) / sy)); j++)
            for (int i = MAX(0, (int)((x0 - l) / sx)); i <= MIN(w - 1, (int)((x0 + l * 1.3f) / sx)); i++) {
                float x = (i + .5f) * sx - x0, y = (j + .5f) * sy - y0, u = (x * ca + y * sa) / l, v = (y * ca - x * sa) / l + curl * (u * u - .3f);
                float *g = python_ground[j * w + i], edge = wide * (1 - u * u) * (1 - .25f * u);
                if (fabsf(u) < 1 && fabsf(v) < edge) {
                    float side = v * -ca - u * sa * .2f > 0 ? 1.12f : .80f, vein = fabsf(v) < .035f ? .55f : 1 - .22f * (sinf((u * 3 - fabsf(v) * 3) * 7) > .55f);
                    float t = lit * side * vein * (.8f + .4f * fabsf(v) / edge);
                    g[0] = c[0] * t, g[1] = c[1] * t, g[2] = c[2] * t;
                } else {
                    x -= l * .10f, y -= l * .13f, u = (x * ca + y * sa) / l, v = (y * ca - x * sa) / l + curl * (u * u - .3f);
                    if (fabsf(u) < 1 && fabsf(v) < wide * (1 - u * u))
                        g[0] *= .55f, g[1] *= .55f, g[2] *= .58f;
                }
            }
    }
}
// Glyph and gain for six samples: ink where the samples are bright.
static char python_glyph(const float *lum, float dense, float rough, float *gain) {
    float top = 1e-4f, want[python_COLS * python_ROWS], best = 1e9f;
    for (int k = 0; k < python_COLS * python_ROWS; k++)
        top = fmaxf(top, lum[k]);
    for (int k = 0; k < python_COLS * python_ROWS; k++)
        want[k] = lum[k] / top * dense;
    int pick = 0;
    for (int g = 0; g < NG; g++) {
        if (python_full[g] < 0)
            continue;
        float e = 0;
        for (int k = 0; k < python_COLS * python_ROWS && e < best; k++)
            e += sq(python_ink[g][k] - want[k]);
        if (e < best && (e *= 1 + .5f * rand1((uint32_t)(rough * 65535) * 101u + g)) < best)
            best = e, pick = g;
    }
    *gain = 1 / (.172f + .828f * python_full[pick]);
    return pick + 32;
}
static void python_advance(float ang, float d) {
    python_head = P(python_head.x + cosf(ang) * d, python_head.y + sinf(ang) * d);
    python_rem += d;
    while (python_rem >= python_gap) {
        python_rem -= python_gap;
        memmove(python_path + 1, python_path, sizeof(Point) * (python_N + 1));
        python_path[0] = P(python_head.x - cosf(ang) * python_rem, python_head.y - sinf(ang) * python_rem);
    }
}
static void python_steer(float dt, Point goal) {
    const float u = python_u, tight = (python_mode ? .100f : .130f) * u, rest = .165f * u;
    float dx = goal.x - python_head.x, dy = goal.y - python_head.y, far = hypotf(dx, dy), want, to, amp, room = python_w > 0 ? far : fminf(far, separation(goal, python_at[0]) + .055f * u);
    python_still = separation(goal, python_mouse) > 2 ? 0 : python_still + dt;
    python_mouse = goal;
    if ((python_mode == 1 && separation(goal, python_ref) > .10f * u) || (python_mode == 2 && far > .30f * u))
        python_mode = 0;
    if (python_mode == 0 && far < rest * 1.25f && python_still > 3.2f && python_hit_t < 0) {
        float mx0 = fminf(.40f * u, PW * .5f), my0 = fminf(.40f * u, PH * .5f);
        python_mode = 1, python_ref = goal, python_turned = 0;
        python_mid0 = P(fmaxf(mx0, fminf(PW - mx0, goal.x)), fmaxf(my0, fminf(PH - my0, goal.y)));
        dx = python_mid0.x - python_head.x, dy = python_mid0.y - python_head.y;
        python_side = cosf(python_course) * dy - sinf(python_course) * dx > 0 ? 1 : -1;
    }
    if (python_mode) { // an inward spiral, one body width per turn
        const float whole = 2.60f * u;
        float ex = (python_head.x - python_mid0.x) / 1.12f, ey = python_head.y - python_mid0.y, a = atan2f(ey, ex), r = hypotf(ex, ey);
        float ring = u * mixf(.285f, .150f, sat(python_turned / whole)) * (1 + .10f * sinf(2 * a + 1) + .07f * sinf(3 * a + python_turned / u));
        to = a + python_side * (tau / 4 + python_clip((r - ring) / (.16f * u), 1.25f));
        want = python_mode == 2 ? .30f * u * fmaxf(0, sinf(lg_time * .4f) - .8f) : .46f * u * fminf(1, (whole - python_turned) / (.4f * u) + .06f), amp = .10f; // later it only shifts now and then
        python_turned += python_v * dt;
        if (python_mode == 1 && python_turned > whole - .02f * u)
            python_mode = separation(python_mid0, goal) > .12f * u ? 0 : 2, python_still = python_mode ? python_still : -1e9f;
    } else {
        to = atan2f(dy, dx), want = python_clip(2.7f * fmaxf(room - rest, 0), 1.7f * u);
        amp = 1.12f * sat((far - rest) / (.55f * u)) * (1 - .9f * sat(1.2f * fabsf(python_wrap(to - python_course))));
    }
    want = fminf(want, mixf(9, 1.0f, sat(python_w * 3)) * u);
    python_v += (want - python_v) * (1 - expf(-dt * 8));
    if (python_v < .002f * u && want <= 0)
        python_v = 0;
    python_amp += (amp - python_amp) * (1 - expf(-dt * 5));
    python_course += python_clip(python_wrap(to - python_course), python_v / tight * dt);
    python_way += python_v * dt;
    python_ang += python_clip(python_wrap(python_course + python_amp * sinf(python_way / u * tau / .74f) - python_ang), python_v / (python_mode ? .090f * u : .108f * u) * dt);
    python_advance(python_ang, python_v * dt);
}
// Lays the free neck from its root to the snout with three bends added; returns the snout.
static Point python_chain(const float *base, const float *c, int reach, int skull, Point p) {
    for (int k = reach - 1; k >= 0; k--) {
        float x = (k - skull) / (float)(reach - skull), a = base[k];
        if (x > 0 && (c[0] != 0 || c[1] != 0 || c[2] != 0))
            a += step3(0, .25f, x) * (c[0] * step3(1, .45f, x) + c[1] * sinf(tau * x) + c[2] * sinf(tau * .5f * x));
        p = P(p.x + cosf(a) * python_gap, p.y + sinf(a) * python_gap);
        python_at[k] = p, python_dir[k] = a;
    }
    return p;
}
// Puts the joints on the path, then bends the free neck: gaze, S-shaped wind-up, strike.
static void python_pose(float t, float dt) {
    const float u = python_u, gap = python_gap, f = 1 - python_rem / gap;
    const int neck = (int)(.48f * u / gap), reach = (int)(.95f * u / gap), skull = (int)(python_HEAD * u / gap);
    for (int k = 0; k < python_N; k++) {
        float s = k / (python_N - 1.f), chest = expf(-sq((s - .30f) / .16f));
        python_at[k] = k ? lerp(python_path[k - 1], python_path[k], f) : python_head;
        python_rad[k] = python_FAT * u * python_TAB(python_girth, s) * (1 + .042f * chest * sinf(t * 1.5f));
    }
    for (int k = 0; k < python_N - 1; k++) {
        float a = atan2f(python_at[k].y - python_at[k + 1].y, python_at[k].x - python_at[k + 1].x);
        python_dir[k] = k ? python_dir[k - 1] + python_wrap(a - python_dir[k - 1]) : a;
    }
    python_dir[python_N - 1] = python_dir[python_N - 2];
    float rel = python_look - python_dir[0];
    rel -= tau * roundf((rel - python_rel) / tau);
    if (fabsf(rel) > 3.6f)
        rel = python_wrap(rel);
    rel = python_clip(rel, 2.3f) - python_rel;
    python_rel = rel = python_rel + python_clip(rel, (fabsf(rel) > .9f ? 4 : 10) * dt); // to the other side it swings, it never flips
    python_fold += python_clip(python_side - python_fold, 2.5f * dt);
    float gaze = python_dir[0] + rel, base[python_N];
    for (int k = 0; k < reach; k++)
        base[k] = python_dir[k] + (gaze - python_dir[k]) * step3(neck, skull, k) + (k > skull && k < neck ? python_shy * python_fold * sinf(tau * (k - skull) / (neck - skull)) : 0);
    // The strike moves the snout along its own track and three smooth bends of the neck follow it,
    // solved from the last frame on, so the neck keeps its length and never jumps.
    const Point root = python_at[reach];
    static const float none[3] = {0};
    if (python_hit_t >= 0) {
        float T = python_hit_t, back = .20f * u * step3(.02f, .40f, T) * step3(.60f, .49f, T) * python_grip, go = step3(.49f, .62f, T) * step3(1.60f, .85f, T) * python_grip, l;
        Point n = python_chain(base, none, reach, skull, root), to = python_prey;
        l = hypotf(to.x - root.x, to.y - root.y) / (.95f * reach * gap);
        if (l > 1) // no further than the neck is long
            to = lerp(root, to, 1 / l);
        to = P(n.x + (to.x - n.x) * go + python_pull.x * back, n.y + (to.y - n.y) * go + python_pull.y * back);
        const float was[3] = {python_bend[0], python_bend[1], python_bend[2]};
        for (int pass = 0; pass < 8; pass++) {
            Point p = python_chain(base, python_bend, reach, skull, root), J[3];
            float ex = to.x - p.x, ey = to.y - p.y, far = hypotf(ex, ey), cut = fminf(1, .10f * u / fmaxf(far, 1)), xx = sq(.12f * u), yy = xx, xy = 0;
            for (int q = 0; q < 3; q++) {
                float c[3] = {python_bend[0], python_bend[1], python_bend[2]};
                c[q] += .01f;
                Point o = python_chain(base, c, reach, skull, root);
                J[q] = P((o.x - p.x) * 100, (o.y - p.y) * 100);
                xx += sq(J[q].x), yy += sq(J[q].y), xy += J[q].x * J[q].y;
            }
            float det = 1 / (xx * yy - xy * xy), fx = (yy * ex - xy * ey) * cut * det, fy = (xx * ey - xy * ex) * cut * det;
            float next[3];
            for (int q = 0; q < 3; q++)
                next[q] = python_clip(was[q] + python_clip(python_bend[q] + python_clip(J[q].x * fx + J[q].y * fy, .15f) - was[q], 8 * dt), 2.2f);
            if (separation(python_chain(base, next, reach, skull, root), to) >= far)
                break; // as near as it gets
            memcpy(python_bend, next, sizeof next);
        }
    }
    if (python_hit_t < 0 || python_hit_t > .9f)
        for (int q = 0; q < 3; q++)
            python_bend[q] *= expf(-dt * 3.5f);
    python_chain(base, python_bend, reach, skull, root);
    for (int k = python_N * 88 / 100; k < python_N; k++) { // the tail tip never lies quite still
        float x = (k - python_N * .88f) / (python_N * .12f), o = .016f * u * x * x * sinf(t * .8f - x * 2);
        python_at[k].x -= sinf(python_dir[k]) * o, python_at[k].y += cosf(python_dir[k]) * o;
    }
    for (int k = 0; k < python_N; k++)
        python_ca[k] = cosf(python_dir[k]), python_sa[k] = sinf(python_dir[k]);
    // Later parts of the path lie on top of older ones, as round bodies would.
    for (int k = python_N - 1; k >= 0; k--) {
        float r = k < skull ? .038f * u : python_rad[k], c = .8f * r;
        for (int j = k + (int)(.16f * u / gap); j < python_N; j += 2) {
            float sum = r + python_rad[j], dx = python_at[k].x - python_at[j].x, dy = python_at[k].y - python_at[j].y, d2 = dx * dx + dy * dy;
            if (d2 < sum * sum)
                c = fmaxf(c, python_mid[j] + .8f * sqrtf(sum * sum - d2));
        }
        python_mid[k] = c;
    }
    for (int k = 1; k < python_N; k++)
        python_mid[k] = fmaxf(python_mid[k], python_mid[k - 1] - .40f * gap);
    for (int k = python_N - 2; k >= 0; k--)
        python_mid[k] = fmaxf(python_mid[k], python_mid[k + 1] - .40f * gap);
    for (int k = 0; k < neck; k++)
        python_mid[k] += u * (.032f + .045f * python_w) * step3(neck, skull, k);
}
static void python_mark(int i, int j, float z, float s, float v, int kind) {
    int k = j * GW * python_COLS + i;
    if (z > python_z[k])
        python_z[k] = z, python_q[k] = (python_hit){s, v, kind};
}
static void python_lay(void) {
    const float sx = CW / (float)python_COLS, sy = CH / (float)python_ROWS, u = python_u;
    const int w = GW * python_COLS, h = GH * python_ROWS;
    memset(python_z, 0, sizeof(float) * w * h);
    for (int k = (int)(python_HEAD * .93f * u / python_gap); k < python_N - 1; k++) {
        Point a = python_at[k], b = python_at[k + 1];
        float r = fmaxf(python_rad[k], 2.2f), dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy + 1e-6f, l = sqrtf(l2);
        int i0 = MAX(0, (int)((fminf(a.x, b.x) - r) / sx)), i1 = MIN(w - 1, (int)((fmaxf(a.x, b.x) + r) / sx));
        int j0 = MAX(0, (int)((fminf(a.y, b.y) - r) / sy)), j1 = MIN(h - 1, (int)((fmaxf(a.y, b.y) + r) / sy));
        for (int j = j0; j <= j1; j++) {

            float y = (j + .5f) * sy - a.y, from = i0, to = i1;
            if (fabsf(dx) > .2f * l) { // only the slab next to this piece, with room for the bend
                float p0 = (-.35f * r * l - y * dy) / dx, p1 = ((l + .35f * r) * l - y * dy) / dx;
                from = fmaxf(from, (fminf(p0, p1) + a.x) / sx - 1), to = fminf(to, (fmaxf(p0, p1) + a.x) / sx + 1);
            } else if (y * dy < -.55f * r * l || y * dy > (l + .55f * r) * l)
                continue;
            for (int i = (int)from; i <= (int)to; i++) {
                float x = (i + .5f) * sx - a.x, t = sat((x * dx + y * dy) / l2), d2 = sq(x - dx * t) + sq(y - dy * t);
                if (d2 >= r * r)
                    continue;
                float v = (x * dy - y * dx) / l;
                python_mark(i, j, mixf(python_mid[k], python_mid[k + 1], t) + .8f * sqrtf(r * r - d2), (k + t) * python_gap, copysignf(sqrtf(d2) / r, -v), 1);
            }
        }
    }
    // The head: the open mouth tips the skull back, so it looks shorter and shows the lower jaw.
    float hl = python_HEAD * u, a = python_dir[0], ca = cosf(a), sa = sinf(a), z0 = python_mid[0], shrink = 1 - .30f * python_gape;
    Point c = python_at[(int)(hl / python_gap)];
    int i0 = MAX(0, (int)((c.x - hl * 1.3f) / sx)), i1 = MIN(w - 1, (int)((c.x + hl * 1.3f) / sx)), j0 = MAX(0, (int)((c.y - hl * 1.3f) / sy)), j1 = MIN(h - 1, (int)((c.y + hl * 1.3f) / sy));
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float x = ((i + .5f) * sx - c.x) / hl, y = ((j + .5f) * sy - c.y) / hl, f = x * ca + y * sa, v = x * sa - y * ca, t = 1 - f / shrink;
            float wide = t > -.001f && t < 1.12f ? python_TAB(python_skull, t) * (1 + .10f * python_gape) : 0;
            if (fabsf(v) < wide)
                python_mark(i, j, z0 + hl * (.06f + .20f * sqrtf(1 - sq(sq(v / wide)))) * step3(-.10f, .30f, t), t, v / wide, 2);
            if (python_gape > .05f) {
                t = 1 - f / (1 + .16f * python_gape), wide = t > 0 && t < .9f ? python_TAB(python_skull, t) * .98f : 0;
                if (fabsf(v) < wide)
                    python_mark(i, j, z0 - hl * .1f, t, v / wide, 3);
            }
        }
}
static float python_tall(float x, float y) {
    int i = (int)(x * python_COLS / CW), j = (int)(y * python_ROWS / CH);
    return x < 0 || y < 0 || i >= GW * python_COLS || j >= GH * python_ROWS ? 0 : python_z[j * GW * python_COLS + i];
}
// How much of the moon is hidden from a point at height z, from the height map.
static float python_shade(float x, float y, float z) {
    float dark = 0, far = python_u * .0195f;
    for (int k = 1; k <= 6; k++)
        dark = fmaxf(dark, sat((python_tall(x - .58f * far * k, y - .81f * far * k) - z - far * k * .95f) / (far * (1 + .22f * k))));
    return dark;
}
static void python_face(float t, float q, float *c, float *gloss) { // t from the snout, q -1..1 across
    float a = fabsf(q), arrow = mixf(.30f, .60f, step3(.05f, .85f, t)) * (1 - .25f * step3(.80f, .95f, t)), hl = python_HEAD * python_u, wide = python_TAB(python_skull, t);
    c[0] = .88f, c[1] = .70f, c[2] = .38f;
    float band = step3(.70f, .76f, a) * step3(.98f, .90f, a);
    python_mix(c, .075f, .045f, .03f, band * step3(.10f, .18f, t) * step3(1.05f, .92f, t));
    float in = arrow - a;
    python_mix(c, .055f, .033f, .022f, step3(-.03f, .03f, in));
    python_mix(c, .20f, .125f, .070f, step3(.08f, .18f, in));
    python_mix(c, .72f, .48f, .22f, step3(.09f, .03f, a) * step3(.50f, .70f, t) * .55f); // pale line inside the arrow
    float dx = (t - .055f) * hl, dy = (a * wide - .055f) * hl;
    python_mix(c, .03f, .02f, .02f, sat(1.6f - hypotf(dx, dy) / (.016f * hl))); // nostril
    for (int k = 0; k < 3; k++)
        python_mix(c, .05f, .02f, .02f, .9f * sat(1.7f - hypotf((t - .055f - .065f * k) * hl, (a - .93f) * wide * hl) / (.013f * hl))); // heat pits
    dx = (t - .315f) * hl, dy = (a * wide - .135f) * hl;
    float ball = fmaxf(.056f * hl, 10.5f), e = hypotf(dx, dy) / ball; // never smaller than a few glyphs
    if (e < 1.5f) {
        python_mix(c, .02f, .015f, .01f, step3(1.5f, 1.3f, e));
        python_mix(c, 1.5f, .92f, .20f, step3(1.05f, .85f, e) * (.056f * hl > 14));
        python_mix(c, .01f, .01f, .01f, step3(.40f, .24f, fabsf(dy) / ball) * step3(.75f, .55f, fabsf(dx) / ball));
        *gloss = 1.6f;
    }
}
static void python_light(int i, int j, float shadow, float *c) {
    const float sx = CW / (float)python_COLS, sy = CH / (float)python_ROWS, u = python_u;
    int at = j * GW * python_COLS + i;
    python_hit q = python_q[at];
    float x = (i + .5f) * sx, y = (j + .5f) * sy, z = python_z[at], v = q.v, a, gloss = .6f, lift = 1;
    V3 n;
    if (q.kind == 1) {
        float f = q.s / python_gap;
        int k = MIN(python_N - 2, (int)f);
        float turn0 = asinf(python_clip(v, 1)) / (tau / 4), l = sat(q.s / (python_LONG * u));
        const float *skin = python_skin[MIN(python_TS - 1, (int)(l * python_TS)) * python_TV + MIN(python_TV - 1, (int)((turn0 * .5f + .5f) * python_TV))];
        c[0] = skin[0], c[1] = skin[1], c[2] = skin[2];
        // Diamond scales in oblique rows, one lattice for the whole skin.
        float p = q.s / (.0225f * u), w = turn0 * 4, g = p + w, h = p - w, ig = floorf(g), ih = floorf(h), own = lattice((int)ig, (int)ih);
        g -= ig + .5f, h -= ih + .5f;
        float seam = step3(.30f, .50f, fmaxf(fabsf(g), fabsf(h))), small = step3(.25f, .6f, python_rad[k] / (python_FAT * u));
        lift = mixf(1, (1.08f - .50f * seam) * (.90f + .20f * own) * (1 - .22f * (g + h)), small);
        gloss = (.35f + .9f * own) * (1 - seam * small);
        n = (V3){-python_sa[k] * v, python_ca[k] * v, sqrtf(fmaxf(0, 1 - v * v)) + .08f};
    } else {
        a = python_dir[0];
        float e = v * fabsf(v) * .85f, tip = q.s < .16f ? (.16f - q.s) * 4 : 0;
        n = (V3){sinf(a) * e + cosf(a) * tip, -cosf(a) * e + sinf(a) * tip, .75f};
        if (q.kind == 2)
            python_face(q.s, v, c, &gloss), lift = .94f + .16f * noise(q.s * 26, v * 7 + 9);
        else { // pink lining, dark throat, pale gum with small teeth
            float rim = fmaxf(fabsf(v), 1 - q.s * 9);
            c[0] = .95f, c[1] = .52f, c[2] = .48f;
            python_mix(c, .35f, .08f, .09f, step3(.12f, .42f, q.s) * step3(.75f, .35f, fabsf(v)));
            python_mix(c, 1.1f, .95f, .80f, step3(.72f, .85f, rim) * (.55f + .45f * sinf(q.s * 70)));
            lift = 1.15f, gloss = .3f;
        }
    }
    float l = 1 / sqrtf(n.x * n.x + n.y * n.y + n.z * n.z);
    n.x *= l, n.y *= l, n.z *= l;
    float moon = 1.12f * sat(-n.x * .50f - n.y * .66f + n.z * .56f) * (1 - .80f * shadow), half0 = sat(-n.x * .23f - n.y * .31f + n.z * .92f), h2 = sq(sq(half0)), shine = sq(h2 * h2) * h2 * (1 - .8f * shadow) * gloss;
    float dx = mx - x, dy = my - y, dz = u * .16f - z * .5f, r = sqrtf(dx * dx + dy * dy + dz * dz), lure = r > u * .8f ? 0 : .60f * expf(-sq(r / (.36f * u))) * sat((n.x * dx + n.y * dy + n.z * dz) / r * .8f + .2f);
    float sky = .07f + .13f * n.z * n.z, R = (sky + 1.18f * moon) * .93f + lure * 1.05f, G = (sky * 1.04f + 1.18f * moon) * .97f + lure * .86f, B = (sky * 1.35f + 1.18f * moon) * 1.08f + lure * .55f;
    R *= 2.0f / (1 + .50f * R), G *= 2.0f / (1 + .50f * G), B *= 1.86f / (1 + .50f * B); // keep the pale scales from burning out
    float film = v * 4.2f + q.s / u * 5, veil = sq(h2) * h2 * .11f * (1 - .7f * shadow) * gloss; // thin-film colours, only in the sheen
    float c0 = 0, c1 = 0;
    if (veil > .004f)
        c0 = cosf(film), c1 = sinf(film);
    c[0] = c[0] * R * lift + shine * .19f + veil * (.30f + .25f * c0);
    c[1] = c[1] * G * lift + shine * .25f + veil * (.62f + .38f * (c1 * .86f - c0 * .5f));
    c[2] = c[2] * B * lift + shine * .30f + veil * (.95f + .35f * (-c1 * .87f - c0 * .49f));
}
static float python_retreat(float now0, float dt) {
    float far = separation(python_at[(int)(python_HEAD * python_u / python_gap)], P(mx, my)) / python_u;
    return fmaxf(0, fminf(1.7f, now0 + python_clip(python_HEAD + .095f - far, .10f) * 22 * dt));
}
static void python_start(void) {
    int n = GW * GH * python_COLS * python_ROWS;
    free(python_z), free(python_ground), free(python_q), free(python_leaf);
    python_z = calloc(n, sizeof *python_z), python_ground = calloc(n, sizeof *python_ground), python_q = calloc(n, sizeof *python_q), python_leaf = calloc(GW * GH, 1);
    if (!python_skin && (python_skin = calloc(python_TS * python_TV, sizeof *python_skin)))
        python_dye();
    if (!python_z || !python_ground || !python_q || !python_leaf || !python_skin)
        exit(1);
    for (int g = 0; g < NG; g++) {
        python_full[g] = 0;
        for (int k = 0; k < python_COLS * python_ROWS; k++) {
            float t = 0;
            int c0 = k % python_COLS, r0 = k / python_COLS * 4;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++) // the middle column counts half for each side
                    t += font[g][r0 + y][c0 * 3 + x] * (x == (c0 ? 0 : 3) ? .5f : 1);
            python_ink[g][k] = t / (14 * 255), python_full[g] += t / (14 * 255 * 6);
        }
        char ch = g + 32;
        if (!strchr(" .:-=+x7$#%&8@M/\\|',\"^_", ch))
            python_full[g] = -1; // no words in the skin
    }
    python_u = fminf(PH, PW * .70f), python_gap = python_LONG * python_u / (python_N - 1);
    python_litter();
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float lum[6], c[3] = {0}, gain;
            for (int q = 0; q < 6; q++) {
                const float *g = python_ground[(j * 3 + q / 2) * GW * 2 + i * 2 + q % 2];
                lum[q] = g[0] + g[1] + g[2], c[0] += g[0] / 6, c[1] += g[1] / 6, c[2] += g[2] / 6;
            }
            float dense = .16f + 1.1f * (c[0] + c[1]), low = 9, high = 0;
            for (int q = 0; q < 6; q++)
                low = fminf(low, lum[q]), high = fmaxf(high, lum[q]);
            python_leaf[k] = python_glyph(lum, dense, grain[k], &gain);
            if (low > .55f * high) // flat: plain grain, the shaped glyphs are for veins and rims
                python_leaf[k] = shade(dense * 1.3f, grain[k]), gain = 1 / (.172f + .828f * fmaxf(.05f, python_full[python_leaf[k] - 32]));
            field[1][k] = c[0], field[2][k] = c[1], field[3][k] = c[2], field[4][k] = gain;
            field[5][k] = step3(.40f, .68f, fbm(i * CW / (python_u * .30f) + 5, j * CH / (python_u * .30f) + 2)); // moonlight through the crowns
        }
    // Let it travel here first, so that the first picture shows a living pose.
    float flip = mx > PW * .5f ? 0 : 1;
    static const Point stops[] = {{.03f, .30f}, {.15f, .84f}, {.34f, .18f}, {.50f, .84f}};
#define STOP(k) P(PW * fabsf(flip - stops[k].x), PH * stops[k].y)
    python_head = STOP(0), python_ang = python_course = tau / 4, python_rem = 0, python_way = 0, python_v = 0, python_amp = .5f, python_mode = 0, python_still = 0, python_hit_t = -1, python_w = python_gape = python_bend[0] = python_bend[1] = python_bend[2] = 0, python_side = 1, python_lick = 0, python_wish = 0, python_rel = 0, python_shy = 0;
    python_at[0] = P(-9e3f, 0);
    for (int k = 0; k < python_N + 2; k++)
        python_path[k] = P(python_head.x, python_head.y - k * python_gap);
    for (int k = 1; k < 4; k++)
        for (int q = 0; q < 400 && separation(python_head, STOP(k)) > .22f * python_u; q++)
            python_v = fmaxf(python_v, .8f * python_u), python_steer(.02f, STOP(k));
#undef STOP
    for (int q = 0; q < 120; q++) {
        python_look = atan2f(my - python_head.y, mx - python_head.x);
        python_pose(lg_time, .02f);
        python_shy = python_retreat(python_shy, .02f);
        python_steer(.02f, P(mx, my));
    }
    python_still = 0;
    python_pose(lg_time, .02f);
}
static void python(bool first) {
    float dt = lg_clock(first), t = lg_time;
    if (first)
        python_start();
    const float u = python_u;
    if (python_hit_t < 0 && lg_flick(45, 2.2f))
        python_wish = 2.5f;
    python_wish -= dt;
    if (python_wish > 0 && python_hit_t < 0 && python_v < .6f * u && python_still > .12f && hypotf(mx - python_at[0].x, my - python_at[0].y) < .42f * u) { // only within reach
        float dx = python_at[0].x - mx, dy = python_at[0].y - my, l = hypotf(dx, dy);
        python_pull = l > .05f * u ? P(dx / l, dy / l) : P(-cosf(python_dir[0]), -sinf(python_dir[0])); // away from the prey, for the whole wind-up
        python_hit_t = 0, python_wish = 0, python_grip = 1, python_prey = P(mx, my);
    }
    int steps = MAX(1, (int)ceilf(dt / .02f));
    for (int q = 0; q < steps && dt > 0; q++) {
        float d = dt / steps, T = python_hit_t;
        if (T >= 0) { // draw back into an S, strike, hold, withdraw
            if (separation(P(mx, my), python_prey) > .22f * u) // the prey got away: let go and hunt on
                python_grip = fmaxf(0, python_grip - 3 * d);
            else if (T < .45f)
                python_prey = lerp(python_prey, P(mx, my), 1 - expf(-d * 9));
            python_hit_t = T = T + d;
            python_w = step3(0, .40f, T) * step3(1.60f, .85f, T) * python_grip;
            python_gape = step3(.47f, .58f, T) * step3(.95f, .78f, T) * python_grip;
            if (T > 1.60f || python_grip <= 0)
                python_hit_t = -1, python_w = python_gape = 0;
        }
        python_steer(d, P(mx, my));
        Point c = python_at[(int)(python_HEAD * u / python_gap)];
        float turn0 = python_wrap(atan2f(my - c.y, mx - c.x) + .05f * sinf(t * .7f) - python_look);
        if (hypotf(mx - c.x, my - c.y) > .03f * u)
            python_look += python_clip(turn0 * (1 - expf(-d * 13)), 8.5f * d);
        if (python_hit_t < 0)
            python_shy = python_retreat(python_shy, d); // folds the neck to keep its distance
    }
    python_pose(t, dt);
    python_lay();
    float box[4] = {1e9f, 1e9f, -1e9f, -1e9f}; // the only place with shadows
    for (int k = 0; k < python_N; k += 3)
        box[0] = fminf(box[0], python_at[k].x - .15f * u), box[1] = fminf(box[1], python_at[k].y - .15f * u), box[2] = fmaxf(box[2], python_at[k].x + .22f * u), box[3] = fmaxf(box[3], python_at[k].y + .24f * u);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, r2 = (sq(x - mx) + sq(y - my)) / sq(u), lure = r2 < .5f ? expf(-r2 * 16) : 0;
            const int w = GW * python_COLS, at = j * python_ROWS * w + i * python_COLS;
            bool any = false;
            for (int q = 0; q < 6; q++)
                any |= python_z[at + q / 2 * w + q % 2] > 0;
            float dark = 0, near = 0;
            if (x > box[0] && x < box[2] && y > box[1] && y < box[3]) {
                static const float ring[4][2] = {{1, .3f}, {-.3f, 1}, {-1, -.3f}, {.3f, -1}};
                dark = python_shade(x, y, 0);
                for (int q = 0; q < 4; q++)
                    near += sat(python_tall(x + ring[q][0] * u * .026f, y + ring[q][1] * u * .026f) / (.05f * u)) / 4;
            }
            float moon = (.36f + 2.0f * field[5][k]) * (1 - .84f * dark), l = (.30f + moon) * (1 - .62f * near);
            float R = field[1][k] * (l * .92f + 2.4f * lure * (1 - .6f * near)), G = field[2][k] * (l * 1.02f + 2.1f * lure * (1 - .6f * near)), B = field[3][k] * (l * 1.25f + 1.3f * lure * (1 - .6f * near));
            if (!any) {
                float g = field[4][k];
                cell(i, j, python_leaf[k], R * g, G * g, B * g);
                continue;
            }
            float lum[6], c[3] = {0}, gain, sum = 0, bright = 0, hidden = -1, level = 0;
            for (int q = 0; q < 6; q++) {
                float p[3] = {R, G, B};
                int a = i * 2 + q % 2, b = j * 3 + q / 2;
                float z = python_z[b * w + a];
                if (z > 0) {
                    if (hidden < 0 || fabsf(z - level) > .012f * u) // one look at the moon serves the whole cell unless an edge runs through it
                        hidden = python_shade((a + .5f) * 3.5f, (b + .5f) * 4, z), level = z;
                    python_light(a, b, hidden, p);
                }
                lum[q] = p[0] * .4f + p[1] * .5f + p[2] * .1f;
                float weigh = lum[q] + .02f;
                c[0] += p[0] * weigh, c[1] += p[1] * weigh, c[2] += p[2] * weigh, sum += weigh, bright += lum[q] / 6;
            }
            float even = bright / fmaxf(1e-4f, c[0] / sum * .4f + c[1] / sum * .5f + c[2] / sum * .1f) / sum; // hue of the bright samples, mean light
            c[0] *= even, c[1] *= even, c[2] *= even;
            char ch = python_glyph(lum, .46f + .26f * sat(bright * 2.2f), grain[k], &gain);
            c[0] *= gain, c[1] *= gain, c[2] *= gain;
            tone(c, c + 1, c + 2);
            cell(i, j, ch, c[0], c[1], c[2]);
        }
    // Forked tongue: out, a few waves, in again; quicker when the prey is close.
    float close = sat(1 - hypotf(mx - python_at[0].x, my - python_at[0].y) / (.6f * u));
    python_lick += dt / mixf(2.3f, 1.35f, close);
    python_lick -= floorf(python_lick);
    float out = python_gape > 0 ? 0 : step3(0, .10f, python_lick) * step3(.46f, .36f, python_lick);
    if (out > .05f) {
        float a = python_dir[0], l = .078f * u * out, wave = .35f * sinf(python_lick * 62);
        Point s = python_at[0], m = P(s.x + cosf(a + wave * .4f) * l * .62f, s.y + sinf(a + wave * .4f) * l * .62f);
        thread(s, m, .85f, .20f, .22f, 0);
        for (int e = -1; e <= 1; e += 2)
            thread(m, P(m.x + cosf(a + wave + e * .42f) * l * .5f, m.y + sinf(a + wave + e * .42f) * l * .5f), .95f, .30f, .30f, 0);
    }
    float hl = python_HEAD * u, fore = hl * (1 - .30f * python_gape) * (1 - .315f), out0 = .120f * hl * (1 + .1f * python_gape);
    Point c0 = python_at[(int)(hl / python_gap)];
    for (int e = -1; e <= 1 && .056f * hl < 14; e += 2) { // too few samples for a pupil here: one glyph with a dark middle is the eye
        float ex = c0.x + python_ca[0] * fore - python_sa[0] * out0 * e, ey = c0.y + python_sa[0] * fore + python_ca[0] * out0 * e;
        int i = (int)floorf(ex / CW), j = (int)floorf(ey / CH);
        for (int b = -1; b <= 1; b++)
            if ((unsigned)(i + b) < (unsigned)GW && (unsigned)j < (unsigned)GH)
                cell(i + b, j, b ? ' ' : '0', b ? .03f : 1, b ? .02f : .80f, b ? .015f : .22f);
    }
    int i = (int)(mx / CW), j = (int)(my / CH); // the lure: one firefly
    if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
        cell(i, j, '*', 1, .92f, .55f + .1f * sinf(t * 2));
}
#undef python_N
#undef python_LONG
#undef python_FAT
#undef python_HEAD
#undef python_TS
#undef python_TV
#undef python_COLS
#undef python_ROWS
#undef python_TAB
