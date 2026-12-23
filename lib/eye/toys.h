// Fifth set of character-cell scenes. Included by ascii.h after tales.h.
static float bumpy; // hide texture for hulk(), 0 is smooth
static void hulk(V3 c0, V3 a, V3 b, V3 d, const float *col, float gain) {
    float la = a.x * a.x + a.y * a.y + a.z * a.z + 1e-3f, lb = b.x * b.x + b.y * b.y + b.z * b.z + 1e-3f, ld = d.x * d.x + d.y * d.y + d.z * d.z + 1e-3f;
    int m = MIN(200, 6 + (int)(sqrtf(fmaxf(la, fmaxf(lb, ld))) * .60f));
    for (int i = 0; i <= m; i++) {
        float t = i * 3.14159f / m, x = cosf(t), s = sinf(t);
        int o = 3 + (int)(2 * m * s);
        for (int k = 0; k < o; k++) {
            float w = k * tau / o, y = s * cosf(w), z = s * sinf(w);
            V3 n = add3(add3(add3((V3){0}, a, x / la), b, y / lb), d, z / ld);
            float l = 1 / sqrtf(n.x * n.x + n.y * n.y + n.z * n.z + 1e-12f);
            if (n.z * l < -.1f)
                continue;
            float skin = 1 - bumpy * noise(x * 7 + 20, y * 8 + z * 7 + 20);
            dab(add3(add3(add3(c0, a, x), b, y), d, z), (V3){n.x * l, n.y * l, n.z * l}, col, gain * skin);
        }
    }
}
static Ink splatted(int k) { return inked(field[1][k], field[2][k], field[3][k], field[4][k]); }
static bool covered(int k) { return field[0][k] > -1e8f; }
static V3 mid3(V3 a, V3 b, float t) { return (V3){mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)}; }
static void limb(V3 a, V3 b, float r0, float r1, const float *col, float gain) { horn(a, mid3(a, b, .5f), b, r0, r1, col, gain); }

// ---- kaiju: you fly the helicopter. Moving fast is a bad idea.
static void kaiju(bool first) {
    static const float hide[] = {.56f, .78f, .64f}, belly[] = {.72f, .74f, .56f}, bone0[] = {1.0f, .95f, .78f};
    static float yaw, heat, hx0, hy0;
    const float s = PH * .092f, ox = PW * .42f, oy = PH * .90f;
    float want = mx > ox ? 0 : 3.14159f, charge = sat((coast - .22f) * 1.7f);
    if (first)
        yaw = .25f, heat = .75f, hx0 = mx, hy0 = my;
    want += want > 1 ? -.35f : .35f;
    yaw += (want - yaw) * .085f, heat += (charge - heat) * (charge > heat ? .16f : .05f);
    if (heat < .012f)
        heat = 0;
    float bank = mx - hx0;
    hx0 += (mx - hx0) * .4f, hy0 += (my - hy0) * .4f;
    alive |= fabsf(want - yaw) > .004f || heat > 0 || fabsf(bank) > .5f;
    float cy = cosf(yaw), sy = sinf(yaw), step1 = sinf(flow * 6), breathe = .03f * sinf(flow * 9);
#define KJ(f, u, w) ((V3){ox + ((f) * cy + (w) * sy) * s, oy - (u) * s, (-(f) * sy + (w) * cy) * s})
#define KV3(f, u, w) ((V3){((f) * cy + (w) * sy) * s, -(u) * s, (-(f) * sy + (w) * cy) * s})
    clear_splats();
    bumpy = .55f;
    for (int e = -1; e <= 1; e += 2) {
        float st = e * step1 * .18f;
        hulk(KJ(.05f + st, 1.75f, e * .78f), KV3(.95f, 0, 0), KV3(0, 1.15f, 0), KV3(0, 0, .62f), hide, .95f);
        limb(KJ(.10f + st, 1.4f, e * .85f), KJ(.02f + st, .35f, e * .9f), s * .58f, s * .46f, hide, .85f);
        hulk(KJ(.40f + st, .16f, e * .92f), KV3(.75f, 0, 0), KV3(0, .26f, 0), KV3(0, 0, .48f), hide, .85f);
        for (int k = -1; k <= 1; k++)
            limb(KJ(1.0f + st, .18f, e * .92f + k * .28f), KJ(1.32f + st, .06f, e * .92f + k * .32f), s * .11f, 2, bone0, 1);
    }
    V3 tail0 = KJ(-.5f, 1.7f, 0), tail1 = KJ(-3.1f, .1f, .3f * step1), tail2 = KJ(-5.0f, 1.0f + .5f * step1, .9f * step1);
    horn(tail0, tail1, tail2, s * .82f, s * .10f, hide, .9f);
    hulk(KJ(0, 2.75f, 0), KV3(1.10f, .25f, 0), KV3(-.25f, 1.55f + breathe, 0), KV3(0, 0, 1.0f), hide, 1);
    hulk(KJ(.32f, 2.60f, 0), KV3(.92f, .2f, 0), KV3(-.2f, 1.28f, 0), KV3(0, 0, .72f), belly, .85f);
    hulk(KJ(.28f, 4.0f, 0), KV3(.80f, .2f, 0), KV3(-.2f, 1.0f, 0), KV3(0, 0, .82f), hide, 1);
    V3 neck = KJ(.75f, 5.15f, 0), aim0 = {mx - neck.x, my - neck.y, 0};
    float pitch = fmaxf(-.55f, fminf(.85f, atan2f(-aim0.y, fabsf(aim0.x) + s))), cp = cosf(pitch), sp = sinf(pitch), gape = .10f + .42f * heat;
    limb(KJ(.32f, 4.4f, 0), neck, s * .74f, s * .52f, hide, 1);
#define HD(f, u, w) add3(neck, KV3((f) * cp - (u) * sp, (f) * sp + (u) * cp, w), 1)
#define HV(f, u, w) KV3((f) * cp - (u) * sp, (f) * sp + (u) * cp, w)
    hulk(HD(.25f, .18f, 0), HV(.68f, 0, 0), HV(0, .46f, 0), HV(0, 0, .48f), hide, 1.05f);
    hulk(HD(.95f, .13f, 0), HV(.62f, 0, 0), HV(0, .25f, 0), HV(0, 0, .36f), hide, 1.1f);
    hulk(HD(.75f, -.22f - gape * .5f, 0), HV(.68f, -gape * .5f, 0), HV(0, .15f, 0), HV(0, 0, .33f), hide, .85f);
    for (int e = -1; e <= 1; e += 2) {
        for (int k = 0; k < 5; k++)
            limb(HD(.62f + .19f * k, -.06f, e * .27f), HD(.62f + .19f * k, -.22f, e * .27f), s * .05f, 1, bone0, 1.2f);
        hulk(HD(.42f, .42f, e * .30f), HV(.26f, .05f, 0), HV(0, .09f, 0), HV(0, 0, .12f), hide, .8f);
        V3 q = HD(.52f, .29f, e * .40f);
        for (int a = -1; a <= 1; a++)
            splat(q.x + a * 5, q.y, q.z + s * .5f, 1, .62f + .3f * heat, .10f + .9f * heat, 1);
        V3 sh = KJ(.62f, 4.15f, e * .82f), el = KJ(1.32f, 3.45f + .15f * step1 * e, e * 1.05f), ha = KJ(1.92f, 3.80f + .2f * step1 * e, e * .85f);
        limb(sh, el, s * .32f, s * .24f, hide, 1.05f), limb(el, ha, s * .24f, s * .19f, hide, 1.05f);
        for (int k = -1; k <= 1; k++)
            limb(ha, add3(ha, KV3(.34f, .10f * k - .05f, .10f * k), 1), s * .07f, 1.5f, bone0, 1);
    }
    bumpy = 0;
    // maple-leaf plates down the spine light up from tail to neck
    for (int k = 0; k < 15; k++) {
        float t = k / 14.f, big = (.28f + .95f * sinf(3.1416f * powf(t, .78f))) * s, a, b, na, nb;
        if (t < .42f) {
            float u = 1 - t / .42f, v = 1 - u;
            a = v * v * -5.0f + 2 * u * v * 0, a = (1 - u) * 0, (void)v;
            float q = u * .85f; // along the tail curve
            a = (1 - q) * (1 - q) * -.5f + 2 * q * (1 - q) * -3.1f + q * q * -5.0f, b = (1 - q) * (1 - q) * 1.7f + 2 * q * (1 - q) * .1f + q * q * 1.0f + .55f * (1 - q * .8f), na = -.25f, nb = 1;
        } else {
            float q = (t - .42f) / .58f;
            a = mixf(-1.05f, .25f, powf(q, 1.6f)) - .25f * sinf(q * 3.1f), b = mixf(2.05f, 5.25f, q), na = -.92f, nb = .40f;
        }
        float lit = sat(heat * 2.6f - (1 - t) * 1.2f) * (.8f + .2f * sinf(flow * 60 + k));
        for (int e = -1; e <= 1; e += 2)
            for (int i = 0; i <= 26; i++)
                for (int j = -9; j <= 9; j++) {
                    float u = i / 26.f, w = j / 9.f, edge = (1 - u) * (.62f + .20f * sinf(u * 19));
                    if (fabsf(w) > edge)
                        continue;
                    V3 p = add3(KJ(a, b, e * .16f), KV3(na * u - nb * w * .55f, nb * u + na * w * .55f, e * .10f * u), big / s);
                    float l = .24f + .5f * u + .2f * (1 - fabsf(w) / (edge + .01f)), rim = sat(fabsf(w) / (edge + .01f) * 1.4f - .4f);
                    splat(p.x, p.y, p.z, mixf(l * .62f, .45f + .5f * rim, lit), mixf(l * .72f, .85f + .15f * rim, lit), mixf(l * .66f, 1, lit), l + lit * .5f);
                }
    }
    V3 mouth = HD(1.45f, -.10f - gape * .25f, 0);
#undef KJ
#undef KV3
#undef HD
#undef HV
    float bx = mx - mouth.x, by = my - mouth.y, bl = hypotf(bx, by) + 1;
    bx /= bl, by /= bl;
    float ray = heat > .30f && (mx > ox) == (cy > 0) ? sat((heat - .30f) * 3) : 0;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, X = x / PH, Y = y / PH, g = grain[k], low = sat(Y / .9f);
            float smoke = first ? (field[5][k] = fbm(X * 2.2f + 3, Y * 3.4f + 7)) : field[5][k], fire = low * low * (.55f + .75f * smoke);
            Ink p = inked(.130f + 1.15f * fire, .095f + .46f * fire, .185f + .12f * fire, .18f + .66f * fire);
            if (Y < .55f && g > .988f)
                p.ch = '.', p.r += .4f, p.g += .4f, p.b += .5f;
            for (int q = 0; q < 2; q++) { // sweeping searchlights
                float a = atan2f(PH - y, x - PW * (q ? .88f : .10f)) - (1.57f + (q ? .35f : -.35f) + .30f * sinf(flow * 2.4f + q * 2)), c1 = expf(-sq(a / .035f)) * .16f * (1 - .5f * (1 - Y));
                p.r += c1 * .9f, p.g += c1, p.b += c1 * .9f, p.d += c1;
            }
            // far skyline, the beast, then the near blocks at its feet
            for (int q = 0; q < 2; q++) {
                if (q == 1 && covered(k))
                    p = splatted(k), p.r += .035f + .10f * fire * heat, p.g += .02f;
                float id = floorf(X / (q ? .100f : .066f)) + q * 40, in = X / (q ? .100f : .066f) - floorf(X / (q ? .100f : .066f)), seed = rand1((uint32_t)(id + 900)), roof = q ? .905f - .115f * seed * (fabsf(X - ox / PH) > .30f ? 1.7f : .5f) : .78f - .27f * seed * seed;
                if (Y > roof && in > .04f && in < .96f) {
                    float l = q ? .055f : .12f;
                    p = inked(l * 1.4f + (q ? 0 : .06f), l * .9f, l * 1.5f, .24f);
                    bool pane = (i % 3) && (j & 1) && Y > roof + .012f;
                    if (pane)
                        p.ch = lattice(i, j + q * 200) > .55f ? '#' : '.', p.r += lattice(i, j + q * 200) > .55f ? .80f : .04f, p.g += lattice(i, j + q * 200) > .55f ? .56f : .03f, p.b += lattice(i, j + q * 200) > .55f ? .20f : .05f;
                    else if (Y < roof + .013f)
                        p.ch = '_', p.r += .20f, p.g += .10f, p.b += .08f;
                }
            }
            if (ray > 0) { // atomic breath
                float t = (x - mouth.x) * bx + (y - mouth.y) * by, d = fabsf((x - mouth.x) * by - (y - mouth.y) * bx), wob = 1 + .35f * noise(t * .03f - flow * 60, 4), wide = (9 + t * .020f) * wob;
                if (t > -4) {
                    float core = expf(-sq(d / wide)) * ray, halo0 = expf(-d / (wide * 4.5f)) * ray * .55f;
                    p.r += core * 1.1f + halo0 * .18f, p.g += core * 1.2f + halo0 * .55f, p.b += core * 1.3f + halo0 * 1.0f, p.d += core + halo0 * .5f;
                    if (core > .35f && core < .8f)
                        p.ch = slope_glyph(bx, by);
                }
                float m = expf(-hypotf(x - mouth.x, y - mouth.y) / (s * .55f)) * ray;
                p.r += m * .5f, p.g += m * .9f, p.b += m;
            }
            lay(i, j, p);
        }
    bool right = cy > 0; // the pilot always faces the monster
    static const char *heli[] = {"  -----+----- ", "   ___/^\\___  ", "*=/____[]_o_\\ ", "       \\___/  ", "      --'-'-- "};
    int ci = (int)(hx0 / CW) - 7, cj = (int)(hy0 / CH) - 2;
    for (int j = 0; j < 5; j++)
        for (int i = 0; i < 14; i++) {
            char q = heli[j][right ? 13 - i : i];
            if (q == ' ')
                continue;
            if (right)
                q = q == '/' ? '\\' : q == '\\' ? '/' : q == '[' ? ']' : q == ']' ? '[' : q;
            if (j == 0)
                q = ((int)(flow * 60) + i) & 1 ? '-' : q == '+' ? '+' : '=';
            put(ci + i, cj + j + (int)(bank * .02f * (i - 7) / 7), q, 1, j ? .90f : 1, j == 2 && q == 'o' ? .3f : j ? .30f : 1);
        }
}

// ---- bamboo: the pointer is a katana. Swipe.
#define ST 17
static struct {
    float x, wide, cut, slope, tall, lean;
    int layer;
    float fx, fy, vx, vy, a, va, from; // the falling half
    bool down;
} cane[ST];
static struct {
    Point a, b;
    float age;
} slash[10];
static void cane_part(int n, float y0, float y1, bool falling) {
    const float node = PH * .105f;
    float w = cane[n].wide, front = cane[n].layer ? 1 : .62f, ca = cosf(cane[n].a), sa = sinf(cane[n].a), py = mixf(y0, y1, .65f);
    for (float y = y0; y < y1; y += 5) {
        float part = (y + n * 37) / node, e = part - floorf(part), ring = e < .045f ? 1.25f : e > .955f ? .55f : 1, sway = cane[n].lean * sq((PH - y) / PH) * PH * .10f;
        for (float q = -1; q <= 1; q += 3.2f / w) {
            // the slanted cut leaves a pale face
            if (!falling && cane[n].cut > 0 && y < cane[n].cut + q * w * cane[n].slope)
                continue;
            if (falling && y > cane[n].from + q * w * cane[n].slope)
                continue;
            float swell1 = e < .07f || e > .93f ? 1.09f : 1, x = cane[n].x + sway + q * w * swell1, z = sqrtf(1 - q * q * .97f), X = x, Y = y;
            if (falling)
                X = cane[n].x + sway + cane[n].fx + (x - cane[n].x - sway) * ca - (y - py) * sa, Y = py + cane[n].fy + (x - cane[n].x - sway) * sa + (y - py) * ca;
            float near = expf(-hypotf(X - mx, Y - my) / PH * 4.5f), l = (.16f + .60f * expf(-sq((q + .35f) * 2.1f)) + .20f * z) * ring * (.86f + .2f * noise(q * 5 + 9, y * .02f)) * front + near * .32f * z;
            bool face = !falling && cane[n].cut > 0 && y < cane[n].cut + q * w * cane[n].slope + 11;
            splat(X, Y, cane[n].layer * 1000 + z * w, face ? 1 : l * .56f, face ? .98f : l * 1.05f, face ? .72f : l * .40f, face ? 1 : l + .08f);
        }
        if (e < .02f || (e > .48f && e < .50f && lattice(n, (int)floorf(part)) > .6f)) // leafy twigs at the nodes
            for (int side = -1; side <= 1; side += 2) {
                if (lattice(n * 3 + side, (int)floorf(part) + 50) < .58f)
                    continue;
                for (int f = 0; f < 5; f++) {
                    float len = w * (2.2f + 2.4f * lattice(f + n, (int)floorf(part) + 90)), t0 = -.75f + f * .42f;
                    for (float u = 0; u < 1; u += .06f) {
                        float x = cane[n].x + sway + side * (w + u * len * cosf(t0 * .8f)), yy = y + u * len * sinf(t0) + u * u * len * .35f, X = x, Y = yy;
                        if (falling)
                            X = cane[n].x + sway + cane[n].fx + (x - cane[n].x - sway) * ca - (yy - py) * sa, Y = py + cane[n].fy + (x - cane[n].x - sway) * sa + (yy - py) * ca;
                        else if (cane[n].cut > 0 && yy < cane[n].cut)
                            continue;
                        float l = (.38f + .34f * u) * front;
                        for (int q = -1; q <= 1; q++)
                            splat(X, Y + q * 4 * (1 - u), cane[n].layer * 1000 - 20, l * .42f, l * 1.0f, l * .36f, l + .1f);
                    }
                }
            }
    }
}
static void bamboo(bool first) {
    if (first) {
        for (int n = 0; n < ST; n++) {
            bool near = n >= 8;
            int q = near ? n - 8 : n, m = near ? ST - 8 : 8;
            cane[n] = (typeof(cane[0])){.x = PW * (q + .5f + (rand1(n) - .5f) * .55f) / m, .wide = PH * (near ? .020f + .008f * rand1(n + 9) : .011f), .layer = near, .lean = rand1(n + 30) - .5f, .tall = 0};
        }
        for (int n = 0; n < 10; n++)
            slash[n].age = 99;
        cane[11].cut = PH * .56f, cane[11].slope = -.7f, cane[11].tall = .01f;
        cane[14].cut = PH * .38f, cane[14].slope = .5f, cane[14].tall = .01f;
    }
    float px = mx - lx, py = my - ly, sp = hypotf(px, py);
    if (sp > PH * .022f) { // fast enough to cut
        static int next3;
        slash[next3 = (next3 + 1) % 10] = (typeof(slash[0])){P(lx - px * .25f, ly - py * .25f), P(mx + px * .25f, my + py * .25f), 0};
        for (int n = 0; n < ST; n++) {
            float x = cane[n].x + cane[n].lean * sq((PH - my) / PH) * PH * .10f;
            if ((lx < x) == (mx < x) || cane[n].down)
                continue;
            float y = ly + py * (x - lx) / (px + 1e-3f), top = cane[n].cut > 0 ? cane[n].cut : -PH * .1f;
            if (y < top + PH * .03f || y > PH * .94f)
                continue;
            float slope = fmaxf(-1.2f, fminf(1.2f, py / (px + (px > 0 ? 1 : -1)))), dir = px > 0 ? 1 : -1;
            cane[n].from = y, cane[n].slope = slope, cane[n].cut = y, cane[n].tall = 0, cane[n].down = true;
            cane[n].fx = cane[n].fy = cane[n].a = 0, cane[n].vx = dir * 1.4f + (slope > 0 ? 1.2f : -1.2f), cane[n].vy = 0, cane[n].va = dir * (.004f + .006f * rand1(n + (int)(flow * 77)));
        }
    }
    clear_splats();
    for (int n = 0; n < ST; n++) {
        float hidden = cane[n].cut;
        if (cane[n].down) {
            cane[n].vy += PH * .00075f, cane[n].fy += cane[n].vy, cane[n].fx += cane[n].vx, cane[n].va *= 1.018f, cane[n].a += cane[n].va, alive = true;
            cane_part(n, -PH * .25f, cane[n].from + cane[n].wide * 1.3f, true);
            if (cane[n].fy > PH * 1.35f)
                cane[n].down = false, cane[n].tall = .01f;
        } else if (cane[n].tall > 0 && coast > 0) { // it grows back while you play
            cane[n].tall += coast * .9f;
            if (cane[n].tall > 70)
                cane[n].cut -= PH * .012f * coast, cane[n].slope *= .98f;
            if (cane[n].cut < -PH * .12f)
                cane[n].cut = cane[n].tall = 0;
        }
        cane_part(n, hidden > 0 ? hidden - cane[n].wide * 1.4f : -10, PH + 10, false);
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, X = x / PH, Y = y / PH, g = grain[k], mr = hypotf(x - PW * .62f, y - PH * .34f) / PH, moon = step3(.215f, .207f, mr), ml = expf(-fmaxf(0, mr - .2f) * 3), mist = .55f + .45f * noise(X * 2.2f + flow * .2f, Y * 5);
            Ink p = inked(.080f + ml * .34f * mist, .170f + ml * .52f * mist + .07f * Y, .150f + ml * .42f * mist + .04f * Y, .22f + ml * .46f * mist);
            p.r = mixf(p.r, .92f, moon), p.g = mixf(p.g, .94f, moon), p.b = mixf(p.b, .78f, moon), p.d = mixf(p.d, .82f, moon);
            for (int q = 0; q < 2; q++) { // stands lost in the mist
                float pitch = q ? .062f : .034f, id = floorf(X / pitch), in = (X / pitch - id - .5f + .3f * (rand1((uint32_t)id + q * 99 + 7) - .5f)) * pitch, w = q ? .0082f : .0046f;
                if (fabsf(in) < w && rand1((uint32_t)id + q * 77) > .28f) {
                    float l = q ? .20f : .32f, nd = fabsf(remainderf(Y + rand1((uint32_t)id) * .1f, .085f));
                    p = inked(l * .55f + ml * .06f, l * .95f + ml * .12f, l * .68f + ml * .10f, l + .1f), p.ch = nd < .006f ? '=' : in < 0 ? '|' : 0;
                }
            }
            if (Y > .955f + .02f * noise(X * 11, 3))
                p = inked(.060f, .125f + .08f * g, .060f, .3f + .2f * g), p.ch = g > .6f ? '"' : g > .3f ? ',' : 0;
            if (covered(k))
                p = splatted(k);
            lay(i, j, p);
        }
    for (int n = 0; n < 60; n++) { // leaves
        float t = rand1(n) + flow * (.12f + .1f * rand1(n + 9)), x = rand1(n + 40) + .03f * sinf(flow * 5 + n);
        t -= floorf(t);
        put((int)(x * GW), (int)(t * GH), "/\\-~"[(n + (int)(flow * 9)) & 3], .52f, .82f, .34f);
    }
    for (int n = 0; n < 10; n++) {
        if (slash[n].age > 14)
            continue;
        float l = 1 - slash[n].age / 14, dx = slash[n].b.x - slash[n].a.x, dy = slash[n].b.y - slash[n].a.y, q = 1 / fmaxf(hypotf(dx, dy), 1);
        slash[n].age++, alive = true;
        for (int e = -1; e <= 1; e++)
            thread(P(slash[n].a.x - dy * q * e * 9, slash[n].a.y + dx * q * e * 9), P(slash[n].b.x - dy * q * e * 4, slash[n].b.y + dx * q * e * 4), l * (e ? .5f : 1), l * (e ? .75f : 1), l, .5f);
    }
}

// ---- puppet: hold the crossbar and make it dance.
enum { HEAD0, NECK0, HIP0, ELL, ELR, HAL, HAR, KNL, KNR, FTL, FTR, PJ };
static struct {
    float x, y, ox, oy;
} joint[PJ];
static void hold(int a, int b, float len, bool rope0, float stiff) {
    float x = joint[b].x - joint[a].x, y = joint[b].y - joint[a].y, l = hypotf(x, y) + 1e-3f;
    if (rope0 && l < len)
        return;
    float f = (l - len) / l * .5f * stiff;
    joint[a].x += x * f, joint[a].y += y * f, joint[b].x -= x * f, joint[b].y -= y * f;
}
static void hang(int a, float x, float y, float len) {
    float dx = joint[a].x - x, dy = joint[a].y - y, l = hypotf(dx, dy) + 1e-3f;
    if (l > len)
        joint[a].x = x + dx / l * len, joint[a].y = y + dy / l * len;
}
static void puppet(bool first) {
    static const float wood[] = {1.0f, .74f, .48f}, coat[] = {.88f, .14f, .20f}, blue[] = {.20f, .36f, .92f}, black[] = {.17f, .15f, .19f}, gold[] = {1.1f, .82f, .28f}, white[] = {1, .97f, .90f};
    static float bx, by, tilt;
    const float s = PH * .058f, floor0 = PH * .885f;
    static const float home[PJ][2] = {{0, -4.2f}, {0, -3.0f}, {0, -.4f}, {-1.7f, -2.4f}, {1.7f, -2.4f}, {-2.6f, -3.4f}, {2.6f, -3.4f}, {-.7f, 1.4f}, {.7f, 1.4f}, {-.8f, 3.1f}, {.8f, 3.1f}};
    if (first) {
        bx = mx, by = fminf(my, PH * .33f), tilt = 0;
        for (int n = 0; n < PJ; n++)
            joint[n].x = joint[n].ox = bx + home[n][0] * s, joint[n].y = joint[n].oy = by + (home[n][1] + 7.4f) * s;
    }
    float tb = PH * (.10f + .30f * sat(my / PH)), ta = fmaxf(PH * .36f, fminf(PW - PH * .36f, mx)), was = bx;
    bx += (ta - bx) * .42f, by += (tb - by) * .42f;
    tilt += (fmaxf(-.75f, fminf(.75f, (bx - was) / PH * 9)) - tilt) * .16f;
    float ct = cosf(tilt), st = sinf(tilt), arm = s * 2.7f;
    for (int turns = first ? 260 : 2; turns-- > 0;) {
        for (int n = 0; n < PJ; n++) {
            float vx = (joint[n].x - joint[n].ox) * .972f, vy = (joint[n].y - joint[n].oy) * .972f;
            joint[n].ox = joint[n].x, joint[n].oy = joint[n].y, joint[n].x += vx, joint[n].y += vy + PH * .00042f;
        }
        for (int pass = 0; pass < 12; pass++) {
            hold(HEAD0, NECK0, s * 1.25f, false, 1), hold(NECK0, HIP0, s * 2.5f, false, 1), hold(HEAD0, HIP0, s * 3.7f, false, .5f);
            hold(NECK0, ELL, s * 1.75f, false, 1), hold(NECK0, ELR, s * 1.75f, false, 1), hold(ELL, HAL, s * 1.35f, false, 1), hold(ELR, HAR, s * 1.35f, false, 1);
            hold(HIP0, KNL, s * 1.75f, false, 1), hold(HIP0, KNR, s * 1.75f, false, 1), hold(KNL, FTL, s * 1.7f, false, 1), hold(KNR, FTR, s * 1.7f, false, 1);
            if (joint[KNR].x - joint[KNL].x < s * .75f) { // knees do not pass through each other
                float f = (s * .75f - joint[KNR].x + joint[KNL].x) * .25f;
                joint[KNR].x += f, joint[KNL].x -= f;
            }
            hang(HEAD0, bx, by, s * 3.3f), hang(HAL, bx - arm * ct, by - arm * st, s * 4.0f), hang(HAR, bx + arm * ct, by + arm * st, s * 4.0f);
            hang(KNL, bx - arm * .55f * ct, by - arm * .55f * st, s * 8.5f), hang(KNR, bx + arm * .55f * ct, by + arm * .55f * st, s * 8.5f);
            for (int n = 0; n < PJ; n++) {
                float rest = floor0 - s * (n == HEAD0 ? .9f : n == HIP0 ? .6f : .22f);
                if (joint[n].y > rest)
                    joint[n].y = rest, joint[n].ox += (joint[n].x - joint[n].ox) * .5f;
            }
        }
    }
    float most = fabsf(bx - was) + fabsf(tb - by) * .2f;
    for (int n = 0; n < PJ; n++)
        most = fmaxf(most, hypotf(joint[n].x - joint[n].ox, joint[n].y - joint[n].oy - PH * .0f));
    static int calm;
    calm = most < PH * .00075f && coast == 0 ? calm + 1 : 0;
    if (calm < 12)
        alive = true;
    else
        for (int n = 0; n < PJ; n++)
            joint[n].ox = joint[n].x, joint[n].oy = joint[n].y;
#define J3(n, z) ((V3){joint[n].x, joint[n].y, z})
    clear_splats();
    float tx = joint[HIP0].x - joint[NECK0].x, ty = joint[HIP0].y - joint[NECK0].y, l = 1 / (hypotf(tx, ty) + 1e-3f);
    V3 D = {tx * l, ty * l, 0}, R = {ty * l, -tx * l, 0}, Z = {0, 0, 1}, chest = mid3(J3(NECK0, 0), J3(HIP0, 0), .42f);
#define SZ(v, a) add3((V3){0}, v, s * (a))
    for (int e = 0; e < 2; e++) {
        int sg = e ? 1 : -1;
        limb(add3(J3(HIP0, 10), R, sg * s * .42f), J3(KNL + e, 20), s * .42f, s * .34f, blue, .95f), limb(J3(KNL + e, 20), J3(FTL + e, 30), s * .33f, s * .25f, blue, 1);
        blob(J3(KNL + e, 26), SZ(R, .34f), SZ(D, .30f), SZ(Z, .34f), gold, .9f);
        blob(add3(J3(FTL + e, 40), (V3){sg, 0, 0}, s * .28f), (V3){s * .62f, 0, 0}, (V3){0, s * .26f, 0}, SZ(Z, .4f), black, 1.7f);
        V3 sh = add3(add3(J3(NECK0, 30), R, sg * s * .72f), D, s * .25f);
        limb(sh, J3(ELL + e, 50), s * .36f, s * .28f, coat, 1), limb(J3(ELL + e, 50), J3(HAL + e, 60), s * .28f, s * .24f, coat, 1.05f);
        blob(J3(HAL + e, 80), SZ(R, .32f), SZ(D, .32f), SZ(Z, .3f), white, 1);
    }
    blob(chest, SZ(R, 1.0f), SZ(D, 1.38f), SZ(Z, .72f), coat, 1);
    for (int k = 0; k < 4; k++)
        blob(add3(add3(chest, D, s * (-.75f + .48f * k)), Z, s * .72f), SZ(R, .13f), SZ(D, .13f), SZ(Z, .10f), gold, 1.2f);
    float ux = joint[NECK0].x - joint[HEAD0].x, uy = joint[NECK0].y - joint[HEAD0].y;
    l = 1 / (hypotf(ux, uy) + 1e-3f);
    V3 HDn = {ux * l, uy * l, 0}, HR = {uy * l, -ux * l, 0}, hc = J3(HEAD0, 90);
    limb(hc, J3(NECK0, 20), s * .30f, s * .30f, wood, .9f);
    blob(hc, SZ(HR, .92f), SZ(HDn, 1.0f), SZ(Z, .85f), wood, 1);
    blob(add3(add3(hc, HDn, -s * .80f), Z, -s * .1f), SZ(HR, 1.18f), SZ(HDn, .16f), SZ(Z, .9f), black, 1.8f);
    blob(add3(hc, HDn, -s * 1.42f), SZ(HR, .70f), SZ(HDn, .66f), SZ(Z, .6f), black, 1.8f);
    blob(add3(add3(hc, HDn, s * .18f), Z, s * .95f), SZ(HR, .16f), SZ(HDn, .16f), SZ(Z, .4f), coat, 1.2f);
    for (int e = -1; e <= 1; e += 2) {
        V3 eye0 = add3(add3(add3(hc, HR, e * s * .36f), HDn, -s * .14f), Z, s * 1.2f), cheek = add3(add3(add3(hc, HR, e * s * .50f), HDn, s * .30f), Z, s * .8f);
        for (int b = -3; b <= 3; b++)
            for (int a = -3; a <= 3; a++) {
                float r = hypotf(a, b) / 3;
                if (r < 1)
                    splat(eye0.x + a * s * .07f, eye0.y + b * s * .07f, eye0.z, r < .55f ? .04f : 1, r < .55f ? .04f : 1, r < .55f ? .06f : 1, r < .55f ? .05f : 1), splat(cheek.x + a * s * .05f, cheek.y + b * s * .05f, cheek.z, 1, .42f, .38f, .8f);
            }
    }
    for (int a = -10; a <= 10; a++) {
        float q = a / 10.f;
        V3 p = add3(add3(add3(hc, HR, q * s * .48f), HDn, s * (.62f - .20f * q * q)), Z, s * 1.1f);
        splat(p.x, p.y, p.z, .55f, .05f, .08f, .6f);
    }
#undef J3
#undef SZ
    float spot = joint[HIP0].x, spy = joint[NECK0].y;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, Y = y / PH, cone = expf(-sq((x - mixf(PW * .5f, spot, Y / .885f)) / (PH * (.06f + .27f * Y)))), pool = Y > .80f ? expf(-sq((x - spot) / (PH * .34f)) - sq((Y - .90f) / .05f)) : 0;
            float fold = .5f + .5f * sinf(x / PH * 44 + 1.6f * sinf(x / PH * 9)), l = (.24f + .30f * fold) * (.60f + 1.1f * cone);
            Ink p = inked(l * .55f + cone * .05f, l * .12f, l * .45f, .10f + l * .9f);
            float side = fminf(x, PW - x) / PH, sw = .20f + .05f * sinf(Y * 3.4f) + .12f * sq(1 - Y);
            if (side < sw || Y < .085f + .030f * fabsf(sinf(x / PH * 9))) { // front curtain and its scalloped valance
                float f2 = .5f + .5f * sinf(side * 78 + 2 * sinf(Y * 2)), q = .30f + .55f * f2;
                p = inked(q * .95f, q * .10f, q * .14f, .15f + q * .75f), p.ch = f2 > .82f ? '|' : 0;
                if (Y > .068f + .030f * fabsf(sinf(x / PH * 9)) && Y < .1f + .030f * fabsf(sinf(x / PH * 9)) && side > sw)
                    p = inked(1, .78f, .30f, .9f), p.ch = 'v';
            } else if (Y > .845f) {
                float pl = fabsf(remainderf((x - PW * .5f) / (.55f + (Y - .845f) * 3.2f), PH * .085f)), w = (.34f + .60f * pool + .16f * cone) * (pl < 4 ? .45f : .85f + .25f * noise(x * .01f, y * .11f));
                float sh = expf(-sq((x - spot) / (PH * .10f)) - sq((Y - .900f) / .016f)) * sat(1.4f - (floor0 - joint[FTL].y) / PH * 3) * .65f;
                p = inked(w * 1.1f * (1 - sh), w * .70f * (1 - sh), w * .40f * (1 - sh), .15f + w * (1 - sh)), p.ch = pl < 4 ? '|' : 0;
            }
            // heads in the stalls
            float seat = remainderf(x + (Y > .97f ? 60 : 0), PH * .125f), hd = hypotf(seat, (Y - 1.0f - .012f * sinf(x * .03f)) * PH) / (PH * .036f);
            if (hd < 1 || (Y > .985f && fabsf(seat) < PH * .055f))
                p = inked(.030f + .09f * pool, .022f + .05f * pool, .040f, .25f), p.ch = 0;
            p.r += cone * .10f * (Y < spy / PH), p.g += cone * .09f * (Y < spy / PH), p.b += cone * .06f * (Y < spy / PH);
            if (covered(k))
                p = splatted(k);
            lay(i, j, p);
        }
    Point e0 = P(bx - arm * ct, by - arm * st), e1 = P(bx + arm * ct, by + arm * st), top = P(joint[HEAD0].x, joint[HEAD0].y - s * 1.9f);
    thread(P(bx, by), top, .62f, .62f, .60f, .35f);
    thread(e0, P(joint[HAL].x, joint[HAL].y - s * .3f), .62f, .62f, .60f, .35f), thread(e1, P(joint[HAR].x, joint[HAR].y - s * .3f), .62f, .62f, .60f, .35f);
    thread(P(bx - arm * .55f * ct, by - arm * .55f * st), P(joint[KNL].x, joint[KNL].y), .40f, .40f, .40f, .6f), thread(P(bx + arm * .55f * ct, by + arm * .55f * st), P(joint[KNR].x, joint[KNR].y), .40f, .40f, .40f, .6f);
    for (int q = -1; q <= 1; q++)
        thread(P(e0.x, e0.y + q * 6), P(e1.x, e1.y + q * 6), .95f - .2f * abs(q), .66f - .15f * abs(q), .34f, 0);
    thread(P(bx - 14 * ct, by - PH * .035f), P(bx + 14 * ct, by + PH * .02f), 1, .74f, .40f, 0);
}

// ---- snowglobe: shake it.
#define FLAKES 2100
static struct {
    float x, y, vx, vy;
} flake[FLAKES];
static float drift_at(float x) { return .150f + .030f * sinf(x * 9 + 1) - .10f * x * x; }
static void snowglobe(bool first) {
    static float gx0, gy0, gvx, gvy, swirl;
    const float R = .365f, ax = PW / (float)PH;
    if (first) {
        gx0 = gy0 = gvx = gvy = 0, swirl = .010f;
        for (int n = 0; n < FLAKES; n++) {
            float a = rand1(n) * tau, r = R * .97f * sqrtf(rand1(n + 5000));
            flake[n] = (typeof(flake[0])){cosf(a) * r, sinf(a) * r, 0, 0};
            if (n % 5 < 2)
                flake[n].y = drift_at(flake[n].x);
        }
    }
    float px = (mx - lx) / PH, py = (my - ly) / PH, cap = fminf(1, .10f / fmaxf(hypotf(px, py), 1e-4f)), ovx = gvx, ovy = gvy;
    gvx = (gvx + px * cap * .34f - gx0 * .075f) * .86f, gvy = (gvy + py * cap * .26f - gy0 * .085f) * .86f;
    gx0 += gvx, gy0 += gvy;
    if (fabsf(gx0) + fabsf(gy0) + fabsf(gvx) + fabsf(gvy) < .0012f)
        gx0 = gy0 = gvx = gvy = 0;
    float jx = gvx - ovx, jy = gvy - ovy, cx = ax * .5f + gx0, cy = .455f + gy0, tilt = gx0 * 1.3f, moving = 0;
    swirl = swirl * .978f + jx * .55f;
    for (int n = 0; n < FLAKES; n++) {
        typeof(&flake[0]) f = &flake[n];
        float ground1 = drift_at(f->x) + .012f * rand1(n + 70), z = .6f + .4f * rand1(n + 90), kick = hypotf(jx, jy);
        bool lying = f->y >= ground1 - .0005f && kick < .0045f && fabsf(swirl) < .012f;
        if (lying) {
            f->vx = f->vy = 0, f->y = fminf(f->y, ground1);
            continue;
        }
        float r = hypotf(f->x, f->y) + .01f, spin2 = swirl * (.25f + r / R), wx = -f->y / r * spin2 + .0030f * (noise(f->x * 11 + flow, f->y * 11 + n % 3) - .5f), wy = f->x / r * spin2 + .0042f * z;
        f->vx += (wx - f->vx) * .10f - jx * (.55f + .5f * z), f->vy += (wy - f->vy) * .10f - jy * (.55f + .5f * z) - (f->y > ground1 - .02f ? kick * rand1(n + (int)(flow * 999)) * 1.3f : 0);
        f->x += f->vx, f->y += f->vy;
        r = hypotf(f->x, f->y);
        if (r > R * .975f) {
            float nx = f->x / r, ny = f->y / r, d = f->vx * nx + f->vy * ny;
            f->x = nx * R * .974f, f->y = ny * R * .974f;
            if (d > 0)
                f->vx -= d * nx * 1.2f, f->vy -= d * ny * 1.2f;
        }
        if (f->y > ground1)
            f->y = ground1, f->vy = 0;
        moving += 1;
    }
    alive |= moving > 0 || gx0 != 0 || gy0 != 0;
    float ct = cosf(tilt), st = sinf(tilt);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float X = (i + .5f) * CW / PH, Y = (j + .5f) * CH / PH, g = grain[k], near = pointer_glow(X * PH, Y * PH, 4.5f), lamp1 = expf(-hypotf(X - ax * .86f, (Y - .30f) * 1.1f) * 2.2f);
            // a dark study: shelves, a window onto the night, a desk
            float wall = .5f + .5f * noise(X * 3, Y * 3);
            Ink p = inked(.150f + .52f * lamp1 + near * .12f, .098f + .30f * lamp1 + near * .10f, .100f + .10f * lamp1 + near * .08f, .20f + .36f * lamp1 + .05f * wall + near * .1f);
            if (X < ax * .27f && Y > .05f && Y < .78f) { // books
                int shelf = (int)floorf((Y - .05f) / .182f);
                float in = (Y - .05f) / .182f - shelf, id = floorf(X / .0265f), tall = .30f + .26f * rand1((uint32_t)id * 7 + shelf * 31), h0 = rand1((uint32_t)id * 13 + shelf * 5), l = .34f + .24f * lamp1 + near * .4f;
                if (in > .90f)
                    p = inked(l * 1.2f, l * .75f, l * .42f, .5f), p.ch = '=';
                else if (in > .90f - tall * 1.25f)
                    p = inked(l * (.6f + .8f * (h0 > .5f)), l * (.45f + .5f * (h0 < .3f)), l * (.45f + .6f * (h0 > .25f && h0 < .6f)), .25f + l), p.ch = X / .0265f - id < .28f ? '|' : in < .90f - tall * 1.25f + .08f ? '-' : 0;
            }
            float wx = X - ax * .845f, wy = Y - .33f;
            if (fabsf(wx) < .165f && fabsf(wy) < .235f) {
                bool bar = fabsf(wx) < .006f || fabsf(wy) < .008f || fabsf(wx) > .155f || fabsf(wy) > .222f;
                p = bar ? inked(.42f, .30f, .20f, .55f) : inked(.075f, .110f, .230f, .22f), p.ch = bar ? '#' : g > .955f ? '*' : 0;
                if (!bar && g > .955f)
                    p.r = .7f, p.g = .75f, p.b = .9f;
            }
            if (Y > .845f) {
                float l = .34f + .34f * lamp1 + near * .35f, gr = .8f + .35f * noise(X * 3, Y * 58), sh = expf(-sq((X - cx) / .30f) - sq((Y - .88f) / .035f)) * .6f;
                p = inked(l * 1.25f * gr * (1 - sh), l * .74f * gr * (1 - sh), l * .42f * gr * (1 - sh), .2f + l * gr), p.ch = Y < .858f ? '_' : g > .78f ? '-' : 0;
            }
            float x = (X - cx) * ct + (Y - cy) * st, y = (Y - cy) * ct - (X - cx) * st, r = hypotf(x, y) / R;
            // turned wooden foot with a brass plate
            float fy = y - R * .90f, fw = .235f + .070f * sat(fy / .10f) + .012f * sinf(fy * 90);
            if (fy > 0 && fy < .125f && fabsf(x) < fw && r > .97f) {
                float q = x / fw, l = .26f + .60f * expf(-sq((q + .3f) * 1.8f)) + near * .2f;
                p = inked(l * 1.05f, l * .52f, l * .28f, .2f + l), p.ch = fy < .014f || fy > .108f ? '=' : 0;
                if (fabsf(x) < .085f && fabsf(fy - .066f) < .023f) {
                    static const char plate[] = "D R I F T";
                    int c1 = (int)floorf(x * PH / CW) + 4;
                    p = inked(1, .80f, .36f, .8f), p.ch = fabsf(fy - .066f) < .0064f && c1 >= 0 && c1 < 9 ? plate[c1] : ' ', p.ch = p.ch == ' ' ? ':' : p.ch;
                }
            }
            if (r < 1) {
                float gnd = drift_at(x), low = sat((y + R) / (R * 1.6f)), dusk = .5f + .5f * low;
                p = inked(.080f + .16f * low, .105f + .15f * low, .27f + .20f * low * dusk, .18f + .16f * low);
                float mr = hypotf(x + .17f, y + .20f);
                if (mr < .040f)
                    p = inked(1, .97f, .80f, .9f);
                else
                    p.r += expf(-mr * 11) * .3f, p.g += expf(-mr * 11) * .3f, p.b += expf(-mr * 11) * .25f;
                float hill = gnd - .055f - .040f * sinf(x * 13 + 2) * .8f;
                if (y > hill)
                    p = inked(.34f, .40f, .60f, .5f);
                for (int q = 0; q < 6; q++) { // pines
                    static const float at[6][2] = {{-.255f, .16f}, {-.205f, .21f}, {.235f, .20f}, {.285f, .13f}, {.180f, .14f}, {-.045f, .12f}};
                    float tx = x - at[q][0], ty = gnd + .004f - y, h = at[q][1], tier = ty / h * 4.2f, w = (1 - ty / h) * h * .36f * (.68f + .42f * (1 - tier + floorf(tier)));
                    if (ty > h * .10f && ty < h && fabsf(tx) < w)
                        p = tier - floorf(tier) > .72f && g > .3f ? inked(.85f, .92f, 1, .85f) : inked(.07f, .34f + .1f * g, .20f, .45f + .2f * g);
                    else if (ty > 0 && ty <= h * .10f && fabsf(tx) < .006f)
                        p = inked(.35f, .22f, .15f, .6f);
                }
                float hx = x - .055f, hy = gnd + .002f - y; // cottage
                if (fabsf(hx) < .080f && hy > 0 && hy < .078f) {
                    bool pane = fabsf(fabsf(hx) - .046f) < .015f && hy > .028f && hy < .057f, door = fabsf(hx) < .013f && hy < .046f;
                    p = pane ? inked(1, .80f, .36f, 1) : door ? inked(.38f, .16f, .10f, .5f) : inked(.62f, .34f, .22f, .6f), p.ch = pane || door ? 0 : j & 1 ? '=' : '-';
                } else if (hy >= .078f && hy < .150f && fabsf(hx) < .100f * (1 - (hy - .078f) / .074f))
                    p = inked(.90f, .94f, 1, .95f);
                else if (hx > .034f && hx < .054f && hy >= .1f && hy < .158f)
                    p = inked(.52f, .24f, .18f, .7f);
                float sx = x + .115f, sy = gnd - y; // snowman
                if (hypotf(sx, sy - .026f) < .032f || hypotf(sx, sy - .072f) < .022f || hypotf(sx, sy - .104f) < .0155f)
                    p = inked(.94f, .97f, 1, .95f);
                if ((fabsf(sx) < .020f && fabsf(sy - .118f) < .0055f) || (fabsf(sx) < .012f && sy > .118f && sy < .145f))
                    p = inked(.10f, .08f, .12f, .4f), p.ch = '#';
                if (fabsf(sy - .088f) < .0065f && fabsf(sx) < .018f)
                    p = inked(.95f, .16f, .16f, .9f), p.ch = '=';
                if (y > gnd) {
                    float l = .74f + .20f * noise(x * 24, y * 40) - (y - gnd) * 1.1f;
                    p = inked(l * .90f, l * .95f, l * 1.08f, l), p.r += expf(-sq((x - .055f) / .07f) - sq((y - gnd - .02f) / .02f)) * .25f;
                }
                // glass: bright rim, a window highlight, your light sliding over it
                float rim = powf(r, 14), hl = expf(-sq((x + .19f) / .035f + (y + .22f) / .06f) - sq((y + .20f) / .075f)) * .42f, lx1 = (X - mx / PH), ly1 = (Y - my / PH), gl = expf(-(lx1 * lx1 + ly1 * ly1) * 240) * .5f;
                p.r += rim * .42f + hl + gl, p.g += rim * .52f + hl + gl, p.b += rim * .66f + hl + gl * .9f, p.d += rim * .5f + hl * .6f + gl * .5f;
            } else if (r < 1.012f)
                p = inked(.72f, .82f, .95f, .8f);
            lay(i, j, p);
        }
    for (int n = 0; n < FLAKES; n++) {
        float x = flake[n].x * ct - flake[n].y * st + cx, y = flake[n].x * st + flake[n].y * ct + cy;
        if (flake[n].y < drift_at(flake[n].x) - .001f)
            put((int)floorf(x * PH / CW), (int)floorf(y * PH / CH), n % 7 == 0 ? '*' : n % 3 == 0 ? 'o' : '.', .92f, .96f, 1);
    }
}

// ---- pyramids: the pointer is the sun. Set it and the stars come out.
static const float tomb[3][4] = {{-1.5f, 9.5f, 2.6f, 3.3f}, {3.3f, 13.5f, 2.9f, 3.7f}, {6.6f, 9.2f, 1.25f, 1.6f}}; // x, z, half width, height
static float hit_tomb(int q, V3 o, V3 d, V3 *n) { // convex clip against four faces
    float t0 = -1e9f, t1 = 1e9f, w = tomb[q][2], h = tomb[q][3], l = 1 / sqrtf(w * w + h * h);
    for (int f = 0; f < 4; f++) {
        V3 m = {(f == 0) - (f == 1), 0, (f == 2) - (f == 3)};
        m = (V3){m.x * h * l, w * l, m.z * h * l};
        float dist = m.x * (o.x - tomb[q][0]) + m.y * o.y + m.z * (o.z - tomb[q][1]) - w * h * l, v = m.x * d.x + m.y * d.y + m.z * d.z;
        if (fabsf(v) < 1e-7f) {
            if (dist > 0)
                return -1;
            continue;
        }
        float t = -dist / v;
        if (v < 0) {
            if (t > t0)
                t0 = t, n ? *n = m : (void)0;
        } else
            t1 = fminf(t1, t);
    }
    return t0 < t1 && t0 > 1e-3f ? t0 : -1;
}
static bool camel(float x, float y, float walk) { // x forward, y up, about 1 tall
    if (hypotf((x + .02f) / .36f, (y - .58f) / .15f) < 1 || hypotf((x + .02f) / .13f, (y - .74f) / .15f) < 1)
        return true;
    float nx = x - .34f, ny = y - .60f; // neck, head
    if (nx > -.03f && nx < .24f && fabsf(ny - (nx * nx * 7 - .03f)) < .060f)
        return true;
    if (hypotf((x - .64f) / .125f, (y - .985f) / .052f) < 1)
        return true;
    for (int q = 0; q < 4; q++) {
        float s = sinf(walk + q * 1.57f) * .10f, lx0 = (q < 2 ? -.24f : .20f) + (q & 1) * .07f + s * (1 - y / .5f);
        if (y > 0 && y < .52f && fabsf(x - lx0) < .028f)
            return true;
    }
    if (hypotf((x + .02f) / .055f, (y - 1.05f) / .16f) < 1 || hypotf(x + .02f, y - 1.24f) < .058f)
        return true; // rider
    return x < -.34f && x > -.42f && y > .34f && y < .62f && fabsf(x + .36f + (y - .5f) * .1f) < .016f;
}
static void pyramids(bool first) {
    const float hz = .640f;
    float sx0 = mx / PW - .5f, alt = hz - my / PH, day = step3(-.10f, .20f, alt), dusk = expf(-sq((alt - .02f) / .13f)), night = 1 - step3(-.13f, .03f, alt);
    float az = sx0 * 1.9f, el = fmaxf(.035f, alt * 1.7f);
    V3 L = {sinf(az) * cosf(el), sinf(el), cosf(az) * cosf(el) * (el > 1.0f ? .4f : 1)};
    // moonlight takes over from the other side
    if (night > .5f)
        L = (V3){-.55f, .55f, -.45f};
    float ll = 1 / sqrtf(L.x * L.x + L.y * L.y + L.z * L.z), power = night > .5f ? .30f * night : .35f + .75f * day;
    L = (V3){L.x * ll, L.y * ll, L.z * ll};
    float Lr = mixf(1.05f, .55f, night), Lg = mixf(.52f + .42f * day, .66f, night), Lb = mixf(.22f + .52f * day, 1.0f, night);
    V3 eye0 = {.8f + (wake(9).x / W - .5f) * .7f, .95f, -1.5f};
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, X = x / PH, Y = y / PH, g = grain[k], up = sat((hz - Y) / hz), r = hypotf(x - mx, y - my) / PH;
            V3 d = {(x - PW * .5f) / PH * 1.25f, (hz - Y) * 1.25f, 1};
            float glow = expf(-r * 3.2f) * (1 - night), disc = step3(.062f, .056f, r) * (1 - night), band = expf(-up * 4.5f);
            Ink p = inked(mixf(.020f, .30f, day) + dusk * band * .85f + glow * .5f, mixf(.030f, .56f, day) + dusk * band * .34f + glow * .34f, mixf(.095f, .86f, day) - dusk * band * .22f * day + dusk * (1 - band) * .16f, mixf(.08f, .46f, day) + dusk * band * .30f + glow * .3f);
            p.b = fmaxf(p.b, .05f);
            if (g > .965f && night > .15f) {
                float a = night * (.25f + .75f * rand1(k + 1)) * sat(up * 5);
                p.ch = a > .75f ? '*' : a > .45f ? '+' : '.', p.r += a * .9f, p.g += a * .92f, p.b += a;
            }
            float milky = night * step3(.45f, .8f, noise(X * 6 + Y * 5, Y * 8)) * expf(-sq((Y - .52f + X * .28f) * 4.2f));
            p.r += milky * .20f, p.g += milky * .20f, p.b += milky * .32f, p.d += milky * .3f;
            p.r = mixf(p.r, 1, disc), p.g = mixf(p.g, .80f + .2f * day, disc), p.b = mixf(p.b, .40f + .4f * day, disc), p.d = mixf(p.d, 1, disc);
            float best = 1e9f;
            V3 n = {0}, m;
            int who = -1;
            for (int q = 0; q < 3; q++) {
                float t = hit_tomb(q, eye0, d, &m);
                if (t > 0 && t < best)
                    best = t, n = m, who = q;
            }
            float ground1 = d.y < -.002f ? eye0.y / -d.y : 1e9f;
            if (who >= 0 && best < ground1) {
                V3 at = add3(eye0, d, best);
                float row = at.y * 7.5f, e = row - floorf(row), lit = fmaxf(0, n.x * L.x + n.y * L.y + n.z * L.z) * power, amb = .15f + .36f * day + .10f * dusk + .08f * night, block = .82f + .34f * lattice((int)floorf((at.x + at.z) * 6) + 300, (int)row), l = (lit + amb) * block * (e < .22f ? .70f : 1), haze = sat(best / 42) * .55f;
                p = inked(mixf(l * (.95f * Lr + .1f), .85f * day + .5f * dusk + .05f, haze), mixf(l * (.80f * Lg + .1f), .75f * day + .28f * dusk + .06f, haze), mixf(l * (.58f * Lb + .08f), .72f * day + .2f * dusk + .12f, haze), .10f + l * .95f), p.ch = e < .22f && l > .12f ? '_' : 0;
                if (who == 1 && at.y > tomb[1][3] * .80f)
                    p.r *= 1.18f, p.g *= 1.2f, p.b *= 1.28f, p.ch = 0; // casing stones
            } else if (Y > hz - .004f) {
                float t = fminf(ground1, 60), wx = eye0.x + d.x * t, wz = eye0.z + t, dune = noise(wx * .7f + 30, wz * .5f), rip = sinf(wz * 9 + 3 * noise(wx * 1.6f + 40, wz * 1.1f) * 3 + wx * 1.2f) * sat(1.6f - t * .09f), nx = -.25f * (noise(wx * .7f + 30.4f, wz * .5f) - dune) * 3 + .10f * rip, nz = -.22f * rip, lit = fmaxf(0, (nx * L.x + L.y + nz * L.z)) * power * 1.05f, amb = .15f + .24f * day + .09f * night;
                float shadow = 0;
                for (int q = 0; q < 3 && !shadow; q++)
                    if (hit_tomb(q, (V3){wx, .01f, wz}, L, NULL) > 0)
                        shadow = 1;
                float graze = dusk * .28f * (1 - shadow), l = lit * (1 - shadow * .86f) + amb + graze, haze = sat(t / 40) * .6f;
                p = inked(mixf(l * (1.0f * Lr + .1f), .85f * day + .5f * dusk + .05f, haze), mixf(l * (.80f * Lg + .1f), .75f * day + .28f * dusk + .06f, haze), mixf(l * (.50f * Lb + .06f), .70f * day + .2f * dusk + .12f, haze), .10f + l * .85f + .05f * dune), p.ch = rip > .72f && l > .15f ? '~' : g > .93f ? '.' : 0;
            }
            // the caravan crests a near dune
            float crest = .905f + .035f * sinf(X * 1.9f + .5f) + .010f * sinf(X * 6);
            for (int q = 0; q < 5; q++) {
                float h = .118f, cx = PW / (float)PH * .16f + q * .205f + flow * .16f, ax = PW / (float)PH + .4f;
                cx -= floorf((cx + .2f) / ax) * ax;
                float foot1 = .905f + .035f * sinf(cx * 1.9f + .5f) + .010f * sinf(cx * 6) + .006f;
                if (fabsf(X - cx) < h && camel((X - cx) / h, (foot1 - Y) / h, flow * 11 + q)) {
                    float rimlit = .05f + .12f * day;
                    p = inked(rimlit * 1.5f + dusk * .05f, rimlit * .95f, rimlit * .8f + night * .05f, .5f), p.ch = '#';
                }
            }
            if (Y > crest) {
                float e = expf(-(Y - crest) * 70), rip = sinf((Y - crest) * 210 + sinf(X * 7) * 2), l = .10f + .26f * day + .07f * dusk + .05f * night + e * (.25f * day + .5f * dusk + .12f * night);
                p = inked(l * (.95f * Lr + .1f), l * (.72f * Lg + .08f), l * (.44f * Lb + .08f), .12f + l), p.ch = rip > .86f ? '~' : 0;
            }
            lay(i, j, p);
        }
}

// ---- dandelion: blow.
#define SEEDS 620
static struct {
    float x, y, vx, vy, off, a, grown;
    short head;
} seed0[SEEDS];
static void dandelion(bool first) {
    static float bend[3], bendv[3];
    static const float plant0[3][4] = {{.40f, .40f, .175f, 360}, {.74f, .52f, .105f, 160}, {.13f, .60f, .080f, 100}}; // x, y, radius, seeds
    const float ax = PW / (float)PH;
    float px = (mx - lx) / PH, py = (my - ly) / PH, cap = fminf(1, .08f / fmaxf(hypotf(px, py), 1e-4f)), dt = sat(coast * 2.4f), cxs[3], cys[3];
    for (int h = 0; h < 3; h++) {
        if (first)
            bend[h] = bendv[h] = 0;
        float x = plant0[h][0] * ax, y = plant0[h][1], w = expf(-(sq(x + bend[h] - mx / PH) + sq(y - my / PH)) / .06f);
        bendv[h] = (bendv[h] + px * cap * w * .16f - bend[h] * .030f) * .93f, bend[h] += bendv[h];
        if (fabsf(bend[h]) + fabsf(bendv[h]) < .0009f)
            bend[h] = bendv[h] = 0;
        else
            alive = true;
        cxs[h] = x + bend[h], cys[h] = y + fabsf(bend[h]) * .25f;
    }
    int n = 0;
    for (int h = 0; h < 3; h++)
        for (int q = 0; q < (int)plant0[h][3]; q++, n++) {
            typeof(&seed0[0]) s = &seed0[n];
            float a = q * 2.39996f, z = 1 - 2 * (q + .5f) / plant0[h][3], w = sqrtf(1 - z * z), hx = cxs[h] + cosf(a) * w * plant0[h][2], hy = cys[h] + sinf(a) * w * plant0[h][2] * .98f;
            if (first) {
                s->head = h, s->off = 0, s->grown = 1, s->a = rand1(n);
                if (h == 0 && cosf(a) * w > .30f && rand1(n + 9) > .45f) // the breeze already took a few
                    s->off = 1, s->x = hx + .10f + .75f * rand1(n + 3), s->y = hy - .22f * rand1(n + 4) + .05f, s->vx = .002f, s->vy = -.0004f;
            }
            if (s->off == 0) {
                s->x = hx, s->y = hy;
                if (s->grown < 1)
                    s->grown = fminf(1, s->grown + coast * .02f);
                float d = sq(hx - mx / PH) + sq(hy - my / PH), blow = hypotf(px, py) * cap * expf(-d / .0065f);
                if (s->grown >= 1 && blow > .012f + .03f * rand1(n + (int)(flow * 500)))
                    s->off = 1, s->vx = px * cap * .22f + .002f, s->vy = py * cap * .15f - .003f;
            } else if (dt > 0) {
                float dx = s->x - mx / PH, dy = s->y - my / PH, w2 = expf(-(dx * dx + dy * dy) / .018f);
                s->vx += px * cap * .10f * w2 + (.0024f + .0016f * sinf(flow * 3 + n) - s->vx) * .03f, s->vy += py * cap * .10f * w2 + (-.0007f + .0016f * sinf(flow * 4.3f + n * 1.7f) - s->vy) * .03f;
                s->x += s->vx * dt * 1.4f, s->y += s->vy * dt * 1.4f, s->off += dt;
                if (s->x > ax + .05f || s->x < -.05f || s->y < -.05f || s->y > 1.05f || s->off > 420)
                    s->off = 0, s->grown = 0;
            }
        }
    float sx = ax * .80f, sy = .60f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float X = (i + .5f) * CW / PH, Y = (j + .5f) * CH / PH, g = grain[k], r = hypotf(X - sx, Y - sy), glow = expf(-r * 2.3f), disc = step3(.090f, .080f, r), near = pointer_glow(X * PH, Y * PH, 6);
            float t = sat(Y / .75f);
            Ink p = inked(.27f + .60f * t * t + glow * .50f, .28f + .32f * t * t + glow * .30f, .52f - .20f * t * t + glow * .02f, .32f + .30f * t * t + glow * .34f);
            for (int q = 0; q < 9; q++) { // out-of-focus lights
                float b = hypotf(X - ax * rand1(q + 60), Y - .30f - .55f * rand1(q + 80)) / (.030f + .045f * rand1(q + 90)), l = step3(1.05f, .92f, b) * (.10f + .10f * b * b);
                p.r += l * 1.1f, p.g += l * .85f, p.b += l * .35f, p.d += l * .8f;
            }
            p.r = mixf(p.r, 1, disc), p.g = mixf(p.g, .80f, disc), p.b = mixf(p.b, .46f, disc), p.d = mixf(p.d, 1, disc);
            for (int q = 0; q < 3; q++) {
                float gx1 = X * (30 + 14 * q) + q * 9, id = floorf(gx1), lean = (rand1((uint32_t)id + q * 70) - .5f), h1 = .74f + .075f * q - .10f * rand1((uint32_t)id + q * 50) + fabsf(gx1 - id - .5f - lean * .5f) * .10f;
                if (Y > h1) {
                    float l = .46f - .09f * q + .30f * expf(-(Y - h1) * 24) * (.3f + glow);
                    p = inked(l * (.60f + glow * .7f), l * 1.0f, l * .32f, .15f + l), p.ch = g > .35f ? (lean > 0 ? '/' : '\\') : '|';
                }
            }
            for (int h = 0; h < 3; h++) { // stems and bare crowns
                float cy = cys[h], x0 = plant0[h][0] * ax - .02f + .04f * h * .5f, u = sat((1.02f - Y) / (1.02f - cy)), sxm = mixf(x0, cxs[h], u * u * (3 - 2 * u)), w = .0052f + .02f * plant0[h][2];
                if (Y > cy && fabsf(X - sxm) < w) {
                    float l = .36f + .4f * sat(.5f + (X - sxm) / w * .5f) + near * .2f;
                    p = inked(l * .66f, l * .86f, l * .34f, .2f + l), p.ch = '|';
                }
                float c1 = hypotf(X - cxs[h], Y - cy) / (plant0[h][2] * .17f);
                if (c1 < 1)
                    p = inked(.62f - .2f * c1, .52f - .2f * c1, .30f, .8f), p.ch = g > .5f ? 'o' : ':';
                float fluff = hypotf(X - cxs[h], Y - cy) / plant0[h][2];
                if (fluff < 1.08f && fluff > .17f)
                    p.r += .055f, p.g += .055f, p.b += .060f;
            }
            p.r += near * .08f, p.g += near * .08f, p.b += near * .05f;
            lay(i, j, p);
        }
    for (int q = 0; q < SEEDS; q++) {
        typeof(&seed0[0]) s = &seed0[q];
        bool fly = s->off > 0;
        float size = plant0[s->head][2], near = pointer_glow(s->x * PH, s->y * PH, 5), back = 1 - near * 0, l = .80f + .2f * rand1(q) + near * .2f;
        if (s->grown < .25f && !fly)
            continue;
        float cx = fly ? s->x - s->vx * 6 + .004f : cxs[s->head], cy = fly ? s->y + .030f : cys[s->head];
        if (fly || q % 3 == 0)
            thread(P(mixf(cx, s->x, fly ? 0 : .2f) * PH, mixf(cy, s->y, fly ? 0 : .2f) * PH), P(s->x * PH, s->y * PH), .60f * back, .58f * back, .50f * back, .35f);
        if (fly)
            put((int)floorf(cx * PH / CW), (int)floorf(cy * PH / CH), '.', .45f, .30f, .16f);
        int i = (int)floorf(s->x * PH / CW), j = (int)floorf(s->y * PH / CH);
        if (s->grown > .7f && (fly || size > .1f || q % 2)) {
            put(i - 1, j - (fly ? 1 : 0), fly ? '\\' : '-', l * .85f, l * .88f, l * .90f), put(i + 1, j - (fly ? 1 : 0), fly ? '/' : '-', l * .85f, l * .88f, l * .90f);
            if (fly)
                put(i, j - 1, '|', l * .9f, l * .92f, l * .95f);
        }
        put(i, j, '*', l, l, l);
    }
}

// ---- carousel: swipe to spin it; it coasts like the real thing.
static void carousel(bool first) {
    static const float paint[8][3] = {{1, .96f, .90f}, {.95f, .36f, .38f}, {.38f, .62f, 1}, {1, .78f, .30f}, {.62f, .92f, .60f}, {.86f, .52f, .98f}, {1, .60f, .32f}, {.50f, .92f, .94f}}, gold[] = {1.1f, .82f, .30f}, dark[] = {.34f, .20f, .14f};
    static float spin3, turn3;
    if (first)
        turn3 = .35f, spin3 = 0;
    spin3 = fmaxf(-.10f, fminf(.10f, spin3 * .975f + (mx - lx) / PH * .055f));
    if (fabsf(spin3) < .0008f)
        spin3 = 0;
    turn3 = remainderf(turn3 - spin3, tau * 3);
    alive |= spin3 != 0;
    float dip = .20f + .16f * (wake(4).y / H - .5f), ce = cosf(dip), se = sinf(dip);
    const float R = PH * .40f, ox = PW * .5f, oy = PH * .55f;
#define AT3(a, r, u) ((V3){ox + cosf(a) * (r), oy - (u) * ce + sinf(a) * (r) * se, sinf(a) * (r) * ce + (u) * se})
#define WAY(X, U, Q) ((V3){(X), -(U) * ce + (Q) * se, (Q) * ce + (U) * se})
    clear_splats();
    const float deck = -PH * .24f, roof = PH * .17f;
    for (int a = 0; a < 900; a++) { // floor, rim boards, canopy
        float t = a * tau / 900, ca = cosf(t), sa = sinf(t), id = (t - turn3) * 16 / tau;
        bool odd = ((int)floorf(id + 160) & 1);
        for (float r = .10f; r < 1.04f; r += .019f) {
            V3 p = AT3(t, r * R, deck);
            float l = .30f + .24f * (((int)(r * 9)) & 1) + .35f * expf(-hypotf(p.x - mx, p.y - my) / PH * 4);
            splat(p.x, p.y, p.z, l * .95f, l * .62f, l * .42f, .15f + l);
        }
        for (float u = 0; u < 1; u += .09f) {
            V3 p = AT3(t, R * 1.04f, deck - u * PH * .055f);
            float l = (.34f + .5f * sat(sa)) * (odd ? 1 : .8f);
            if (sa > -.1f)
                splat(p.x, p.y, p.z, l * (odd ? 1 : .95f), l * (odd ? .22f : .88f), l * (odd ? .26f : .70f), l + .1f);
        }
        for (float r = 0; r < 1; r += .013f) {
            float h = roof + PH * (.205f * powf(1 - r, .82f)), scal = 0;
            V3 p = AT3(t, r * R * 1.12f, h);
            float nz = sa * .75f + .3f, l = .40f + .55f * sat(nz) + .25f * expf(-hypotf(p.x - mx, p.y - my) / PH * 4);
            (void)scal;
            splat(p.x, p.y, p.z, l * 1.0f, l * (odd ? .20f : .93f), l * (odd ? .26f : .78f), l);
        }
        float swag = PH * (.050f + .016f * fabsf(sinf(id * 3.14159f)));
        for (float u = 0; u < 1; u += .08f) {
            V3 p = AT3(t, R * 1.12f, roof - u * swag);
            float l = sa > 0 ? .85f : .30f;
            splat(p.x, p.y, p.z, l * (u > .82f ? 1 : odd ? .90f : 1), l * (u > .82f ? .8f : odd ? .24f : .90f), l * (u > .82f ? .3f : odd ? .30f : .74f), l);
        }
        for (float u = -.24f; u < .17f; u += .010f) { // mirrored drum
            V3 p = AT3(t, R * .17f, u * PH);
            float gl = .5f + .5f * sinf((t - turn3) * 8), l = .35f + .5f * gl;
            splat(p.x, p.y, p.z, l * 1.0f, l * .80f, l * .46f, l);
        }
        (void)ca;
    }
    for (int q = 0; q < 48; q++) { // chasing bulbs
        float a = turn3 + q * tau / 48, on = ((q + (int)(turn3 * 14 + 100)) % 3) ? .55f : 1;
        V3 p = AT3(a, R * 1.135f, roof + 2);
        if (sinf(a) > -.25f)
            for (int z = 0; z < 2; z++)
                splat(p.x + z * 6 - 3, p.y, p.z + 12, 1, .95f * on + .1f, .60f * on, 1);
    }
    for (int q = 0; q < 8; q++) {
        float a = turn3 + q * tau / 8, bob = PH * .030f * sinf(turn3 * 4 + q * 1.9f), h = PH * .082f, side = q % 2 ? .93f : .74f;
        V3 c0 = AT3(a, R * side, deck + PH * .165f + bob), F = WAY(-sinf(a), 0, cosf(a)), U = WAY(0, 1, 0), N = WAY(cosf(a), 0, sinf(a)), pole0 = AT3(a, R * side, deck), pole1 = AT3(a, R * side, roof);
        const float *c = paint[q];
        float dim = .78f + .30f * sat(sinf(a) + .4f);
        // F points along travel: horses run the way it usually spins
#define HPT(f, u, n) add3(add3(add3(c0, F, h * (f)), U, h * (u)), N, h * (n))
#define HS3(v, s) add3((V3){0}, v, h * (s))
        limb(pole0, pole1, 3.5f, 3.5f, gold, dim);
        blob(HPT(0, 0, 0), HS3(F, .86f), HS3(U, .36f), HS3(N, .32f), c, dim);
        horn(HPT(.55f, .10f, 0), HPT(.95f, .45f, 0), HPT(.98f, .98f, 0), h * .28f, h * .17f, c, dim);
        limb(HPT(.92f, 1.02f, 0), HPT(1.42f, .76f, 0), h * .185f, h * .10f, c, dim * 1.05f);
        for (int e = 0; e < 6; e++)
            limb(HPT(.42f + .09f * e, .42f + .13f * e, 0), HPT(.20f + .08f * e, .52f + .14f * e, 0), h * .09f, h * .03f, gold, dim);
        horn(HPT(-.80f, .12f, 0), HPT(-1.25f, .22f, 0), HPT(-1.35f, -.50f, 0), h * .14f, h * .04f, gold, dim);
        limb(HPT(-.18f, .34f, 0), HPT(.22f, .34f, 0), h * .24f, h * .24f, dark, dim * 1.5f);
        for (int e = -1; e <= 1; e += 2) {
            horn(HPT(.52f, -.15f, e * .18f), HPT(.95f + .08f * e, -.38f, e * .18f), HPT(.78f + .12f * e, -.90f, e * .18f), h * .12f, h * .06f, c, dim);
            horn(HPT(-.60f, -.12f, e * .18f), HPT(-.62f + .10f * e, -.55f, e * .18f), HPT(-1.0f + .14f * e, -.92f, e * .18f), h * .14f, h * .06f, c, dim);
            limb(HPT(.90f, 1.14f, e * .09f), HPT(.86f, 1.34f, e * .10f), h * .06f, 1.5f, c, dim);
        }
#undef HPT
#undef HS3
    }
    V3 tip = AT3(0, 0, roof + PH * .205f);
    limb((V3){tip.x, tip.y, 400}, (V3){tip.x, tip.y - PH * .05f, 400}, 4, 3, gold, 1.1f);
    for (int a = 0; a < 26; a++)
        for (int b = -3; b <= 3; b++)
            splat(tip.x + a * 2.6f, tip.y - PH * .047f + b * 4 * (1 - a / 26.f) + 5 * sinf(a * .3f - flow * 12), 420, 1, .25f, .30f, .95f);
#undef AT3
#undef WAY
    float fx = PW * .855f, fy = PH * .40f, FR = PH * .27f, fa = turn3 * .35f;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, X = x / PH, Y = y / PH, g = grain[k], halo0 = expf(-hypotf(x - ox, (y - PH * .45f) * 1.2f) / PH * 2.0f), near = pointer_glow(x, y, 6);
            Ink p = night_sky(x, y, k, 2.4f, 0);
            p.r += .03f + halo0 * .46f, p.g += .02f + halo0 * .25f, p.b += .05f + halo0 * .26f, p.d += .04f + halo0 * .30f;
            // big wheel in the distance
            float dx = x - fx, dy = y - fy, r = hypotf(dx, dy), a = atan2f(dy, dx) - fa, sp = fabsf(remainderf(a, tau / 12)) * r;
            if (fabsf(r - FR) < 5 || fabsf(r - FR * .90f) < 3.5f)
                p = inked(.44f, .24f, .46f, .5f), p.ch = along(dx, dy);
            else if (sp < 3.5f && r < FR)
                p = inked(.42f, .32f, .58f, .5f), p.ch = slope_glyph(dx, dy);
            if (fabsf(r - FR) < 11 && sp < 11)
                p = inked(1, .55f + .4f * (((int)roundf(a / (tau / 12)) & 1)), .35f, 1), p.ch = 'O';
            if (y > fy && fabsf(fabsf(dx) - (y - fy) * .32f) < 4 && Y < .80f)
                p = inked(.24f, .19f, .32f, .4f), p.ch = dx > 0 ? '\\' : '/';
            // tents and strings of lights
            float tx = remainderf(X - .05f, .24f), th = .735f + fabsf(tx) * .42f;
            if (Y > th && fabsf(tx) < .105f && (X < .50f || X > PW / (float)PH - .42f)) {
                bool strip = ((int)floorf((tx + 1) / .026f) & 1);
                p = Y > .782f ? inked(.16f, .10f, .16f, .3f) : inked(strip ? .46f : .42f, strip ? .12f : .38f, strip ? .18f : .36f, .5f);
            }
            float wire = .15f + .055f * sq(sinf(X * 3.6f));
            if (fabsf(Y - wire) < .0062f)
                p = i % 6 ? inked(.16f, .13f, .18f, .2f) : inked(i % 12 ? 1 : .45f, .72f, i % 12 ? .35f : 1, 1), p.ch = i % 6 ? '-' : 'o';
            if (Y > .835f) {
                float pool = expf(-sq((x - ox) / (PH * .55f)) - sq((Y - .87f) / .07f)), l = .10f + .34f * pool;
                p = inked(l * 1.1f, l * .80f, l * .72f, .13f + l), p.ch = g > .86f ? '.' : 0;
            }
            if (covered(k))
                p = splatted(k);
            else
                p.r += near * .10f, p.g += near * .08f, p.b += near * .08f;
            lay(i, j, p);
        }
}

// ---- koi: a pond you can touch. Fish come to the ripples.
#define KF 6
#define KC 26
static Point carp[KF][KC];
static float carpa[KF], carpv[KF], carpt[KF];
static void koi(bool first) {
    static const float skin[KF][2][3] = {{{1, .95f, .88f}, {1, .30f, .10f}}, {{1, .62f, .14f}, {1, .84f, .40f}}, {{.98f, .94f, .90f}, {.13f, .13f, .18f}}, {{1, .40f, .14f}, {.98f, .92f, .84f}}, {{.92f, .92f, .96f}, {.95f, .22f, .14f}}, {{1, .78f, .28f}, {.92f, .52f, .12f}}};
    float *h = field[6], *v = field[7], px = mx - lx, py = my - ly, sp = hypotf(px, py), loud = 0;
    if (first)
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float x = i * CW / 46.f, y = j * CH / 46.f, best = 9, who = 0;
                for (int b = -1; b <= 1; b++) // cobbles: distance to the nearest scattered centre
                    for (int a = -1; a <= 1; a++) {
                        int ci = (int)floorf(x) + a, cj = (int)floorf(y) + b;
                        float d = hypotf(ci + .15f + .7f * lattice(ci + 50, cj + 50) - x, cj + .15f + .7f * lattice(ci + 90, cj + 20) - y);
                        if (d < best)
                            best = d, who = lattice(ci + 11, cj + 77);
                    }
                field[5][k] = (1 - sat(best * 1.25f)) * (.45f + .55f * who);
                h[k] = v[k] = 0;
            }
    if (sp > 1 || first)
        for (int j = MAX(1, (int)((my - 90) / CH)); j < MIN(GH - 1, (int)((my + 90) / CH)); j++)
            for (int i = MAX(1, (int)((mx - 90) / CW)); i < MIN(GW - 1, (int)((mx + 90) / CW)); i++)
                v[j * GW + i] -= expf(-(sq((i + .5f) * CW - mx) + sq((j + .5f) * CH - my)) / 700) * (first ? 1.6f : fminf(sp, 60) * .016f);
    for (int pass = first ? 34 : 2; pass-- > 0;) {
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++) {
                float a = h[k - (i > 0)] + h[k + (i < GW - 1)] - 2 * h[k], b = h[k - (j > 0) * GW] + h[k + (j < GH - 1) * GW] - 2 * h[k];
                v[k] = (v[k] + .40f * a + .136f * b) * .980f;
            }
        for (int k = 0; k < GW * GH; k++)
            h[k] = (h[k] + v[k]) * .986f;
    }
    for (int k = 0; k < GW * GH; k += 3)
        loud = fmaxf(loud, fabsf(h[k]) + fabsf(v[k]));
    if (loud < .035f && !first)
        memset(h, 0, (size_t)GW * GH * 4), memset(v, 0, (size_t)GW * GH * 4);
    else
        alive = true;
    clear_splats();
    for (int f = 0; f < KF; f++) {
        float L = PH * (.29f - .024f * f), gap = L / (KC - 1), at = f * tau / KF + flow * .7f;
        if (first) {
            carpa[f] = at + 2.0f, carpv[f] = 0, carpt[f] = f;
            carp[f][0] = P(mx + cosf(at) * PH * .25f * (1 + .25f * (f & 1)), my + sinf(at) * PH * .22f);
            for (int k = 1; k < KC; k++)
                carp[f][k] = P(carp[f][k - 1].x - cosf(carpa[f] + k * .035f) * gap, carp[f][k - 1].y - sinf(carpa[f] + k * .035f) * gap);
        }
        Point goal = P(mx + cosf(at) * PH * (.16f + .03f * f), my + sinf(at) * PH * (.13f + .025f * f));
        alive |= chase(&carp[f][0], &carpa[f], &carpv[f], goal, PH * .055f, PH * (.0125f + .002f * (f & 1)), PH * .045f, .30f * sinf(carpt[f] * .5f));
        carpt[f] += carpv[f] / PH * 34;
        if (carpv[f] > 0)
            follow(carp[f], KC, gap);
        float beat = .3f + sat(carpv[f] / (PH * .008f));
        for (int q = 0; q <= 240; q++) {
            float t = q / 240.f, u = t * (KC - 1.001f);
            int n = u, k0 = MAX(0, n - 1), k1 = MIN(KC - 1, n + 2);
            u -= n;
            float tx = carp[f][k0].x - carp[f][k1].x, ty = carp[f][k0].y - carp[f][k1].y, l = 1 / fmaxf(hypotf(tx, ty), 1e-3f), wag = L * .055f * t * t * sinf(carpt[f] - t * 4.2f) * beat;
            tx *= l, ty *= l;
            float x = mixf(carp[f][n].x, carp[f][n + 1].x, u) - ty * wag, y = mixf(carp[f][n].y, carp[f][n + 1].y, u) + tx * wag, r = L * .098f * powf(sat(t * 9 + .06f), .5f) * powf(1 - sat(t * 1.10f - .10f), .62f) + 2.5f, z = -f * 60;
            if (t < .84f)
                for (int s = -11; s <= 11; s++) {
                    float o = s / 11.f, up = sqrtf(1 - o * o * .98f), spot = noise(t * 5.5f + f * 13, o * 1.3f + f * 7 + 3), pick = step3(.50f, .56f, spot), sc = .84f + .20f * (((int)(t * 46) + (s + 40) / 3) & 1);
                    const float *a = skin[f][0], *b = skin[f][1];
                    float lit = (.42f + .60f * up) * sc + .28f * pointer_glow(x, y, 5), e = expf(-sq((t - .085f) * 60) - sq((fabsf(o) - .72f) * 6));
                    splat(x - ty * o * r, y + tx * o * r, z + up * r, mixf(a[0], b[0], pick) * lit * (1 - e), mixf(a[1], b[1], pick) * lit * (1 - e), mixf(a[2], b[2], pick) * lit * (1 - e), lit * .95f * (1 - e));
                }
            bool fan = t > .80f;
            float reach = fan ? L * (.02f + .62f * (t - .80f)) : t > .20f && t < .30f ? L * .155f * (1 - (t - .20f) * 6) : t > .56f && t < .62f ? L * .075f : 0;
            if (reach > 0) // tail and side fins, half transparent
                for (int side = -1; side <= 1; side += 2)
                    for (int s = 0; s < 22; s++) {
                        float o = s / 21.f, back = fan ? L * .10f * o * o : L * .10f * o, w = (fan ? 0 : r * .8f) + o * reach, fold = fan ? 1 : .82f + .18f * sinf(carpt[f] * .7f + side);
                        float l1 = (.50f + .28f * ((s + q) & 1)) * (1 - .35f * o);
                        splat(x - ty * side * w * fold - tx * back, y + tx * side * w * fold - ty * back, z - 20, l1 * skin[f][0][0], l1 * skin[f][0][1] * .92f, l1 * skin[f][0][2] * .88f, l1 * .9f);
                    }
        }
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float gx1 = h[k + (i < GW - 1)] - h[k - (i > 0)], gy1 = h[k + (j < GH - 1) * GW] - h[k - (j > 0) * GW], x = (i + .5f) * CW, y = (j + .5f) * CH, X = x / PH, Y = y / PH, near = pointer_glow(x, y, 4);
            // refraction: look a little to the side where the surface slopes
            int ri = MAX(0, MIN(GW - 1, i + (int)roundf(gx1 * 7))), rj = MAX(0, MIN(GH - 1, j + (int)roundf(gy1 * 4))), rk = rj * GW + ri;
            float peb = field[5][rk], deep = .62f + .38f * noise(X * 2.2f + 4, Y * 2.2f + 9), web = fabsf(sinf(X * 17 + 2.4f * noise(X * 6 + flow * .5f, Y * 6) * 3) + sinf(Y * 19 + 2.6f * noise(X * 5, Y * 5 + 30 - flow * .5f) * 3)), ca = expf(-web * 4.2f) * .30f;
            float l = (.24f + .42f * peb) * deep + ca * deep;
            Ink p = inked(l * .42f, l * .98f + .035f, l * .95f + .060f, .10f + l * .95f);
            // shadows on the bottom, then the fish
            int sk = MIN(GH - 1, rj + 3) * GW + MIN(GW - 1, ri + 3);
            if (covered(sk))
                p.r *= .45f, p.g *= .45f, p.b *= .5f, p.d *= .7f;
            if (covered(rk))
                p = splatted(rk), p.g += .02f, p.b += .03f;
            float shine = sat((-gx1 * .62f - gy1 * .78f) * 1.5f - .05f), dark = sat((gx1 * .62f + gy1 * .78f) * .9f);
            p.r = p.r * (1 - dark * .5f) + shine * .75f + near * .03f, p.g = p.g * (1 - dark * .45f) + shine * .92f + near * .05f, p.b = p.b * (1 - dark * .4f) + shine * .95f + near * .05f, p.d += shine * .7f;
            if (shine > .30f)
                p.ch = along(gx1 / 14, gy1 / 24);
            for (int q = 0; q < 11; q++) { // lily pads ride the waves
                float a0 = rand1(q + 5) * tau, cx = PW * (.5f + (.40f + .11f * rand1(q + 9)) * cosf(q * .62f + .3f)), cy = PH * (.5f + (.42f + .10f * rand1(q + 19)) * sinf(q * .62f + .3f)), R0 = PH * (.052f + .045f * rand1(q + 29)), dx = x - cx - gx1 * 9, dy = (y - cy - gy1 * 9) * 1.04f, r = hypotf(dx, dy) / R0, a = remainderf(atan2f(dy, dx) - a0, tau);
                if (r > 1.0f || (fabsf(a) < .24f && r > .08f))
                    continue;
                float vein = fabsf(remainderf(a, tau / 11)) * r * 11, l1 = (.42f + .22f * (1 - r) + .10f * noise(dx * .05f + 9, dy * .05f + 9)) * (r > .92f ? 1.35f : 1) + near * .15f + shine * .2f;
                p = inked(l1 * .42f, l1 * 1.0f, l1 * .40f, l1 + .05f), p.ch = vein < .55f ? slope_glyph(dx, dy) : r > .92f ? 'o' : 0;
                if (q % 4 == 1) { // lotus
                    float pr = r * 1.55f, pet = .62f + .34f * fabsf(cosf(a * 4)), pet2 = .38f + .2f * fabsf(sinf(a * 4));
                    if (pr < pet) {
                        float b1 = .72f + .30f * (1 - pr / pet);
                        p = pr < .14f ? inked(1, .82f, .28f, 1) : pr < pet2 ? inked(b1, b1 * .80f, b1 * .88f, b1) : inked(b1, b1 * .50f, b1 * .70f, b1), p.ch = pr > .14f && fabsf(remainderf(a * 4, 3.14159f)) > 1.2f ? slope_glyph(dx, dy) : 0;
                    }
                }
            }
            lay(i, j, p);
        }
}
