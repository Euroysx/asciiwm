typedef struct {
    float scale, origin, dx, dy, tide, phase, wind, turn, lift, swing;
    float moon, sky, pearl, bell, sea, width, tilt, cs, sn, cut;
} LtPose;

static float lt_glow(float x) {
    float a = 1 / (1 + x * x);
    return a * a;
}

static void lt_add(Ink *p, float t, float r, float g, float b) {
    p->r += r * t;
    p->g += g * t;
    p->b += b * t;
}

static LtPose lt_pose(float u, float v, float action) {
    LtPose a;
    float aspect = (float)PW / PH, h = v - .5f;
    a.scale = fminf(1, aspect / 1.21f);
    a.origin = (u - .5f) * .84f * (aspect / a.scale - 1.1f);
    a.dx = 2.f * CW / (PH * a.scale);
    a.dy = 2.f * CH / (PH * a.scale);
    a.tide = -.14f + .078f * h;
    a.wind = 2 * u - 1;
    a.turn = tau * (action - .062f * sinf(2 * tau * action));
    a.lift = .5f - .5f * cosf(a.turn);
    a.swing = sinf(a.turn);
    a.phase = 3.7f * a.wind + 2.8f * h + 3 * a.lift;
    a.moon = -.46f * a.swing;
    a.bell = .48f * a.swing + .043f * a.wind;
    a.sky = mixf(-.554f + .117f * h, .395f + .13f * h, a.lift);
    a.sea = mixf(.271f + .11f * h, -.48f + .117f * h, a.lift);
    a.pearl = .312f;
    a.width = .407f - .016f * h - .032f * sq(a.swing);
    a.tilt = .29f * a.wind + .14f * a.swing;
    float light = .55f + .42f * a.wind + .24f * h;
    a.cs = cosf(light);
    a.sn = sinf(light);
    a.cut = -.298f + .321f * a.wind - .201f * h;
    return a;
}

static Ink lt_night(LtPose a, float x, float y, int k) {
    float z = y - a.tide, d = fabsf(z), r = grain[k];
    float m = sqrtf(sq(x - a.moon) + sq(y - a.sky)) - a.pearl;
    float j = sqrtf(sq(x - a.bell) + sq((y - a.sea + .135f) * 1.45f));
    float mist = lt_glow(d * 6) * (.54f + .46f * lt_glow(x * 1.3f));
    float haze = lt_glow(m * 3.6f) * (.61f - .32f * (x - a.moon));
    float deep = lt_glow(j * 1.75f);
    Ink p = inked(.022f, .031f, .082f, 0);
    lt_add(&p, mist, .21f, .246f, .48f);
    lt_add(&p, haze, .28f, .36f, .57f);
    lt_add(&p, deep, .045f, .166f, .395f);
    lt_add(&p, lt_glow(m * 27), .22f, .24f, .28f);
    if (z < 0) {
        float cloud = noise(3 * x, 23 * y + 1.4f * sinf(x * 2)) * (.86f + .24f * r);
        lt_add(&p, cloud * cloud * lt_glow(d * 2.7f), .155f, .127f, .29f);
        for (int n = 0; n < 3; n++) {
            float dx = x + .72f * a.origin - (n == 0 ? -.68f : n == 1 ? .91f : 1.41f);
            float dy = y + (n == 0 ? .71f : n == 1 ? .46f : .84f);
            if (fabsf(dx) < .14f && fabsf(dy) < .14f) {
                float spark = lt_glow(dx * 61) * lt_glow(dy * 18) + lt_glow(dy * 57) * lt_glow(dx * 21);
                lt_add(&p, spark + .27f * lt_glow(17 * sqrtf(dx * dx + dy * dy)), .95f, .85f, 1);
            }
        }
        if (r > .986f) {
            float dot = rand1(k + 138);
            lt_add(&p, .19f + .55f * dot, 1, .97f, .91f);
            p.ch = dot > .93f ? '*' : dot > .89f ? '+' : '.';
        }
    } else {
        float ray = (x + .07f * a.wind * z) / (1 + .58f * z);
        float shafts = noise(ray * 25, 34 + z) * noise(ray * 8, z);
        float mote = noise(x * 8, y * 2 + .3f * sinf(9 * x + a.phase));
        lt_add(&p, mote * lt_glow(z * 2.55f), .046f, .081f, .14f);
        lt_add(&p, shafts * lt_glow(z * 1.47f) * lt_glow(x * .69f), .114f, .28f, .63f);
        if (r > .966f) {
            float dot = rand1(k + 57);
            lt_add(&p, (.16f + .75f * dot * dot) * (.29f + deep + .49f * mote), .55f, .92f, 1);
            p.ch = dot > .966f ? 'o' : '.';
        }
    }
    return p;
}

static float lt_phase(LtPose a, float x, float y) {
    float along = x * a.cs + y * a.sn, across = y * a.cs - x * a.sn;
    return a.cut * sqrtf(fmaxf(0, 1 - across * across)) - along;
}

static Ink lt_moon(LtPose a, float x, float y, Ink old) {
    float r = sqrtf(x * x + y * y);
    if (r > 1.052f)
        return old;
    float relief = fbm(4 * x + 11, 4 * y - 8);
    float basin = step3(.4f, .64f, relief);
    float b = .94f - .48f * basin + .21f * noise(25 * x, 25 * y);
    static const float pits[][3] = {
        {-.56f, -.29f, .158f}, {-.27f, -.48f, .086f}, {-.78f, .067f, .115f},
        {-.38f, .59f, .14f}, {.45f, -.52f, .154f}, {.58f, .28f, .183f},
        {-.24f, .31f, .09f}, {.2f, .52f, .092f}, {-.09f, -.76f, .098f}
    };
    for (int i = 0; i < 9; i++) {
        float dx = x - pits[i][0], dy = y - pits[i][1];
        float q = (dx * dx + dy * dy) / sq(pits[i][2]);
        if (q < 2)
            b += .33f * lt_glow((q - 1) * 2) - .32f * sat(1.4f - q);
    }
    float d = lt_phase(a, x, y) + .07f * (relief - .5f);
    float sun = step3(-.047f, .05f, d);
    float rim = lt_glow((r - .987f) * 21);
    float line = lt_glow(d * 18);
    float light = b * (.79f + .41f * sat(d * 2)) + rim * .58f;
    Ink p = inked(.13f * b, .21f * b, .52f * b, 0);
    lt_add(&p, sq(r) * b, .16f, .17f, .28f);
    lt_add(&p, rim, .59f, .68f, .93f);
    p = lg_mix(p, inked(light * 1.24f, light * 1.1f, light * (.71f + .31f * b), 0), sun);
    lt_add(&p, line, .52f, .4f, .24f);
    float depth = step3(-.03f, .14f, a.sky + y * a.pearl - a.tide);
    p.r *= 1 - .48f * depth;
    p.g *= 1 - .04f * depth;
    p.b *= 1 + .33f * depth;
    return lg_mix(old, p, step3(1.051f, .97f, r));
}

static void lt_threads(LtPose a, int row, float y) {
    float f = a.phase, w = a.width, wind = a.wind;
    for (int n = 0; n < 19; n++) {
        bool veil = n < 4;
        float s = veil ? (n - 1.5f) * .22f : (n - 11) * .132f;
        float seed = rand1(n + 201), seed2 = rand1(n + 76);
        float root = a.sea + w * (a.tilt * s - .055f + .11f * seed);
        float end = .97f - .17f * seed2 - .16f * sq(s) + a.lift * (-.605f - .163f * seed);
        if (n == 5 || n == 13 || n == 18)
            end = .971f - a.lift * .616f;
        float t = (y - root) / (end - root);
        if (t < 0 || t > 1)
            continue;
        float bend = t * (.032f + .061f * seed);
        float twist = 10 * seed2 + f - (5 + 3 * seed) * t;
        float flare = .275f * sinf(t * 3.3f) + .18f * t;
        float x = a.bell + w * s * (1 + flare) - t * (.279f * wind + .45f * a.swing);
        x += bend * sinf(twist) + t * .088f * sinf(f + 5 * t) + .009f * sinf(16 * t + twist * .57f) * t;
        float fold = sinf(t * (14 + 8 * seed) + f + 8 * seed2);
        float fade = (.72f + .28f * sinf(3.1f * t)) * step3(1, .80f, t);
        fade *= (1 - a.lift * (.17f + .45f * t)) * (1 - .23f * step3(.017f, .031f, a.dx));
        float width = veil ? .021f + .034f * (1 - t) * (.63f + .36f * fold) : .011f + .006f * seed;
        width = fmaxf(width, a.dx * .81f);
        int mid = lg_i((x + a.origin) * a.scale);
        int span = (int)(2.7f * width / a.dx) + 1;
        for (int i = MAX(mid - span, 0); i <= MIN(mid + span, GW - 1); i++) {
            float d = (lg_x(i) / a.scale - a.origin - x) / width;
            Ink *p = &lg_buf[row * GW + i];
            if (veil) {
                float rim = lt_glow((fabsf(d) - .76f) * 2.4f);
                float curl = lt_glow(2 * (d - fold));
                lt_add(p, fade * (.19f * lt_glow(.66f * d) + .63f * rim + curl * .72f), .86f, .39f, 1.31f);
            } else {
                float g = fade * (lt_glow(d) + .23f * lt_glow(.5f * d)) * (.72f + .69f * seed);
                lt_add(p, g, .23f + .31f * seed2, .98f, 1.24f);
            }
        }
    }
}

static Ink lt_bell(LtPose a, float x, float y, Ink old) {
    float t = a.tilt, px = x * cosf(t) + y * sinf(t), py = y * cosf(t) - x * sinf(t);
    if (fabsf(px) > 1.07f || py < -.98f || py > .32f)
        return old;
    float u = fminf(.9999f, fmaxf(-.9999f, px));
    float z = sqrtf(1 - u * u), angle = asinf(u);
    float lip = .19f * z + .04f * cosf(18 * angle + .48f * a.phase);
    float back = -.165f * z + .027f * cosf(18 * angle - .48f * a.phase);
    float r = sqrtf(px * px + sq(fminf(py, 0) / .864f));
    float q = fmaxf((r - 1) * 18, (py - lip) * 15);
    if (q > 1.2f)
        return old;
    float skin = step3(.98f, -.37f, q);
    float neck = sat((py + .86f) / (.86f + lip));
    float span = sqrtf(fmaxf(.001f, 1 - sq(fminf(py - .1f * z, 0) / .966f)));
    float arc = asinf(fmaxf(-1, fminf(1, px / span)));
    float rib = 8 * arc + .24f * a.phase + .38f * sinf(4 * neck + 2 * arc + a.phase);
    float vein = lt_glow(2.33f * sinf(rib));
    float edge = lt_glow((r - .984f) * 26);
    float front = lt_glow((py - lip) * 18);
    float fold = lt_glow((py - back) * 21);
    float light = lt_phase(a, px, py / .864f);
    float sun = step3(-.018f, .055f, light) * step3(.05f, -.23f, py);
    float lace = lt_glow((py - lip + .094f) * 36) * (.42f + .58f * sq(cosf(rib * 3)));
    Ink p = lg_lit(old, .33f);
    lt_add(&p, .2f + .17f * sq(cosf(rib)) + .43f * edge, .1f, .62f, 1.13f);
    lt_add(&p, 1.16f * vein + 1.01f * edge, .34f, 1.11f, 1.25f);
    lt_add(&p, 1.41f * front + .66f * fold + .51f * lace, 1.03f, .6f, 1.08f);
    lt_add(&p, .58f * sun + .58f * lt_glow(light * 18) * (1 - neck), 1.09f, .83f, .52f);
    return lg_mix(old, p, skin);
}

static Ink lt_sample(LtPose a, float x, float y, Ink old, bool bell) {
    float radius = bell ? a.width : a.pearl;
    Ink p = inked(0, 0, 0, 0);
    for (int k = 0; k < 4; k++) {
        float px = (x + (k & 1 ? .25f : -.25f) * a.dx) / radius;
        float py = (y + (k & 2 ? .25f : -.25f) * a.dy) / radius;
        Ink c = bell ? lt_bell(a, px, py, old) : lt_moon(a, px, py, old);
        lt_add(&p, .25f, c.r, c.g, c.b);
        if (k == 0)
            p.ch = c.ch;
    }
    return p;
}

static void lt_foam(LtPose a, float y, Ink *row) {
    if (a.lift < .001f || fabsf(y - a.tide) > .39f)
        return;
    for (int n = 0; n < 96; n++) {
        float s = rand1(n + 731), size = rand1(n + 534);
        float t = sat((a.lift - .07f - .23f * s) * 1.58f);
        float f = 4 * t * (1 - t);
        float z = y - a.tide + f * (.04f + .31f * size * size) * (n % 4 ? 1 : -1);
        if (fabsf(z) > 1.45f * a.dy || f < .02f)
            continue;
        float x = (n & 1 ? 1 : -1) * (.39f + (.75f * s - .27f) * (t + .46f));
        int i0 = lg_i((x + a.origin) * a.scale);
        for (int i = MAX(0, i0 - 1); i <= MIN(GW - 1, i0 + 1); i++) {
            float dx = (lg_x(i) / a.scale - a.origin - x) / a.dx;
            float sparkle = f * lt_glow(1.4f * z / a.dy) * lt_glow(1.3f * dx);
            lt_add(&row[i], sparkle * (1 + size), .76f, .86f, 1.03f);
            if (sparkle > .41f)
                row[i].ch = size > .74f ? 'o' : '*';
        }
    }
}

static void im_lowtide(bool first, float u, float v, float action) {
    (void)first;
    LtPose a = lt_pose(u, v, action);
    for (int j = 0; j < GH; j++) {
        float y = lg_y(j) / a.scale, z = y - a.tide;
        Ink *row = lg_buf + j * GW;
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i) / a.scale - a.origin;
            row[i] = lt_night(a, x, y, j * GW + i);
            if (fabsf(x - a.moon) < .35f && fabsf(y - a.sky) < .35f)
                row[i] = lt_sample(a, x - a.moon, y - a.sky, row[i], false);
        }
        lt_foam(a, y, row);
        if (y > a.sea - .21f && y < .975f)
            lt_threads(a, j, y);
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i) / a.scale - a.origin, dust = grain[j * GW + i];
            Ink p = row[i];
            if (fabsf(x - a.bell) < .52f && fabsf(y - a.sea) < .51f)
                p = lt_sample(a, x - a.bell, y - a.sea, p, true);
            if (z > -1.9f * a.dy - .021f && z < .34f) {
                float wave = noise(12 * x + a.phase * .35f, j * 3.5f);
                float ripple = sq(a.swing) * sinf(22 * fabsf(x) - 16 * a.lift) * lt_glow(x * .83f);
                float stripe = lt_glow((z + .004f * sinf(15 * x + a.phase) - .017f * ripple) / (.66f * a.dy));
                float gleam = lt_glow(3 * (x - a.moon + .08f));
                float trace = lt_glow(z * 10) * (.28f + .72f * gleam) * sq(wave) * step3(-.02f, 0, z);
                float arc = .058f * sqrtf(fmaxf(0, sq(.41f + a.lift) - sq(x)));
                trace += .83f * sq(a.swing) * lt_glow((fabsf(z - .024f) - arc) / (.61f * a.dy)) * wave;
                lt_add(&p, stripe * (.61f + .7f * wave + .44f * gleam), .55f, .7f, 1.07f);
                lt_add(&p, 1.37f * trace, .97f, .86f, 1);
                if (stripe > .2f || trace > .12f)
                    p.ch = stripe + trace > .8f ? '=' : wave > .6f ? '-' : '~';
            }
            float l = .27f * p.r + .55f * p.g + .18f * p.b;
            if (!p.ch) {
                static const char chars[] = " .,:;-~+=*o%$&#8@";
                p.ch = chars[(int)(13.f * sat(l * 1.17f) + dust * 3.93f)];
            }
            row[i] = p;
        }
    }
}