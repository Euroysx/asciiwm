// ---- shark: a great white, one solid body in real space. It swims in depth round the pointer, so a turn is a
// turn and not a flip. Lengths are parts of the total length, stations run from the snout (0) to the fork.
#define SHARK_N 100   // frames along the spine
#define SHARK_TS 512  // skin texture, along and around
#define SHARK_TW 256
#define SHARK_ROOT .835f // where the tail fin starts
#define SHARK_NECK .22f  // the point that is steered
typedef struct { float z, r, g, b; } SharkDot;
typedef struct { V3 p, t, u, n; } SharkFrame;
static SharkDot *shark_buf;
static SharkFrame shark_f[SHARK_N + 1];
static float shark_skin[SHARK_TS][SHARK_TW][3], shark_shape[NG][6];
static V3 shark_p;
static float shark_L, shark_D, shark_ce, shark_se, shark_yaw, shark_mid, shark_end, shark_pit, shark_pmid, shark_pend, shark_v, shark_w, shark_wp, shark_roll, shark_beat, shark_amp, shark_hy, shark_hp, shark_gape, shark_bite, shark_snap, shark_close, shark_deep, shark_way;
static int shark_gw, shark_gh;

// Half depth above and below the axis and half width, every .05 (first row at .00, then .02, .05, .10 ...).
static const float shark_at[] = {0, .02f, .05f, .10f, .15f, .20f, .25f, .30f, .35f, .40f, .45f, .50f, .55f, .60f, .65f, .70f, .75f, .80f, .84f};
static const float shark_top[] = {.002f, .017f, .032f, .052f, .068f, .080f, .089f, .095f, .097f, .095f, .090f, .083f, .074f, .063f, .051f, .039f, .028f, .020f, .017f};
static const float shark_bot[] = {.002f, .013f, .026f, .046f, .063f, .076f, .086f, .092f, .095f, .094f, .089f, .081f, .070f, .057f, .044f, .033f, .023f, .016f, .015f};
static const float shark_wid[] = {.002f, .016f, .032f, .054f, .070f, .081f, .087f, .089f, .088f, .085f, .079f, .071f, .061f, .050f, .039f, .030f, .024f, .023f, .020f};
static float shark_curve(const float *r, float s) {
    if (s < .02f)
        return r[1] * sqrtf(sat(s / .02f)); // blunt tip of the cone
    int i = 1;
    while (i < 17 && s > shark_at[i + 1])
        i++;
    float h = shark_at[i + 1] - shark_at[i], x = sat((s - shark_at[i]) / h), a = r[i], b = r[i + 1];
    float ma = (b - r[i - 1]) / (shark_at[i + 1] - shark_at[i - 1]) * h, mb = i < 17 ? (r[i + 2] - a) / (shark_at[i + 2] - shark_at[i]) * h : b - a;
    return a + x * (ma + x * (3 * (b - a) - 2 * ma - mb + x * (2 * (a - b) + ma + mb)));
}
static float shark_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float shark_lim(float a, float m) { return fmaxf(-m, fminf(m, a)); }
static float shark_dot3(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 shark_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(shark_dot3(a, a) + 1e-9f)); }
static V3 shark_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
// World (x right, y up, z to the viewer, 0 in the middle of the screen) to pixels; z is the depth.
static V3 shark_see(V3 p) {
    float y = p.y * shark_ce - p.z * shark_se, z = p.z * shark_ce + p.y * shark_se, k = shark_D / fmaxf(shark_D - z, shark_D * .2f);
    return (V3){PW * .5f + p.x * k, PH * .5f - y * k, z};
}
// The pointer in the world: the point on the plane z = 0 behind it.
static V3 shark_goal(float x, float y) {
    float sy = PH * .5f - y, wy = sy * shark_D / (shark_ce * shark_D + sy * shark_se);
    return (V3){(x - PW * .5f) * (shark_D - wy * shark_se) / shark_D, wy, 0};
}
// The mouth is a parabola under the snout: cosine of its edge at station s, -2 where there is none.
static float shark_lip(float s) {
    float a = (s - .046f) / .074f;
    return a < 0 || a > 1 ? -2 : -1 + .70f * powf(a, .55f);
}
static void shark_bake(void) {
    for (int i = 0; i < SHARK_TS; i++)
        for (int j = 0; j < SHARK_TW; j++) {
            float s = i * SHARK_ROOT / (SHARK_TS - 1), w = j * tau / SHARK_TW, cu = cosf(w), su = sinf(w), side = su > 0 ? 0 : 40, a = acosf(cu);
            // Border between slate and white: high behind the gills, ragged, with a few islands.
            float line = .07f + mixf(-.02f, -.18f, step3(.03f, .12f, s)) + .16f * step3(.12f, .20f, s) * step3(.34f, .24f, s) - .14f * step3(.32f, .42f, s) + .24f * step3(.50f, .62f, s) - .22f * step3(.66f, .74f, s);
            float rag = (noise(s * 46 + side, a * 5) - .5f) * .34f + (noise(s * 120 + side, a * 11 + 7) - .5f) * .22f;
            float pale = step3(.05f, -.07f, cu - line - rag * step3(.02f, .10f, s));
            float mott = .80f + .28f * noise(s * 38 + side, a * 6 + 3) + .16f * noise(s * 150 + side, a * 24), up = step3(-.2f, 1, cu);
            float c[3] = {mixf(.41f, .27f, up) * mott, mixf(.49f, .35f, up) * mott, mixf(.53f, .41f, up) * mott};
            float b = .95f + .07f * noise(s * 60, a * 9);
            c[0] = mixf(c[0], .98f * b, pale), c[1] = mixf(c[1], 1.0f * b, pale), c[2] = mixf(c[2], .96f * b, pale);
            // Old scars: thin pale scratches, different on both sides.
            for (int q = 0; q < 7; q++) {
                float x = s - (.07f + .62f * rand1(q * 7 + (int)side)), y = cu - (.05f + .75f * rand1(q * 7 + 3 + (int)side)), t = (rand1(q * 7 + 5) - .5f) * 1.6f, l = .018f + .03f * rand1(q + 90);
                float e = x * cosf(t) + y * .09f * sinf(t), f = y * .09f * cosf(t) - x * sinf(t), m = .45f * expf(-sq(f / .0016f)) * step3(l, l * .5f, fabsf(e));
                for (int k = 0; k < 3; k++)
                    c[k] += (.62f - c[k]) * m * (1 - pale);
            }
            float dark = 0;
            for (int q = 0; q < 5; q++) { // gill slits, bowed, the first the longest
                float x = s - .176f - q * .0135f - .010f * sq(cu + .10f), l = step3(.50f - q * .03f, .36f, cu) * step3(-.66f, -.50f, cu);
                dark = fmaxf(dark, l * .88f * expf(-sq(x / .0024f)));
                float lit = l * .30f * expf(-sq((x + .0055f) / .0025f));
                for (int k = 0; k < 3; k++)
                    c[k] *= 1 + lit;
            }
            dark = fmaxf(dark, .85f * expf(-sq((s - .026f) / .0035f) - sq((cu + .32f) / .13f))); // nostril
            float ey = shark_curve(shark_top, .072f), er = hypotf(s - .072f, (cu - .26f) * ey) / .0085f;
            dark = fmaxf(dark, .45f * step3(2.0f, 1.0f, er)), dark = fmaxf(dark, .985f * step3(1.12f, .92f, er));
            for (int k = 0; k < 3; k++)
                c[k] = c[k] * (1 - dark) + 1.5f * expf(-sq(hypotf(s - .0695f, (cu - .325f) * ey) / .0021f)), shark_skin[i][j][k] = c[k];
        }
    for (int g = 0; g < NG; g++) { // how much ink every glyph has in each sixth of its cell
        for (int q = 0; q < 6; q++) {
            float a = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    a += font[g][(q / 2) * 4 + y][(q & 1) * 3 + x];
            shark_shape[g][q] = fminf(1.15f, a / (16 * 255.f) * 1.9f);
        }
    }
}
// Depth test of one surface point; -1 when it is hidden or turned away.
static int shark_hit(V3 p, V3 n) {
    float y = p.y * shark_ce - p.z * shark_se, z = p.z * shark_ce + p.y * shark_se, far = shark_D - z;
    if (far < shark_D * .2f || -n.x * p.x - (n.y * shark_ce - n.z * shark_se) * y + (n.z * shark_ce + n.y * shark_se) * far < 0)
        return -1;
    float k = shark_D / far;
    int i = (int)floorf((PW * .5f + p.x * k) * (2.f / CW)), j = (int)floorf((PH * .5f - y * k) * (3.f / CH));
    if ((unsigned)i >= (unsigned)shark_gw || (unsigned)j >= (unsigned)shark_gh)
        return -1;
    int q = j * shark_gw + i;
    if (shark_buf[q].z >= z)
        return -1;
    shark_buf[q].z = z;
    return q;
}
static V3 shark_lure;
static void shark_ink(int q, V3 p, V3 n, const float *c, float wet) {
    float sun = sat(n.x * .22f + n.y * .90f + n.z * .37f), net = 0;
    if (n.y > .02f) { // sunlight focused by the waves, a moving net on the back
        float x = p.x / shark_L * 17, z = p.z / shark_L * 21 + p.y / shark_L * 9, t = lg_time * .6f;
        float a = noise(x + t, z - t * .6f), b = noise(x * 1.7f - t * .8f + 9, z * 1.7f + t);
        net = sq(sq(sq(1 - fabsf(a + b - 1)))) * sat(n.y * 1.35f - .02f);
    }
    V3 d = {shark_lure.x - p.x, shark_lure.y - p.y, shark_lure.z - p.z};
    float r = sqrtf(shark_dot3(d, d)) + 1, lamp0 = r > PH * .9f ? 0 : expf(-sq(r / (PH * .36f))) * (.10f + .55f * sat(shark_dot3(d, n) / r));
    float l = .35f + .12f * n.y + .26f * sat(n.z) + .78f * sun + .36f * net + .34f * sat(-n.y) + lamp0;
    float gl = wet * (sq(sq(sat(n.y * .80f + n.z * .60f))) * .10f + .10f * net);
    float haze = sat(.13f - shark_buf[q].z / shark_L * .42f);
    haze = fminf(haze, .62f);
    shark_buf[q].r = mixf(c[0] * l * .96f + gl, .015f, haze);
    shark_buf[q].g = mixf(c[1] * l * 1.06f + gl, .15f, haze);
    shark_buf[q].b = mixf(c[2] * l * 1.10f + gl, .21f, haze);
}
static void shark_plot(V3 p, V3 n, const float *c, float wet) {
    int q = shark_hit(p, n);
    if (q >= 0)
        shark_ink(q, p, n, c, wet);
}
static SharkFrame shark_frame(float s) {
    float f = fminf(fmaxf(s, 0), .9999f) * SHARK_N;
    int i = f;
    f -= i;
    SharkFrame a = shark_f[i], b = shark_f[i + 1];
    return (SharkFrame){mid3(a.p, b.p, f), mid3(a.t, b.t, f), mid3(a.u, b.u, f), mid3(a.n, b.n, f)};
}
// One fin as a thin lens. lead and trail: how far back both edges are at span u; out: direction of the span.
enum { SHARK_DORSAL, SHARK_SMALL, SHARK_PELVIC, SHARK_PECT, SHARK_TAIL };
static void shark_edge(int kind, float u, float *a, float *b) {
    float r = u > .93f ? sqrtf(1 - sq((u - .93f) / .07f)) : 1, v = fmaxf(u, 0);
    if (kind == SHARK_DORSAL)
        *a = .066f * u + .036f * v * v * v, *b = .098f + .012f * u - .026f * sinf(3.14f * fminf(1, v * 1.05f)) * (1 - .3f * v);
    else if (kind == SHARK_SMALL)
        *a = .012f * u, *b = .018f + .006f * v;
    else if (kind == SHARK_PELVIC)
        *a = .030f * u, *b = .048f + .002f * u - .010f * sinf(3.14f * v);
    else if (kind == SHARK_PECT)
        *a = .045f * v + .078f * v * v, *b = .076f + .058f * v * v - .016f * sinf(3.14f * v);
    else
        *a = -.012f + .030f * v + .105f * powf(v, 1.35f), *b = .040f + .100f * powf(v, 1.55f);
    float m = *a + (*b - *a) * .62f;
    *a = m + (*a - m) * r, *b = m + (*b - m) * r;
}
static void shark_fin(int kind, float s0, float span, float root, float up, float out, float thick) {
    float step = 2.7f / shark_L;
    int nu = 2 + (int)((span + .02f) / step);
    SharkFrame f0 = shark_frame(s0 + (kind == SHARK_DORSAL ? .05f : .02f));
    if (kind != SHARK_TAIL)
        f0.p = add3(f0.p, f0.t, (kind == SHARK_DORSAL ? .05f : .02f) * shark_L);
    float u0 = kind == SHARK_TAIL ? 0 : -.22f;
    for (int i = 0; i <= nu; i++) {
        float u = u0 + (1 - u0) * i / nu, a, b;
        shark_edge(kind, u, &a, &b);
        int nv = 2 + (int)((b - a) / step);
        for (int j = 0; j <= nv; j++) {
            float v = j / (float)nv, x = mixf(a, b, v), th = thick * (1 - .75f * fmaxf(u, 0)) * sqrtf(sat(v * 3)) * (1 - v);
            SharkFrame f = f0;
            if (kind == SHARK_TAIL)
                f = shark_frame(s0 + x), x = fmaxf(0, s0 + x - .9999f);
            V3 o = add3(add3((V3){0}, f.u, up), f.n, out), m = shark_cross(f.t, o);
            V3 p = add3(add3(f.p, f.t, -x * shark_L), o, (root + u * span) * shark_L);
            if (kind == SHARK_PECT) // the long blades bend under load, tips up and back
                p = add3(p, f.u, .030f * u * u * shark_L * (1 + .35f * sinf(shark_beat * .5f)));
            for (int d = -1; d <= 1; d += 2) {
                V3 n = shark_unit(add3(add3((V3){0}, m, d), f.t, .55f * (.35f - v)));
                V3 e = add3(p, m, d * th * shark_L);
                int q = shark_hit(e, n);
                if (q < 0)
                    continue;
                float g = .90f + .22f * noise(u * 14 + kind * 9, v * 7), c[3] = {.29f * g, .37f * g, .43f * g}, white = 0, dark = 0;
                bool below = shark_dot3(n, f.u) < 0;
                if (kind == SHARK_PECT || kind == SHARK_PELVIC) {
                    white = below ? 1 : .0f, dark = kind == SHARK_PECT && below ? step3(.70f, .84f, u + .10f * v + .10f * (noise(v * 9, u * 30) - .5f)) : 0;
                    if (!below)
                        white = .8f * step3(.90f, .97f, v);
                } else if (kind == SHARK_DORSAL)
                    dark = .35f * step3(.72f, .98f, v + .15f * u);
                else if (kind == SHARK_TAIL)
                    dark = .30f * step3(.70f, 1, v);
                float lead0 = .16f * step3(.16f, .02f, v);
                for (int k = 0; k < 3; k++)
                    c[k] = (mixf(c[k], .92f, white) + lead0) * (1 - .82f * dark);
                shark_ink(q, e, n, c, .8f);
            }
        }
    }
}
static void shark_body(void) {
    const float step = 2.85f / shark_L / fmaxf(.8f, shark_D / (shark_D - shark_f[30].p.z)), sh = .124f, g = shark_gape, cg = cosf(g), sg = sinf(g);
    int rings = SHARK_ROOT / step;
    for (int i = 0; i <= rings; i++) {
        float s = i * SHARK_ROOT / rings, tp = shark_curve(shark_top, s), bt = shark_curve(shark_bot, s), wd = shark_curve(shark_wid, s);
        float e = .004f, dt0 = (shark_curve(shark_top, s + e) - tp) / e, db = (shark_curve(shark_bot, s + e) - bt) / e, dw = (shark_curve(shark_wid, s + e) - wd) / e, lip = shark_lip(s), uh = -.36f * shark_curve(shark_bot, sh);
        SharkFrame f = shark_frame(s);
        int m = 10 + (int)(tau * fmaxf(tp, wd) / step);
        float cw = cosf(tau / m), sw = sinf(tau / m), cu = 1, su = 0, uz = f.u.z * shark_ce + f.u.y * shark_se, nz = f.n.z * shark_ce + f.n.y * shark_se;
        for (int j = 0; j < m; j++) {
            float t = cu * cw - su * sw;
            su = su * cw + cu * sw, cu = t;
            float ht = cu > 0 ? tp : bt, y = cu * ht, z = su * wd, x = 0;
            if (cu > lip && cu * wd * uz + su * ht * nz < -.6f * ht) // the far side
                continue;
            V3 n = add3(add3((V3){0}, f.u, cu * wd), f.n, su * ht);
            n = add3(shark_unit(n), f.t, shark_lim(mixf(dw, cu > 0 ? dt0 : db, cu * cu), 2.5f));
            if (cu < lip) { // lower jaw, hinged behind the corner of the mouth
                float a = sh - s, b = y - uh;
                x = a * cg + b * sg - a, y = -a * sg + b * cg + uh - .002f, z *= .93f;
            } else if (lip > -2) // the upper jaw comes forward and down in a bite
                y -= .012f * sat(g * 1.6f - .3f) * step3(lip + .55f, lip, cu);
            n = shark_unit(n);
            V3 p = add3(add3(add3(f.p, f.t, x * shark_L), f.u, y * shark_L), f.n, z * shark_L);
            int q = shark_hit(p, n);
            if (q < 0)
                continue;
            const float *c = shark_skin[MIN(SHARK_TS - 1, (int)(s / SHARK_ROOT * (SHARK_TS - 1) + .5f))][(int)((j + 1.f) / m * SHARK_TW + .5f) & (SHARK_TW - 1)];
            float fold = lip > -2 ? 1 - .80f * expf(-sq((cu - lip) / .09f)) : 1, k[3] = {c[0] * fold, c[1] * fold, c[2] * fold};
            shark_ink(q, p, n, k, fold);
        }
        if (lip > -2) // the dark of the mouth between both jaws, with a pink gum
            for (int side = -1; side <= 1; side += 2) {
                float su = sqrtf(1 - lip * lip) * wd, y0 = lip * bt - .012f * sat(g * 1.6f - .3f), a = sh - s, b = lip * bt - uh, x1 = a * cg + b * sg - a, y1 = -a * sg + b * cg + uh;
                int o = 2 + (int)((y0 - y1) / step);
                for (int k = 0; k <= o; k++) {
                    float t = k / (float)o, in = .97f - .30f * sinf(3.14f * t);
                    static const float gum[] = {.62f, .27f, .27f}, deep[] = {.13f, .035f, .04f};
                    V3 p = add3(add3(add3(f.p, f.t, x1 * t * shark_L), f.u, (mixf(y0, y1, t) + .001f) * shark_L), f.n, side * su * in * shark_L);
                    V3 n = shark_unit(add3(add3((V3){0}, f.n, side), f.t, .8f));
                    shark_plot(p, n, g > .3f && (t < .16f || t > .90f) ? gum : deep, .5f);
                }
            }
    }
    // Triangular teeth, broad above and slim below.
    static const float ivory[] = {1.25f, 1.22f, 1.10f};
    for (int low = 0; low < 2; low++)
        for (int side = -1; side <= 1; side += 2)
            for (int k = 0; k < 8; k++) {
                float s1 = .0475f + .0082f * (k + .35f * low), len = (low ? .0100f : .0135f) * (1 - .055f * k) * (.75f + .35f * sat(g * 2)), half = low ? .0026f : .0040f;
                for (int a = -4; a <= 4; a++)
                    for (int b = 0; b <= 6; b++) {
                        float t = b / 6.f, s = s1 + a / 4.f * half * (1 - t), lip = fmaxf(shark_lip(s), -1), bt = shark_curve(shark_bot, s), su = sqrtf(1 - lip * lip) * shark_curve(shark_wid, s) + .0012f, y = lip * bt, x = 0, uh = -.36f * shark_curve(shark_bot, sh);
                        if (low) {
                            float c0 = sh - s, d = y + t * len - uh;
                            x = c0 * cg + d * sg - c0, y = -c0 * sg + d * cg + uh, su *= .95f;
                        } else
                            y -= t * len + .012f * sat(g * 1.6f - .3f);
                        SharkFrame f = shark_frame(s);
                        V3 p = add3(add3(add3(f.p, f.t, x * shark_L), f.u, y * shark_L), f.n, side * su * shark_L);
                        shark_plot(p, shark_unit(add3(add3((V3){0}, f.n, side), f.t, .9f)), ivory, .3f);
                    }
            }
}
static void shark_swim(float dt, V3 goal) {
    float side = 2 * mx / PW - 1, brim = sat((fabsf(side) - .45f) / .35f);
    float L = shark_L, open = (.25f - .04f * brim) * (1 + .14f * sinf(lg_time * .23f)) * L, flat = .86f;
    V3 d = {goal.x - shark_p.x, goal.y - shark_p.y, goal.z - shark_p.z};
    float rx = -d.x, rz = -d.z / flat, rho = hypotf(rx, rz) + 1, far = sqrtf(shark_dot3(d, d)), aim0, pitch, want, most = 2.5f;
    float spin = rx * sinf(shark_yaw) / flat - rz * cosf(shark_yaw);
    if (rho > open * 1.9f || !shark_way)
        shark_way = spin >= 0 ? 1 : -1;
    // Far away: straight at the pointer. Close: along a flat ring round it.
    float ring = open + .35f * fmaxf(0, fabsf(d.y) - .1f * L), a = atan2f(rz, rx) + shark_way * (1.5708f + atanf(2.6f * (rho - ring) / ring));
    aim0 = atan2f(sinf(a) * flat, cosf(a));
    pitch = atan2f(d.y, fmaxf(.30f * L, rho - ring * .6f));
    float err = shark_wrap(aim0 - shark_yaw), rush = sat((far - open * 1.2f) / (1.15f * L));
    want = L * (.215f + 1.80f * sqrtf(rush) * rush * 1.0f * (.30f + .70f * sat(cosf(err) * 1.3f)));
    want *= 1 + (side > 0 ? -.5f : .5f) * cosf(shark_yaw) * brim; // at the edge: linger while the body is inside, hurry back in
    most = 1.5f + 2.6f * sat(rush * 4 + shark_v / L - .4f);
    if (shark_bite >= 0) { // the strike: line up, burst, snap, glide on
        SharkFrame h = shark_f[5];
        float near = sqrtf(sq(goal.x - h.p.x) + sq(goal.y - h.p.y) + sq(goal.z - h.p.z)) / L;
        shark_bite += dt, shark_close = shark_bite < .3f ? 9 : fminf(shark_close, near);
        if (shark_snap < 0) {
            aim0 = atan2f(d.z, d.x), pitch = atan2f(d.y, hypotf(d.x, d.z)), err = shark_wrap(aim0 - shark_yaw);
            want = L * (.28f + 1.20f * sq(sat(cosf(err))) * (.22f + .78f * sat(near * 1.6f - .2f))), most = 4.4f;
            shark_gape += (1.0f * step3(.62f, .30f, near) + .08f - shark_gape) * (1 - expf(-dt * 9));
            if ((near < .10f && shark_gape > .78f) || (shark_close < .22f && near > shark_close + .02f) || shark_bite > 1.8f)
                shark_snap = 0;
        } else {
            shark_snap += dt, want = fmaxf(want, L * .42f);
            shark_gape += (.03f - shark_gape) * (1 - expf(-dt * 13));
            if (shark_snap > .55f)
                shark_bite = shark_snap = -1;
        }
    } else
        shark_gape += (.20f + .025f * sinf(lg_time * 1.1f) - shark_gape) * (1 - expf(-dt * 4));
    shark_v += (want - shark_v) * (1 - expf(-dt * (want > shark_v ? 3.6f : 6.0f)));
    pitch = shark_lim(pitch, .95f);
    shark_w += (shark_lim(err * 4.2f, most) - shark_w) * (1 - expf(-dt * 9));
    shark_wp += (shark_lim((pitch - shark_pit) * 3.8f, 2.2f) - shark_wp) * (1 - expf(-dt * 9));
    shark_yaw += shark_w * dt, shark_pit += shark_wp * dt;
    shark_p = add3(shark_p, (V3){cosf(shark_pit) * cosf(shark_yaw), sinf(shark_pit), cosf(shark_pit) * sinf(shark_yaw)}, shark_v * dt);
    // The trunk swings in behind the head like a trailer, the tail behind the trunk.
    float pull = (shark_v / L + .12f) * dt;
    shark_mid += (shark_yaw - shark_mid) * fminf(1, pull / .34f), shark_end += (shark_mid - shark_end) * fminf(1, pull / .30f);
    shark_pmid += (shark_pit - shark_pmid) * fminf(1, pull / .34f), shark_pend += (shark_pmid - shark_pend) * fminf(1, pull / .30f);
    shark_mid = shark_yaw + shark_lim(shark_mid - shark_yaw, .70f), shark_end = shark_mid + shark_lim(shark_end - shark_mid, .55f);
    shark_pmid = shark_pit + shark_lim(shark_pmid - shark_pit, .45f), shark_pend = shark_pmid + shark_lim(shark_pend - shark_pmid, .35f);
    if (fabsf(shark_yaw) > 20) {
        float t = shark_yaw > 0 ? -tau : tau;
        shark_yaw += t, shark_mid += t, shark_end += t;
    }
    shark_roll += (shark_lim(shark_w * .30f, .62f) - shark_roll) * (1 - expf(-dt * 4));
    // The head answers first.
    float look0 = shark_wrap(atan2f(d.z, d.x) - shark_yaw), back = step3(3.1f, 2.2f, fabsf(look0));
    shark_hy += (shark_lim(look0 * .6f, .40f) * back - shark_hy) * (1 - expf(-dt * 7));
    shark_hp += (shark_lim((atan2f(d.y, hypotf(d.x, d.z) + .1f * L) - shark_pit) * .5f, .22f) + .22f * sat(shark_gape - .20f) - shark_hp) * (1 - expf(-dt * 7));
    shark_beat = fmodf(shark_beat + dt * tau * (.16f + shark_v / L / .66f), tau * 2);
    shark_amp += (.62f + .45f * sat(shark_v / L) - shark_amp) * (1 - expf(-dt * 3));
}
static void shark_spine(void) {
    const int c = SHARK_NECK * SHARK_N + .5f;
    for (int i = 0; i <= SHARK_N; i++) {
        float s = i / (float)SHARK_N, h = step3(.27f, .06f, s), m = step3(.18f, .62f, s), e = step3(.50f, .96f, s);
        float wave = shark_amp * (.030f + .40f * step3(.34f, 1.02f, s)) * sinf(shark_beat - s * tau / 1.10f);
        float yaw = shark_yaw + shark_hy * h + (shark_mid - shark_yaw) * m + (shark_end - shark_mid) * e + wave;
        float pit = shark_pit + shark_hp * h + (shark_pmid - shark_pit) * m + (shark_pend - shark_pmid) * e;
        SharkFrame *f = &shark_f[i];
        f->t = (V3){cosf(pit) * cosf(yaw), sinf(pit), cosf(pit) * sinf(yaw)};
        V3 n0 = {-sinf(yaw), 0, cosf(yaw)}, u0 = shark_cross(n0, f->t);
        float roll = shark_roll * (1 - .35f * s), cr = cosf(roll), sr = sinf(roll);
        f->u = add3(add3((V3){0}, u0, cr), n0, sr), f->n = add3(add3((V3){0}, n0, cr), u0, -sr);
    }
    shark_f[c].p = shark_p;
    for (int i = c + 1; i <= SHARK_N; i++)
        shark_f[i].p = add3(shark_f[i - 1].p, add3(shark_f[i - 1].t, shark_f[i].t, 1), -.5f * shark_L / SHARK_N);
    for (int i = c - 1; i >= 0; i--)
        shark_f[i].p = add3(shark_f[i + 1].p, add3(shark_f[i + 1].t, shark_f[i].t, 1), .5f * shark_L / SHARK_N);
}
static char shark_glyph(const float *v) {
    static const char set[] = " .'`,:;-_=+/\\|()[]<>^\"~!?xvVYTLJ7jrioO0cC$#%&8@MWdbqpPF4A*";
    float best = 1e9f;
    char ch = ' ';
    for (const char *c = set; *c; c++) {
        const float *g = shark_shape[*c - 32];
        float e = sq(v[0] - g[0]) + sq(v[1] - g[1]) + sq(v[2] - g[2]) + sq(v[3] - g[3]) + sq(v[4] - g[4]) + sq(v[5] - g[5]);
        if (e < best)
            best = e, ch = *c;
    }
    return ch;
}
static void shark(bool first) {
    float dt = lg_clock(first);
    if (first) {
        shark_L = fminf(PH * 1.12f, PW * .64f), shark_D = shark_L * 2.5f, shark_ce = cosf(.17f), shark_se = sinf(.17f);
        shark_gw = GW * 2, shark_gh = GH * 3;
        free(shark_buf);
        if (!(shark_buf = malloc(sizeof *shark_buf * shark_gw * shark_gh)))
            exit(1);
        shark_bake();
        // The first picture: passing behind the pointer, all of it on the screen.
        float way = mx < PW * .5f ? -1 : 1;
        V3 g = shark_goal(mx, my);
        shark_p = (V3){shark_lim(g.x + way * .27f * shark_L, PW * .5f - .20f * shark_L), shark_lim(g.y, PH * .30f), -.26f * shark_L};
        shark_yaw = way > 0 ? .12f : 3.0216f, shark_mid = shark_yaw - way * .16f, shark_end = shark_mid - way * .10f;
        shark_pit = shark_pmid = .05f, shark_pend = 0, shark_v = .3f * shark_L, shark_w = way * .3f, shark_wp = 0, shark_roll = way * .10f;
        shark_beat = 1.2f, shark_amp = .7f, shark_hy = way * .2f, shark_hp = 0, shark_gape = .20f, shark_bite = shark_snap = -1, shark_way = way;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float x = (i + .5f) * CW / PH - .5f * PW / PH, v = (j + .5f) * CH / PH, z = .16f / fmaxf(v - .76f, .012f);
                field[5][k] = fbm(i * CW / (PH * .2f), j * CH / (PH * .2f));
                field[7][k] = .55f * fbm(x * z * 3 + 40, z * 5) + .45f * (.5f + .5f * sinf(z * 26 + 5 * noise(x * z * 2.2f + 9, z * 3)));
            }
        shark_spine();
    }
    shark_lure = shark_goal(mx, my);
    if (shark_bite < 0 && lg_flick(45, 2.6f))
        shark_bite = 0, shark_snap = -1, shark_deep = shark_p.z * .8f + .06f * shark_L;
    // Keep the ring a little inside the screen; the bite itself goes all the way.
    float ix = PW * .19f, iy = PH * .15f;
    // It strikes at the depth it is in, along the line of sight through the pointer: seen from the side.
    V3 goal = shark_bite >= 0 && shark_snap < 0 ? mid3(shark_lure, (V3){0, shark_D * shark_se, shark_D * shark_ce}, shark_deep / (shark_D * shark_ce)) : shark_goal(fmaxf(ix, fminf(PW - ix, mx)), fmaxf(iy, fminf(PH - iy, my)));
    for (int n = (int)ceilf(dt / .02f), i = 0; i < n; i++)
        shark_swim(dt / n, goal), shark_spine();
    for (int k = 0; k < shark_gw * shark_gh; k++)
        shark_buf[k].z = -1e9f;
    shark_body();
    shark_fin(SHARK_DORSAL, .345f, .108f, .088f, 1, 0, .007f);
    shark_fin(SHARK_SMALL, .715f, .014f, .034f, 1, 0, .002f);
    shark_fin(SHARK_SMALL, .745f, .016f, .022f, -1, 0, .002f);
    float lean = shark_roll * .25f;
    for (int side = -1; side <= 1; side += 2) {
        float a = .70f + side * lean + .05f * sinf(shark_beat * .5f + side), b = .75f;
        shark_fin(SHARK_PECT, .235f, .185f, .066f, -sinf(a), side * cosf(a), .008f);
        shark_fin(SHARK_PELVIC, .545f, .045f, .054f, -sinf(b), side * cosf(b), .003f);
    }
    shark_fin(SHARK_TAIL, SHARK_ROOT - .02f, .162f, 0, 1, 0, .006f);
    shark_fin(SHARK_TAIL, SHARK_ROOT - .02f, .138f, 0, -1, 0, .006f);

    V3 shp = shark_frame(.38f).p, sht = shark_frame(.38f).t;
    V3 shd = shark_see((V3){shp.x, 0, shp.z});
    float t = lg_time, wide = shark_L * (.12f + .30f * fabsf(sht.x)), drop = .5f + .5f * sat(.6f - shp.y / PH);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], r2 = (sq(x - mx) + sq(y - my)) / sq(PH);
            float w[6], R = 0, G = 0, B = 0, lo = 9, hi = 0, sum = 0;
            int n = 0;
            for (int q = 0; q < 6; q++) {
                const SharkDot *c = &shark_buf[(j * 3 + q / 2) * shark_gw + i * 2 + (q & 1)];
                w[q] = 0;
                if (c->z < -1e8f)
                    continue;
                float l = .30f * c->r + .50f * c->g + .20f * c->b;
                w[q] = fminf(1.1f, .08f + 1.10f * sqrtf(l * sqrtf(l))), lo = fminf(lo, w[q]), hi = fmaxf(hi, w[q]), l += .03f, sum += l, n++;
                R += c->r * l, G += c->g * l, B += c->b * l; // the glyph has the bright colour, its shape the dark
            }
            if (n > 1) {
                R /= sum, G /= sum, B /= sum;
                tone(&R, &G, &B);
                char ch = n < 6 || hi - lo > .20f ? shark_glyph(w) : shade((w[0] + w[1] + w[2] + w[3] + w[4] + w[5]) / 6, g);
                cell(i, j, ch, R, G, B);
                continue;
            }
            float slant = (x / PH - .55f) / (1.0f + v * .75f), up = 1 - v;
            float ray = up * sqrtf(up) * step3(1.5f, .2f, fabsf(slant - .35f)) * step3(.82f, .55f, v);
            if (ray > 0)
                ray *= sq(noise(slant * 7 + 30 + t * .02f, t * .07f)) * .7f + .3f * sq(noise(slant * 19 + t * .05f, 9 + t * .11f));
            float murk = field[5][k], orb = r2 < .25f ? expf(-r2 * 30) : 0, core = r2 < .01f ? expf(-r2 * 1500) : 0;
            R = .008f + .012f * up + ray * .07f + orb * .045f + core * .55f;
            G = .034f + .150f * up * up + ray * .56f + orb * .15f + core * .75f;
            B = .060f + .190f * up * up + ray * .56f + orb * .16f + core * .70f;
            float d = .06f + .15f * up + ray * .50f + orb * .20f + core * .7f + (murk - .5f) * .12f;
            if (v > .80f) { // the seabed, only just there, with the shadow of the shark on it
                float a = step3(.80f, .98f, v + .03f * murk), sha = 1 - .55f * drop * expf(-sq((x - shd.x) / wide) - sq((v - .93f) / .05f));
                float s = field[7][k] * a * sha;
                R += .085f * s, G += .165f * s, B += .150f * s, d += .42f * s;
            }
            cell(i, j, shade(d, g), R, G, B);
        }
    for (int q = 0; q < 80; q++) { // drifting motes, nearer ones faster and brighter
        float z = .3f + .7f * rand1(q + 11), fx = rand1(q * 3 + 500) + t * .004f * z + .006f * sinf(t * .3f + q), fy = rand1(q * 5 + 900) + t * .006f * z;
        int i = (int)((fx - floorf(fx)) * GW), j = (int)((fy - floorf(fy)) * GH);
        if (i >= GW || j >= GH || shark_buf[(j * 3 + 1) * shark_gw + i * 2].z > (z - .8f) * shark_L || shark_buf[(j * 3 + 1) * shark_gw + i * 2 + 1].z > (z - .8f) * shark_L)
            continue;
        float near = expf(-(sq(i * CW - mx) + sq(j * CH - my)) / sq(PH * .2f)), l = z * (.16f + .16f * (1 - j / (float)GH)) + .35f * near;
        cell(i, j, z > .8f ? 'o' : z > .55f ? '*' : '.', l * .75f, l * 1.05f, l);
    }
}
#undef SHARK_N
#undef SHARK_TS
#undef SHARK_TW
#undef SHARK_ROOT
#undef SHARK_NECK
