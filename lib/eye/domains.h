// Ninth set: three set pieces. Each runs on the clock from legends.h and
// answers a flick of the pointer with one big event. Included after fables.h.
static void dm_add(int i, int j, float r, float g, float b, char ch) {
    if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
        return;
    Ink *p = &lg_buf[j * GW + i];
    p->r += r, p->g += g, p->b += b, p->d += .3f * (r + g + b);
    if (ch && p->d < 1.1f) // a small glyph would punch a hole in bright light
        p->ch = ch;
}
static void dm_glow(float x, float y, float R, float r, float g, float b) {
    for (int j = MAX(0, lg_j(y - 2 * R)); j <= MIN(GH - 1, lg_j(y + 2 * R)); j++)
        for (int i = MAX(0, lg_i(x - 2 * R)); i <= MIN(GW - 1, lg_i(x + 2 * R)); i++) {
            float q = (sq(lg_x(i) - x) + sq(lg_y(j) - y)) / (R * R), w = expf(-q * 1.8f) - .0008f;
            if (w > 0)
                dm_add(i, j, r * w, g * w, b * w, 0);
        }
}
// A jagged stroke of lightning; the same seed always gives the same shape.
static void dm_bolt(Point a, Point b, float rough, int seed, Ink c, float cover, int forks) {
    float dx = b.x - a.x, dy = b.y - a.y, l = hypotf(dx, dy);
    if (l < 1e-3f)
        return;
    int n = 3 + (int)(l * 9);
    Point p = a;
    for (int s = 1; s <= n; s++) {
        float t = s / (float)n, o = s == n ? 0 : (rand1(seed * 131 + s * 7) - .5f) * rough * l + (rand1(seed * 17 + s / 3) - .5f) * rough * l * 1.3f;
        Point q = P(a.x + dx * t - dy / l * o, a.y + dy * t + dx / l * o);
        Ink z = c;
        z.ch = 0;
        lg_line(p.x, p.y, q.x, q.y, z, cover);
        if (forks > 0 && rand1(seed * 7 + s * 13) > .66f) {
            float w = (rand1(seed + s * 29) - .5f) * 2.2f, e = l * (.12f + .2f * rand1(seed * 3 + s));
            dm_bolt(q, P(q.x + (dx / l * cosf(w) - dy / l * sinf(w)) * e, q.y + (dy / l * cosf(w) + dx / l * sinf(w)) * e), rough * 1.3f, seed * 5 + s, lg_lit(c, .7f), cover * .7f, forks - 1);
        }
        p = q;
    }
}
// Figures are stacks of tapered limbs; the last one added is in front.
typedef struct {
    Point a, b;
    float r0, r1;
    Ink c;
    int mark;
} DmLimb;
static DmLimb dm_limb[64];
static int dm_n;
static void dm_part(Point a, Point b, float r0, float r1, Ink c, int mark) {
    if (dm_n < 64)
        dm_limb[dm_n++] = (DmLimb){a, b, r0, r1, c, mark};
}
// Light comes from (lx1, ly1); the edge that faces it takes the rim colour.
static void dm_draw(float lx1, float ly1, Ink rim, float power, float dim, float cover) {
    float x0 = 9, x1 = -9, y0 = 9, y1 = -9;
    for (int n = 0; n < dm_n; n++) {
        float r = fmaxf(dm_limb[n].r0, dm_limb[n].r1);
        x0 = fminf(x0, fminf(dm_limb[n].a.x, dm_limb[n].b.x) - r), x1 = fmaxf(x1, fmaxf(dm_limb[n].a.x, dm_limb[n].b.x) + r);
        y0 = fminf(y0, fminf(dm_limb[n].a.y, dm_limb[n].b.y) - r), y1 = fmaxf(y1, fmaxf(dm_limb[n].a.y, dm_limb[n].b.y) + r);
    }
    for (int j = MAX(0, lg_j(y0)); j <= MIN(GH - 1, lg_j(y1)); j++)
        for (int i = MAX(0, lg_i(x0)); i <= MIN(GW - 1, lg_i(x1)); i++) {
            float x = lg_x(i), y = lg_y(j);
            for (int n = dm_n - 1; n >= 0; n--) {
                const DmLimb *m = &dm_limb[n];
                float dx = m->b.x - m->a.x, dy = m->b.y - m->a.y, t = sat(((x - m->a.x) * dx + (y - m->a.y) * dy) / (dx * dx + dy * dy + 1e-9f));
                float ox = x - m->a.x - dx * t, oy = y - m->a.y - dy * t, d = hypotf(ox, oy), r = mixf(m->r0, m->r1, t);
                if (d > r)
                    continue;
                float q = d / (r + 1e-5f), vx = lx1 - x, vy = ly1 - y, vl = hypotf(vx, vy) + 1e-4f, f = (ox * vx + oy * vy) / (vl * (d + 1e-4f)) * q;
                Ink c = m->c;
                float l = dim * (.62f + .30f * f);
                if (m->mark == 1) { // haori: rows of pale triangles on a fade from yellow to orange
                    float u = (t * hypotf(dx, dy) + 3) / .098f, w = (ox * dy - oy * dx) / (hypotf(dx, dy) + 1e-4f) / .092f + 9, k = u - floorf(u);
                    c.g -= .24f * t;
                    if (fabsf(w - floorf(w) - .5f) < k * .46f && k < .80f)
                        c = (Ink){1.1f, 1.05f, .92f, .95f, 0};
                }
                c = lg_lit(c, l);
                float e = power * sat(f * 1.7f - .55f);
                c.r += rim.r * e, c.g += rim.g * e, c.b += rim.b * e, c.d += e * .5f;
                if (q > .80f && r > .022f)
                    c.ch = slope_glyph(-oy, ox);
                Ink *p = &lg_buf[j * GW + i];
                *p = lg_mix(*p, c, cover);
                break;
            }
        }
    dm_n = 0;
}

// ---- hollow: the Six Eyes, with blue in one hand and red in the other. Both
// are real lights on the face. Bring them together and nothing is left.
#define HO_EX .47f
#define HO_EY -.10f
#define HO_ES .335f
static Ink *ho_hair;
static float ho_t;
static void ho_lock(float x0, float y0, float x1, float y1, float x2, float y2, float wide, float l0) {
    int n = 2 + (int)((hypotf(x1 - x0, y1 - y0) + hypotf(x2 - x1, y2 - y1)) * PH / CH * 1.2f);
    for (int s = 0; s <= n; s++) {
        float t = s / (float)n, u = 1 - t, x = u * u * x0 + 2 * u * t * x1 + t * t * x2, y = u * u * y0 + 2 * u * t * y1 + t * t * y2;
        float dx = u * (x1 - x0) + t * (x2 - x1), dy = u * (y1 - y0) + t * (y2 - y1), l = 1 / fmaxf(hypotf(dx, dy), 1e-4f), w = wide * powf(1 - t, .72f) + .002f;
        for (float q = -1; q <= 1; q += CW / (PH * w + CW)) {
            int i = lg_i(x - dy * l * q * w), j = lg_j(y + dx * l * q * w);
            if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
                continue;
            float strand = .82f + .18f * sinf(q * 11 + n), v = l0 * (.62f + .22f * t + .34f * (1 - q * q)) * strand * (q > .72f ? .40f : 1);
            ho_hair[j * GW + i] = (Ink){.80f * v, .88f * v, 1.02f * v, .28f + .62f * v, fabsf(q) > .70f || t > .86f ? slope_glyph(dx, dy) : 0};
        }
    }
}
static void ho_bake(void) {
    free(ho_hair);
    if (!(ho_hair = malloc((size_t)GW * GH * sizeof *ho_hair)))
        exit(1);
    for (int k = 0; k < GW * GH; k++)
        ho_hair[k] = SH_NONE;
    static const float lock[][7] = { // root, bend and tip of every big lock, then its width
        {.95f, -.95f, 1.35f, -1.02f, 1.62f, -.80f, .15f}, {.95f, -.80f, 1.30f, -.72f, 1.50f, -.42f, .14f}, {.90f, -.62f, 1.18f, -.42f, 1.30f, -.08f, .13f},
        {.86f, -.60f, 1.06f, -.20f, 1.05f, .20f, .11f}, {.98f, -1.05f, 1.20f, -.88f, 1.42f, -.62f, .13f}, {.90f, -.80f, 1.08f, -.48f, 1.20f, -.24f, .12f},
        {.72f, -1.10f, .98f, -.62f, .94f, .02f, .13f}, {.60f, -1.12f, .86f, -.74f, .84f, -.20f, .12f}, {.66f, -1.10f, .66f, -.70f, .74f, -.36f, .12f},
        {.42f, -1.12f, .60f, -.80f, .56f, -.34f, .12f}, {.30f, -1.12f, .46f, -.76f, .36f, -.30f, .12f}, {.46f, -1.12f, .30f, -.72f, .20f, -.22f, .11f},
        {.22f, -1.12f, .24f, -.76f, .10f, -.12f, .11f}, {.10f, -1.12f, .16f, -.80f, .24f, -.44f, .10f}, {.02f, -1.12f, .06f, -.70f, .02f, -.02f, .11f},
    };
    int m = sizeof lock / sizeof *lock;
    for (int k = 0; k < 2; k++) // a dark layer first gives the bright one its gaps
        for (int n = 0; n < m; n++)
            for (int e = -1; e <= 1; e += 2) {
                const float *q = lock[n];
                float o = (rand1(n * 5 + (e > 0) + k * 90) - .5f) * .10f, f = k ? 1 : 1.12f;
                ho_lock(e * q[0] + o, q[1], e * q[2] * f + o, q[3], e * q[4] * f + o * 1.8f, q[5] + (rand1(n * 3 + (e > 0) + 40 + k * 70) - .5f) * .12f + (k ? 0 : .06f), q[6] * (k ? .92f : 1.1f), k ? 1.0f + .15f * rand1(n + 9) : .34f);
            }
}
static bool ho_eye(float x, float y, float s, float open, float gleam, Ink *p) {
    float u = (x - s * HO_EX) * s / HO_ES, v = (y - HO_EY) / HO_ES + .16f * u;
    if (fabsf(u) > 1.12f || v < -1.1f || v > .55f)
        return false;
    float brow = -.80f - .16f * u + .16f * u * u;
    if (fabsf(v - brow) < .070f * (1.15f - .6f * u) && u > -.95f && u < 1.02f) {
        *p = (Ink){.78f, .86f, 1.0f, .85f, u * s > 0 ? '/' : '\\'};
        p->ch = fabsf(u) < .2f ? '=' : p->ch;
        return true;
    }
    float e = sqrtf(fmaxf(0, 1 - u * u)), up = -.50f * powf(e, .85f) * open, low = .27f * e * open;
    if (v < up + .02f && v > up - .15f * (.55f + .45f * e) && fabsf(u) < 1.08f) { // white lashes
        *p = (Ink){.95f, 1.0f, 1.08f, 1, v < up - .08f ? (u * s > 0 ? '/' : '\\') : '='};
        return true;
    }
    if (fabsf(u) > .98f || v > low + .05f || v < up)
        return false;
    if (v > low) {
        *p = (Ink){.55f, .66f, .84f, .6f, '-'};
        return true;
    }
    float ix = u * s - lg_px * .24f, iy = v + .10f - lg_py * .15f, r = hypotf(ix, iy) / .43f, a = atan2f(iy, ix);
    float lid = sat((v - up) * 4.5f);
    if (r > 1) {
        float l = (.34f + .28f * lid) * (1 - .25f * u * u);
        *p = (Ink){l * .82f, l * .96f, l * 1.22f, .2f + l * .8f, 0};
        return true;
    }
    float f = .5f + .5f * sinf(a * 19 + 2.2f * sinf(a * 7 + 1) + 3 * r), c = .5f + .5f * sinf(a * 11 - lg_time * .8f - 5 * r);
    float l = (.55f + .45f * f * r + .35f * c * (1 - r)) * (.55f + .45f * lid) * (1 + gleam);
    *p = (Ink){l * (.20f + .55f * (1 - r) * c), l * (.66f + .22f * c), l * 1.25f, .35f + .6f * l, 0};
    if (r > .86f)
        *p = (Ink){.03f, .16f, .46f, .45f, '%'};
    else if (r < .25f)
        *p = (Ink){.01f, .05f, .20f, .12f, 0};
    else if (f > .86f)
        p->ch = slope_glyph(ix, iy);
    float hi = expf(-(sq(ix + .15f) + sq(iy + .16f)) * 170) + .6f * expf(-(sq(ix - .13f) + sq(iy - .12f)) * 300);
    p->r += hi, p->g += hi, p->b += hi, p->d += hi;
    return true;
}
static Ink ho_void(float x, float y, float cx, float cy, float t) { // inside hollow purple
    float dx = x - cx, dy = y - cy, r = hypotf(dx, dy) + .02f, a = atan2f(dy, dx), w = logf(r);
    float n = noise(dx * 3.1f + 30, dy * 3.1f + 30 + t * 1.5f), n2 = noise(dx * 8 + 60 - t, dy * 8 + 60);
    a += (n - .5f) * 2.6f + (n2 - .5f) * .7f; // torn filaments, all sliding down the same drain
    float f = fabsf(sinf(a * 2 + w * 3.4f - t * 5)), g = fabsf(sinf(a * 3 + w * 6.3f - t * 8)), core = expf(-r * r * 9);
    float l = powf(1 - f, 4) * .95f + powf(1 - g, 6) * .6f + .34f * n + core;
    return (Ink){.24f + .85f * l, .05f + .40f * l * l, .46f + 1.0f * l, .28f + .75f * l, 0};
}
static void hollow(bool first) {
    float dt = lg_clock(first);
    if (first)
        ho_bake(), ho_t = -1;
    if (ho_t < 0 && lg_flick(9, .5f))
        ho_t = 0;
    if (ho_t >= 0 && (ho_t += dt) > 4.2f)
        ho_t = -1, lg_rest = 0;
    float T = ho_t < 0 ? 0 : ho_t, m = step3(0, 1.0f, T), again = ho_t < 0 ? 1 : T < 2 ? 1 : step3(3.2f, 4.1f, T);
    Point c = P(0, .50f), o = P(.72f - .30f * lg_px, .03f + .16f * lg_py + .05f * sinf(lg_time * 1.3f));
    float spin0 = m * m * 7 * (T < 2), ca = cosf(spin0), sa = sinf(spin0), keep = T < 2 ? 1 - m : 1;
    Point red0 = P(c.x + (o.x * ca - o.y * sa) * keep, c.y + (o.x * sa + o.y * ca) * keep), blue = P(c.x - (o.x * ca - o.y * sa) * keep - .06f * keep * lg_px, c.y - (o.x * sa + o.y * ca) * keep);
    bool apart = T < 1.0f || T > 3.2f;
    float power = apart ? again * (1 + 1.3f * m * (T < 2)) : 0, Rp = 0, pu = 0;
    if (T >= 1.0f && T < 3.0f)
        pu = 1, Rp = .05f + .13f * step3(1.0f, 1.5f, T) * (1 + .05f * sinf(T * 60)) + 3.2f * powf(sat((T - 1.7f) / .55f), 2.6f);
    float wipe = T > 2.25f ? step3(2.35f, 3.5f, T) : 1, blink = 1 - powf(sat(sinf(lg_time * .83f) * 14 - 13), 2) * .96f, open = blink * (1 + .10f * m * (T < 3));
    float gleam = .25f * m * (T < 3) + .10f * sinf(lg_time * 2);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), y = lg_y(j), g = grain[j * GW + i];
            float X = x, Y = y;
            if (pu > 0 && T < 2.3f) { // space bends towards the new sphere
                float dx = x - c.x, dy = y - c.y, r = hypotf(dx, dy) + .01f, b = .030f * sat((T - 1) * 3) / (r + .15f);
                X -= dx / r * -b, Y -= dy / r * -b;
            }
            float nx = X / .92f, ny = (Y + .02f) / 1.22f, q = nx * nx + ny * ny, a = atan2f(Y - .05f, X);
            Ink p;
            // The void: light falling outwards along every direction at once.
            float r = hypotf(X, Y - .05f) + .02f, w = logf(r), s1 = noise(fabsf(a) * 13 + (X < 0 ? 50 : 0), w * 2.2f - lg_time * .55f + 60), s2 = noise(fabsf(a) * 41 + (X < 0 ? 90 : 0), w * 3.1f - lg_time * 1.1f + 80);
            float v = powf(s1, 3) * .75f + powf(s2, 6) * 1.5f;
            p = (Ink){.030f + .42f * v, .050f + .62f * v, .125f + .95f * v, .10f + .75f * v, v > .33f ? slope_glyph(X, Y - .05f) : g > .985f ? '.' : 0};
            if (q < 1) { // the face, lit only by what he holds
                float nz = sqrtf(1 - q), bx = nx * .75f, by = ny * .5f, side = X < 0 ? -1 : 1;
                float ridge = expf(-sq(X / .055f)) * step3(-.22f, .02f, Y) * step3(.32f, .24f, Y);
                bx += side * ridge * sat(fabsf(X) / .03f) * .8f, by += ridge * .3f * (Y > .18f ? 1.8f : 0);
                float socket = expf(-sq((fabsf(X) - HO_EX) / .34f) - sq((Y - HO_EY + .02f) / .20f));
                float db = hypotf(X - blue.x, Y - blue.y), dr = hypotf(X - red0.x, Y - red0.y), dp = hypotf(X - c.x, Y - c.y);
                float lb = sat((bx * (blue.x - X) + by * (blue.y - Y) + nz * .42f) / (db + .42f)) / (.55f + 2.2f * db * db) * power;
                float lr = sat((bx * (red0.x - X) + by * (red0.y - Y) + nz * .42f) / (dr + .42f)) / (.55f + 2.2f * dr * dr) * power;
                float lp = sat((bx * (c.x - X) + by * (c.y - Y) + nz * .5f) / (dp + .5f)) / (.4f + 1.5f * dp * dp) * pu * 1.6f;
                float k = 1 - .45f * socket, amb = .115f + .07f * nz;
                p = (Ink){(amb * .8f + .16f * lb + .95f * lr + .75f * lp) * k, (amb * 1.0f + .42f * lb + .16f * lr + .24f * lp) * k, (amb * 1.7f + 1.0f * lb + .17f * lr + 1.05f * lp) * k, 0, 0};
                p.d = .16f + .75f * fmaxf(p.r, fmaxf(p.g, p.b));
                int mj = lg_j(.545f); // half a smile
                if ((j == mj && X > -.15f && X < .13f) || (j == mj - 1 && X >= .13f && X < .185f))
                    p = (Ink){p.r * .35f, p.g * .35f, p.b * .4f, .7f, j == mj ? '-' : '/'};
                if (Y > .80f + .16f * X * X) { // high collar
                    float l = .5f + 2.2f * (lb + lr + lp);
                    p = (Ink){.045f * l, .05f * l, .10f * l, .3f, fabsf(Y - .82f - .16f * X * X) < .022f ? '=' : 0};
                }
                float el = expf(-sq((fabsf(X) - HO_EX) / .30f) - sq((Y - HO_EY) / .22f)) * (.13f + .3f * fmaxf(gleam, 0));
                p.g += el * .55f, p.b += el * 1.1f, p.d += el * .5f;
                ho_eye(X, Y, X < 0 ? -1 : 1, open, gleam, &p);
            }
            int hi = lg_i(X), hj = lg_j(Y);
            Ink z = (unsigned)hi < (unsigned)GW && (unsigned)hj < (unsigned)GH ? ho_hair[hj * GW + hi] : SH_NONE;
            if (z.d >= 0) {
                float db = sq(X - blue.x) + sq(Y - blue.y), dr = sq(X - red0.x) + sq(Y - red0.y), dp = sq(X - c.x) + sq(Y - c.y);
                float lb = power / (1 + 1.6f * db), lr = power / (1 + 1.6f * dr), lp = pu * 1.5f / (1 + 1.1f * dp);
                p = z, p.r *= .56f + .10f * lb + .55f * lr + .75f * lp, p.g *= .62f + .30f * lb + .14f * lr + .24f * lp, p.b *= .74f + .55f * lb + .16f * lr + .90f * lp;
            }
            if (pu > 0) {
                float d = hypotf(x - c.x, y - c.y);
                if (d < Rp && T < 2.3f)
                    p = ho_void(x, y, c.x, c.y, T);
                float rim0 = expf(-fabsf(d - Rp) * 22) * (T < 2.3f), halo = expf(-fmaxf(d - Rp, 0) * 3.6f) * .55f * (T < 2.3f);
                p.r += rim0 * 1.0f + halo * .52f, p.g += rim0 * .72f + halo * .13f, p.b += rim0 * 1.3f + halo * .85f, p.d += rim0 + halo * .4f;
            }
            if (wipe < 1 && T > 2.25f) { // and back, a shard at a time
                float k = noise(x * 4 + 40, y * 6 + 40) * .8f + g * .2f, f = wipe * 1.25f - k;
                Ink n = ho_void(x, y, c.x, c.y, T);
                n = lg_lit(n, 1 - wipe * .85f);
                float e = expf(-sq(f * 16));
                p = f > 0 ? p : n;
                p.r += e * .75f, p.g += e * .30f, p.b += e * 1.0f, p.d += e * .5f;
            }
            lg_buf[j * GW + i] = p;
        }
    if (power > .02f) {
        dm_glow(blue.x, blue.y, .30f * (.7f + .3f * power), .05f * power, .34f * power, .95f * power);
        dm_glow(red0.x, red0.y, .30f * (.7f + .3f * power), .95f * power, .10f * power, .07f * power);
        for (int side = 0; side < 2; side++) {
            Point o1 = side ? red0 : blue;
            float R = .105f * sqrtf(power);
            for (int n = 0; n < 150; n++) { // blue drinks light in, red throws it out
                float f = rand1(n + side * 400) + lg_time * (.5f + .5f * rand1(n + 77)), k = f - floorf(f), rr = side ? R + k * k * .42f : R + (1 - k) * (1 - k) * .42f;
                float a = n * 2.39996f + (side ? .4f * k : 2.6f / (rr + .25f)) + lg_time * (side ? .3f : -.8f), l = power * (side ? 1 - k : k) * .9f;
                dm_add(lg_i(o1.x + cosf(a) * rr), lg_j(o1.y + sinf(a) * rr), side ? l : l * .25f, side ? l * .24f : l * .65f, side ? l * .16f : l, k > .5f ? '+' : '.');
            }
            for (int j = lg_j(o1.y - R); j <= lg_j(o1.y + R); j++)
                for (int i = lg_i(o1.x - R); i <= lg_i(o1.x + R); i++) {
                    float d = hypotf(lg_x(i) - o1.x, lg_y(j) - o1.y) / R, a = atan2f(lg_y(j) - o1.y, lg_x(i) - o1.x), sw = .5f + .5f * sinf(a * 3 + d * 7 - lg_time * (side ? -9 : 9));
                    if (d > 1)
                        continue;
                    float l = .75f + .5f * sw, hot = expf(-d * d * 5);
                    lg_put(i, j, side ? (Ink){1.1f * l + hot, .16f * l + .8f * hot, .10f * l + .55f * hot, .95f, 0} : (Ink){.10f * l + .7f * hot, .48f * l + .7f * hot, 1.2f * l + hot, .95f, 0});
                }
        }
    }
    if (T > .45f && T < 1.75f) { // arcs between them, then off the sphere
        int seed = (int)(lg_time * 18);
        for (int n = 0; n < 7; n++) {
            float a = rand1(seed * 7 + n) * tau, l = Rp + .18f + .5f * rand1(seed * 3 + n) * sat(T - .6f);
            if (T < 1.0f)
                dm_bolt(blue, red0, .34f, seed * 11 + n, (Ink){.95f, .55f, 1.25f, .9f, 0}, .75f, 0);
            else
                dm_bolt(P(c.x + cosf(a) * Rp, c.y + sinf(a) * Rp), P(c.x + cosf(a + .3f) * l, c.y + sinf(a + .3f) * l), .45f, seed * 11 + n, (Ink){1.0f, .62f, 1.25f, .9f, 0}, .85f, 1);
        }
    }
    lg_show(.86f, 1);
}

// ---- thunder: a sleeping swordsman in the rain. Six strides in one breath,
// and the thunder that follows him has a dragon's head.
#define TH_ROAD 96
#define TH_FLOOR .74f
static float th_t, th_x, th_dir, th_from, th_to;
static Point th_road[TH_ROAD + 1];
static Point th_step(int k, float a, float b, uint32_t seed) { // six strides, high and low
    static const float up[] = {.58f, -.34f, .30f, -.62f, .16f, .46f, -.42f};
    float t = k / 6.f;
    return P(mixf(a, b, t) + (k % 6 ? (rand1(seed + k) - .5f) * .16f : 0), up[k] + (k % 6 ? (rand1(seed + k + 40) - .5f) * .14f : 0));
}
static void th_plan(uint32_t seed) {
    for (int n = 0; n <= TH_ROAD; n++) {
        float t = n * 6.f / TH_ROAD;
        int k = MIN(5, (int)t);
        float u = t - k, u2 = u * u, u3 = u2 * u;
        Point p0 = th_step(MAX(0, k - 1), th_from, th_to, seed), p1 = th_step(k, th_from, th_to, seed), p2 = th_step(k + 1, th_from, th_to, seed), p3 = th_step(MIN(6, k + 2), th_from, th_to, seed);
#define CR(c) (.5f * (2 * p1.c + (p2.c - p0.c) * u + (2 * p0.c - 5 * p1.c + 4 * p2.c - p3.c) * u2 + (3 * p1.c - p0.c - 3 * p2.c + p3.c) * u3))
        th_road[n] = P(CR(x), CR(y));
#undef CR
    }
}
// Joints for a man one unit tall who faces +x: guard, and the end of the cut.
static const float th_pose[2][13][2] = {
    {{0, .40f}, {.17f, .63f}, {.33f, .79f}, {.33f, .32f}, {.36f, .03f}, {-.27f, .22f}, {-.56f, .03f}, {.10f, .47f}, {.27f, .47f}, {.02f, .47f}, {.16f, .43f}, {-.42f, .33f}, {.36f, .50f}},
    {{0, .38f}, {.20f, .60f}, {.34f, .77f}, {.40f, .31f}, {.47f, .03f}, {-.32f, .18f}, {-.68f, .03f}, {.44f, .69f}, {.63f, .66f}, {.02f, .44f}, {.13f, .39f}, {-.40f, .22f}, {1.36f, .80f}},
};
static void th_man(float x, float foot, float dir, float size, float k, float lx1, float ly1, Ink rim, float power, float dim, float cover) {
    Point q[13];
    for (int n = 0; n < 13; n++)
        q[n] = P(x + dir * size * mixf(th_pose[0][n][0], th_pose[1][n][0], k), foot - size * mixf(th_pose[0][n][1], th_pose[1][n][1], k));
#define TS(a, b, r0, r1, c, m) dm_part(a, b, (r0) * size, (r1) * size, c, m)
#define TP(p, a, b) P((p).x + dir * size * (a), (p).y - size * (b))
    Ink cloth = {.33f, .32f, .55f, .6f, 0}, wrap = {.95f, .85f, .58f, .7f, 0}, coat = {1.15f, .80f, .16f, .85f, 0}, skin = {1.0f, .78f, .60f, .85f, 0}, hair = {1.0f, .84f, .24f, .85f, 0}, tip = {1.0f, .52f, .12f, .8f, 0};
    float wind = .03f * sinf(lg_time * 5) + .10f * k;
    TS(q[10], q[11], .020f, .016f, ((Ink){.85f, .84f, .80f, .7f, 0}), 0); // scabbard
    TS(q[0], q[5], .095f, .070f, cloth, 0), TS(q[5], q[6], .062f, .042f, wrap, 0), TS(q[6], TP(q[6], .10f, -.01f), .036f, .026f, cloth, 0);
    for (int n = 0; n < 5; n++) // the tails of the haori stream behind him
        TS(TP(q[1], -.10f, -.06f), TP(q[0], -.13f - .040f * n - wind * (1 + .3f * n), -.17f + .062f * n + wind * .35f * n + .010f * sinf(lg_time * 7 + n * 1.3f)), .092f, .050f, coat, 1);
    TS(q[0], q[3], .100f, .076f, cloth, 0), TS(q[3], q[4], .066f, .042f, wrap, 0), TS(q[4], TP(q[4], .11f, -.01f), .038f, .028f, cloth, 0);
    TS(q[1], q[0], .135f, .100f, cloth, 0);
    TS(q[1], q[9], .070f, .088f, coat, 1), TS(q[9], q[10], .040f, .034f, skin, 0);
    TS(TP(q[1], -.03f, .01f), TP(q[0], -.07f, .06f), .118f, .100f, coat, 1);
    TS(q[1], TP(q[2], -.02f, -.06f), .050f, .048f, skin, 0);
    TS(q[2], TP(q[2], .045f, -.050f), .098f, .070f, skin, 0);
    for (int n = 0; n < 9; n++) { // a bowl of hair, longer at the back
        float a = .10f + n * .37f, l = .145f + .05f * (n > 5) + .03f * (n & 1);
        Point e = TP(q[2], cosf(a) * l - .02f, sinf(a) * l * .95f);
        TS(TP(q[2], cosf(a) * .045f - .02f, .030f + sinf(a) * .045f), e, .070f, .016f, n & 1 ? tip : hair, 0);
    }
    TS(q[1], q[7], .085f, .098f, coat, 1), TS(q[7], q[8], .044f, .038f, skin, 0);
    dm_draw(lx1, ly1, rim, power, dim, cover);
    Point eye0 = TP(q[2], .070f, -.018f), eye1 = TP(q[2], .112f, -.030f);
    lg_line(eye0.x, eye0.y, eye1.x, eye1.y, (Ink){.20f, .08f, .05f, .8f, '-'}, cover); // fast asleep
    float bright = .55f + .6f * power * k + .35f * k;
    lg_line(q[8].x, q[8].y, q[12].x, q[12].y, (Ink){bright, bright * 1.0f, bright * 1.05f, .95f, 0}, cover);
    if (k > .4f)
        lg_line(q[8].x, q[8].y + .012f, q[12].x, q[12].y + .006f, (Ink){bright * 1.1f, bright * .85f, .35f, .8f, 0}, cover * .8f);
#undef TS
#undef TP
}
static void th_dragon(float head, float fade) { // head: 0..1 along the road
    float len = .74f, from = fmaxf(0, head - len);
    int n = 420, seed = (int)(lg_time * 14);
    for (int s = 0; s <= n; s++) {
        float t = mixf(from, head, s / (float)n), f = (head - t) / len, u = t * TH_ROAD;
        int k = MIN(TH_ROAD - 1, (int)u);
        Point a = th_road[k], b = th_road[k + 1], p = lerp(a, b, u - k);
        float dx = b.x - a.x, dy = b.y - a.y, l = 1 / fmaxf(hypotf(dx, dy), 1e-5f), w = (.030f + .075f * powf(1 - f, .6f)) * (1 - .35f * expf(-f * 26)) * sat(f * 40 + .5f), wob = .030f * sinf(f * 34 - lg_time * 22);
        dx *= l, dy *= l;
        p.x -= dy * wob, p.y += dx * wob;
        float up = dx < 0 ? -1 : 1;
        for (float q = -1.5f; q <= 1.5f; q += CW * 1.1f / (PH * w)) { // scales, spine and belly
            float o = q * up, row = f * 62 + fabsf(o) * .8f, e = row - floorf(row);
            int i = lg_i(p.x - dy * q * w), j = lg_j(p.y + dx * q * w);
            if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH || (fabsf(o) > 1 && (o > 0 || e > .45f)))
                continue;
            float v = (.50f + .55f * (1 - sq(fminf(fabsf(o), 1))) + .35f * (e < .3f)) * fade;
            Ink c = o < -1 ? (Ink){1.3f * fade, 1.15f * fade, .62f * fade, .9f, slope_glyph(-dy, dx)} : o > .35f ? (Ink){1.15f * v, 1.02f * v, .60f * v, .9f, e < .4f ? '=' : 0} : (Ink){1.25f * v, .80f * v, .13f * v, .85f, e < .34f ? (o < 0 ? '(' : ')') : 0};
            lg_buf[j * GW + i] = lg_mix(lg_buf[j * GW + i], c, fade * 1.2f);
            if (c.ch)
                lg_buf[j * GW + i].ch = c.ch;
        }
        if (s % 60 == 30 && f < .9f) { // claws of lightning grip the air
            float r = w * (2.6f + 1.5f * rand1(seed + s));
            for (int g = -1; g <= 1; g += 2)
                dm_bolt(p, P(p.x - dy * r * g + dx * r * .8f, p.y + dx * r * g + dy * r * .8f), .5f, seed + s + g, (Ink){1.3f, 1.05f, .45f, .9f, 0}, fade, 1);
        }
    }
    float u = head * TH_ROAD;
    int k = MIN(TH_ROAD - 1, (int)u);
    Point a = th_road[MAX(0, k - 5)], b = th_road[k + 1], p = lerp(th_road[k], b, u - k);
    float dx = b.x - a.x, dy = b.y - a.y, l = .62f / fmaxf(hypotf(dx, dy), 1e-5f), up = th_dir < 0 ? 1 : -1, sz = .47f;
    dx = dx * l + .75f * th_dir, dy *= l, l = 1 / hypotf(dx, dy); // it always glares ahead
    dx *= l, dy *= l;
#define HD6(f, h) P(p.x + (dx * (f) - dy * (h) * up) * sz, p.y + (dy * (f) + dx * (h) * up) * sz)
    Ink gold = {1.15f, .76f, .14f, .9f, 0}, pale = {1.3f, 1.12f, .62f, .95f, 0}, dark = {.28f, .07f, .03f, .5f, 0};
    for (int m = 0; m < 9; m++) { // mane
        float h = .42f - m * .10f, s = .10f * sinf(lg_time * 20 + m);
        dm_part(HD6(-.05f, h * .75f), HD6(-.86f - .24f * (m & 1), h * 1.25f + .10f + s), .052f, .006f, m & 1 ? pale : gold, 0);
    }
    dm_part(HD6(.05f, -.12f), HD6(.74f, -.40f), .058f, .030f, gold, 0);  // lower jaw
    dm_part(HD6(.20f, -.06f), HD6(.66f, -.13f), .046f, .030f, dark, 0);  // throat
    dm_part(HD6(-.10f, .04f), HD6(.30f, .12f), .105f, .080f, gold, 0);   // skull
    dm_part(HD6(.28f, .11f), HD6(.86f, .10f), .066f, .044f, gold, 0);    // snout
    dm_part(HD6(.82f, .17f), HD6(.90f, .20f), .032f, .022f, pale, 0);    // nose
    dm_part(HD6(.12f, .30f), HD6(.42f, .28f), .030f, .018f, pale, 0);    // brow
    for (int m = 0; m < 2; m++) { // antlers
        dm_part(HD6(-.02f, .30f), HD6(-.42f - .12f * m, .66f + .16f * m), .026f, .012f, pale, 0);
        dm_part(HD6(-.26f, .50f + .06f * m), HD6(-.22f, .84f), .018f, .006f, pale, 0);
    }
    for (int m = 0; m < 5; m++) { // fangs
        dm_part(HD6(.36f + .11f * m, .00f), HD6(.38f + .11f * m, -.12f), .017f, .003f, pale, 0);
        dm_part(HD6(.34f + .09f * m, -.22f - .035f * m), HD6(.36f + .09f * m, -.12f - .03f * m), .015f, .003f, pale, 0);
    }
    dm_draw(p.x, p.y - 1, pale, .5f, 1.25f, fade);
    Point e = HD6(.30f, .20f), w0 = HD6(.84f, .10f);
    for (int m = -1; m <= 1; m++)
        lg_put(lg_i(e.x) + m, lg_j(e.y), (Ink){.95f * fade, .10f, .05f, 1, m ? '-' : '@'});
    for (int m = 0; m < 2; m++) // whiskers
        for (int s = 0; s < 26; s++) {
            float t = s / 26.f, h = (m ? -.55f : .55f) * sinf(t * 3 + lg_time * 9 * .3f) * t + .2f * sinf(t * 8 - lg_time * 16) * t;
            Point z = HD6(.84f - 1.25f * t, .10f + h);
            lg_put(lg_i(z.x), lg_j(z.y), (Ink){1.3f * fade, 1.0f * fade, .42f * fade, .9f, '~'});
        }
    (void)w0;
#undef HD6
}
static void thunder(bool first) {
    float dt = lg_clock(first), side = PW / (float)PH, edge = fmaxf(.2f, side - .62f);
    if (first)
        th_t = -1, th_dir = 1, th_x = -edge * .80f;
    if (th_t < 0) {
        float d = tail[0].x - tail[6].x;
        if (lg_flick(7.5f, .5f)) {
            (void)d;
            th_t = 0, th_from = th_x, th_to = th_dir > 0 ? edge * .80f : -edge * .80f;
            th_plan((uint32_t)(lg_time * 100));
        }
    }
    if (th_t >= 0 && (th_t += dt) > 4.3f)
        th_t = -1, th_dir = -th_dir, lg_rest = 0;
    float T = th_t, charge = T < 0 ? .22f + .18f * sat((lg_rest - 3) / 4) : step3(0, .55f, T) * (T < .60f), run = T < 0 ? 0 : sat((T - .60f) / .62f), head = run * run * (3 - 2 * run);
    float fade = T < 0 ? 0 : 1 - step3(1.45f, 2.2f, T), after = T >= 1.18f ? 1 - step3(3.1f, 3.9f, T) : 0, turn1 = T > 3.6f ? step3(3.6f, 4.2f, T) : 0;
    if (T >= .60f)
        th_x = T < 1.2f ? th_x : th_to;
    float white = T > .58f && T < .72f ? 1 - (T - .58f) / .14f : T > 1.16f && T < 1.42f ? .8f * (1 - (T - 1.16f) / .26f) : 0;
    // Far lightning keeps the sky alive between the strikes.
    float beat = lg_time * .37f, far = beat - floorf(beat) < .07f ? .6f * rand1((uint32_t)beat * 7 + (uint32_t)(lg_time * 22)) : 0, dim = 1 - .55f * charge * (T >= 0);
    int hk = MIN(TH_ROAD, (int)(head * TH_ROAD));
    Point lamp0 = T >= .6f && T < 2.2f ? th_road[hk] : P(th_x, .45f);
    float lampl = T >= .6f ? 1.5f * fade : .30f * charge + .1f, mx1 = -.12f + lg_px * -.03f, my1 = -.42f + lg_py * -.02f;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), y0 = lg_y(j), g = grain[j * GW + i], y = y0, wet = 0;
            if (y0 > TH_FLOOR) { // the flooded path shows everything twice
                float d = y0 - TH_FLOOR;
                wet = 1, y = TH_FLOOR - d * 2.6f + .03f * sinf(d * 70 - lg_time * 5 + x * 6) * (.3f + d * 3), x += .015f * sinf(d * 90 + lg_time * 4);
            }
            float X = x + lg_px * .03f, Y = y + lg_py * .02f, mr = hypotf(X - mx1, Y - my1), moon = step3(.435f, .415f, mr), ml = expf(-fmaxf(0, mr - .42f) * 1.9f);
            float cl = first ? (field[0][j * GW + i] = fbm(lg_x(i) * 1.3f + 7, lg_y(j) * 3.6f + 3)) : field[0][j * GW + i], cloud = step3(.42f, .72f, cl);
            Ink p = {.050f + .24f * ml + .16f * cloud * (.3f + ml) + far * .34f * cloud, .066f + .28f * ml + .18f * cloud * (.3f + ml) + far * .37f * cloud, .165f + .38f * ml + .24f * cloud * (.3f + ml) + far * .55f * cloud, 0, 0};
            if (moon > 0) {
                float crater = noise(X * 9 + 20, Y * 9 + 20), l = (1.02f - .26f * step3(.45f, .7f, crater)) * (1 - .30f * cloud);
                p.r = mixf(p.r, 1.0f * l, moon), p.g = mixf(p.g, .93f * l, moon), p.b = mixf(p.b, .80f * l, moon);
            }
            float dl = hypotf(x - lamp0.x, y - lamp0.y), lit = lampl * expf(-dl * 1.7f);
            for (int q = 0; q < 3; q++) { // three depths of cedars
                float pitch = .13f + .16f * q, sx = X + lg_px * .05f * q + 9, id = floorf(sx / pitch), c = (sx / pitch - id - .5f - .3f * (rand1((uint32_t)id * 3 + q * 71) - .5f)) * pitch, w = (.013f + .017f * q) * (.8f + .5f * rand1((uint32_t)id + q * 31)) * (1 + .25f * (Y + 1) * .5f);
                float gapx = fabsf(X - c - mx1) - (.60f + .04f * q);
                bool there = rand1((uint32_t)id * 5 + q * 17) > .26f && gapx > 0; // a clearing round the moon
                float twig = fmodf(Y * (3.1f - .5f * q) + 9 + rand1((uint32_t)id * 9 + q) * 3, 1), reach = w + (.055f + .035f * q) * twig * sat(.25f - Y) * (.6f + .6f * noise(sx * 40, Y * 20 + q * 9));
                bool trunk = fabsf(c) < w;
                if (there && (trunk || (fabsf(c) < reach && twig > .25f))) {
                    float f = c / w, l = .26f - .065f * q, r1 = sat((lamp0.x > x ? f : -f) * .5f + .6f) * lit * (1.1f + .3f * q), edge0 = trunk ? .8f + .4f * sat(mx1 > X ? f : -f) : .75f;
                    p = (Ink){l * .55f * edge0 + ml * .06f + 1.0f * r1, l * .72f * edge0 + ml * .08f + .70f * r1, l * 1.30f * edge0 + ml * .13f + .17f * r1, 0, trunk ? (g > .6f ? '|' : 0) : c < 0 ? '/' : '\\'};
                }
            }
            float mist = expf(-sq((y - .66f) / .20f)) * (.35f + .65f * noise(x * 2.2f + lg_time * .12f, y * 5));
            p.r += mist * (.12f + .30f * lit), p.g += mist * (.15f + .22f * lit), p.b += mist * (.26f + .06f * lit);
            p.r += lit * .10f, p.g += lit * .07f, p.b += lit * .015f;
            if (wet) {
                float d = y0 - TH_FLOOR, k = .62f - .7f * d + .12f * sinf(d * 80 - lg_time * 5 + x * 6);
                p.r = p.r * k + .018f, p.g = p.g * k + .026f, p.b = p.b * k + .055f, p.ch = k > .60f ? '~' : k < .38f ? '-' : p.ch;
            }
            p.r *= dim, p.g *= dim, p.b *= dim;
            p.d = .12f + .85f * fmaxf(p.r, fmaxf(p.g, p.b));
            lg_buf[j * GW + i] = p;
        }
    // The swordsman, his reflection, and the ghosts he leaves on the way.
    Ink rim = T >= .6f && fade > 0 ? (Ink){1.2f, .85f, .25f, 0, 0} : charge > .5f ? (Ink){1.1f, .85f, .30f, 0, 0} : (Ink){.50f, .60f, .85f, 0, 0};
    float rimx = fade > 0 && T > .6f ? lamp0.x : mx1, rimy = fade > 0 && T > .6f ? lamp0.y : my1, size = 1.06f, lift = .56f + .55f * charge * (T >= 0) + .5f * fade * (T > 1.1f);
    float face0 = th_dir * (T > 3.6f ? 1 - 2 * turn1 : 1), foot = TH_FLOOR + .10f;
    if (T < .62f || T >= 1.12f) {
        float dir = fabsf(face0) < .15f ? .15f : face0, slide = T >= 1.12f ? th_dir * -.22f * (1 - step3(1.12f, 1.5f, T)) : 0;
        th_man(th_x + slide, foot, dir, size, after, rimx, rimy, rim, .8f, 1.05f + .3f * lift, 1);
    }
    if (T >= .60f && fade > 0) {
        for (int n = 0; n < 5; n++) { // six strides, five ghosts
            float at = (n + .5f) / 5.6f;
            Point p = th_road[(int)(at * TH_ROAD)];
            if (at < head)
                th_man(p.x, p.y + .34f, th_dir, .62f, .8f, p.x, p.y - 1, (Ink){1.2f, .8f, .2f, 0, 0}, .9f, .9f, .34f * fade * step3(1.9f, .9f, T));
        }
        int seed = (int)(lg_time * 16);
        for (int n = 0; n < 6; n++) { // the road itself is one long bolt
            int a = n * TH_ROAD / 6, b = MIN(hk, (n + 1) * TH_ROAD / 6);
            if (b > a)
                for (int e = 0; e < 2; e++)
                    dm_bolt(th_road[a], th_road[b], .22f, seed * 5 + n * 3 + e * 50, (Ink){1.3f, e ? .80f : 1.15f, e ? .20f : .75f, .95f, 0}, fade, 2);
        }
        th_dragon(fminf(head * 1.02f, 1), fade);
    }
    if (charge > .2f) { // sparks crawl over him while he breathes in
        int seed = (int)(lg_time * 13), n0 = T >= 0 ? 11 : lg_rest > 3 ? 2 : 1;
        for (int n = 0; n < n0; n++) {
            float a = rand1(seed * 5 + n) * tau, r = .16f + .30f * rand1(seed * 3 + n * 7) * (1 + charge);
            Point o = P(th_x + (rand1(seed + n * 3) - .5f) * .5f, foot - .10f - .45f * rand1(seed + n * 11));
            dm_bolt(o, P(o.x + cosf(a) * r, fminf(o.y + sinf(a) * r, foot)), .55f, seed * 9 + n, (Ink){1.2f, .95f, .34f, .9f, 0}, .5f + .5f * charge, 1);
        }
        if (T >= 0)
            dm_glow(th_x, foot - .3f, .5f * charge, .40f * charge, .27f * charge, .04f * charge);
    }
    if (T > 1.14f && T < 1.75f) { // the cut arrives after he has
        float k = (T - 1.14f) / .61f, l = 1 - k;
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), h = (.050f * l + .004f) * (1 - sq(x / (side + .1f)));
            for (int j = lg_j(.30f + .06f * x * th_dir - h); j <= lg_j(.30f + .06f * x * th_dir + h); j++)
                dm_add(i, j, 1.5f * l, 1.35f * l, .9f * l, '=');
        }
    }
    for (int n = 0; n < 260; n++) { // rain; it hangs in the air while he breathes in
        float sp = 1.5f + 1.3f * rand1(n + 40), f = rand1(n) + lg_time * sp * .62f, y = (f - floorf(f)) * 2.2f - 1.1f, x = (rand1(n + 800 + (int)floorf(f) * 37) * 2 - 1) * (side + .2f) - y * .12f, l = .16f + .22f * rand1(n + 90);
        if (y > TH_FLOOR + .02f) {
            if (n % 3 == 0)
                dm_add(lg_i(x), lg_j(y), .10f, .13f, .18f, n & 1 ? 'o' : '.');
            continue;
        }
        float e = lampl * .5f * expf(-hypotf(x - lamp0.x, y - lamp0.y) * 1.6f);
        dm_add(lg_i(x), lg_j(y), l * .55f + e, l * .68f + e * .8f, l + e * .3f, '/');
        dm_add(lg_i(x + .012f), lg_j(y - .028f), l * .3f + e * .5f, l * .38f + e * .4f, l * .55f, '/');
    }
    for (int n = 0; n < 70 && T > 1.0f && T < 4; n++) { // embers settle on the water
        float a = (n + rand1(n)) / 70 * TH_ROAD, age = T - 1.0f - .3f * rand1(n + 3), l = sat(1 - age / 2.6f) * sat(age * 6);
        Point p = th_road[MIN(TH_ROAD, (int)a)];
        dm_add(lg_i(p.x + .08f * sinf(n + T * 2)), lg_j(fminf(p.y + .16f * age * age, TH_FLOOR + .1f)), 1.1f * l, .75f * l, .16f * l, l > .5f ? '*' : '.');
    }
    if (white > 0)
        for (int k = 0; k < GW * GH; k++)
            lg_buf[k] = lg_mix(lg_buf[k], (Ink){1.1f, .98f, .70f, 1, 0}, white * .85f);
    lg_show(.92f, .60f);
}

// ---- clash: two beams, one winner. The pointer leans on the point where they
// meet; a flick throws everything into it.
static float cl_at, cl_v, cl_t, cl_win;
static void cl_fighter(float x, float foot, float dir, float size, bool dark, float lx1, float ly1, float push, float dim, float cover) {
    float shake = .006f * sinf(lg_time * 47 + dir) * (1 + 2 * push), lean = .05f + .10f * push;
    x += shake;
#define FP(a, b) P(x + dir * size * ((a) + lean * (b)), foot - size * (b))
#define FS(a, b, r0, r1, c) dm_part(a, b, (r0) * size, (r1) * size, c, 0)
    Ink suit = dark ? (Ink){.86f, .86f, .96f, .8f, 0} : (Ink){1.0f, .42f, .10f, .75f, 0}, trim = dark ? (Ink){.42f, .16f, .58f, .6f, 0} : (Ink){.14f, .26f, .85f, .6f, 0};
    Ink skin = dark ? (Ink){.86f, .80f, 1.0f, .85f, 0} : (Ink){1.0f, .78f, .58f, .85f, 0}, hair = dark ? (Ink){.52f, .16f, .78f, .7f, 0} : (Ink){1.15f, .92f, .28f, .9f, 0}, boot = dark ? trim : (Ink){.12f, .14f, .34f, .5f, 0};
    FS(FP(0, .46f), FP(-.20f, .26f), .100f, .092f, suit), FS(FP(-.20f, .26f), FP(-.40f, .06f), .090f, .066f, suit), FS(FP(-.40f, .08f), FP(-.33f, .02f), .058f, .040f, boot);
    FS(FP(0, .46f), FP(.25f, .28f), .105f, .096f, suit), FS(FP(.25f, .28f), FP(.27f, .08f), .094f, .068f, suit), FS(FP(.27f, .08f), FP(.38f, .02f), .058f, .040f, boot);
    if (dark) // a cape that will not lie still
        for (int n = 0; n < 4; n++)
            FS(FP(-.02f, .78f), FP(-.46f - .12f * n - .05f * sinf(lg_time * 9 + n), .66f - .18f * n + .05f * sinf(lg_time * 11 + n * 2)), .070f, .050f, trim);
    FS(FP(0, .46f), FP(.02f, .70f), .098f, .150f, suit), FS(FP(-.05f, .47f), FP(.06f, .47f), .052f, .052f, trim);
    FS(FP(.02f, .74f), FP(.05f, .84f), .055f, .050f, skin), FS(FP(.06f, .90f), FP(.085f, .87f), .080f, .062f, skin);
    if (dark) {
        for (int n = 0; n < 2; n++)
            FS(FP(.02f + .07f * n, .95f), FP(-.12f + .10f * n, 1.18f), .036f, .006f, ((Ink){.95f, .90f, .78f, .9f, 0}));
        FS(FP(.02f, .94f), FP(.07f, .955f), .074f, .056f, hair);
    } else
        for (int n = 0; n < 9; n++) { // hair that stands straight up
            float a = .75f + n * .27f, l = .24f + .10f * sinf(n * 1.9f + 1) + .015f * sinf(lg_time * 21 + n);
            FS(FP(.045f + .03f * cosf(a), .945f), FP(.03f + cosf(a) * l * .85f, .94f + sinf(a) * l), .058f, .006f, hair);
        }
    for (int n = 0; n < 2; n++) { // both hands behind the beam
        float h = n ? .655f : .715f;
        FS(FP(.05f, .73f), FP(.25f, h - .03f), .072f, .056f, dark ? suit : skin), FS(FP(.25f, h - .03f), FP(.44f, .685f + (n ? -.03f : .03f)), .054f, .046f, n && !dark ? trim : skin);
    }
    dm_draw(lx1, ly1, dark ? (Ink){1.1f, .35f, .85f, 0, 0} : (Ink){.45f, .85f, 1.25f, 0, 0}, 1.0f + push, dim, cover);
    Point e = FP(.125f, .895f);
    lg_put(lg_i(e.x), lg_j(e.y), dark ? (Ink){1.2f, .15f, .2f, 1, '='} : (Ink){.05f, .55f, .50f, 1, '='});
#undef FP
#undef FS
}
static void clash(bool first) {
    float dt = lg_clock(first), side = PW / (float)PH, home = fmaxf(.75f, side - .42f), by = .07f, floor0 = .52f;
    if (first)
        cl_at = 0, cl_v = 0, cl_t = -1, cl_win = 1;
    if (cl_t < 0 && lg_flick(11, .7f)) {
        float d = tail[0].x - tail[6].x;
        cl_t = 0, cl_win = energy > .5f && fabsf(d) > .01f ? (d > 0 ? 1 : -1) : cl_at + .3f * sinf(lg_time) > 0 ? 1 : -1;
    }
    if (cl_t >= 0 && (cl_t += dt) > 5.2f)
        cl_t = -1, lg_rest = 0, cl_at = cl_v = 0;
    float T = cl_t, surge = T < 0 ? 0 : step3(0, .8f, T), boom = T < 0 ? 0 : fmaxf(0, T - .95f), calm = T < 0 ? 1 : step3(3.9f, 5.0f, T);
    float goal = T < 0 ? fmaxf(-.8f, fminf(.8f, lg_px * .62f)) + .055f * sinf(lg_time * 2.3f) + .03f * sinf(lg_time * 5.9f) : T < 3.4f ? cl_win * (home - .30f) : 0;
    cl_v += ((goal - cl_at) * (T < 0 ? 16 : 30) - cl_v * 5) * dt, cl_at += cl_v * dt;
    if (T > 3.4f)
        cl_at = 0, cl_v = 0;
    bool beams = T < 1.05f || T > 4.2f;
    float strong = T > 4.2f ? step3(4.2f, 5.0f, T) : 1, power = beams ? strong * (1 + .8f * surge * (T < 1.05f && T >= 0)) : 0;
    float Rb = boom > 0 ? 2.9f * (1 - expf(-boom * 1.5f)) : 0, heat = boom > 0 ? expf(-boom * .75f) * (1 - calm) : 0, bx0 = cl_win * (home - .25f);
    float jolt = (.004f + .016f * surge * (T >= 0 && T < 1) + .05f * expf(-boom * 2) * (boom > 0)) * strong, sx = jolt * sinf(lg_time * 71), sy = jolt * sinf(lg_time * 83 + 1);
    float R0 = (.155f + .02f * sinf(lg_time * 17) + .012f * sinf(lg_time * 41)) * strong * (1 + .7f * surge * (T >= 0)), hold = home - .30f;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i) + sx, y = lg_y(j) + sy, g = grain[j * GW + i], dx = x - cl_at, dy = y - by, r = hypotf(dx, dy) + .01f;
            float lb = power * (.95f / (1 + 7 * sq(dy) + 1.4f * sq(fmaxf(0, x - cl_at))) + .8f / (1 + 6 * r * r)) * .5f, lr = power * (.95f / (1 + 7 * sq(dy) + 1.4f * sq(fmaxf(0, cl_at - x))) + .8f / (1 + 6 * r * r)) * .5f;
            float db = hypotf(x - bx0, (y - floor0 * .7f) * 1.1f), lo = boom > 0 ? heat * 1.6f / (1 + .8f * sq(fmaxf(0, db - Rb))) : 0;
            // A storm sky that turns round the meeting point.
            float c2 = noise(x * 5 + 30 + lg_time * .2f, y * 9 + 30), top = 9;
            int far = -1;
            if (y > -.22f && y <= floor0) // mesas
                for (int q = 0; q < 2; q++) {
                    float X = x + lg_px * (.03f + .04f * q) + 11 * q + 20, h = floor0 - (.10f + .05f * q) - .42f * step3(.52f, .60f, noise(X * (1.7f + q), q * 7 + 3)) * (1 - .35f * q) - .04f * noise(X * 11, q);
                    if (y > h)
                        far = q, top = h;
                }
            Ink p = {0, 0, 0, 0, 0};
            if (far >= 0) {
                float l = .13f + .06f * far, st = fmodf((y + 2) / .045f, 1) < .3f ? .75f : 1, e = .35f + .65f * expf(-(y - top) * 9);
                p = (Ink){(l * .9f + (.42f * lr + .06f * lb + .7f * lo) * e) * st, (l * .62f + (.08f * lr + .28f * lb + .34f * lo) * e) * st, (l * .95f + (.28f * lr + .46f * lb + .10f * lo) * e) * st, 0, st < 1 ? '=' : 0};
            } else if (y <= floor0) { // a storm sky that turns round the meeting point
                float turn0 = .5f / (r + .3f) + lg_time * .10f, cs = cosf(turn0), sn = sinf(turn0), ux = (dx * cs - dy * sn) / r, uy = (dy * cs + dx * sn) / r, w = logf(r);
                float cl = step3(.34f, .80f, noise(ux * 2.2f + 20 + w * 1.5f, uy * 2.2f + 20 - w * 1.5f) * .7f + c2 * .3f), up = 1 - .35f * sat((floor0 - y) * .8f) * (1 - cl);
                p = (Ink){(.065f + cl * (.15f + .10f * lb + .62f * lr + .85f * lo) + .10f * lr) * up, .055f + cl * (.13f + .36f * lb + .13f * lr + .46f * lo) + .05f * lb, .130f + cl * (.22f + .66f * lb + .42f * lr + .16f * lo) + .12f * lb, 0, 0};
            }
            if (y > floor0) { // cracked ground, split under the clash
                float z = 1 / (y - floor0 + .10f), gx = (x + lg_px * .06f) * z * .55f, gz = z * 2.3f, k = noise(gx * 5 + 60, gz * 3), crack = expf(-sq((noise(gx * 2.6f + 90, gz * 1.9f) - .5f) * 26)), near = expf(-sq((x - cl_at) / .55f)) * power;
                float l = .15f + .13f * k, ub = lb * 1.1f, ur = lr * 1.1f;
                p = (Ink){l * (.75f + 2.4f * ur + .4f * ub + 4 * lo), l * (.55f + .5f * ur + 1.7f * ub + 2.1f * lo), l * (.72f + 1.7f * ur + 2.7f * ub + .5f * lo), 0, g > .8f ? '.' : 0};
                float hot = crack * (near * .9f + lo);
                p.r += hot * 1.0f, p.g += hot * .62f, p.b += hot * (.85f * (lo < .2f) + .1f), p.ch = crack > .5f ? (g > .5f ? '/' : '\\') : p.ch;
            }
            // The beams. Each one is fed from its own side and flows to the middle.
            for (int q = 0; q < 2 && power > .02f; q++) {
                float s = q ? 1 : -1, u = (x * s - cl_at * s), span = hold - cl_at * s, t = u / fmaxf(span, .02f); // 0 at the clash, 1 at the hands
                if (u < -.02f || t > 1.02f || span < .02f)
                    continue;
                float wide = (.052f + .035f * expf(-t * 7) + .030f * expf(-(1 - t) * 14)) * (1 + .7f * surge * (T >= 0) * (s * cl_win < 0 ? 1 : -.55f)) * (.90f + .10f * sinf(u * 30 + lg_time * 34)) * strong;
                float d = fabsf(dy) / wide, flow1 = noise(u * 7 + lg_time * 17 + q * 40, dy * 26 + 40), core = expf(-d * d * 1.5f), halo = expf(-d * .75f) * .40f, l = (core * (.85f + .5f * flow1) + halo * (.5f + flow1)) * strong;
                if (d < 5) {
                    p.r = mixf(p.r, 0, sat(core)) + l * (q ? 1.25f : .30f) + core * core * .55f, p.g = mixf(p.g, 0, sat(core)) + l * (q ? .28f : .82f) + core * core * .55f, p.b = mixf(p.b, 0, sat(core)) + l * (q ? .85f : 1.35f) + core * core * .45f;
                    if (d < 1.6f)
                        p.ch = flow1 > .62f ? '=' : flow1 < .35f ? '-' : 0;
                }
            }
            if (power > .02f) { // where they meet
                float rn = r < 1.4f ? noise(dx / r * 5 + 30 + fmodf(lg_time * 2.2f, 500), dy / r * 5 + 530 - fmodf(lg_time * 1.7f, 500)) : 0, ray = rn * rn * rn, rr = r / R0, core = expf(-rr * rr * 1.1f), halo = expf(-fmaxf(0, rr - .7f) * .85f) * (.25f + 2.0f * ray), mixl = sat(.5f + dx / (R0 * 2.4f));
                float l = halo * power;
                p.r += l * mixf(.35f, 1.1f, mixl) + core * 1.5f, p.g += l * mixf(.75f, .32f, mixl) + core * 1.4f, p.b += l * mixf(1.2f, .85f, mixl) + core * 1.5f;
                if (halo > .5f && rr > .8f && rr < 5)
                    p.ch = slope_glyph(dx, dy);
                float ring = lg_time * 1.1f, rk = (ring - floorf(ring)) * 1.9f, wv = expf(-sq((r - rk) * 16)) * .26f * (1 - rk / 1.9f) * power * c2;
                p.r += wv, p.g += wv, p.b += wv * 1.2f;
            }
            if (boom > 0 && calm < 1) { // the blast: a dome of light, then fire, then smoke
                float e = db / fmaxf(Rb, .01f), ux = (x - bx0) / (db + .01f), uy = (y - floor0) / (db + .01f), in = 0;
                if (e < 1.12f) {
                    in = sat((1.0f + .16f * (noise(ux * 6 + 20 + boom, uy * 6 + 20 - boom * 1.3f) - .5f) - e) * 14);
                    // Billows: folded noise that is carried outwards with the front.
                    float s0 = db * 3.0f - boom * 2.2f + 30, b0 = fabsf(noise(ux * 3 + 30 + s0, uy * 3 + 30) * 2 - 1), b1 = fabsf(noise(x * 7 - ux * boom * 3 + 60, y * 7 - uy * boom * 3 + 60) * 2 - 1), fold = sqrtf(b0) * .62f + sqrtf(b1) * .38f;
                    float k = heat * 1.5f * (.25f + 1.0f * fold) + .75f * heat * expf(-db * db * 1.6f), smoke = (.10f + .24f * fold);
                    Ink f = {fminf(1.05f, k * 1.5f) + smoke * .9f, fminf(.95f, k * k * .95f) + smoke * .62f, fminf(.75f, k * k * k * .50f) + smoke * .60f, 0, 0};
                    p = lg_mix(p, f, in * (1 - calm) * fminf(1, .45f + heat * 1.6f + .5f * fold));
                }
                float shell = expf(-sq((e - 1) * 16)) * expf(-boom * 1.1f);
                p.r += shell * 1.3f, p.g += shell * 1.05f, p.b += shell * .8f;
            }
            p.d = .12f + .85f * fmaxf(p.r, fmaxf(p.g, p.b));
            lg_buf[j * GW + i] = p;
        }
    // Aura, fighters and rock. The one who loses is swallowed by the dome.
    for (int q = 0; q < 2; q++) {
        float s = q ? 1 : -1, lost = T >= 0 && s == cl_win && boom > .02f ? 1 : 0, back = T > 4.0f ? step3(4.0f, 4.7f, T) : 0, cover = lost ? back : 1, push = T >= 0 && T < 1.05f ? surge : 0;
        if (cover < .02f)
            continue;
        float fx = s * home, foot = floor0 + .24f, size = .92f;
        for (int j = lg_j(foot - 1.35f); j <= lg_j(foot + .06f); j++)
            for (int i = lg_i(fx - .60f); i <= lg_i(fx + .60f); i++) { // flames pour off him
                float u = (lg_x(i) - fx) / .50f, v = (foot - lg_y(j)) / 1.30f, up = fmodf(lg_time * 3.6f, 900);
                float n = noise(u * 4 + 20 + q * 30, v * 3.2f - up + 920), f = noise(u * 11 + 60, v * 7 - up * 2.1f + 1920), w = (.30f + .62f * sinf(LG_PI * powf(sat(v), .62f))) * (.72f + .75f * n * (.3f + v));
                float e = w - fabsf(u), tongue = sat(e * 9) * (.22f + .78f * expf(-e * 5.5f)) * (.45f + .95f * f), top = sat((1.02f - v - .30f * n) * 7) * sat(v * 12 + .6f);
                float l = tongue * top * (.80f + .7f * push) * cover * (power > .02f ? 1 : .55f);
                if (l > .02f && (unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH) {
                    Ink c = q ? (Ink){1.05f, .24f, .95f, .8f, 0} : (Ink){1.2f, .80f, .18f, .8f, 0}, *p = &lg_buf[j * GW + i];
                    c = lg_lit(c, .45f + .75f * l), c.ch = f > .60f && e < .30f ? (u < 0 ? '/' : '\\') : 0;
                    *p = lg_mix(*p, c, l * 1.15f);
                }
            }
        cl_fighter(fx, foot, -s, size, q, boom > 0 && heat > .1f ? bx0 : cl_at, by, push, .75f + .30f * sat(power + heat), cover);
        if (power > .02f) // light held in the hands
            dm_glow(s * hold, by, .13f * strong, q ? 1.1f : .5f, q ? .45f : .95f, 1.2f);
    }
    int seed = (int)(lg_time * 15);
    for (int n = 0; n < (T >= 0 && T < 1.05f ? 12 : 5) && power > .3f; n++) {
        float a = rand1(seed * 7 + n) * tau, l = R0 * 1.2f + .55f * rand1(seed * 3 + n);
        dm_bolt(P(cl_at + cosf(a) * R0 * .7f, by + sinf(a) * R0 * .7f), P(cl_at + cosf(a) * l, by + sinf(a) * l), .5f, seed * 9 + n, cosf(a) < 0 ? (Ink){.6f, 1.05f, 1.35f, .9f, 0} : (Ink){1.3f, .65f, 1.1f, .9f, 0}, .85f, 1);
    }
    for (int n = 0; n < 90; n++) { // stones forget how to fall
        float z = .35f + .65f * rand1(n + 7), rise = rand1(n) + lg_time * (.05f + .09f * z) * (1 + .6f * power), f = rise - floorf(rise), x = (rand1(n + 300 + (int)rise * 41) * 2 - 1) * side, y = floor0 + .40f - f * 1.7f * z;
        if (boom > 0 && boom < 2.6f) { // until the blast throws them
            float dx = x - bx0, l = fmaxf(fabsf(dx), .1f), k = 1 - expf(-boom * 2);
            x += dx / l * k * (1.1f + z), y += -k * .6f * z + boom * boom * .35f;
        }
        float r = .010f + .028f * z * z * (n % 4 == 0 ? 1.7f : .7f), fade = sat(f * 6) * sat((1 - f) * 4), lb = .6f * power / (1 + 3 * sq(x - cl_at) + 3 * sq(y - by)) + heat * .5f;
        for (int j = lg_j(y - r); j <= lg_j(y + r); j++)
            for (int i = lg_i(x - r); i <= lg_i(x + r); i++) {
                float dx = lg_x(i) - x, dy = lg_y(j) - y;
                if (fabsf(dx) + fabsf(dy) * .8f > r * 1.15f || (unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
                    continue;
                float l = .20f + .9f * lb * (.6f + .4f * (dx * (cl_at - x) + dy * (by - y) > 0));
                lg_buf[j * GW + i] = lg_mix(lg_buf[j * GW + i], (Ink){l * (x < cl_at ? .75f : 1.05f), l * .78f, l * (x < cl_at ? 1.15f : .95f), .3f + l * .6f, "#%&@"[n & 3]}, fade);
            }
    }
    if (boom > 0 && boom < .22f)
        for (int k = 0; k < GW * GH; k++)
            lg_buf[k] = lg_mix(lg_buf[k], (Ink){1.2f, 1.12f, 1.0f, 1, 0}, .9f * (1 - boom / .22f));
    lg_show(.90f, .84f);
}
