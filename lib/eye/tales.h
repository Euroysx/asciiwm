// Fourth set of character-cell scenes: small stories. Included by ascii.h after
// play.h; the helpers used here come from wild.h and play.h.
typedef struct {
    float r, g, b, d;
    char ch;
} Ink;
static Ink inked(float r, float g, float b, float d) { return (Ink){r, g, b, d, 0}; }
static void lay(int i, int j, Ink p) {
    tone(&p.r, &p.g, &p.b);
    cell(i, j, p.ch ? p.ch : shade(p.d, grain[j * GW + i]), p.r, p.g, p.b);
}
static Ink night_sky(float x, float y, int k, float top, float glow) {
    float v = y / PH;
    Ink p = inked(.030f + glow * .10f, .045f + .05f * v + glow * .14f, .105f + .13f * v * top + glow * .20f, .09f + .13f * v + glow * .2f);
    if (grain[k] > .986f) {
        float a = .25f + .7f * rand1(k + 3);
        p.ch = a > .75f ? '*' : a > .5f ? '+' : '.', p.r += a * .7f, p.g += a * .75f, p.b += a * .85f;
    }
    return p;
}
static float pointer_glow(float x, float y, float k) { return expf(-hypotf(x - mx, y - my) / PH * k); }

// ---- ufo: you fly it. Park the beam over a cow.
#define COWS 7
static struct {
    float x, y, v, a, spin, gone;
} cow[COWS];
static int cow_at(float x, float y, int id) { // 1 white, 2 black, 3 pink, 4 eye
    if (hypotf((x - .66f) / .045f, (y + .22f) / .045f) < 1)
        return 4;
    if (hypotf((x - .80f) / .085f, (y + .12f) / .085f) < 1 || (x > -.26f && x < -.06f && y > .20f && y < .33f))
        return 3;
    if (hypotf((x - .66f) / .17f, (y + .18f) / .145f) < 1)
        return y < -.24f ? 2 : 1;
    if (fabsf(x - .56f) < .035f && y > -.42f && y < -.26f)
        return 1;
    if (hypotf(x / .54f, y / .275f) < 1)
        return noise(x * 4.2f + id * 9 + 20, y * 5 + 7) > .56f ? 2 : 1;
    if (y > .12f && y < .54f && (fabsf(x + .38f) < .05f || fabsf(x + .22f) < .045f || fabsf(x - .22f) < .045f || fabsf(x - .37f) < .05f))
        return y > .47f ? 2 : 1;
    if (x < -.48f && x > -.60f && fabsf(y + .02f - (-.48f - x) * 1.8f) < .06f)
        return 2;
    return 0;
}
static float farm_y(float x) { return .800f + .020f * sinf(x * 2.6f + 1) + .008f * sinf(x * 7.7f); }
static void ufo(bool first) {
    static float ux, uy, uvx;
    float ax = PW / (float)PH, gx1 = mx / PH, gy1 = fminf(fmaxf(my / PH, .09f), .60f), size = .135f;
    if (first) {
        ux = gx1, uy = gy1, uvx = 0;
        for (int n = 0; n < COWS; n++) {
            cow[n].x = ax * (n + .55f) / COWS + .04f * (rand1(n) - .5f), cow[n].y = farm_y(cow[n].x) - size * .53f, cow[n].v = cow[n].a = cow[n].gone = 0, cow[n].spin = rand1(n + 9) > .5f ? 1 : -1;
        }
        cow[3].x = ux + .02f, cow[3].y = uy + .30f, cow[3].a = .5f;
    }
    float dx = gx1 - ux;
    uvx += (dx - uvx) * .35f;
    ux += dx * .22f, uy += (gy1 - uy) * .22f;
    if (fabsf(dx) + fabsf(gy1 - uy) > .0008f)
        alive = true;
    float tilt = fmaxf(-.32f, fminf(.32f, uvx * 1.6f)), reach = .085f + .06f * uy;
    for (int n = 0; n < COWS; n++) {
        float rest = farm_y(cow[n].x) - size * .53f, side = cow[n].x - ux;
        if (cow[n].gone > 0) { // it strolls back once you have flown on
            if (coast > 0 && (cow[n].gone += coast) > 60 && fabsf(side) > .35f)
                cow[n].gone = 0, cow[n].y = rest, cow[n].a = cow[n].v = 0;
            continue;
        }
        if (fabsf(side) < reach * (.35f + .65f * sat((cow[n].y - uy) / .5f)) && cow[n].y > uy) {
            cow[n].v += (-.0062f - cow[n].v) * .10f, cow[n].x -= side * .10f, cow[n].a += .028f * cow[n].spin, alive = true;
            if (cow[n].y < uy + .085f)
                cow[n].gone = 1;
        } else if (cow[n].y < rest || cow[n].v != 0) {
            cow[n].v += .0021f, alive = true;
        }
        cow[n].y += cow[n].v;
        if (cow[n].y >= rest) {
            cow[n].v = cow[n].v > .010f ? -cow[n].v * .36f : 0, cow[n].y = rest;
            cow[n].a = remainderf(cow[n].a, tau) * .6f;
            if (fabsf(cow[n].a) < .02f)
                cow[n].a = 0;
            else
                alive = true;
        }
    }
    float ct = cosf(tilt), st = sinf(tilt), blinkers = flow * 5;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float px = (i + .5f) * CW, py = (j + .5f) * CH, x = px / PH, y = py / PH, land = farm_y(x), g = grain[k];
            float mr = hypotf(x - ax * .84f, y - .19f), moon = step3(.082f, .076f, mr), ml = expf(-fmaxf(0, mr - .08f) * 5);
            Ink p = night_sky(px, py, k, 2.4f, ml * 1.3f);
            p.r += moon * .85f, p.g += moon * .82f, p.b += moon * .62f, p.d += moon * .7f;
            float hill = .70f - .055f * noise(x * 2.1f + 4, 2) - .018f * noise(x * 8, 7);
            if (y > hill)
                p = inked(.055f, .150f + .04f * g, .165f, .32f + .08f * g), p.ch = y - hill < .014f ? '^' : 0;
            // barn, windmill and fence
            float bx = x - ax * .135f, by = land - y;
            if (fabsf(bx) < .105f && by > 0 && by < .125f) {
                bool door = fabsf(bx) < .035f && by < .075f;
                p = door ? inked(.10f, .035f, .03f, .4f) : inked(.40f, .085f, .070f, .5f), p.ch = door ? (fabsf(fabsf(bx) - by * .47f) < .006f ? 'X' : 0) : (i % 4 == 0 ? '|' : 0);
            } else if (by >= .125f && by < .195f && fabsf(bx) < .118f - (by - .125f) * (by < .16f ? .9f : 2.0f))
                p = inked(.17f, .15f, .18f, .5f), p.ch = '=';
            if (hypotf(bx, by - .135f) < .012f)
                p = inked(1, .80f, .35f, .9f);
            float wx = x - ax * .70f, wy = land - y, blade = hypotf(wx, wy - .235f), wa = atan2f(wy - .235f, wx) + flow * 6;
            if (wy > 0 && wy < .235f && fabsf(fabsf(wx) - .022f * (1 - wy / .26f)) < .0042f)
                p = inked(.20f, .19f, .24f, .6f), p.ch = wx < 0 ? '/' : '\\';
            if (blade < .055f && fabsf(remainderf(wa, tau / 8)) < .20f)
                p = inked(.42f, .42f, .50f, .7f), p.ch = '*';
            if (y > land) {
                float t = (y - land) / (1 - land), row = powf(t, .6f) * 13, furrow = row - floorf(row);
                p = inked(.075f + .05f * furrow, .235f + .20f * furrow * (1 - t * .4f), .105f + .05f * furrow, .28f + .30f * furrow + .08f * g);
                p.ch = g > .80f ? '"' : g > .62f ? ',' : 0;
            }
            float post = fabsf(remainderf(x, .062f));
            if (by > 0 && by < .040f && x > ax * .28f && x < ax * .62f && (post < .004f || fabsf(by - .030f) < .005f || fabsf(by - .014f) < .005f))
                p = inked(.24f, .20f, .17f, .5f), p.ch = post < .004f ? '|' : '-';
            // tractor beam: bands climb towards the ship
            float bd = y - uy, wide = .034f + bd * .20f, inb = bd > .02f ? sat((wide - fabsf(x - ux - tilt * .1f)) * 60) : 0;
            if (inb > 0 && y < land + .035f) {
                float edge = expf(-(wide - fabsf(x - ux)) * 46), band = .5f + .5f * sinf(bd * 88 + flow * 52), l = inb * (.20f + .30f * edge + .20f * band) * (1.1f - bd * .7f);
                p.r += l * .50f, p.g += l * 1.10f, p.b += l * .72f, p.d += l * .8f;
                if (band > .93f)
                    p.ch = '-';
            }
            float pool = y > land - .01f ? expf(-sq((x - ux) / (.05f + (land - uy) * .20f)) - sq((y - land - .02f) / .04f)) * .6f : 0;
            p.r += pool * .4f, p.g += pool, p.b += pool * .6f, p.d += pool * .5f;
            for (int n = 0; n < COWS; n++) {
                float cx = x - cow[n].x, cy = y - cow[n].y;
                if (cow[n].gone > 0 || cx * cx + cy * cy > sq(size))
                    continue;
                float shrink = size * (.35f + .65f * sat((cow[n].y - uy) / .22f)), ca = cosf(cow[n].a), sa = sinf(cow[n].a);
                int what = cow_at((cx * ca + cy * sa) / shrink * (n & 1 ? 1 : -1), (cy * ca - cx * sa) / shrink, n);
                if (!what)
                    continue;
                float l = .72f + .4f * expf(-fabsf(x - ux) * 9);
                p = what == 1 ? inked(l * .95f, l * 1.0f, l * .95f, .9f) : what == 3 ? inked(l * 1.0f, l * .52f, l * .56f, .8f) : inked(.06f, .07f, .09f, what == 4 ? .1f : .45f);
            }
            // the ship: hull, rim lights and a glass dome with its pilot
            float sx = (x - ux) * ct + (y - uy) * st, sy = (y - uy) * ct - (x - ux) * st, hull = hypotf(sx / .150f, sy / (sy < 0 ? .030f : .036f)), dome = hypotf(sx / .062f, (sy + .012f) / .062f);
            if (dome < 1 && sy < -.012f) {
                float e = hypotf((fabsf(sx) - .013f) / .008f, (sy + .036f) / .011f), head = hypotf(sx / .027f, (sy + .034f) / .024f), shine = expf(-sq((sx + .028f) / .010f) - sq((sy + .045f) / .012f));
                p = inked(.12f + .35f * dome * dome, .34f + .5f * dome * dome, .42f + .55f * dome * dome, .35f + .4f * dome);
                if (head < 1 || (fabsf(sx) < .014f && sy > -.024f))
                    p = e < 1 ? inked(.02f, .03f, .03f, .1f) : inked(.42f, .95f, .36f, .85f);
                p.r += shine, p.g += shine, p.b += shine;
            }
            if (hull < 1) {
                float l = .42f + .55f * sat(-sy / .03f + .3f) * (1 - .4f * fabsf(sx) / .15f);
                p = inked(l * .78f, l * .84f, l * 1.0f, .35f + l * .6f);
                float lane = sx / .150f * 4.6f, la = fabsf(lane - roundf(lane));
                if (fabsf(sy - .004f) < .0085f && la < .24f) {
                    float on = .5f + .5f * sinf(roundf(lane) * 1.4f - blinkers * 4);
                    p = inked(.55f + .6f * on, .25f + .65f * on, .12f + .15f * on, .95f), p.ch = on > .5f ? '@' : 'o';
                } else if (fabsf(sy - .017f) < .006f)
                    p.ch = '=';
            }
            lay(i, j, p);
        }
}

// ---- sakura: be the wind under an old cherry tree.
#define PETALS 2600
static struct {
    float x, y, vx, vy, z;
} petal[PETALS];
static void bough(float x, float y, float a, float len, float wide, int depth, uint32_t id) {
    int n = (int)(len * PH / 4) + 1;
    for (int s = 0; s <= n; s++) {
        float t = s / (float)n, w = wide * (1 - .38f * t);
        a += (rand1(id + s * 3) - .5f) * .055f;
        x += cosf(a) * len / n, y += sinf(a) * len / n;
        int r = (int)ceilf(w * PH / CW) + 1;
        for (int o = -r; o <= r; o++)
            for (int q = -(r * CW / CH + 1); q <= r * CW / CH + 1; q++) {
                int i = (int)(x * PH / CW) + o, j = (int)(y * PH / CH) + q;
                if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
                    continue;
                float px = (i + .5f) * CW / PH - x, py = (j + .5f) * CH / PH - y;
                if (hypotf(px, py) < fmaxf(w, .0036f))
                    field[1][j * GW + i] = fmaxf(field[1][j * GW + i], .35f + .65f * sat(.5f - (px * sinf(a) - py * cosf(a)) / fmaxf(w, .004f) * .5f));
            }
        if (depth <= 2 && s % 3 == 0) { // blossom clouds round the twigs
            float R0 = .014f + .023f * rand1(id + s * 7 + 1), cx = x + (rand1(id + s * 7 + 2) - .5f) * .05f, cy = y + (rand1(id + s * 7 + 3) - .5f) * .045f;
            for (int j = MAX(0, (int)((cy - R0) * PH / CH)); j <= MIN(GH - 1, (int)((cy + R0) * PH / CH)); j++)
                for (int i = MAX(0, (int)((cx - R0) * PH / CW)); i <= MIN(GW - 1, (int)((cx + R0) * PH / CW)); i++) {
                    float px = ((i + .5f) * CW / PH - cx) / R0, py = ((j + .5f) * CH / PH - cy) / R0, r2 = px * px + py * py;
                    if (r2 < 1 && rand1(i * 911 + j * 77 + id) > r2 * .75f)
                        field[2][j * GW + i] = fmaxf(field[2][j * GW + i], .26f + .66f * sat(.50f - py * .62f + px * .25f) + .12f * rand1(i + j * 311));
                }
        }
    }
    if (!depth)
        return;
    int kids = depth > 3 ? 3 : 2 + (rand1(id + 77) > .45f);
    for (int q = 0; q < kids; q++) {
        float turn1 = (q - (kids - 1) * .5f) * (.62f + .35f * rand1(id + q * 5 + 40)) + (rand1(id + q + 50) - .5f) * .4f;
        float na = a + turn1;
        na += (sinf(na) > .1f ? -.28f : .05f) * (cosf(na) > 0 ? 1 : -1); // boughs level out rather than droop
        bough(x, y, na, len * (.66f + .20f * rand1(id + q + 60)), wide * .60f, depth - 1, id * 7 + q * 131 + 11);
    }
}
static void sakura(bool first) {
    const float ax = PW / (float)PH;
    if (first) {
        memset(field[1], 0, (size_t)GW * GH * 4), memset(field[2], 0, (size_t)GW * GH * 4);
        bough(ax * .130f, .93f, -1.40f, .25f, .034f, 5, 17);
        bough(ax * .137f, .71f, -.62f, .19f, .017f, 3, 74);
        for (int n = 0; n < PETALS; n++) {
            bool down = n % 3 == 0;
            petal[n].z = .5f + .5f * rand1(n + 70), petal[n].x = rand1(n) * (ax + .2f) - .1f, petal[n].y = down ? .865f + .13f * rand1(n + 8000) : rand1(n + 8000) * .95f, petal[n].vx = .0015f, petal[n].vy = 0;
        }
    }
    float gx0 = lx / PH, gy0 = ly / PH, gx1 = mx / PH, gy1 = my / PH, wx1 = gx1 - gx0, wy1 = gy1 - gy0, dt = sat(coast * 2.4f), cap = fminf(1, .07f / fmaxf(hypotf(wx1, wy1), 1e-4f));
    for (int n = 0; n < PETALS && dt > 0; n++) {
        typeof(&petal[0]) p = &petal[n];
        float dx = p->x - gx1, dy = p->y - gy1, w = expf(-(dx * dx + dy * dy) / .030f), floor0 = .865f + .125f * rand1(n + 300);
        // the wake pushes along the stroke and curls round it
        p->vx += (wx1 * cap * .30f - dy * w * .010f * (wx1 > 0 ? 1 : -1)) * w, p->vy += (wy1 * cap * .30f + dx * w * .010f * (wx1 > 0 ? 1 : -1) - .0010f * fabsf(wx1) * 20 * w) * w;
        bool resting = p->y >= floor0;
        float fall = resting ? 0 : .0021f * p->z + .0013f * sinf(flow * 9 + n), breeze = resting ? 0 : .0011f + .0016f * sinf(flow * 5 + n * .7f);
        p->vx += (breeze - p->vx) * .055f, p->vy += (fall - p->vy) * .055f;
        p->x += p->vx * dt * 1.5f, p->y += p->vy * dt * 1.5f;
        if (p->y > floor0)
            p->y = floor0, p->vy = 0, p->vx *= .8f;
        if (p->x > ax + .1f || p->x < -.1f || p->y < -.2f) // blown away: a new one leaves the tree
            p->x = ax * (.05f + .50f * rand1(n + (int)(flow * 90))), p->y = .12f + .4f * rand1(n + 5 + (int)(flow * 90)), p->vx = p->vy = 0;
    }
    float sx = ax * .765f, sy = .30f, par = (wake(5).x / W - .5f) * .03f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH, g = grain[k], low = sat(y / .68f), r = hypotf(x - sx, y - sy), disc = step3(.112f, .106f, r), glow = expf(-r * 2.6f), near = pointer_glow(x * PH, y * PH, 6);
            float wisp = first ? (field[0][k] = step3(.48f, .80f, fbm(x * 1.5f + 8, y * 11))) : field[0][k];
            Ink p = inked(.30f + .44f * low + glow * .26f + wisp * .10f, .22f + .30f * low + glow * .12f + wisp * .10f, .44f + .12f * low + glow * .02f + wisp * .10f, .34f + .24f * low + glow * .22f + wisp * .10f);
            p.r = mixf(p.r, 1.0f, disc), p.g = mixf(p.g, .36f, disc), p.b = mixf(p.b, .30f, disc), p.d += disc * .35f;
            // the mountain, its snow running down in tongues
            float fx = x - ax * .655f + par, peak = .285f + powf(fabsf(fx), .80f) * .62f - (fabsf(fx) < .035f ? .010f * cosf(fx * 60) - .012f : 0), depth = y - peak;
            if (depth > 0 && y < .72f) {
                float tongue = .085f + .075f * noise(fx * 34 + 60, 1) + .035f * noise(fx * 90 + 90, 5), snow = step3(tongue + .012f, tongue - .012f, depth), lit = .72f + .28f * sat(.5f + fx * 5), haze = sat((y - .40f) * 2.6f);
                p = inked(mixf(.25f, .95f, snow) * lit, mixf(.23f, .88f, snow) * lit, mixf(.42f, .98f, snow) * lit, mixf(.34f, .92f, snow) * lit);
                p.r = mixf(p.r, .78f, haze * .75f), p.g = mixf(p.g, .54f, haze * .75f), p.b = mixf(p.b, .62f, haze * .75f), p.d = mixf(p.d, .55f, haze * .6f), p.ch = !snow && g > .75f ? (fx > 0 ? '\\' : '/') : 0;
            }
            for (int q = 0; q < 3; q++) {
                float hill = .635f + .052f * q - .055f * noise(x * (2.4f + q) + q * 7 + par * (q + 2) * 4, 3) - .016f * noise(x * 24, q);
                if (y > hill)
                    p = inked(.42f - .13f * q, .29f - .070f * q, .44f - .10f * q, .46f - .06f * q + .08f * g), p.ch = y - hill < .016f && q == 2 ? '^' : 0;
            }
            // five-storey pagoda
            float hx = x - ax * .905f + par * 3, hy = .765f - y;
            if (hy > 0 && hy < .42f && fabsf(hx) < .11f) {
                int floor1 = (int)(hy / .062f);
                float in = hy / .062f - floor1, w = .058f - .0065f * floor1, eave = w * 1.75f - in * 0 - fabsf(in - .80f) * .085f;
                if (floor1 < 5 && in < .55f && fabsf(hx) < w)
                    p = inked(.42f, .10f, .12f, .5f), p.ch = fabsf(remainderf(hx, w * .5f)) < .004f ? '|' : 0, p = fabsf(fabsf(hx) - w * .5f) < .007f && in > .12f ? inked(1, .78f, .38f, .9f) : p;
                else if (floor1 < 5 && in >= .55f && fabsf(hx) < eave)
                    p = inked(.15f, .11f, .21f, .75f), p.ch = in < .72f ? '=' : hx < 0 ? '/' : '\\';
                else if (hy > .31f && fabsf(hx) < .0042f)
                    p = inked(.55f, .42f, .22f, .8f), p.ch = '|';
            }
            float lawn = .845f + .010f * sinf(x * 5) + .006f * noise(x * 30, 1);
            if (y > lawn) {
                float t = (y - lawn) / (1 - lawn);
                p = inked(.24f + .05f * t, .22f + .05f * g, .24f, .34f + .1f * g), p.ch = g > .72f ? '"' : g > .5f ? ',' : 0;
                float carpet = noise(x * 9, y * 26);
                if (carpet * .6f + g * .55f > .62f + .22f * fabsf(x / ax - .22f))
                    p = inked(.86f, .50f, .62f, .5f), p.ch = g > .5f ? '*' : '.';
            }
            if (field[1][k] > 0) {
                float l = field[1][k] * (.28f + near * .4f);
                p = inked(l * 1.05f + .03f, l * .70f + .02f, l * .68f + .05f, .35f + l), p.ch = g > .6f ? '|' : g > .4f ? '}' : 0;
            }
            if (field[2][k] > 0 && (field[1][k] == 0 || g > .35f)) {
                float l = field[2][k] * (1 + near * .5f);
                p = inked(l * 1.16f, l * .66f, l * .84f, l * .95f), p.ch = g > .86f ? '@' : g > .66f ? '&' : g > .45f ? '%' : g > .3f ? '*' : 0;
            }
            lay(i, j, p);
        }
    for (int n = 0; n < PETALS; n++) {
        float near = pointer_glow(petal[n].x * PH, petal[n].y * PH, 5), l = .74f + .26f * petal[n].z + near * .3f, sp = hypotf(petal[n].vx, petal[n].vy);
        put((int)floorf(petal[n].x * PH / CW), (int)floorf(petal[n].y * PH / CH), sp > .010f ? slope_glyph(petal[n].vx, petal[n].vy) : "*o',"[(n + (int)(flow * 8)) & 3], l * 1.0f, l * (.62f + .18f * rand1(n)), l * .80f);
    }
}

// ---- owl: it watches your firefly, and only the head turns.
static void owl(bool first) {
    static const float feather[] = {.74f, .52f, .32f}, horned[] = {.62f, .42f, .26f}, claw[] = {.95f, .78f, .42f};
    const float hr = PH * .172f, ox = PW * .5f, oy = PH * .37f;
    Point f = wake(3);
    float u = f.x * S - ox, v = f.y * S - oy, yaw = 1.05f * tanhf(u / PH * 1.5f), pitch = .70f * tanhf(v / PH * 1.4f), roll = .22f * sinf(yaw * 1.6f) * sat(fabsf(v) / PH * 3) * (v > 0 ? -1 : 1);
    float cy = cosf(yaw), sy = sinf(yaw), cp = cosf(pitch), sp = sinf(pitch), cr = cosf(roll), sr = sinf(roll), close0 = expf(-hypotf(u, v) / PH * 3.2f);
    float shut = powf(sat(sinf(flow * 7.5f) * 1.6f - .6f), 6) * sat(coast * 5), pupil = .185f - .085f * close0;
    clear_splats();
    // body: barred breast, folded wings
    const int m = 150;
    for (int a = 0; a <= m; a++)
        for (int b = 0; b <= m; b++) {
            float y = a * 2.f / m - 1, w = (b * 2.f / m - 1) * 1.5708f, wide = sqrtf(fmaxf(0, 1 - y * y)) * (1 + .10f * y), x = sinf(w) * wide, z = cosf(w) * wide;
            V3 p = {ox + x * hr * 1.10f, PH * .645f + y * PH * .235f, z * hr * .8f}, n = {x, y * .6f, z};
            float l = 1 / sqrtf(n.x * n.x + n.y * n.y + n.z * n.z + 1e-4f);
            n = (V3){n.x * l, n.y * l, n.z * l};
            bool wing = fabsf(x) > .60f - .16f * y;
            float row = y * 13 + (wing ? 0 : fabsf(sinf(x * 13)) * .55f), e = row - floorf(row), lane = fabsf(sinf((x + (int)floorf(row) % 2 * .06f) * 26)), g = wing ? .60f + .50f * e * lane : (e < .34f ? .55f : 1.22f) + .08f * lane, col[3];
            for (int q = 0; q < 3; q++)
                col[q] = wing ? feather[q] * 1.0f : mixf(feather[q], (const float[]){1.0f, .90f, .72f}[q], .72f);
            dab(p, n, col, g);
        }
    const int hm = 128;
#define TURN(X, Y, Z)                                                                               \
    ({                                                                                              \
        float X1 = (X) * cr - (Y) * sr, Y1 = (X) * sr + (Y) * cr, X2 = X1 * cy + (Z) * sy, Z2 = -X1 * sy + (Z) * cy; \
        (V3){X2, Y1 * cp + Z2 * sp, -Y1 * sp + Z2 * cp};                                             \
    })
    for (int a = 0; a <= hm; a++) {
        float t = a * 3.14159f / hm, ly0 = cosf(t), s = sinf(t);
        int o = 3 + (int)(2 * hm * s);
        for (int b = 0; b < o; b++) {
            float w = b * tau / o, lx0 = s * cosf(w), lz = s * sinf(w);
            V3 n = TURN(lx0, ly0, lz);
            if (n.z < -.12f)
                continue;
            V3 p = {ox + n.x * hr * 1.10f, oy + n.y * hr * .90f, n.z * hr + hr * 1.3f};
            float ex = fabsf(lx0) - .385f, ey = ly0 + .06f, r = hypotf(ex, ey), aa = atan2f(ey, ex), col[3] = {feather[0], feather[1], feather[2]}, gain = .60f + .45f * noise(lx0 * 13 + 30, ly0 * 13 + lz * 6 + 30);
            if (lz > .12f && r < .56f) { // facial disk
                float ray = .74f + .30f * sinf(aa * 30 + r * 6);
                col[0] = 1.0f, col[1] = .86f, col[2] = .66f, gain = ray * (r > .49f ? .28f : 1.0f - .4f * sat((r - .3f) * 3));
            }
            float brow = ly0 + .30f + fabsf(lx0) * .62f;
            if (lz > .1f && fabsf(brow) < .075f && fabsf(lx0) < .72f)
                col[0] = 1.05f, col[1] = .98f, col[2] = .86f, gain = 1.12f;
            float bk = fabsf(lx0) / (.105f * (1 - sat((ly0 - .02f) / .36f)) + .001f);
            if (lz > .1f && bk < 1 && ly0 > .02f && ly0 < .38f)
                col[0] = .72f, col[1] = .56f, col[2] = .26f, gain = 1.0f - .35f * bk, p.z += hr * .3f;
            float look0 = .052f;
            if (lz > .1f && r < .29f) {
                float qx = lx0 - (lx0 > 0 ? .385f : -.385f) - look0 * sinf(yaw) * 1.1f, qy = ey - look0 * sinf(pitch) * 1.1f, pr = hypotf(qx, qy);
                float lid = -.29f + .58f * shut;
                if (ey < lid)
                    col[0] = .72f, col[1] = .52f, col[2] = .34f, gain = .8f;
                else {
                    float iris = r > .262f ? 0 : pr < pupil ? 0 : 1, gl = expf(-sq((qx + .070f) / .036f) - sq((qy + .080f) / .036f)) * 1.5f, l = iris * (.78f + .22f * sinf(aa * 42) + .25f * sat(1 - (pr - pupil) * 9)) * (.85f + .35f * close0);
                    splat(p.x, p.y, p.z + 4, fminf(1, l * 1.10f + gl), fminf(1, l * .66f + gl), fminf(1, l * .10f + gl), l * .9f + gl + .03f);
                    continue;
                }
            }
            dab(p, n, col, gain * 1.32f);
        }
    }
    for (int side = -1; side <= 1; side += 2)
        for (int q = 0; q < 4; q++) {
            V3 a = TURN(side * (.36f + .10f * q), -.80f, .25f), b = TURN(side * (.62f + .08f * q), -1.14f, .12f), d = TURN(side * (.92f - .03f * q), -1.48f + .10f * q, -.05f);
#define AT(v) ((V3){ox + (v).x * hr * 1.10f, oy + (v).y * hr * .90f, (v).z * hr + hr * 1.2f})
            horn(AT(a), AT(b), AT(d), hr * .10f, 2, q & 1 ? horned : feather, .82f + .12f * q);
#undef AT
        }
#undef TURN
    for (int side = -1; side <= 1; side += 2)
        for (int q = -1; q <= 1; q++) {
            float fx = ox + side * hr * .44f + q * hr * .15f;
            horn((V3){fx, PH * .852f, 300}, (V3){fx + q * 3, PH * .872f, 320}, (V3){fx + q * 4, PH * .905f, 310}, 7, 3, claw, .85f);
        }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, X = x / PH, Y = y / PH, g = grain[k], mr = hypotf(x - PW * .5f, y - PH * .40f) / PH, moon = step3(.372f, .364f, mr), ml = expf(-fmaxf(0, mr - .36f) * 4.2f), near = pointer_glow(x, y, 6);
            Ink p = night_sky(x, y, k, 1.2f, ml * .9f);
            if (moon > 0) {
                float crater = first ? (field[5][k] = fbm(X * 5 + 3, Y * 5 + 9)) : field[5][k], l = .84f - .30f * step3(.46f, .66f, crater);
                p = inked(l * .80f, l * .86f, l * .92f, l * .75f);
            }
            // branches and needles frame the moon
            float limb = .895f + .020f * sinf(X * 3.1f) + .010f * noise(X * 16, 3), thick = .020f + .008f * noise(X * 5, 8);
            if (fabsf(Y - limb) < thick) {
                float s = (Y - limb) / thick, l = .16f + .24f * sat(-s) + near * .3f;
                p = inked(l * 1.0f, l * .74f, l * .56f, .3f + l), p.ch = g > .55f ? '~' : g > .35f ? '=' : 0;
            }
            for (int q = 0; q < 2; q++) {
                float bx = q ? PW / (float)PH - X : X, by = Y - (q ? .12f : .20f) - bx * .28f, tuft = fabsf(by) - .060f * sat(1.0f - bx * 2.1f) * (.45f + .85f * noise(bx * 46, q * 5 + floorf(by * 60)));
                if (tuft < 0 && bx < .47f)
                    p = inked(.030f + near * .16f, .085f + .05f * g + near * .17f, .070f + near * .04f, .30f + .2f * g), p.ch = g > .5f ? (by > 0 ? '\\' : '/') : g > .25f ? '*' : 0;
            }
            if (field[0][k] > -1e8f)
                p = inked(field[1][k], field[2][k], field[3][k], field[4][k]);
            else
                p.r += near * .22f, p.g += near * .24f, p.b += near * .05f, p.d += near * .2f;
            float r = hypotf(x - mx, y - my), core = expf(-sq(r / 10)), aura = expf(-sq(r / 30));
            p.r += core + aura * .55f, p.g += core + aura * .62f, p.b += core * .5f + aura * .10f, p.d += core + aura * .5f;
            lay(i, j, p);
        }
    int fi = mx / CW, fj = my / CH, flap = (int)(flow * 40) & 1;
    put(fi - 1, fj - flap, flap ? '\\' : '-', .9f, .95f, .6f), put(fi + 1, fj - flap, flap ? '/' : '-', .9f, .95f, .6f);
}

// ---- astronaut: adrift on a tether; tug it about with the pointer.
static void astronaut(bool first) {
    static const float suit[] = {.96f, .97f, 1.02f}, grey[] = {.50f, .54f, .62f}, red[] = {1.05f, .22f, .16f}, hose[] = {.95f, .80f, .36f};
    static float ax, ay, avx, avy, ang, spin1;
    if (first)
        ax = mx - PH * .06f, ay = my + PH * .10f, avx = avy = spin1 = 0, ang = -.30f;
    float dx = mx - ax, dy = my + PH * .06f - ay, far = hypotf(dx, dy), pull = far > PH * .10f ? .0042f * (far - PH * .10f) / far : 0;
    avx = (avx + dx * pull) * .945f, avy = (avy + dy * pull) * .945f;
    spin1 = (spin1 + (avx * .00022f) - .0011f * sinf(ang + .30f)) * .965f;
    if (hypotf(avx, avy) < .06f && fabsf(spin1) < .00035f && fabsf(sinf((ang + .30f) * .5f)) < .02f)
        avx = avy = spin1 = 0;
    else
        alive = true;
    ax += avx, ay += avy, ang += spin1;
    const float s = PH * .064f, swing = fmaxf(-1, fminf(1, avx * .06f)), lift = fmaxf(-1, fminf(1, avy * .06f)), wave = .30f * sinf(flow * 9);
    V3 X = {cosf(ang), sinf(ang), 0}, Y = {-sinf(ang), cosf(ang), 0}, Z = {0, 0, 1}, c0 = {ax, ay, 0};
#define JOINT(a, b, d) add3(add3(add3(c0, X, s * (a)), Y, s * (b)), Z, s * (d))
#define SIZE(v, a) add3((V3){0}, v, s * (a))
    clear_splats();
    horn(JOINT(-.6f, .2f, -1.1f), (V3){ax * .55f, ay + PH * .24f - avy * 3, -200}, (V3){-30, PH * .10f, -300}, 5.5f, 5, hose, .85f);
    blob(JOINT(0, -.25f, -.75f), SIZE(X, 1.28f), SIZE(Y, 1.45f), SIZE(Z, .55f), grey, .95f);
    blob(JOINT(0, 0, 0), SIZE(X, 1.05f), SIZE(Y, 1.32f), SIZE(Z, .85f), suit, .95f);
    for (int e = -1; e <= 1; e += 2) {
        V3 sh = JOINT(e * .95f, -.75f, .1f), el = JOINT(e * 2.05f, (e > 0 ? -1.05f + wave : -.05f) - lift * .5f, .5f), ha = JOINT(e * (e > 0 ? 2.25f : 2.35f) - swing * .4f, (e > 0 ? -2.30f + wave : .95f) - lift, .7f);
        horn(sh, add3(add3((V3){0}, sh, .5f), el, .5f), el, s * .46f, s * .38f, suit, .95f);
        horn(el, add3(add3((V3){0}, el, .5f), ha, .5f), ha, s * .39f, s * .32f, suit, 1.0f);
        blob(add3(add3((V3){0}, el, .45f), ha, .55f), SIZE(X, .40f), SIZE(Y, .12f), SIZE(Z, .45f), red, 1);
        blob(ha, SIZE(X, .40f), SIZE(Y, .42f), SIZE(Z, .40f), grey, 1.25f);
        V3 hip = JOINT(e * .50f, 1.0f, 0), kn = JOINT(e * .82f - swing * .7f, 2.25f - lift * .3f, .55f), ft = JOINT(e * .72f - swing * 1.5f + (e > 0 ? .1f : -.2f), 3.45f - lift * .4f, e > 0 ? -.1f : .3f);
        horn(hip, add3(add3((V3){0}, hip, .5f), kn, .5f), kn, s * .56f, s * .47f, suit, .92f);
        horn(kn, add3(add3((V3){0}, kn, .5f), ft, .5f), ft, s * .48f, s * .40f, suit, .95f);
        blob(add3(ft, Y, s * .22f), SIZE(X, .50f), SIZE(Y, .32f), SIZE(Z, .72f), grey, 1.1f);
        blob(kn, SIZE(X, .50f), SIZE(Y, .20f), SIZE(Z, .52f), red, .9f);
    }
    blob(JOINT(0, -.05f, .72f), SIZE(X, .56f), SIZE(Y, .40f), SIZE(Z, .22f), grey, 1.15f);
    V3 head = JOINT(0, -2.02f, .1f);
    blob(head, SIZE(X, 1.10f), SIZE(Y, 1.06f), SIZE(Z, 1.0f), suit, 1.02f);
    for (int k = 0; k < 6; k++) {
        V3 q = JOINT(-.34f + .34f * (k % 3), -.15f + .24f * (k / 3), 1.2f);
        for (int z = -1; z <= 1; z++)
            splat(q.x + z * 4, q.y, q.z + 60, k == 1 ? 1 : .25f, k == 4 ? 1 : k == 1 ? .25f : .75f, k == 2 ? 1 : .35f, .8f);
    }
    // gold visor mirrors the planet, the stars and your light
    for (int a = -46; a <= 46; a++)
        for (int b = -46; b <= 46; b++) {
            float p = a / 46.f, q = b / 46.f, r2 = p * p + q * q;
            if (r2 > 1)
                continue;
            float z = sqrtf(1 - r2);
            V3 at = add3(add3(add3(head, X, s * .84f * p), Y, s * (.70f * q + .02f)), Z, s * (.62f + .62f * z));
            float wx1 = p * X.x + q * Y.x, wy1 = p * X.y + q * Y.y, sea = step3(.18f, .26f, wy1 + .18f * wx1 * wx1), rim = expf(-sq((wy1 + .18f * wx1 * wx1 - .18f) * 13)), dxl = mx - head.x, dyl = my - head.y, dl = hypotf(dxl, dyl) + PH * .12f, hot = expf(-(sq(wx1 - dxl / dl * .72f) + sq(wy1 - dyl / dl * .72f)) * 34);
            float l = .20f + .26f * (1 - q) * .5f + .20f * r2;
            splat(at.x, at.y, at.z + 40, fminf(1, l * 1.25f + sea * .05f + rim * .35f + hot), fminf(1, l * .78f + sea * .22f + rim * .55f + hot), fminf(1, l * .22f + sea * .55f + rim * .80f + hot * .9f), fminf(1, l + sea * .3f + rim * .5f + hot));
        }
#undef JOINT
#undef SIZE
    float drift1 = flow * .05f, R0 = 2.35f, pxc = PW * .56f / PH, pyc = .74f + R0;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, X1 = x / PH - pxc, Y1 = y / PH - pyc, r = hypotf(X1, Y1), up = r - R0, g = grain[k], near = pointer_glow(x, y, 6);
            Ink p = inked(.012f, .014f, .030f, .04f);
            float milky = step3(.45f, .85f, noise(x / PH * 3 + y / PH * 2, y / PH * 5 - x / PH * 2)) * expf(-sq((y / PH - .52f + x / PH * .30f) * 3.4f));
            p.r += milky * .10f, p.g += milky * .10f, p.b += milky * .19f, p.d += milky * .20f;
            if (g > .978f - milky * .03f) {
                float a = .3f + .7f * rand1(k + 1);
                p.ch = a > .85f ? '*' : a > .6f ? '+' : '.', p.r += a * .85f, p.g += a * .88f, p.b += a;
            }
            if (up > 0) {
                float air = expf(-up * 34), thin = expf(-sq((up - .030f) * 90)) * .28f;
                p.r += air * .22f + thin * .2f, p.g += air * .58f + thin * .9f, p.b += air * 1.0f + thin * .5f, p.d += air * .7f + thin * .5f;
                if (air > .3f)
                    p.ch = 0;
            } else {
                float a = atan2f(X1, -Y1) * 5.2f + drift1 * 9, q = sqrtf(fmaxf(0, -up)) * 3.3f, land = step3(.50f, .56f, fbm(a * 1.1f + 20, q * 1.5f + 3)), cloud = step3(.50f, .74f, fbm(a * 2.2f + 7 + drift1 * 5, q * 3.6f + 9)), day = step3(-.65f, .75f, X1 + .15f), edge = expf(up * 16);
                p = inked(mixf(.03f, .20f, land), mixf(.17f, .36f, land), mixf(.46f, .16f, land), .34f);
                p.r = (mixf(p.r, .92f, cloud)) * (.10f + .95f * day) + edge * .22f, p.g = (mixf(p.g, .95f, cloud)) * (.12f + .93f * day) + edge * .42f, p.b = (mixf(p.b, 1, cloud)) * (.18f + .87f * day) + edge * .60f, p.d = (.30f + .5f * cloud + .1f * land) * (.3f + .7f * day) + edge * .3f;
                if (land > .5f && day < .42f && cloud < .4f && g > .78f)
                    p.r = 1, p.g = .74f, p.b = .30f, p.ch = g > .9f ? '*' : ':'; // cities on the night side
            }
            if (field[0][k] > -1e8f)
                p = inked(field[1][k], field[2][k], field[3][k], field[4][k]);
            float core = expf(-sq(hypotf(x - mx, y - my) / 11));
            p.r += near * .06f + core, p.g += near * .07f + core * .95f, p.b += near * .10f + core * .8f, p.d += core + near * .06f;
            lay(i, j, p);
        }
}

// ---- tornado: drag the funnel over the plains; down the screen is closer.
static void tornado(bool first) {
    static float rope[24], tz = .5f, bolt0;
    const float ax = PW / (float)PH, base = .245f;
    float goal = mx / PH, near = sat((my / PH - .45f) / .5f);
    if (first) {
        tz = near;
        for (int k = 0; k < 24; k++)
            rope[k] = goal + .14f * sinf(k * .22f) - .07f;
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float x = i * CW / (float)PH, y = j * CH / (float)PH, q = fbm(x * 2.2f + 3, y * 5 + 1);
                field[0][k] = fbm(x * 2.2f + 1.6f * q, y * 6.5f + 1.3f * q);
            }
    }
    float moved = 0;
    for (int k = 23; k >= 0; k--) { // the foot leads, the top is dragged along
        float want = k == 23 ? goal : rope[k + 1] + .012f * sinf(k * .5f + flow * 4), was = rope[k];
        rope[k] += (want - rope[k]) * (k == 23 ? .16f : .52f);
        moved = fmaxf(moved, fabsf(rope[k] - was));
    }
    tz += (near - tz) * .08f;
    alive |= moved > .0004f || fabsf(near - tz) > .004f;
    bolt0 = bolt0 * .80f;
    if (hypotf(mx - lx, my - ly) / PH > .055f && bolt0 < .05f)
        bolt0 = 1 + rand1((uint32_t)(flow * 999));
    if (bolt0 < .02f)
        bolt0 = 0;
    alive |= bolt0 > 0;
    float flash = sat(bolt0), horizon = .66f, foot1 = horizon + .025f + .235f * tz, size = .55f + .85f * tz, fx = rope[23], strike = ax * (.12f + .76f * rand1((uint32_t)(flow * 40)));
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH, g = grain[k], c1 = field[0][k], low = sat(y / horizon), gap = expf(-sq((y - horizon + .02f) / .13f));
            float dark = step3(.36f, .70f, c1), under = expf(-sq((y - base) / .09f));
            Ink p = inked(.150f + .56f * gap + .26f * dark * (1 - low), .215f + .60f * gap + .29f * dark * (1 - low), .225f + .20f * gap + .31f * dark * (1 - low), .26f + .40f * gap + .34f * dark * (1 - low * .6f));
            float mam = under * step3(.45f, .8f, noise(x * 13, y * 15 + 9));
            p.r += mam * .06f, p.g += mam * .08f, p.b += mam * .06f, p.d += mam * .1f;
            p.r += flash * (.30f + .4f * dark), p.g += flash * (.34f + .4f * dark), p.b += flash * (.46f + .4f * dark), p.d += flash * .3f;
            if (flash > .25f && y > base - .06f && y < horizon) { // a jagged stroke
                float lx1 = strike + .05f * (noise(y * 21, strike * 9) - .5f) * 2.4f + .025f * (noise(y * 63, strike * 5) - .5f), q = fabsf(x - lx1);
                if (q < .005f)
                    p = inked(1, 1, 1, 1), p.ch = noise(y * 21 + .2f, strike * 9) > noise(y * 21, strike * 9) ? '\\' : '/';
                p.r += expf(-q * 30) * flash * .5f, p.g += expf(-q * 30) * flash * .5f, p.b += expf(-q * 30) * flash * .7f;
            }
            if (y < base + .20f && g > .45f && noise(x * 40 + y * 12, y * 3) > .62f && x < ax * .42f && y > base)
                p.ch = '/', p.r += .04f, p.g += .05f, p.b += .06f; // distant rain
            if (y > horizon) {
                float t = (y - horizon) / (1 - horizon), z = 1 / (t + .05f), road = fabsf(x - ax * .56f - (t - .2f) * .55f) / (.004f + .062f * t), furrow = fabsf(sinf((x - ax * .56f) * z * 5.5f));
                p = inked(.36f + .22f * t + .14f * furrow, .32f + .16f * t + .12f * furrow, .125f + .05f * t, .34f + .24f * furrow + .14f * g), p.ch = g > .75f - t * .2f ? (t > .35f ? '"' : ',') : 0;
                if (road < 1)
                    p = inked(.20f, .19f, .19f, .34f + .1f * g), p.ch = road < .10f && ((int)(z * 7 + 100) & 1) ? '|' : 0, p.r += (road < .1f) * .4f, p.g += (road < .1f) * .32f;
                float sh = expf(-sq((x - fx) / (.10f * size)) - sq((y - foot1) / (.020f * size))) * .7f;
                p.r *= 1 - sh, p.g *= 1 - sh, p.b *= 1 - sh, p.r += flash * .10f, p.g += flash * .10f, p.b += flash * .12f;
            }
            // farmhouse and poles for scale
            float hx = x - ax * .17f, hy = .735f - y;
            if ((fabsf(hx) < .050f && hy > 0 && hy < .062f) || (hy >= .062f && hy < .105f && fabsf(hx) < .064f * (1 - (hy - .062f) / .043f)))
                p = hy >= .062f ? inked(.17f, .13f, .13f, .6f) : fabsf(fabsf(hx) - .022f) < .009f && hy > .022f && hy < .045f ? inked(1, .78f, .34f, .9f) : inked(.40f, .40f, .38f, .55f);
            float pole = remainderf(x - .10f, .33f), tall = .125f;
            if (y < .715f && y > .715f - tall && (fabsf(pole) < .0036f || (fabsf(y - .715f + tall - .014f) < .006f && fabsf(pole) < .026f)))
                p = inked(.10f, .09f, .09f, .6f), p.ch = fabsf(pole) < .0036f ? '|' : '-';
            // funnel: a translucent cylinder of streaks wound round a bent rope
            if (y > base - .15f && y < foot1) {
                float t = sat((y - base + .07f) / (foot1 - base + .07f)), top0 = step3(base - .15f, base + .06f, y), at = t * 22.99f;
                int n = at;
                float cx = mixf(rope[n], rope[MIN(23, n + 1)], at - n) + .012f * sinf(y * 22 - flow * 10) * size, w = (.034f + .30f * powf(1 - t, 3.0f) + .050f * (1 - t)) * size, s = (x - cx) / w;
                if (fabsf(s) < 1.25f) {
                    float a = asinf(fmaxf(-1, fminf(1, s / 1.25f))), wind = noise(a * 2.6f + flow * 16 + t * 7 + 90, t * 19 - a * 1.2f), fine = noise(a * 6 + flow * 26 + 90, t * 46 - a * 2.4f), body = sat((1.25f - fabsf(s)) * 2.6f), l = (.20f + .74f * wind + .30f * fine) * (.42f + .75f * sat(.55f + s * .60f)) + flash * .3f, o = body * (.84f + .16f * wind) * top0;
                    p.r = mixf(p.r, l * .94f, o), p.g = mixf(p.g, l * .92f, o), p.b = mixf(p.b, l * .84f, o), p.d = mixf(p.d, l * 1.25f, o);
                    if (body > .5f)
                        p.ch = wind > .66f ? '~' : fine > .70f ? '-' : 0;
                }
            }
            float dq = hypotf((x - fx) / (.135f * size), (y - foot1 + .020f * size) / (.052f * size)), dust = expf(-dq * dq) * (.45f + .75f * noise(x * 30 + flow * 20, y * 40 - flow * 7));
            p.r = mixf(p.r, .52f, sat(dust * 1.1f)), p.g = mixf(p.g, .42f, sat(dust * 1.1f)), p.b = mixf(p.b, .28f, sat(dust * 1.1f)), p.d = mixf(p.d, .75f, sat(dust * .9f));
            lay(i, j, p);
        }
    for (int n = 0; n < 420; n++) { // debris on rising helices
        float t = rand1(n) + flow * (.35f + .5f * rand1(n + 900)), z = rand1(n + 400);
        t -= floorf(t);
        float h = t * t * .75f, y = foot1 - h * (foot1 - base), at = (1 - h) * 22.9f, w = (.055f + .19f * powf(h, 1.4f) + .05f * z) * size * 1.25f, a = n * 2.4f + flow * (17 - 7 * h);
        int q = at;
        float x = rope[q] + cosf(a) * w, l = .45f + .45f * (sinf(a) > 0) + flash * .3f;
        if (sinf(a) < -.2f && cosf(a) > -.75f && cosf(a) < .75f)
            continue; // behind the funnel
        put(x * PH / CW, (y + sinf(a) * w * .16f) * PH / CH, n % 37 == 0 ? '&' : n % 11 == 0 ? '#' : n % 5 == 0 ? '%' : n & 1 ? '\'' : '.', l * .80f, l * .66f, l * .44f);
    }
}

// ---- fireworks: strokes across the sky set off shells. They hang when you stop.
#define SHELLS 22
#define SPARKS 230
static struct {
    float x, y, age, size;
    int kind, seed;
    float hue;
} shell0[SHELLS];
static void fireworks(bool first) {
    static const float gold[] = {1, .78f, .38f};
    static float walked;
    static int next1;
    const float ax = PW / (float)PH, water = .755f, bloom = 34;
    if (first) {
        static const float at[5][4] = {{.60f, .30f, 1.25f, 0}, {.24f, .25f, 1.0f, 1}, {.83f, .20f, .9f, 2}, {.41f, .47f, .7f, 3}, {.76f, .50f, .62f, 4}};
        for (int n = 0; n < SHELLS; n++)
            shell0[n].age = 1e4f;
        for (int n = 0; n < 5; n++)
            shell0[n] = (typeof(shell0[0])){at[n][0] * ax, at[n][1], bloom - n * 2, at[n][2], (int)at[n][3], n * 7 + 3, .13f + n * .21f};
        next1 = 5, walked = 0;
    }
    walked += hypotf(mx - lx, my - ly) / PH;
    if (walked > .24f && my / PH < water - .06f) {
        int seed = (int)(flow * 1e4f) + next1 * 31;
        shell0[next1] = (typeof(shell0[0])){mx / PH, my / PH, 0, .60f + .75f * rand1(seed), (int)(rand1(seed + 1) * 5.99f), seed & 0xffff, rand1(seed + 2)};
        next1 = (next1 + 1) % SHELLS, walked = 0;
    }
    float *r = field[0], *g1 = field[1], *b = field[2], *dir = field[3];
    for (int k = 0; k < 4; k++)
        memset(field[k], 0, (size_t)GW * GH * 4);
    float lamp0[3] = {0};
    for (int n = 0; n < SHELLS; n++) {
        typeof(&shell0[0]) s = &shell0[n];
        if (s->age > 110)
            continue;
        if (s->age < bloom)
            s->age += 1.15f, alive = true;
        else // full bloom: keep burning only while the pointer moves
            s->age += sat(coast * 3) * 1.1f;
        float age = s->age, fade = age < bloom ? 1 : sat(1 - (age - bloom) / 76), c1[3], c2[3];
        tint(s->hue, c1), tint(s->hue + (s->kind == 1 ? .5f : .12f), c2);
        for (int z = 0; z < 3; z++)
            lamp0[z] += c1[z] * fade * s->size * expf(-age * .02f);
        for (int q = 0; q < SPARKS; q++) {
            float a = q * 2.39996f, z = 1 - 2 * (q + .5f) / SPARKS, w = sqrtf(1 - z * z), vx = cosf(a) * w, vy = sinf(a) * w, sp = .0160f * (.92f + .16f * rand1(q + s->seed)), drag = .060f, heavy = .00016f;
            const float *col = c1;
            if (s->kind == 1) { // ring and heart
                a = q * tau / SPARKS;
                if (q % 3) {
                    float u = sinf(a);
                    vx = u * u * u * .95f, vy = -(.81f * cosf(a) - .31f * cosf(2 * a) - .125f * cosf(3 * a) - .06f * cosf(4 * a));
                } else
                    vx = cosf(a) * 1.25f, vy = sinf(a) * 1.25f, col = c2;
            } else if (s->kind == 2) // willow
                drag = .050f, heavy = .00050f, sp *= .92f, col = gold;
            else if (s->kind == 3) { // palm: few thick fronds
                a = (q % 11) * tau / 11 + .2f, vx = cosf(a), vy = sinf(a), sp *= .75f + .30f * rand1(q), heavy = .00030f;
                vx += (rand1(q + 3) - .5f) * .12f, vy += (rand1(q + 5) - .5f) * .12f;
            } else if (s->kind == 4) { // double chrysanthemum
                if (q & 1)
                    sp *= .52f, col = c2;
            } else if (s->kind == 5) { // saturn
                if (q % 3 == 0)
                    vx = cosf(a) * 1.5f, vy = sinf(a) * .34f + cosf(a) * .4f, col = c2;
                else
                    sp *= .62f;
            }
            sp *= s->size;
            int tail1 = s->kind == 2 ? 15 : s->kind == 3 ? 12 : 8;
            for (int e = 0; e < tail1; e++) {
                float t = age - e * (1.1f + age * .035f);
                if (t < 0)
                    break;
                float reach = (1 - expf(-drag * t)) / drag, x = s->x + vx * sp * reach, y = s->y + vy * sp * reach + heavy * (t - reach) / drag;
                int i = (int)floorf(x * PH / CW), j = (int)floorf(y * PH / CH);
                if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH || y > water)
                    continue;
                float tw = age > bloom * .8f ? .55f + .75f * rand1(q * 17 + (int)age + e) : 1, l = fade * powf(1 - e / (float)tail1, 1.3f) * tw * (e ? .72f : 1.25f), white = e == 0 ? .4f * fade : 0;
                int k = j * GW + i;
                r[k] += l * col[0] + white, g1[k] += l * col[1] + white, b[k] += l * col[2] + white;
                float dy = vy * expf(-drag * t) * sp + heavy * (1 - expf(-drag * t)) / drag, dx = vx * expf(-drag * t) * sp;
                if (!e)
                    dir[k] = fade > .4f ? '*' : '+';
                else if (!dir[k] || dir[k] == '.')
                    dir[k] = e > tail1 * .7f ? '.' : slope_glyph(dx, dy);
            }
        }
        if (age < 9) {
            float l = 1 - age / 9;
            for (int j = -4; j <= 4; j++)
                for (int i = -7; i <= 7; i++) {
                    int a = (int)(s->x * PH / CW) + i, c0 = (int)(s->y * PH / CH) + j;
                    if ((unsigned)a < (unsigned)GW && (unsigned)c0 < (unsigned)GH && c0 * CH < water * PH) {
                        float w = l * expf(-(i * i * .06f + j * j * .2f)) * 1.6f;
                        r[c0 * GW + a] += w, g1[c0 * GW + a] += w, b[c0 * GW + a] += w;
                    }
                }
        }
    }
    float deck = water - .060f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float px = (i + .5f) * CW, py = (j + .5f) * CH, x = px / PH, y = py / PH, g = grain[k], near = pointer_glow(px, py, 8);
            Ink p;
            if (y < water) {
                float low = sat(y / water), smoke = noise(x * 3 + flow * .3f, y * 5) * .16f;
                p = night_sky(px, py, k, 1.3f, 0);
                p.r += lamp0[0] * (.018f + smoke * .13f) + low * low * .09f, p.g += lamp0[1] * (.018f + smoke * .13f) + low * low * .05f, p.b += lamp0[2] * (.020f + smoke * .13f) + low * low * .10f, p.d += smoke * .25f * sat(lamp0[0] + lamp0[1]) + low * low * .10f;
                float l = r[k] + g1[k] + b[k];
                if (l > .02f)
                    p.r += r[k], p.g += g1[k], p.b += b[k], p.d += l * .45f, p.ch = dir[k] ? (char)dir[k] : p.ch;
                // skyline
                float id = floorf(x / .052f), seed = rand1((uint32_t)(id + 500)), roof = water - .030f - .125f * seed * seed - .03f * rand1((uint32_t)(id + 700));
                if (y > roof) {
                    float in = x / .052f - id;
                    p = inked(.030f + lamp0[0] * .015f, .030f + lamp0[1] * .015f, .070f + lamp0[2] * .02f, .3f);
                    if ((i & 1) && (j & 1) && in > .1f && in < .9f && g > .52f)
                        p = inked(.88f, .68f, .34f, .5f), p.ch = ':';
                }
                // suspension bridge
                float span = ax * .52f, bx = remainderf(x - ax * .5f, span), tower = span * .5f - fabsf(bx), cable = deck - .135f * sq(bx / (span * .5f)) - .012f;
                if (fabsf(y - deck) < .0068f)
                    p = inked(.62f, .22f, .16f, .7f), p.ch = '=';
                else if (tower < .0085f && y > deck - .165f)
                    p = inked(.72f, .24f, .17f, .8f), p.ch = '#';
                else if (fabsf(y - cable) < .0066f)
                    p = i % 5 ? inked(.55f, .22f, .18f, .5f) : inked(1, .90f, .62f, .9f), p.ch = i % 5 ? '-' : 'o';
                else if (y > cable && y < deck && i % 5 == 0)
                    p = inked(.30f, .13f, .12f, .4f), p.ch = '|';
            } else {
                float t = (y - water) / (1 - water), wob = (noise(x * 16, y * 60 + flow * 3) - .5f) * (4 + 16 * t);
                int mj = (int)((2 * water - y - t * .30f) * PH / CH), mi = MAX(0, MIN(GW - 1, i + (int)wob));
                float a[3] = {0};
                for (int e = -1; e <= 1; e++) {
                    int q = mj + e * 2;
                    if (q >= 0 && q < GH)
                        a[0] += r[q * GW + mi] * .42f, a[1] += g1[q * GW + mi] * .42f, a[2] += b[q * GW + mi] * .42f;
                }
                float w = noise(x * 13, y * 70 + flow * 4), dim = .72f - .25f * t;
                p = inked(.022f + lamp0[0] * .05f * w + a[0] * dim, .040f + lamp0[1] * .05f * w + a[1] * dim, .095f + lamp0[2] * .06f * w + a[2] * dim, .12f + .14f * w + (a[0] + a[1] + a[2]) * .3f);
                p.ch = w > .62f ? '~' : w > .45f ? '-' : 0;
                if (t < .16f && i % 9 < 2 && g > .3f)
                    p.r += .32f, p.g += .22f, p.b += .10f;
            }
            p.r += near * .12f, p.g += near * .10f, p.b += near * .08f, p.d += near * .1f;
            lay(i, j, p);
        }
}

// ---- silk: a simulated curtain. Brush it, or whip it.
#define CX 66
#define CY 36
static V3 cloth[CY][CX], cloth0[CY][CX], drape0[CY][CX];
static void silk(bool first) {
    const float wide = PW * .80f, tall = PH * .80f, dx0 = wide / (CX - 1), dy0 = tall / (CY - 1);
    if (first)
        for (int j = 0; j < CY; j++)
            for (int i = 0; i < CX; i++) {
                float t = j / (CY - 1.f), a = i * .74f + .5f * sinf(i * .21f), amp = PH * (.016f + .024f * t);
                drape0[j][i] = cloth[j][i] = cloth0[j][i] = (V3){PW * .10f + i * dx0 + cosf(a) * amp * .35f, PH * .085f + j * dy0 + (sinf(a) * .5f + .5f) * PH * .012f * t, sinf(a) * amp + sinf(a * .5f + t * 2) * amp * .4f};
            }
    float px = mx - lx, py = my - ly, sp = hypotf(px, py), cap = fminf(1, 85 / fmaxf(sp, 1)), R0 = PH * .135f, most = 0;
    for (int j = 0; j < CY; j++)
        for (int i = 0; i < CX; i++) {
            V3 p = cloth[j][i], o = cloth0[j][i], h = drape0[j][i];
            float t = j / (CY - 1.f), hold = .0085f + .05f * expf(-t * 9);
            V3 v = {(p.x - o.x) * .955f, (p.y - o.y) * .955f, (p.z - o.z) * .955f};
            v.x += (h.x - p.x) * hold, v.y += (h.y - p.y) * hold, v.z += (h.z - p.z) * hold;
            float q = sat(((p.x - lx) * px + (p.y - ly) * py) / (sp * sp + .01f)), w = expf(-(sq(p.x - lx - px * q) + sq(p.y - ly - py * q)) / sq(R0)) * (j ? 1 : 0);
            v.x += px * cap * w * .30f, v.y += py * cap * w * .22f, v.z -= sp * cap * w * .55f;
            cloth0[j][i] = p;
            cloth[j][i] = j ? (V3){p.x + v.x, p.y + v.y, p.z + v.z} : h;
        }
    for (int pass = 0; pass < 7; pass++)
        for (int j = 0; j < CY; j++)
            for (int i = 0; i < CX; i++)
                for (int e = 0; e < 2; e++) {
                    int a = j + e, b = i + !e;
                    if (a >= CY || b >= CX)
                        continue;
                    V3 *p = &cloth[j][i], *q = &cloth[a][b], u = drape0[j][i], w = drape0[a][b];
                    float rest = sqrtf(sq(w.x - u.x) + sq(w.y - u.y) + sq(w.z - u.z)), x = q->x - p->x, y = q->y - p->y, z = q->z - p->z, l = sqrtf(x * x + y * y + z * z) + 1e-3f, f = (l - rest) / l * (l > rest ? .5f : .18f), pin = j ? 1 : 0, pin2 = a ? 1 : 0, sum = fmaxf(pin + pin2, 1);
                    p->x += x * f * pin * 2 / sum * .5f, p->y += y * f * pin * 2 / sum * .5f, p->z += z * f * pin * 2 / sum * .5f;
                    q->x -= x * f * pin2 * 2 / sum * .5f, q->y -= y * f * pin2 * 2 / sum * .5f, q->z -= z * f * pin2 * 2 / sum * .5f;
                }
    for (int j = 1; j < CY; j++)
        for (int i = 0; i < CX; i++)
            most = fmaxf(most, fabsf(cloth[j][i].x - cloth0[j][i].x) + fabsf(cloth[j][i].y - cloth0[j][i].y) + fabsf(cloth[j][i].z - cloth0[j][i].z));
    if (most < .22f)
        memcpy(cloth0, cloth, sizeof cloth);
    else
        alive = true;
    clear_splats();
    int nx = 2 + (int)(dx0 / CW * 1.5f), ny = 2 + (int)(dy0 / CH * 1.6f);
    for (int j = 0; j < CY - 1; j++)
        for (int i = 0; i < CX - 1; i++) {
            V3 a = cloth[j][i], b = cloth[j][i + 1], d = cloth[j + 1][i], e = cloth[j + 1][i + 1];
            V3 n[4];
            for (int q = 0; q < 4; q++) { // smooth corner normals
                int y = j + (q >> 1), x = i + (q & 1);
                V3 l = cloth[y][MAX(0, x - 1)], r = cloth[y][MIN(CX - 1, x + 1)], u = cloth[MAX(0, y - 1)][x], w = cloth[MIN(CY - 1, y + 1)][x], s = {r.x - l.x, r.y - l.y, r.z - l.z}, t = {w.x - u.x, w.y - u.y, w.z - u.z};
                n[q] = (V3){s.y * t.z - s.z * t.y, s.z * t.x - s.x * t.z, s.x * t.y - s.y * t.x};
            }
            for (int v = 0; v < ny; v++)
                for (int u = 0; u < nx; u++) {
                    float s = (u + .5f) / nx, t = (v + .5f) / ny, w0 = (1 - s) * (1 - t), w1 = s * (1 - t), w2 = (1 - s) * t, w3 = s * t;
                    V3 p = {a.x * w0 + b.x * w1 + d.x * w2 + e.x * w3, a.y * w0 + b.y * w1 + d.y * w2 + e.y * w3, a.z * w0 + b.z * w1 + d.z * w2 + e.z * w3};
                    V3 m = {n[0].x * w0 + n[1].x * w1 + n[2].x * w2 + n[3].x * w3, n[0].y * w0 + n[1].y * w1 + n[2].y * w2 + n[3].y * w3, n[0].z * w0 + n[1].z * w1 + n[2].z * w2 + n[3].z * w3};
                    float l = 1 / sqrtf(m.x * m.x + m.y * m.y + m.z * m.z + 1e-6f), back = m.z < 0 ? -1 : 1;
                    m = (V3){m.x * l * back, m.y * l * back, m.z * l * back};
                    float U = (i + s) / (CX - 1), V = (j + t) / (CY - 1), dl = sqrtf(sq(mx - p.x) + sq(my - p.y) + sq(PH * .22f)), key = sat(m.x * -.62f + m.y * -.28f + m.z * .55f), lit = sat((m.x * (mx - p.x) + m.y * (my - p.y) + m.z * PH * .22f) / dl) * expf(-dl / PH * 2.4f), h = sat(m.x * -.35f + m.y * -.16f + m.z * .92f), gloss = powf(h, 26) * .55f;
                    // woven medallions and a gold hem
                    float gx = remainderf(U * 9, 1), gy = remainderf(V * 5.0f + ((int)floorf(U * 9 + .5f) & 1) * .5f, 1), rr = hypotf(gx, gy), petals = .30f + .075f * cosf(atan2f(gy, gx) * 8), motif = fabsf(rr - petals) < .045f || fabsf(rr - .13f) < .035f || rr < .045f, hem = V > .945f || V < .02f || U < .018f || U > .982f || fabsf(V - .915f) < .008f, gold = motif || hem ? 1 : 0;
                    float f = .16f + .62f * key + 1.7f * lit;
                    float r = f * mixf(.86f, 1.15f, gold) + gloss * mixf(.75f, 1.0f, gold), g = f * mixf(.075f, .72f, gold) + gloss * mixf(.35f, .85f, gold), bl = f * mixf(.15f, .20f, gold) + gloss * mixf(.38f, .4f, gold);
                    tone(&r, &g, &bl);
                    splat(p.x, p.y, p.z + 500, r, g, bl, f * .82f + gloss + .08f + gold * .10f);
                }
        }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, near = pointer_glow(x, y, 4.5f), g = grain[k], v = y / PH;
            float panel = fabsf(remainderf(x, PH * .30f)) < 4 || fabsf(y - PH * .80f) < 7 ? .5f : 1;
            Ink p = inked((.060f + near * .20f) * panel, (.052f + near * .13f) * panel, (.085f + near * .13f) * panel, .15f + near * .25f);
            if (v > .925f) {
                float plank = fabsf(remainderf(x + (v - .925f) * (x - PW * .5f) * 2, PH * .12f)) < 5 ? .5f : 1, l = (.15f + near * .4f) * plank * (.8f + .3f * noise(x * .01f, y * .2f));
                p = inked(l * 1.1f, l * .68f, l * .42f, .2f + l), p.ch = g > .7f ? '-' : 0;
            }
            if (field[0][k] > -1e8f)
                p = inked(field[1][k], field[2][k], field[3][k], field[4][k]);
            float rod = (y - PH * .066f) / (PH * .0155f);
            if (fabsf(rod) < 1 && x > PW * .075f && x < PW * .925f) {
                float l = .30f + .6f * sqrtf(1 - rod * rod) * (.6f + .8f * near);
                p = inked(l * 1.05f, l * .78f, l * .34f, l), p.ch = fabsf(remainderf(x - PW * .10f, wide / 16)) < 8 ? 'O' : '=';
            }
            lay(i, j, p);
        }
}

// ---- train: the night express runs to wherever you point.
#define PUFFS 130
static struct {
    float x, y, vx, vy, age, size;
} puff[PUFFS];
static bool loco(float x, float y, float roll, Ink *p) { // units: rail to cab roof is about 1.1
    float l;
    static const float wheels[][2] = {{-.55f, .27f}, {-.02f, .27f}, {.51f, .27f}, {.98f, .13f}, {1.26f, .13f}, {-1.62f, .14f}, {-1.24f, .14f}};
    bool on = false;
    if (y > .20f && y < .86f && x > -1.84f && x < -.98f) { // tender heaped with coal
        l = .22f + .22f * sat((y - .3f) * 1.6f), *p = inked(l * .62f, l * .30f, l * .26f, .3f + l), on = true;
        if (y > .74f)
            *p = inked(.10f, .10f, .13f, .45f), p->ch = '%';
        else if (fabsf(y - .70f) < .025f)
            *p = inked(.85f, .62f, .24f, .8f), p->ch = '-';
    }
    if (y > .33f && y < .40f && x > -.98f && x < 1.42f)
        l = .42f, *p = inked(l * 1.3f, l * .40f, l * .30f, .6f), p->ch = '=', on = true;
    if (y > .40f && y < .84f && x > -.45f && x < 1.40f) { // boiler, lit as a cylinder
        float s = (y - .62f) / .22f, band = fabsf(remainderf(x - .1f, .36f));
        l = .13f + .52f * expf(-sq((s - .52f) * 2.6f)) + .10f * sat(s), *p = x > 1.12f ? inked(l * .55f, l * .56f, l * .62f, .25f + l) : inked(l * .28f, l * .62f, l * .52f, .25f + l), on = true;
        if (band < .022f && x < 1.12f)
            *p = inked(l * 1.7f, l * 1.25f, l * .5f, .5f + l), p->ch = '|';
    }
    float st = x - 1.24f, wide = .068f + .05f * sat((y - 1.04f) * 8);
    if (y > .82f && y < 1.18f && fabsf(st) < wide)
        l = .20f + .35f * expf(-sq((st + .02f) * 22)), *p = inked(l * .8f, l * .8f, l * .9f, .3f + l), on = true;
    for (int q = 0; q < 2; q++)
        if (hypotf((x - (q ? .78f : .34f)) / .115f, (y - .84f) / .135f) < 1 && y > .82f)
            l = .55f + .4f * expf(-sq((x - (q ? .75f : .31f)) * 18)), *p = inked(l * 1.05f, l * .76f, l * .30f, l), on = true;
    if (y > .36f && y < 1.10f && x > -.98f && x < -.42f) { // cab
        *p = inked(.17f, .33f, .28f, .42f), on = true;
        if (y > .70f && y < .96f && fabsf(fabsf(x + .70f) - .115f) < .080f)
            *p = inked(1, .72f, .30f, .95f);
        else if (fabsf(y - .60f) < .02f)
            *p = inked(.85f, .62f, .24f, .8f), p->ch = '-';
    }
    if (y >= 1.08f && y < 1.155f && x > -1.06f && x < -.34f)
        *p = inked(.26f, .25f, .30f, .7f), p->ch = '=', on = true;
    if (hypotf(x - 1.45f, y - .80f) < .062f)
        *p = inked(1, .95f, .70f, 1), on = true;
    if (x > 1.36f && x < 1.72f && y > .03f && y < .34f - (x - 1.36f) * .80f)
        *p = inked(.72f, .24f, .17f, .7f), p->ch = '\\', on = true;
    for (int q = 0; q < 7; q++) {
        float dx = x - wheels[q][0], dy = y - wheels[q][1], r = hypotf(dx, dy), R = wheels[q][1];
        if (r > R)
            continue;
        float a = atan2f(dy, dx) + roll * .27f / R, rim = r > R * .80f, spoke = fabsf(remainderf(a, tau / 10)) * r < .016f || r < R * .20f;
        l = rim ? .62f : spoke ? .48f : .07f, *p = inked(l * (rim ? .95f : 1.1f), l * (rim ? .95f : .35f), l * (rim ? 1.0f : .28f), .15f + l), p->ch = rim ? 'O' : spoke ? '+' : 0, on = true;
    }
    float rx = .13f * cosf(-roll), ry = .27f + .13f * sinf(-roll);
    if (fabsf(y - ry) < .030f && x > -.55f + rx - .05f && x < .51f + rx + .05f)
        *p = inked(.86f, .88f, .95f, .85f), p->ch = '=', on = true;
    if (x > .51f + rx && x < 1.0f && fabsf(y - mixf(ry, .30f, (x - .51f - rx) / (.49f - rx + .001f))) < .022f)
        *p = inked(.70f, .72f, .80f, .8f), p->ch = '-', on = true;
    if (x > .92f && x < 1.22f && y > .20f && y < .40f)
        *p = inked(.36f, .37f, .42f, .6f), on = true;
    return on;
}
static bool coach(float x, float y, float roll, int id, Ink *p) { // x in 0..2.5
    if (x < .06f || x > 2.44f)
        return y > .24f && y < .32f ? (*p = inked(.2f, .2f, .22f, .5f), true) : false;
    if (y > .24f && y < 1.0f) {
        float w = remainderf(x - 1.25f, .30f);
        *p = y > .60f ? inked(.44f, .34f, .20f, .5f) : inked(.36f, .10f, .10f, .5f);
        if (fabsf(y - .60f) < .022f)
            *p = inked(.85f, .62f, .24f, .8f), p->ch = '-';
        if (y > .66f && y < .90f && fabsf(w) < .098f && fabsf(x - 1.25f) < 1.08f) {
            float glow = .75f + .25f * rand1(id * 31 + (int)((x + 9) / .30f)), seat = hypotf((w + .02f) / .045f, (y - .72f) / .075f);
            *p = seat < 1 && rand1(id * 7 + (int)floorf((x - 1.25f) / .30f + 9.5f)) > .5f ? inked(.22f, .12f, .10f, .5f) : inked(glow, glow * .74f, glow * .34f, .92f);
        }
        return true;
    }
    if (y >= 1.0f && y < 1.09f && x > .02f + (y - 1) && x < 2.48f - (y - 1))
        return *p = inked(.24f, .24f, .29f, .65f), p->ch = '=', true;
    for (int q = 0; q < 4; q++) {
        float dx = x - (q < 2 ? .34f + .32f * q : 1.84f + .32f * (q - 2)), dy = y - .13f, r = hypotf(dx, dy);
        if (r < .13f)
            return *p = r > .09f ? inked(.52f, .52f, .56f, .6f) : fabsf(remainderf(atan2f(dy, dx) + roll * 2, tau / 5)) < .3f ? inked(.40f, .16f, .13f, .5f) : inked(.05f, .05f, .06f, .2f), p->ch = r > .09f ? 'o' : 0, true;
    }
    return false;
}
static void train(bool first) {
    static float tx1, tv, roll, owed;
    static int next2;
    const float ax = PW / (float)PH, rail = .655f, h = .185f;
    if (first) {
        tx1 = mx / PH - .10f, tv = roll = owed = 0, next2 = 0;
        for (int n = 0; n < PUFFS; n++) {
            float t = n / (float)PUFFS;
            puff[n] = (typeof(puff[0])){tx1 + 1.24f * h - t * 1.25f, rail - 1.22f * h - .17f * powf(t, .6f) + .02f * (rand1(n) - .5f), 0, 0, t * 74, .020f + .012f * rand1(n + 9)};
        }
    }
    float goal = mx / PH - 1.24f * h, want = fmaxf(-.022f, fminf(.022f, (goal - tx1) * .060f));
    tv += (want - tv) * .07f;
    if (fabsf(goal - tx1) < .003f && fabsf(tv) < .0005f)
        tv = 0;
    else
        alive = true;
    tx1 += tv, roll += tv / h / .27f, owed += fabsf(tv) * 34 + (tv != 0) * .05f;
    if (tv == 0 && owed < 1)
        owed = 0;
    while (owed >= 1) {
        uint32_t s = (uint32_t)(roll * 999) + next2 * 7;
        puff[next2] = (typeof(puff[0])){tx1 + 1.24f * h, rail - 1.22f * h, tv * .45f + .0012f * (rand1(s) - .5f), -.0058f - .003f * rand1(s + 1), 0, .017f + .014f * rand1(s + 2)};
        next2 = (next2 + 1) % PUFFS, owed--;
    }
    float *smoke = field[1];
    memset(smoke, 0, (size_t)GW * GH * 4);
    for (int n = 0; n < PUFFS; n++) {
        typeof(&puff[0]) p = &puff[n];
        if (p->age > 95)
            continue;
        if (!first && (tv != 0 || coast > 0)) // the plume hangs in still air
            p->age += 1, p->x += p->vx, p->y += p->vy, p->vx = p->vx * .95f - .00006f, p->vy *= .960f;
        float R = p->size * (1 + p->age * .036f), a = sat(p->age * .3f + .3f) * sat(1 - p->age / 95) * .85f;
        for (int j = MAX(0, (int)((p->y - R) * PH / CH)); j <= MIN(GH - 1, (int)((p->y + R) * PH / CH)); j++)
            for (int i = MAX(0, (int)((p->x - R) * PH / CW)); i <= MIN(GW - 1, (int)((p->x + R) * PH / CW)); i++) {
                float q = (sq((i + .5f) * CW / PH - p->x) + sq((j + .5f) * CH / PH - p->y)) / (R * R);
                if (q < 1)
                    smoke[j * GW + i] += a * sq(1 - q) * (1 + .6f * ((p->y - (j + .5f) * CH / PH) / R));
            }
    }
    float par = (wake(8).x / W - .5f), lampx = tx1 + 1.45f * h, lampy = rail - .80f * h;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float px = (i + .5f) * CW, py = (j + .5f) * CH, x = px / PH, y = py / PH, g = grain[k], mr = hypotf(x - ax * .22f, y - .20f), moon = step3(.098f, .092f, mr), ml = expf(-fmaxf(0, mr - .09f) * 3.6f);
            Ink p = night_sky(px, py, k, 2.2f, ml * 1.4f);
            float cloud = first ? (field[2][k] = step3(.46f, .80f, fbm(x * 1.6f + 5, y * 9 + 3))) : field[2][k];
            p.r += moon * .84f + cloud * (.05f + ml * .30f), p.g += moon * .86f + cloud * (.07f + ml * .33f), p.b += moon * .74f + cloud * (.12f + ml * .36f), p.d += moon * .7f + cloud * (.08f + ml * .3f);
            for (int q = 0; q < 3; q++) {
                float X = x + par * (.05f + .07f * q) + q * 5, ridge = .47f + .085f * q - (.40f - .10f * q) * sq(noise(X * (2.6f + q * .7f), q + 2)) - .040f * noise(X * 7, q) - .012f * noise(X * 26, q);
                if (y > ridge) {
                    float snow = q == 0 ? step3(.055f, .02f, y - ridge) * .5f : 0, mist = sat((y - ridge) * 3.0f);
                    p = inked(.095f + .02f * q + snow * .7f + mist * .24f, .150f + snow * .8f + mist * .33f - .01f * q, .285f - .035f * q + snow * .9f + mist * .42f, .28f + snow * .7f + mist * .34f + .06f * g), p.ch = q == 2 && y - ridge < .022f ? '^' : 0;
                }
            }
            // river shining through the arches
            if (y > .865f) {
                float w = noise(x * 11, y * 60 + flow * 2), path = expf(-sq((x - ax * .22f + (w - .5f) * .18f) / .09f));
                p = inked(.05f + path * .55f * w, .165f + path * .60f * w + .06f * w, .30f + path * .55f * w + .12f * w, .22f + .15f * w + path * .5f * w), p.ch = w > .6f ? '~' : w > .45f ? '-' : 0;
            }
            // stone viaduct
            float span = .285f, bx = remainderf(x, span), arch0 = rail + .070f, half = span * .5f - .030f, ry = (y - arch0 - half * .9f), open = fabsf(bx) < half && (y > arch0 + half * .9f || sq(bx / half) + sq(ry / (half * .9f)) < 1);
            if (y > rail + .012f && !open) {
                int row = (int)floorf(y / .0235f), col = (int)floorf(x / .046f + .5f * (row & 1));
                float fy = y / .0235f - row, fx1 = x / .046f + .5f * (row & 1) - col, l = (.36f + .20f * lattice(col + 900, row) + ml * .13f) * (fabsf(bx) > half && bx > 0 ? .8f : 1);
                p = inked(l * .92f, l * .95f, l * 1.15f, .22f + l), p.ch = fy > .5f ? '_' : fx1 < .16f ? '|' : 0;
            }
            if (fabsf(y - rail - .006f) < .0062f)
                p = inked(.50f, .52f, .60f, .7f), p.ch = i % 4 ? '=' : '#';
            float X = (x - tx1) / h, Y = (rail - y) / h, beamx = x - lampx;
            Ink q = {0};
            if (Y > 0 && Y < 1.3f && X < 1.8f) {
                float back = -1.90f - X;
                int id = (int)floorf(back / 2.5f);
                if (back < 0 ? loco(X, Y, roll, &q) : coach(2.5f - (back - id * 2.5f), Y, roll, id, &q))
                    p = q;
            }
            if (beamx > 0) { // headlamp
                float cone = expf(-sq((y - lampy - beamx * .045f) / (.010f + beamx * .10f))) * expf(-beamx * 1.3f) * .62f;
                p.r += cone * .95f, p.g += cone * .82f, p.b += cone * .48f, p.d += cone * .6f;
            }
            float s = sat(smoke[k]), fire = expf(-hypotf(x - tx1 - 1.24f * h, y - rail + 1.2f * h) * 16) * (.4f + fabsf(tv) * 30), body = s * (.45f + .45f * noise(x * 26, y * 30));
            if (s > .02f)
                p.r = mixf(p.r, .50f + ml * .3f + fire, body), p.g = mixf(p.g, .54f + ml * .3f + fire * .5f, body), p.b = mixf(p.b, .64f + ml * .25f, body), p.d = mixf(p.d, .75f, body), p.ch = body > .30f ? 0 : p.ch;
            float near = pointer_glow(px, py, 9);
            p.r += near * .10f, p.g += near * .09f, p.b += near * .06f;
            lay(i, j, p);
        }
}
