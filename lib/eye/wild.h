// Second set of character-cell scenes. Included by ascii.h, same rules: draw the
// whole grid with cell(), move only through `coast`/`flow`, set `alive` to settle.
static Point shift2(Point a, float u, float v) { return P(a.x + u, a.y + v); }
static float mixf(float a, float b, float t) { return a + (b - a) * t; }

// ---- blackhole: exact light paths round a Schwarzschild hole. The path only
// depends on the impact parameter, so it is integrated once into a table.
#define HB 1500
#define HP 480
#define HSTEP .02f
static float (*path)[HP], bent[HB];
static const float hb_max = 48;
static void geodesics(void) {
    path = malloc(sizeof(float) * HB * HP);
    if (!path)
        exit(1);
    for (int k = 0; k < HB; k++) {
        float u = 0, w = 1 / fmaxf((k + .5f) * hb_max / HB, 1e-3f);
        bent[k] = -1;
        bool done = false;
        for (int s = 0; s < HP; s++) {
            path[k][s] = done ? -1 : u; // 1/r, or -1 once swallowed or gone
            for (int q = 0; q < 8 && !done; q++) {
                float h = HSTEP / 8, um = u + w * h * .5f, wm = w + (3 * u * u - u) * h * .5f;
                u += wm * h, w += (3 * um * um - um) * h;
                if (u > .5f)
                    done = true;
                else if (u < 0)
                    done = true, bent[k] = s * HSTEP + q * h;
            }
        }
    }
}
static void blackhole(bool first) {
    if (first && !path)
        geodesics();
    float u = wake(3).x / W - .5f, v = wake(3).y / H - .5f;
    float elev = .20f + 1.15f * v, roll = -.10f + .42f * u, ce = cosf(elev), se = sinf(elev), cr = cosf(roll), sr = sinf(roll);
    float unit = fminf(PH / 38.f, PW / 66.f), ox = PW * (.5f - .10f * u), oy = PH * (.5f - .08f * v), turn0 = u * 2.4f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float px = ((i + .5f) * CW - ox) / unit, py = (oy - (j + .5f) * CH) / unit;
            float x = px * cr - py * sr, y = px * sr + py * cr, b = sqrtf(x * x + y * y) + 1e-4f, ex = x / b, ey = y / b;
            int kb = MIN(HB - 1, (int)(b * HB / hb_max));
            // n points at the camera, e across the screen; the disk normal is +y
            float nN = se, eN = ey * ce, phi = atan2f(-nN, eN);
            if (phi < 0)
                phi += tau * .5f;
            float R = 0, G = 0, B = 0, d = 0, clear = 1;
            for (int image = 0; image < 3 && clear > .05f; image++, phi += tau * .5f) {
                int s = (int)(phi / HSTEP);
                if (s >= HP - 1)
                    break;
                float q0 = path[kb][s], q1 = path[kb][s + 1];
                if (q0 <= 0 || q1 <= 0)
                    continue;
                float r = 1 / mixf(q0, q1, phi / HSTEP - s);
                if (r < 5.4f || r > 25)
                    continue;
                float cp = cosf(phi), sp = sinf(phi);
                float X = sp * ex, Z = cp * ce - sp * ey * se, ang = atan2f(Z, X) + turn0;
                float shift = sqrtf(1 - 3 / r) / (1 + b * ce * ex * powf(r, -1.5f)); // Doppler and gravity
                float ring = floorf(r * 1.9f), wr = 26 * powf(r, -1.5f);
                float a0 = (ang + flow * wr * 2.2f) / tau;
                a0 -= floorf(a0);
                float seam = fminf(1, fminf(a0, 1 - a0) * 14);
                float streak = mixf(.5f, noise(a0 * (6 + .9f * r), ring * 7.3f), seam);
                float fine = mixf(.5f, noise(a0 * 34, ring * 3.1f + r), seam);
                float flux = sat((r - 5.4f) * 1.1f) * powf(9 / (r + 2.2f), 1.55f) * sat((25 - r) * .16f);
                float l = flux * (.30f + 1.0f * streak + .45f * fine) * powf(shift, 1.75f) * (image ? .95f : 1) * 1.35f;
                float hot = sat(l * .55f + (shift - .85f) * .7f), o = clear * sat(l * 2.4f);
                R += clear * l * 1.25f, G += clear * l * mixf(.44f, .92f, hot), B += clear * l * mixf(.13f, .84f, hot);
                d += clear * l * .82f;
                clear -= o * .93f;
            }
            char ch = 0;
            float halo0 = b > 5.1f ? expf(-(b - 5.2f) * .55f) : 0, ring = expf(-sq((b - 5.28f) * 3.6f));
            R += ring * .85f * clear + halo0 * .10f, G += ring * .62f * clear + halo0 * .05f, B += ring * .40f * clear + halo0 * .03f;
            d += ring * .7f * clear + halo0 * .10f;
            if (clear > .5f && bent[kb] > 0 && d < .20f) {
                float out = bent[kb] - b / 30, cp = cosf(out), sp = sinf(out); // bending plus field of view
                float X = sp * ex, Y = cp * se + sp * ey * ce, Z = cp * ce - sp * ey * se;
                float lon = atan2f(X, -Z) + turn0 * .3f, lat = asinf(fmaxf(-1, fminf(1, Y)));
                float star = lattice((int)floorf(lon * 118) + 900, (int)floorf(lat * 78) + 400);
                float dust = step3(.42f, .85f, fbm(lon * 2.2f + 9, lat * 3.4f + 5));
                R += dust * .20f + .015f, G += dust * .13f + .018f, B += dust * .36f + .045f, d += dust * .30f;
                if (star > .955f) {
                    float a = sq(sq((star - .955f) / .045f)) * .8f + .25f;
                    ch = a > .75f ? '*' : a > .42f ? '+' : '.', R += a * .85f, G += a * .9f, B += a;
                }
            }
            cell(i, j, ch ? ch : shade(d, grain[k]), R, G, B);
        }
}

// ---- whale: a humpback on a spine that follows the light you carry.
#define WN 60
static Point spine0[WN];
static float whale_v, whale_t, whale_a;
static float girth(float t) {
    static const float r[] = {.012f, .050f, .070f, .083f, .092f, .096f, .094f, .087f, .076f, .062f, .048f, .036f, .026f, .019f, .015f, .013f, .012f};
    if (t < .0625f)
        return .050f * sqrtf(sat(t / .0625f)); // round snout
    float x = sat(t) * 15.99f;
    int i = x;
    return mixf(r[i], r[i + 1], x - i);
}
static void splat(float x, float y, float z, float r, float g, float b, float d) {
    int i = (int)floorf(x / CW), j = (int)floorf(y / CH);
    if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH || field[0][j * GW + i] >= z)
        return;
    int k = j * GW + i;
    field[0][k] = z, field[1][k] = r, field[2][k] = g, field[3][k] = b, field[4][k] = d;
}
static void whale(bool first) {
    float L = fminf(PH * 1.16f, PW * .64f), gap = L / (WN - 1);
    if (first) {
        whale_a = -.16f;
        for (int k = 0; k < WN; k++)
            spine0[k] = P(mx - PW * .035f - k * gap * .985f, fminf(my + PH * .10f, PH * .62f) + PH * .05f * sinf(k * .075f));
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++)
                field[5][k] = fbm(i * CW / 190.f, j * CH / 190.f);
    }
    // Steer the head; a whale cannot pivot, so the turn rate is limited.
    float dx = mx - spine0[0].x, dy = my - spine0[0].y, far = hypotf(dx, dy), rest = L * .13f;
    float want = far > rest ? fminf((far - rest) * .055f, L * .021f) : 0;
    whale_v += (want - whale_v) * .09f;
    if (whale_v < .12f && want < .12f)
        whale_v = 0;
    alive |= whale_v > 0;
    float turnby = atan2f(dy, dx) - whale_a;
    turnby = atan2f(sinf(turnby), cosf(turnby));
    float most = whale_v / (L * .115f); // tighter than `rest`, or it could circle for ever
    whale_a += fmaxf(-most, fminf(most, turnby * .16f));
    whale_t += whale_v / L * 11;
    spine0[0] = P(spine0[0].x + cosf(whale_a) * whale_v, spine0[0].y + sinf(whale_a) * whale_v);
    for (int k = 1; k < WN; k++) {
        float ax = spine0[k].x - spine0[k - 1].x, ay = spine0[k].y - spine0[k - 1].y, l = gap / fmaxf(hypotf(ax, ay), 1e-3f);
        if (k > 1 && whale_v > 0) // a stiff back: ease towards the line of the last joint
            ax = ax * l + .13f * (spine0[k - 1].x - spine0[k - 2].x), ay = ay * l + .13f * (spine0[k - 1].y - spine0[k - 2].y), l = gap / fmaxf(hypotf(ax, ay), 1e-3f);
        spine0[k] = P(spine0[k - 1].x + ax * l, spine0[k - 1].y + ay * l);
    }
    for (int k = 0; k < GW * GH; k++)
        field[0][k] = -1e9f;
    const int rings = 620;
    float beat = .25f + sat(whale_v / (L * .012f)) * .75f;
    for (int q = 0; q <= rings; q++) {
        float t = q / (float)rings, f = t * (WN - 1.001f);
        int n = f;
        f -= n;
        int a = MAX(0, n - 2), b = MIN(WN - 1, n + 3);
        float tx = spine0[a].x - spine0[b].x, ty = spine0[a].y - spine0[b].y, l = 1 / fmaxf(hypotf(tx, ty), 1e-3f);
        tx *= l, ty *= l;
        // Seen a little from below, and rolling to show its belly in a turn.
        float c0 = .86f * tanhf(tx * 2.6f), s0 = -sqrtf(1 - c0 * c0);
        V3 T = {tx, ty, 0}, U = {ty * c0, -tx * c0, s0}, N = {T.y * U.z, -T.x * U.z, T.x * U.y - T.y * U.x};
        float swing = L * .050f * t * t * sinf(whale_t - t * 4.4f) * beat;
        float cx0 = mixf(spine0[n].x, spine0[n + 1].x, f) + U.x * swing, cy0 = mixf(spine0[n].y, spine0[n + 1].y, f) + U.y * swing, cz = U.z * swing;
        float r = girth(t) * L;
        for (int s = 0; s < 88; s++) {
            float w = s * tau / 88, cu = cosf(w), su = sinf(w), jaw = t < .42f && cu < 0 ? 1.10f : 1;
            V3 m = {U.x * cu + N.x * su, U.y * cu + N.y * su, U.z * cu + N.z * su};
            if (m.z < -.15f)
                continue;
            float x = cx0 + m.x * r * jaw, y = cy0 + m.y * r * jaw, z = cz + m.z * r * jaw;
            float near = expf(-(sq(x - mx) + sq(y - my)) / sq(PH * .26f)), g = hypotf(mx - x, my - y) + 1;
            float lit = .34f + .74f * sat(-m.y * .70f + m.z * .42f) + near * (.35f + .9f * sat((m.x * (mx - x) + m.y * (my - y)) / g * .7f + m.z * .6f));
            float pale = step3(-.18f, -.42f, cu) * step3(.74f, .60f, t), groove = t < .50f && t > .03f && cu < -.22f ? 1 - .62f * step3(.50f, .40f, t) * (.5f - .5f * cosf(w * 26)) : 1;
            float mouth = expf(-sq((cu + .16f + t * .5f) / .055f)) * step3(.20f, .16f, t);
            float mottled = .80f + .4f * noise(t * 34, w * 4);
            float e = expf(-(sq((t - .175f) * 70) + sq((cu + .06f) * 11))), socket = expf(-(sq((t - .175f) * 38) + sq((cu + .06f) * 6)));
            lit *= mixf(mottled, groove, pale) * (1 - .75f * mouth) * (1 - .8f * socket);
            splat(x, y, z, lit * mixf(.36f, 1.02f, pale) + e, lit * mixf(.62f, 1.14f, pale) + e, lit * mixf(.92f, 1.18f, pale) + e * .8f, lit * mixf(.78f, 1.05f, pale) + .05f + e);
        }
        if (t > .24f && t < .335f) // long white-edged flippers
            for (int side = -1; side <= 1; side += 2)
                for (int s = 0; s < 80; s++) {
                    float o = s / 79.f, chord = (t - .24f) / .095f, taper = 1 - .72f * o * o;
                    float back = (.13f * o + (chord - .5f) * .095f * taper + .0f) * L, out = r * .75f + o * .245f * L, droop = -(.05f + .13f * o + .055f * sinf(whale_t * .5f + 1) * o) * L;
                    float off = (chord - .5f) * .095f * L;
                    V3 p = {cx0 + T.x * (off - back) + N.x * out * side + U.x * droop, cy0 + T.y * (off - back) + N.y * out * side + U.y * droop, cz + N.z * out * side + U.z * droop};
                    float near = expf(-(sq(p.x - mx) + sq(p.y - my)) / sq(PH * .26f)), edge = chord < .16f || o > .95f ? 1 : 0;
                    float lit = (p.z > 0 ? .62f : .30f) + .55f * near + .22f * edge;
                    splat(p.x, p.y, p.z + 2, lit * .55f, lit * .78f, lit * .98f, lit * .85f);
                }
        if (t > .60f && t < .69f) { // small dorsal
            float o = (t - .60f) / .09f, tall = .036f * L * powf(o, .7f) * step3(1, .72f, o);
            for (int s = 0; s < 10; s++)
                splat(cx0 + U.x * (r + tall * s / 9), cy0 + U.y * (r + tall * s / 9), cz + U.z * r + 3, .17f, .28f, .42f, .42f);
        }
        if (t > .90f) // flukes
            for (int s = -110; s <= 110; s++) {
                float o = s / 110.f, a0 = fabsf(o), c = (t - .90f) / .10f, lead = .115f * a0 * a0 + .02f * a0, wide = .085f * (1 - a0 * .86f) * (1 - .30f * expf(-sq(a0 * 9)));
                float back = (lead + c * wide) * L, out = o * .165f * L, lift = L * .035f * a0 * sinf(whale_t - 5.2f) * beat;
                float along0 = (t - .90f) * L;
                V3 p = {cx0 + T.x * (along0 - back) + N.x * out + U.x * lift, cy0 + T.y * (along0 - back) + N.y * out + U.y * lift, cz + N.z * out + U.z * lift};
                float near = expf(-(sq(p.x - mx) + sq(p.y - my)) / sq(PH * .26f)), lit = .58f + .5f * near + (c > .86f ? .30f : 0);
                splat(p.x, p.y, p.z + 1, lit * .42f, lit * .66f, lit * .90f, lit * .92f);
            }
    }
    float sway = wake(9).x / W * .5f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], r = hypotf(x - mx, y - my) / PH;
            float slant = (x / PH - .9f - sway * .3f) / (1.15f + v * .8f);
            float ray = sq(noise(slant * 9 + 20 + sway, .5f + flow * .15f)) * powf(1 - v, 1.5f);
            float murk = field[5][k], orb = expf(-r * r * 26), core = expf(-r * r * 2600);
            float R = .010f + ray * .10f + orb * .10f + core, G = .050f + .14f * (1 - v) + ray * .58f + orb * (.24f + .3f * murk) + core, B = .120f + .26f * (1 - v) + ray * .70f + orb * (.27f + .3f * murk) + core * .8f;
            float d = .08f + .16f * (1 - v) + ray * .60f + orb * .36f + core + (murk - .5f) * .10f;
            char ch = 0;
            if (g > .990f) {
                float a = .18f + .5f * rand1(k + 5) * (1 - v * .6f) + orb * .6f;
                ch = a > .55f ? 'o' : '.', R += a * .5f, G += a * .8f, B += a;
            }
            if (field[0][k] > -1e8f) {
                float haze = .10f;
                R = mixf(field[1][k], .02f, haze), G = mixf(field[2][k], .16f, haze) + ray * .10f, B = mixf(field[3][k], .28f, haze) + ray * .12f;
                d = field[4][k], ch = 0;
            }
            for (int q = 0; q < 1 && r < .16f; q++) { // krill crowding the light
                float s = lattice(i * 3 + (int)(flow * 6 + g * 3), j * 5);
                if (s > .90f - orb * .10f && r > .012f)
                    ch = s > .97f ? '*' : '\'', R += orb * .9f, G += orb * .75f, B += orb * .45f;
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
}

// ---- wheat: gusts travel through the field as a damped wave from the pointer.
static void wheat(bool first) {
    float *lean = field[0], *rate = field[1];
    const int hz = (int)(GH * .40f);
    if (first)
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                field[2][k] = step3(.42f, .80f, fbm(i * CW / 520.f + 2, j * CH / 105.f + 8));
                lean[k] = 0;
            }
    float vx = (mx - lx) / CW, vy = (my - ly) / CH, push = fmaxf(-3.2f, fminf(3.2f, vx + .5f * (vx > 0 ? 1 : -1) * fabsf(vy)));
    float peak = 0;
    for (int half = 0; half < 2; half++) {
        for (int j = hz - 1, k = j * GW; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float l = lean[k - (i > 0)], r = lean[k + (i < GW - 1)], u = lean[k - (j > hz - 1) * GW], d = lean[k + (j < GH - 1) * GW];
                float dx = ((i + .5f) * CW - mx) / (PH * .20f), dy = ((j + .5f) * CH - fmaxf(my, hz * CH + 30)) / (PH * .13f), w = dx * dx + dy * dy;
                float f = w < 5 ? push * .085f * expf(-w) : 0;
                rate[k] = (rate[k] + f + .21f * (l + r + (u + d) * .5f - 3 * lean[k]) - .007f * lean[k]) * .983f;
                peak = fmaxf(peak, fabsf(rate[k]) + .1f * fabsf(lean[k]));
            }
        for (int k = (hz - 1) * GW; k < GW * GH; k++)
            lean[k] = fmaxf(-1.6f, fminf(1.6f, lean[k] + rate[k]));
    }
    alive |= peak > .004f;
    if (!alive)
        memset(rate, 0, (size_t)GW * GH * 4);
    float sx = PW * .69f, sy = hz * CH - PH * .055f, par = (mx / PW - .5f) * 3;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / (hz * CH), r = hypotf(x - sx, (y - sy) * 1.1f) / PH, g = grain[k];
            float glow = expf(-r * 3.0f), disc = step3(.066f, .058f, r), cl = field[2][k], under = cl * (.18f + .95f * expf(-r * 2.1f));
            float R = .19f + .50f * v * v + glow * .75f + under * .62f + disc, G = .12f + .19f * v * v + glow * .36f + under * .24f + disc * .45f, B = .34f + .08f * v - glow * .06f + under * .24f + disc * .20f;
            float d = .15f + .28f * v * v + glow * .52f + under * .40f + disc;
            char ch = 0;
            R = mixf(R, 1, disc), G = mixf(G, .76f, disc), B = mixf(B, .36f, disc);
            float hill = hz - 1.6f - 3.2f * noise(i * .035f + 3, 1) - 1.2f * noise(i * .16f, 5);
            if (j > hill) {
                float e = j - hill < 1 ? glow : 0;
                R = .14f + .34f * glow + e * .3f, G = .08f + .13f * glow + e * .1f, B = .16f + .03f * glow, d = .30f + .2f * glow, ch = e > .3f ? '^' : 0;
            }
            // a lone oak on the rise
            float tx = (i - GW * .255f - par * .4f) * CW / (PH * .001f) / 1000, ty = (hz * CH - y) / PH;
            float crown = hypotf(tx / 1.35f, (ty - .185f) * 1.12f) + .035f * (noise(i * .45f, j * .7f) - .5f) + .018f * (noise(i * 1.1f, j * 1.3f) - .5f);
            bool trunk = fabsf(tx + .012f * sinf(ty * 30)) < .0085f + .012f * sq(sat(1 - ty * 12)) && ty < .15f && ty > -.01f;
            if (crown < .098f || trunk) {
                float e = sat((tx + .05f) * 5) * sat((crown - .070f) * 34) * !trunk;
                R = .055f + e * .55f, G = .040f + e * .24f, B = .065f + e * .06f, d = .40f + .4f * g + e * .2f, ch = trunk ? '|' : 0;
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    // stalks, far to near, each a leaning stroke with a heavy ear
    uint32_t id = 0;
    for (float y = hz; y < GH + 22; y += .50f + (y - hz) * .072f) {
        float near = (y - hz) / (GH - hz), tall = 1.6f + 15.5f * powf(near, 1.12f), pitch = 1.05f + 2.1f * near;
        for (float x = -rand1((uint32_t)(y * 97)) * pitch - 14 * near; x < GW + 14 * near; x += pitch) {
            uint32_t q = ++id * 2654435761u;
            float a = rand1(q), b = rand1(q + 1), h = tall * (.78f + .42f * a), x0 = x + (b - .5f) * pitch;
            float bend = sample(lean, x0, fminf(y - h * .4f, GH - 1)), still0 = (rand1(q + 2) - .42f) * .42f;
            float l = bend + still0, down = 1 / sqrtf(1 + l * l * .8f);
            float sun = expf(-fabsf(x0 * CW - sx) / (PW * .30f)), fog = expf(-near * 4.2f), patch = noise(x0 * .045f + 9 * (1 - near), y * .13f), tone = .62f + .5f * a;
            int n = (int)(h * down) + 1, ear = MAX(1, (int)(n * .26f));
            float xp = x0;
            for (int s = 0; s <= n; s++) {
                float t = s / (float)n, xs = x0 + l * h * .74f * powf(t, 1.7f) * 1.5f;
                int i = (int)floorf(xs), j = (int)(y - s);
                float slope = xs - xp;
                xp = xs;
                if ((unsigned)i >= (unsigned)GW || j >= GH || j < 0)
                    continue;
                bool top = s > n - ear;
                float c0 = tone * (.16f + .84f * t * t) * (.60f + .55f * sun) + (top ? .22f + .25f * sun : 0) ;
                c0 *= 1 + fmaxf(-.55f, fminf(.95f, bend * 1.15f)) * (.35f + .65f * t); // gusts flash and darken
                c0 = fminf(c0, 1.02f) * (.72f + .5f * patch);
                float R = c0 * 1.45f, G = c0 * .86f, B = c0 * .22f;
                R = mixf(R, .74f * (.45f + .7f * sun), fog * .8f), G = mixf(G, .38f * (.5f + .7f * sun), fog * .8f), B = mixf(B, .20f, fog * .8f);
                char ch = top ? (near < .09f ? '*' : near < .20f ? '%' : s == n ? '"' : (s & 1) ? '%' : '8') : slope > .95f ? '~' : slope > .30f ? '/' : slope < -.95f ? '~' : slope < -.30f ? '\\' : '|';
                if (near < .06f)
                    ch = l > .35f ? '/' : l < -.35f ? '\\' : ';';
                cell(i, j, ch, R, G, B);
            }
        }
    }
}

// ---- forest: your pointer is a lantern hanging between rows of pines.
#define FL 6
static float *trees[FL];
static int FW;
static void plant(void) {
    FW = GW + GW / 3 + 40;
    for (int q = 0; q < FL; q++) {
        free(trees[q]);
        float *m = trees[q] = calloc((size_t)FW * GH, 4), near = (q + 1) / (float)FL;
        if (!m)
            exit(1);
        float ground0 = GH * (.66f + .062f * q);
        float pitch = (8 + 40 * near * near) * (q > 3 ? 1.7f : 1);
        for (float x = -4; x < FW + 8; x += pitch * (.55f + .95f * rand1((uint32_t)(x * 13) + q * 71))) {
            uint32_t s = (uint32_t)(x * 31) + q * 977 + 5;
            float wide = .32f + 3.5f * near * near * (.7f + .6f * rand1(s)), top = q > 3 ? -20 : GH * (.02f + .40f * rand1(s + 1) + .10f * (1 - near));
            float tilt = (rand1(s + 2) - .5f) * .05f, reach = 3.0f + 11.5f * near, foot = ground0 + 3 * noise(x * .05f, q);
            for (int j = MAX(0, (int)top); j < GH && j < foot + 2; j++) {
                float down = (j - top) / (foot - top), c0 = x + tilt * (foot - j), w = wide * (.55f + .5f * down) + (j > foot - 3 ? (j - foot + 3) * .5f * near : 0);
                float bough = 0;
                if (down < .80f && q < 4) { // tiers of drooping needles
                    float tier = j * (.42f - .035f * q) + rand1(s + 3) * 3, z = tier - floorf(tier);
                    bough = reach * (.12f + .88f * down) * (.30f + .70f * z) * (.62f + .55f * lattice(j, (int)s & 1023)) * step3(.82f, .55f, down);
                }
                for (int i = MAX(0, (int)(c0 - bough - w - 1)); i <= MIN(FW - 1, (int)(c0 + bough + w + 1)); i++) {
                    float o = fabsf(i + .5f - c0);
                    float *a = m + j * FW + i;
                    if (o < w + .35f)
                        *a = 1 + sat((i + .5f - c0) / (w + .4f) * .5f + .5f) * .98f; // 1..2 bark, by side
                    else if (o < bough && *a < 1)
                        *a = fmaxf(*a, .30f + .65f * lattice(i * 3, j * 7 + q));
                }
            }
        }
        for (int i = 0; i < FW; i++) { // undergrowth
            float h = ground0 + 3 * noise(i * .05f, q) - (1.5f + 5 * near) * sq(noise(i * (.42f - .25f * near), q * 9 + 3)) - (1 + 3 * near) * lattice(i, q) * .7f;
            for (int j = MAX(0, (int)h); j < GH; j++)
                if (m[j * FW + i] < 1 || j > ground0 + 1)
                    m[j * FW + i] = -(.25f + .7f * lattice(i, j + q * 100)) * (j < h + 2 ? 1.3f : .8f);
        }
    }
}
static void forest(bool first) {
    if (first)
        plant();
    float gx1 = wake(1).x * S, gy1 = wake(1).y * S, u = wake(4).x / W - .5f, vv = wake(4).y / H - .5f, breathe = .94f + .06f * sinf(flow * 21);
    int off[FL], lift[FL];
    for (int q = 0; q < FL; q++)
        off[q] = 20 + GW / 6 + (int)roundf(u * GW * (.018f + .042f * q * (1 + .25f * q) * .5f)), lift[q] = (int)roundf(vv * q * 1.3f);
    const int hang = 3; // the lantern swings between rows 3 and 4
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, dx = (gx1 - x) / PH, dy = (gy1 - y) / PH, r = hypotf(dx, dy), g = grain[k];
            float glow = expf(-r * 5.0f) * breathe, wide = expf(-r * 2.0f) * breathe, v = y / PH;
            int q = FL - 1;
            float m = 0;
            for (; q >= 0; q--) {
                int a = i + off[q], b = j + lift[q];
                if ((unsigned)a < (unsigned)FW && b < GH && (m = trees[q][MAX(0, b) * FW + a]) != 0)
                    break;
            }
            float mist = .30f + .7f * noise(i * .035f + u * 2 + 5, j * .09f), moon = expf(-(sq((x / PH - .52f) * 1.5f) + sq((v - .10f) * 2.0f)) * 2.2f);
            float R = .060f + .30f * moon, G = .130f + .52f * moon * mist + .16f * v * mist, B = .200f + .58f * moon * mist + .19f * v * mist, d = .20f + .42f * moon + .22f * mist * v;
            char ch = 0;
            if (q >= 0) {
                float depth = q / (FL - 1.f), dark = 1 - depth;
                R = .022f + .080f * dark * dark, G = .040f + .245f * dark * dark, B = .058f + .300f * dark * dark, d = .14f + .30f * dark;
                float fall = q == hang ? 1 : q == hang - 1 ? .72f : q == hang - 2 ? .40f : q < hang ? .20f : 0;
                float hit = (glow * 1.55f + wide * .42f) * fall;
                if (m >= 1) {
                    float side = (m - 1) * 2 - 1, face = sat(.40f + side * (dx > 0 ? 1 : -1) * sat(fabsf(dx) * 14) * .75f), bark = .55f + .75f * lattice(i + off[q], (j + lift[q]) / 2 + q * 50);
                    if (q > hang) // near trunks stay black with a burning edge
                        hit = glow * .85f * step3(.55f, 1, side * (dx > 0 ? 1 : -1));
                    else
                        hit *= .25f + face * 1.05f;
                    hit *= bark;
                    ch = g > .72f ? '!' : g > .22f ? '|' : g > .10f ? '(' : ':';
                    d = .3f;
                } else {
                    float leaf = fabsf(m);
                    hit *= .30f + .95f * leaf;
                    if (q > hang)
                        hit = m < 0 ? glow * .16f * leaf : 0;
                    ch = m < 0 ? (leaf > .80f ? '"' : leaf > .60f ? 'v' : leaf > .42f ? ',' : 0) : leaf > .75f ? '%' : leaf > .55f ? '^' : leaf > .42f ? '*' : ':';
                    if (q > hang + 1 && hit < .02f && leaf < .7f)
                        ch = 0;
                }
                R += hit * 1.10f, G += hit * .66f, B += hit * .20f, d += hit;
            }
            float veil = (q < hang ? .34f : .10f) * wide * wide * mist * 1.5f + glow * glow * (q <= hang ? .34f : .05f);
            R += veil * 1.0f, G += veil * .60f, B += veil * .22f, d += veil * .8f;
            if (q <= hang || r < .02f) { // the flame and its cage
                float core = expf(-r * r * 5200);
                R += core * 1.5f, G += core * 1.25f, B += core * .7f;
                if (r < .030f && q <= hang)
                    ch = r < .012f ? '@' : r < .021f ? 'O' : fabsf(dx) < fabsf(dy) ? '=' : '|', R += .35f, G += .22f, B += .06f;
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    // eyes in the dark that shut when the light comes close
    for (int n = 0; n < 9; n++) {
        int i = GW * (.05f + .90f * rand1(n * 17 + 3)) - off[2] + off[0], j = GH * (.56f + .17f * rand1(n * 29 + 8));
        float r = hypotf((i + .5f) * CW - gx1, (j + .5f) * CH - gy1) / PH, a = step3(.27f, .42f, r) * step3(1.15f, .60f, r);
        if (a < .1f || i < 1 || i > GW - 4 || j >= GH)
            continue;
        int look0 = gx1 > i * CW;
        cell(i, j, look0 ? '.' : 'o', a * .95f, a * .85f, a * .25f), cell(i + 2, j, look0 ? 'o' : '.', a * .95f, a * .85f, a * .25f);
    }
    for (int n = 0; n < 34; n++) { // moths trailing the lantern
        Point p = wake(1 + n % 18);
        float a = rand1(n) * tau + flow * (3 + 5 * rand1(n + 50)) * (n & 1 ? 1 : -1), r = PH * (.035f + .13f * rand1(n + 90));
        int i = (p.x * S + cosf(a) * r * 1.3f) / CW, j = (p.y * S + sinf(a * 1.3f + n) * r * .8f) / CH;
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
            cell(i, j, "*'`+"[n & 3], 1, .82f, .42f);
    }
}

// ---- swarm: starlings at dusk, a folding sheet of birds that hunts the pointer.
#define SN 4200
#define SR 52
static Point ribbon[SR];
static float fvx, fvy, burst;
static struct {
    V3 p, v;
} bird[SN];
static void swarm(bool first) {
    const float ax = PW / (float)PH, gap = .0225f;
    float gx1 = mx / PH, gy1 = fminf(my / PH, .66f);
    if (first)
        for (int k = 0; k < SR; k++)
            ribbon[k] = P(gx1 - k * gap * .97f, gy1 + .075f * sinf(k * .16f));
    float dx = gx1 - ribbon[0].x, dy = gy1 - ribbon[0].y, r0 = hypotf(dx, dy);
    if (r0 > .035f || hypotf(fvx, fvy) > .0011f) {
        fvx = (fvx + dx * .010f) * .935f - dy * .0022f, fvy = (fvy + dy * .010f) * .935f + dx * .0022f;
        ribbon[0] = shift2(ribbon[0], fvx, fvy);
        for (int k = 1; k < SR; k++) {
            float x = ribbon[k].x - ribbon[k - 1].x, y = ribbon[k].y - ribbon[k - 1].y, l = gap / fmaxf(hypotf(x, y), 1e-5f);
            ribbon[k] = P(ribbon[k - 1].x + x * l, ribbon[k - 1].y + y * l);
        }
        alive = true;
    } else
        fvx = fvy = 0;
    static float beat;
    beat += .10f * coast + 1.6f * hypotf(fvx, fvy);
    burst = fmaxf(burst * .955f, sat(hypotf(mx - lx, my - ly) / PH * 9 - .25f));
    if (burst < .01f)
        burst = 0;
    alive |= burst > 0;
    for (int n = 0; n < SN; n++) {
        float t = powf(rand1(n * 3 + 1), .85f), f = t * (SR - 1.01f), a = rand1(n * 3 + 2) * 2 - 1, b = rand1(n * 3 + 40000) * 2 - 1;
        int k = f;
        Point c0 = lerp(ribbon[k], ribbon[k + 1], f - k);
        int k0 = MAX(0, k - 3), k1 = MIN(SR - 1, k + 4);
        float tx = ribbon[k0].x - ribbon[k1].x, ty = ribbon[k0].y - ribbon[k1].y, l = 1 / fmaxf(hypotf(tx, ty), 1e-4f);
        tx *= l, ty *= l;
        // a thin sheet, twisted along its length, swelling and pinching as it flies
        float swell = (.022f + .125f * powf(sinf(3.1416f * powf(t, .72f)), 1.3f)) * (.45f + 1.15f * noise(t * 3.6f - beat * .5f + 30, beat * .23f));
        float fold = t * 4.6f - beat * .62f + .9f * sinf(t * 7 + beat * .4f), u = a * fabsf(a) * .35f + a * .75f;
        float side = swell * (u * cosf(fold) + b * .22f), deep = swell * (u * sinf(fold) + b * .2f);
        float lag = .045f * sinf(a * 3 + beat * .5f + t * 9) + .03f * b;
        float wild = 1 + burst * 1.7f * (.4f + rand1(n + 7)), jig = .010f + .05f * burst;
        side = side * wild + jig * (rand1(n + 11) - .5f) * 2, lag = lag * wild + jig * (rand1(n + 12) - .5f) * 2;
        V3 p = {c0.x + tx * lag - ty * side, c0.y + ty * lag + tx * side, deep * wild};
        bird[n].v = (V3){tx - ty * .5f * sinf(fold), ty + tx * .5f * sinf(fold), 0};
        bird[n].p = p;
    }
    float *den = field[0], *who = field[1];
    memset(den, 0, (size_t)GW * GH * 4);
    for (int n = 0; n < SN; n++) {
        float f = 1 / (1 - bird[n].p.z * 1.4f);
        int i = ((bird[n].p.x - ax * .5f) * f + ax * .5f) * PH / CW, j = ((bird[n].p.y - .4f) * f + .4f) * PH / CH;
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
            den[j * GW + i] += f, who[j * GW + i] = n;
    }
    const float shore = .80f;
    float sx = PW * .34f, sy = PH * (shore - .055f);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k];
            bool lake = v > shore;
            float mirror = lake ? 2 * shore - v : v, ripple = lake ? (noise(i * .09f, j * 1.7f + flow * 1.2f) - .5f) * (v - shore) * 5 : 0;
            float t = sat(mirror / shore), r = hypotf(x - sx + ripple * PH * .5f, (mirror * PH - sy) * 1.25f) / PH, glow = expf(-r * 2.7f);
            float cl = step3(.46f, .78f, fbm(x / PH * 1.6f + 3, mirror * 7.5f)), rim = cl * (.25f + glow);
            float R = .24f + .74f * t * t + glow * .42f + rim * .36f, G = .18f + .34f * t * t + glow * .30f + rim * .12f, B = .46f + .16f * t - .26f * t * t + rim * .14f;
            float d = .38f + .34f * t * t + glow * .30f + rim * .15f, disc = step3(.052f, .046f, r);
            float hot = fmaxf(disc, sat(glow * 1.5f - .75f));
            R = mixf(R, 1, hot), G = mixf(fminf(G, .62f), .74f, hot), B = mixf(B, .34f, hot), d += disc * .4f;
            char ch = 0;
            if (lake) {
                float w = noise(i * .13f, j * 1.3f - flow * 1.6f);
                R *= .50f + .36f * w, G *= .50f + .36f * w, B *= .62f + .36f * w, d *= .95f;
                ch = w > .60f ? '~' : w > .42f ? '-' : 0;
            }
            float land = shore - .012f - .030f * noise(x / PH * 4, 2) - .014f * noise(x / PH * 21, 7) - (noise(x / PH * 2.2f, 11) > .55f ? .020f * lattice(i, 3) : 0);
            if (v > land && v < 2 * shore - land - .010f)
                R = .085f + .10f * glow, G = .050f + .03f * glow, B = .115f, d = .55f, ch = v < shore ? 0 : '=';
            // reeds in front
            float reed = 1.02f - .20f * sq(sat(fabsf(x / PW - .52f) * 2.1f)) * (.45f + .75f * lattice(i, 77)) - .02f * lattice(i, 78);
            if (v > reed)
                R = .050f, G = .030f, B = .075f, d = .6f, ch = v < reed + .016f ? (lattice(i, 5) > .5f ? 'Y' : 'i') : lattice(i, j / 3) > .5f ? '|' : '/';
            float a = den[k], q = 0;
            if (lake) {
                int m = (int)((2 * shore * PH - y) / CH);
                a = m >= 0 && m < GH && v < reed ? den[m * GW + i] * .35f : 0;
            } else
                for (int e = -1; e <= 1; e++) // soft body where they crowd
                    if (i > 0 && i < GW - 1 && j + e >= 0 && j + e < GH)
                        q += den[(j + e) * GW + i - 1] + den[(j + e) * GW + i + 1] + (e ? den[(j + e) * GW + i] : 0);
            float shadow = expf(-(a * .80f + q * .085f));
            R = mixf(.035f, R, shadow), G = mixf(.018f, G, shadow), B = mixf(.075f, B, shadow);
            if (a > .5f && !lake) {
                V3 b = bird[(int)who[k]].v;
                ch = a > 2.4f ? '#' : a > 1.4f ? 'M' : fabsf(b.y) > fabsf(b.x) * 1.2f ? 'Y' : ((int)who[k] + (int)(flow * 9)) & 1 ? 'v' : '^';
                R = .03f, G = .014f, B = .05f;
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
}

// ---- city: wind the rain with the pointer; windows wake up as you pass them.
static struct {
    float y, z, x;
} rain[1400];
static void city(bool first) {
    float *awake = field[0], *wet = field[1];
    const float street = .845f;
    if (first)
        for (int n = 0; n < 1400; n++)
            rain[n].x = rand1(n) * GW, rain[n].y = rand1(n + 5000) * GH, rain[n].z = .45f + .55f * rand1(n + 9000);
    static float gale = .18f;
    float push = fmaxf(-1, fminf(1, (mx - lx) / PW * 14));
    gale += (push - gale) * .10f * sat(coast * 3);
    float u = wake(4).x / W - .5f, v0 = wake(4).y / H - .5f, most = 0;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float r = (sq((i + .5f) * CW - mx) + sq((j + .5f) * CH - my)) / sq(PH * .15f), on = r < 6 ? expf(-r) * 1.35f : 0;
            awake[k] = fmaxf(awake[k] * .988f, fminf(on, 1));
            if (awake[k] < .02f)
                awake[k] = 0;
            if (awake[k] > on + .02f)
                most = fmaxf(most, awake[k]);
        }
    alive |= most > .02f;
    int sj = (int)(GH * street);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], r = hypotf(x - mx, y - my) / PH, beam = expf(-r * 4.2f);
            bool road = j >= sj;
            int row = road ? 2 * sj - j - 1 : j, col = i;
            if (road)
                col += (int)roundf((noise(i * .22f, j * 1.4f + flow * 1.5f) - .5f) * (2 + (j - sj) * .7f));
            float smog = fbm(x / PH * 1.7f + u * .2f, v * 2.6f + 4), low = sat(row / (float)sj);
            float R = .085f + 1.00f * low * low * (.35f + smog), G = .075f + .36f * low * low * (.35f + smog), B = .230f + .60f * low * (.4f + .7f * smog), d = .18f + .62f * low * low * (.4f + smog);
            char ch = 0;
            for (int q = 2; q >= 0; q--) { // near to far
                int a = col + 4000 + (int)roundf(u * (5 + 15 * q)), span = 11 + 6 * q, id = a / span, in = a % span;
                float seed = lattice(id, q * 31 + 7), tallest = .20f + .20f * q * .5f, wide = span - 1 - (int)(lattice(id, q * 3) * 3 * (q < 2));
                float roof = sj * (1 - (q == 2 ? .20f + .42f * sq(seed) : q == 1 ? .34f + .38f * seed : .46f + .44f * sq(seed)) * 1.02f) + v0 * q * 3 + tallest * 0;
                bool mast = in == span / 2 && seed > .55f && row > roof - 3 - 5 * lattice(id, 9) && row <= roof;
                int notch = lattice(id, q + 60) > .5f ? 2 : 0;
                float top = roof + (in < notch || in >= wide - notch ? 2 : 0);
                if (mast) {
                    R = .10f, G = .09f, B = .18f, d = .4f, ch = '|';
                    if (row - 1 <= roof - 3 - 5 * lattice(id, 9))
                        R = .95f, G = .12f, B = .14f, ch = '*';
                    break;
                }
                if (in >= wide || row < top)
                    continue;
                float depth = q / 2.f, dim = .150f - .115f * depth;
                R = dim * 1.05f, G = dim * .75f, B = dim * 1.70f, d = .16f + .05f * g;
                if (row - top < 1)
                    R += .16f, G += .13f, B += .26f, ch = '_';
                int wx0 = in % 3, wy = row & 1, floor0 = row / 2;
                uint32_t w = id * 9176u + q * 131u + (in / 3) * 61u + floor0 * 7919u;
                if (wx0 && wy && in < wide - 1 && row > top + 1) {
                    float lamp = rand1(w), lit = lamp > .80f - .10f * q ? .75f : 0, call = awake[MIN(GH - 1, MAX(0, road ? j : row)) * GW + i];
                    lit = fmaxf(lit * (.55f + .5f * rand1(w + 3)), sat(call * 2.1f - rand1(w + 9) * 1.1f));
                    float hue = rand1(w + 5);
                    R += lit * (hue > .86f ? .45f : 1.0f), G += lit * (hue > .86f ? .85f : .74f), B += lit * (hue > .86f ? 1.0f : .34f);
                    d += lit * .8f, ch = lit > .55f ? '#' : lit > .25f ? '=' : lit > .05f ? '-' : '.';
                } else if (!ch)
                    ch = in == 0 || in == wide - 1 ? '|' : 0;
                // vertical neon on some of the front towers
                if (q == 2 && seed > .30f && in >= wide - 4 && in < wide - 2 && row > top + 4 && row < top + 15 + 6 * seed) {
                    static const char sign[] = "NOODLE*BAR*24H*RAMEN*HOTEL*TAXI*";
                    float n = .72f + .28f * sinf(flow * 13 + id);
                    int hue = id % 3;
                    ch = in == wide - 4 ? sign[(row + id * 5) & 31] : '|';
                    R = n * (hue == 0 ? 1.0f : hue == 1 ? .15f : 1.0f), G = n * (hue == 0 ? .18f : hue == 1 ? .92f : .62f), B = n * (hue == 0 ? .52f : hue == 1 ? .95f : .15f);
                }
                break;
            }
            R += beam * .13f, G += beam * .12f, B += beam * .17f, d += beam * .20f;
            if (road) {
                float w = noise(i * .10f, j * .9f + flow), f = (.80f + .60f * w) * (1 - .25f * (v - street) / (1 - street));
                R = R * f + .018f, G = G * f + .022f, B = B * f + .045f;
                ch = j == sj ? '_' : ch == '|' || ch == '_' ? (w > .5f ? '-' : '~') : ch ? (w > .62f ? '~' : w > .4f ? '=' : ':') : 0;
            }
            wet[k] = 0;
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    for (int n = 0; n < 1400; n++) { // rain leans with the wind you make
        float z = rain[n].z, speed = 2.6f * z * sat(coast * 2.4f);
        rain[n].y += speed, rain[n].x += gale * speed * 2.0f;
        if (rain[n].y > GH)
            rain[n].y -= GH, rain[n].x = rand1((uint32_t)(flow * 1e4f) + n) * GW;
        rain[n].x -= floorf(rain[n].x / GW) * GW;
        int len = 1 + (int)(z * 2.6f);
        for (int s = 0; s < len; s++) {
            int j = (int)rain[n].y - s, i = (int)(rain[n].x - gale * s * 2.0f);
            if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
                continue;
            uint32_t under = cells[j * GW + i];
            float r = hypotf((i + .5f) * CW - mx, (j + .5f) * CH - my) / PH, a = (.17f + .24f * z) * (1 - s * .22f) + .5f * z * expf(-r * 5);
            float slant = gale * 2.0f * CW / (float)CH;
            cell(i, j, slant > .30f ? '\\' : slant < -.30f ? '/' : z > .8f ? '|' : '\'', (under >> 16 & 255) / 510.f + a * .75f, (under >> 8 & 255) / 510.f + a * .88f, (under & 255) / 510.f + a);
        }
    }
}
