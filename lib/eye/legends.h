// Eighth set: five scenes that live on their own clock, like the castle.
// Coordinates are "units": x to the right, y down, screen height = -1..1.
#define LG_PI 3.14159265f
static Ink *lg_buf;            // composed frame, laid out once at the end
static float lg_step;          // tests set a fixed time step; 0 = wall clock
static float lg_time, lg_rest, lg_kick, lg_px, lg_py; // eased pointer in units
static float lg_x(float i) { return ((i + .5f) * CW - PW * .5f) * 2 / PH; }
static float lg_y(float j) { return ((j + .5f) * CH - PH * .5f) * 2 / PH; }
static int lg_i(float x) { return (int)floorf((x * PH * .5f + PW * .5f) / CW); }
static int lg_j(float y) { return (int)floorf((y * PH * .5f + PH * .5f) / CH); }
static float lg_clock(bool first) {
    static int64_t before;
    int64_t t = now();
    float dt = lg_step > 0 ? lg_step : first ? 0 : fminf((t - before) * 1e-6f, .1f);
    before = t;
    alive = endless = true;           // never settles
    pace = coast > 0 ? 22000 : 36000; // about 27 frames a second when left alone
    float gx0 = (tail[0].x * PW - PW * .5f) * 2 / PH, gy0 = tail[0].y * 2 - 1, k = 1 - expf(-dt * 6);
    if (first) {
        free(lg_buf);
        if (!(lg_buf = calloc((size_t)GW * GH, sizeof *lg_buf)))
            exit(1);
        lg_time = 3, lg_rest = 0, lg_kick = 0, lg_px = gx0, lg_py = gy0;
    }
    lg_time += dt, lg_rest += dt, lg_kick *= expf(-dt * 2.6f);
    lg_px += (gx0 - lg_px) * k, lg_py += (gy0 - lg_py) * k;
    return dt;
}
// True once per flick of the pointer, or by itself after `every` seconds.
static bool lg_flick(float every, float cool) {
    if (!((energy > .5f && lg_rest > cool) || lg_rest > every))
        return false;
    lg_rest = 0, lg_kick = 1;
    return true;
}
static void lg_put(int i, int j, Ink c) {
    if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH)
        lg_buf[j * GW + i] = c;
}
static Ink lg_mix(Ink a, Ink b, float t) {
    t = sat(t);
    return (Ink){mixf(a.r, b.r, t), mixf(a.g, b.g, t), mixf(a.b, b.b, t), mixf(a.d, b.d, t), t > .5f ? b.ch : a.ch};
}
static Ink lg_lit(Ink a, float l) { return (Ink){a.r * l, a.g * l, a.b * l, a.d * (.55f + .45f * fminf(l, 1.4f)), a.ch}; }
static void lg_line(float x0, float y0, float x1, float y1, Ink c, float cover) {
    float dx = x1 - x0, dy = y1 - y0;
    if (!(fabsf(dx) + fabsf(dy) < 40))
        return;
    int n = 1 + (int)(fmaxf(fabsf(dx) * PH / CW, fabsf(dy) * PH / CH) * .6f);
    if (!c.ch)
        c.ch = slope_glyph(dx, dy);
    for (int s = 0; s <= n; s++) {
        int i = lg_i(x0 + dx * s / n), j = lg_j(y0 + dy * s / n);
        if ((unsigned)i < (unsigned)GW && (unsigned)j < (unsigned)GH) {
            Ink *p = &lg_buf[j * GW + i];
            char ch = c.ch;
            *p = lg_mix(*p, c, cover), p->ch = ch;
        }
    }
}
// Over-bright cells roll off towards (1, g, b) so light keeps its hue.
static void lg_show(float g, float b) {
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            Ink z = lg_buf[j * GW + i];
            float top = fmaxf(z.r, fmaxf(z.g, z.b));
            if (top > 1) {
                float w = sat((top - 1) * .5f);
                z.r = mixf(z.r / top, 1, w), z.g = mixf(z.g / top, g, w), z.b = mixf(z.b / top, b, w);
            }
            lay(i, j, z);
        }
}

// ---- shrine: a cursed shrine on a sea of bones. Cuts are done to the picture
// itself: every cell undoes the open cuts before it looks up what it shows.
#define SH_CUTS 8
#define SH_LAKE .70f
static struct {
    float x, y, dx, dy, age, amp;
} sh_cut[SH_CUTS];
static int sh_next, sh_w, sh_m;
static Ink *sh_art, *sh_bone;
static const Ink SH_NONE = {0, 0, 0, -1, 0};
static Ink sh_roof(float x, float y, float ridge, float top, float eave, float wide, float lift, int ribs) {
    float u = fabsf(x), t = sat((u - ridge) / (wide - ridge));
    float hi = top + (eave - lift - top) * powf(t, .55f), lo = eave - lift * powf(u / wide, 4);
    if (u > wide + .015f)
        return SH_NONE;
    if (y > hi - .035f && y < hi + .004f && t < .97f)
        return (Ink){.74f, .30f, .13f, .7f, t > .02f ? (x < 0 ? '/' : '\\') : '='};
    if (y >= lo - .012f && y < lo + .028f)
        return (Ink){.95f, .47f, .14f, .8f, u > wide * .86f ? (x < 0 ? '\\' : '/') : '='};
    if (y >= lo + .028f && y < lo + .12f && u < wide * .94f) { // garland of small skulls
        float a = x / .105f, k = (a - floorf(a) - .5f) * .105f, drop = lo + .066f + .012f * cosf(a * tau);
        if (hypotf(k, y - drop) < .030f)
            return (Ink){.84f, .72f, .52f, .8f, fabsf(k) < .008f ? '"' : k < 0 ? '(' : ')'};
        if (fabsf(y - drop + .02f) < .016f)
            return (Ink){.44f, .15f, .09f, .4f, '~'};
        return SH_NONE;
    }
    if (y < hi || y > lo)
        return SH_NONE;
    float v = sat((y - top) / (eave - top)), r = x / (ridge + (wide - ridge) * v) * ribs, f = fabsf(r - floorf(r) - .5f) * 2;
    float c = (y - top) / .052f, course = c - floorf(c), l = .75f + .6f * v;
    Ink p = {.17f * l, .20f * l, .25f * l, .36f, 0};
    if (f > .72f)
        p = (Ink){.36f * l, .40f * l, .46f * l, .5f, fabsf(r) < 1 ? '|' : r < 0 ? '/' : '\\'};
    else if (course > .74f)
        p = (Ink){.26f * l, .25f * l, .28f * l, .42f, '_'};
    return p;
}
static Ink sh_shrine(float x, float y) {
    float u = fabsf(x);
    for (int n = 0; n < 2; n++) { // horns on both ridges
        float top = n ? -.26f : -.70f, base = n ? .40f : .13f, tall = n ? .20f : .25f, h = (top - y) / tall;
        if (h > 0 && h < 1) {
            float c = u - base - tall * .72f * sinf(h * 2.1f) * .8f, w = tall * (.17f * (1 - h) + .02f);
            if (fabsf(c) < w)
                return (Ink){.88f - .3f * c / w, .74f - .3f * c / w, .52f - .25f * c / w, .75f, h > .75f ? '^' : fmodf(h * 9, 1) < .3f ? '=' : 0};
        }
    }
    Ink p = sh_roof(x, y, .14f, -.70f, -.42f, .64f, .15f, 13);
    if (p.d >= 0)
        return p;
    p = sh_roof(x, y, .42f, -.24f, .04f, 1.06f, .20f, 21);
    if (p.d >= 0)
        return p;
    if (u < .38f && y > -.42f && y < -.23f) { // lit upper room
        float a = u / .076f, k = a - floorf(a);
        if (k < .26f)
            return (Ink){.62f, .17f, .10f, .55f, '|'};
        return (Ink){.95f, .50f, .13f, .62f, fmodf((y + 2) / .05f, 1) < .3f ? '=' : 0};
    }
    if (u < .74f && y >= .04f && y < SH_LAKE) {
        if (sq(x / .41f) + sq((y - .37f) / .28f) < 1)
            return (Ink){0, 0, 0, 1, 1}; // the maw is alive: drawn every frame
        float post = fminf(fabsf(u - .68f), fabsf(u - .47f));
        if (post < .034f)
            return (Ink){.70f - 9 * post, .17f - 2 * post, .10f, .62f, post < .012f ? '#' : '|'};
        if (fabsf(y - .13f) < .02f || fabsf(y - .60f) < .02f)
            return (Ink){.68f, .20f, .11f, .6f, '='};
        if (u > .5f) { // paper charms on a red wall
            float q = sq((u - .575f) / .036f);
            if (q < 1 && y > .22f && y < .50f)
                return (Ink){.80f, .68f, .42f, .6f, fmodf(y / .05f, 1) < .5f ? '%' : ':'};
        }
        return (Ink){.24f, .055f, .05f, .34f, 0};
    }
    return SH_NONE;
}
static Ink sh_maw(float x, float y, float open) {
    float v = (y - .37f) / .28f, e = sqrtf(fmaxf(0, 1 - sq(x / .41f))), a = x / .088f, k = fabsf(a - floorf(a) - .5f) * 2, k2 = 1 - k;
    float lip = e * open, up = -lip + (.20f + .30f * e) * (1 - k), dn = lip - (.16f + .28f * e) * (1 - k2);
    if (fabsf(v) > lip) {
        float s = .5f + .5f * sinf((fabsf(v) - lip) * 46 + x * 9);
        return (Ink){.42f + .34f * s, .07f + .08f * s, .07f + .05f * s, .45f + .3f * s, 0};
    }
    if (v < up || v > dn) {
        float l = .62f + .38f * (v < up ? 1 - k : 1 - k2);
        return (Ink){.98f * l, .86f * l, .62f * l, .55f + .35f * l, (v < up ? k : k2) > .72f ? '|' : 0};
    }
    float r = hypotf(x / .41f, v), glow = expf(-r * r * 3.2f) * (.8f + .2f * sinf(lg_time * 3.1f) + lg_kick);
    return (Ink){.12f + 1.05f * glow, .01f + .34f * glow * glow, .02f + .05f * glow, .12f + .8f * glow, 0};
}
static void sh_skull(float cx, float cy, float r, float tone0, int seed) { // baked, in units
    int j0 = lg_j(cy - r), j1 = lg_j(cy + r * 1.25f), i0 = lg_i(cx - r), i1 = lg_i(cx + r);
    float turn = (rand1(seed) - .5f) * .5f;
    for (int j = MAX(j0, 0); j <= MIN(j1, GH - 1); j++)
        for (int i = MAX(i0, -sh_m); i <= MIN(i1, GW + sh_m - 1); i++) {
            float x = (lg_x(i) - cx) / r, y = (lg_y(j) - cy) / r, w = y < .35f ? sqrtf(fmaxf(0, 1 - y * y)) : .62f - .18f * (y - .35f);
            if (fabsf(x) > w || y > 1.12f)
                continue;
            float l = (.52f + .40f * (-y) * .6f - .28f * x + .28f) * tone0, ex = fabsf(x - turn) - .40f;
            Ink p = {.90f * l, .74f * l, .52f * l, .35f + .5f * l, 0};
            if (sq(ex / .24f) + sq((y - .10f) / .25f) < 1)
                p = (Ink){.10f, .02f, .02f, .06f, ' '};
            else if (fabsf(x - turn) < .10f && y > .32f && y < .52f)
                p = (Ink){.12f, .03f, .02f, .06f, '^'};
            else if (y > .70f)
                p.ch = 'H', p.r *= .9f;
            else if (fabsf(x) > w - .16f)
                p.r *= .55f, p.g *= .5f, p.b *= .5f, p.ch = x < 0 ? '(' : ')';
            sh_bone[j * sh_w + i + sh_m] = p;
        }
}
static void sh_bake(void) {
    sh_m = GW / 7 + 2, sh_w = GW + 2 * sh_m;
    free(sh_art), free(sh_bone);
    sh_art = malloc((size_t)sh_w * GH * sizeof *sh_art), sh_bone = malloc((size_t)sh_w * GH * sizeof *sh_bone);
    if (!sh_art || !sh_bone)
        exit(1);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < sh_w; i++) {
            sh_art[j * sh_w + i] = sh_shrine(lg_x(i - sh_m), lg_y(j));
            sh_bone[j * sh_w + i] = SH_NONE;
        }
    float side = PW / (float)PH;
    for (int n = 0; n < 120; n++) { // back to front, heaped up towards the edges
        float f = n / 119.f, x = (rand1(n + 11) * 2 - 1) * (side + .3f), bank = sat((fabsf(x) - .55f) / 1.2f);
        float y = mixf(.78f - .52f * bank, .90f, f) + .05f * rand1(n + 77);
        if (y < SH_LAKE + .02f && fabsf(x) < .95f)
            continue;
        if (fabsf(x) < .30f + .5f * (1 - f) && f < .9f) // keep the blood lake open
            continue;
        sh_skull(x, y, .070f + .110f * f * (.6f + .6f * rand1(n + 501)), .42f + .62f * f, n);
    }
}
static Ink sh_look(const Ink *art, float x, float y) {
    int i = lg_i(x) + sh_m, j = lg_j(y);
    return (unsigned)i < (unsigned)sh_w && (unsigned)j < (unsigned)GH ? art[j * sh_w + i] : SH_NONE;
}
static Ink sh_scene(float x, float y, float open) {
    float lx0 = lg_px * .045f, ly0 = lg_py * .02f;
    Ink p = sh_look(sh_bone, x + lx0 * 2.4f, y + ly0 * 2.4f);
    if (p.d >= 0)
        return p;
    bool wet = y > SH_LAKE;
    float dim = 1, wy = y;
    if (wet) {
        float d = y - SH_LAKE, rip = sinf(d * 95 - lg_time * 2.2f + sinf(x * 5 + lg_time) * 1.6f);
        wy = SH_LAKE - d * 2.1f, x += rip * (.008f + .05f * d), dim = .52f - .5f * d + .10f * rip;
    }
    p = sh_look(sh_art, x + lx0, wy + ly0);
    if (p.ch == 1)
        p = sh_maw(x + lx0, wy + ly0, open);
    if (p.d < 0) { // a black domain with a red halo and faint slashes in the air
        float r = hypotf(x + lx0 * .5f, wy + .18f), a = atan2f(wy + .18f, x), ray = noise(a * 9 + 40, r * 1.5f - lg_time * .22f);
        float halo = expf(-sq((r - .86f) * 3.4f)) * .8f + expf(-r * 1.6f) * .55f, s = noise((x + wy * .8f) * 16, (x - wy) * .9f + lg_time * .10f);
        float v = halo * (.45f + .9f * ray) * (1 + .6f * lg_kick);
        p = (Ink){.055f + .72f * v, .016f + .085f * v, .030f + .055f * v, .07f + .55f * v, 0};
        if (s > .80f)
            p.r += (s - .80f) * 1.5f, p.g += (s - .8f) * .3f, p.ch = '/';
    }
    if (wet) {
        p = lg_lit(p, sat(dim) * 1.15f);
        p.r = p.r * .9f + .15f, p.g *= .45f, p.b *= .5f, p.d = fmaxf(p.d, .26f), p.ch = dim > .53f ? '~' : p.ch == 1 ? 0 : p.ch;
    }
    return p;
}
static void sh_slash(float x, float y, float dx, float dy, float wait, float amp) {
    float l = hypotf(dx, dy);
    if (l < 1e-4f)
        return;
    int n = sh_next++ % SH_CUTS;
    sh_cut[n].x = x, sh_cut[n].y = y, sh_cut[n].dx = dx / l, sh_cut[n].dy = dy / l, sh_cut[n].age = -wait, sh_cut[n].amp = amp;
}
static void shrine(bool first) {
    float dt = lg_clock(first);
    if (first) {
        sh_bake();
        for (int n = 0; n < SH_CUTS; n++)
            sh_cut[n].age = 99;
    }
    for (int n = 0; n < SH_CUTS; n++)
        sh_cut[n].age += dt;
    bool mine = energy > .5f;
    if (lg_flick(5.5f, .35f)) {
        float side = PW / (float)PH;
        if (mine) // along the stroke of the pointer
            sh_slash(lg_px, lg_py, (tail[0].x - tail[5].x) * side, tail[0].y - tail[5].y, 0, .085f);
        else
            for (int n = 0; n < 4; n++) {
                float a = rand1(lg_time * 91 + n * 7) * LG_PI, q = rand1(lg_time * 53 + n * 13) - .5f;
                sh_slash(q * 1.1f, q * .7f, cosf(a), sinf(a), n * .13f, .055f);
            }
    }
    struct {
        float s, gap, hot, reach;
    } st[SH_CUTS];
    for (int n = 0; n < SH_CUTS; n++) {
        float a = sh_cut[n].age, go = 1 - powf(1 - sat((a - .10f) / .28f), 3), back = step3(1.1f, 1.9f, a);
        st[n].s = a > 1.9f || a < 0 ? 0 : sh_cut[n].amp * go * (1 - back), st[n].gap = st[n].s * .32f;
        st[n].hot = a < 0 || a > 1.9f ? 0 : expf(-a * 2.0f) + .25f * (1 - back), st[n].reach = a < 0 ? -9 : a * 40 - 2.4f;
    }
    float open = .62f + .10f * sinf(lg_time * 1.3f) + .28f * lg_kick;
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), y = lg_y(j), hot = 0;
            bool rift = false;
            char edge = 0;
            for (int m = 0; m < SH_CUTS && !rift; m++) { // newest cut first
                int n = ((sh_next - 1 - m) % SH_CUTS + SH_CUTS) % SH_CUTS;
                if (st[n].hot <= 0)
                    continue;
                float rx = x - sh_cut[n].x, ry = y - sh_cut[n].y, dx = sh_cut[n].dx, dy = sh_cut[n].dy;
                float off = ry * dx - rx * dy, run = rx * dx + ry * dy, sg = off < 0 ? -1 : 1, d = fabsf(off) - st[n].gap;
                if (run > st[n].reach)
                    continue;
                hot += st[n].hot * expf(-fmaxf(d, 0) * 24);
                if (d < .012f)
                    rift = true, edge = slope_glyph(dx, dy);
                x -= sg * (st[n].s * dx - st[n].gap * -dy), y -= sg * (st[n].s * dy + st[n].gap * dx);
            }
            Ink p;
            if (rift) {
                float w = sat(hot * .8f);
                p = (Ink){.35f + .75f * w, .03f + .62f * w * w, .03f + .40f * w * w, .3f + .6f * w, edge};
            } else {
                p = sh_scene(x, y, open);
                float lamp0 = expf(-(sq(x - lg_px) + sq(y - lg_py)) * 7);
                p.r = p.r * (1 + .9f * lamp0 + .8f * hot) + .10f * lamp0 + .30f * hot, p.g = p.g * (1 + .7f * lamp0 + .35f * hot) + .03f * lamp0;
                p.b *= 1 + .35f * lamp0, p.d += .14f * lamp0 + .3f * hot;
            }
            lg_buf[j * GW + i] = p;
        }
    for (int n = 0; n < 90; n++) { // ash and embers rise out of the lake
        float a = rand1(n + 31), b = rand1(n + 417), f = b - lg_time * (.035f + .06f * a);
        f -= floorf(f);
        float x = (rand1(n + 903) * 2 - 1) * PW / PH + .07f * sinf(lg_time * (.5f + a) + n), l = (.35f + .65f * a) * sat(f * 5);
        lg_put(lg_i(x), lg_j(f * 2 - 1), (Ink){1.0f * l, .36f * l, .11f * l, .3f, a > .85f ? '*' : a > .5f ? '\'' : '.'});
    }
    lg_show(.72f, .42f);
}

// ---- titan: a skinless giant looks over the wall. The face is a baked height
// map; turning it is parallax along that height. Eyes, jaw and steam are live.
#define TI_W 300
#define TI_H 360
typedef struct {
    float z, nx, ny, r, g, b;
    char ch;
} TiSkin;
static TiSkin *ti_skin;
static float *ti_den, *ti_tmp;
static float ti_jaw;
static float ti_bump(float x, float y, float a, float b) { return expf(-sq(x / a) - sq(y / b)); }
static float ti_height(float u, float v) {
    float a = fabsf(u), R = v < 0 ? .70f * powf(fmaxf(0, 1 - sq(v / .84f)), .36f) : .70f * (1 - .26f * step3(.10f, .95f, v)) * sqrtf(fmaxf(0, 1 - powf(v / 1.12f, 6)));
    if (a >= R)
        return -.2f;
    float z = .58f * powf(1 - sq(a / R), .42f);
    z += .15f * expf(-sq((v + .23f - .22f * a) / .070f)) * sat((.62f - a) * 6);
    z -= .40f * ti_bump(a - .29f, v + .05f, .165f, .125f);
    z += .15f * expf(-sq(u / .075f)) * step3(-.20f, .12f, v) * step3(.30f, .20f, v);
    z -= .20f * ti_bump(a - .055f, v - .25f, .034f, .045f);
    z += .17f * ti_bump(a - .47f, v - .14f, .15f, .075f);
    z -= .20f * ti_bump(a - .53f, v - .42f, .10f, .20f);
    z += .07f * ti_bump(u, v - .98f, .20f, .10f);
    return z;
}
// Which muscle a point belongs to, as a coordinate that runs across its fibres.
static float ti_fibre(float u, float v) {
    float a = fabsf(u), eye0 = hypotf((a - .29f) * .82f, v + .06f), mouth = hypotf(a * .62f, (v - .60f) * 1.25f);
    if (eye0 < .235f)
        return eye0;
    if (mouth < .40f)
        return mouth;
    if (v < -.18f)
        return a * (1 + .35f * (v + .18f)) * .9f;
    return a * .86f - v * .42f;
}
static void ti_bake(void) {
    free(ti_skin);
    if (!(ti_skin = malloc(TI_W * TI_H * sizeof *ti_skin)))
        exit(1);
    for (int j = 0; j < TI_H; j++)
        for (int i = 0; i < TI_W; i++) {
            float u = (i / (TI_W - 1.f) * 2 - 1) * .9f, v = (j / (TI_H - 1.f) * 2 - 1) * 1.2f, e = .006f;
            TiSkin *s = &ti_skin[j * TI_W + i];
            s->z = ti_height(u, v);
            s->nx = (ti_height(u - e, v) - ti_height(u + e, v)) / (2 * e), s->ny = (ti_height(u, v - e) - ti_height(u, v + e)) / (2 * e);
            float q = ti_fibre(u, v), n = noise(u * 5 + 30, v * 4 + 30), w = .5f + .5f * sinf(q * 100 + n * 5.5f), k = powf(w, 1.5f);
            s->r = mixf(.40f, 1.12f, k), s->g = mixf(.060f, .36f, k), s->b = mixf(.050f, .22f, k);
            float sinew = step3(.60f, .74f, noise(u * 5 + 80, v * 3 + 12)) * k;
            s->r = mixf(s->r, 1.0f, sinew * .7f), s->g = mixf(s->g, .66f, sinew * .7f), s->b = mixf(s->b, .46f, sinew * .7f);
            float gx0 = ti_fibre(u + e, v) - ti_fibre(u - e, v), gy0 = ti_fibre(u, v + e) - ti_fibre(u, v - e);
            s->ch = along(gx0, gy0);
        }
}
static const TiSkin *ti_at(float u, float v) {
    int i = (int)((u / .9f * .5f + .5f) * (TI_W - 1) + .5f), j = (int)((v / 1.2f * .5f + .5f) * (TI_H - 1) + .5f);
    return (unsigned)i < TI_W && (unsigned)j < TI_H ? &ti_skin[j * TI_W + i] : NULL;
}
static void titan(bool first) {
    float dt = lg_clock(first), side = PW / (float)PH;
    if (first) {
        ti_bake();
        free(ti_den), free(ti_tmp);
        ti_den = calloc((size_t)GW * GH, 4), ti_tmp = calloc((size_t)GW * GH, 4);
        if (!ti_den || !ti_tmp)
            exit(1);
        ti_jaw = 0;
    }
    lg_flick(9, .8f);
    float gape = fmaxf(.075f * lg_kick * 1.6f, .030f * sat(sinf(lg_time * .55f) * 2 - 1));
    ti_jaw += (gape - ti_jaw) * (1 - expf(-dt * 7));
    const float sc = .97f, breath = .012f * sinf(lg_time * .9f), WALL = .53f + .012f * lg_kick * sinf(lg_time * 40);
    float fx = lg_px * .13f, fy = -.20f + lg_py * .04f + breath, yaw = sat(lg_px / side * .5f + .5f) * .84f - .42f, pitch = lg_py * .20f + .05f;
    float flash = lg_kick > .55f ? (sinf(lg_time * 61) > -.3f ? lg_kick : .25f) : 0, sy = sinf(yaw), cy = cosf(yaw);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float x = lg_x(i), y = lg_y(j), u = (x - fx) / sc, v = (y - fy) / sc, heat = 0, gaze = 1;
            Ink p;
            bool on = false;
            if (y < WALL && fabsf(u) < 1.2f) {
                float a = u, b = v, z = .3f;
                const TiSkin *s = NULL;
                bool throat = false;
                for (int n = 0; n < 5; n++) {
                    float c = b;
                    if (c > .61f + ti_jaw * 2)
                        c -= ti_jaw * 2; // the lower jaw hangs
                    s = ti_at(a, c);
                    z = s ? fmaxf(s->z, 0) : 0;
                    a = (u - (z - .25f) * sy) / cy, b = v - (z - .25f) * pitch;
                }
                float c = b, aa;
                if (c > .61f + ti_jaw * 2)
                    c -= ti_jaw * 2;
                else if (c > .61f)
                    throat = true, c = .61f;
                s = ti_at(a, c), aa = fabsf(a);
                if (s && s->z > .02f) {
                    on = true;
                    float nx = s->nx + sy * 1.1f, ny = s->ny + pitch, l = 1 / sqrtf(1 + nx * nx + ny * ny);
                    float dx = lg_px - x, dy = lg_py - y, near = expf(-(dx * dx + dy * dy) * 3.2f);
                    float key = sat((-.38f * nx - .55f * ny + .62f) * l), rim = powf(1 - l, 2.2f);
                    float light = .10f + 1.45f * key * (.35f + .65f * sat((s->z + .02f) * 2.6f)) + near * (.35f + .5f * sat((nx * dx + ny * dy) * l * 1.6f + .4f)) + 1.0f * flash;
                    p = (Ink){s->r * light, s->g * light, s->b * light, .22f + .55f * light * s->r, s->ch};
                    // teeth: two bare rows in a wide grin
                    float grin = c + .10f * sq(aa / .47f) - .0f, row = grin < .615f ? 0 : 1;
                    if (throat && aa < .45f)
                        p = (Ink){.30f + .75f * lg_kick, .05f + .3f * lg_kick, .03f, .2f + .5f * lg_kick, 0}, heat = .2f;
                    else if (aa < .475f && grin > .475f && grin < .765f) {
                        float t = a / (row ? .080f : .092f), k = fabsf(t - floorf(t) - .5f) * 2, m = (row ? (.765f - grin) : (grin - .475f)) / .14f;
                        float w = (.60f + .50f * light) * (1 - .55f * powf(k, 5)) * (1 - .35f * sq(aa / .47f)) * (.62f + .38f * sat(m * 3));
                        p = (Ink){.98f * w, .86f * w, .66f * w, .3f + .55f * w, k > .80f ? '|' : fabsf(grin - .615f) < .016f ? '=' : 0};
                    }
                    if (hypotf((aa - .055f) / .034f, (c - .25f) / .042f) < 1)
                        p = (Ink){.10f, .02f, .02f, .05f, ' '}, heat = .10f;
                    // eyes: lidless, small irises that never leave the pointer
                    float s0 = a < 0 ? -1 : 1, ex = (a - s0 * .29f) / .098f, ey = (c + .055f) / .078f, er = hypotf(ex, ey);
                    if (er < 1) {
                        gaze = .15f;
                        float gx0 = lg_px - (fx + s0 * .29f * sc), gy0 = lg_py - (fy - .05f * sc), g0 = 1 / sqrtf(gx0 * gx0 + gy0 * gy0 + .10f);
                        float ir = hypotf(ex - gx0 * g0 * .46f, (ey - gy0 * g0 * .40f) * .85f), w = .95f - .5f * er * er;
                        p = (Ink){.90f * w, .74f * w, .58f * w, .7f * w, er > .86f ? (ex < 0 ? '(' : ')') : 0};
                        if (ir < .46f)
                            p = ir < .17f ? (Ink){.05f, .02f, .01f, .9f, '@'} : (Ink){1.15f, .62f + .2f * lg_kick, .10f, .95f, ir > .36f ? 'O' : '0'};
                    } else if (er < 1.7f) {
                        float w = sat((er - 1) / .7f);
                        p.r *= .30f + .7f * w, p.g *= .25f + .75f * w, p.b *= .25f + .75f * w;
                    }
                    p.r += .55f * rim, p.g += .25f * rim, p.b += .09f * rim;
                    heat += .035f + .16f * rim;
                }
            }
            if (!on) { // smouldering evening
                float n = noise(x * 1.6f - lg_time * .03f, y * 3.4f + 9) * .6f + noise(x * 4.2f - lg_time * .06f, y * 8 + 3) * .4f, h = sat(.55f + y * .75f);
                float c = step3(.38f, .74f, n);
                p = (Ink){.20f + .50f * h + .16f * c, .095f + .20f * h + .09f * c, .085f + .07f * h + .07f * c, .14f + .26f * h + .20f * c, 0};
                p.r += flash * .42f, p.g += flash * .27f, p.b += flash * .06f, p.d += flash * .2f;
            }
            if (y >= WALL) { // fifty metres of dressed stone
                float d = y - WALL, row = floorf(d / .082f), q = x + (fmodf(row, 2) ? .11f : 0), k = q / .22f - floorf(q / .22f), m = d / .082f - row;
                float t = rand1((uint32_t)(int)(floorf(q / .22f) + 400) * 71u + (int)row * 13u), l = (.42f + .30f * t) * (1.1f - .55f * d) + .5f * flash;
                float near = expf(-(sq(x - lg_px) + sq(y - lg_py)) * 5);
                l += .4f * near;
                p = (Ink){.72f * l, .56f * l, .43f * l, .26f + .32f * t, 0};
                if (m < .24f)
                    p = (Ink){.30f * l, .20f * l, .16f * l, .2f, '_'};
                else if (k < .05f)
                    p = (Ink){.30f * l, .20f * l, .16f * l, .2f, '|'};
                float crack = fabsf(noise(x * 7, y * 5) - .5f) * 9 + d * 2.6f + fminf(fabsf(fabsf(x) - .98f), .8f) * 1.1f;
                if (crack < .72f)
                    p = (Ink){.09f, .035f, .03f, .1f, ' '};
                if (d < .05f)
                    p = (Ink){.95f * l + .2f, .70f * l + .1f, .48f * l + .05f, .7f, d < .024f ? '=' : '#'};
            }
            // Fingers hooked over the edge, four to a hand.
            float hx = fabsf(x - fx * .25f), top = WALL - .20f + .02f * lg_kick;
            for (int f = 0; f < 4; f++) {
                float c = .74f + f * .150f, len = .33f - .035f * abs(f - 1), w = .068f, dx = (hx - c - .05f * sq((y - WALL) * 3)) / w;
                float y0 = top + .035f * abs(f - 1), y1 = WALL + len - .06f;
                if (y < y0 - w || y > y1 + w)
                    continue;
                float end = y < y0 ? (y0 - y) / w : y > y1 ? (y - y1) / w : 0, rr = dx * dx + end * end;
                if (rr > 1)
                    continue;
                float knuckle = expf(-sq((y - y0 - .07f) / .035f)) + expf(-sq((y - WALL - .09f) / .03f)), z = sqrtf(1 - rr);
                float l = .20f + .72f * z * (.75f - .35f * dx) + .35f * knuckle * z + .6f * flash + .4f * expf(-(sq(x - lg_px) + sq(y - lg_py)) * 5);
                float s = .5f + .5f * sinf(dx * 7.5f);
                p = (Ink){(.55f + .40f * s) * l, (.13f + .16f * s + .30f * knuckle) * l, (.09f + .09f * s + .20f * knuckle) * l, .3f + .5f * l, rr > .80f ? (dx < 0 ? '(' : ')') : knuckle > .6f ? '-' : '|'};
                heat = .10f;
            }
            lg_buf[j * GW + i] = p;
            field[1][j * GW + i] = gaze, field[0][j * GW + i] = heat * (.42f + 1.9f * lg_kick);
        }
    // Steam: one semi-Lagrangian step up the screen, stirred by noise.
    float up = dt * PH / CH * (.26f + .55f * lg_kick), keep = expf(-dt * 1.0f);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++) {
            float n = noise(i * .055f + 5, j * .10f + lg_time * .9f) - .5f, m = noise(i * .13f + 60, j * .22f + lg_time * 1.4f) - .5f;
            float x = i - (n * 3.4f + m * 2.0f) * dt * 26, y = j + up * (.8f + 1.1f * noise(i * .08f, lg_time * .5f));
            float s = (int)x < 1 || (int)y >= GH - 1 ? 0 : sample(ti_den, x, y);
            ti_tmp[j * GW + i] = fminf(s * keep + field[0][j * GW + i] * dt * 26 * (.3f + 1.4f * noise(i * .16f + 20, j * .25f - lg_time * 2)), 1.4f);
        }
    float *swap = ti_den;
    ti_den = ti_tmp, ti_tmp = swap;
    for (int k = 0; k < GW * GH; k++) {
        float a = sat(ti_den[k] * .80f) * .62f * field[1][k]; // the eyes burn through
        if (a > .02f) {
            float body = .62f + .55f * noise(k % GW * .10f, k / GW * .17f + lg_time * 1.3f);
            Ink s = {(.86f + .3f * flash) * body, (.68f + .22f * flash) * body, .56f * body, .20f + .6f * a * body, 0};
            char ch = lg_buf[k].ch;
            lg_buf[k] = lg_mix(lg_buf[k], s, a);
            lg_buf[k].ch = a < .36f ? ch : 0;
        }
    }
    // Yellow lightning, the moment it changes shape.
    if (lg_kick > .5f)
        for (int n = 0; n < 5; n++) {
            float x = (rand1(n * 7 + (int)(lg_time * 14)) * 2 - 1) * side, y = -1.05f;
            for (int s = 0; s < 14 && y < .45f; s++) {
                float r = rand1(n * 131 + s * 17 + (int)(lg_time * 14) * 3), a = x + (r - .5f) * .20f + (fx - x) * .05f, b = y + .06f + .07f * r;
                for (int w = -1; w <= 1; w++)
                    lg_line(x + w * .014f, y, a + w * .014f, b, w ? (Ink){1.0f, .70f, .16f, .8f, 0} : (Ink){1.3f, 1.12f, .60f, 1, '#'}, w ? .6f : 1);
                x = a, y = b;
            }
        }
    // Soldiers swing round it on steel cables.
    for (int n = 0; n < 6; n++) {
        float span = 1.25f + .5f * rand1(n + 5), t = lg_time / span + rand1(n + 50) * 9, f = t - floorf(t);
        int seg = (int)floorf(t);
        Point a[3];
        for (int e = 0; e < 3; e++) {
            uint32_t id = (seg + e) * 97u + n * 1013u;
            float s = (seg + e + n) & 1 ? 1 : -1;
            a[e] = P(s * (.35f + 1.05f * rand1(id)) + fx, -.72f + 1.0f * rand1(id + 1));
        }
        float e = f * f * (3 - 2 * f), sag = .30f * sinf(f * LG_PI), x = mixf(a[0].x, a[1].x, e), y = mixf(a[0].y, a[1].y, e) + sag;
        Point hook = P(a[1].x, a[1].y - .10f);
        lg_line(x, y, hook.x, hook.y, (Ink){.62f, .60f, .58f, .2f, 0}, .50f);
        for (int g = 1; g < 7; g++) { // spent gas
            float q = fmaxf(f - g * .035f, 0), w = q * q * (3 - 2 * q);
            lg_put(lg_i(mixf(a[0].x, a[1].x, w)), lg_j(mixf(a[0].y, a[1].y, w) + .30f * sinf(q * LG_PI)), (Ink){.80f - .08f * g, .78f - .08f * g, .74f - .08f * g, .3f, g < 3 ? 'o' : '.'});
        }
        int i = lg_i(x), j = lg_j(y), d = a[1].x > a[0].x ? 1 : -1;
        lg_put(i, j - 1, (Ink){.95f, .72f, .50f, .8f, 'o'});
        lg_put(i, j, (Ink){.36f, .80f, .48f, .9f, 'M'});
        lg_put(i - d, j, (Ink){.24f, .62f, .38f, .8f, d > 0 ? '<' : '>'});
        lg_put(i + d, j, (Ink){.95f, .95f, .95f, .8f, d > 0 ? '/' : '\\'});
        lg_put(i, j + 1, (Ink){.62f, .48f, .34f, .7f, '^'});
    }
    lg_show(.80f, .46f);
}
