// Eighth set, continued: water, fire and sand. Included after legends.h.

// ---- wave: a great woodblock wave. The breaker is a ribbon between two
// curves (its back and its hollow face), so its lines run up and over the lip.
#define WV_N 220
#define WV_DROPS 420
typedef struct {
    float x, y, vx, vy, life;
} WvDrop;
static WvDrop wv_drop[WV_DROPS];
static float wv_x, wv_fall, wv_vel;
static int wv_new;
static Point wv_cubic(Point a, Point b, Point c0, Point d, float t) {
    float u = 1 - t, A = u * u * u, B = 3 * u * u * t, C = 3 * u * t * t, D = t * t * t;
    return P(A * a.x + B * b.x + C * c0.x + D * d.x, A * a.y + B * b.y + C * c0.y + D * d.y);
}
static float wv_sea(int row, float x) { // surface height of a swell row
    static const float base0[] = {.24f, .50f, .72f}, amp[] = {.022f, .055f, .085f}, len[] = {5.2f, 3.1f, 2.1f}, run[] = {.5f, .85f, 1.15f};
    float t = lg_time * run[row], y = base0[row] + amp[row] * (sinf(x * len[row] - t + row * 2) + .45f * sinf(x * len[row] * 2.3f - t * 1.7f + row));
    return y - (row ? .10f * coast * expf(-sq((x - lg_px) * 2.6f)) : 0); // the pointer pulls the water up
}
static Ink wv_blue(float q) { // q: 0 pale .. 1 deep
    static const float c[4][3] = {{.80f, .86f, .80f}, {.33f, .56f, .70f}, {.13f, .31f, .56f}, {.055f, .13f, .31f}};
    q = sat(q) * 2.999f;
    int k = q;
    float f = q - k;
    return inked(mixf(c[k][0], c[k + 1][0], f), mixf(c[k][1], c[k + 1][1], f), mixf(c[k][2], c[k + 1][2], f), .72f - .13f * q);
}
static void wv_swell(int row) {
    for (int i = 0; i < GW; i++) {
        float x = lg_x(i), top = wv_sea(row, x), slope = (wv_sea(row, x + .02f) - wv_sea(row, x - .02f)) / .04f;
        char ch = slope_glyph(1, slope);
        for (int j = MAX(0, lg_j(top)); j < GH; j++) {
            float d = lg_y(j) - top, band = d * (13 - 3 * row) + .55f * sinf(x * (6 - row) + row * 2 - lg_time * .4f), f = band - floorf(band);
            Ink p = wv_blue(.55f + .16f * sinf(floorf(band) * 2.4f) + d * .6f);
            if (d < .022f)
                p = (Ink){.93f, .91f, .80f, .9f, ch};
            else if (f < .30f)
                p = lg_lit(wv_blue(.22f + d * .5f), .95f), p.ch = ch;
            lg_buf[j * GW + i] = lg_lit(p, .70f + .13f * row);
        }
    }
}
static void wv_boat(float x, int row, float size) {
    float y = wv_sea(row, x) - .015f * size, a = atanf((wv_sea(row, x + .16f) - wv_sea(row, x - .16f)) / .32f), c0 = cosf(a), s0 = sinf(a), R = .36f * size;
    for (int j = MAX(0, lg_j(y - R)); j <= MIN(GH - 1, lg_j(y + R)); j++)
        for (int i = MAX(0, lg_i(x - R)); i <= MIN(GW - 1, lg_i(x + R)); i++) {
            float X = lg_x(i) - x, Y = lg_y(j) - y, u = (X * c0 + Y * s0) / size, v = (-X * s0 + Y * c0) / size;
            float rail = -.02f - .085f * powf(fabsf(u) / .32f, 3), keel = .052f - .10f * powf(fabsf(u) / .32f, 2.4f);
            if (fabsf(u) < .32f && v > rail && v < keel) {
                float l = .80f - 3.2f * (v - rail);
                lg_buf[j * GW + i] = (Ink){1.0f * l, .70f * l, .36f * l, .62f, v - rail < .022f ? '=' : keel - v < .02f ? '_' : 0};
            } else if (fabsf(u) < .23f && v <= rail && v > rail - .062f) { // rowers bent over their oars
                float k = u / .058f, f = k - floorf(k) - .5f, h = (rail - v) / .062f;
                if (fabsf(f) < .40f - .18f * h)
                    lg_buf[j * GW + i] = h > .58f ? (Ink){.22f, .15f, .12f, .8f, 'o'} : (Ink){.30f, .46f, .70f, .75f, 'n'};
            }
        }
}
static void wave(bool first) {
    float dt = lg_clock(first), side = PW / (float)PH;
    if (first) {
        wv_x = lg_px, wv_fall = wv_vel = 0;
        memset(wv_drop, 0, sizeof wv_drop);
    }
    bool slam = lg_flick(11, 2.2f);
    if (slam)
        wv_vel = 5.2f;
    // Breaking: it falls fast, then the sea takes its time to rear up again.
    wv_vel += (-(wv_fall > .02f ? 1.15f : 0) - wv_vel * 1.1f) * dt * 2.2f;
    wv_fall += wv_vel * dt;
    if (wv_fall > 1)
        wv_fall = 1, wv_vel = fminf(wv_vel, 0);
    if (wv_fall < 0)
        wv_fall = wv_vel = 0;
    wv_x += (lg_px - wv_x) * (1 - expf(-dt * 1.3f));
    float heave = .5f + .5f * sinf(lg_time * .62f), f = wv_fall, up = 1 - f;

    // Evening sky with a graded band, and the mountain a long way off.
    float hill = .42f - lg_px * .05f;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), y = lg_y(j), v = sat((y + 1) / 1.25f), n = noise(x * .8f + lg_time * .02f, y * 5 + 4), c = step3(.52f, .78f, n) * (1 - v * .6f);
            Ink p = inked(mixf(.15f, .78f, v * v) + .13f * c, mixf(.19f, .56f, v * v) + .12f * c, mixf(.27f, .36f, v) + .08f * c, .24f + .42f * v + .16f * c);
            float u = fabsf(x - hill), ridge = -.20f + .72f * powf(u, .80f) * (u < .55f ? 1 : 1.05f) - .02f * sinf(x * 40) * u;
            if (u < .06f)
                ridge = -.20f + .72f * powf(.06f, .80f) + .008f * sinf(x * 90);
            if (y > ridge && y < .30f) {
                float d = y - ridge, snow = .13f + .07f * noise(x * 26, 3) - u * .22f;
                p = d < snow ? inked(.92f, .92f, .88f, .85f) : inked(.13f + .1f * v, .20f + .08f * v, .34f, .38f);
                p.ch = d < .02f ? (x < hill ? '/' : '\\') : 0;
            }
            lg_buf[j * GW + i] = p;
        }
    wv_swell(0);
    wv_boat(fmodf(lg_time * .035f + 1.2f, 2 * side + 1) - side - .5f, 0, .55f);

    // Control points of the breaker. The lip reaches for the pointer.
    float bx = wv_x - .78f, reach = .10f * heave;
    float ax = bx + .10f + .24f * f, ay = mixf(-.80f + .10f * heave + .10f * lg_py, .22f, f * f);
    float tx0 = mixf(bx + .80f + reach, bx + 1.18f, f), ty0 = mixf(-.36f + .14f * heave + .14f * lg_py, .60f, f);
    Point tip = P(tx0, ty0), apex = P(ax, ay), out[WV_N], in[WV_N];
    for (int n = 0; n < WV_N; n++) {
        float s = n / (WV_N - 1.f), g = s < .55f ? s / .55f : (s - .55f) / .45f;
        out[n] = s < .55f ? wv_cubic(P(bx - 1.75f, .74f), P(bx - 1.02f, .60f), P(ax - .62f, mixf(ay, .5f, .28f * up)), apex, g)
                          : wv_cubic(apex, P(ax + .30f, ay - .02f), P(tx0 + .03f, ty0 - .34f * up - .06f), tip, g);
        in[n] = s < .55f ? wv_cubic(P(bx + 1.28f, .76f), P(bx + .62f, .78f), P(ax + .02f, .70f), P(ax + .02f, mixf(ay + .74f * up + .22f * f, .60f, f)), g)
                         : wv_cubic(P(ax + .02f, mixf(ay + .74f * up + .22f * f, .60f, f)), P(ax + .02f, ay + .24f * up + .16f), P(tx0 - .22f, ty0 - .20f * up), tip, g);
    }
    for (int n = 0; n < WV_N - 1; n++) {
        float dx = out[n].x - in[n].x, dy = out[n].y - in[n].y, s = n / (WV_N - 1.f);
        int m = 2 + (int)(fmaxf(fabsf(dx) * PH / CW, fabsf(dy) * PH / CH) * .62f);
        for (int e = 0; e < 3; e++) {
            Point a = lerp(in[n], in[n + 1], e / 3.f), b0 = lerp(out[n], out[n + 1], e / 3.f);
            for (int k = 0; k <= m; k++) {
                float t = k / (float)m, q = powf(t, .72f) * 8.5f + .28f * sinf(s * 9 - lg_time * 1.1f), w = q - floorf(q);
                float gx0 = mixf(in[n + 1].x - in[n].x, out[n + 1].x - out[n].x, t), gy0 = mixf(in[n + 1].y - in[n].y, out[n + 1].y - out[n].y, t);
                Ink p = wv_blue(.62f + .30f * t + .10f * sinf(floorf(q) * 2.1f));
                if (w < .34f)
                    p = wv_blue(.04f + .34f * t);
                p.ch = slope_glyph(gx0, gy0);
                if (t > .965f || t < .02f)
                    p = (Ink){.96f, .94f, .84f, .9f, p.ch};
                lg_put(lg_i(mixf(a.x, b0.x, t)), lg_j(mixf(a.y, b0.y, t)), lg_lit(p, .95f + .25f * s));
            }
        }
    }
    // Claws of foam along the lip: hooked fingers, each with smaller ones.
    const Ink foam = {1.0f, .97f, .86f, .92f, 0}, shade0 = {.60f, .74f, .78f, .6f, 0};
    for (int n = 0; n < 64; n++) {
        float r = rand1(n + 7), q = n < 40 ? mixf(.50f, 1, n / 39.f) : mixf(1, .74f, (n - 40) / 23.f);
        const Point *c0 = n < 40 ? out : in;
        int k = MIN(WV_N - 2, (int)(q * (WV_N - 1)));
        float dx = c0[k + 1].x - c0[k].x, dy = c0[k + 1].y - c0[k].y, l = 1 / fmaxf(hypotf(dx, dy), 1e-5f), sgn = n < 40 ? 1 : -.55f;
        float ang = atan2f(-dx * l * sgn, dy * l * sgn), size = (.045f + .075f * r) * (.35f + .65f * sat((q - .45f) * 3)) * (.8f + .3f * f);
        ang += .35f * sinf(lg_time * 1.7f + n);
        for (int a = 0; a < 3; a++) { // main finger and two side hooks
            float x = c0[k].x, y = c0[k].y, h = ang + (a - 1) * .75f;
            for (int e = 0; e < 11; e++) {
                float g = e / 10.f, w = size * (.27f * (1 - g) + .03f);
                for (int o = -2; o <= 2; o++) {
                    float px = x - sinf(h) * w * o * .5f, py = y + cosf(h) * w * o * .5f;
                    Ink z = o == 2 ? shade0 : foam;
                    z.ch = g > .82f ? (o ? 0 : 'o') : 0;
                    lg_put(lg_i(px), lg_j(py), z);
                }
                x += cosf(h) * size * .23f, y += sinf(h) * size * .23f;
                h += (.10f + .26f * g) * (cosf(h) > -.2f || n >= 40 ? 1 : -1); // they all hook downwards
            }
        }
    }
    // Spray: a little from the lip always, a lot when the wave lands.
    int more = slam ? 0 : f > .55f && wv_vel > .1f ? 34 : (int)(dt * 60 + rand1(wv_new * 7 + 1)) * (f < .2f);
    for (int n = 0; n < more; n++) {
        WvDrop *d = &wv_drop[wv_new++ % WV_DROPS];
        float r = rand1(wv_new * 3), q = rand1(wv_new * 5 + 2), z = rand1(wv_new * 11 + 4);
        int k = MIN(WV_N - 1, (int)((.60f + .40f * r) * (WV_N - 1)));
        bool burst = f > .5f;
        *d = (WvDrop){out[k].x, out[k].y, (q - .35f) * (burst ? 2.4f : .75f), -(burst ? .5f + 2.1f * z : .12f + .45f * z), 1};
    }
    wv_swell(1);
    wv_boat(side * .52f + .10f * sinf(lg_time * .21f), 1, 1.0f);
    wv_boat(-side * .70f + .12f * sinf(lg_time * .17f + 2), 1, .85f);
    for (int n = 0; n < WV_DROPS; n++) {
        WvDrop *d = &wv_drop[n];
        if (d->life <= 0)
            continue;
        d->vy += 1.9f * dt, d->x += d->vx * dt, d->y += d->vy * dt, d->life -= dt * .55f;
        if (d->y > wv_sea(2, d->x))
            d->life = 0;
        else
            lg_put(lg_i(d->x), lg_j(d->y), (Ink){1.0f, .97f, .86f, .8f, d->life > .75f ? 'O' : d->life > .5f ? 'o' : d->life > .25f ? '*' : '.'});
    }
    wv_swell(2);
    for (int k = 0; k < GW * GH; k++) { // a warm lantern at the pointer
        float l = expf(-(sq(lg_x(k % GW) - lg_px) + sq(lg_y(k / GW) - lg_py)) * 5) * .30f;
        lg_buf[k].r *= .92f + l * 1.2f, lg_buf[k].g *= .92f + l, lg_buf[k].b *= .92f + .5f * l;
    }
    lg_show(.96f, .84f);
}

// ---- phoenix: the bird is drawn as strokes that also pour heat into a fire
// simulation. Everything that looks like flame is that field.
#define PX_TAIL 7
#define PX_NODES 15
#define PX_EMBERS 320
static float *px_heat, *px_next;
static Point px_pos, px_v, px_tail[PX_TAIL][PX_NODES];
static WvDrop px_ember[PX_EMBERS];
static float px_flap, px_dead; // px_dead: seconds since it burst; < 0 = alive
static int px_new;
static void px_fire(float x, float y, float h) {
    int i = lg_i(x), j = lg_j(y);
    if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
        px_heat[j * GW + i] = fmaxf(px_heat[j * GW + i], h);
}
static void px_quill(Point a, Point b, Point c0, float w, float heat, float glow) { // a feather
    int n = 2 + (int)((separation(a, b) + separation(b, c0)) * PH / CW * .55f);
    for (int s = 0; s <= n; s++) {
        float t = s / (float)n;
        Point p = lerp(lerp(a, b, t), lerp(b, c0, t), t), q = lerp(b, c0, t), o = lerp(a, b, t);
        float dx = q.x - o.x, dy = q.y - o.y, l = 1 / fmaxf(hypotf(dx, dy), 1e-5f), r = w * sinf(LG_PI * (.12f + .80f * t));
        for (float e = -r; e <= r + 1e-6f; e += .012f)
            px_fire(p.x - dy * l * e, p.y + dx * l * e, heat * (.12f + 1.05f * t * t));
        int i = lg_i(p.x), j = lg_j(p.y);
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH) {
            float k = glow * (1 - .45f * t);
            lg_buf[j * GW + i] = (Ink){1.45f * k, .92f * k, .32f * k, .62f + .3f * k, t < .55f ? 0 : slope_glyph(dx, dy)};
        }
    }
}
static void px_throw(float x, float y, float vx, float vy, float life) {
    px_ember[px_new++ % PX_EMBERS] = (WvDrop){x, y, vx, vy, life};
}
static void phoenix(bool first) {
    float dt = lg_clock(first), side = PW / (float)PH;
    if (first) {
        free(px_heat), free(px_next);
        px_heat = calloc((size_t)GW * GH, 4), px_next = calloc((size_t)GW * GH, 4);
        if (!px_heat || !px_next)
            exit(1);
        px_pos = P(lg_px, lg_py), px_v = P(0, 0), px_dead = -1, px_flap = 1.1f;
        for (int k = 0; k < PX_TAIL; k++)
            for (int n = 0; n < PX_NODES; n++)
                px_tail[k][n] = P(lg_px + (k - 3) * .012f * n, lg_py + .06f * n);
        memset(px_ember, 0, sizeof px_ember);
    }
    // A flick burns it to ash; it comes back out of its own embers.
    if (px_dead < 0 && lg_flick(24, 1.2f)) {
        px_dead = 0;
        for (int n = 0; n < 200; n++) {
            float a = rand1(n * 3 + (int)(lg_time * 50)) * tau, r = .3f + 1.5f * rand1(n * 5 + 1);
            px_throw(px_pos.x, px_pos.y, cosf(a) * r, sinf(a) * r - .2f, .6f + .7f * rand1(n));
        }
    }
    float grow = 1;
    if (px_dead >= 0) {
        px_dead += dt;
        grow = step3(2.0f, 3.1f, px_dead);
        if (px_dead > 3.1f)
            px_dead = -1, lg_rest = 0;
    }
    // Flight: a damped spring towards a slow figure of eight round the pointer.
    float busy = px_dead >= 0 ? .25f : 1, gx0 = lg_px + .26f * sinf(lg_time * .55f), gy0 = lg_py * .72f - .10f + .13f * sinf(lg_time * 1.1f);
    gx0 = fminf(fmaxf(gx0, -fmaxf(side - .85f, 0)), fmaxf(side - .85f, 0)); // keep both wings in view
    px_v.x += ((gx0 - px_pos.x) * 7 * busy - px_v.x * 3.4f) * dt, px_v.y += ((gy0 - px_pos.y) * 7 * busy - px_v.y * 3.4f) * dt;
    px_pos.x += px_v.x * dt, px_pos.y += px_v.y * dt;
    float speed = hypotf(px_v.x, px_v.y);
    px_flap += dt * (3.3f + 3.0f * sat(speed) + 2.5f * sat(-px_v.y));

    // The fire moves first: up, sideways with the turbulence, and it cools.
    float lift = dt * PH / CH, cool = dt * .80f, keep = expf(-dt * 1.5f);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float h0 = px_heat[j * GW + i], n = noise(i * .10f + 9, j * .17f + lg_time * 2.1f) - .5f, m = noise(i * .27f + 70, j * .42f + lg_time * 3.7f) - .5f;
            float x = i - (n * 26 + m * 20) * dt * (.5f + h0) * 1.5f, y = j + lift * (.16f + .52f * h0 + .22f * m);
            px_next[j * GW + i] = (int)y >= GH - 1 ? 0 : fmaxf(sample(px_heat, x, y) * keep - cool * (.6f + 1.2f * grain[j * GW + i]), 0);
        }
    float *swap = px_heat;
    px_heat = px_next, px_next = swap;

    for (int k = 0; k < GW * GH; k++)
        lg_buf[k] = SH_NONE;
    Point o = px_pos;
    if (px_dead >= 0 && px_dead < .55f) // the shell of the blast
        for (int n = 0; n < 420; n++) {
            float a = n * tau / 420, r = px_dead * 2.0f + .05f * sinf(a * 7 + lg_time * 9);
            px_fire(o.x + cosf(a) * r, o.y + sinf(a) * r, 1.25f - 1.5f * px_dead);
            px_fire(o.x + cosf(a) * r * .9f, o.y + sinf(a) * r * .9f, 1.1f - 1.5f * px_dead);
        }
    if (px_dead > .8f && px_dead < 2.7f) { // sparks spiral home and the heart beats
        float g = (px_dead - .8f) / 1.9f, r = .55f * powf(1 - g, 1.4f) + .02f;
        for (int n = 0; n < 9; n++) {
            float a = n * tau / 9 + px_dead * 5.5f;
            px_fire(o.x + cosf(a) * r, o.y + sinf(a) * r, .55f + .5f * g);
        }
        float beat = (.02f + .085f * g) * (1 + .35f * sinf(lg_time * 15));
        for (float y = -beat; y <= beat; y += .02f)
            for (float x = -beat; x <= beat; x += .012f)
                if (hypotf(x, y) < beat)
                    px_fire(o.x + x, o.y + y, .6f + .7f * g);
    }
    float bank = fmaxf(-.55f, fminf(.55f, px_v.x * .42f)), cb = cosf(bank), sb = sinf(bank), sc = .98f * grow;
#define PXP(a, b) P(o.x + ((a) * cb - (b) * sb) * sc, o.y + ((a) * sb + (b) * cb) * sc)
    if (grow > .02f) {
        float up = sinf(px_flap), late = sinf(px_flap - .75f), glow = .25f + .75f * grow;
        for (int w = -1; w <= 1; w += 2) {
            Point sh = P(.045f * w, -.07f), el = P(.28f * w, -.17f - .13f * up), wr = P(.56f * w, -.17f - .32f * up);
            for (int k = 0; k < 13; k++) { // primaries at the wrist, secondaries along the arm
                float t = k / 12.f, a = t < .5f ? t / .5f : 1, q = t < .5f ? 0 : (t - .5f) / .5f;
                Point root = t < .5f ? lerp(wr, el, a) : lerp(el, sh, q);
                float th = mixf(-.42f - .50f * up, 1.40f, powf(t, .66f)), len = mixf(.62f, .26f, powf(t, .7f)) * (.92f + .08f * cosf(k * 2.4f)), dr = .10f * (late - up) + .04f;
                float ex = cosf(th) * w * len, ey = sinf(th) * len;
                Point mid = P(root.x + ex * .55f, root.y + ey * .55f - .02f), end = P(root.x + ex, root.y + ey + dr * (1.2f - t) + .03f);
                px_quill(PXP(root.x, root.y), PXP(mid.x, mid.y), PXP(end.x, end.y), .020f * sc, .80f, glow);
                if (k % 2 == 0) // coverts
                    px_quill(PXP(root.x, root.y), PXP(root.x + ex * .2f, root.y + ey * .2f), PXP(root.x + ex * .42f, root.y + ey * .42f), .012f * sc, .5f, glow * 1.05f);
                if (k < 5 && rand1(k + (int)(lg_time * 30) * 7 + w) > .80f) {
                    Point e = PXP(end.x, end.y);
                    px_throw(e.x, e.y, px_v.x * .3f + (rand1(px_new * 3) - .5f) * .3f, -.1f - .3f * rand1(px_new), .8f + .6f * rand1(px_new * 7));
                }
            }
            px_quill(PXP(sh.x, sh.y), PXP(el.x, el.y - .03f), PXP(wr.x, wr.y), .022f * sc, .5f, 1.15f * glow);
        }
        // Tail: seven ropes that trail behind and end in an eye.
        for (int k = 0; k < PX_TAIL; k++) {
            float s = (k - 3) / 3.f;
            Point *n = px_tail[k];
            n[0] = PXP(s * .035f, .15f);
            for (int e = 1; e < PX_NODES; e++) {
                float link = (.050f - .009f * fabsf(s)) * sc + .001f, sway = .010f * sinf(lg_time * 2.6f - e * .55f + k * 1.3f);
                Point want = P(n[e].x + sway + s * .0075f, n[e].y + dt * .55f);
                float dx = want.x - n[e - 1].x, dy = want.y - n[e - 1].y, l = fmaxf(hypotf(dx, dy), 1e-4f);
                n[e] = P(n[e - 1].x + dx / l * link, n[e - 1].y + dy / l * link);
                px_quill(n[e - 1], lerp(n[e - 1], n[e], .5f), n[e], .008f * sc, .62f - .02f * e, glow * (1 - .035f * e));
            }
            Point e = n[PX_NODES - 1];
            for (float a = 0; a < tau; a += .5f)
                px_fire(e.x + cosf(a) * .028f * sc, e.y + sinf(a) * .036f * sc, .85f);
            lg_put(lg_i(e.x), lg_j(e.y), (Ink){.55f, 1.0f, .85f, .9f, '@'});
        }
        // Body, neck and a crested head that looks at the pointer.
        float turn = fmaxf(-1, fminf(1, (lg_px - o.x) * 2.5f)), nod = .02f * up;
        for (float y = -.13f; y < .20f; y += .013f) {
            float w = .066f * sqrtf(fmaxf(0, 1 - sq((y - .02f) / .175f)));
            for (float x = -w; x <= w; x += .009f) {
                Point q = PXP(x, y);
                float l = (1.05f - .5f * fabsf(x) / .066f) * glow, f = fmodf((y + 1) / .030f + (int)(fabsf(x) / .02f) * .5f, 1);
                px_fire(q.x, q.y, .42f);
                lg_put(lg_i(q.x), lg_j(q.y), (Ink){1.2f * l, (.62f + .2f * f) * l, .20f * l, .5f + .4f * f, f < .4f ? 'v' : 0});
            }
        }
        Point head = P(.055f * turn, -.285f + nod), beak = P(head.x + .075f * (turn < 0 ? -1 : 1) * (.45f + .55f * fabsf(turn)), head.y + .022f);
        for (int e = -1; e <= 1; e++)
            px_quill(PXP(e * .020f, -.11f), PXP(-.030f * turn + e * .015f, -.20f), PXP(head.x + e * .012f, head.y), .012f * sc, .35f, 1.1f * glow);
        for (int e = 0; e < 5; e++) { // crest
            float a = -LG_PI / 2 - turn * .5f + (e - 2) * .34f;
            px_quill(PXP(head.x, head.y - .02f), PXP(head.x + cosf(a) * .06f, head.y - .02f + sinf(a) * .06f), PXP(head.x + cosf(a) * .10f - .02f * turn, head.y - .02f + sinf(a) * .115f), .006f * sc, .5f, glow);
        }
        for (float y = -.030f; y <= .030f; y += .011f)
            for (float x = -.032f; x <= .032f; x += .009f)
                if (sq(x / .033f) + sq(y / .031f) < 1) {
                    Point q = PXP(head.x + x, head.y + y);
                    lg_put(lg_i(q.x), lg_j(q.y), (Ink){1.2f * glow, .86f * glow, .36f * glow, .9f, 0});
                }
        Point q = PXP(head.x, head.y), e0 = PXP(beak.x, beak.y), eye0 = PXP(head.x + .012f * turn, head.y - .006f);
        lg_line(q.x, q.y + .008f, e0.x, e0.y, (Ink){1.2f, .45f, .10f, 1, turn < 0 ? '<' : '>'}, 1);
        lg_put(lg_i(eye0.x), lg_j(eye0.y), (Ink){.10f, .02f, .02f, 1, '@'});
    }
    for (int n = 0; n < PX_EMBERS; n++) {
        WvDrop *d = &px_ember[n];
        if (d->life <= 0)
            continue;
        d->life -= dt * .7f, d->vx *= 1 - dt * 1.3f, d->vy += (-.10f - d->vy) * dt * 1.2f;
        d->x += (d->vx + .22f * (noise(d->x * 5, lg_time + n) - .5f)) * dt, d->y += d->vy * dt;
        if (d->life > .75f)
            px_fire(d->x, d->y, d->life * .55f);
        int i = lg_i(d->x), j = lg_j(d->y);
        if (d->life > 0 && (unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH && lg_buf[j * GW + i].d < 0)
            lg_buf[j * GW + i] = (Ink){1.1f * sat(d->life * 1.6f), .55f * sat(d->life), .14f * d->life, .6f, d->life > .7f ? '*' : d->life > .35f ? '+' : '.'};
    }
    // Compose: a cold valley at night, lit by the bird.
    float lit = px_dead >= 0 && px_dead < 2 ? .25f + 1.1f * expf(-px_dead * 2.5f) : .35f + .65f * grow;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            int k = j * GW + i;
            float x = lg_x(i), y = lg_y(j), h = px_heat[k], dx = x - o.x, dy = y - o.y, glow = lit * expf(-(dx * dx + dy * dy) * 1.0f);
            float v = sat((y + 1) * .5f);
            Ink p = inked(.022f + .05f * v, .030f + .055f * v, .085f + .11f * v, .09f + .06f * v);
            if (grain[k] > .988f && y < .3f)
                p = (Ink){.55f, .58f, .72f, .2f, grain[k] > .996f ? '+' : '.'};
            for (int r = 0; r < 3; r++) { // ridges, near ones catch the light
                float t = .36f + .17f * r - (.20f - .03f * r) * noise((x + lg_px * .04f * (r + 1)) * (1.5f + r * .8f) + r * 31, 7) - .05f * noise(x * 9 + r * 11, 3);
                if (y > t) {
                    float d = y - t, l = .55f + .20f * r, warm = glow * expf(-d * 7) * 1.7f;
                    p = inked(.045f * l + .85f * warm, .055f * l + .33f * warm, .12f * l + .10f * warm, .16f + .05f * r + .5f * warm);
                    p.ch = d < .022f ? '^' : 0;
                }
            }
            p.r += .16f * glow, p.g += .055f * glow, p.b += .020f * glow, p.d += .10f * glow;
            if (h > .015f) { // black body, in the colours of a wood fire
                float a = sat(h * 2.6f), q = sat(h);
                Ink f = inked(.20f + .95f * sat(q * 1.35f), .025f + .16f * q + .66f * q * q * q, .035f + .03f * q + .26f * powf(q, 5), .14f + .80f * q);
                p = lg_mix(p, f, a), p.ch = 0;
            }
            Ink s = lg_buf[k];
            if (s.d >= 0)
                p = (Ink){fmaxf(p.r, s.r), mixf(p.g, s.g, .85f), mixf(p.b, s.b, .85f), s.d, s.ch};
            lg_buf[k] = p;
        }
    lg_show(.84f, .40f);
}

// ---- hourglass: every grain is simulated. The grid belongs to the glass, so
// tilting or turning it only changes which way is down.
#define HG_W 66
#define HG_H 110
static unsigned char hg_sand[HG_H][HG_W];
static bool hg_in[HG_H][HG_W];
static float hg_half[HG_H], hg_ang, hg_vel, hg_debt, hg_dry;
static int hg_turns;
static uint32_t hg_seed;
static float hg_wide(float y) { // half width of the glass, y in rows
    float v = fabsf(y - HG_H * .5f) / (HG_H * .5f), w = 1.6f + 27.5f * powf(sinf(fminf(v * 1.18f, 1) * LG_PI * .5f), 1.7f);
    return v > .84f ? w * sqrtf(1 - .62f * sq((v - .84f) / .16f)) : w;
}
static float hg_rand(void) {
    hg_seed = hg_seed * 1664525u + 1013904223u;
    return (hg_seed >> 8) * (1 / 16777216.f);
}
static bool hg_free(int x, int y) { return (unsigned)x < HG_W && (unsigned)y < HG_H && hg_in[y][x] && !hg_sand[y][x]; }
static void hg_pour(float angle) {
    static const signed char dir[8][2] = {{1, 0}, {1, 1}, {0, 1}, {-1, 1}, {-1, 0}, {-1, -1}, {0, -1}, {1, -1}};
    float gx0 = sinf(angle), gy0 = cosf(angle), a = atan2f(gy0, gx0) / (LG_PI / 4) + 8;
    bool right = fabsf(gx0) < .25f ? hg_rand() < .5f : gx0 > 0; // no lean when upright
    // Visit the lowest grains first so a column falls together.
    for (int m = 0; m < HG_H; m++)
        for (int n = 0; n < HG_W; n++) {
            int y = gy0 > 0 ? HG_H - 1 - m : m, x = right ? HG_W - 1 - n : n;
            unsigned char s = hg_sand[y][x];
            if (!s)
                continue;
            if (abs(2 * y + 1 - HG_H) < 2 && hg_rand() < .68f)
                continue; // the neck lets them by a few at a time
            int k = (int)(a + hg_rand()), t = hg_rand() < .5f ? 1 : -1;
            int turn[3] = {0, t, -t};
            for (int e = 0; e < 3; e++) {
                const signed char *d = dir[(k + turn[e] + 8) & 7];
                if (e && hg_rand() < .25f)
                    continue; // a little friction: slopes settle, not shimmer
                if (hg_free(x + d[0], y + d[1])) {
                    hg_sand[y][x] = 0, hg_sand[y + d[1]][x + d[0]] = s;
                    break;
                }
            }
        }
}
static Ink hg_colour(unsigned char s) { // strata: gold, rose, violet, teal
    static const float c[5][3] = {{1.0f, .80f, .34f}, {1.0f, .50f, .24f}, {.95f, .28f, .42f}, {.60f, .30f, .85f}, {.24f, .66f, .86f}};
    float q = (s - 1) / 254.f * 3.999f;
    int k = q;
    float f = step3(.3f, .7f, q - k), l = .86f + .28f * rand1(s * 77u);
    return inked(mixf(c[k][0], c[k + 1][0], f) * l, mixf(c[k][1], c[k + 1][1], f) * l, mixf(c[k][2], c[k + 1][2], f) * l, .72f);
}
static void hg_numeral(int hour, float x, float y, float s, Ink c) {
    static const char *roman[] = {"XII", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI"};
    const char *r = roman[hour];
    float w = 0;
    for (const char *q = r; *q; q++)
        w += *q == 'I' ? .5f : 1;
    x -= w * s * .5f;
    for (; *r; r++) {
        float e = (*r == 'I' ? .5f : 1) * s, m = x + e * .5f, k = e * .40f;
        if (*r == 'I')
            lg_line(m, y - s * .8f, m, y + s * .8f, c, 1);
        else if (*r == 'V')
            lg_line(x + .1f * s, y - s * .8f, m, y + s * .8f, c, 1), lg_line(m, y + s * .8f, x + e - .1f * s, y - s * .8f, c, 1);
        else
            lg_line(m - k, y - s * .8f, m + k, y + s * .8f, c, 1), lg_line(m + k, y - s * .8f, m - k, y + s * .8f, c, 1);
        x += e;
    }
}
static void hourglass(bool first) {
    float dt = lg_clock(first);
    if (first) {
        memset(hg_sand, 0, sizeof hg_sand), memset(hg_in, 0, sizeof hg_in);
        hg_ang = hg_vel = hg_debt = hg_dry = 0, hg_turns = 0, hg_seed = 12345;
        for (int y = 0; y < HG_H; y++) {
            hg_half[y] = hg_wide(y + .5f);
            for (int x = 0; x < HG_W; x++) {
                hg_in[y][x] = fabsf(x + .5f - HG_W * .5f) < hg_half[y] && y > 0 && y < HG_H - 1;
                if (hg_in[y][x] && y > 14 && y < HG_H / 2)
                    hg_sand[y][x] = 1 + (int)(fminf(sat((y - 14) / 38.f + .05f * sinf(x * .3f)), .999f) * 254);
            }
        }
        for (int n = 0; n < 420; n++) // the still already has a pile below
            hg_pour(0);
    }
    // Which bulb is on top, and is it empty?
    int top = 0;
    bool flipped = cosf(hg_ang) < 0;
    for (int y = 0; y < HG_H / 2 - 1; y++)
        for (int x = 0; x < HG_W; x++)
            top += hg_sand[flipped ? HG_H - 1 - y : y][x] != 0;
    hg_dry = top < 6 ? hg_dry + dt : 0;
    if (lg_flick(1e9f, 1.3f) || hg_dry > 1.4f)
        hg_turns++, hg_dry = 0, lg_rest = 0;
    float want = hg_turns * LG_PI + lg_px * .42f + .035f * sinf(lg_time * .7f);
    hg_vel += ((want - hg_ang) * 15 - hg_vel * 5.2f) * dt, hg_ang += hg_vel * dt;
    if (hg_turns > 40 && fabsf(hg_vel) < .5f)
        hg_turns -= 40, hg_ang -= 40 * LG_PI;
    for (hg_debt += dt * 78; hg_debt >= 1; hg_debt--)
        hg_pour(hg_ang);

    // Behind it: star trails wheeling round the pole and a dial with the real time.
    float px0 = -lg_px * .05f, py0 = -lg_py * .04f;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i) - px0, y = lg_y(j) - py0, r = hypotf(x, y), a = atan2f(y, x);
            float ring = r / .030f, id = floorf(ring), turn = a / tau + lg_time * .0035f + rand1((int)id + 9), arc = turn * (3 + (int)(id * .16f));
            float k = arc - floorf(arc), s = rand1((uint32_t)(int)id * 57u + (uint32_t)(int)(floorf(arc) + 64) % (3 + (int)(id * .16f)) * 911u);
            float v = expf(-r * r * .9f);
            Ink p = inked(.030f + .085f * v, .034f + .050f * v, .085f + .15f * v, .10f + .16f * v);
            if (r > .30f && s > .38f && k < .20f + .5f * s) {
                float l = powf(k / (.20f + .5f * s), 1.6f) * (.25f + .75f * s) * (r < .95f ? .55f : 1);
                p.r += .55f * l, p.g += .60f * l, p.b += .85f * l, p.d = .15f + .3f * l;
                if (l > .12f)
                    p.ch = along(x, y);
            }
            float e = fabsf(r - .955f), e2 = fabsf(r - .70f);
            if (e < .016f || e2 < .009f)
                p = (Ink){.74f, .52f, .24f, .5f, along(x, y)};
            lg_buf[j * GW + i] = p;
        }
    for (int n = 0; n < 60; n++) {
        float a = n * tau / 60, c0 = sinf(a), s0 = -cosf(a), in = n % 5 ? .915f : .885f;
        lg_line(px0 + c0 * in, py0 + s0 * in, px0 + c0 * .945f, py0 + s0 * .945f, (Ink){.90f, .66f, .32f, .6f, 0}, 1);
    }
    for (int n = 0; n < 12; n++)
        hg_numeral(n, px0 + sinf(n * tau / 12) * .80f, py0 - cosf(n * tau / 12) * .80f, .062f, (Ink){1.0f, .76f, .38f, .8f, 0});
    struct timespec ts;
    struct tm tm;
    clock_gettime(CLOCK_REALTIME, &ts);
    localtime_r(&ts.tv_sec, &tm);
    float sec = tm.tm_sec + ts.tv_nsec * 1e-9f, min = tm.tm_min + sec / 60, hour = tm.tm_hour % 12 + min / 60;
    float hands[3][3] = {{hour / 12, .50f, .020f}, {min / 60, .68f, .012f}, {sec / 60, .90f, 0}};
    for (int n = 0; n < 3; n++) {
        float a = hands[n][0] * tau, c0 = sinf(a), s0 = -cosf(a);
        for (float w = -hands[n][2]; w <= hands[n][2] + 1e-6f; w += .012f)
            lg_line(px0 - s0 * w, py0 + c0 * w, px0 + c0 * hands[n][1] - s0 * w * .3f, py0 + s0 * hands[n][1] + c0 * w * .3f, n == 2 ? (Ink){1.1f, .30f, .20f, .8f, 0} : (Ink){.95f, .72f, .36f, .75f, 0}, 1);
    }

    // The glass itself, drawn by turning each cell into its frame.
    const float U = .0158f;
    float ca = cosf(hg_ang), sa = sinf(hg_ang);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), y = lg_y(j), X = (x * ca + y * sa) / U, Y = (-x * sa + y * ca) / U, ay = fabsf(Y), ax0 = fabsf(X);
            if (ay > 63 || ax0 > 40)
                continue;
            Ink *p = &lg_buf[j * GW + i];
            float near = expf(-(sq(x - lg_px) + sq(y - lg_py)) * 6);
            if (ay > 55 && ax0 < (ay > 58.5f ? 38 : 34)) { // turned brass ends
                float l = .62f + .40f * (1 - sq((X * ca * .8f + 8) / 40)) + .7f * near - .05f * (ay - 55);
                bool bead = ay > 57 && ay < 60;
                *p = (Ink){.92f * l, .60f * l, .24f * l, .62f, bead ? (fmodf(X + 80, 4) < 2 ? 'O' : 'o') : 0};
                continue;
            }
            if (ay <= 55 && ax0 > 32.2f && ax0 < 35.6f) { // twisted posts
                float t = sinf(Y * .55f + (X > 0 ? X : -X) * 1.1f), l = .60f + .30f * t + .7f * near;
                *p = (Ink){.86f * l, .52f * l, .21f * l, .5f + .2f * t, t > .2f ? (sa * ca > .3f ? '\\' : '/') : 0};
                continue;
            }
            int gx0 = (int)floorf(X + HG_W * .5f), gy0 = (int)floorf(Y + HG_H * .5f);
            if ((unsigned)gx0 >= HG_W || (unsigned)gy0 >= HG_H)
                continue;
            float edge = hg_half[gy0] - ax0;
            if (edge < -1.5f)
                continue;
            unsigned char s = hg_in[gy0][gx0] ? hg_sand[gy0][gx0] : 0;
            if (s) {
                bool open = hg_free(gx0, gy0 - (ca > 0 ? 1 : -1));
                *p = hg_colour(s);
                float l = .70f + .16f * sat(edge * .12f) + (open ? .34f : 0) + .75f * near;
                p->r *= l, p->g *= l, p->b *= l, p->d = open ? .95f : .74f;
            } else {
                p->r = p->r * .62f + .035f, p->g = p->g * .66f + .055f, p->b = p->b * .72f + .085f, p->d *= .8f;
                if (edge < 1.1f || gy0 == 0 || gy0 == HG_H - 1) { // wall of the glass
                    float slope = (hg_half[MIN(gy0 + 1, HG_H - 1)] - hg_half[MAX(gy0 - 1, 0)]) * .5f * (X < 0 ? -1 : 1), dx = slope * ca - sa, dy = slope * sa + ca;
                    float l = .55f + .30f * (X * ca < 0) + 1.1f * near;
                    *p = (Ink){.55f * l, .82f * l, .95f * l, .5f, slope_glyph(dx, dy)};
                } else if (edge > 3 && edge < 4.6f && X * ca - Y * sa < 0 && ay > 22 && ay < 46) // a long reflection
                    *p = (Ink){.62f, .80f, .92f, .5f, ':'};
            }
        }
    lg_show(.86f, .52f);
}
