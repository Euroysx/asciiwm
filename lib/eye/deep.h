// The deep sea: solid things are drawn into a small depth buffer of cells, `py`, and lit later.
// Same clock and units as legends.h (y down, screen height = -1..1).
typedef struct {
    float z, nx, ny, nz, r, g, b, u, v; // u runs along a part, v across it (-1..1)
    int id;
} PyHit;
static PyHit *py;
static float py_floor = 9; // parts are cut off below this height
static void py_clear(bool first) {
    if (first) {
        free(py);
        if (!(py = malloc((size_t)GW * GH * sizeof *py)))
            exit(1);
    }
    for (int k = 0; k < GW * GH; k++)
        py[k].z = -1e9f, py[k].id = 0;
}
// Parts with the same id melt into each other when their depths are close.
static void py_put(int i, int j, PyHit h, float melt) {
    PyHit *p = &py[j * GW + i];
    float d = h.z - p->z;
    if (melt > 0 && p->id == h.id && fabsf(d) < melt) {
        float w = .5f + .5f * d / melt, o = 1 - w, l;
        p->z = fmaxf(p->z, h.z) + melt * w * o * .5f;
        p->nx = p->nx * o + h.nx * w, p->ny = p->ny * o + h.ny * w, p->nz = p->nz * o + h.nz * w;
        l = 1 / (sqrtf(sq(p->nx) + sq(p->ny) + sq(p->nz)) + 1e-6f), p->nx *= l, p->ny *= l, p->nz *= l;
        p->r = p->r * o + h.r * w, p->g = p->g * o + h.g * w, p->b = p->b * o + h.b * w;
        if (d > 0)
            p->u = h.u, p->v = h.v;
    } else if (d > 0)
        *p = h;
}
static void py_cone(V3 a, V3 b, float ra, float rb, Ink c, int id, float u0, float melt) {
    float dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy + 1e-9f, l = sqrtf(l2), R = fmaxf(ra, rb);
    int i0 = MAX(0, lg_i(fminf(a.x, b.x) - R)), i1 = MIN(GW - 1, lg_i(fmaxf(a.x, b.x) + R));
    int j0 = MAX(0, lg_j(fminf(a.y, b.y) - R)), j1 = MIN(GH - 1, lg_j(fminf(py_floor, fmaxf(a.y, b.y) + R)));
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float x = lg_x(i) - a.x, y = lg_y(j) - a.y, t = sat((x * dx + y * dy) / l2), r = mixf(ra, rb, t);
            float ox = (x - dx * t) / r, oy = (y - dy * t) / r, q = ox * ox + oy * oy;
            if (q >= 1)
                continue;
            float nz = sqrtf(1 - q);
            py_put(i, j, (PyHit){a.z + (b.z - a.z) * t + r * nz, ox, oy, nz, c.r, c.g, c.b, u0 + t * l, (ox * -dy + oy * dx) / l, id}, melt);
        }
}
// Ellipsoid, turned by `ang` in the plane of the screen.
static void py_egg(V3 c0, float rx, float ry, float rz, float ang, Ink c, int id, float melt) {
    float R = fmaxf(rx, ry), cs = cosf(ang), sn = sinf(ang);
    int i0 = MAX(0, lg_i(c0.x - R)), i1 = MIN(GW - 1, lg_i(c0.x + R)), j0 = MAX(0, lg_j(c0.y - R)), j1 = MIN(GH - 1, lg_j(fminf(py_floor, c0.y + R)));
    for (int j = j0; j <= j1; j++)
        for (int i = i0; i <= i1; i++) {
            float dx = lg_x(i) - c0.x, dy = lg_y(j) - c0.y, x = (dx * cs + dy * sn) / rx, y = (dy * cs - dx * sn) / ry, q = x * x + y * y;
            if (q >= 1)
                continue;
            float w = sqrtf(1 - q), a = x / rx, b = y / ry, d = w / rz, l = 1 / sqrtf(a * a + b * b + d * d);
            a *= l, b *= l, d *= l;
            py_put(i, j, (PyHit){c0.z + rz * w, a * cs - b * sn, a * sn + b * cs, d, c.r, c.g, c.b, x, y, id}, melt);
        }
}
static V3 py_at(Point p, float z) { return (V3){p.x, p.y, z}; }
static float py_lit(const PyHit *h, float x, float y, float z) { // Lambert, for a direction that need not be unit
    return sat((h->nx * x + h->ny * y + h->nz * z) / (sqrtf(x * x + y * y + z * z) + 1e-5f));
}
// Outline and slope characters where a surface turns away from you.

// ---- angler: you are the light on the end of the line. All there is to see is
// what you happen to shine on.
#define AN_TEETH 19
static float an_t, an_near, an_open, an_glow;
static Point an_p, an_v, an_at;
static float an_lip(float u, bool low, float open) { // the grim curve of the mouth, in fish units
    float w = sqrtf(fmaxf(0, 1 - u * u)), droop = .20f * u * u * u * u + .10f * u * u;
    return .24f + droop + (low ? .46f * open + .02f : -.40f * open - .02f) * powf(w, .75f);
}
static void angler(bool first) {
    float dt = lg_clock(first), side = PW / (float)PH, t = lg_time;
    if (first) {
        an_t = -1, an_near = .3f, an_open = .5f, an_glow = 1, an_p = P(lg_px * .6f, lg_py * .5f), an_v = P(0, 0);
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++)
                field[0][k] = fbm(lg_x(i) * 1.2f + 8, lg_y(j) * 1.6f + 3);
    }
    if (an_t < 0 && lg_flick(12, .5f))
        an_t = 0, an_at = P(lg_px, lg_py);
    if (an_t >= 0 && (an_t += dt) > 4.2f)
        an_t = -1, lg_rest = 0;
    float T = an_t, lunge = T < 0 ? 0 : step3(0, .20f, T) * step3(1.7f, 1.25f, T), still = energy > .1f ? 0 : 1;
    // Hold still and it dares to come closer.
    an_near += ((T > 1.5f ? 0 : still) - an_near) * (1 - expf(-dt * (T > 1.5f ? 5 : still ? .30f : 1.3f)));
    float goalx = (T >= 0 && T < 1.7f ? an_at.x : lg_px * .74f), goaly = (T >= 0 && T < 1.7f ? an_at.y - .24f * 1.4f : lg_py * .55f + .02f), k = T >= 0 && T < .3f ? 130 : 2.4f, c0 = T >= 0 && T < .3f ? 20 : 2.6f;
    for (float left = dt; left > 0; left -= .02f) { // small steps: a stiff spring must not explode on a slow machine
        float h = fminf(left, .02f);
        an_v.x += ((goalx - an_p.x) * k - an_v.x * c0) * h, an_v.y += ((goaly - an_p.y) * k - an_v.y * c0) * h, an_p.x += an_v.x * h, an_p.y += an_v.y * h;
    }
    float want = T < 0 ? .46f + .10f * sinf(t * .8f) + .16f * an_near : T < .20f ? 1.25f : T < 1.45f ? -.045f : .40f;
    an_open += (want - an_open) * (1 - expf(-dt * (T >= 0 && T < .5f ? 26 : 2.5f)));
    float lure = T < 0 ? 1 : T < .27f ? 1 : T < 1.75f ? 0 : (T < 2.3f ? (rand1((int)(T * 17)) > .45f ? .9f : .1f) : 1), inside = T > .27f && T < 1.45f ? step3(1.45f, .5f, T) : 0;
    an_glow = lure * (.92f + .08f * sinf(t * 7) + .05f * sinf(t * 17));
    float shake = T > .24f ? .05f * expf(-(T - .24f) * 7) : 0, sc = (1.02f + .24f * an_near) * (1 + .28f * lunge), fx = an_p.x + shake * sinf(t * 91), fy = an_p.y + shake * sinf(t * 77 + 1) + .012f * sinf(t * .7f), open = an_open;
#define AF(u, v) P(fx + (u) * sc, fy + (v) * sc)
    py_clear(first);
    Ink bone0 = {.95f, 1.0f, .86f, .8f, 0};
    for (int row = 0; row < 2; row++) // needles, no two alike, that cannot all fit in one mouth
        for (int low = 0; low < 2; low++)
            for (int n = 0; n < AN_TEETH; n++) {
                float u = ((n + .5f + .5f * (rand1(n * 7 + low * 31 + row * 97) - .5f)) / AN_TEETH * 2 - 1) * (.93f - .05f * row), big = (.13f + .25f * rand1(n * 5 + low * 13 + row * 59) * (1 - .5f * u * u)) * (row ? .62f : 1), y0 = an_lip(u / .98f, low, open), lean = (rand1(n * 3 + low * 17 + row) - .5f) * .10f - .06f * u;
                Point a = AF(u * .86f, y0 + (low ? .02f : -.02f)), b = AF((u + lean) * .86f, y0 + (low ? -big : big));
                py_cone(py_at(a, row ? .20f : .44f), py_at(b, row ? .28f : .56f), .020f * sc, .004f, bone0, row ? 61 : 60, 0, 0);
            }
    for (int n = 0; n < 7; n++) { // barbels under the chin, each with a tiny lamp of its own
        float u = (n - 3) * .19f, y0 = an_lip(u, true, open) + .22f;
        Point o = AF(u * .86f, y0);
        for (int s = 1; s <= 7; s++) {
            float f = s / 7.f;
            Point p = AF(u * .86f + .05f * sinf(t * 1.1f + n + f * 3) * f - an_v.x * .10f * f, y0 + .26f * f * (.7f + .5f * rand1(n)));
            py_cone(py_at(o, .3f), py_at(p, .3f), .010f, .008f, (Ink){.50f, .34f, .40f, .6f, 0}, 62, 0, 0), o = p;
        }
        py_egg(py_at(o, .35f), .015f, .015f, .02f, 0, (Ink){.35f, .85f, 1.1f, 1, 0}, 63, 0);
    }
    Point stem = AF(0, -.50f), top = P(mixf(stem.x, lg_px, .45f) + .10f, fminf(stem.y, lg_py) - .42f), o = stem;
    for (int s = 1; s <= 26 && !(T > .24f && T < 1.7f); s++) {
        float f = s / 26.f, w = 1 - f;
        Point p = P(w * w * stem.x + 2 * w * f * top.x + f * f * lg_px, w * w * stem.y + 2 * w * f * top.y + f * f * (lg_py - .03f));
        py_cone(py_at(o, .8f), py_at(p, .8f), mixf(.022f, .008f, f), mixf(.022f, .008f, f), (Ink){.62f, .46f, .50f, .6f, 0}, 64, f, 0), o = p;
    }
    Point eyes[2] = {AF(-.60f, -.30f), AF(.60f, -.30f)};
    float shine = T > 1.0f && T < 1.9f ? .55f * step3(1.0f, 1.2f, T) * step3(1.9f, 1.6f, T) : .055f;
    for (int j = 0, q = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, q++) {
            float x = lg_x(i), y = lg_y(j), g = grain[q], dx = lg_px - x, dy = lg_py - y, d2 = dx * dx + dy * dy, light = an_glow * (1.55f / sq(1 + d2 * 3.6f) + .20f / (1 + d2 * 1.6f)), n0 = field[0][q];
            float deep = .030f * (1 - y) + .012f, ray = step3(.55f, .9f, noise((x + y * .35f) * 2.6f + 7, 3 + t * .03f)) * sat(-y * .9f) * .05f;
            Ink p = {.012f + deep * .4f + .10f * light * n0, .030f + deep * 1.5f + ray * 1.6f + .34f * light * n0, .062f + deep * 2.9f + ray * 2.4f + .38f * light * n0, 0, 0};
            float u = (x - fx) / sc, v = (y - fy) / sc, a = fabsf(u), s0 = u < 0 ? -1 : 1;
            float R = 1.02f + .05f * noise(u * 5 + 9, v * 5), body = sq(u / R) + sq((v - .08f) / (.92f + .16f * fmaxf(0, open) * (v > 0)));
            float mu = u / .90f, l0 = an_lip(mu, false, open), l1 = an_lip(mu, true, open);
            if (body < 1) {
                float dome = sqrtf(1 - body), wart = noise(u * 9 + 30, v * 9 + 30), wart2 = noise(u * 23 + 5, v * 23), nx = u * .9f / (dome + .35f), ny = v * .9f / (dome + .35f), ge = .03f;
                nx += (noise(u * 9 + 30 - ge * 9, v * 9 + 30) - noise(u * 9 + 30 + ge * 9, v * 9 + 30)) * 2.2f, ny += (noise(u * 9 + 30, v * 9 + 30 - ge * 9) - noise(u * 9 + 30, v * 9 + 30 + ge * 9)) * 2.2f;
                float dl = 0, lip0 = fmaxf(0, 1 - fminf(fabsf(v - l0), fabsf(v - l1)) * 11) * (a < .95f);
                float e = hypotf(a - .60f, v + .30f) / .185f, brow = expf(-sq((e - 1.25f) * 4));
                float ln = 1 / sqrtf(1 + nx * nx + ny * ny), lz = .28f;
                dl = sat((nx * dx + ny * dy + lz) * ln / sqrtf(d2 + lz * lz));
                float l = light * (.18f + 1.05f * dl) * (.62f + .55f * wart + .25f * wart2) * (1 + .7f * lip0 + .5f * brow);
                p = (Ink){.95f * l + .020f, .74f * l + .034f, .72f * l + .060f, 0, wart2 > .74f ? 'o' : 0};
                float scar = 9;
                for (int c1 = 0; c1 < 3; c1++) // somebody got away once
                    scar = fminf(scar, fabsf((u + .80f - c1 * .10f) - (v + .50f) * .55f) + .04f * sat(fabsf(v + .30f) - .30f) * 20);
                if (scar < .016f)
                    p = (Ink){1.25f * l, .82f * l, .80f * l, 0, '/'};
                float spot = noise(u * 17 + 70, floorf((v + 2) / .11f) * 9), line0 = fabsf(fmodf(v + 2, .11f) - .055f); // rows of cold little lamps, seen from far away
                if (line0 < .010f && spot > .72f && a > .35f && e > 1.4f && (v < l0 - .10f || v > l1 + .08f || a > .92f)) {
                    float b = (.16f + .20f * (.5f + .5f * sinf(t * 1.3f + u * 7 + v * 5))) * (1 - .6f * lunge);
                    p.r += b * .25f, p.g += b * .85f, p.b += b * 1.1f, p.ch = '.';
                }
                if (a < .90f && v > l0 && v < l1) { // the way in
                    float depth = sat(fminf(v - l0, l1 - v) * 5), rib = .5f + .5f * sinf(hypotf(u * .8f, (v - .28f) * 1.5f) * 34 - t * 1.2f), fl = light * (1 - .72f * depth);
                    p = (Ink){.62f * fl * (.4f + .7f * rib) + .010f, .16f * fl * (.4f + .6f * rib), .20f * fl * (.4f + .6f * rib) + .008f, 0, rib < .16f ? '(' : 0};
                    if (p.ch && u > 0)
                        p.ch = ')';
                }
                if (e < 1) { // milky, patient, and always on the light
                    Point ec = eyes[u > 0];
                    float gx1 = fmaxf(-.42f, fminf(.42f, (lg_px - ec.x) * .75f)), gy1 = fmaxf(-.40f, fminf(.40f, (lg_py - ec.y) * .75f)), ex = (a - .60f) * s0 / .185f - gx1, ey = (v + .30f) / .185f - gy1, r = hypotf(ex, ey), f = .5f + .5f * sinf(atan2f(ey, ex) * 17 + r * 6), lid = v + .30f < -.185f * (.42f - .16f * (a - .60f) / .185f) + .02f * sinf(a * 40), sph = sqrtf(1 - e * e);
                    float el = light * 1.15f * (.45f + .55f * sph) + shine * expf(-r * r * 2.5f);
                    p = r < .30f ? (Ink){.01f + shine * .5f, .02f + shine * 1.0f, .02f + shine * .8f, 0, shine > .2f ? '@' : ' '} : r < .66f ? (Ink){(.52f + .3f * f) * el, (.92f + .2f * f) * el, (.52f + .1f * f) * el, 0, f > .84f ? slope_glyph(ex, ey) : 0} : (Ink){.80f * el, .92f * el, .88f * el, 0, 0};
                    if (sq(ex + .22f) + sq(ey + .24f) < .012f && lure > .5f)
                        p = (Ink){.9f, 1.1f, 1.0f, 0, '*'};
                    if (lid)
                        p = (Ink){.50f * l + .01f, .40f * l + .01f, .42f * l + .015f, 0, '='};
                } else if (e < 1.14f)
                    p = lg_lit(p, .35f);
                if (inside > 0) { // your light, seen from outside, through flesh and between teeth
                    float r2 = sq(x - an_at.x) * 1.0f + sq((y - an_at.y) * 1.2f), w = inside * expf(-r2 * 5) * (.7f + .3f * sinf(t * 11));
                    p.r += .85f * w * (.5f + .6f * wart), p.g += .16f * w, p.b += .10f * w;
                    if (fabsf(v - l0) < .022f && a < .9f)
                        p.r += 1.0f * w, p.g += .9f * w, p.b += .55f * w;
                }
                float edge = sat((1 - body) * 9);
                p.r *= .3f + .7f * edge, p.g *= .3f + .7f * edge, p.b *= .3f + .7f * edge;
            }
            const PyHit *h = &py[q];
            if (h->z > -1e8f) {
                float pt = py_lit(h, dx, dy, .30f), l = light * (.25f + 1.0f * pt);
                if (h->id == 60 || h->id == 61) {
                    l *= h->id == 60 ? 1.35f : .7f;
                    p = (Ink){h->r * l + .010f, h->g * l + .022f, h->b * l + .028f, 0, h->nz > .8f && l > .5f ? 0 : slope_glyph(-h->ny, h->nx)};
                    if (inside > 0)
                        p.r += .10f * inside, p.g += .04f * inside;
                } else if (h->id == 63)
                    p = (Ink){.14f + .1f * sinf(t * 2 + x * 9), .60f, .85f, 0, '*'};
                else
                    l *= .9f, p = (Ink){h->r * l + .012f, h->g * l + .016f, h->b * l + .024f, 0, l > .25f ? slope_glyph(-h->ny, h->nx) : 0};
            }
            if (an_glow > .02f) {
                float r = sqrtf(d2), halo = an_glow * (.42f * expf(-r * 9) + .11f * expf(-r * 3.2f));
                p.r += halo * .42f, p.g += halo * 1.0f, p.b += halo * .86f;
            }
            p.d = .07f + .92f * fmaxf(p.r, fmaxf(p.g, p.b));
            if (g > .5f && p.d < .09f)
                p.d = .02f;
            lg_buf[q] = p;
        }
    for (int n = 0; n < 200; n++) { // marine snow
        float z = .4f + .6f * rand1(n + 9), x = fmodf(rand1(n) * 40 + .05f * sinf(t * .4f + n) - lg_px * .05f * z + .02f * t * z, 2 * side + .2f) - side - .1f, y = fmodf(rand1(n + 300) * 40 + t * .045f * z, 2.1f) - 1.05f, d2 = sq(x - lg_px) + sq(y - lg_py), l = an_glow * .95f / sq(1 + d2 * 7) + .045f;
        dm_add(lg_i(x), lg_j(y), l * .55f * z, l * .85f * z, l * .80f * z, l > .3f ? '*' : '.');
    }
    for (int n = 0; n < 34; n++) { // the ones that came to look, like you were meant to make them
        float w = .5f + .5f * rand1(n + 5), a = t * (.35f + .4f * rand1(n + 80)) * (n & 1 ? 1 : -1) + n * 2.4f, r = (.16f + .34f * rand1(n + 40)) * (1 + .15f * sinf(t * .9f + n)) + 2.6f * lunge + (1 - an_glow) * .4f, x = lg_px + cosf(a) * r * 1.25f, y = lg_py + sinf(a) * r * .8f + .02f * sinf(t * 3 + n), l = an_glow * w / (1 + 7 * (sq(x - lg_px) + sq(y - lg_py)));
        bool left = (n & 1 ? -sinf(a) : sinf(a)) < 0;
        if (l < .05f)
            continue;
        lg_put(lg_i(x), lg_j(y), (Ink){.75f * l, 1.0f * l, 1.1f * l, .95f, left ? '<' : '>'}), lg_put(lg_i(x) + (left ? 1 : -1), lg_j(y), (Ink){.45f * l, .75f * l, .85f * l, .8f, left ? '-' : '-'}), lg_put(lg_i(x) + (left ? 2 : -2), lg_j(y), (Ink){.4f * l, .6f * l, .7f * l, .7f, left ? '<' : '>'});
    }
    if (an_glow > .05f) { // the lure: a bead of light in a frill
        dm_glow(lg_px, lg_py, .075f, .85f * an_glow, 1.2f * an_glow, 1.0f * an_glow);
        for (int n = 0; n < 9; n++) {
            float a = n * tau / 9 + .3f * sinf(t * 1.7f + n), r = .055f + .020f * sinf(t * 2.3f + n * 2);
            lg_line(lg_px + cosf(a) * .02f, lg_py + sinf(a) * .02f, lg_px + cosf(a) * r, lg_py + sinf(a) * r, (Ink){.55f * an_glow, 1.05f * an_glow, .90f * an_glow, .8f, 0}, .7f);
        }
    }
    if (T > .22f && T < .30f)
        for (int q = 0; q < GW * GH; q++)
            lg_buf[q] = lg_mix(lg_buf[q], (Ink){.75f, 1.1f, 1.0f, 1, 0}, .55f * (1 - (T - .22f) / .08f));
#undef AF
    lg_show(1.0f, .90f);
}
