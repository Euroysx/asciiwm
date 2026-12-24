// Third set of character-cell scenes: creatures and toys. Included by ascii.h
// after wild.h. Solid bodies are splatted as lit points into a depth buffer
// (fields 0-4), then composited over a backdrop.
static V3 add3(V3 a, V3 b, float s) { return (V3){a.x + b.x * s, a.y + b.y * s, a.z + b.z * s}; }
// Roll highlights off towards white instead of clipping, which would shift the hue.
static void tone(float *r, float *g, float *b) {
    float top = fmaxf(*r, fmaxf(*g, *b));
    if (top <= 1)
        return;
    float w = sat((top - 1) * .35f);
    *r = mixf(*r / top, 1, w), *g = mixf(*g / top, 1, w), *b = mixf(*b / top, 1, w);
}
static void clear_splats(void) {
    for (int k = 0; k < GW * GH; k++)
        field[0][k] = -1e9f;
}
// Soft light from above plus the pointer as a lamp.
static float lamp(V3 p, V3 n, float reach) {
    float dx = mx - p.x, dy = my - p.y, r = hypotf(dx, dy) + 1, near = expf(-sq(r / (PH * reach)));
    return .32f + .68f * sat(-n.y * .62f + n.z * .50f) + near * (.22f + .95f * sat((n.x * dx + n.y * dy) / r * .75f + n.z * .55f));
}
static void dab(V3 p, V3 n, const float *col, float gain) {
    float l = lamp(p, n, .30f) * gain;
    float r = l * col[0], g = l * col[1], b = l * col[2];
    tone(&r, &g, &b);
    splat(p.x, p.y, p.z, r, g, b, l * .95f + .06f);
}
// Ellipsoid with orthogonal semi-axes a, b, d.
static void blob(V3 c0, V3 a, V3 b, V3 d, const float *col, float gain) {
    float la = a.x * a.x + a.y * a.y + a.z * a.z + 1e-3f, lb = b.x * b.x + b.y * b.y + b.z * b.z + 1e-3f, ld = d.x * d.x + d.y * d.y + d.z * d.z + 1e-3f;
    int m = MIN(230, 6 + (int)(sqrtf(fmaxf(la, fmaxf(lb, ld))) * .62f));
    for (int i = 0; i <= m; i++) {
        float t = i * 3.14159f / m, x = cosf(t), s = sinf(t);
        int o = 3 + (int)(2 * m * s);
        for (int k = 0; k < o; k++) {
            float w = k * tau / o, y = s * cosf(w), z = s * sinf(w);
            V3 n = add3(add3(add3((V3){0}, a, x / la), b, y / lb), d, z / ld);
            float l = 1 / sqrtf(n.x * n.x + n.y * n.y + n.z * n.z + 1e-12f);
            if (n.z * l < -.1f)
                continue;
            dab(add3(add3(add3(c0, a, x), b, y), d, z), (V3){n.x * l, n.y * l, n.z * l}, col, gain);
        }
    }
}
// Tapering tube along a quadratic curve.
static void horn(V3 a, V3 b, V3 d, float r0, float r1, const float *col, float gain) {
    float len = hypotf(b.x - a.x, b.y - a.y) + hypotf(d.x - b.x, d.y - b.y);
    int m = 4 + (int)(len / 3.2f);
    for (int i = 0; i <= m; i++) {
        float t = i / (float)m, u = 1 - t, r = mixf(r0, r1, t);
        V3 p = add3(add3(add3((V3){0}, a, u * u), b, 2 * u * t), d, t * t);
        float tx = u * (b.x - a.x) + t * (d.x - b.x), ty = u * (b.y - a.y) + t * (d.y - b.y), l = 1 / fmaxf(hypotf(tx, ty), 1e-3f);
        int o = 1 + (int)(r * .55f);
        for (int k = -o; k <= o; k++) {
            float s = k / (float)o, z = sqrtf(1 - s * s * .98f);
            V3 n = {-ty * l * s, tx * l * s, z};
            dab((V3){p.x + n.x * r, p.y + n.y * r, p.z + z * r}, n, col, gain);
        }
    }
}
static char slope_glyph(float dx, float dy) {
    float a = atan2f(dy, dx);
    return "-\\|/"[(int)floorf(a / .785398f + .5f) & 3];
}
static void thread(Point a, Point b, float r, float g, float bl, float keep) {
    float dx = b.x - a.x, dy = b.y - a.y;
    int n = 1 + (int)fminf(4000, fmaxf(fabsf(dx) / CW, fabsf(dy) / CH) * 1.3f);
    char ch = slope_glyph(dx, dy);
    for (int s = 0; s <= n; s++) {
        int i = (int)floorf((a.x + dx * s / n) / CW), j = (int)floorf((a.y + dy * s / n) / CH);
        if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
            continue;
        uint32_t u = cells[j * GW + i];
        cell(i, j, ch, r + (u >> 16 & 255) / 255.f * keep, g + (u >> 8 & 255) / 255.f * keep, bl + (u & 255) / 255.f * keep);
    }
}
static void put(int i, int j, char ch, float r, float g, float b) {
    if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
        cell(i, j, ch, r, g, b);
}
// Head of a creature: glide to a spot near the pointer with a limited turn rate.
// Keep `rest` larger than `radius`: otherwise it can orbit the goal for ever.
static bool chase(Point *p, float *ang, float *vel, Point goal, float rest, float top, float radius, float weave) {
    float dx = goal.x - p->x, dy = goal.y - p->y, far = hypotf(dx, dy), want = far > rest ? fminf((far - rest) * .07f, top) : 0;
    *vel += (want - *vel) * .12f;
    if (*vel < .15f && want < .15f)
        *vel = 0;
    float t = atan2f(dy, dx) + weave * sat((far - rest) / (rest * 2)) - *ang, most = *vel / radius;
    t = atan2f(sinf(t), cosf(t));
    *ang += fmaxf(-most, fminf(most, t * .22f));
    *p = P(p->x + cosf(*ang) * *vel, p->y + sinf(*ang) * *vel);
    return *vel > 0;
}
static void follow(Point *p, int n, float gap) {
    for (int k = 1; k < n; k++) {
        float x = p[k].x - p[k - 1].x, y = p[k].y - p[k - 1].y, l = gap / fmaxf(hypotf(x, y), 1e-3f);
        p[k] = P(p[k - 1].x + x * l, p[k - 1].y + y * l);
    }
}

// ---- dragon: a river dragon hunting the burning pearl on your pointer.
#define DN 170
static Point coil[DN];
static float dra, drv, drt;
static void dragon(bool first) {
    static const float jade[] = {.10f, .92f, .66f}, gold[] = {1.10f, .76f, .26f}, flame[] = {1.15f, .30f, .12f}, ivory[] = {1.1f, 1.02f, .82f}, dark[] = {.05f, .42f, .40f};
    const float gap = PH * 2.45f / (DN - 1);
    if (first) {
        coil[0] = P(mx - PH * .22f, my + PH * .14f);
        for (int k = 1; k < DN; k++) {
            float a = 3.14159f + 1.72f * sinf(k * .083f - .35f);
            coil[k] = P(coil[k - 1].x + cosf(a) * gap, coil[k - 1].y + sinf(a) * gap);
        }
        dra = -.55f;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float x = i * CW / 300.f, y = j * CH / 150.f, q = fbm(x + 4, y + 9);
                field[5][k] = fbm(x + 1.8f * q, y + 1.1f * q);
            }
    }
    alive |= chase(&coil[0], &dra, &drv, P(mx, my), PH * .24f, PH * .024f, PH * .085f, .95f * sinf(drt * 1.15f));
    drt += drv / PH * 9;
    if (drv > 0)
        follow(coil, DN, gap);
    clear_splats();
    const int rings = 880;
    V3 T, U, N, c0;
    for (int q = rings; q >= 0; q--) {
        float t = q / (float)rings, f = t * (DN - 1.001f);
        int n = f, a = MAX(0, n - 2), b = MIN(DN - 1, n + 3);
        f -= n;
        float tx = coil[a].x - coil[b].x, ty = coil[a].y - coil[b].y, l = 1 / fmaxf(hypotf(tx, ty), 1e-3f);
        tx *= l, ty *= l;
        if (q == 0)
            tx = mixf(tx, cosf(dra), .7f), ty = mixf(ty, sinf(dra), .7f), l = 1 / fmaxf(hypotf(tx, ty), 1e-3f), tx *= l, ty *= l;
        float c1 = .93f * tanhf(tx * 3.2f), s1 = sqrtf(1 - c1 * c1);
        T = (V3){tx, ty, 0}, U = (V3){ty * c1, -tx * c1, s1};
        N = (V3){T.y * U.z, -T.x * U.z, T.x * U.y - T.y * U.x};
        float wave = PH * .012f * sinf(t * 30 - drt * 2.4f) * sat(t * 6);
        c0 = (V3){mixf(coil[n].x, coil[n + 1].x, f) - ty * wave, mixf(coil[n].y, coil[n + 1].y, f) + tx * wave, PH * .10f * sinf(t * 19 + .6f)};
        float r = PH * .037f * (.70f + .30f * sat(t * 7)) * powf(1 - t * .985f, .52f);
        int around = 12 + (int)(r * 1.0f);
        for (int s = 0; s < around; s++) {
            float w = s * tau / around, cu = cosf(w), su = sinf(w);
            V3 m = add3(add3((V3){0}, U, cu), N, su);
            if (m.z < -.12f)
                continue;
            int lane = (int)floorf(w * 11 / tau + .5f);
            float scale = t * 165 + .5f * (lane & 1), e = scale - floorf(scale), belly = step3(-.35f, -.55f, cu), band = t * 210 - floorf(t * 210);
            float g = mixf(.42f + .85f * e * e, .55f + .55f * band, belly), col[3];
            for (int z = 0; z < 3; z++)
                col[z] = mixf(mixf(jade[z], dark[z], .5f * (1 - e)), gold[z], belly * .85f + (1 - belly) * step3(.75f, .98f, cu) * .5f);
            dab(add3(c0, m, r), m, col, g * 1.15f);
        }
        if (q % 9 < 5) { // back fins
            float tall = r * (.95f - .5f * (q % 9) / 5) + 5;
            for (int s = 0; s < 7; s++)
                dab(add3(c0, U, r + tall * s / 6), (V3){U.x * .5f, U.y * .5f, .8f}, s > 3 ? gold : flame, 1.05f);
        }
        if (q == 190 || q == 500) // legs
            for (int side = -1; side <= 1; side += 2) {
                float g = side * N.z > 0 ? 1.1f : .6f, kick = sinf(drt * 2 + q + side) * .5f;
                V3 hip = add3(add3(c0, N, side * r * .8f), U, -r * .4f), knee = add3(add3(hip, U, -r * 1.8f), T, -r * (1.1f + kick)), foot = add3(add3(hip, U, -r * 2.5f), T, r * (.9f - kick));
                horn(hip, knee, foot, r * .55f, r * .26f, jade, g);
                for (int k = -1; k <= 1; k++)
                    horn(foot, add3(add3(foot, T, r * .6f), U, r * (.1f + .35f * k)), add3(add3(foot, T, r * .95f), U, -r * (.35f - .45f * k)), 5, 1.5f, ivory, g);
            }
        if (t > .955f && q % 4 == 0) // tail plume
            for (int k = -2; k <= 2; k++)
                horn(c0, add3(add3(c0, T, -PH * .035f), U, PH * .014f * k), add3(add3(c0, T, -PH * .075f), U, PH * (.020f * k + .012f * sinf(drt * 2 + k))), 4, 1, k & 1 ? gold : flame, .95f);
    }
    float h = PH * .060f, gape = .16f + .5f * sat(drv / (PH * .016f));
#define HEAD(t0, u0, n0) add3(add3(add3(c0, T, h * (t0)), U, h * (u0)), N, h * (n0))
#define AXIS(v0, s0) add3((V3){0}, v0, h * (s0))
    c0.z += PH * .10f;
    for (int k = 0; k < 17; k++) { // mane
        float w = (k / 16.f - .5f) * 4.4f, s = sinf(w), c1 = cosf(w), sway = .5f * sinf(drt * 2.2f + k * 1.7f + flow * 6);
        horn(HEAD(-.5f, c1 * .7f, s * .7f), HEAD(-2.0f, c1 * 1.7f + .2f, s * 1.6f), HEAD(-3.6f - .7f * (k % 3), c1 * 1.5f + sway, s * 1.8f + sway), h * .24f, 1.5f, k % 3 == 1 ? gold : flame, .62f + .5f * (k & 1));
    }
    blob(HEAD(-.05f, .05f, 0), AXIS(T, 1.15f), AXIS(U, .86f), AXIS(N, .80f), jade, 1);
    blob(HEAD(1.15f, -.02f, 0), AXIS(T, 1.35f), AXIS(U, .46f), AXIS(N, .54f), jade, 1.12f);
    V3 J = add3(add3((V3){0}, T, cosf(gape)), U, -sinf(gape)), K = add3(add3((V3){0}, U, cosf(gape)), T, sinf(gape)), hinge0 = HEAD(.05f, -.45f, 0);
    blob(add3(hinge0, J, h * 1.05f), AXIS(J, 1.15f), AXIS(K, .22f), AXIS(N, .46f), jade, .85f);
    blob(add3(add3(hinge0, J, h * 1.1f), K, h * .20f), AXIS(J, .85f), AXIS(K, .10f), AXIS(N, .28f), flame, 1);
    blob(HEAD(2.25f, .26f, 0), AXIS(T, .34f), AXIS(U, .30f), AXIS(N, .50f), gold, 1.05f);
    for (int side = -1; side <= 1; side += 2) {
        blob(HEAD(.55f, .60f, side * .42f), AXIS(T, .62f), AXIS(U, .20f), AXIS(N, .26f), gold, 1.1f);
        horn(HEAD(-.15f, .7f, side * .38f), HEAD(-1.2f, 1.9f, side * .7f), HEAD(-3.0f, 2.0f, side * 1.0f), h * .22f, 2, ivory, 1.05f);
        horn(HEAD(-1.2f, 1.55f, side * .62f), HEAD(-1.4f, 2.4f, side * .8f), HEAD(-2.0f, 2.8f, side * .9f), h * .13f, 1.5f, ivory, 1.05f);
        float sway = sinf(drt * 1.6f + side + flow * 5);
        horn(HEAD(2.2f, .05f, side * .45f), HEAD(2.6f, -1.6f + sway, side * 1.6f), HEAD(-2.4f, -2.4f + 1.1f * sway, side * 2.4f), 3.2f, 1.2f, gold, 1.2f);
        for (int k = 0; k < 4; k++)
            horn(HEAD(1.25f + .32f * k, -.36f, side * .40f), HEAD(1.25f + .32f * k, -.5f, side * .42f), HEAD(1.22f + .32f * k, -.68f, side * .42f), 4, 1, ivory, 1.2f);
        V3 e = HEAD(.72f, .36f, side * .66f);
        for (int y = -2; y <= 2; y++) // a bright eye in a dark socket
            for (int x = -4; x <= 4; x++) {
                bool lit = abs(x) < 3 && abs(y) < 1;
                splat(e.x + x * 4, e.y + y * 7, e.z + h + lit, lit, lit * .30f, lit * .12f, lit ? 1 : .1f);
            }
    }
#undef HEAD
#undef AXIS
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], r = hypotf(x - mx, y - my) / PH, glow = expf(-r * 4.6f);
            float mr = hypotf(x - PW * .78f, y - PH * .24f) / PH, moon = step3(.128f, .122f, mr), ml = expf(-fmaxf(0, mr - .12f) * 5);
            float c1 = field[5][k], n = c1 * 9, z = n - floorf(n), line = step3(.80f, 1, z) * step3(.36f, .50f, c1), body = step3(.40f, .72f, c1);
            float sil = body * .27f + line * .42f;
            float R = .030f + sil * .38f + ml * .13f + moon * .80f * (1 - body * .7f), G = .042f + sil * .56f + ml * .16f + moon * .76f * (1 - body * .7f), B = .105f + .05f * v + sil * .92f + ml * .20f + moon * .60f * (1 - body * .7f);
            float d = .10f + sil * .8f + ml * .22f + moon * .6f;
            R += glow * (.55f + .5f * body), G += glow * (.24f + .24f * body), B += glow * .05f, d += glow * .52f;
            char ch = line > .4f && r > .1f ? '~' : 0;
            if (g > .990f && body < .15f && !moon)
                ch = '.', R += .5f, G += .55f, B += .6f;
            if (field[0][k] > -1e8f)
                R = field[1][k], G = field[2][k], B = field[3][k], d = field[4][k], ch = 0;
            float a = atan2f(y - my, x - mx), fl = r * PH / (1 + .35f * sinf(a * 5 + flow * 30) * sat(-(y - my) / 30)), core = expf(-sq(fl / 17)), hot = expf(-sq(fl / 34));
            R += core + hot * .9f, G += core * .92f + hot * .42f, B += core * .62f + hot * .06f, d += core + hot * .6f;
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
}

// ---- kraken: you are the little submarine.
#define KT 9
#define KN 46
static Point arm[KT][KN];
static float subx, suby, facing0 = 1;
static void kraken(bool first) {
    static const float skin[] = {.98f, .30f, .42f}, pale[] = {1.2f, .84f, .74f};
    const float gap = PH * .0275f;
    float hx = PW * (.5f + .05f * (wake(12).x / W - .5f)), hy = PH * 1.02f;
    if (first)
        subx = mx, suby = my;
    float moved = hypotf(mx - subx, my - suby);
    if (mx - subx > 3)
        facing0 = 1;
    else if (mx - subx < -3)
        facing0 = -1;
    subx += (mx - subx) * .5f, suby += (my - suby) * .5f;
    alive |= moved > .6f;
    clear_splats();
    float drift0 = 0;
    for (int a = 0; a < KT; a++) {
        float s = a / (KT - 1.f) * 2 - 1, len = gap * (KN - 1);
        Point root = P(hx + s * PH * (.34f + .30f * fabsf(s)), PH * 1.05f);
        if (first)
            for (int k = 0; k < KN; k++)
                arm[a][k] = P(root.x + s * k * gap * .35f, root.y - k * gap * .9f);
        // each arm closes in from its own side but never quite touches
        float side = (a % 2 ? 1 : -1) * (.6f + .5f * rand1(a + 4)), turn1 = 3.14159f * (.5f + s * .62f) + .5f * sinf(flow * 3 + a * 1.9f) + (a % 3 - 1) * .5f;
        float ring = PH * (.13f + .10f * rand1(a + 31));
        Point goal = P(subx - cosf(turn1) * ring * -1.2f * (s > 0 ? 1 : 1), suby + sinf(turn1) * ring), *p = arm[a];
        float rate0 = .035f + .055f * rand1(a + 70);
        Point was = p[KN - 1], mid = p[KN / 2];
        for (int pass = first ? 160 : 1; pass-- > 0;) {
            Point tip = lerp(p[KN - 1], goal, rate0);
            float far = separation(root, tip);
            if (far > len * .97f)
                tip = lerp(root, tip, len * .97f / far);
            p[KN - 1] = tip;
            for (int k = KN - 2; k >= 0; k--) {
                float l = gap / fmaxf(separation(p[k], p[k + 1]), .01f);
                p[k] = lerp(p[k + 1], p[k], l);
            }
            p[0] = root;
            for (int k = 1; k < KN; k++) {
                float l = gap / fmaxf(separation(p[k], p[k - 1]), .01f);
                p[k] = lerp(p[k - 1], p[k], l);
                p[k].x += side * gap * .055f * sinf(k * 3.1416f / KN); // keeps slack bowed outwards
            }
        }
        drift0 = fmaxf(drift0, separation(was, p[KN - 1]) + separation(mid, p[KN / 2]));
        float z0 = a % 2 ? PH * .10f : -PH * .16f;
        for (int q = 0; q <= 430; q++) {
            float t = q / 430.f, f = t * (KN - 1.001f);
            int n = f, k0 = MAX(0, n - 1), k1 = MIN(KN - 1, n + 2);
            f -= n;
            float tx = p[k1].x - p[k0].x, ty = p[k1].y - p[k0].y, l = 1 / fmaxf(hypotf(tx, ty), 1e-3f);
            tx *= l, ty *= l;
            float curl = PH * .034f * sinf(t * 13 - flow * 7 + a * 2.1f) * t * (1.15f - t * .35f), r = PH * (.040f * powf(1 - t, .85f) + .0042f);
            float x = mixf(p[n].x, p[n + 1].x, f) - ty * curl, y = mixf(p[n].y, p[n + 1].y, f) + tx * curl, z = z0 + PH * .09f * sinf(t * 5 + a);
            for (int c1 = -9; c1 <= 9; c1++) {
                float o = c1 / 9.f, nz = sqrtf(1 - o * o * .98f);
                V3 m = {-ty * o, tx * o, nz};
                float under = step3(.10f, .34f, o * side), cup = t * 74 * (1 + t * .5f), e = fabsf(cup - floorf(cup) - .5f) * 2, dot = under * step3(.75f, .35f, e) * step3(.95f, .60f, fabsf(o * side - .55f) * 3);
                float spot = noise(t * 40, o * 2 + a * 9), col[3];
                for (int w = 0; w < 3; w++)
                    col[w] = mixf(skin[w], pale[w], dot) * (1 - under * .25f * (1 - dot));
                dab((V3){x + m.x * r, y + m.y * r, z + nz * r}, m, col, (a % 2 ? .88f : .50f) * (.72f + .55f * spot + .4f * dot));
            }
        }
    }
    alive |= drift0 > .8f;
    // mantle and brow rise from below
    float hs = PH * .20f;
    V3 c0 = {hx, hy - PH * .02f, PH * .03f};
    blob(add3(c0, (V3){0, -1, 0}, hs * .55f), (V3){hs * 1.05f, 0, 0}, (V3){0, hs * 1.05f, 0}, (V3){0, 0, hs * .8f}, skin, .74f);
    for (int e = -1; e <= 1; e += 2) {
        V3 o = {hx + e * hs * .56f, hy - hs * .72f, PH * .20f};
        float dx = subx - o.x, dy = suby - o.y, l = 1 / hypotf(dx, dy);
        blob(o, (V3){hs * .30f, 0, 0}, (V3){0, hs * .24f, 0}, (V3){0, 0, hs * .2f}, skin, 1.0f);
        for (int j = -9; j <= 9; j++)
            for (int i = -16; i <= 16; i++) {
                float u = i / 16.f, v = j / 9.f;
                if (u * u + v * v > 1)
                    continue;
                float x = o.x + u * hs * .215f, y = o.y + v * hs * .155f, px = u * .215f - dx * l * .06f, py = v * .155f - dy * l * .05f;
                bool pupil = fabsf(py) < .028f && fabsf(px) < .10f;
                float a = pupil ? .02f : 1.0f - .35f * (u * u + v * v);
                splat(x, y, o.z + hs, a * 1.05f, a * .82f, a * .16f, pupil ? .02f : a);
            }
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], dx = x - subx, dy = y - suby, r = hypotf(dx, dy) / PH;
            float glow = expf(-r * 4.2f), ahead = dx * facing0 / PH, cone = ahead > .03f ? expf(-sq((dy / PH - ahead * .16f) / (.030f + ahead * .26f))) * expf(-ahead * 2.1f) : 0;
            float murk = noise(x / PH * 3 + 9, v * 5 + flow * .4f), up = sq(1 - v);
            float R = .016f + cone * .42f + glow * .14f, G = .060f + .25f * up + cone * .52f + glow * .28f + .05f * murk, B = .125f + .37f * up + cone * .38f + glow * .34f + .08f * murk, d = .10f + .28f * up + cone * .40f + glow * .28f + .05f * murk;
            char ch = 0;
            if (g > .988f)
                ch = '.', R += .10f + cone * .6f, G += .2f + cone * .6f, B += .25f + cone * .4f;
            if (field[0][k] > -1e8f) {
                float haze = sat(.10f + .22f * v), lit = 1 + cone * .8f;
                R = mixf(field[1][k] * lit, .03f, haze), G = mixf(field[2][k] * lit, .07f, haze), B = mixf(field[3][k] * lit, .14f, haze), d = field[4][k], ch = 0;
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    for (int n = 0; n < 42; n++) { // bubbles from the propeller
        float t = rand1(n + 3) + flow * (.5f + rand1(n + 60));
        t -= floorf(t);
        Point p = wake(2 + (int)(t * 15));
        put((p.x * S - facing0 * (52 + 40 * t) + 12 * sinf(n + t * 9)) / CW, (p.y * S - t * PH * .30f + 8) / CH, t > .6f ? 'O' : t > .3f ? 'o' : '.', .45f * (1 - t) + .1f, .75f * (1 - t) + .15f, .9f * (1 - t) + .2f);
    }
    static const char *boat[] = {"      _|__      ", "  ___/____\\___  ", "+(  o   o   o  )", "+(_____________)", "    `------'    "};
    int bi = (int)(subx / CW) - 8, bj = (int)(suby / CH) - 2;
    for (int j = 0; j < 5; j++)
        for (int i = 0; i < 16; i++) {
            char q = boat[j][facing0 > 0 ? i : 15 - i];
            if (q == ' ' && !(j == 2 && i > 1 && i < 14))
                continue;
            if (facing0 < 0)
                q = q == '(' ? ')' : q == ')' ? '(' : q == '/' ? '\\' : q == '\\' ? '/' : q;
            bool port = q == 'o';
            put(bi + i, bj + j, q == ' ' ? '#' : q == '+' ? ((int)(flow * 30) & 1 ? 'x' : '+') : q, 1, port ? .98f : .80f, port ? .70f : .18f);
        }
}

// ---- spider: a dewy web that shakes under the pointer, and its owner.
#define WS 22
#define WR 17
static float webx[WR][WS], weby[WR][WS], wvx[WR][WS], wvy[WR][WS];
static Point spid, foot[8], step0[8], step1[8];
static float gait[8], spa = -1.2f, spv;
static Point web_home(int r, int s) {
    float a = (s + .30f * (rand1(s + 40) - .5f)) * tau / WS + .1f, q = PH * (.030f + .046f * r * (1 + .012f * r)), sag = .90f + .10f * fabsf(sinf(a * WS * .5f));
    return P(PW * .52f + cosf(a) * q * 1.32f * sag, PH * .49f + sinf(a) * q * sag + .0002f * q * q);
}
static Point web_at(int r, int s) {
    Point p = web_home(r, s % WS);
    return P(p.x + webx[r][s % WS], p.y + weby[r][s % WS]);
}
static void spider(bool first) {
    float loud = 0, px = mx - lx, py = my - ly, speed = hypotf(px, py), cap = fminf(1, 60 / fmaxf(speed, 1));
    if (first) {
        spid = P(mx - PH * .10f, my + PH * .14f);
        memset(webx, 0, sizeof webx), memset(weby, 0, sizeof weby), memset(wvx, 0, sizeof wvx), memset(wvy, 0, sizeof wvy);
    }
    for (int half = 0; half < 2; half++) {
        for (int r = 0; r < WR; r++)
            for (int s = 0; s < WS; s++) {
                Point h = web_home(r, s);
                float w = expf(-(sq(h.x - mx) + sq(h.y - my)) / sq(PH * .10f)), heavy = expf(-(sq(h.x - spid.x) + sq(h.y - spid.y)) / sq(PH * .10f));
                int a = (s + 1) % WS, b = (s + WS - 1) % WS, in = MAX(0, r - 1);
                float ox = r < WR - 1 ? webx[r + 1][s] : 0, oy = r < WR - 1 ? weby[r + 1][s] : 0;
                float fx = webx[r][a] + webx[r][b] + webx[in][s] + ox - 4 * webx[r][s], fy = weby[r][a] + weby[r][b] + weby[in][s] + oy - 4 * weby[r][s];
                wvx[r][s] = (wvx[r][s] + .19f * fx - .030f * webx[r][s] + px * cap * w * .16f) * .955f;
                wvy[r][s] = (wvy[r][s] + .19f * fy - .030f * weby[r][s] + py * cap * w * .16f + heavy * .30f) * .955f;
                loud = fmaxf(loud, fabsf(wvx[r][s]) + fabsf(wvy[r][s]));
            }
        for (int r = 0; r < WR; r++)
            for (int s = 0; s < WS; s++)
                webx[r][s] += wvx[r][s], weby[r][s] += wvy[r][s];
    }
    alive |= loud > .05f;
    alive |= chase(&spid, &spa, &spv, P(mx, my), PH * .10f, PH * .017f, PH * .05f, .25f * sinf(flow * 20));
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], r = hypotf(x - mx, y - my) / PH, glow = expf(-r * 4.0f);
            float mr = hypotf(x - PW * .30f, y - PH * .30f) / PH, moon = step3(.175f, .165f, mr), ml = expf(-fmaxf(0, mr - .16f) * 3.4f);
            if (first)
                field[5][k] = step3(.36f, .72f, fbm(x / 210 + 3, y / 210 + 6)), field[6][k] = noise(x / PH * 9 + 50, v * 9 + 20);
            float leaf = field[5][k], sea = moon * (.62f + .38f * step3(.62f, .40f, field[6][k]));
            float R = .025f + ml * .17f + sea * .72f + leaf * .035f, G = .060f + ml * .27f + sea * .76f + leaf * .14f, B = .095f + ml * .36f + sea * .80f + leaf * .10f, d = .08f + ml * .24f + sea * .50f + leaf * .15f;
            R += glow * (.24f + .20f * leaf), G += glow * (.20f + .22f * leaf), B += glow * .08f, d += glow * .30f;
            cell(i, j, shade(d, g), R, G, B);
        }
    for (int r = 0; r < WR; r++)
        for (int s = 0; s < WS; s++) {
            Point a = web_at(r, s), b = web_at(r, s + 1), c1 = r < WR - 1 ? web_at(r + 1, s) : P(web_home(r, s).x + (a.x - PW * .52f) * 1.6f, web_home(r, s).y + (a.y - PH * .49f) * 1.6f);
            float near = expf(-separation(a, P(mx, my)) / PH * 4), shake = sat((fabsf(wvx[r][s]) + fabsf(wvy[r][s])) * .16f), l = .52f + .50f * near + .5f * shake;
            thread(a, c1, l * .80f, l * .92f, l * 1.0f, .25f);
            if (rand1(r * 91 + s) > .05f) { // sagging threads between spokes
                Point m = P((a.x + b.x) * .5f + (PW * .52f - (a.x + b.x) * .5f) * .035f, (a.y + b.y) * .5f + (PH * .49f - (a.y + b.y) * .5f) * .035f + 2);
                thread(a, m, l * .66f, l * .80f, l * .92f, .25f), thread(m, b, l * .66f, l * .80f, l * .92f, .25f);
            }
            float dew = rand1(r * 37 + s * 5);
            if (dew > .62f)
                put(a.x / CW, a.y / CH, dew > .86f ? 'O' : 'o', .55f + near + shake, .75f + near + shake, .9f + near);
        }
    // eight legs: each foot stays planted until the body has walked away from it
    float ca = cosf(spa), sa = sinf(spa), body = PH * .044f;
    clear_splats();
    static const float fur[] = {.95f, .50f, .16f}, black[] = {.42f, .24f, .20f}, mark[] = {1.3f, .16f, .08f};
    for (int n = 0; n < 8; n++) {
        int side = n < 4 ? -1 : 1, q = n % 4;
        float a = spa + side * (.62f + .60f * q), len = PH * (q == 0 ? .215f : q == 3 ? .205f : .165f);
        Point ideal = P(spid.x + cosf(a) * len + ca * spv * 5, spid.y + sinf(a) * len + sa * spv * 5);
        if (first)
            foot[n] = step1[n] = ideal, gait[n] = 1;
        if (gait[n] >= 1 && separation(foot[n], ideal) > PH * .060f && gait[(n + 1) % 8] >= .6f && gait[(n + 7) % 8] >= .6f)
            step0[n] = foot[n], step1[n] = ideal, gait[n] = 0;
        if (gait[n] < 1) {
            gait[n] = fminf(1, gait[n] + .22f);
            foot[n] = lerp(step0[n], step1[n], step3(0, 1, gait[n]));
            alive = true;
        }
        Point hip = P(spid.x + ca * body * (.55f - .28f * q) - sa * side * body * .55f, spid.y + sa * body * (.55f - .28f * q) + ca * side * body * .55f);
        float dx = foot[n].x - hip.x, dy = foot[n].y - hip.y, dist = fmaxf(hypotf(dx, dy), 1), rise = PH * .030f + fmaxf(0, PH * .19f - dist) * .30f;
        float up = side * (q < 2 ? 1 : -1), lift = gait[n] < 1 ? PH * .02f * sinf(gait[n] * 3.14f) : 0;
        V3 h = {hip.x, hip.y, 40}, knee = {mixf(hip.x, foot[n].x, .46f) + dy / dist * rise * up, mixf(hip.y, foot[n].y, .46f) - dx / dist * rise * up, 90}, e = {foot[n].x, foot[n].y - lift, 20};
        horn(h, add3(add3((V3){0}, h, .5f), knee, .5f), knee, 6.5f, 5.0f, fur, 1.05f);
        horn(knee, add3(add3((V3){0}, knee, .5f), e, .5f), e, 4.6f, 1.6f, black, 1.7f);
    }
    V3 F = {ca, sa, 0}, R0 = {-sa, ca, 0}, Z = {0, 0, 1}, c0 = {spid.x, spid.y, 150}, ab = add3(c0, F, -body * 1.75f);
    blob(ab, add3((V3){0}, F, body * 1.45f), add3((V3){0}, R0, body * 1.08f), add3((V3){0}, Z, body), black, 1.35f);
    for (int k = 0; k < 5; k++)
        for (int s = -8; s <= 8; s++) {
            float t = k / 4.f - .5f, w = s / 8.f * (.25f + 1.1f * fabsf(t)) * .55f;
            V3 p = add3(add3(ab, F, body * t * 1.5f), R0, body * w);
            p.z += body * 1.3f;
            dab(p, Z, mark, 1.1f);
        }
    blob(c0, add3((V3){0}, F, body * .95f), add3((V3){0}, R0, body * .74f), add3((V3){0}, Z, body * .7f), fur, 1.05f);
    for (int k = 0; k < 6; k++) {
        V3 p = add3(add3(c0, F, body * (.74f - .12f * (k / 2))), R0, body * (k & 1 ? 1 : -1) * (.14f + .17f * (k / 2)));
        splat(p.x, p.y, p.z + body * 2, .8f, 1, .55f, 1);
    }
    for (int k = 0; k < GW * GH; k++)
        if (field[0][k] > -1e8f)
            cell(k % GW, k / GW, shade(field[4][k] + .12f, grain[k]), field[1][k], field[2][k], field[3][k]);
}

// ---- dungeon: an old-school ray caster. The pointer looks, moving walks.
#define DM 33
static char maze[DM][DM];
static float torch0[DM][DM], pxx = 1.5f, pyy = 1.5f, pdir;
static bool wall(float x, float y) {
    int i = (int)floorf(x), j = (int)floorf(y);
    return i < 0 || j < 0 || i >= DM || j >= DM || maze[j][i] > 0;
}
static float probe(float a) {
    float d = 0;
    while (d < 7 && !wall(pxx + cosf(a) * d, pyy + sinf(a) * d))
        d += .12f;
    return d;
}
static void dig(void) {
    memset(maze, 1, sizeof maze);
    uint32_t q = 40;
    int sx[DM * DM / 4], sy[DM * DM / 4], n = 1;
    sx[0] = sy[0] = 1, maze[1][1] = 0;
    while (n) {
        int x = sx[n - 1], y = sy[n - 1], opts[4], m = 0;
        for (int d = 0; d < 4; d++) {
            int a = x + (d == 0) * 2 - (d == 1) * 2, b = y + (d == 2) * 2 - (d == 3) * 2;
            if (a > 0 && b > 0 && a < DM - 1 && b < DM - 1 && maze[b][a])
                opts[m++] = d;
        }
        if (!m) {
            n--;
            continue;
        }
        int d = opts[(int)(rand1(q++) * m * .999f)], dx = (d == 0) - (d == 1), dy = (d == 2) - (d == 3);
        maze[y + dy][x + dx] = maze[y + dy * 2][x + dx * 2] = 0;
        sx[n] = x + dx * 2, sy[n++] = y + dy * 2;
    }
    for (int r = 0; r < 17; r++) { // halls and loops
        int x = 1 + 2 * (int)(rand1(r * 3 + 900) * 13), y = 1 + 2 * (int)(rand1(r * 3 + 901) * 13), w = 3 + 2 * (r % 2), h = 3 + 2 * (r % 3 == 0);
        for (int j = y; j < MIN(DM - 1, y + h); j++)
            for (int i = x; i < MIN(DM - 1, x + w); i++)
                maze[j][i] = r % 4 == 0 && w == 5 && (i - x) % 2 && (j - y) % 2 ? 2 : 0;
    }
    for (int j = 1; j < DM - 1; j++)
        for (int i = 1; i < DM - 1; i++)
            if (maze[j][i] == 1 && rand1(j * 77 + i) > .80f)
                maze[j][i] = 3; // carries a burning sconce
    for (int j = 0; j < DM; j++)
        for (int i = 0; i < DM; i++) {
            torch0[j][i] = 0;
            for (int b = MAX(0, j - 3); b <= MIN(DM - 1, j + 3); b++)
                for (int a = MAX(0, i - 3); a <= MIN(DM - 1, i + 3); a++)
                    if (maze[b][a] == 3)
                        torch0[j][i] += .55f / (1 + 1.6f * (sq(a - i) + sq(b - j)));
        }
}
static float torchlight(float x, float y) {
    x = fminf(fmaxf(x - .5f, 0), DM - 1.01f), y = fminf(fmaxf(y - .5f, 0), DM - 1.01f);
    int i = x, j = y;
    x -= i, y -= j;
    return (torch0[j][i] * (1 - x) + torch0[j][i + 1] * x) * (1 - y) + (torch0[j + 1][i] * (1 - x) + torch0[j + 1][i + 1] * x) * y;
}
static void dungeon(bool first) {
    if (first) {
        dig();
        float best = 0;
        for (int j = 5; j < 24; j++)
            for (int i = 5; i < 24; i++)
                for (int d = 0; d < 4; d++) {
                    if (maze[j][i])
                        continue;
                    pxx = i + .5f, pyy = j + .5f;
                    float a = d * tau / 4, l = probe(a) + probe(a + .35f) + probe(a - .35f) + 1.5f * torchlight(pxx + cosf(a) * 2, pyy + sinf(a) * 2);
                    if (l > best)
                        best = l, field[7][0] = i, field[7][1 % (GW * GH)] = j, pdir = a;
                }
        pxx = field[7][0] + .5f, pyy = field[7][1 % (GW * GH)] + .5f;
    }
    float u = wake(3).x / W - .5f, v = wake(3).y / H - .5f, pace = .062f * coast;
    if (pace > 0) {
        float l = probe(pdir - .55f), r = probe(pdir + .55f), f = probe(pdir);
        pdir += u * .085f * coast + coast * (f < 1.3f ? (r + u * 3 > l ? .11f : -.11f) : .035f * fmaxf(-1, fminf(1, r - l)));
        float x = pxx + cosf(pdir) * pace, y = pyy + sinf(pdir) * pace, m = .24f;
        if (!wall(x + (x > pxx ? m : -m), pyy + m) && !wall(x + (x > pxx ? m : -m), pyy - m))
            pxx = x;
        if (!wall(pxx + m, y + (y > pyy ? m : -m)) && !wall(pxx - m, y + (y > pyy ? m : -m)))
            pyy = y;
    }
    float view = pdir + u * 1.05f, horizon = PH * (.50f - .22f * v) + PH * .010f * sinf(flow * 26), focal = PW * .56f, tall = focal * 1.0f, flick = .90f + .10f * sinf(flow * 47) * sinf(flow * 29);
    float *depth = field[0];
    for (int i = 0; i < GW; i++) {
        float px = (i + .5f) * CW, off = atanf((px - PW * .5f) / focal), a = view + off, ca = cosf(a), sa = sinf(a), fix = cosf(off);
        int cx = pxx, cy = pyy, stx = ca > 0 ? 1 : -1, sty = sa > 0 ? 1 : -1, hit = 0;
        float ddx = 1 / fmaxf(fabsf(ca), 1e-5f), ddy = 1 / fmaxf(fabsf(sa), 1e-5f), tx = (ca > 0 ? cx + 1 - pxx : pxx - cx) * ddx, ty = (sa > 0 ? cy + 1 - pyy : pyy - cy) * ddy, t = 0;
        bool ns = false;
        for (int n = 0; n < 60 && !hit; n++) {
            if (tx < ty)
                t = tx, tx += ddx, cx += stx, ns = false;
            else
                t = ty, ty += ddy, cy += sty, ns = true;
            hit = cx < 0 || cy < 0 || cx >= DM || cy >= DM ? 1 : maze[cy][cx];
        }
        float z = fmaxf(t * fix, .05f), hx = pxx + ca * t, hy = pyy + sa * t, w = ns ? hx - floorf(hx) : hy - floorf(hy), top = horizon - tall * .56f / z, bot = horizon + tall * .44f / z;
        depth[i] = z;
        float wl = torchlight(hx - ca * .15f, hy - sa * .15f) * flick * 1.5f + 1.25f / (1 + z * z * .22f) + .10f;
        for (int j = 0; j < GH; j++) {
            float py = (j + .5f) * CH, g = grain[j * GW + i], hand = expf(-(sq(px - mx) + sq(py - my)) / sq(PH * .27f)), R, G, B, d;
            char ch = 0;
            if (py >= top && py < bot) {
                float s = (py - top) / (bot - top), rows = s * 9, row = floorf(rows), bx = w * 3 + .5f * ((int)row & 1), col = floorf(bx), ex = fminf(bx - col, 1 - bx + col), ey = fminf(rows - row, 1 - rows + row);
                float tone = .62f + .50f * lattice((int)col + cx * 5 + 700, (int)row + cy * 11 + 700), px0 = z * 9 / tall * CH, px1 = z * 3 / focal * CW;
                float mortar = fmaxf(step3(.05f + px0 * .55f, .02f, ey), step3(.03f + px1 * .55f, .01f, ex));
                float l = wl * (1 + 1.5f * hand / (1 + z * .28f)) * tone * (ns ? 1 : .74f) * (1 - .72f * mortar) * (.72f + .42f * sinf(s * 3.14f));
                float moss = step3(.55f, .8f, noise(hx * 3 + hy * 5, s * 6)) * step3(.4f, 1, s) * .6f;
                R = l * mixf(1.02f, .40f, moss), G = l * mixf(.66f, .74f, moss), B = l * mixf(.40f, .26f, moss), d = l * .92f + .03f;
                if (mortar > .5f && l > .04f)
                    ch = ey * tall / z / 9 / CH < ex * focal / z / 3 / CW ? '_' : '|';
                if (hit == 2)
                    R = l * .85f, G = l * .82f, B = l * .95f;
                if (hit == 3) { // iron sconce and flame
                    float fx = (w - .5f) * 1.0f, fy = s - .34f, lean = .02f * sinf(flow * 40 + cy) + fx * 0, fw = .075f * sat((fy + .20f) * 7) * sat((.055f - fy) * 16);
                    float fire = sat(1.6f - fabsf(fx - lean) / fmaxf(fw, 1e-3f)), halo = expf(-(sq(fx) * 14 + sq(fy) * 16)) * .75f * flick;
                    R += halo * .9f, G += halo * .46f, B += halo * .10f, d += halo * .5f;
                    if (fw > .004f && fire > 0)
                        R = 1.2f, G = .55f + .5f * fire, B = .12f + .42f * sat(fire - .7f), d = .55f + .45f * fire, ch = 0;
                    else if (fabsf(fx) < .055f && fy > .05f && fy < .16f)
                        R = .30f, G = .22f, B = .16f, d = .7f, ch = '#';
                }
                float fog = expf(-z * .065f);
                R = R * fog + .010f, G = G * fog + .012f, B = B * fog + .022f;
            } else {
                bool ground1 = py >= bot;
                float fz = tall * (ground1 ? .44f : .56f) / fmaxf(fabsf(py - horizon), 1) / fix, fx = pxx + ca * fz, fy = pyy + sa * fz, l = torchlight(fx, fy) * flick * 1.5f + 1.25f / (1 + fz * fz * .22f) + .10f;
                l *= (1 + 1.4f * hand / (1 + fz * .28f)) * expf(-fz * .070f);
                float ax = fx * 2 - floorf(fx * 2), ay = fy * 2 - floorf(fy * 2), seam = fminf(fminf(ax, 1 - ax), fminf(ay, 1 - ay)), tile = .62f + .5f * lattice((int)floorf(fx * 2) + 300, (int)floorf(fy * 2) + 300);
                l *= tile * (seam < .035f + fz * .012f ? .38f : 1) * (ground1 ? .72f : .40f);
                R = l * .84f + .008f, G = l * .66f + .009f, B = l * .55f + .018f, d = l * .85f + .02f;
                if (ground1 && seam < .035f + fz * .012f && l > .03f)
                    ch = '.';
            }
            tone(&R, &G, &B);
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    }
    // ghosts drift in the halls and turn away from your light
    for (int n = 0; n < 26; n++) {
        int gi = 1 + (int)(rand1(n * 5 + 11) * (DM - 2.01f)), gj = 1 + (int)(rand1(n * 5 + 12) * (DM - 2.01f));
        if (maze[gj][gi])
            continue;
        float dx = gi + .5f + .22f * sinf(flow * 2 + n) - pxx, dy = gj + .5f - pyy, z = dx * cosf(view) + dy * sinf(view), x = -dx * sinf(view) + dy * cosf(view);
        if (z < .7f || z > 11)
            continue;
        float sx = PW * .5f + x / z * focal, sy = horizon - tall * (.02f + .03f * sinf(flow * 5 + n)) / z, h = tall * .30f / z, shy = 1 - .65f * expf(-(sq(sx - mx) + sq(sy - my)) / sq(PH * .16f)), a0 = shy * expf(-z * .10f);
        for (int j = MAX(0, (int)((sy - h) / CH)); j <= MIN(GH - 1, (int)((sy + h * 1.3f) / CH)); j++)
            for (int i = MAX(0, (int)((sx - h * .7f) / CW)); i <= MIN(GW - 1, (int)((sx + h * .7f) / CW)); i++) {
                if (depth[i] < z)
                    continue;
                float q = ((i + .5f) * CW - sx) / h, w = ((j + .5f) * CH - sy) / h, wide = w < -.35f ? sqrtf(fmaxf(0, 1 - sq((w + .35f) / .62f))) * .52f : .52f + .05f * sinf(w * 5), hem = 1.02f + .16f * sinf(q * 17 + flow * 9 + n);
                if (fabsf(q) > wide || w > hem)
                    continue;
                float e = hypotf((fabsf(q) - .19f) / .10f, (w + .36f) / .15f), mouth = hypotf(q / .10f, (w + .02f) / .16f);
                uint32_t under = cells[j * GW + i];
                float l = a0 * (.42f + .5f * sq(fabsf(q) / wide)) * sat((hem - w) * 1.4f + .1f);
                if (e < 1 || mouth < 1)
                    l = .02f;
                cell(i, j, l < .05f ? ' ' : shade(l * 1.2f, grain[j * GW + i]), (under >> 16 & 255) / 400.f + l * .55f, (under >> 8 & 255) / 400.f + l * 1.0f, (under & 255) / 400.f + l * 1.08f);
            }
    }
}

// ---- lighthouse: aim the lamp. Something is out there in the storm.
static float swell(float x, float z, int q) {
    return sinf(x * (5.2f - q * .42f) + flow * (3.1f + .3f * q) + q * 1.7f) * .55f + sinf(x * (11.3f - q * .8f) - flow * 2.3f + q * 4.1f) * .28f + (noise(x * 9 + flow * 1.5f, z + q * 9) - .5f) * .55f;
}
static float ghost_ship(float x, float y) { // brightness mask, 0 is empty
    float hull = y > 0 && y < .20f && x > -.62f + y * .75f && x < .60f - y * .45f + (y < .05f) * .1f ? .55f + .3f * (fabsf(y - .07f) < .016f) : 0;
    if (y <= 0 && y > -.10f && x < -.36f && x > -.60f)
        hull = .60f;
    float m = 0;
    static const float at[3] = {-.34f, .02f, .36f}, up[3] = {.62f, .82f, .60f};
    for (int k = 0; k < 3; k++) {
        float dx = x - at[k];
        if (fabsf(dx) < .010f && y < 0 && y > -up[k])
            m = fmaxf(m, .5f);
        for (int s = 0; s < 3; s++) {
            float t0 = up[k] * (.95f - .30f * s), t1 = t0 - up[k] * .25f, w = (.10f + .035f * s) * (up[k] / .7f);
            if (y > -t0 && y < -t1) {
                float f = (y + t0) / (t0 - t1), belly = .035f * sinf(f * 3.14f);
                if (dx > -w + belly && dx < w + belly && noise((x + 3) * 23, (y + 3) * 23) > .27f)
                    m = fmaxf(m, .78f + .4f * dx / w * .5f - .25f * (f < .1f));
            }
        }
    }
    if (x > .55f && x < .92f && fabsf(y + (x - .55f) * .5f) < .014f)
        m = fmaxf(m, .5f);
    return fmaxf(hull, m);
}
static void lighthouse(bool first) {
    const float sea = .60f;
    float ux = PW / (float)PH, lampx = ux * .235f, lampy = .265f, gx1 = mx / PH, gy1 = my / PH, aim = atan2f(gy1 - lampy, gx1 - lampx);
    if (first)
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float x = i * CW / (float)PH, y = j * CH / (float)PH, q = fbm(x * 2 + 7, y * 4);
                field[0][k] = fbm(x * 1.7f + q * 1.3f, y * 5 + q), field[1][k] = noise(x * 60, y * 60);
            }
    float sail = ux * .74f + .012f * sinf(flow * 1.3f), bob = sea + .018f + .014f * sinf(flow * 3.4f), list = .07f * sinf(flow * 2.6f);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH, g = grain[k], dx = x - lampx, dy = y - lampy, r = hypotf(dx, dy) + 1e-4f, a = atan2f(dy, dx) - aim;
            a = atan2f(sinf(a), cosf(a));
            float beam = expf(-sq(a / .105f)) / (1 + r * .55f), back = expf(-sq((fabsf(a) - 3.14159f) / .13f)) * .55f / (1 + r), core = expf(-sq(a / .045f)) / (1 + r * .4f), flare = expf(-r * 17) + .30f * expf(-r * 4.5f);
            float c1 = field[0][k], low = sat(y / sea), lit = beam + back, R, G, B, d;
            char ch = 0;
            if (y < sea + .05f) {
                float cl = step3(.34f, .74f, c1);
                R = .045f + .125f * cl + .07f * low, G = .060f + .150f * cl + .11f * low, B = .110f + .235f * cl + .17f * low, d = .12f + .32f * cl + .17f * low;
                float haze = lit * (.34f + .75f * cl) + core * .30f;
                R += haze * 1.0f, G += haze * .90f, B += haze * .58f, d += haze * .85f;
                float X = (x - sail), Y = y - bob + .045f, sx = (X * cosf(list) + Y * sinf(list)) / .36f, sy = (Y * cosf(list) - X * sinf(list)) / .36f, m = fabsf(sx) < 1 && sy > -.9f && sy < .3f ? ghost_ship(sx, sy) : 0;
                if (m > 0) {
                    float see = .055f + sat(lit * 1.9f);
                    R = m * see * .62f + .01f, G = m * see * 1.05f + .015f, B = m * see * .92f + .03f, d = m * (.30f + see), ch = m < .56f && sy < 0 ? '|' : 0;
                }
            } else
                R = .02f, G = .04f, B = .07f, d = .1f;
            // ranks of waves, far to near
            for (int q = 7; q >= 0; q--) { // nearest first, so one crest is enough
                float base = sea + .012f + .0105f * q * (q + 1.2f) * .62f, amp = .008f + .0080f * q, crest = base + amp * swell(x, 0, q);
                if (y < crest)
                    continue;
                float under = (y - crest) / (amp * 2.4f + .008f), foam = expf(-under * 3.4f) * step3(.28f, .75f, noise(x * (30 - q * 2) - flow * 4, y * 46 + q * 7 + flow)), deep = expf(-under * .9f), tone = .40f + .60f * q / 7.f;
                R = .018f + .075f * deep * tone + foam * .36f, G = .060f + .230f * deep * tone + foam * .50f, B = .105f + .300f * deep * tone + foam * .58f, d = .11f + .34f * deep * tone + foam * .40f;
                float shine = lit * (.16f + .55f * deep + 1.1f * foam) * step3(.25f, .7f, field[1][k] * .4f + deep * .7f);
                R += shine * 1.05f, G += shine * .95f, B += shine * .62f, d += shine * .8f;
                ch = foam > .42f ? (under < .25f ? '^' : '~') : deep > .72f ? '~' : deep > .5f && g > .6f ? '-' : 0;
                break;
            }
            // the rock, the tower and the keeper's house
            float rock = .455f + .55f * sq(fmaxf(0, fabsf(x - lampx + .04f) - .085f)) * 9 + .040f * (noise(x * 13, 4) - .5f) + .024f * (noise(x * 41, 9) - .5f);
            if (x < lampx + .33f && y > rock && y < .93f + .05f * noise(x * 7, 2)) {
                float face = noise(x * 26, y * 17 + x * 8), rim = expf(-(y - rock) * 42), l = .065f + .150f * face + rim * .15f + flare * .5f + lit * .30f;
                R = l * 1.0f, G = l * .98f, B = l * 1.12f + .02f, d = .16f + l * 1.5f, ch = face > .66f ? '/' : face < .30f ? '\\' : 0;
            }
            float ty0 = y - lampy, half = .021f + .030f * sat(ty0 / .20f);
            if (ty0 > .030f && y < .475f && fabsf(dx) < half) {
                float s = dx / half, round0 = sqrtf(1 - s * s), band = (int)floorf((ty0 - .03f) / .034f) & 1, l = (.18f + .52f * round0 * (s > 0 ? 1 : .72f)) + flare * .3f;
                R = l * (band ? 1.05f : 1.0f), G = l * (band ? .20f : .96f), B = l * (band ? .17f : .90f), d = .30f + l * .75f, ch = 0;
                if (fabsf(s) < .20f && ((int)floorf((ty0 - .05f) / .068f) != (int)floorf((ty0 - .032f) / .068f)))
                    R = 1, G = .78f, B = .32f, d = .9f;
            }
            if (fabsf(ty0 - .029f) < .007f && fabsf(dx) < .038f)
                R = .34f, G = .33f, B = .36f, d = .7f, ch = '=';
            if (ty0 < -.026f && ty0 > -.062f && fabsf(dx) < .028f * (ty0 + .062f) / .036f)
                R = .62f, G = .13f, B = .11f, d = .8f, ch = 0;
            float hx = x - lampx + .115f, hy = y - .452f;
            if (fabsf(hx) < .042f && hy > -.034f && hy < .022f)
                R = .11f, G = .10f, B = .12f, d = .5f, ch = 0, R += (fabsf(hx - .012f) < .010f && fabsf(hy) < .012f) * .9f, G += (fabsf(hx - .012f) < .010f && fabsf(hy) < .012f) * .6f;
            if (hy <= -.034f && hy > -.070f && fabsf(hx) < .054f * (hy + .070f) / .036f + .004f)
                R = .19f, G = .10f, B = .10f, d = .6f, ch = hx < 0 ? '/' : '\\';
            float bulb = expf(-sq(r / .020f));
            R += flare * .85f + bulb, G += flare * .68f + bulb * .92f, B += flare * .32f + bulb * .7f, d += flare * .5f + bulb;
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    for (int n = 0; n < 900; n++) { // driving rain, bright only inside the beam
        float z = .5f + .5f * rand1(n + 40), t = rand1(n) + flow * 3.0f * z, x = rand1(n + 5000) * 1.3f - flow * 1.5f * z;
        t -= floorf(t), x -= floorf(x / 1.3f) * 1.3f;
        int i = (x - .15f + (1 - t) * .15f) * GW, j = t * GH;
        if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
            continue;
        float dx = (i + .5f) * CW / PH - lampx, dy = (j + .5f) * CH / PH - lampy, a = atan2f(dy, dx) - aim;
        a = atan2f(sinf(a), cosf(a));
        float l = .12f * z + .85f * expf(-sq(a / .11f)) / (1 + hypotf(dx, dy) * .5f) * z;
        uint32_t u = cells[j * GW + i];
        cell(i, j, '/', (u >> 16 & 255) / 330.f + l * .9f, (u >> 8 & 255) / 330.f + l * .9f, (u & 255) / 330.f + l * .8f);
    }
}

// ---- gears: a true-meshing brass train; swipe sideways to drive it.
#define GG 15
static struct {
    float x, y, r, at;
    int n, from, metal, layer;
} gear[GG];
static float crank = .13f, crankv = 0;
static void gears(bool first) {
    // parent, bearing (degrees) and tooth count; positions follow from the mesh
    static const short plan[GG][3] = {{-1, 0, 40}, {0, -28, 18}, {1, 24, 32}, {2, -62, 14}, {2, 58, 22}, {4, -8, 12}, {0, 152, 24}, {6, 214, 36}, {7, 118, 16}, {8, 62, 28}, {0, 74, 14}, {10, 20, 26}, {0, -112, 20}, {12, -10, 12}, {3, -12, 30}};
    float m = PH * .0128f;
    if (first)
        for (int k = 0; k < GG; k++) {
            int f = plan[k][0];
            gear[k].n = plan[k][2], gear[k].r = plan[k][2] * m * .5f, gear[k].from = f, gear[k].at = plan[k][1] * tau / 360, gear[k].metal = k % 3, gear[k].layer = 0;
            gear[k].x = f < 0 ? PW * .47f : gear[f].x + cosf(gear[k].at) * (gear[f].r + gear[k].r);
            gear[k].y = f < 0 ? PH * .53f : gear[f].y + sinf(gear[k].at) * (gear[f].r + gear[k].r);
        }
    crankv = fmaxf(-.11f, fminf(.11f, crankv * .968f + ((mx - lx) + (my - ly) * .4f) / PH * .10f));
    if (fabsf(crankv) < .0009f)
        crankv = 0;
    crank += crankv;
    alive |= crankv != 0;
    float rot[GG];
    for (int k = 0; k < GG; k++) {
        int f = gear[k].from;
        if (f < 0) {
            rot[k] = crank;
            continue;
        }
        float at = gear[k].at, phase0 = (at - rot[f]) * gear[f].n / tau;
        rot[k] = at + tau * .5f - tau / gear[k].n * (.5f - phase0);
        rot[k] = remainderf(rot[k], tau); // keep precision after hours of play
    }
    if (fabsf(crank) > 400)
        crank = remainderf(crank, tau * 5040);
    static const float metal[3][3] = {{1.08f, .74f, .28f}, {1.02f, .46f, .26f}, {.66f, .74f, .84f}};
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], lx0 = mx - x, ly0 = my - y, ld = sqrtf(lx0 * lx0 + ly0 * ly0 + sq(PH * .20f)), near = expf(-sq(ld / (PH * .62f)));
            float gridx = fabsf(remainderf(x, PH * .16f)), gridy = fabsf(remainderf(y, PH * .16f)), rivet = hypotf(gridx, gridy) < 9;
            float seam = gridx < 4 || gridy < 6, R = .110f + near * .14f, G = .108f + near * .125f, B = .145f + near * .115f, d = .22f + near * .18f;
            char ch = 0;
            if (rivet)
                R *= 2.6f, G *= 2.4f, B *= 2.2f, ch = 'o';
            else if (seam)
                R *= .55f, G *= .55f, B *= .6f, ch = gridx < 4 ? '|' : '_';
            float shadow = 0;
            for (int q = GG - 1; q >= 0; q--) {
                float dx = x - gear[q].x, dy = y - gear[q].y, rr = gear[q].r, dist = hypotf(dx, dy);
                if (dist > rr + m * 5)
                    continue;
                float a = atan2f(dy, dx) - rot[q], f = a * gear[q].n / tau;
                f = fabsf(f - roundf(f)) * 2; // 0 on a tooth, 1 in a gap
                float edge = rr + m * 1.0f * (1 - 2 * step3(.36f, .64f, f)), in = edge - dist;
                if (in < 0) {
                    shadow = fmaxf(shadow, expf(-dist / rr * 0 + in * .10f) * .6f);
                    continue;
                }
                float ux = dx / (dist + .01f), uy = dy / (dist + .01f), hub = rr * .20f + 5, rim = rr - m * 3.1f, bevel = 0, side = 0;
                bool open = false;
                int spokes = gear[q].n > 28 ? 6 : gear[q].n > 17 ? 5 : 0;
                if (spokes) {
                    float w = remainderf(a, tau / spokes), wide = fabsf(w) * dist;
                    float gapin = fminf(fminf(rim - dist, dist - hub * 1.75f), wide - rr * .075f - 3);
                    open = gapin > 0;
                    if (!open && gapin > -7)
                        bevel = 1 + gapin / 7, side = rim - dist < dist - hub * 1.75f ? -1 : 1;
                }
                if (open)
                    continue;
                if (in < 8)
                    bevel = 1 - in / 8, side = 1;
                if (fabsf(dist - hub) < 5)
                    bevel = 1, side = 1;
                float nx = ux * side * bevel * .8f, ny = uy * side * bevel * .8f, nz = sqrtf(fmaxf(.05f, 1 - nx * nx - ny * ny)), lit = fmaxf(0, (nx * lx0 + ny * ly0 + nz * PH * .20f) / ld);
                // turned metal catches light in two opposite wedges
                float la = atan2f(ly0, lx0), sheen = sq(sq(fabsf(cosf((atan2f(dy, dx) - la))))), brushed = .86f + .20f * noise(dist * .33f, q * 9);
                float l = (.22f + (.42f + .62f * near) * lit + .42f * near * sheen * (1 - bevel)) * brushed + .30f * bevel * lit;
                const float *c1 = metal[gear[q].metal];
                R = l * c1[0], G = l * c1[1], B = l * c1[2], d = l * .98f + .06f, ch = 0;
                if (dist < hub * .45f)
                    R *= .25f, G *= .25f, B *= .3f, d *= .5f;
                else if (bevel > .55f && in < 8)
                    ch = along(ux, uy);
                shadow = 0;
                break;
            }
            float s = 1 - shadow;
            tone(&R, &G, &B);
            cell(i, j, ch ? ch : shade(d * s, g), R * s, G * s, B * s);
        }
}

// ---- harp: every string is a real vibrating string. Strum it.
#define HS 44
#define HN 96
static float str[HS][HN], sv[HS][HN], ringing[HS];
static struct {
    float x, y, age, hue;
} note[14];
static int note_n;
static void tint(float h, float *c1) {
    c1[0] = .58f + .46f * cosf(tau * h), c1[1] = .55f + .42f * cosf(tau * (h - .36f)), c1[2] = .66f + .40f * cosf(tau * (h - .66f));
}
static float string_x(int s) { return PW * (.055f + .89f * s / (HS - 1.f)); }
static void harp(bool first) {
    if (first) {
        memset(str, 0, sizeof str), memset(sv, 0, sizeof sv), memset(ringing, 0, sizeof ringing);
        for (int n = 0; n < 14; n++)
            note[n].age = 1e3f;
    }
    float ax = lx, bx = mx;
    for (int s = 0; s < HS; s++) {
        float x = string_x(s), top = PH * (.05f + .24f * sq(s / (HS - 1.f)) + .03f * sinf(s * .35f)), bot = PH * .955f, len = bot - top;
        bool crossed = !first && ((ax < x) != (bx < x));
        if (crossed) {
            float t = (x - ax) / (bx - ax + 1e-4f), y = (ly + (my - ly) * t - top) / len * (HN - 1), pull = fmaxf(-1, fminf(1, (bx - ax) / 70)) * 26 + (bx > ax ? 7 : -7);
            if (y > 1 && y < HN - 2) {
                for (int k = 0; k < HN; k++)
                    str[s][k] += pull * (k < y ? k / y : (HN - 1 - k) / (HN - 1 - y));
                note[note_n = (note_n + 1) % 14] = (typeof(note[0])){x, ly + (my - ly) * t, 0, s / (HS - 1.f)};
            }
        }
        float loud = 0, c2 = .62f * (.35f + .65f * s / (HS - 1.f));
        for (int pass = 0; pass < 5; pass++) {
            for (int k = 1; k < HN - 1; k++)
                sv[s][k] = (sv[s][k] + c2 * (str[s][k - 1] + str[s][k + 1] - 2 * str[s][k]) + .05f * (sv[s][k - 1] + sv[s][k + 1] - 2 * sv[s][k])) * .9955f;
            for (int k = 1; k < HN - 1; k++)
                str[s][k] += sv[s][k];
        }
        for (int k = 0; k < HN; k++)
            loud = fmaxf(loud, fabsf(str[s][k]));
        if (loud < .7f && ringing[s] < .03f)
            memset(str[s], 0, sizeof str[s]), memset(sv[s], 0, sizeof sv[s]), loud = 0;
        ringing[s] = fmaxf(ringing[s] * .94f, sat(loud / 22));
        if (ringing[s] < .012f)
            ringing[s] = 0;
        alive |= ringing[s] > 0;
    }
    for (int n = 0; n < 14; n++)
        if (note[n].age < 90)
            note[n].age += 1, alive = true;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], r = hypotf(x - mx, y - my) / PH, glow = expf(-r * 4.4f);
            float drape = .5f + .5f * sinf(x / PH * 26 + 2.2f * sinf(y / PH * 2.1f + x / PH * 3)), R = .040f + .120f * drape + glow * .16f, G = .016f + .026f * drape + glow * .10f, B = .055f + .110f * drape + glow * .15f, d = .12f + .20f * drape + glow * .22f;
            char ch = 0;
            for (int n = 0; n < 14; n++) { // each pluck sends a ring of sound
                if (note[n].age >= 90)
                    continue;
                float q = hypotf(x - note[n].x, y - note[n].y), w = q - note[n].age * 11, a = expf(-sq(w / 20)) * sq(1 - note[n].age / 90) * .75f, c1[3];
                if (a < .02f)
                    continue;
                tint(note[n].hue, c1);
                R += a * c1[0], G += a * c1[1], B += a * c1[2], d += a * .6f;
                if (a > .16f)
                    ch = along(x - note[n].x, y - note[n].y);
            }
            float neck = PH * (.05f + .24f * sq((x / PW - .055f) / .89f) + .03f * sinf((x / PW - .055f) / .89f * (HS - 1) * .35f)) - 6, u = (y - neck) / (PH * .046f), base = (y - PH * .955f) / (PH * .05f);
            float post = fabsf(x - PW * .030f) / (PW * .013f), wood = u < 0 && u > -1 ? sqrtf(1 - sq(2 * u + 1)) : base > 0 && base < 1.2f ? sqrtf(fmaxf(.1f, 1 - sq(base * 1.5f - .7f))) : post < 1 && y > neck - 10 ? sqrtf(1 - post * post) : 0;
            if (wood > 0) {
                float gr = .72f + .4f * noise(x * .02f, y * .19f + 5), l = (.24f + .55f * wood + glow * .6f) * gr;
                R = l * 1.1f, G = l * .70f, B = l * .24f, d = .2f + l * .8f, ch = 0;
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    for (int s = 0; s < HS; s++) {
        float x = string_x(s), top = PH * (.05f + .24f * sq(s / (HS - 1.f)) + .03f * sinf(s * .35f)), bot = PH * .955f, c1[3], e = ringing[s];
        tint(s / (HS - 1.f), c1);
        for (int j = (int)(top / CH); j < (int)(bot / CH) && j < GH; j++) {
            float t = ((j + .5f) * CH - top) / (bot - top) * (HN - 1);
            if (t < 0 || t > HN - 1.01f)
                continue;
            int n = t;
            float q = mixf(str[s][n], str[s][n + 1], t - n), dq = (str[s][n + 1] - str[s][n]) * CH / ((bot - top) / (HN - 1)), near = expf(-hypotf(x - mx, (j + .5f) * CH - my) / PH * 5);
            float l = .66f + .75f * e + .5f * near;
            int c0 = (int)floorf((x + q) / CW), wide = (int)(e * 2.6f + .3f);
            for (int o = -wide; o <= wide; o++) { // glow hugs a sounding string
                int i = c0 + o;
                if (!o || (unsigned)i >= (unsigned)GW)
                    continue;
                uint32_t under = cells[j * GW + i];
                float a = e * .42f / (1 + o * o * .5f);
                cell(i, j, ':', (under >> 16 & 255) / 255.f + a * c1[0], (under >> 8 & 255) / 255.f + a * c1[1], (under & 255) / 255.f + a * c1[2]);
            }
            put(c0, j, dq > 2.6f ? '\\' : dq < -2.6f ? '/' : fabsf(sv[s][n]) > 5 ? '!' : '|', c1[0] * l + e * .4f, c1[1] * l + e * .4f, c1[2] * l + e * .4f);
        }
        put(x / CW, top / CH - 1, 'o', 1, .92f, .62f);
    }
}

// ---- letters: a solid word made of loose type. Run through it.
static struct {
    float x, y, vx, vy, hx, hy, shade0;
    char ch, face;
} *type0;
static int types;
static void letters(bool first) {
    if (first) {
        static const char words[] = "infinite_canvas:pan;zoom(camera)=>ascii{x,y,z}/*keep_moving*/";
        // room for a word that fills the grid, whatever the screen; the rest goes back below
        void *room = realloc(type0, sizeof *type0 * GW * GH);
        if (!room)
            exit(1);
        type0 = room;
        cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, GW, GH);
        if (cairo_surface_status(s))
            exit(1);
        cairo_t *cr = cairo_create(s);
        cairo_select_font_face(cr, "DejaVu Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        cairo_set_font_size(cr, 100);
        cairo_text_extents_t e;
        cairo_text_extents(cr, "ASCII", &e);
        float sx = GW * .80f / e.width, sy = fminf(sx * CW / CH * 1.35f, GH * .52f / e.height);
        cairo_translate(cr, GW * .5f - (e.x_bearing + e.width * .5f) * sx - 3, GH * .49f - (e.y_bearing + e.height * .5f) * sy);
        cairo_scale(cr, sx, sy);
        cairo_show_text(cr, "ASCII");
        cairo_destroy(cr);
        cairo_surface_flush(s);
        const unsigned char *a = cairo_image_surface_get_data(s);
        int st = cairo_image_surface_get_stride(s);
        types = 0;
#define FACE(i0, j0) ((i0) >= 0 && (j0) >= 0 && (i0) < GW && (j0) < GH && a[(j0) * st + (i0)] > 110)
        const int deep = 7;
        for (int j = 0; j < GH; j++)
            for (int i = 0; i < GW; i++) {
                int layer = -1; // oblique extrusion: down and to the right
                for (int q = 0; q <= deep && layer < 0; q++)
                    if (FACE(i - q, j - (q + 1) / 2))
                        layer = q;
                if (layer < 0)
                    continue;
                bool roof = !layer && !FACE(i, j - 1), left = !layer && !FACE(i - 1, j);
                typeof(type0) t = type0 + types++;
                t->x = t->hx = (i + .5f) * CW, t->y = t->hy = (j + .5f) * CH, t->vx = t->vy = 0;
                t->face = layer ? 1 : roof ? 2 : left ? 3 : 0;
                t->shade0 = layer ? .50f - .035f * layer : 1;
                t->ch = words[(i + j * 23) % (sizeof words - 1)];
            }
#undef FACE
        cairo_surface_destroy(s);
        if (types && (room = realloc(type0, sizeof *type0 * types)))
            type0 = room;
    }
    float px = mx - lx, py = my - ly, sp = hypotf(px, py), R0 = PH * (.085f + .075f * sat(sp / 60)), busy = 0;
    for (int k = 0; k < types; k++) {
        typeof(type0) t = type0 + k;
        // distance to the segment the pointer swept, so fast swipes cut cleanly
        float h = sat(((t->x - lx) * px + (t->y - ly) * py) / (sp * sp + .01f)), dx = t->x - lx - px * h, dy = t->y - ly - py * h, r = hypotf(dx, dy) + .01f;
        if (r < R0 && coast > 0) { // a parked pointer lets the word heal
            float f = sq(1 - r / R0) * sat(coast * 4), jig = .7f + .7f * rand1(k);
            t->vx += (dx / r * 9 + px * .20f) * f * jig, t->vy += (dy / r * 9 + py * .20f) * f * jig;
        }
        float hx = t->hx - t->x, hy = t->hy - t->y, soft = .011f + .010f * rand1(k + 7);
        t->vx = (t->vx + hx * soft - hy * soft * .32f) * .895f, t->vy = (t->vy + hy * soft + hx * soft * .32f) * .895f;
        t->x += t->vx, t->y += t->vy;
        float m = fabsf(t->vx) + fabsf(t->vy);
        if (m < .09f && fabsf(hx) + fabsf(hy) < 3)
            t->x = t->hx, t->y = t->hy, t->vx = t->vy = 0;
        else
            busy = fmaxf(busy, m);
    }
    alive |= busy > .06f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, r = hypotf(x - mx, y - my) / PH, glow = expf(-r * 4.2f), v = y / PH, ax = fabsf(remainderf(x - PW * .5f, 84)), ay = fabsf(remainderf(y - PH * .5f, 84));
            bool dot = ax < CW * .5f && ay < CH * .5f; // the default canvas grid, warped by light
            float R = .020f + .025f * v + glow * .05f, G = .026f + .018f * v + glow * .09f, B = .058f + .055f * v + glow * .16f;
            cell(i, j, dot ? '+' : glow > .22f ? shade(glow * .22f, grain[k]) : ' ', R + dot * .16f + dot * glow * .5f, G + dot * .20f + dot * glow * .6f, B + dot * .30f + dot * glow * .6f);
        }
    for (int pass = 0; pass < 2; pass++) // walls first, faces on top
        for (int k = 0; k < types; k++) {
            typeof(type0) t = type0 + k;
            if ((t->face == 1) == pass)
                continue;
            int i = (int)floorf(t->x / CW), j = (int)floorf(t->y / CH);
            if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
                continue;
            float away = sat(hypotf(t->x - t->hx, t->y - t->hy) / 160), sp0 = hypotf(t->vx, t->vy), near = expf(-hypotf(t->x - mx, t->y - my) / PH * 4.5f), u = t->hx / PW, v = sat((t->hy / PH - .26f) / .5f);
            // teal to violet to coral across the word
            float R = .20f + .85f * step3(.25f, .85f, u) + .10f * v, G = .92f - .62f * step3(.10f, .62f, u) + .22f * step3(.70f, 1, u), B = .86f + .14f * sinf(u * 3.1f) - .48f * step3(.60f, .95f, u);
            float l = (t->face == 1 ? t->shade0 * .62f : t->face == 2 ? 1.25f : t->face == 3 ? 1.2f : 1.02f - .22f * v) + near * .45f, w = t->face == 2 ? .30f : 0;
            float hot = sat(sp0 / 16);
            R = mixf(R * l + w, 1.1f, hot * .75f), G = mixf(G * l + w, .82f, hot * .6f), B = mixf(B * l + w, .45f, hot * .6f);
            cell(i, j, sp0 > 5 ? slope_glyph(t->vx, t->vy) : t->face == 1 ? (away > .05f ? t->ch : '/') : t->face == 2 && away < .02f ? '=' : t->ch, R, G, B);
        }
}
