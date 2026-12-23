// Infinity castle. You fall for ever down a shaft whose four walls are stacked
// rooms, each with its own idea of "down". Every strum of an unseen biwa sends
// a wave along the shaft and the rooms slam into new places.
// One ray per character cell: walk a lattice of rooms, then test the bridges
// and lanterns hanging in the void. The shaft is hashed, so it never repeats.
#define IC_FAR 34   // rooms visible ahead
#define IC_LAT 16
#define IC_BACK 3   // and behind, for the corners of a hard turn
#define IC_ZL 1.6f  // room length along the shaft
#define IC_PROPS 96
static struct {
    float h;           // distance of the room front from the axis
    unsigned char style, up;
    float lit;
} ic_room[4][IC_LAT][IC_BACK + IC_FAR];
typedef struct {
    float lo[3], hi[3], shear; // y is measured from shear * x
    unsigned char kind, turned;
    float lit;
} IcProp;
static IcProp ic_prop[IC_PROPS];
static int ic_props;
static long ic_base;      // whole rooms already passed
static float ic_z;        // fraction of the current one
static float ic_time, ic_wave = 1e3f, ic_rest, ic_roll, ic_kick, ic_yaw, ic_pitch;
static int ic_epoch;
static float ic_step;     // tests set a fixed time step; 0 = wall clock
static float ic_rand(long a, int b, int c) {
    return rand1((uint32_t)a * 73856093u ^ (uint32_t)b * 19349663u ^ (uint32_t)c * 83492791u);
}
static char ic_stroke(float dx, float dy) { // glyph that runs along a screen direction
    float x = fabsf(dx), y = fabsf(dy);
    return y < x * .45f ? '-' : y > x * 2.1f ? '|' : dx * dy > 0 ? '\\' : '/';
}
// How much of a repeated line covers this cell; melts to an average far away.
static float ic_line(float x, float gap, float width, float px) {
    float d = fabsf(x - gap * floorf(x / gap + .5f)), c = sat((width * .5f + px * .5f - d) / px);
    return mixf(c, width / gap, sat(px * 2.2f / gap - .55f));
}
static float ic_front(int wall, int lat, long k, int epoch) {
    int turn = (epoch + (int)(ic_rand(k, lat, wall + 40) * 3)) / 3; // a third of the rooms move per strum
    float r = ic_rand(k, lat * 7 + wall, 900 + turn);
    return 2.6f + (r < .2f ? 0 : r < .5f ? .5f : r < .8f ? 1.1f : 1.9f) + .25f * ic_rand(k, lat, wall + 71);
}
static float ic_slam(float a) { // fast, a small overshoot, locked
    a = sat(a);
    return 1 - powf(1 - a, 3) * cosf(a * 7.5f);
}
static void ic_add(int turned, int kind, float x0, float x1, float y0, float y1, float z0, float z1, float shear, float lit) {
    if (ic_props < IC_PROPS && z1 > .05f)
        ic_prop[ic_props++] = (IcProp){{x0, y0, z0}, {x1, y1, z1}, shear, kind, turned, lit};
}
static void ic_layout(void) {
    for (int k = 0; k < IC_BACK + IC_FAR; k++) {
        long id = ic_base + k; // slot k holds room k - IC_BACK
        float moved = ic_slam((ic_wave - k + IC_BACK) * .11f);
        for (int w = 0; w < 4; w++)
            for (int l = 0; l < IC_LAT; l++) {
                float r = ic_rand(id, l, w + 5);
                ic_room[w][l][k].h = mixf(ic_front(w, l, id, ic_epoch - 1), ic_front(w, l, id, ic_epoch), moved);
                ic_room[w][l][k].style = r < .36f ? 0 : r < .70f ? 1 : r < .86f ? 2 : 3;
                ic_room[w][l][k].up = ic_rand(id / 3, l / 3, w + 11) * 3.99f;
                r = ic_rand(id, l, w + 21);
                ic_room[w][l][k].lit = r < .22f ? .34f : .80f + .55f * r; // a few rooms have gone dark
            }
    }
    // Things that hang in the void, one set per three rooms, near to far.
    ic_props = 0;
    for (long m = (ic_base) / 3; m <= (ic_base + IC_FAR) / 3; m++) {
        float z = ((m * 3 - ic_base) - ic_z) * IC_ZL + 1.2f, a = ic_rand(m, 1, 301), b = ic_rand(m, 2, 302), c = ic_rand(m, 3, 303);
        int turned = a > .5f;
        float side = b > .5f ? 1 : -1, slope = c < .3f ? 0 : (c - .65f) * 1.5f;
        float y = side * (1.75f + .5f * ic_rand(m, 4, 304)), wide = .30f + .22f * a;
        // The camera keeps within .7 of the axis: stairs must clear it.
        if (fabsf(y) - fabsf(slope) * .8f < 1.6f)
            y = side * (1.6f + fabsf(slope) * .8f);
        ic_add(turned, 0, -5, 5, y - .07f, y + .07f, z, z + wide * 2, slope, 1);
        float up = c > .5f ? 1 : -1;
        for (int e = 0; e < 2; e++) {
            float q = z + e * wide * 2;
            ic_add(turned, 1, -5, 5, up > 0 ? y + .07f : y - .37f, up > 0 ? y + .37f : y - .07f, q - .02f, q + .02f, slope, 1);
        }
        // A lantern on its cord, swaying.
        float lx0 = (ic_rand(m, 5, 305) - .5f) * 3.4f, ly0 = -side * (1.2f + .9f * ic_rand(m, 6, 306)), lz = z + 2.6f;
        lx0 += .10f * sinf(ic_time * .9f + m * 2.1f);
        ic_add(!turned, 2, lx0 - .13f, lx0 + .13f, ly0 - .19f, ly0 + .19f, lz - .13f, lz + .13f, 0, 1.2f);
        ic_add(!turned, 3, lx0 - .012f, lx0 + .012f, ly0 < 0 ? -5 : ly0 + .19f, ly0 < 0 ? ly0 - .19f : 5, lz - .012f, lz + .012f, 0, 1);
        // Now and then a whole room has come loose and turns up mid-air.
        if (ic_rand(m, 7, 307) > .45f) {
            float x = (ic_rand(m, 8, 308) > .5f ? 1 : -1) * (1.95f + .2f * sinf(ic_time * .35f + m)), v = (ic_rand(m, 9, 309) - .5f) * 2.2f;
            ic_add(turned, 4, x - .55f, x + .55f, v - .42f, v + .42f, z + 1.7f, z + 2.8f, 0, 1.1f);
            ic_add(turned, 5, x - .74f, x + .74f, v - .54f, v - .42f, z + 1.5f, z + 3.0f, 0, 1);
        }
    }
}
typedef struct {
    float r, g, b, d;
    char ch;
} IcInk;
static IcInk ic_wood(float l) { return (IcInk){.64f * l, .29f * l, .135f * l, .26f + .24f * l, 0}; }
static IcInk ic_paper(float l) { return (IcInk){1.30f * l, .80f * l, .29f * l, .42f + .54f * l, 0}; }
static void ic_over(IcInk *p, float cover, IcInk q, char ch) {
    p->r = mixf(p->r, q.r, cover), p->g = mixf(p->g, q.g, cover), p->b = mixf(p->b, q.b, cover);
    p->d = mixf(p->d, q.d, cover);
    if (cover > .5f)
        p->ch = ch;
}
// Paper screen: thin lattice inside a heavy frame. u, v in 0..1; aspect scales v.
static IcInk ic_shoji(float u, float v, float aspect, float px, float lit, char gu, char gv) {
    IcInk p = ic_paper(lit * (.86f + .22f * sat(1 - 2.2f * hypotf(u - .5f, v - .5f)))), w = ic_wood(.55f);
    ic_over(&p, .85f * ic_line(u, .25f, .022f, px), w, gv);
    ic_over(&p, .85f * ic_line(v * aspect, .2f, .022f, px), w, gu);
    w = ic_wood(.95f);
    ic_over(&p, ic_line(u, .5f, .05f, px), w, gv);
    return p;
}
static IcInk ic_tatami(float u, float v, float px, float lit, char gu, char gv) {
    IcInk p = {.62f * lit, .53f * lit, .25f * lit, .50f, 0};
    ic_over(&p, ic_line(u, .5f, .04f, px), (IcInk){.10f, .16f, .10f, .3f, 0}, gv);
    ic_over(&p, ic_line(v, 1, .05f, px), (IcInk){.10f, .16f, .10f, .3f, 0}, gu);
    return p;
}
static void castle(bool first) {
    static int64_t before;
    int64_t t0 = now();
    float dt = ic_step > 0 ? ic_step : first ? 0 : fminf((t0 - before) * 1e-6f, .1f);
    before = t0;
    alive = true;                          // this one never stands still
    pace = coast > 0 ? 22000 : 33000;      // 30 frames a second when left alone
    ic_time += dt, ic_rest += dt, ic_wave += dt * 26;
    if (first)
        ic_time = 3, ic_yaw = tail[0].x - .5f, ic_pitch = tail[0].y - .5f;
    // A flick strums the biwa. Left alone, it is strummed every few seconds.
    if ((energy > .55f && ic_rest > .9f) || ic_rest > 6.5f) {
        ic_epoch++, ic_wave = 0, ic_rest = 0, ic_kick = 1;
    }
    ic_kick *= expf(-dt * 3.2f);
    ic_z += dt * (.62f + 1.5f * coast + .8f * ic_kick) / IC_ZL * 1.35f;
    while (ic_z >= 1)
        ic_z -= 1, ic_base++, ic_wave -= 1;
    float ease = 1 - expf(-dt * 5);
    ic_yaw += ease * (tail[0].x - .5f - ic_yaw), ic_pitch += ease * (tail[0].y - .5f - ic_pitch);
    ic_roll = .42f * sinf(ic_time * .11f) + .22f * sinf(ic_time * .047f + 1) + .035f * ic_kick * sinf(ic_time * 38);
    ic_layout();

    // Camera: look where the pointer is, lean that way, roll slowly.
    float yaw = ic_yaw * 1.05f + .07f * sinf(ic_time * .21f), pitch = ic_pitch * .85f + .06f * sinf(ic_time * .17f + 2);
    float cy = cosf(yaw), sy = sinf(yaw), cp = cosf(pitch), sp = sinf(pitch), cr = cosf(ic_roll), sr = sinf(ic_roll);
    float F[3] = {sy * cp, sp, cy * cp}, A[3] = {cy, 0, -sy}, B[3] = {-sy * sp, cp, -cy * sp}, R[3], D[3];
    for (int e = 0; e < 3; e++)
        R[e] = A[e] * cr + B[e] * sr, D[e] = B[e] * cr - A[e] * sr;
    float ox = ic_yaw * .95f + .16f * sinf(ic_time * .31f), oy = ic_pitch * .95f + .16f * cosf(ic_time * .27f);
    const float lens = .86f, pix = CH * .75f * 2 * lens / PH; // size of a cell at distance 1

    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float px = ((i + .5f) * CW - PW * .5f) * 2 * lens / PH, py = ((j + .5f) * CH - PH * .5f) * 2 * lens / PH;
            float d[3] = {F[0] + R[0] * px + D[0] * py, F[1] + R[1] * px + D[1] * py, F[2] + R[2] * px + D[2] * py};
            for (int e = 0; e < 3; e++)
                if (fabsf(d[e]) < 1e-5f)
                    d[e] = 1e-5f;
            float o[3] = {ox, oy, ic_z}, q[3] = {d[0], d[1], d[2] / IC_ZL};
            int c[3], st[3], ax = 2, wall = 0, lat = 0, kk = 0;
            float tm[3], td[3], t = 0, hit = -1;
            for (int e = 0; e < 3; e++) {
                c[e] = (int)floorf(o[e]), st[e] = q[e] > 0 ? 1 : -1, td[e] = fabsf(1 / q[e]);
                tm[e] = ((q[e] > 0 ? c[e] + 1 : c[e]) - o[e]) / q[e];
            }
            bool facade = false;
            for (int n = 0; n < 90; n++) {
                int nx = tm[0] < tm[1] ? (tm[0] < tm[2] ? 0 : 2) : (tm[1] < tm[2] ? 1 : 2);
                float ux = fabsf(c[0] + .5f), uy = fabsf(c[1] + .5f), far = fmaxf(ux, uy);
                if (c[2] < -IC_BACK || c[2] >= IC_FAR)
                    break;
                if (far > 2.4f) {
                    int e = ux > uy || (ux == uy && ((c[2] + ic_base) & 1)) ? 0 : 1, s = c[e] >= 0 ? 1 : -1;
                    int w = e * 2 + (s > 0), l = MIN(MAX(c[!e] + IC_LAT / 2, 0), IC_LAT - 1);
                    float h = ic_room[w][l][c[2] + IC_BACK].h, p = s * (o[e] + q[e] * t);
                    wall = w, lat = l, kk = c[2];
                    if (far - .5f >= h || p >= h) {
                        hit = t, facade = ax == e;
                        break;
                    }
                    if (far + .5f > h && s * q[e] > 0) {
                        float tp = (h - s * o[e]) / (s * q[e]);
                        if (tp <= tm[nx]) {
                            hit = tp, ax = e, facade = true;
                            break;
                        }
                    }
                }
                t = tm[nx], tm[nx] += td[nx], c[nx] += st[nx], ax = nx;
            }
            float best = hit < 0 ? 1e6f : hit;
            // Bridges, lanterns, loose rooms. World z is measured from the camera.
            const IcProp *on = NULL;
            int side = 0;
            for (int n = 0; n < ic_props; n++) {
                const IcProp *b = &ic_prop[n];
                float reach = fmaxf(best * d[2], 0);
                if (b->lo[2] > reach + 3.4f)
                    break; // sets are sorted, near to far
                if (b->lo[2] > reach)
                    continue;
                int X = b->turned, Y = !b->turned;
                float O[3] = {o[X], o[Y] - b->shear * o[X], 0}, V[3] = {d[X], d[Y] - b->shear * d[X], d[2]};
                float in = 1e-3f, out = best;
                int face = -1;
                for (int e = 0; e < 3 && in < out; e++) {
                    float inv = 1 / (fabsf(V[e]) < 1e-6f ? 1e-6f : V[e]), a = (b->lo[e] - O[e]) * inv, z = (b->hi[e] - O[e]) * inv;
                    if (a > z) {
                        float swap = a;
                        a = z, z = swap;
                    }
                    if (a > in)
                        in = a, face = e;
                    out = fminf(out, z);
                }
                if (in >= out || face < 0)
                    continue;
                if (b->kind == 1) { // railing: posts and two bars, air between
                    float x = O[0] + V[0] * in, y = (O[1] + V[1] * in - b->lo[1]) / (b->hi[1] - b->lo[1]), w = pix * in;
                    float post = ic_line(x, .4f, .05f, w), bar = fmaxf(sat((.10f + w - fabsf(y - .93f)) / w * .5f), sat((.06f + w - fabsf(y - .5f)) / w * .4f));
                    if (fmaxf(post, bar) < .42f)
                        continue;
                }
                best = in, on = b, side = face;
            }
            IcInk ink = {0, 0, 0, .1f, 0};
#define GLYPH(e) ic_stroke(R[e] - px * F[e], D[e] - py * F[e])
            float w = pix * best; // cell size on the surface
            if (on) {
                int X = on->turned, Y = !on->turned;
                float p[3] = {o[X] + d[X] * best, o[Y] + d[Y] * best, d[2] * best};
                p[1] -= on->shear * p[0];
                float u = (p[0] - on->lo[0]) / (on->hi[0] - on->lo[0]), v = (p[1] - on->lo[1]) / (on->hi[1] - on->lo[1]), z = (p[2] - on->lo[2]) / (on->hi[2] - on->lo[2]);
                float dx = R[X] + on->shear * R[Y] - px * (F[X] + on->shear * F[Y]), dy = D[X] + on->shear * D[Y] - py * (F[X] + on->shear * F[Y]);
                char run = ic_stroke(dx, dy), deep = GLYPH(2), tall = GLYPH(Y);
                if (on->kind == 0) {
                    ink = side == 1 ? (IcInk){.92f, .50f, .22f, .62f, 0} : ic_wood(.8f);
                    if (side == 1) {
                        ic_over(&ink, ic_line(p[0], .21f, .06f, w), ic_wood(.42f), deep);
                        if (z < .09f || z > .91f)
                            ic_over(&ink, 1, ic_wood(1.6f), run);
                    } else
                        ink.ch = run, ink.r *= 1.5f, ink.g *= 1.4f;
                } else if (on->kind == 1) {
                    ink = (IcInk){.86f, .27f, .10f, .5f, v > .8f || (v > .42f && v < .6f) ? run : tall};
                } else if (on->kind == 2) {
                    ink = ic_paper(1.35f);
                    ink.ch = v < .14f || v > .86f ? '=' : 0;
                    if (ink.ch)
                        ink.r = .75f, ink.g = .2f, ink.b = .07f;
                    ink.d = .95f;
                } else if (on->kind == 3) {
                    ink = ic_wood(.7f), ink.ch = tall;
                } else if (on->kind == 4) {
                    float a = side == 0 ? z : u, b = side == 1 ? z : v;
                    ink = side == 1 ? ic_wood(.5f) : ic_shoji(a, b, .85f, w, on->lit, side == 0 ? deep : run, tall);
                    if (fminf(fminf(a, 1 - a), fminf(b, 1 - b)) < .06f)
                        ic_over(&ink, 1, ic_wood(1.2f), a < .06f || a > .94f ? tall : side == 0 ? deep : run);
                } else {
                    ink = (IcInk){.16f, .30f, .33f, .45f, 0};
                    if (side == 1)
                        ic_over(&ink, ic_line(p[0], .16f, .06f, w), (IcInk){.07f, .13f, .16f, .3f, 0}, deep);
                    else
                        ink = (IcInk){.95f, .42f, .13f, .6f, side == 0 ? deep : run};
                }
            } else if (hit >= 0) {
                int e = wall / 2, s = wall & 1 ? 1 : -1, L = !e;
                float P[3] = {o[0] + q[0] * hit, o[1] + q[1] * hit, o[2] + q[2] * hit};
                float u = P[L] - floorf(P[L]), v = sat(P[2] - kk), h = ic_room[wall][lat][kk + IC_BACK].h, lit = ic_room[wall][lat][kk + IC_BACK].lit;
                int up = ic_room[wall][lat][kk + IC_BACK].up, style = ic_room[wall][lat][kk + IC_BACK].style;
                char gl = GLYPH(L), gz = GLYPH(2), ge = GLYPH(e);
                if (facade) {
                    float edge = fminf(fminf(u, 1 - u), fminf(v, 1 - v) * IC_ZL), rim = .055f + w * .45f;
                    bool along_z = fminf(u, 1 - u) < fminf(v, 1 - v) * IC_ZL;
                    if (edge < rim)
                        ink = ic_wood(1.15f), ink.ch = along_z ? gz : gl;
                    else if (style == 1) { // open: look into the room itself
                        float dir[3] = {q[L], q[2] * IC_ZL, s * q[e]}, pos[3] = {u, v * IC_ZL, 0}, size[3] = {1, IC_ZL, 1.1f}, go = 1e6f;
                        int f = 2;
                        for (int a = 0; a < 3; a++) {
                            float len = ((dir[a] > 0 ? size[a] : 0) - pos[a]) / dir[a];
                            if (len < go && (a < 2 || dir[a] > 0))
                                go = len, f = a;
                        }
                        float g[3] = {pos[0] + dir[0] * go, pos[1] + dir[1] * go, pos[2] + dir[2] * go}, far = w + pix * go;
                        int floor_axis = up & 1, high = dir[f] > 0;
                        float lamp0 = 1.25f - .55f * hypotf(hypotf(g[0] - .5f, g[1] - .5f * IC_ZL), g[2] - .6f);
                        if (f == 2)
                            ink = ic_shoji(g[0], g[1] / IC_ZL, IC_ZL, far, lit * .95f, gl, gz);
                        else if (f == floor_axis && high == (up >> 1))
                            ink = ic_tatami(f ? g[0] : g[1], g[2], far, 1.5f * lamp0, f ? gl : gz, ge);
                        else if (f == floor_axis) {
                            ink = ic_wood(.55f * lamp0);
                            ic_over(&ink, ic_line(f ? g[0] : g[1], .27f, .06f, far), ic_wood(1.1f * lamp0), ge);
                        } else {
                            ink = ic_paper(.62f * lamp0);
                            ink.g *= .82f;
                            ic_over(&ink, ic_line(f ? g[0] : g[1], .54f, .05f, far), ic_wood(.5f), ge);
                        }
                    } else if (style == 0)
                        ink = ic_shoji(u, v, IC_ZL, w, lit, gl, gz);
                    else if (style == 2) { // slatted shutter with light behind it
                        ink = ic_paper(.42f * lit);
                        if (up & 1)
                            ic_over(&ink, ic_line(u, .125f, .07f, w), ic_wood(.62f), gz);
                        else
                            ic_over(&ink, ic_line(v * IC_ZL, .125f, .07f, w), ic_wood(.62f), gl);
                    } else
                        ink = ic_tatami(u, v * IC_ZL, w, .95f, gl, gz);
                } else { // flank of a room that sticks out
                    float depth = s * P[e] - h, a = ax == 2 ? u : v;
                    ink = ic_wood(.50f);
                    ic_over(&ink, ic_line(depth, .22f, .035f, w), ic_wood(.95f), ax == 2 ? gl : gz);
                    if (depth > .24f && depth < .72f && fabsf(a - .5f) < .33f)
                        ink = ic_shoji((a - .17f) * 1.5f, depth * 2, .5f, w * 1.5f, lit * .8f, ax == 2 ? gl : gz, ge);
                    if (depth < .07f + w * .5f)
                        ink = ic_wood(1.5f), ink.ch = ax == 2 ? gl : gz;
                    else if (fminf(a, 1 - a) < .04f + w * .4f)
                        ic_over(&ink, 1, ic_wood(.85f), ge);
                }
            }
            // The wave of a strum is a ring of light running away down the shaft.
            float deep = best > 1e5f ? 99 : best * d[2] / IC_ZL, ring = expf(-sq((deep - ic_wave) * .55f)) * (ic_wave < IC_FAR ? 1 : 0);
            float away = 1 - expf(-sq(best * .036f) - best * .012f), pool = expf(-(sq((i + .5f) * CW - mx) + sq((j + .5f) * CH - my)) / sq(PH * .17f));
            float gain = 1.06f + .70f * pool + .9f * ring + .12f * ic_kick;
            float cool = sat(best * .045f); // teal dusk between the near rooms and the gold beyond
            float core = expf(-(d[0] * d[0] + d[1] * d[1]) / fmaxf(d[2] * d[2], 1e-3f) * 9);
            float hr = .24f + .86f * core, hg = .125f + .64f * core, hb = .085f + .22f * core;
            Ink z = inked(mixf(ink.r * gain, hr, away), mixf(ink.g * gain * (1 - .06f * cool), hg, away), mixf(ink.b * gain + .035f * cool, hb, away), mixf(ink.d, .30f + .60f * core, away));
            if (ink.ch && away < .62f)
                z.ch = ink.ch;
            float top = fmaxf(z.r, fmaxf(z.g, z.b)); // burn to gold, never to white
            if (top > 1) {
                float a = sat((top - 1) * .5f);
                z.r = mixf(z.r / top, 1, a), z.g = mixf(z.g / top, .78f, a), z.b = mixf(z.b / top, .36f, a);
            }
            lay(i, j, z);
        }
}
