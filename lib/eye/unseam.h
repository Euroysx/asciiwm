static float us_ease(float x) {
    x = sat(x);
    return x * x * (3 - 2 * x);
}
static Ink us_paint(float r, float g, float b, float ink) {
    return (Ink){r, g, b, ink, "..,:;-+=*o%$#&8@"[(int)(sat(ink) * 15.99f)]};
}
static Ink us_sky(float mist, float glow, float pin, float dirt) {
    float l = mist * .7f + glow * .55f;
    Ink c = us_paint(.043f + l * .14f, .067f + l * .34f, .16f + l * .53f, .12f + l * .43f + .13f * dirt);
    if (pin > .985f) {
        float q = .36f + .64f * dirt;
        c = (Ink){q * .85f, q * .92f, q, .85f, pin > .9994f ? '*' : pin > .997f ? '+' : '.'};
    }
    return c;
}
static Ink us_bay(float x, float y, float sun, float hill, float far, float p, float a, float edge) {
    float d = x - sun, r = sqrtf(sq(d) + sq(y + .092f));
    float hot = 1 / (1 + 20 * r * r);
    if (y < 0) {
        float w = sat(-y * 1.91f), mist = sat((a - .42f) * 3.4f) * .34f;
        Ink c = lg_mix(us_paint(.45f, .98f, .85f, .86f), us_paint(.06f, .43f, .65f, .59f), sqrtf(w));
        c = lg_mix(c, us_paint(1, .67f, .34f, .94f), .85f * hot + .10f * (1 - w));
        if (r < .116f)
            c = us_paint(1, 1, .72f - y, .995f);
        else if (mist > .12f && y < -.06f)
            c = lg_mix(c, (Ink){.9f, .89f, .73f, .7f, '='}, mist);
        if (y > -far)
            c = us_paint(.045f + .29f * hot, .35f + .23f * hot, .44f + .12f * hot, .65f + .1f * p);
        if (y > -hill)
            c = us_paint(.026f, .12f + .19f * sat(-y * 4), .22f + .18f * sat(-y * 4), .46f + .14f * p);
        return lg_lit(c, .53f + .47f * sat(edge * 12));
    }
    float depth = sat(y * 1.65f), shine = sq(sat(1 - fabsf(d + .078f * (p - .5f)) / (.19f + y * .28f)));
    float foam = sat((a + .23f * p - .49f) * 3.5f);
    float wave = .55f + .46f * foam + .19f * p;
    Ink c = lg_mix(us_paint(.10f, .99f, .89f, .87f), us_paint(.035f, .20f, .36f, .48f), depth);
    c = lg_lit(c, wave * (.63f + .37f * sat(edge * 9)));
    c = lg_mix(c, us_paint(1, .82f, .39f, .98f), shine * (.65f + foam));
    if (foam > .63f || y < .017f) {
        c = lg_mix(c, (Ink){.49f, 1, .93f, .78f, '~'}, (1 - shine) * (.33f + .23f * p));
        c.ch = p > .66f ? '~' : '=';
    } else if (foam < .25f)
        c.ch = p > .3f ? '-' : ':';
    return c;
}
static Point us_path(float x, float y, float k, float a) {
    float t = tau * a;
    return P(x + k * .71f * sinf(t), y + k * (.208f * (1 - cosf(t)) + .15f * sinf(t)));
}
static void us_sail(float x, float y, float k, float a) {
    float fold = us_ease((a - .036f) * 6.8f) * us_ease((.983f - a) * 6.8f);
    Point o = us_path(x, y, k, a);
    float cx = o.x, cy = o.y;
    float angle = atan2f(.208f * sinf(tau * a) + .15f * cosf(tau * a), .71f * cosf(tau * a));
    float ca = cosf(angle), sa = sinf(angle);
    for (int m = 0; m < 26 && fold > 0 && .008f * m < a; ++m) {
        Point p = us_path(x, y, k, a - .008f * m);
        float l = (1 - m / 26.f) * fold;
        lg_put(lg_i(p.x), lg_j(p.y), (Ink){l, .79f * l, .39f * l, .72f, m % 4 == 0 ? '+' : '.'});
    }
    float span = .35f * k;
    for (int j = MAX(0, lg_j(cy - span)); j <= MIN(GH - 1, lg_j(cy + span)); ++j) {
        for (int i = MAX(0, lg_i(cx - span)); i <= MIN(GW - 1, lg_i(cx + span)); ++i) {
            float xx = (lg_x(i) - cx) / k, yy = (lg_y(j) - cy) / k;
            float s = xx, t = yy;
            float h = (t + .294f) / .25f, b = s / .16f;
            Ink c = {0};
            if (t > -.027f && t < .029f && fabsf(b - .045f) < .97f - (t + .027f) * 6)
                c = t < -.009f ? us_paint(1, .86f, .5f, .92f) : us_paint(.88f, .26f, .08f, .95f);
            if (h > -.08f && h <= 1.04f && fabsf(s) < .009f)
                c = (Ink){1, .91f, .58f, 1, '|'};
            if (h > -.1f && h < .075f && s > -.083f + .24f * (t + .295f) && s < 0)
                c = us_paint(1, .23f, .07f, .91f);
            if (h > 0 && h <= 1 && b < -.066f && b > -.85f * h - .19f * sinf(h * LG_PI))
                c = us_paint(1, .93f + b * .43f, .62f + b * .56f, .95f + b * .11f);
            if (h > .18f && h <= 1 && b > .065f && b < 1.13f * (h - .18f))
                c = us_paint(1, .34f + b * .38f, .07f + b * .21f, .94f);
            float plane = (xx * ca + yy * sa + .206f) / .458f;
            float across = yy * ca - xx * sa;
            Ink base = lg_buf[j * GW + i];
            if (!c.d)
                c = base;
            if (fold > 0) {
                Ink wing = base;
                if (plane >= 0 && plane < 1) {
                    float q = across / (1 - plane);
                    if (q >= -.18f && q <= .115f && plane > .24f - fabsf(q * 1.52f))
                        wing = q < -.025f ? us_paint(1, .97f, .81f, .98f) : q < .021f ? us_paint(.93f, .38f, .09f, .85f) : us_paint(1, .71f, .32f, .95f);
                }
                c = lg_mix(c, wing, fold);
            }
            lg_put(i, j, c);
        }
    }
}
static void im_unseam(bool first, float u, float v, float action) {
    float aspect = PW / (float)PH, k = fminf(1, aspect / 1.82f);
    float ox = (u - .5f) * (.37f * aspect), oy = (v - .5f) * .13f - .02f;
    float width = 1.205f + .16f * v, height = .69f - .32f * v;
    float boat = (u - .5f) * .70f, sun = -.43f + (u - .5f) * .44f;
    for (int i = 0; i < GW; ++i) {
        float x = (lg_x(i) - ox) / k, t = x / width;
        float taper = powf(sat(1 - t * t), .84f);
        float seam = -.142f * t + .037f * sinf(7 * t) + .045f * (noise(t * 19, 27) - .5f);
        float top = seam - taper * (height + .115f * (fbm(6 * x, 7) - .5f));
        float bottom = seam + taper * (height * .83f + .16f * (fbm(7 * x, 1) - .5f));
        float hill = sat((fabsf(x + .12f) - .48f) * 2) * (.034f + .23f * fbm(x * 9, 5));
        float far = sat((fabsf(x - sun) - .13f) * 2.7f) * (.024f + .18f * fbm(x * 7, 18));
        for (int j = 0; j < GH; ++j) {
            int z = j * GW + i;
            float y = (lg_y(j) - oy) / k, pin = grain[z], p = rand1(z + 839);
            if (first) {
                float a = lg_x(i), b = lg_y(j), m = fbm(a * 2, b * 4);
                field[0][z] = sq(m) * expf(-sq(1.34f * (b + .37f * a + m - .49f)));
            }
            float edge = fminf(y - top, bottom - y) + (p - .5f) * .038f;
            float away = fabsf(t) > 1 ? hypotf(y - seam, fabsf(t) - 1) : fabsf(edge);
            float glow = 1 / (1 + 42 * sq(away));
            Ink c = us_sky(field[0][z], glow, pin, p);
            if (fabsf(t) < 1 && edge > 0) {
                float water = y - .037f;
                float a = noise(x * 11 + u * 3, water * 117 + v * 2) * .72f + .28f * noise(x * 46, water * 205);
                c = us_bay(x, water, sun, hill, far, p, a, edge);
                float refl = fabsf(x - boat - .055f * (a - .5f));
                if (water > .106f && refl < .115f && a > .41f)
                    c = lg_mix(c, (Ink){1, .56f, .15f, .84f, '='}, sat((.4f - water) * 3) * sat(1 - refl * 8) * (1 - sat(action * 18) * sat((1 - action) * 18)));
            } else if (fabsf(t) < 1 && edge > -taper * .139f) {
                float d = -edge / (.145f * taper + .0001f), roll = sq(sat(1 - d * 1.2f));
                c = us_paint(.06f + .48f * roll, .12f + .75f * roll, .29f + .67f * roll, .43f + .48f * roll + .06f * p);
                float ridge = sat(1 - 5 * fabsf(d - .55f + .1f * sinf(x * 29)));
                c = lg_mix(c, us_paint(.34f, .64f, .86f, .85f), .56f * ridge);
                if (d > .63f)
                    c = lg_lit(c, .48f + .38f * pin);
            }
            if (fabsf(t) < 1.002f && away < .008f + .013f * pin)
                c = us_paint(.74f + p * .23f, .98f, 1, .97f);
            lg_buf[z] = c;
        }
    }
    us_sail(ox + k * boat, oy + k * .142f, k, action);
}