// Mixtape: five pointer instruments. Scene positions use screen heights.
static Point cursor7(void) { return P(mx / PH, my / PH); }
static Point pixels7(Point a) { return P(a.x * PH, a.y * PH); }
static Ink spectrum7(float h, float l) {
    float c[3];
    tint(h, c);
    return inked(c[0] * l, c[1] * l, c[2] * l, .23f + .69f * l);
}

// Scratch the record by turning around its spindle. Angular inertia drives the
// two animated level meters (visual only; no audio device or audio input).
static float rpm7, angle7;
static void vinyl(bool first) {
    float aspect = PW / (float)PH, cx = aspect * .433f, R = fminf(.402f, aspect * .36f);
    Point a = P(lx / PH - cx, ly / PH - .5f), b = P(mx / PH - cx, my / PH - .5f);
    float radius = hypotf(b.x, b.y), turn = atan2f(a.x * b.y - a.y * b.x, a.x * b.x + a.y * b.y);
    if (first) {
        angle7 = -.42f;
        rpm7 = 0;
    }
    float grab = step3(.04f, .18f, radius / R) * step3(1.4f, .9f, radius / R);
    // Follow the hand while it moves, then coast. Adding torque every frame
    // would let inertia swallow a quick change of direction.
    float contact = grab * sat(fabsf(turn) * 90);
    rpm7 = mixf(rpm7 * .948f, fmaxf(-.21f, fminf(.21f, turn)), .68f * contact);
    if (fabsf(rpm7) < .0009f)
        rpm7 = 0;
    else
        alive = true;
    angle7 = remainderf(angle7 + rpm7, tau);
    float vol = sat(fabsf(rpm7) * 5 + coast * .20f), arm = .32f + .33f * sat(my / PH);
    Point pivot = P(1.30f, -.68f), elbow = P(1.19f - .22f * arm, .22f), needle = P(.48f + .55f * arm, .37f);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point q = here6(i, j), u = P((q.x - cx) / R, (q.y - .5f) / R);
            float x = u.x, y = u.y, r = hypotf(x, y), g = grain[k], light = expf(-separation(q, cursor7()) * 5);
            float wood = .38f + .32f * noise(q.x * 3, q.y * 80) + light * .12f;
            Ink p = inked(wood, wood * .48f, wood * .27f, wood);
            if (x > -1.21f && x < 1.60f && fabsf(y) < 1.115f) {
                float f = .32f + .12f * g + .14f * (1 - y) + .16f * light;
                p = inked(f * .72f, f * .83f, f, .1f + f);
                if (fabsf(y) > 1.075f || x < -1.17f || x > 1.56f)
                    p = inked(.15f, .18f, .27f, .48f);
                if (hypotf(fabsf(x - .19f) - 1.30f, fabsf(y) - 1.01f) < .041f)
                    p = inked(.94f, .88f, .78f, .85f), p.ch = '+';
            }
            if (r < 1.035f) {
                float theta = atan2f(y, x), rot = theta - angle7, glint = powf(fabsf(cosf(theta + .78f)), 14);
                float groove = .5f + .5f * sinf(285 * r + rot * 2),
                      l = .14f + .14f * groove + .37f * glint + .14f * light;
                if (fabsf(remainderf(r - .34f, .145f)) < .01f)
                    l *= .46f;
                p = inked(l * .74f, l * .79f, l * 1.14f, .16f + l);
                if (groove > .75f)
                    p.ch = along(x, y);
                if (r > .969f)
                    p = inked(.82f, .88f, .95f, .91f), p.ch = cosf(95 * rot) > 0 ? '#' : ':';
                if (r < .335f) {
                    float v = r * sinf(rot), h = r * cosf(rot);
                    p = inked(1, .21f + .49f * (.5f - v), .18f + .24f * (.5f + v), .96f);
                    if (hypotf(h, v + .065f) < .169f)
                        p = inked(1, .87f, .41f, 1);
                    if (v > -.02f && v < .24f && fabsf(remainderf(v + .029f * sinf(h * 27), .06f)) < .018f)
                        p = inked(.23f, .10f, .26f, .60f);
                    if (r > .303f || r < .032f)
                        p = inked(.98f, .96f, .79f, 1);
                }
            }
            // Chrome tonearm, cartridge and counterweight.
            float d = fminf(stroke6(u, pivot, elbow), stroke6(u, elbow, needle));
            if (d < .041f) {
                float f = .29f + .71f * expf(-sq(d / .021f));
                p = inked(f, f, f * 1.1f, f);
            }
            if (separation(u, needle) < .084f)
                p = inked(.95f, .21f, .16f, 1);
            float cap = separation(u, pivot);
            if (cap < .184f)
                p = cap < .121f ? inked(.22f, .22f, .28f, .53f) : inked(.82f, .83f, .88f, .85f);
            if (fabsf(x - 1.29f) < .19f && y > .56f && y < .87f) {
                float band = (x - 1.1f) / .38f,
                      level = .25f + vol * (.50f + .25f * sinf(angle7 * 8 + (y > .72f ? 2 : 0)));
                p = inked(.055f, .075f, .09f, .23f);
                if (fabsf(y - .72f) > .023f && band < level && i % 3)
                    p = inked(.20f + band, .99f - .73f * band * band, .38f, 1), p.ch = '#';
            }
            if (hypotf(x + .96f, y - .82f) < .09f)
                p = inked(1, .39f + vol * .4f, .12f, .96f);
            lay(i, j, p);
        }
}

// A luminous medusa. The skirt pulses first; a chain of low-pass filters
// carries its motion down each filament, preserving the last pose on pause.
static Point bell7[3][32];
static void jelly(bool first) {
    float ax = PW / (float)PH;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point p = here6(i, j);
            float u = p.x - .32f * p.y, top = 1 - sat(p.y), g = grain[k];
            float shaft = top * top * (.38f + .62f * noise(u * 7 + flow * .24f, 3) + .25f * sinf(u * 72 + flow));
            float light = expf(-separation(p, cursor7()) * 7);
            Ink water = inked(.028f + .10f * shaft + .21f * light, .095f + .46f * shaft + .53f * light,
                              .24f + .53f * shaft + .58f * light, .12f + .43f * shaft + .37f * light);
            if (g > .977f)
                water = inked(.40f + light, .68f + light, .87f, .62f), water.ch = g > .997f ? 'o' : '.';
            if (p.y > .855f) {
                float h = noise(p.x * 35, 1) * .16f;
                if (p.y > 1 - h)
                    water = inked(.23f, .17f, .39f + .2f * g, .37f), water.ch = g > .6f ? 'Y' : '|';
            }
            lay(i, j, water);
        }
    for (int n = 2; n >= 0; n--) {
        float phase = flow * 3.3f + n * 2.1f, pulse = sinf(phase),
              R = (n == 0   ? .214f
                   : n == 1 ? .118f
                            : .085f) *
                  (.96f + .10f * pulse);
        Point goal = P(n ? ax * (n == 1 ? .18f : .82f) + .06f * sinf(phase * .45f) : ax * .22f + .56f * mx / PH,
                       (n ? (n == 1 ? .43f : .245f) : .15f + .33f * my / PH) + .035f * cosf(phase));
        if (n) {
            goal.x += .15f * (mx / PH - .5f * ax);
            goal.y += .19f * (my / PH - .5f);
        }
        Point *chain = bell7[n];
        for (int q = 0; q < 32; q++) {
            Point target = q ? chain[q - 1] : goal;
            chain[q] = first ? target : lerp(chain[q], target, q ? .49f : .14f);
            if (separation(chain[q], target) > .0009f)
                alive = true;
        }
        Point c = chain[0];
        float hue = n == 0 ? .79f : n == 1 ? .49f : .97f;
        for (int f = -9; f <= 9; f++) {
            float s = f / 10.f, len = R * (1.62f + 1.35f * rand1(f + 13 + n * 21));
            Point prev = P(c.x + s * R, c.y);
            for (int q = 1; q < 32; q++) {
                float t = q / 31.f, w = t * R * (.19f + .12f * coast),
                      sway = sinf(t * 10 - phase + f * .38f) + .37f * sinf(t * 24 + phase * 1.5f + f);
                Point z = P(chain[q].x + s * R * (1 - .22f * t) + w * sway, chain[q].y + t * len);
                Ink color = spectrum7(hue + .15f * t + .04f * s, 1.18f - .57f * t);
                thread(pixels7(prev), pixels7(z), color.r + .19f, color.g + .31f, color.b + .25f, .26f);
                if (q == 31 || q % 9 == 0)
                    put(z.x * PH / CW, z.y * PH / CH, q == 31 ? '*' : 'o', .85f, .93f, 1);
                prev = z;
            }
        }
        int cx = (int)(c.x * PH / CW), cy = (int)(c.y * PH / CH), w = 2 + (int)(R * 1.1f * PH / CW),
            h = 2 + (int)(R * PH / CH);
        for (int j = MAX(0, cy - h); j <= MIN(GH - 1, cy + h); j++)
            for (int i = MAX(0, cx - w); i <= MIN(GW - 1, cx + w); i++) {
                Point p = here6(i, j);
                float x = (p.x - c.x) / R, y = (p.y - c.y) / R;
                float lip = .12f + .052f * cosf(26 * x + phase), r = hypotf(x, y / (.82f - .10f * pulse));
                if (y > lip || r > 1)
                    continue;
                float z = sqrtf(1 - r * r), vein = powf(fabsf(cosf(atan2f(x, z) * 9 + phase * .16f)), 12);
                float rim = expf(-17 * (1 - r)) + expf(-22 * (lip - y)), l = .51f + .49f * vein + .58f * rim;
                Ink color = spectrum7(hue + .15f * y + .07f * x, l);
                float hot = expf(-sq((x + .31f) * 3) - sq((y + .48f) * 6)) + .60f * rim;
                if (hypotf(x, y + .13f) < .29f)
                    hot += .44f;
                color.r += hot;
                color.g += hot + .30f;
                color.b += hot + .25f;
                color.d += hot;
                if (lip - y < .054f)
                    color.ch = 'o';
                lay(i, j, color);
            }
    }
    for (int q = 0; q < 16; q++) {
        Point p = wake(q);
        put(p.x * S / CW, p.y * S / CH, q ? 'o' : '@', 1, 1, .62f);
    }
}

// A rose window with twelve mirrored slices. The pointer rolls the brass
// frame in one axis and slides the coloured glass underneath in the other.
static void kaleido(bool first) {
    float ax = PW / (float)PH, twist = (mx / PW - .5f) * 1.7f, zoom = 4.7f + my / PH * 4.6f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point v = here6(i, j);
            float x = v.x - ax * .5f, y = v.y - .5f;
            if (first) {
                field[0][k] = hypotf(x, y);
                field[1][k] = atan2f(y, x);
            }
            float r = field[0][k], theta = field[1][k], a = fabsf(remainderf(theta + twist, tau / 12)),
                  rr = r * zoom;
            float u = rr * cosf(a) + my / PH * 1.6f, w = rr * sinf(a) + .36f * cosf(twist * 3);
            float m = sinf(u * 3.2f) + .48f * cosf(w * 5), n = cosf(w * 5.4f) + .50f * sinf(u * 2.7f + twist);
            float joint = fminf(fabsf(m), fabsf(n)),
                  h = .58f + .19f * (m > 0) + .29f * (n > 0) + .26f * sinf(3 * u + w) + .1f * twist;
            float lit = .59f + .46f * sat(joint) + .14f * noise(u * 19 + 19, w * 23 + 7);
            Ink p = spectrum7(h, lit);
            if (joint < .098f)
                p = inked(.09f, .068f, .16f, .23f);
            float rib = fminf(a * r, fabsf(r - .432f));
            float petal = fabsf(r - .09f - .28f * sq(cosf(a * 6)));
            float lead = fminf(rib, fminf(petal, fabsf(r - .095f)));
            if (r > .456f) {
                float wave = fabsf(sinf(x * 18 + twist) * cosf(y * 18));
                p = spectrum7(.68f + .18f * wave, .26f + .24f * wave);
                if (wave < .065f)
                    p = inked(.14f, .12f, .17f, .28f);
                if (fabsf(wave - .59f) < .068f)
                    p = inked(.82f, .49f, .19f, .82f);
            } else if (lead < .007f || r > .444f)
                p = inked(.98f, .72f, .29f, .92f), p.ch = lead < .003f ? '#' : '+';
            if (hypotf(r - .405f, a * .4f) < .016f || r < .034f)
                p = inked(1, .98f, .71f, 1);
            float sun = expf(-separation(v, cursor7()) * 9) + .32f * expf(-r * 6);
            p.r += sun * .8f;
            p.g += sun * .74f;
            p.b += sun * .51f;
            p.d += sun * .29f;
            lay(i, j, p);
        }
}

// Midnight run. Project the road a scanline at a time. Moving up opens
// the throttle; the chase camera turns a few frames later than the car.
static float miles7;
static void highway(bool first) {
    float ax = PW / (float)PH, steer = mx / PW - .5f, lag = wake(8).x / W - .5f, gas = 1 - sat(my / PH);
    if (first)
        miles7 = 0;
    miles7 = fmodf(miles7 + coast * (.035f + .225f * gas), 120);
    float horizon = .47f, vanish = lag * .39f, car = steer * .55f, skid = steer - lag;
    // Paired roadside light bars in the same perspective as the lane markers.
    Point posts[6];
    float size[6];
    for (int q = 0; q < 6; q++) {
        float t = 3.1f / (2.75f + 4 * q + fmodf(120 - miles7, 4)) - .027f;
        posts[q] = P(vanish * sq(1 - t) + .071f * sinf(5 * t + flow * .64f) * (1 - t), horizon + t * (1 - horizon));
        size[q] = t;
    }
    for (int j = 0, k = 0; j < GH; j++) {
        float y = (j + .5f) * CH / PH, t = sat((y - horizon) / (1 - horizon)), z = 1 / (t + .027f),
              depth = z * 3.1f + miles7;
        float middle = vanish * sq(1 - t) + .071f * sinf(5 * t + flow * .64f) * (1 - t), width = .024f + .72f * t;
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH - ax * .5f, g = grain[k];
            Ink p;
            if (y < horizon) {
                float dx = x - vanish * .36f, dy = y - .287f, r = hypotf(dx, dy), glow = expf(-r * 3),
                      v = y / horizon;
                p = inked(.12f + .66f * v * v + .48f * glow, .062f + .085f * v + .16f * glow, .33f + .39f * v,
                          .22f + .42f * v + .24f * glow);
                if (g > .978f && v < .78f)
                    p.ch = g > .996f ? '*' : '.', p.r += .56f, p.g += .61f, p.b += .60f;
                if (r < .198f && (dy < -.045f || remainderf(dy, .029f) < .010f - .058f * dy))
                    p = inked(1, .24f + .75f * sat(.5f - 2.9f * dy), .18f + .4f * sat(dy * 6), 1);
                for (int f = 0; f < 2; f++) {
                    float X = x - lag * (.07f + .1f * f) + 3 * f;
                    float h =
                        horizon -
                        (.31f - .08f * f) * sat(fabsf(x - vanish) * 2) * (.32f + .68f * noise(X * 7 + 15, 2 + f)) -
                        .035f * noise(X * 33 + 30, 3);
                    if (y > h) {
                        float l = .13f + .32f * expf(-(y - h) * 28) + .12f * noise(X * 31 + 5, y * 4);
                        p = inked(l * .91f, l * .36f, l * 1.7f, .22f + l);
                        if (y - h < .012f)
                            p.ch = '^';
                    }
                }
                float id = floorf((x - lag * .13f) * 24 + 150),
                      roof = horizon - .106f * rand1((unsigned)fabsf(id)) - .015f;
                if (y > roof) {
                    p = inked(.12f, .091f, .27f, .27f);
                    if ((j & 1) && (i & 1) && g > .39f)
                        p = inked(.86f, .35f, 1, .82f), p.ch = ':';
                }
            } else {
                float u = (x - middle) / width, w = fabsf(u), line = fabsf(remainderf(depth, 1)),
                      stripe = fabsf(remainderf(u, .33333f));
                p = inked(.16f + .19f * t, .065f, .34f + .19f * t, .31f);
                if (line < .045f * z || stripe < .012f)
                    p = inked(.74f, .14f, .95f, .80f), p.ch = line < .045f * z ? '-' : '|';
                if (w < 1) {
                    p = inked(.105f + .09f * g, .103f + .065f * g, .25f + .15f * g, .22f + .13f * g);
                    if (fabsf(w - .333f) < .029f && remainderf(depth, 2) > 0)
                        p = inked(.66f, .96f, 1, 1);
                    if (w > .87f)
                        p = depth - floorf(depth) > .5f ? inked(.95f, .17f, .40f, .89f)
                                                        : inked(.99f, .76f, .94f, .90f);
                }
                float halo = expf(-fabsf(w - .86f) * 13);
                p.r += .13f * halo;
                p.g += .49f * halo;
                p.b += .65f * halo;
                p.d += .35f * halo;
                if (fabsf(w - .85f) < .018f)
                    p = inked(.37f, 1, 1, 1);
            }
            for (int q = 5; q >= 0; q--) {
                float s = size[q], dx = fabsf(x - posts[q].x) - (.045f + .89f * s), dy = posts[q].y - y;
                if (dy < 0 || dy > .71f * s || fabsf(dx) > .16f * s)
                    continue;
                float edge = fabsf(dx + .17f * fmaxf(0, dy - .43f * s));
                if (edge < .004f + .012f * s)
                    p = inked(.42f, .23f, .60f, .69f), p.ch = '|';
                float lamp = expf(-sq(edge / (.032f * s)) - sq((dy / s - .61f) * 12));
                p.r += lamp * .38f;
                p.g += lamp * 1.1f;
                p.b += lamp * 1.3f;
                p.d += lamp * .88f;
            }
            // A wedge-shaped coupe, slatted rear glass, red lamps and twin jets.
            float a = x - car + (y - .77f) * skid * .92f, b = y - .79f, w = fabsf(a), rim = .216f - .42f * fabsf(b);
            float exhaust =
                expf(-sq((w - .143f) / .036f)) * expf(-fabsf(b - .056f) * 12) * (.44f + .96f * gas) * coast;
            if (b > .045f) {
                p.r += .8f * exhaust;
                p.g += .56f * exhaust;
                p.b += 1.2f * exhaust;
                p.d += exhaust;
            }
            if (b > -.01f && b < .082f && fabsf(w - .169f) < .033f)
                p = inked(.04f, .04f, .08f, .16f);
            if (b > -.137f && b < -.026f && w < .127f + .64f * (b + .137f)) {
                p = inked(.94f, .18f, .46f, .90f);
                if (w < .105f + .60f * (b + .137f) && b > -.125f)
                    p = j % 2 ? inked(.10f, .12f, .32f, .43f) : inked(.48f, .42f, .88f, .79f), p.ch = '=';
            }
            if (b > -.048f && b < .059f && w < rim) {
                p = inked(.65f - 3 * b, .082f, .285f, .65f);
                if (b < -.029f)
                    p = inked(1, .38f, .56f, .94f);
                if (b > -.018f && b < .018f && w > .051f && w < .186f)
                    p = i % 4 ? inked(1, .33f, .17f, 1) : inked(.57f, .08f, .16f, .74f);
                if (w < .04f && fabsf(b - .011f) < .017f)
                    p = inked(1, .85f, .49f, .93f);
                if (b > .041f)
                    p = inked(.05f, .03f, .16f, .24f);
            }
            if (fabsf(b + .067f) < .009f && w < .207f)
                p = inked(1, .15f, .41f, .98f), p.ch = '=';
            if (b > -.067f && b < -.03f && fabsf(w - .146f) < .01f)
                p = inked(.25f, .11f, .23f, .68f);
            lay(i, j, p);
        }
    }
}

// Night garden. Plant at fixed distances along a stroke, not once per
// frame. A circular nursery reuses the oldest roots instead of accumulating.
enum { Beds7 = 80 };
typedef struct {
    Point bud;
    float size, age, hue, tilt;
    int petals;
} Flower7;
static Flower7 garden7[Beds7];
static unsigned planted7;
static void plant7(Point v, float age) {
    unsigned id = planted7++;
    float h = .70f + .37f * rand1(id + 30);
    if (id % 5 == 0)
        h = .54f;
    if (id % 4 == 0)
        h = .114f;
    garden7[id % Beds7] =
        (Flower7){v, .038f + .058f * rand1(id + 9), age, h, rand1(id + 46) * 2 - 1, 5 + (int)(rand1(id + 77) * 7)};
}
static void bloom(bool first) {
    static Point prev;
    float ax = PW / (float)PH;
    Point mouse = cursor7();
    if (first) {
        planted7 = 0;
        prev = mouse;
        for (int n = 0; n < Beds7; n++) {
            float t = n / (float)Beds7;
            plant7(P(rand1(n + 77) * ax, .33f + .46f * rand1(n + 212) + .16f * t + .11f * sinf(t * 12)), 1);
        }
    }
    for (int n = 0; n < Beds7; n++) {
        float gap = separation(prev, mouse);
        if (gap < .077f)
            break;
        prev = lerp(prev, mouse, .077f / gap);
        plant7(prev, 0);
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            Point v = here6(i, j);
            float g = grain[k], d = separation(v, mouse), glow = expf(-d * 5);
            float r = hypotf(v.x - .73f * ax, v.y - .19f), moon = expf(-r * 5);
            Ink p = night_sky(v.x * PH, v.y * PH, k, 2, moon + glow);
            if (r < .107f && hypotf(v.x - .73f * ax - .046f, v.y - .157f) > .093f)
                p = inked(1, .93f, .61f, 1);
            if (first)
                field[0][k] = noise(v.x * 8 + 2, v.y * 5 + 4);
            if (v.y > .48f + .20f * field[0][k])
                p = inked(.045f, .16f + .19f * g, .18f, .23f + g * .16f), p.ch = g > .76f ? '"' : 0;
            lay(i, j, p);
        }
    Point centers[Beds7];
    for (int q = 0; q < Beds7; q++) {
        int n = (planted7 + q) % Beds7;
        Flower7 *f = &garden7[n];
        f->age = fminf(1, f->age + .039f);
        alive |= f->age < 1;
        float rise = 1 - step3(0, .67f, f->age), wind = .025f * sinf(flow * 2 + f->bud.x * 7) * coast;
        Point head = centers[n] = P(f->bud.x + wind, f->bud.y + .16f * rise);
        Point root = P(head.x + f->tilt * .12f, fminf(1.05f, f->bud.y + .49f));
        Point old = root;
        for (int k = 1; k <= 16; k++) {
            float t = k / 16.f;
            Point a = lerp(root, head, t);
            a.x += .054f * f->tilt * sinf(t * 3.14159f);
            thread(pixels7(old), pixels7(a), .16f, .44f + .25f * t, .26f, .08f);
            if (k == 7 || k == 11) {
                float side = k == 7 ? 1 : -1;
                for (int z = -2; z <= 2; z++)
                    thread(pixels7(a), pixels7(P(a.x + side * (.072f - .007f * abs(z)), a.y - .058f + z * .01f)),
                           .21f, .55f, .25f, 0);
            }
            old = a;
        }
    }
    for (int q = 0; q < Beds7; q++) {
        int n = (planted7 + q) % Beds7;
        Flower7 *f = &garden7[n];
        Point c = centers[n];
        float R = f->size * (.10f + .9f * step3(.09f, .97f, f->age)), phase = f->tilt * 4 + f->age * 1.2f;
        float near = expf(-separation(c, mouse) * 7);
        int x0 = MAX(0, (int)((c.x - R) * PH / CW)), x1 = MIN(GW - 1, (int)((c.x + R) * PH / CW));
        int y0 = MAX(0, (int)((c.y - R) * PH / CH)), y1 = MIN(GH - 1, (int)((c.y + R) * PH / CH));
        for (int j = y0; j <= y1; j++)
            for (int i = x0; i <= x1; i++) {
                Point v = here6(i, j);
                float x = v.x - c.x, y = v.y - c.y, r = hypotf(x, y) / R;
                float ang = atan2f(y, x), fold = .5f + .5f * cosf(ang * f->petals + phase),
                      edge = .52f + .48f * sqrtf(fold);
                if (r > edge)
                    continue;
                float l = .66f + .43f * fold + .23f * r + .38f * near;
                Ink p = spectrum7(f->hue + .066f * r, l);
                float rim = step3(.78f, 1, r / edge) * .36f;
                p.r += rim;
                p.g += rim;
                p.b += rim;
                if (r < .26f)
                    p = inked(1, .82f, .19f, 1), p.ch = grain[j * GW + i] > .49f ? 'o' : '@';
                lay(i, j, p);
            }
    }
    for (int n = 0; n < 60; n++) {
        float x = rand1(n + 11) * ax + .04f * cosf(n + flow),
              y = rand1(n + 83) * .7f + .16f + .06f * sinf(flow * 2 + n);
        put(x * PH / CW, y * PH / CH, n % 4 ? '.' : '+', .97f, .94f, .34f);
    }
}
