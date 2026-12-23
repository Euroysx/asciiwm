// Four pointer toys. Geometry is measured in output heights, never in cells.
static float stroke6(Point p, Point a, Point b) {
    float x = b.x - a.x, y = b.y - a.y;
    float t = sat(((p.x - a.x) * x + (p.y - a.y) * y) / (x * x + y * y + 1e-10f));
    return separation(p, lerp(a, b, t));
}
static Point here6(int i, int j) { return P((i + .5f) * CW / PH, (j + .5f) * CH / PH); }
static Ink glaze(Ink a, Ink b, float t) {
    Ink c = inked(mixf(a.r, b.r, t), mixf(a.g, b.g, t), mixf(a.b, b.b, t), mixf(a.d, b.d, t));
    c.ch = t > .5f ? b.ch : a.ch;
    return c;
}

// Plasma: generate the filaments once per frame, not once per cell. The
// brightest three share a moving contact, but take different paths to it.
static void discharge(Point a, Point b, float power, int channel) {
    float r = .026f;
    int x0 = MAX(0, (int)((fminf(a.x, b.x) - r) * PH / CW)), x1 = MIN(GW - 1, (int)((fmaxf(a.x, b.x) + r) * PH / CW));
    int y0 = MAX(0, (int)((fminf(a.y, b.y) - r) * PH / CH)), y1 = MIN(GH - 1, (int)((fmaxf(a.y, b.y) + r) * PH / CH));
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            int k = j * GW + i;
            float d = stroke6(here6(i, j), a, b);
            float w = power * (.67f * expf(-sq(d / .006f)) + .33f * expf(-sq(d / .016f)));
            if (w > field[channel][k])
                field[channel][k] = w;
        }
}
static void plasma(bool first) {
    float cx = .5f * PW / PH, cy = .448f, R = fminf(cx * .94f, .413f);
    float ax = mx / PH - cx, ay = my / PH - cy, ang = atan2f(ay, ax), reach = fminf(R, hypotf(ax, ay));
    for (int c = 0; c < 2; c++)
        memset(field[c], 0, (size_t)GW * GH * sizeof(float));
    for (int n = 0; n < 23; n++) {
        bool hot = n >= 20;
        float a = hot ? ang : n * tau / 20 + .28f * sinf(flow * .61f + n * 7) + flow * .12f;
        float len = hot ? reach : R * (.97f + .025f * sinf(n * 8 + flow)),
              bend = hot ? (n - 21) * .68f : .33f * sinf(n * 7 + flow);
        float power = hot ? 1.58f : .77f + .59f * rand1(n + 6);
        Point prev = P(cx, cy);
        for (int m = 1; m <= 40; m++) {
            float t = m / 40.f, w = 4 * t * (1 - t), z = noise(t * 9 + 3, n * 7 + flow * 2.4f) - .5f;
            float offset = w * (bend + .21f * sinf(9 * t + flow * 3 + n) + z * .42f);
            Point next = P(cx + len * t * cosf(a + offset), cy + len * t * sinf(a + offset));
            discharge(prev, next, power, hot);
            if (m == 27 && n % 2 == 0) {
                Point q = next;
                for (int f = 1; f <= 7; f++) {
                    float s = f / 7.f, al = a + offset + s * (n % 4 ? .34f : -.31f) + .05f * sinf(f + flow * 3);
                    Point end = P(cx + len * (t + .31f * s) * cosf(al), cy + len * (t + .31f * s) * sinf(al));
                    discharge(q, end, power * (1 - .65f * s), hot);
                    q = end;
                }
            }
            prev = next;
        }
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point v = here6(i, j);
            float x = v.x - cx, y = v.y - cy, r = hypotf(x, y) / R;
            float halo = expf(-4 * fabsf(r - 1)),
                  t = expf(-hypotf(x - reach * cosf(ang), y - reach * sinf(ang)) * 19);
            Ink p = inked(.06f + .20f * halo, .035f + .06f * halo, .16f + .4f * halo, .13f + .26f * halo);
            // A pair of oscilloscopes in the dark on either side of the glass.
            if (fabsf(x) > R + .025f && fabsf(y) < .23f) {
                float u = fabsf(x) - R, pulse = .045f + .12f * coast;
                float wave = pulse * sinf(44 * u + flow * 3) * sinf(15 * u + ang) * sat(7 * u);
                float trace = expf(-fabsf(y - wave) * 83);
                p.r += trace * (x > 0 ? .10f : .85f);
                p.g += trace * (x > 0 ? .95f : .19f);
                p.b += trace;
                p.d += trace * .83f;
                if (trace > .47f)
                    p.ch = '+';
            }
            if (v.y > .91f) {
                float l = expf(-sq(x / .38f) - (v.y - .91f) * 16) * (.75f + .24f * grain[k]);
                p = inked(.09f + l * .37f, .06f + .16f * l, .18f + .68f * l, .25f + .46f * l);
            }
            if (v.y > .775f && v.y < .946f && fabsf(x) < .185f + .55f * (v.y - .775f)) {
                float l = .44f + .25f * cosf(13 * x);
                p = inked(l * .74f, l * .66f, l, .25f + l);
                if (fabsf(v.y - .91f) < .008f || fabsf(v.y - .934f) < .005f)
                    p = inked(.92f, .26f, .65f, .87f), p.ch = '=';
            }
            if (r < 1.013f) {
                float cold = field[0][k], hot = field[1][k], ion = expf(-r * 4), pink = cold * (.25f + .9f * r * r),
                      edge = powf(r, 26);
                p = inked(.10f + pink + hot * .62f + .65f * ion + .55f * edge,
                          .035f + .24f * cold + hot + .2f * ion + .39f * edge,
                          .25f + cold + hot * 1.25f + .72f * ion + .85f * edge,
                          .16f + .65f * cold + hot + .6f * ion + .55f * edge);
                if (fabsf(x) < R * .046f && y > 0)
                    p = glaze(p, inked(.47f, .32f, .72f, .62f), .7f);
                if (r < .175f) {
                    float a = .66f + 2 * r + .36f * expf(-sq((x + .023f) / .016f) - sq((y + .030f) / .016f));
                    p = inked(a, .56f * a + .40f * r, a * .86f, a);
                }
                if (r > .986f)
                    p.ch = along(x, y);
                float shine = expf(-sq((r - .914f) * 40) - sq((atan2f(y, x) + 2.25f) * 3));
                p.r += shine;
                p.g += shine;
                p.b += shine;
                p.d += shine;
            }
            p.r += .47f * t;
            p.g += .95f * t;
            p.b += t;
            p.d += .62f * t;
            lay(i, j, p);
        }
}

// Frost: cache the ice crystals and the village behind them independently.
// The trail ages with distance travelled; stop moving and your drawing stays.
static void frost(bool first) {
    Point a = P(lx / PH, ly / PH), b = P(mx / PH, my / PH);
    float dist = separation(a, b), ax = PW / (float)PH;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point v = here6(i, j);
            float x = v.x, y = v.y, g = grain[k], X = x - ax * .5f;
            if (first) {
                float m = hypotf(X - .225f, y - .235f), glow = expf(-m * 5);
                Ink p = night_sky(x * PH, y * PH, k, 2, glow * 1.4f);
                if (m < .081f)
                    p = inked(1, .92f, .65f, 1);
                for (int q = 0; q < 3; q++) {
                    float u = x * (2.8f + q) + .27f * q,
                          ridge = .23f + .112f * q + .27f * fabsf(remainderf(u, 1)) + .085f * noise(u * 4, 2 + q);
                    float e = y - ridge;
                    if (e > 0) {
                        float snow = q ? 0 : step3(.095f, .01f, e) * (.48f + .34f * g);
                        float l = .34f - .10f * q + .07f * sinf(32 * x + 8 * y) + snow;
                        p = inked(l * .78f, l, l * 1.2f + .14f, l + .17f);
                    }
                }
                float bank = .70f + .045f * sinf(5 * x) + .024f * sinf(13 * x);
                if (y > bank) {
                    float l = .61f + .19f * noise(x * 6, y * 15) - .21f * (y - bank);
                    p = inked(l * .74f, l * .95f, l * 1.20f, l);
                }
                // Distant pines, then timber houses with amber windows.
                float dx = remainderf(x, .067f), h = .095f + .13f * rand1(18 + (int)roundf(x / .067f)),
                      u = (bank - y) / h;
                if (u > 0 && u < 1 && fabsf(dx) < .046f * (1 - u) * (.75f + .35f * cosf(20 * u)))
                    p = inked(.08f, .23f, .30f, .51f), p.ch = '^';
                for (int q = -4; q <= 4; q++) {
                    float s = q == 0 ? 1.32f : .64f + .32f * rand1(q + 10), xx = (X - q * .224f) / s,
                          yy = (.762f + .045f * sinf(q * 4) - y) / s;
                    if (fabsf(xx) > .14f || yy < 0 || yy > .36f)
                        continue;
                    if (q == 0 && fabsf(xx) < .046f && yy > .17f && yy < .36f - fabsf(xx) * 2.5f) {
                        p = yy > .244f ? inked(.23f, .16f, .25f, .5f) : inked(.82f, .52f, .34f, .7f);
                        if (hypotf(xx, yy - .215f) < .017f)
                            p = inked(1, .91f, .41f, .96f);
                    }
                    if (fabsf(xx) < .091f && yy < .113f) {
                        p = inked(.53f, .235f, .16f, .62f);
                        p.ch = j % 3 ? '#' : '=';
                        if (fabsf(fabsf(xx) - .055f) < .018f && yy > .038f && yy < .088f)
                            p = inked(1, .81f, .28f, 1);
                        if (fabsf(xx) < .016f && yy < .070f)
                            p = inked(.19f, .11f, .155f, .34f);
                    }
                    float roof = .20f - .86f * fabsf(xx);
                    if (yy < roof && yy > .091f)
                        p = roof - yy < .025f ? inked(.9f, .95f, 1, .91f) : inked(.45f, .15f, .10f, .55f);
                }
                if (y > .76f && fabsf(X - .11f * sinf((y - .76f) * 17)) < .015f + .29f * (y - .76f))
                    p = inked(.98f, .68f, .34f, .68f + .15f * g);
                field[0][k] = p.r;
                field[1][k] = p.g;
                field[2][k] = p.b;
                field[3][k] = p.d;
                field[4][k] = p.ch;
                // Sixfold branching in each jittered patch of ice.
                float l = 0;
                for (int q = 0; q < 2; q++) {
                    float scale = q ? 9 : 4.5f, tx = x * scale + q * .3f, ty = y * scale + q * .4f;
                    float dx = remainderf(tx, 1), dy = remainderf(ty, 1), r = hypotf(dx, dy);
                    float ang =
                        remainderf(atan2f(dy, dx) + 3 * lattice(30 + (int)roundf(tx), 8 + (int)roundf(ty)), tau / 6);
                    float along0 = r * cosf(ang), side = r * fabsf(sinf(ang));
                    float barb = fabsf(remainderf(along0 - side * .73f, .083f));
                    l = fmaxf(l, step3(.52f, .24f, r) * fmaxf(expf(-side * 68), .92f * expf(-barb * 86 - 6 * side)));
                }
                field[5][k] = l;
                field[6][k] = fbm(x * 6, y * 6);
                field[7][k] = step3(.50f, .365f, hypotf(X * .68f, y - .48f) + .18f * (field[6][k] - .5f));
            }
            float crystal = field[5][k], mist = field[6][k];
            float brush = step3(.116f, .079f, stroke6(v, a, b) + .021f * (mist - .5f));
            float clear = field[7][k] = fmaxf(brush, field[7][k] - dist * (.13f + .13f * mist));
            float l = .24f + .43f * mist + .58f * crystal + .13f * g;
            Ink ice = inked(.67f * l, .95f * l, 1.18f * l, .15f + .78f * l);
            if (crystal > .63f)
                ice.ch = '*';
            Ink town = {field[0][k], field[1][k], field[2][k], field[3][k], (char)field[4][k]};
            Ink p = glaze(ice, town, step3(.06f, .84f, clear));
            if (clear > .1f && clear < .8f && g > .87f)
                p = inked(.83f, .94f, 1, .9f), p.ch = 'o';
            if (fabsf(X) > .48f * ax || y < .028f || y > .965f || fabsf(fabsf(X) - .35f * ax) < .014f) {
                float w = .33f + .26f * noise(x * 118, y * 3);
                p = inked(w, w * .62f, w * .47f, w + .1f);
            }
            lay(i, j, p);
        }
}

// Folded paper. Local coordinates are mirrored about the nose, so each
// crease has a twin but the two sides catch different amounts of light.
static bool fold6(Point p, Point a, Point b, Point c) {
    float u = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    float v = (c.x - b.x) * (p.y - b.y) - (c.y - b.y) * (p.x - b.x);
    float w = (a.x - c.x) * (p.y - c.y) - (a.y - c.y) * (p.x - c.x);
    return (u >= 0 && v >= 0 && w >= 0) || (u <= 0 && v <= 0 && w <= 0);
}
static void fox(bool first) {
    Point gaze = wake(5), bug = P(mx / PH, my / PH);
    float ax = PW / (float)PH, cx = ax * .5f, ux = (gaze.x / W - .5f) * 2, uy = (gaze.y / H - .5f) * 2;
    float roll = .23f * ux + .085f * sinf(flow * 2) * coast, cs = cosf(roll), sn = sinf(roll);
    float size = fminf(.33f, ax * .35f), fx = cx + .105f * ux, fy = .47f + .074f * uy;
    float blink = powf(sat(sinf(flow * 3.2f) * 2 - 1), 8) * sat(coast * 4), ear = .15f * coast * sinf(flow * 5);
    float flap = .25f + .75f * fabsf(cosf(flow * 8));
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point v = here6(i, j);
            float x = v.x - cx, y = v.y, g = grain[k], d = separation(v, bug), lamp = expf(-d * 5.2f);
            float sun = hypotf(x, y - .455f), moon = step3(.404f, .394f, sun);
            Ink p = glaze(inked(.055f, .19f + .13f * y, .22f + .14f * y, .23f + .1f * g),
                          inked(.98f, .78f, .45f, .67f + .13f * g), moon);
            if (!moon) { // overlapping indigo paper fans
                float row = floorf(y / .076f), a = remainderf(x + row * .082f, .164f), b = y - row * .076f;
                float ring = hypotf(a, b + .015f);
                if (fabsf(remainderf(ring, .019f)) < .0036f)
                    p.ch = along(a, b + .015f), p.g += .125f, p.b += .165f;
            }
            float X = (v.x - fx) / size, Y = (y - fy) / size, xx = X * cs + Y * sn, yy = Y * cs - X * sn;
            int side = xx < 0 ? -1 : 1;
            Point u = P(fabsf(xx), yy), top = P(0, -.55f), brow = P(.56f, -.41f),
                  tip = P(.87f + ear * side, -1.22f + ear * side), cheek = P(.95f, .16f), chin = P(0, .88f),
                  nose = P(0, .72f), bridge = P(.275f, .235f), root = P(.76f, -.14f);
            float light = .91f + .13f * side * ux + .21f * lamp + .075f * g;
            Ink red = inked(1, .235f, .058f, .93f), rust = inked(.68f, .105f, .073f, .75f),
                amber = inked(1, .49f, .095f, .99f), ivory = inked(1, .936f, .767f, .95f),
                shadow = inked(.76f, .49f, .36f, .84f), black = inked(.046f, .034f, .065f, .29f);
            Ink paper = {0};
            // Ruff and shoulders stay put when the head tilts.
            Point chest = P(fabsf(x) / size, (y - .48f) / size);
            if (fold6(chest, P(0, .05f), P(.98f, 1.74f), P(0, 1.74f)))
                paper = rust;
            if (fold6(chest, P(0, .12f), P(.66f, .67f), P(0, 1.52f)))
                paper = side < 0 ? shadow : ivory;
            if (fold6(u, tip, P(.19f, -.38f), root))
                paper = red;
            if (fold6(u, tip, P(.72f, -.67f), P(.5f, -.74f)))
                paper = black;
            if (fold6(u, lerp(tip, root, .26f), P(.36f, -.42f), P(.69f, -.25f)))
                paper = rust;
            if (fold6(u, top, brow, bridge))
                paper = amber;
            if (fold6(u, brow, root, bridge))
                paper = red;
            if (fold6(u, root, cheek, bridge))
                paper = rust;
            if (fold6(u, top, bridge, nose))
                paper = side > 0 ? red : glaze(red, amber, .55f);
            if (fold6(u, cheek, bridge, nose))
                paper = ivory;
            if (fold6(u, cheek, chin, nose))
                paper = shadow;
            if (fold6(u, cheek, P(.54f, .29f), P(.80f, .43f)))
                paper = ivory;
            if (fold6(u, P(.17f, .64f), P(0, .81f), P(0, .61f)))
                paper = black;
            float eye = fabsf(u.x - .395f) / .155f, ey = u.y - .083f + (u.x - .395f) * .57f;
            if (eye < 1 && fabsf(ey) < .012f + .097f * (1 - eye) * (1 - blink)) {
                paper = black;
                if (hypotf(u.x - .395f - .035f * ux * side, ey - .024f * uy) < .035f * (1 - blink))
                    paper = inked(1, .93f, .35f, 1);
            }
            if (paper.d > 0) {
                p = paper;
                p.r *= light * 1.16f;
                p.g *= light * 1.1f;
                p.b *= light;
                p.d *= light;
            }
            p.r += lamp * .36f;
            p.g += lamp * .22f;
            p.d += lamp * .18f;
            float dx = fabsf(v.x - bug.x) / (.072f * flap), dy = (y - bug.y) / .065f;
            Point wing = P(dx, dy);
            if (fold6(wing, P(0, 0), P(1, -.85f), P(.70f, .09f)) ||
                fold6(wing, P(0, -.05f), P(.72f, .09f), P(.42f, .72f)))
                p = dy < -.37f * dx ? inked(1, 1, .75f, 1) : inked(1, .71f, .05f, 1);
            if (fabsf(v.x - bug.x) < .005f && fabsf(dy) < .36f)
                p = black, p.ch = '|';
            lay(i, j, p);
        }
    for (int n = 2; n < 20; n += 2) {
        Point q = wake(n);
        if (separation(q, gaze) * S > .06f * PH)
            put(q.x * S / CW, q.y * S / CH, n % 4 ? '+' : '.', 1, .84f, .31f);
    }
}

// Neon table. No clicks or key grabs: the pointer is a moving bumper.
// Both bats swing when you flick upwards. A drain serves the next ball.
static const Point pegs6[] = {{.5f, .245f}, {.31f, .36f}, {.69f, .36f}, {.42f, .53f},
                              {.58f, .53f}, {.16f, .20f}, {.84f, .20f}};
static struct {
    Point pos, vel, trail[12];
    float flash[7], flip;
    unsigned score;
} table6;
static Point bat6(int side, float reach) {
    return P(.5f + side * (.235f - .18f * reach), .762f + (.094f - .210f * table6.flip) * reach);
}
static bool rebound6(Point center, float radius, Point speed, float kick) {
    float dx = table6.pos.x - center.x, dy = table6.pos.y - center.y, d = hypotf(dx, dy);
    if (d >= radius)
        return false;
    Point normal = d < 1e-6f ? P(0, -1) : P(dx / d, dy / d);
    table6.pos = P(center.x + radius * normal.x, center.y + radius * normal.y);
    float approach = (table6.vel.x - speed.x) * normal.x + (table6.vel.y - speed.y) * normal.y;
    if (approach >= 0)
        return false;
    float impulse = kick - 1.94f * approach;
    table6.vel.x += normal.x * impulse;
    table6.vel.y += normal.y * impulse;
    return true;
}
static void play6(float width, Point a, Point b) {
    float dt = sat(coast * 4), was = table6.flip;
    table6.flip = fmaxf(was * .82f, sat((a.y - b.y) * 62));
    for (int q = 0; q < 7; q++)
        table6.flash[q] *= .90f;
    if (!dt)
        return;
    for (int n = 11; n > 0; n--)
        table6.trail[n] = table6.trail[n - 1];
    table6.trail[0] = table6.pos;
    Point *p = &table6.pos, *vel = &table6.vel;
    Point swipe = P(b.x - a.x, b.y - a.y);
    int steps = 4 + (int)(fminf(separation(a, b), 3) * 30);
    for (int step = 1; step <= steps; step++) {
        float f = dt / steps;
        vel->y += .00072f * f;
        p->x += vel->x * f;
        p->y += vel->y * f;
        rebound6(lerp(a, b, step / (float)steps), .065f, swipe, .006f);
        for (int q = 0; q < 7; q++) {
            Point c = P((pegs6[q].x - .5f) * width, pegs6[q].y);
            if (rebound6(c, .079f, P(0, 0), .007f) && table6.flash[q] < .55f) {
                table6.score += 100;
                table6.flash[q] = 1;
            }
        }
        for (int side = -1; side <= 1; side += 2) {
            Point c = bat6(side, 0), e = bat6(side, 1);
            c.x = (c.x - .5f) * width;
            e.x = (e.x - .5f) * width;
            float tx = e.x - c.x, ty = e.y - c.y,
                  t = sat(((p->x - c.x) * tx + (p->y - c.y) * ty) / (tx * tx + ty * ty + 1e-9f));
            rebound6(lerp(c, e, t), .038f, P(0, -.21f * (table6.flip - was) * t), .002f);
        }
        float wall = width * .5f - .023f;
        if (fabsf(p->x) > wall) {
            float side = copysignf(1, p->x);
            p->x = side * wall;
            vel->x = -side * fabsf(vel->x);
        }
        if (p->y < .08f)
            p->y = .08f, vel->y = fabsf(vel->y);
        if (p->y > 1.03f) {
            *p = P(.433f * width, .90f);
            *vel = P(-.009f, -.036f);
            for (int q = 0; q < 12; q++)
                table6.trail[q] = *p;
        }
        float speed = hypotf(vel->x, vel->y);
        if (speed > .037f)
            vel->x *= .037f / speed, vel->y *= .037f / speed;
    }
}
static void pinball(bool first) {
    const float cx = PW * .5f / PH, width = fmaxf(.44f, fminf(1.42f, cx * 1.72f));
    Point a = P(lx / PH - cx, ly / PH), b = P(mx / PH - cx, my / PH);
    if (first) {
        memset(&table6, 0, sizeof table6);
        table6.pos = P(-width * .27f, .58f);
        table6.vel = P(.014f, -.023f);
        for (int n = 0; n < 12; n++)
            table6.trail[n] = P(table6.pos.x - n * .012f, table6.pos.y + n * .018f);
    }
    play6(width, a, b);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point v = here6(i, j);
            v.x -= cx;
            float x = fabsf(v.x), y = v.y, edge = width * .5f - x, wall = fminf(edge, y - .055f), g = grain[k];
            Ink p = inked(.11f, .055f, .24f, .19f);
            if (wall < 0) {
                float r = fabsf(remainderf(x + y * .32f, .058f));
                if (r < .011f)
                    p = inked(.52f, .09f, .42f, .69f), p.ch = '/';
            } else {
                float ray = fabsf(remainderf(atan2f(y - .37f, v.x), tau / 30));
                float l = expf(-hypotf(x, y - .37f) * 3.3f) * (.35f + .65f * (ray < .05f));
                p = inked(.12f + .36f * l, .075f + .17f * l, .29f + .59f * l, .22f + .26f * l);
                if (g > .988f)
                    p.ch = '+', p.b += .36f, p.g += .22f;
            }
            float rail = expf(-fabsf(wall) * 52);
            p.r += rail;
            p.g += .10f * rail;
            p.b += .52f * rail;
            p.d += rail;
            if (fabsf(wall) < .009f)
                p = inked(1, .37f, .65f, 1), p.ch = y < .066f ? '=' : '#';
            if (edge > .025f && edge < .072f && y > .31f && y < .82f) {
                bool on = fmodf(y * 14 + flow, 1) < .65f;
                p = on ? inked(.19f, .85f, 1, .88f) : inked(.22f, .23f, .58f, .38f);
                p.ch = '^';
            }
            for (int q = 0; q < 7; q++) {
                float dx = v.x - (pegs6[q].x - .5f) * width, dy = y - pegs6[q].y;
                if (fabsf(dx) > .16f || fabsf(dy) > .16f)
                    continue;
                float r = hypotf(dx, dy), flash = table6.flash[q], l = expf(-fabsf(r - .052f) * 30) * (1 + flash);
                Ink c = q < 1   ? inked(1, .24f, .42f, .92f)
                        : q < 3 ? inked(.12f, .96f, 1, .95f)
                        : q < 5 ? inked(1, .68f, .12f, 1)
                                : inked(.61f, .33f, 1, .95f);
                p.r += c.r * l;
                p.g += c.g * l;
                p.b += c.b * l;
                p.d += l * .64f;
                if (r < .057f) {
                    p = c;
                    if (r < .041f)
                        p = glaze(c, inked(.10f, .05f, .21f, .15f), .77f);
                    if (r < .024f + .008f * cosf(5 * atan2f(dy, dx) + flow))
                        p = c, p.ch = '*';
                    p.r += flash;
                    p.g += flash;
                    p.b += flash;
                    p.d += flash;
                }
                if (flash > .13f && fabsf(r - .06f - (1 - flash) * .11f) < .007f)
                    p = c, p.ch = '+';
            }
            if (y > .58f) {
                int side = v.x < 0 ? -1 : 1;
                Point c = bat6(side, 0), e = bat6(side, 1);
                c.x = (c.x - .5f) * width;
                e.x = (e.x - .5f) * width;
                float d = stroke6(v, c, e);
                if (d < .024f)
                    p = inked(1, .37f + .6f * table6.flip, .48f, 1);
                if (d < .009f)
                    p = inked(1, 1, .72f, 1);
                if (separation(v, c) < .030f)
                    p = inked(.30f, 1, 1, 1), p.ch = 'O';
            }
            float cursor = separation(v, b), gl = expf(-fabsf(cursor - .043f) * 63);
            p.r += .15f * gl;
            p.g += gl;
            p.b += gl;
            p.d += gl;
            if (fabsf(cursor - .043f) < .007f)
                p.ch = 'O';
            for (int n = 11; n >= 0; n--)
                if (separation(v, table6.trail[n]) < .017f - n * .0007f)
                    p = glaze(p, inked(.98f, .44f, .99f, 1), .85f - n * .06f);
            float ball = separation(v, table6.pos);
            if (ball < .022f) {
                float h = sat(.55f + (table6.pos.y - y) * 23);
                p = inked(.42f + .58f * h, .56f + .44f * h, 1, 1);
            }
            lay(i, j, p);
        }
    // Five rows of ASCII LEDs per digit, readable even on the smaller table.
    static const char *digits[] = {"75557", "26227", "71747", "71717", "55711",
                                   "74717", "74757", "71111", "75757", "75717"};
    unsigned score = table6.score;
    for (int pos = 6; pos >= 0; pos--, score /= 10) {
        const char *bits = digits[score % 10];
        for (int row = 0; row < 5; row++)
            for (int col = 0; col < 3; col++) {
                bool on = (bits[row] - '0') & (4 >> col);
                put(GW / 2 - 13 + pos * 4 + col, (int)(.115f * PH / CH) - 2 + row, on ? '@' : '.', on ? 1 : .38f,
                    on ? .92f : .18f, on ? .36f : .30f);
            }
    }
}