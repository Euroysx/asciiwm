#define HORSE_SX 2
#define HORSE_SY 3
#define HORSE_SM 360
#define HORSE_VM 11000
#define HORSE_D 6.5f
#define HORSE_SE .2924f
#define HORSE_CE .9563f
#define HORSE_CL 49
#define HORSE_HN 9
#define HORSE_MANE 34
#define HORSE_LOCK 7
#define HORSE_TAIL 30
#define HORSE_HAIRS (HORSE_MANE + HORSE_LOCK + HORSE_TAIL)
#define HORSE_DUST 70
enum { HORSE_TRUNK, HORSE_NECK, HORSE_HEAD, HORSE_EARS, HORSE_LEG, HORSE_HAM = HORSE_LEG + 4, HORSE_HOOF = HORSE_HAM + 4, HORSE_TUFT = HORSE_HOOF + 4, HORSE_HAIR = HORSE_TUFT + 4 };
typedef struct {
    V3 p, n, s;
    float c[3], g, hx, hy;
} horse_Vert;
typedef struct {
    V3 c, a, b;
    float up, dn, side;
} horse_Ring;
typedef struct {
    float c[3], g, n[3], hx, hy;
    int id;
} horse_Pix;
typedef struct {
    V3 c, f, u, s;
} horse_Bone;
static struct {
    Point w, old, calm;
    V3 t;
    float a, h, v, vs, om, phase, g1, g2, still, act, wish, pb, ps, reach, roll, far, shake, leap, nose;
    float ny, ne, hp, hy, pit, zh, flex, relax, swish, clock;
    int gait, lead, lazy;
    bool parked;
    struct { Point p, from, to; float u, z, yaw, psi, load; bool up; } f[4];
    float ear[2], blade[2];
} horse_me;
static struct { Point p; float z, vx, vy, vz, t, r; } horse_my_dust[HORSE_DUST];
static struct { V3 p[HORSE_HN], q[HORSE_HN], root, dir, was; float len, tone, wave; } horse_my_hair[HORSE_HAIRS];
static horse_Bone horse_my_line[HORSE_CL], horse_my_nk[21], horse_my_hd;
static float horse_my_nr[21][3];
static horse_Vert horse_my_v[HORSE_VM];
static struct { int at, n, m, id; float k; } horse_my_part[40];
static int horse_my_vn, horse_my_pn, horse_my_w, horse_my_h, horse_my_dn, horse_my_mw, horse_my_mh;
static float horse_my_L, horse_my_F, horse_my_cx, horse_my_cy, *horse_my_z, *horse_my_mist, horse_my_sm[HORSE_SM][HORSE_SM];
static horse_Pix *horse_my_px;
static V3 horse_my_l1, horse_my_l2, horse_my_eye[2];
static const V3 horse_my_moon = {-.5200f, .4700f, .7132f}, horse_my_cam = {0, HORSE_D * HORSE_CE, HORSE_D * HORSE_SE};

static float horse_bell(float x) { return expf(-x * x); }
static float horse_arc(float a) { return atan2f(sinf(a), cosf(a)); }
static float horse_clip(float x, float a) { return fmaxf(-a, fminf(a, x)); }
static float horse_tab(const float *t, int n, float x) {
    x = sat(x) * (n - 1.001f);
    int i = x;
    x -= i;
    float a = t[MAX(0, i - 1)], b = t[i], c = t[i + 1], d = t[MIN(n - 1, i + 2)];
    return b + .5f * x * (c - a + x * (2 * a - 5 * b + 4 * c - d + x * (3 * (b - c) + d - a)));
}
static V3 horse_v(float x, float y, float z) { return (V3){x, y, z}; }
static V3 horse_cross(V3 a, V3 b) { return horse_v(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
static float horse_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 horse_unit(V3 a) { return add3(horse_v(0, 0, 0), a, 1 / sqrtf(horse_dot(a, a) + 1e-14f)); }
static V3 horse_mix(V3 a, V3 b, float t) { return horse_v(mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)); }
static V3 horse_sum(V3 a, float x, V3 b, float y) { return horse_v(a.x * x + b.x * y, a.y * x + b.y * y, a.z * x + b.z * y); }
static V3 horse_see(V3 p) {
    float d = HORSE_D - p.y * HORSE_CE - p.z * HORSE_SE, k = horse_my_F / d;
    return horse_v(horse_my_cx + p.x * k, horse_my_cy - (p.z * HORSE_CE - p.y * HORSE_SE) * k, -d);
}
static V3 horse_back(float x, float y, float d) {
    float u = (horse_my_cy - y) * d / horse_my_F, q = HORSE_D - d;
    return horse_v((x - horse_my_cx) * d / horse_my_F, q * HORSE_CE - u * HORSE_SE, q * HORSE_SE + u * HORSE_CE);
}
static float horse_room(float y) { return PW * .49f * (HORSE_D - y * HORSE_CE) / horse_my_F; }

static float horse_yaw(float s) { return horse_me.a + horse_arc(horse_me.h - horse_me.a) * step3(.72f, .22f, s); }
static Point horse_spine(float s, float *ang) {
    Point p = horse_me.w;
    float d = (s - .80f) / 8;
    for (int k = 0; k < 8; k++) {
        float q = horse_yaw(.80f + (k + .5f) * d);
        p.x += cosf(q) * d, p.y += sinf(q) * d;
    }
    if (ang)
        *ang = horse_yaw(s);
    return p;
}
static Point horse_home(int n, float *ang) {
    bool fore = n & 1;
    float th, o = (n < 2 ? -1 : 1) * (fore ? .080f : .088f) * (1 - .25f * sat(fabsf(horse_me.v)));
    Point p = horse_spine(fore ? .850f : .100f, &th);
    float ahead = sat(1 - 3 * fabsf(horse_me.v)) * (n == 0 ? -.050f : n == 2 ? .055f : n == 1 ? .065f : -.055f);
    if (ang)
        *ang = th;
    return P(p.x - sinf(th) * o + cosf(th) * ahead, p.y + cosf(th) * o + sinf(th) * ahead);
}
static void horse_carry(float z, float *ne, float *hp, float *reach) {
    float p = -(1.02f - .80f * step3(1.0f, 1.50f, z) - .10f * step3(.4f, .1f, z)), up = z - .37f * sinf(p);
    *hp = p, *ne = asinf(fmaxf(-.86f, fminf(.90f, (up - .88f) / .60f)));
    *reach = .02f + .60f * cosf(*ne) + .37f * cosf(p);
}
static void horse_aim(void) {
    float m = my / PH, y = -1.25f + 2.0f * sat((m - .16f) / .56f), k = (horse_my_cy - my) / horse_my_F;
    float z = (k * (HORSE_D - y * HORSE_CE) + y * HORSE_SE) / (HORSE_CE + k * HORSE_SE);
    horse_me.t = horse_v((mx - horse_my_cx) * (HORSE_D - y * HORSE_CE - z * HORSE_SE) / horse_my_F, y, z);
}
static Point horse_mark(float b, float s) {
    float x = horse_clip(horse_me.t.x, horse_room(horse_me.t.y) - .10f), r = horse_me.reach + .09f + .50f * fmaxf(0, horse_me.t.z - 1.36f);
    return P(x - cosf(b + s) * r, horse_me.t.y - sinf(b + s) * r);
}
static float horse_out(Point w, float b) {
    static const float q[] = {.24f, -.40f, -.84f, -1.04f};
    float out = 0;
    for (int k = 0; k < 4; k++) {
        float x = w.x + cosf(b) * q[k], y = w.y + sinf(b) * q[k];
        out += fmaxf(0, fabsf(x) - horse_room(y) + .10f) + fmaxf(0, -1.65f - y) + fmaxf(0, y - .86f);
    }
    return out;
}
static float horse_cost(float b, float s) {
    Point w = horse_mark(b, s);
    float way = separation(w, horse_me.w);
    return .36f * sat(1.6f * way - .7f) * fabsf(horse_arc(b - atan2f(w.y - horse_me.w.y, w.x - horse_me.w.x))) + 7 * horse_out(w, b) + .50f * way + .30f * fabsf(horse_arc(b - horse_me.a)) + .40f * fabsf(s) + 2.6f * sq(fmaxf(0, fabsf(sinf(b)) - .30f)) - .10f * sinf(b);
}
static Point horse_inside(Point p, float in) {
    float y = fmaxf(-1.62f, fminf(.84f, p.y)), x = horse_room(y) - in;
    return P(horse_clip(p.x, x), y);
}
static Point horse_goal(void) {
    Point g = horse_inside(horse_mark(horse_me.pb, horse_me.ps), .22f), tail0 = P(g.x - cosf(horse_me.pb) * .98f, g.y - sinf(horse_me.pb) * .98f), in = horse_inside(tail0, .08f);
    return P(g.x + in.x - tail0.x, g.y + in.y - tail0.y);
}
static void horse_puff(Point p, float push, int count) {
    for (int k = 0; k < count; k++) {
        int n = horse_my_dn = (horse_my_dn + 1) % HORSE_DUST;
        float a = rand1(n * 7 + (int)(lg_time * 977)) * tau, r = rand1(n * 13 + (int)(lg_time * 577));
        horse_my_dust[n].p = P(p.x + cosf(a) * .03f, p.y + sinf(a) * .03f), horse_my_dust[n].z = .01f;
        horse_my_dust[n].vx = -cosf(horse_me.a) * push * (.3f + .5f * r) + cosf(a) * .16f, horse_my_dust[n].vy = -sinf(horse_me.a) * push * (.3f + .5f * r) + sinf(a) * .12f;
        horse_my_dust[n].vz = .25f + .55f * r, horse_my_dust[n].t = 0, horse_my_dust[n].r = .035f + .035f * r;
    }
}

static void horse_steer(float dt, float *want, float *side, float *turn) {
    float ne, hp, best;
    horse_carry(fmaxf(.10f, fminf(1.45f, horse_me.t.z)), &ne, &hp, &horse_me.reach);
    best = horse_cost(horse_me.pb, horse_me.ps) - .16f;
    if (separation(P(horse_me.t.x, horse_me.t.y + horse_me.t.z), horse_me.old) > .03f) {
        horse_me.old = P(horse_me.t.x, horse_me.t.y + horse_me.t.z);
        for (int k = 0; k < 32; k++)
            for (int s = -2; s <= 2; s++) {
                float b = k * tau / 32, c = horse_cost(b, s * .36f);
                if (c < best)
                    best = c, horse_me.pb = b, horse_me.ps = s * .36f;
            }
    }
    Point g = horse_goal();
    float far = horse_me.far = separation(g, horse_me.w), off = horse_arc(horse_me.pb - horse_me.a);
    horse_me.parked = horse_me.parked ? far < .16f && fabsf(off) < .42f : far < .05f && fabsf(off) < .16f;
    if (horse_me.parked) {
        horse_me.still += dt;
        return;
    }
    horse_me.still = 0;
    float bear = atan2f(g.y - horse_me.w.y, g.x - horse_me.w.x), miss = horse_arc(bear - horse_me.a), carrot = fminf(.45f * far, .55f);
    Point via = horse_inside(P(g.x - cosf(horse_me.pb) * carrot, g.y - sinf(horse_me.pb) * carrot), .15f);
    float path = horse_arc(atan2f(via.y - horse_me.w.y, via.x - horse_me.w.x) - horse_me.a), err;
    if (far < .55f || (far < 1.0f && fabsf(off) < .6f && fabsf(miss) > 1.8f)) {
        float go = fminf(2.4f * far, .85f) / fmaxf(far, 1e-3f), x = (g.x - horse_me.w.x) * go, y = (g.y - horse_me.w.y) * go;
        err = off;
        *want = fmaxf(-.55f, x * cosf(horse_me.a) + y * sinf(horse_me.a)), *side = horse_clip(y * cosf(horse_me.a) - x * sinf(horse_me.a), .38f);
    } else if (fabsf(path) > 1.35f) {
        err = path;
        if (fabsf(path) > 2.4f) {
            float mid = cosf(horse_me.a) * (-.35f - horse_me.w.y) + sinf(horse_me.a) * horse_me.w.x;
            err = copysignf(3, fabsf(horse_me.om) > .7f ? horse_me.om : fabsf(off) > .5f && fabsf(off) < 2.6f ? off : mid);
        }
        float tip = horse_me.w.x + cosf(horse_me.a) * 1.0f, room = horse_room(horse_me.w.y) - .10f;
        *want = mixf(mixf(.55f, .95f, sat(far - .5f)), -.55f, sat((tip * (horse_me.w.x > 0 ? 1 : -1) - room + .25f) * 3));
    } else {
        err = path;
        *want = fminf(.25f + 2.3f * far, 3.4f) * fmaxf(.25f, cosf(fminf(1.45f, 1.1f * fabsf(err))));
    }
    float top = fminf(2.9f, 3.4f / fmaxf(.3f, fabsf(horse_me.v)));
    *turn = horse_clip(err * 3.8f, top);
}
static void horse_feet(float dt) {
    static const float walk[] = {0, .25f, .5f, .75f}, trot[] = {0, .5f, .5f, 1}, right[] = {0, .40f, .13f, .54f}, left[] = {-.37f, .04f, .5f, .90f};
    float go = fabsf(horse_me.v) + fabsf(horse_me.vs) * 1.2f + fabsf(horse_me.om) * .28f, g1 = horse_me.g1, g2 = horse_me.g2;
    float duty = mixf(mixf(.64f, .47f, g1), .30f, g2), span = mixf(mixf(.60f, .64f, g1), .66f, g2) * mixf(.55f + .45f * sat(go / .9f), 1, g1);
    float beat = go > .03f ? fminf(fmaxf(go * duty / span, .75f), 2.4f) : 0;
    horse_me.phase += beat * dt, horse_me.phase -= floorf(horse_me.phase);
    int flying = 0;
    for (int n = 0; n < 4; n++)
        flying += horse_me.f[n].up;
    for (int n = 0; n < 4; n++) {
        float off = mixf(mixf(walk[n], trot[n], g1), horse_me.lead ? right[n] : left[n], g2), pl = horse_me.phase - off, th;
        pl -= floorf(pl);
        bool fore = n & 1;
        Point home = horse_home(n, &th);
        float gap = separation(horse_me.f[n].p, home);
        if (!horse_me.f[n].up && (beat > 0 ? (pl > duty && pl < duty + .55f * (1 - duty)) || (gap > .42f && flying < 2) || (gap > .49f && flying < 3) : gap > .045f && !flying))
            horse_me.f[n].up = true, horse_me.f[n].u = 0, horse_me.f[n].from = horse_me.f[n].p, flying++;
        float lift = 0, psi = 0;
        if (horse_me.f[n].up) {
            float rate = fmaxf(beat / (1 - duty), 1.9f), left0 = (1 - horse_me.f[n].u) / rate, lead = beat > 0 ? .5f * duty / beat : 0;
            if (beat > 0) {
                float ut = pl < duty ? 1 : (pl - duty) / (1 - duty);
                rate *= fmaxf(.6f, fminf(1.6f, 1 + 4 * (ut - horse_me.f[n].u)));
            }
            float turn = horse_clip(horse_me.om * (left0 + lead * .6f), .55f), th2 = th + turn, run = horse_me.v * (left0 + lead), slip = horse_me.vs * (left0 + lead);
            Point c = P(horse_me.w.x - cosf(horse_me.a) * .35f, horse_me.w.y - sinf(horse_me.a) * .35f), arm = P(home.x - c.x, home.y - c.y);
            float ct = cosf(turn), st = sinf(turn), mid = horse_me.a + turn * .5f;
            Point to = P(c.x + arm.x * ct - arm.y * st + cosf(mid) * run - sinf(mid) * slip, c.y + arm.x * st + arm.y * ct + sinf(mid) * run + cosf(mid) * slip);
            float u = horse_me.f[n].u = fminf(1, horse_me.f[n].u + rate * dt), e = u * u * (3 - 2 * u);
            float reach = separation(to, home), most = .30f + fabsf(horse_me.v) * left0;
            if (reach > most)
                to = lerp(home, to, most / reach);
            horse_me.f[n].to = u < .12f ? to : lerp(horse_me.f[n].to, to, 1 - expf(-dt * 16 * (1 - u)));
            horse_me.f[n].p = lerp(horse_me.f[n].from, horse_me.f[n].to, e);
            float quick = beat > 0 ? sat(go / .8f) * .8f + .2f : .25f;
            lift = powf(sat(sinf(LG_PI * powf(u, .82f))), 1.15f) * quick * (fore ? mixf(mixf(.085f, .19f, g1), .27f, g2) : mixf(mixf(.065f, .13f, g1), .20f, g2));
            psi = horse_bell((u - (fore ? .36f : .30f)) / .25f) * quick * (fore ? mixf(mixf(1.05f, 1.55f, g1), 1.95f, g2) : mixf(mixf(.85f, 1.10f, g1), 1.45f, g2)) - .16f * step3(.72f, .95f, u) * quick;
            horse_me.f[n].yaw += horse_arc(th2 - horse_me.f[n].yaw) * e;
            if (u >= 1) {
                horse_me.f[n].up = false, lift = 0;
                if (horse_me.g2 > .5f || fabsf(horse_me.v) > 2.2f)
                    horse_puff(horse_me.f[n].p, .8f, 3);
            }
        } else {
            float behind = (home.x - horse_me.f[n].p.x) * cosf(th) + (home.y - horse_me.f[n].p.y) * sinf(th);
            psi = step3(.12f, .40f, behind);
        }
        if (n == horse_me.lazy)
            psi = fmaxf(psi, .72f * horse_me.relax);
        horse_me.f[n].psi += (psi - horse_me.f[n].psi) * (1 - expf(-dt * 26)), horse_me.f[n].z = lift;
        horse_me.f[n].load += ((horse_me.f[n].up ? 0 : 1) - horse_me.f[n].load) * (1 - expf(-dt * 16));
    }
}
static void horse_paw(float dt) {
    float t = horse_me.act, up = step3(.30f, .85f, t) * step3(2.05f, 1.62f, t);
    float foot = horse_see(horse_v(horse_me.w.x, horse_me.w.y, 0)).y, scale = horse_my_F * HORSE_CE / (HORSE_D - horse_me.w.y * HORSE_CE);
    float most = fmaxf(.40f, fminf(.74f, ((foot - .075f * PH) / scale - 1.70f) / .9f + .63f));
    float to = most * up * (1 + .04f * sinf(t * 9)) - .07f * step3(0, .22f, t) * step3(.42f, .25f, t) - .05f * horse_bell((t - 2.08f) / .08f);
    horse_me.pit += (to - horse_me.pit) * (1 - expf(-dt * 18));
    for (int n = 1; n < 4; n += 2) {
        float th, q = step3(.28f, .55f, t), down = step3(1.66f, 2.04f, t), beat = sinf(t * 11 + n * 1.57f);
        Point home = horse_home(n, &th);
        if (t < .28f || t > 2.06f) {
            if (horse_me.f[n].up && t > 2.06f)
                horse_puff(horse_me.f[n].p, .2f, 5);
            horse_me.f[n].up = false, horse_me.f[n].z = 0, horse_me.f[n].psi *= expf(-dt * 20), horse_me.f[n].load += (1 - horse_me.f[n].load) * dt * 10;
            continue;
        }
        if (!horse_me.f[n].up)
            horse_me.f[n].up = true, horse_me.f[n].from = horse_me.f[n].p;
        float c = cosf(horse_me.pit), s = sinf(horse_me.pit), fx = .72f + .12f * beat, fz = -.40f + .10f * cosf(t * 11 + n * 1.57f);
        Point hip = horse_spine(.16f, NULL);
        float ax = c * fx - s * fz, az = .78f + s * fx + c * fz, o = (n < 2 ? -1 : 1) * .085f;
        Point air = P(hip.x + cosf(th) * ax - sinf(th) * o, hip.y + sinf(th) * ax + cosf(th) * o);
        horse_me.f[n].p = lerp(lerp(horse_me.f[n].from, air, q), home, down);
        horse_me.f[n].z = fmaxf(0, mixf(mixf(0, az, q), 0, down)), horse_me.f[n].yaw = th;
        horse_me.f[n].psi += (mixf(1.35f + .55f * beat, 0, down) - horse_me.f[n].psi) * (1 - expf(-dt * 18));
        horse_me.f[n].load *= expf(-dt * 14);
    }
}
static void horse_move(float dt, float want, float side, float turn) {
    horse_me.v += horse_clip((want - horse_me.v) * (1 - expf(-dt * 7)), dt * (fabsf(want) < fabsf(horse_me.v) ? 6.5f : 6.0f));
    horse_me.vs += (side - horse_me.vs) * (1 - expf(-dt * 5)), horse_me.om += (turn - horse_me.om) * (1 - expf(-dt * 7));
    horse_me.a = horse_arc(horse_me.a + horse_me.om * dt);
    float arm = .36f * step3(1.6f, .5f, fabsf(horse_me.v)), vs = horse_me.vs + horse_me.om * arm;
    horse_me.w.x += (cosf(horse_me.a) * horse_me.v - sinf(horse_me.a) * vs) * dt, horse_me.w.y += (sinf(horse_me.a) * horse_me.v + cosf(horse_me.a) * vs) * dt;
    Point in = horse_inside(horse_me.w, .22f), hip = horse_spine(-.10f, NULL), hin = horse_inside(hip, .14f);
    Point nose = P(horse_me.w.x + cosf(horse_me.a + horse_me.hy) * horse_me.nose, horse_me.w.y + sinf(horse_me.a + horse_me.hy) * horse_me.nose), nin = horse_inside(nose, .05f);
    float pull = 1 - expf(-dt * 14), cap = 2.2f * dt;
    hin.x += nin.x - nose.x;
    horse_me.w.x += horse_clip((in.x - horse_me.w.x + hin.x - hip.x) * pull, cap), horse_me.w.y += horse_clip((in.y - horse_me.w.y + hin.y - hip.y) * pull, cap);
    float bend = horse_arc(horse_me.a - horse_me.h), over = fabsf(bend) - .34f;
    horse_me.h = horse_arc(horse_me.h + (sinf(bend) * fabsf(horse_me.v) / .62f + (over > 0 ? copysignf(over * 14, bend) : 0) + bend * 2.2f) * dt);
    float v = fabsf(horse_me.v);
    if (horse_me.gait == 0 ? v > 1.08f : horse_me.gait == 1 && v > 2.10f) {
        horse_me.gait++;
        if (horse_me.gait == 2)
            horse_me.lead = fabsf(horse_me.om) > .15f ? horse_me.om > 0 : cosf(horse_me.a) > 0;
    }
    if (horse_me.gait == 2 ? v < 1.75f : horse_me.gait == 1 && v < .85f)
        horse_me.gait--;
    horse_me.g1 += horse_clip((horse_me.gait > 0) - horse_me.g1, dt * 2.6f), horse_me.g2 += horse_clip((horse_me.gait > 1) - horse_me.g2, dt * 2.4f);
    if (horse_me.act >= 0) {
        horse_me.act += dt * (horse_me.act > .6f && separation(P(horse_me.t.x, horse_me.t.y), horse_me.w) > 2 ? 1.8f : 1), horse_me.still = 0;
        for (int n = 0; n < 4; n += 2)
            horse_me.f[n].up = false, horse_me.f[n].z = 0, horse_me.f[n].psi *= expf(-dt * 12);
        horse_paw(dt);
        if (horse_me.act > 2.35f)
            horse_me.act = -1;
    } else
        horse_feet(dt);
    bool calm = horse_me.parked && horse_me.act < 0;
    int shift = fmodf(lg_time, 26) < 13 ? 0 : 2;
    if (horse_me.relax < .02f)
        horse_me.lazy = shift;
    float lazy = calm && horse_me.still > 2.2f && shift == horse_me.lazy ? 1 : 0;
    horse_me.relax += horse_clip(lazy - horse_me.relax, dt * (lazy > 0 ? .9f : 4));

    float p = horse_me.phase, q = p - (horse_me.lead ? 0 : .5f), g1 = horse_me.g1, g2 = horse_me.g2, on = sat(v / .8f);
    float heave = mixf(mixf(.006f * on * cosf(2 * tau * (p - .10f)), .020f * cosf(2 * tau * (p - .48f)), g1), .034f * cosf(tau * (q - .90f)) - .02f, g2);
    float rock = mixf(mixf(.010f * on * sinf(2 * tau * p), 0, g1), .070f * cosf(tau * (q - .06f)), g2), flex = mixf(0, .02f + .22f * cosf(tau * (q - .95f)), g2);
    if (horse_me.act >= 0)
        heave = -.15f * step3(.05f, .30f, horse_me.act) * step3(2.1f, 1.8f, horse_me.act), flex = .30f * sat(horse_me.pit * 1.6f);
    else
        horse_me.pit += (rock - horse_me.pit) * (1 - expf(-dt * 24));
    horse_me.zh += (heave - .006f * horse_me.relax - horse_me.zh) * (1 - expf(-dt * 24)), horse_me.flex += (flex - horse_me.flex) * (1 - expf(-dt * 22));
    float lean = horse_clip(horse_me.v * horse_me.om / 6.1f, .5f) * .55f + (horse_me.lazy ? 1 : -1) * .045f * horse_me.relax;
    horse_me.roll += (lean - horse_me.roll) * (1 - expf(-dt * 6));

    Point nb = horse_spine(.82f, NULL);
    float dx = horse_me.t.x - nb.x, dy = horse_me.t.y - nb.y, d = hypotf(dx, dy), yaw = horse_arc(atan2f(dy, dx) - horse_me.a), near = step3(2.1f, 1.15f, d);
    if (d < .30f || fabsf(yaw) > 2.5f)
        yaw = copysignf(fminf(1.15f, fabsf(yaw)), fabsf(yaw) > 2.5f ? horse_me.ny : yaw);
    yaw = horse_clip(yaw, 1.15f);
    float gaze = calm ? 1 : 0, look = near * step3(1.36f, 1.60f, horse_me.t.z), high = mixf(1.10f - .12f * g2, 1.13f, g1 * (1 - g2)), z = mixf(high + .42f * horse_clip(horse_me.t.z - high, .7f), fmaxf(.09f, fminf(1.45f, horse_me.t.z)), near), ne, hp, r;
    horse_carry(z, &ne, &hp, &r);
    ne += .012f * gaze * sinf(lg_time * .83f), yaw += .03f * gaze * sinf(lg_time * .47f);
    ne -= mixf(mixf(.055f * on * cosf(2 * tau * (p - .07f)), .012f * cosf(2 * tau * p), g1), .115f * cosf(tau * (q - .62f)), g2);
    hp = mixf(hp, horse_clip(atan2f(horse_me.t.z - 1.25f, d) - .10f, .85f), fmaxf(look * .9f, (.58f - .16f * g1) * (1 - near))) + .08f * g2 - .05f * g1;
    if (horse_me.act >= 0)
        ne = mixf(ne, .58f + .10f * sinf(horse_me.act * 9), sat(horse_me.pit * 3)), hp = mixf(hp, -.80f + .12f * sinf(horse_me.act * 9 + 1), sat(horse_me.pit * 3));
    float most = 5.5f * dt;
    horse_me.nose = .04f + .60f * cosf(horse_me.ne) + .39f * cosf(horse_me.hp);
    horse_me.ny += horse_clip((yaw - horse_me.ny) * (1 - expf(-dt * 8)), most), horse_me.ne += horse_clip((ne - horse_me.ne) * (1 - expf(-dt * 7)), most * .7f);
    horse_me.hp += (hp - horse_me.hp) * (1 - expf(-dt * 7)), horse_me.hy += horse_clip((yaw - horse_me.hy) * (1 - expf(-dt * 11)), most * .85f);
    for (int s = 0; s < 2; s++) {
        float o = s ? 1 : -1, tw = powf(.5f + .5f * sinf(lg_time * (.71f + .19f * s) + s * 2), 30) * sinf(lg_time * 26) * .3f;
        float to = horse_clip(o * horse_arc(atan2f(dy, dx) - horse_me.a - horse_me.hy) * .8f, .7f) + tw - .35f * g2;
        horse_me.ear[s] += (to - horse_me.ear[s]) * (1 - expf(-dt * 12));
        int n = s * 2 + 1;
        float th;
        Point home = horse_home(n, &th);
        float ahead = (horse_me.f[n].p.x - home.x) * cosf(th) + (horse_me.f[n].p.y - home.y) * sinf(th);
        horse_me.blade[s] += (horse_clip(ahead, .3f) - horse_me.blade[s]) * (1 - expf(-dt * 22));
    }
    horse_me.clock += dt;
    float sw = fmodf(horse_me.clock, 6.3f), to = calm && sw < 1.6f ? sinf(sw / 1.6f * tau) * ((int)(horse_me.clock / 6.3f) & 1 ? 1 : -1) : 0;
    horse_me.swish += (to - horse_me.swish) * (1 - expf(-dt * 9));
    for (int n = 0; n < HORSE_DUST; n++)
        if (horse_my_dust[n].t < 1) {
            float k = expf(-dt * 2.6f);
            horse_my_dust[n].t += dt * .95f, horse_my_dust[n].vx *= k, horse_my_dust[n].vy *= k, horse_my_dust[n].vz = horse_my_dust[n].vz * k + .02f * dt;
            horse_my_dust[n].p.x += horse_my_dust[n].vx * dt, horse_my_dust[n].p.y += horse_my_dust[n].vy * dt, horse_my_dust[n].z += horse_my_dust[n].vz * dt;
        }
}

static horse_Bone horse_bone(float s) {
    float x = sat((s + .1f) / 1.2f) * (HORSE_CL - 1.001f);
    int i = x;
    x -= i;
    const horse_Bone *a = horse_my_line + i, *b = a + 1;
    return (horse_Bone){horse_mix(a->c, b->c, x), horse_unit(horse_mix(a->f, b->f, x)), horse_unit(horse_mix(a->u, b->u, x)), horse_unit(horse_mix(a->s, b->s, x))};
}
static V3 horse_body(float s, float y, float z) {
    horse_Bone b = horse_bone(s);
    return add3(add3(b.c, b.s, y), b.u, z - .78f);
}
static void horse_pose(void) {
    Point hip = horse_spine(.16f, NULL);
    int mid = (int)(.26f / 1.2f * (HORSE_CL - 1) + .5f);
    const float ds = 1.2f / (HORSE_CL - 1);
    float cr = cosf(horse_me.roll), sr = sinf(horse_me.roll);
    for (int k = 0; k < HORSE_CL; k++) {
        float s = -.1f + k * ds, th = horse_yaw(s), pt = horse_me.pit + horse_me.flex * mixf(1, -.18f, step3(.14f, .50f, s));
        V3 f = {cosf(th) * cosf(pt), sinf(th) * cosf(pt), sinf(pt)}, o = {-sinf(th), cosf(th), 0}, u = {-cosf(th) * sinf(pt), -sinf(th) * sinf(pt), cosf(pt)};
        horse_my_line[k].f = f, horse_my_line[k].u = horse_sum(u, cr, o, sr), horse_my_line[k].s = horse_sum(o, cr, u, -sr);
    }
    horse_my_line[mid].c = horse_v(hip.x, hip.y, .78f + horse_me.zh);
    for (int k = mid + 1; k < HORSE_CL; k++)
        horse_my_line[k].c = add3(add3(horse_my_line[k - 1].c, horse_my_line[k - 1].f, ds * .5f), horse_my_line[k].f, ds * .5f);
    for (int k = mid - 1; k >= 0; k--)
        horse_my_line[k].c = add3(add3(horse_my_line[k + 1].c, horse_my_line[k + 1].f, -ds * .5f), horse_my_line[k].f, -ds * .5f);

    static const float up[] = {.150f, .162f, .150f, .128f, .110f, .096f, .084f, .066f}, dn[] = {.150f, .170f, .158f, .130f, .108f, .096f, .090f, .078f}, wd[] = {.100f, .108f, .096f, .080f, .069f, .062f, .057f, .050f};
    float yb = horse_me.a + horse_me.ny * .72f, arch = .62f * sat(.45f + horse_me.ne), et = horse_me.ne - arch, yt = horse_me.a + mixf(horse_me.ny, horse_me.hy, .5f);
    V3 base = horse_body(.82f, 0, .88f), dir = {cosf(yb) * cosf(horse_me.ne), sinf(yb) * cosf(horse_me.ne), sinf(horse_me.ne)}, tip = {cosf(yt) * cosf(et), sinf(yt) * cosf(et), sinf(et)};
    V3 b[4] = {horse_body(.70f, 0, .80f), {0}, {0}, add3(base, dir, .60f)};
    V3 rise = horse_unit(add3(horse_sum(dir, .55f, horse_my_line[HORSE_CL - 8].f, .55f), horse_my_line[HORSE_CL - 8].u, .30f));
    b[1] = add3(b[0], rise, .27f), b[2] = add3(b[3], tip, -.25f);
    for (int k = 0; k < 21; k++) {
        float t = k / 20.f, q = 1 - t;
        horse_my_nk[k].c = horse_sum(horse_sum(b[0], q * q * q, b[1], 3 * q * q * t), 1, horse_sum(b[2], 3 * q * t * t, b[3], t * t * t), 1);
        horse_my_nr[k][0] = horse_tab(up, 8, t), horse_my_nr[k][1] = horse_tab(dn, 8, t), horse_my_nr[k][2] = horse_tab(wd, 8, t);
    }
    for (int k = 0; k < 21; k++) {
        V3 f = horse_unit(add3(horse_my_nk[MIN(20, k + 1)].c, horse_my_nk[MAX(0, k - 1)].c, -1)), o = horse_unit(horse_mix(horse_my_line[HORSE_CL - 10].s, horse_v(-sinf(yt), cosf(yt), 0), step3(0, .7f, k / 20.f)));
        o = horse_unit(add3(o, f, -horse_dot(o, f)));
        horse_my_nk[k].f = f, horse_my_nk[k].s = o, horse_my_nk[k].u = horse_cross(f, o);
    }
    float th = horse_me.a + horse_me.hy, cp = cosf(horse_me.hp), sp = sinf(horse_me.hp);
    horse_my_hd.f = horse_v(cosf(th) * cp, sinf(th) * cp, sp), horse_my_hd.s = horse_v(-sinf(th), cosf(th), 0), horse_my_hd.u = horse_v(-cosf(th) * sp, -sinf(th) * sp, cp);
    horse_my_hd.c = add3(add3(b[3], horse_my_hd.f, -.030f), horse_my_hd.u, .010f);
}
static const float horse_my_hu[] = {.030f, .054f, .063f, .063f, .060f, .055f, .049f, .044f, .041f, .040f, .031f, .004f};
static const float horse_my_hb[] = {.050f, .090f, .116f, .123f, .110f, .086f, .066f, .056f, .054f, .057f, .047f, .004f};
static const float horse_my_hs[] = {.036f, .056f, .064f, .066f, .061f, .053f, .045f, .040f, .040f, .043f, .034f, .004f};
static V3 horse_face(float f, float p, float lift) {
    float c = cosf(p);
    return add3(add3(add3(horse_my_hd.c, horse_my_hd.f, .435f * f), horse_my_hd.u, c * (horse_tab(c > 0 ? horse_my_hu : horse_my_hb, 12, f) + lift)), horse_my_hd.s, sinf(p) * (horse_tab(horse_my_hs, 12, f) + lift));
}

static void horse_root(int n, V3 *root, V3 *dir) {
    if (n < HORSE_MANE) {
        float t = .20f + .78f * n / (HORSE_MANE - 1.f), x = t * 19.99f, o = n & 1 ? 1 : -1;
        int k = x;
        x -= k;
        V3 u = horse_mix(horse_my_nk[k].u, horse_my_nk[k + 1].u, x), s = horse_mix(horse_my_nk[k].s, horse_my_nk[k + 1].s, x);
        *root = add3(add3(horse_mix(horse_my_nk[k].c, horse_my_nk[k + 1].c, x), u, mixf(horse_my_nr[k][0], horse_my_nr[k + 1][0], x) * .97f), s, o * .010f);
        *dir = horse_unit(add3(add3(horse_sum(u, .50f, s, o * .85f), horse_v(0, 0, 1), .10f), horse_my_nk[k].f, -.25f));
    } else if (n < HORSE_MANE + HORSE_LOCK) {
        float o = (n - HORSE_MANE) / (HORSE_LOCK - 1.f) - .5f;
        *root = horse_face(.045f, o, .006f);
        *dir = horse_unit(add3(add3(horse_my_hd.f, horse_my_hd.u, .45f), horse_my_hd.s, o * 1.5f));
    } else {
        int k = n - HORSE_MANE - HORSE_LOCK;
        float t = (k + 1.f) / HORSE_TAIL, o = (k % 3 - 1) * .5f, high = -.55f + 1.45f * sat(horse_me.g1 * .55f + horse_me.g2 * .55f) + .7f * sat(horse_me.pit * 2), an = high - t * (1.15f + .1f * high);
        horse_Bone b = horse_bone(-.005f);
        V3 f = horse_unit(horse_v(b.f.x, b.f.y, 0)), side = b.s, back = horse_unit(horse_sum(f, -1, side, .55f * horse_me.swish * (.4f + t)));
        *root = add3(add3(add3(horse_body(.015f, 0, .905f), back, .125f * t), horse_v(0, 0, 1), .125f * t * (sinf(high) - .62f * t)), side, o * .030f);
        *dir = horse_unit(add3(horse_sum(back, cosf(an), horse_v(0, 0, 1), sinf(an + .5f * (rand1(n * 91) - .5f))), side, o * .8f));
    }
}
static V3 horse_push(V3 p, const horse_Bone *c, float up, float dn, float wd, float len) {
    V3 d = add3(p, c->c, -1);
    if (fabsf(horse_dot(d, c->f)) > len)
        return p;
    float x = horse_dot(d, c->u), y = horse_dot(d, c->s), r = sq(x / (x > 0 ? up : dn)) + sq(y / wd);
    if (r >= 1)
        return p;
    float k = 1 / sqrtf(fmaxf(r, .04f)) - 1;
    return add3(add3(p, c->s, y * k), c->u, x * k * .6f);
}
static void horse_hair(float dt, int steps) {
    horse_Bone bt[4];
    static const float st[4][4] = {{.86f, .22f, .22f, .150f}, {.70f, .22f, .22f, .172f}, {.10f, .215f, .20f, .165f}, {.02f, .13f, .22f, .125f}};
    for (int k = 0; k < 4; k++)
        bt[k] = horse_bone(st[k][0]);
    V3 rump = horse_body(0, 0, .7f);
    for (int n = 0; n < HORSE_HAIRS; n++) {
        horse_my_hair[n].was = horse_my_hair[n].root;
        horse_root(n, &horse_my_hair[n].root, &horse_my_hair[n].dir);
    }
    for (int q = 0; q < steps; q++) {
        float t = (q + 1.f) / steps, wt = lg_time - dt * (steps - 1 - q);
        for (int n = 0; n < HORSE_HAIRS; n++) {
            bool tail0 = n >= HORSE_MANE + HORSE_LOCK, mane = n < HORSE_MANE;
            V3 *p = horse_my_hair[n].p, *o = horse_my_hair[n].q, root = horse_mix(horse_my_hair[n].was, horse_my_hair[n].root, t);
            float seg = horse_my_hair[n].len / (HORSE_HN - 1), keep = expf(-dt * (tail0 ? 1.1f + .42f * fabsf(horse_me.v) : 1.6f + .36f * fabsf(horse_me.v))), gust = .35f * sinf(wt * 1.3f + n * .21f) + .25f * sinf(wt * 2.9f + n * .77f);
            for (int k = 1; k < HORSE_HN; k++) {
                V3 v = add3(p[k], o[k], -1);
                float sp = sqrtf(horse_dot(v, v)), cap = 9 * dt;
                v = add3(horse_v(0, 0, 0), v, keep * (sp > cap ? cap / sp : 1));
                o[k] = p[k], p[k] = add3(p[k], v, 1);
                p[k].z += dt * dt * (1.6f * horse_me.g2 * sinf(wt * 9 + n + k) - 4.2f), p[k].x += gust * dt * dt * (1 + 2 * horse_me.g2), p[k].y += gust * .5f * dt * dt;
            }
            p[0] = root;
            p[1] = horse_mix(p[1], add3(root, horse_my_hair[n].dir, seg), mane ? .30f : .45f), p[2] = horse_mix(p[2], add3(root, horse_my_hair[n].dir, 2 * seg), tail0 ? .10f : .05f);
            for (int it = 0; it < 3; it++)
                for (int k = 1; k < HORSE_HN; k++) {
                    V3 d = add3(p[k], p[k - 1], -1);
                    float l = sqrtf(horse_dot(d, d)) + 1e-6f, e = (l - seg) / l, w = k == 1 ? 0 : .42f;
                    p[k] = add3(p[k], d, -e * (1 - w)), p[k - 1] = add3(p[k - 1], d, e * w);
                }
            int at = 4 + 16 * n / (HORSE_MANE - 1);
            for (int k = 1; k < HORSE_HN; k++) {
                if (mane) {
                    for (int c = MAX(1, at - 7); c <= MIN(20, at + 2); c++)
                        p[k] = horse_push(p[k], horse_my_nk + c, horse_my_nr[c][0] * 1.03f, horse_my_nr[c][1], horse_my_nr[c][2] * 1.10f + .006f, .024f);
                    for (int c = 0; at < 13 && c < 2; c++)
                        p[k] = horse_push(p[k], bt + c, st[c][1], st[c][2], st[c][3], .09f);
                } else if (tail0) {
                    for (int c = 2; c < 4; c++)
                        p[k] = horse_push(p[k], bt + c, st[c][1], st[c][2], st[c][3], .05f);
                    V3 e = add3(p[k], rump, -1);
                    float in = horse_dot(e, bt[3].f);
                    if (in > -.045f && fabsf(horse_dot(e, bt[3].s)) < .16f && horse_dot(e, bt[3].u) < .16f)
                        p[k] = add3(p[k], bt[3].f, (-.045f - in) * .5f);
                    p[k].z = fmaxf(p[k].z, .02f);
                } else {
                    V3 d = add3(p[k], horse_my_hd.c, -1);
                    float f = horse_dot(d, horse_my_hd.f) / .435f, up = horse_dot(d, horse_my_hd.u), need = horse_tab(horse_my_hu, 12, f) + .007f;
                    if (f > 0 && f < 1 && up < need && fabsf(horse_dot(d, horse_my_hd.s)) < .05f)
                        p[k] = add3(p[k], horse_my_hd.u, need - up);
                }
            }
        }
    }
}

static float horse_trunk_puff(float u, float p) {
    float s = u * 1.03f - .01f, ap = p > LG_PI ? tau - p : p, d;
    int q = p < LG_PI;
    float f = horse_me.blade[q] * .30f, hip = horse_me.f[q * 2].load;
    d = .018f * horse_bell((s - .875f - f * .5f) / .060f) * horse_bell((ap - 1.75f) / .42f) + .023f * horse_bell((s - .775f - f * .6f) / .050f) * horse_bell((ap - 1.60f) / .42f);
    d += .016f * horse_bell((s - .800f + f * .3f - (ap - .8f) * .10f) / .034f) * horse_bell((ap - .80f) / .42f) - .016f * horse_bell((s - .690f - f * .4f) / .030f) * horse_bell((ap - 1.35f) / .55f);
    d -= .016f * horse_bell((s - .845f - f * .5f) / .022f) * horse_bell((ap - 1.25f) / .45f);
    d += .012f * horse_bell((s - .265f) / .035f) * horse_bell((ap - .80f) / .20f) + (.010f + .008f * hip) * horse_bell((s - .14f) / .075f) * horse_bell((ap - .75f) / .36f);
    d -= .016f * horse_bell((s - .335f) / .040f) * horse_bell((ap - 1.35f) / .42f) + .005f * horse_bell(ap / .10f) * step3(.45f, .25f, s);
    return d + .0022f * sinf(s * 118) * horse_bell((s - .54f) / .10f) * horse_bell((ap - 1.6f) / .45f);
}
static float horse_neck_puff(float u, float p) {
    float ap = p > LG_PI ? tau - p : p;
    return .014f * horse_bell((ap - 1.05f - .25f * (u - .6f)) / .34f) * step3(.10f, .4f, u) - .016f * horse_bell((ap - 2.02f + .15f * u) / .16f) * step3(.15f, .4f, u) + .008f * horse_bell((ap - 2.45f) / .22f) * step3(.1f, .4f, u);
}
static float horse_head_puff(float f, float p) {
    float ap = p > LG_PI ? tau - p : p, cheek = hypotf((f - .235f) / .150f, (ap - 1.88f) / .62f);
    float d = .010f * step3(1.15f, .82f, cheek) + .010f * horse_bell((f - .285f) / .045f) * horse_bell((ap - .88f) / .22f);
    d -= .007f * horse_bell((f - .33f) / .050f) * horse_bell((ap - 1.22f) / .16f) + .006f * horse_bell((f - .60f) / .16f) * horse_bell((ap - 1.30f) / .30f);
    d += .005f * horse_bell((f - .50f) / .13f) * horse_bell((ap - 1.05f) / .13f) + .008f * horse_bell((f - .925f) / .05f) * horse_bell((ap - 1.05f) / .30f);
    return d - .010f * horse_bell(hypotf((f - .935f) / .022f, (ap - 1.10f) / .20f)) - .006f * horse_bell((ap - 2.05f) / .10f) * step3(.78f, .86f, f);
}
static void horse_dye(int id, float u, float p, horse_Vert *q) {
    float ap = p > LG_PI ? tau - p : p, r = .040f, g = .045f, b = .062f, s = 1;
    if (id == HORSE_HEAD) {
        float star = horse_bell(sq(hypotf((u - .285f) / .050f, ap / .42f))), soft = step3(.86f, .95f, u), hole = horse_bell(hypotf((u - .935f) / .024f, (ap - 1.10f) / .22f));
        r = mixf(mixf(r, .115f, soft), .92f, star) * (1 - .92f * hole), g = mixf(mixf(g, .110f, soft), .94f, star) * (1 - .92f * hole), b = mixf(mixf(b, .125f, soft), .98f, star) * (1 - .92f * hole);
        s = (1 - .45f * soft - .5f * star) * (1 - hole);
    } else if (id >= HORSE_HOOF && id < HORSE_TUFT)
        r = .062f, g = .062f, b = .070f, s = 1.1f;
    else if (id >= HORSE_TUFT)
        r = .060f, g = .064f, b = .084f, s = .7f;
    else if (id == HORSE_EARS)
        s = .7f;
    q->c[0] = r, q->c[1] = g, q->c[2] = b, q->g = s;
}
static void horse_tube(const horse_Ring *r, int n, int m, int id, float k, float narrow, float (*puff)(float, float)) {
    int at = horse_my_vn, st = m + 1;
    if (at + n * st > HORSE_VM || horse_my_pn >= 40)
        return;
    horse_Vert *v = horse_my_v + at;
    for (int i = 0; i < n; i++)
        for (int j = 0; j <= m; j++) {
            float p = j * tau / m, c = cosf(p), s = sinf(p), f = i / (n - 1.f), d = puff ? puff(f, p) * sinf(fminf(1, 8 * fminf(f, 1 - f) + .02f) * 1.57f) : 0;
            v[i * st + j].p = add3(add3(r[i].c, r[i].a, c * ((c > 0 ? r[i].up : r[i].dn) + d)), r[i].b, s * (r[i].side * (c > 0 ? 1 - narrow * c * c : 1) + d));
        }
    for (int i = 0; i < n; i++)
        for (int j = 0; j <= m; j++) {
            horse_Vert *q = v + i * st + j;
            int j0 = j ? j - 1 : m - 1, j1 = j < m ? j + 1 : 1;
            V3 du = add3(v[MIN(n - 1, i + 1) * st + j].p, v[MAX(0, i - 1) * st + j].p, -1), dv = add3(v[i * st + j1].p, v[i * st + j0].p, -1);
            V3 nn = horse_unit(horse_cross(du, dv)), h = horse_unit(du);
            if (horse_dot(nn, add3(q->p, r[i].c, -1)) < 0)
                nn = add3(horse_v(0, 0, 0), nn, -1);
            q->n = nn, q->s = horse_see(q->p);
            q->s.x *= HORSE_SX / (float)CW, q->s.y *= HORSE_SY / (float)CH;
            q->hx = h.x, q->hy = h.y * HORSE_SE - h.z * HORSE_CE;
            horse_dye(id, i / (n - 1.f), j * tau / m, q);
        }
    horse_my_part[horse_my_pn].at = at, horse_my_part[horse_my_pn].n = n, horse_my_part[horse_my_pn].m = m, horse_my_part[horse_my_pn].id = id, horse_my_part[horse_my_pn++].k = k;
    horse_my_vn += n * st;
}
static V3 horse_joint(V3 a, V3 b, float l1, float l2, V3 s) {
    V3 d = add3(b, a, -1);
    float len = sqrtf(horse_dot(d, d)) + 1e-4f, c = fmaxf(fabsf(l1 - l2) * 1.05f, fminf(len, (l1 + l2) * .9985f));
    d = horse_unit(d);
    float q = (l1 * l1 - l2 * l2 + c * c) / (2 * c), h = sqrtf(fmaxf(0, l1 * l1 - q * q));
    return add3(add3(a, d, q * len / c), horse_unit(horse_cross(d, s)), h);
}
static void horse_limb(const V3 *J, const float (*t)[5], int count, V3 S, int id, float soft) {
    horse_Ring r[48], q[24];
    for (int i = 0; i < count; i++) {
        int b = t[i][0];
        q[i].c = horse_mix(J[b], J[b + 1], t[i][1]), q[i].up = t[i][2], q[i].dn = t[i][3], q[i].side = t[i][4];
    }
    int n = count * 2 - 1;
    for (int i = 0; i < n; i++) {
        const horse_Ring *a = q + MAX(0, i / 2 - 1), *b = q + i / 2, *c = q + MIN(count - 1, i / 2 + 1), *d = q + MIN(count - 1, i / 2 + 2);
        r[i] = *b;
        if (!(i & 1))
            continue;
        r[i].c = horse_sum(horse_sum(a->c, -.05f, b->c, .55f), 1, horse_sum(c->c, .55f, d->c, -.05f), 1);
        r[i].up = (b->up + c->up) * .55f - (a->up + d->up) * .05f, r[i].dn = (b->dn + c->dn) * .55f - (a->dn + d->dn) * .05f, r[i].side = (b->side + c->side) * .55f - (a->side + d->side) * .05f;
    }
    for (int i = 0; i < n; i++) {
        V3 T = horse_unit(add3(r[MIN(n - 1, i + 1)].c, r[MAX(0, i - 1)].c, -1));
        r[i].a = horse_unit(horse_cross(T, S)), r[i].b = horse_unit(horse_cross(r[i].a, T));
    }
    horse_tube(r, n, 14, id, soft, 0, NULL);
}
static void horse_leg(int n) {
    static const float fore[][5] = {{0, .0f, .075f, .070f, .040f}, {0, .55f, .080f, .078f, .054f}, {1, .04f, .080f, .078f, .060f}, {1, .22f, .074f, .064f, .057f}, {1, .45f, .056f, .047f, .046f}, {1, .70f, .037f, .034f, .033f}, {1, .88f, .033f, .031f, .031f},
        {2, .00f, .040f, .035f, .037f}, {2, .12f, .034f, .037f, .033f}, {2, .26f, .021f, .027f, .021f}, {2, .52f, .019f, .025f, .019f}, {2, .78f, .020f, .027f, .020f}, {2, .95f, .028f, .035f, .028f}, {3, .12f, .029f, .034f, .028f}, {3, .50f, .023f, .025f, .024f}, {3, .85f, .028f, .026f, .029f}, {3, 1.15f, .030f, .028f, .031f}};
    static const float hind[][5] = {{0, -.25f, .06f, .08f, .040f}, {0, .15f, .105f, .115f, .066f}, {0, .60f, .108f, .125f, .082f}, {1, -.02f, .080f, .110f, .078f}, {1, .18f, .076f, .092f, .070f}, {1, .40f, .064f, .070f, .057f}, {1, .62f, .045f, .051f, .041f}, {1, .82f, .031f, .043f, .030f}, {1, .95f, .032f, .055f, .032f},
        {2, .06f, .038f, .047f, .035f}, {2, .18f, .031f, .034f, .029f}, {2, .32f, .023f, .028f, .022f}, {2, .58f, .021f, .026f, .020f}, {2, .80f, .023f, .030f, .021f}, {2, .95f, .029f, .037f, .029f}, {3, .12f, .029f, .034f, .028f}, {3, .50f, .023f, .025f, .024f}, {3, .85f, .028f, .026f, .029f}, {3, 1.15f, .030f, .028f, .031f}};
    bool front = n & 1;
    float o = n < 2 ? -1 : 1, yaw = horse_me.f[n].yaw, c = cosf(horse_me.f[n].psi), s = sinf(horse_me.f[n].psi), sink = horse_me.f[n].load * sat(fabsf(horse_me.v) * .3f - .1f + 1.5f * fmaxf(0, horse_me.pit - .1f)) * (1 - sat(horse_me.f[n].psi * 2.2f));
    horse_Bone b = horse_bone(front ? .80f : .16f);
    V3 G = {cosf(yaw), sinf(yaw), 0}, Z = {0, 0, 1}, S = horse_unit(horse_mix(b.s, horse_v(-sinf(yaw), cosf(yaw), 0), .4f));
    V3 Hf = horse_sum(G, c, Z, -s), Hu = horse_sum(G, s, Z, c);
    V3 toe = {horse_me.f[n].p.x + G.x * .046f, horse_me.f[n].p.y + G.y * .046f, horse_me.f[n].z}, J[5];
    V3 fet = add3(add3(toe, Hf, -.105f - .018f * sink), Hu, .128f - .030f * sink), cor = add3(add3(toe, Hf, -.050f), Hu, .052f);
    if (front) {
        V3 piv = horse_body(.76f, o * .080f, .93f), d = add3(fet, piv, -1);
        float an = horse_clip(atan2f(horse_dot(d, b.f), -horse_dot(d, b.u)), 1.3f) * .62f;
        V3 e = add3(add3(add3(piv, b.f, .345f * sinf(an) + .025f), b.u, -.345f * cosf(an)), b.s, o * .008f), g = add3(fet, e, -1);
        float len = sqrtf(horse_dot(g, g)), most = .449f;
        if (len > most)
            e = add3(e, g, fminf(.065f, len - most) / len);
        J[0] = add3(horse_body(.875f, o * .078f, .735f), b.f, .12f * sinf(an)), J[1] = e, J[2] = horse_joint(e, fet, .262f, .190f, S), J[3] = fet, J[4] = cor;
        horse_limb(J, fore, 17, S, HORSE_LEG + n, .035f);
    } else {
        V3 hip = horse_body(.16f, o * .082f, .78f - (n == horse_me.lazy ? .02f * horse_me.relax : 0)), g = add3(fet, hip, -1);
        float len = sqrtf(horse_dot(g, g)), most = .735f;
        if (len > most)
            hip = add3(hip, g, fminf(.05f, len - most) / len);
        V3 mid = horse_joint(hip, fet, .444f, .297f, S), d1 = horse_unit(add3(mid, hip, -1)), N = horse_unit(horse_cross(d1, S));
        V3 thigh = horse_sum(d1, .9743f, N, .2254f), shank = horse_sum(d1, .9830f, N, -.1834f);
        float l1 = sqrtf(horse_dot(add3(mid, hip, -1), add3(mid, hip, -1))) / .444f;
        J[0] = hip, J[1] = add3(add3(hip, thigh, .2035f * l1), b.s, o * .020f), J[2] = add3(fet, shank, -.25f * l1), J[3] = fet, J[4] = cor;
        horse_limb(J, hind, 19, S, HORSE_LEG + n, .045f);
        V3 rear = horse_cross(horse_unit(add3(J[2], J[1], -1)), S);
        V3 M[4] = {horse_body(.055f, o * .062f, .860f), horse_mix(horse_body(.050f, o * .080f, .70f), horse_mix(J[1], J[2], .30f), .22f), add3(horse_mix(J[1], J[2], .42f), rear, -.045f), add3(horse_mix(J[1], J[2], .86f), rear, -.030f)};
        static const float ham[][5] = {{0, 0, .055f, .045f, .040f}, {0, .35f, .085f, .068f, .062f}, {0, .80f, .095f, .075f, .070f}, {1, .30f, .080f, .064f, .062f}, {1, .75f, .055f, .042f, .046f}, {2, .3f, .032f, .024f, .028f}, {2, .7f, .018f, .014f, .016f}, {2, 1, .008f, .008f, .008f}};
        horse_limb(M, ham, 8, S, HORSE_HAM + n, .045f);
    }
    static const float hoof[][5] = {{.066f, -.056f, .012f, .012f, .012f}, {.062f, -.055f, .031f, .031f, .032f}, {.050f, -.053f, .034f, .033f, .035f}, {.020f, -.047f, .043f, .036f, .042f}, {.002f, -.044f, .049f, .038f, .046f}, {.0f, -.044f, .010f, .010f, .010f}};
    horse_Ring r[8];
    for (int i = 0; i < 6; i++) {
        r[i].c = add3(add3(toe, Hu, hoof[i][0]), Hf, hoof[i][1]), r[i].a = Hf, r[i].b = horse_unit(horse_cross(Hf, Hu));
        r[i].up = hoof[i][2] * 1.08f, r[i].dn = hoof[i][3] * 1.08f, r[i].side = hoof[i][4] * 1.08f;
    }
    horse_tube(r, 6, 14, HORSE_HOOF + n, .003f, 0, NULL);
    V3 T = horse_unit(add3(cor, fet, -1)), A = horse_unit(horse_cross(T, S)), B = horse_cross(A, T);
    static const float tuft[][4] = {{-.42f, .024f, .030f, .024f}, {-.10f, .028f, .044f, .031f}, {.35f, .026f, .054f, .035f}, {.80f, .030f, .056f, .040f}, {1.10f, .032f, .044f, .040f}, {1.2f, .010f, .012f, .012f}};
    for (int i = 0; i < 6; i++)
        r[i].c = add3(horse_mix(fet, cor, tuft[i][0]), A, -.006f), r[i].a = A, r[i].b = B, r[i].up = tuft[i][1], r[i].dn = tuft[i][2], r[i].side = tuft[i][3];
    horse_tube(r, 6, 12, HORSE_TUFT + n, .012f, 0, NULL);
}
static void horse_skin(void) {
    static const float top[] = {.880f, .930f, .966f, .988f, .996f, .990f, .976f, .962f, .953f, .950f, .953f, .964f, .982f, .998f, 1.000f, .985f, .950f, .900f, .840f, .770f};
    static const float bot[] = {.780f, .690f, .640f, .622f, .622f, .622f, .612f, .596f, .580f, .566f, .555f, .547f, .542f, .540f, .542f, .548f, .562f, .585f, .620f, .690f};
    static const float wide[] = {.030f, .098f, .138f, .160f, .170f, .168f, .164f, .168f, .177f, .185f, .189f, .186f, .178f, .167f, .156f, .150f, .146f, .136f, .108f, .040f};
    horse_Ring r[60];
    float breath = .5f + .5f * sinf(lg_time * 2.0f);
    horse_my_vn = horse_my_pn = 0;
    for (int i = 0; i < 58; i++) {
        float u = i / 57.f, s = u * 1.03f - .01f, t = horse_tab(top, 20, u), b = horse_tab(bot, 20, u), w = horse_tab(wide, 20, u), mid = t - (t - b) * .52f;
        horse_Bone q = horse_bone(s);
        w *= 1 + .022f * breath * horse_bell((s - .50f) / .14f), b -= .006f * breath * horse_bell((s - .46f) / .14f);
        r[i].c = add3(q.c, q.u, mid - .78f), r[i].a = q.u, r[i].b = q.s, r[i].up = t - mid, r[i].dn = mid - b, r[i].side = w;
    }
    r[0].up = r[0].dn = r[0].side = r[57].up = r[57].dn = r[57].side = .003f;
    horse_tube(r, 58, 40, HORSE_TRUNK, .03f, .16f, horse_trunk_puff);
    for (int k = 0; k < 21; k++)
        r[k].c = horse_my_nk[k].c, r[k].a = horse_my_nk[k].u, r[k].b = horse_my_nk[k].s, r[k].up = horse_my_nr[k][0], r[k].dn = horse_my_nr[k][1], r[k].side = horse_my_nr[k][2];
    horse_tube(r, 21, 32, HORSE_NECK, .055f, .30f, horse_neck_puff);
    for (int i = 0; i < 40; i++) {
        float f = i / 39.f;
        r[i].c = add3(horse_my_hd.c, horse_my_hd.f, .435f * f), r[i].a = horse_my_hd.u, r[i].b = horse_my_hd.s;
        r[i].up = horse_tab(horse_my_hu, 12, f), r[i].dn = horse_tab(horse_my_hb, 12, f), r[i].side = horse_tab(horse_my_hs, 12, f);
    }
    horse_tube(r, 40, 32, HORSE_HEAD, .022f, .12f, horse_head_puff);
    for (int s = 0; s < 2; s++) {
        float q = s ? 1 : -1, turn = horse_me.ear[s];
        V3 root = horse_face(.060f, .62f * q, -.010f), up = horse_unit(add3(horse_sum(horse_my_hd.u, .95f, horse_my_hd.f, -.42f + .45f * fminf(0, turn)), horse_my_hd.s, .26f * q));
        V3 open = add3(horse_sum(horse_my_hd.f, 1, horse_my_hd.u, .3f), horse_my_hd.s, q * (.55f + 1.2f * turn));
        open = horse_unit(add3(open, up, -horse_dot(open, up)));
        V3 across = horse_cross(up, open);
        for (int i = 0; i < 10; i++) {
            float t = i / 9.f, w = .0245f * powf(sat(sinf(LG_PI * powf(t * .97f + .03f, .72f))), .8f) + .003f;
            r[i].c = add3(add3(root, up, .112f * t), open, .014f * sinf(t * 3)), r[i].a = open, r[i].b = across;
            r[i].up = w * .35f, r[i].dn = w * .95f, r[i].side = w;
        }
        horse_tube(r, 10, 12, HORSE_EARS, .004f, 0, NULL);
        horse_my_eye[s] = horse_face(.300f, 1.02f * q, .010f);
    }
    V3 at, way;
    for (int i = 0; i < 7; i++) {
        horse_root(HORSE_MANE + HORSE_LOCK + MIN(HORSE_TAIL - 1, i * 4 + 1), &at, &way);
        r[i].c = i ? add3(at, horse_my_line[4].s, -horse_dot(add3(at, horse_my_line[4].c, -1), horse_my_line[4].s)) : horse_body(.06f, 0, .895f), r[i].up = r[i].dn = r[i].side = i == 6 ? .004f : .043f - .0040f * i;
    }
    for (int i = 0; i < 7; i++) {
        V3 T = horse_unit(add3(r[MIN(6, i + 1)].c, r[MAX(0, i - 1)].c, -1));
        r[i].b = horse_my_line[4].s, r[i].a = horse_unit(horse_cross(T, r[i].b));
    }
    horse_tube(r, 7, 12, HORSE_TRUNK, .02f, 0, NULL);
    for (int n = 0; n < 4; n++)
        horse_leg(n);
}

static void horse_moon_at(V3 p, float *x, float *y, float *z) {
    float k = HORSE_SM / 3.3f;
    p.x -= horse_me.w.x - cosf(horse_me.a) * .25f, p.y -= horse_me.w.y - sinf(horse_me.a) * .25f, p.z -= .6f;
    *x = horse_dot(p, horse_my_l1) * k + HORSE_SM * .5f, *y = horse_dot(p, horse_my_l2) * k + HORSE_SM * .5f, *z = horse_dot(p, horse_my_moon);
}
static float horse_shade(V3 p, float bias, float wide) {
    float x, y, z, l = 0;
    horse_moon_at(p, &x, &y, &z);
    if (!(x > 8 && y > 8 && x < HORSE_SM - 8 && y < HORSE_SM - 8))
        return 1;
    z += bias;
    for (int k = 0; k < 5; k++)
        l += horse_my_sm[(int)(y + ((k == 3) - (k == 4)) * wide)][(int)(x + ((k == 1) - (k == 2)) * wide)] < z;
    return l / 5;
}
static void horse_tri(V3 a, V3 b, V3 c, const horse_Vert *A, const horse_Vert *B, const horse_Vert *C, int id, float soft) {
    int w = A ? horse_my_w : HORSE_SM, h = A ? horse_my_h : HORSE_SM;
    float area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if (fabsf(area) < 1e-5f)
        return;
    int x0 = (int)fmaxf(0, ceilf(fminf(a.x, fminf(b.x, c.x)) - .5f)), x1 = (int)fminf(w - 1, floorf(fmaxf(a.x, fmaxf(b.x, c.x)) - .5f));
    int y0 = (int)fmaxf(0, ceilf(fminf(a.y, fminf(b.y, c.y)) - .5f)), y1 = (int)fminf(h - 1, floorf(fmaxf(a.y, fmaxf(b.y, c.y)) - .5f));
    float inv = 1 / area, d1 = (c.y - a.y) * inv, d2 = -(b.y - a.y) * inv;
    for (int y = y0; y <= y1; y++) {
        float px = x0 + .5f - a.x, py = y + .5f - a.y, w1 = (px * (c.y - a.y) - py * (c.x - a.x)) * inv, w2 = ((b.x - a.x) * py - (b.y - a.y) * px) * inv;
        bool in = false;
        for (int x = x0; x <= x1; x++, w1 += d1, w2 += d2) {
            float w0 = 1 - w1 - w2;
            if (w0 < -1e-4f || w1 < -1e-4f || w2 < -1e-4f) {
                if (in)
                    break;
                continue;
            }
            in = true;
            float z = w0 * a.z + w1 * b.z + w2 * c.z;
            if (!A) {
                if (z > horse_my_sm[y][x])
                    horse_my_sm[y][x] = z;
                continue;
            }
            int k = y * w + x;
            float old = horse_my_z[k], m = 1;
            horse_Pix *o = horse_my_px + k;
            if (old > -1e8f && o->id != id && id != HORSE_HAIR) {
                float d = (z - old) / soft;
                if (d <= -1)
                    continue;
                if (d < 1)
                    m = .5f + .5f * d, m = m * m * (3 - 2 * m), z = fmaxf(z, old) + soft * .20f * sq(1 - fabsf(d));
            } else if (z <= old)
                continue;
            horse_Pix n = {.id = id};
            for (int q = 0; q < 3; q++)
                n.c[q] = w0 * A->c[q] + w1 * B->c[q] + w2 * C->c[q];
            n.g = w0 * A->g + w1 * B->g + w2 * C->g, n.hx = w0 * A->hx + w1 * B->hx + w2 * C->hx, n.hy = w0 * A->hy + w1 * B->hy + w2 * C->hy;
            n.n[0] = w0 * A->n.x + w1 * B->n.x + w2 * C->n.x, n.n[1] = w0 * A->n.y + w1 * B->n.y + w2 * C->n.y, n.n[2] = w0 * A->n.z + w1 * B->n.z + w2 * C->n.z;
            if (m < 1) {
                for (int q = 0; q < 3; q++)
                    n.c[q] = mixf(o->c[q], n.c[q], m), n.n[q] = mixf(o->n[q], n.n[q], m);
                n.g = mixf(o->g, n.g, m);
                if (m < .5f)
                    n.id = o->id;
            }
            horse_my_z[k] = z, *o = n;
        }
    }
}
static void horse_strands(void) {
    for (int n = 0; n < HORSE_HAIRS; n++) {
        const V3 *p = horse_my_hair[n].p;
        bool mane = n < HORSE_MANE, tail0 = n >= HORSE_MANE + HORSE_LOCK;
        horse_Vert v[2][17];
        V3 lit[2][17];
        float fat = tail0 ? .0135f : mane ? .0140f : .0095f, tone0 = .28f + 1.5f * sq(horse_my_hair[n].tone);
        for (int i = 0; i < 17; i++) {
            float t = i / 16.f, x = t * (HORSE_HN - 1.001f);
            int k = x;
            x -= k;
            V3 a = p[MAX(0, k - 1)], b = p[k], c = p[k + 1], d = p[MIN(HORSE_HN - 1, k + 2)];
            V3 q = add3(horse_sum(b, 1 - x, c, x), horse_sum(horse_sum(b, 1, a, -1), 1, horse_sum(c, 1, d, -1), 1), .5f * x * (1 - x));
            V3 T = horse_unit(add3(c, b, -1)), V = horse_unit(add3(horse_my_cam, q, -1)), O = horse_unit(horse_cross(T, V));
            float w = fat * (t < .15f ? .65f + 2.3f * t : 1) * powf(1 - t * .985f, .42f) * (tail0 ? .9f + .7f * sinf(t * 2.6f) : 1), wave = horse_my_hair[n].wave * (tail0 ? .013f : .010f) * sinf(t * (tail0 ? 13 : 10) + n * 1.7f) * step3(.05f, .5f, t);
            q = add3(add3(q, O, wave), V, .004f + .010f * horse_my_hair[n].tone);
            for (int e = 0; e < 2; e++) {
                horse_Vert *o = &v[e][i];
                o->p = add3(q, O, e ? w : -w), o->n = T, o->s = horse_see(o->p);
                o->s.x *= HORSE_SX / (float)CW, o->s.y *= HORSE_SY / (float)CH;
                o->c[0] = .046f * tone0, o->c[1] = .052f * tone0, o->c[2] = .074f * tone0, o->g = tone0 * (e ? 1.2f : .7f) * (.65f + .7f * noise(t * 5 + n * 9, n * 3.7f));
                o->hx = T.x, o->hy = T.y * HORSE_SE - T.z * HORSE_CE;
                horse_moon_at(o->p, &lit[e][i].x, &lit[e][i].y, &lit[e][i].z);
            }
        }
        for (int i = 0; i < 16; i++) {
            horse_tri(v[0][i].s, v[1][i].s, v[0][i + 1].s, &v[0][i], &v[1][i], &v[0][i + 1], HORSE_HAIR, .01f);
            horse_tri(v[1][i].s, v[1][i + 1].s, v[0][i + 1].s, &v[1][i], &v[1][i + 1], &v[0][i + 1], HORSE_HAIR, .01f);
            horse_tri(lit[0][i], lit[1][i], lit[0][i + 1], NULL, NULL, NULL, 0, 0), horse_tri(lit[1][i], lit[1][i + 1], lit[0][i + 1], NULL, NULL, NULL, 0, 0);
        }
    }
}
static void horse_draw(void) {
    static V3 lit[HORSE_VM];
    for (int k = 0; k < horse_my_w * horse_my_h; k++)
        horse_my_z[k] = -1e9f;
    for (int j = 0; j < HORSE_SM; j++)
        for (int i = 0; i < HORSE_SM; i++)
            horse_my_sm[j][i] = -1e9f;
    for (int k = 0; k < horse_my_vn; k++)
        horse_moon_at(horse_my_v[k].p, &lit[k].x, &lit[k].y, &lit[k].z);
    for (int q = 0; q < horse_my_pn; q++) {
        int st = horse_my_part[q].m + 1, id = horse_my_part[q].id;
        for (int i = 0; i < horse_my_part[q].n - 1; i++)
            for (int j = 0; j < horse_my_part[q].m; j++) {
                int a = horse_my_part[q].at + i * st + j, b = a + 1, c = a + st, d = c + 1;
                const horse_Vert *A = horse_my_v + a, *B = horse_my_v + b, *C = horse_my_v + c, *D = horse_my_v + d;
                if (horse_dot(A->n, horse_my_moon) > 0 || horse_dot(D->n, horse_my_moon) > 0)
                    horse_tri(lit[a], lit[b], lit[c], NULL, NULL, NULL, 0, 0), horse_tri(lit[b], lit[d], lit[c], NULL, NULL, NULL, 0, 0);
                V3 v = add3(horse_my_cam, A->p, -1);
                if (horse_dot(A->n, v) < 0 && horse_dot(B->n, v) < 0 && horse_dot(C->n, v) < 0 && horse_dot(D->n, v) < 0)
                    continue;
                horse_tri(A->s, B->s, C->s, A, B, C, id, horse_my_part[q].k), horse_tri(B->s, D->s, C->s, B, D, C, id, horse_my_part[q].k);
            }
    }
    horse_strands();
}
static const char horse_my_set[] = " .,:;'`\"-_=+~^<>/\\|()!*?7%$#&8@";
static float horse_my_ink[sizeof horse_my_set][7];
static void horse_inks(void) {
    for (int g = 0; horse_my_set[g]; g++) {
        const unsigned char(*bits)[CW] = font[horse_my_set[g] - 32];
        float all = 0;
        for (int k = 0; k < 6; k++) {
            float s = 0, n = 0;
            for (int y = k / 2 * 4; y < k / 2 * 4 + 4; y++)
                for (int x = 0; x < CW; x++) {
                    float w = k & 1 ? sat(x - 2.5f) : sat(3.5f - x);
                    s += w * bits[y][x], n += w;
                }
            horse_my_ink[g][k] = .172f + .824f * s / (255 * n), all += horse_my_ink[g][k];
        }
        horse_my_ink[g][6] = all / 6;
    }
}
static int horse_match(const float *l, float top, float lum) {
    int best = 0, most = lum < .16f ? 24 : lum < .24f ? 26 : (int)sizeof horse_my_set - 1;
    float least = 1e9f;
    for (int g = 0; g < most; g++) {
        float a = 0, b = 0, e = 0;
        for (int k = 0; k < 6; k++)
            a += l[k] * horse_my_ink[g][k], b += sq(horse_my_ink[g][k]);
        a = fminf(a / b, top);
        for (int k = 0; k < 6; k++)
            e += sq(l[k] - a * horse_my_ink[g][k]);
        if (e < least)
            least = e, best = g;
    }
    return best;
}
static int horse_dense(float d) {
    static const char ramp[] = " .:-=+*?7%$#&8@";
    static signed char at[16];
    if (!at[1])
        for (int k = 0; k < 15; k++)
            at[k] = strchr(horse_my_set, ramp[k]) - horse_my_set;
    return at[(int)(sat(d) * 14.99f)];
}
static void horse_ground(void) {
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], q = (horse_my_cy - y) / horse_my_F, low = HORSE_SE - q * HORSE_CE;
            float gy0 = low > .012f ? -q * HORSE_D / low : -400, d = HORSE_D - gy0 * HORSE_CE, gx0 = (x - horse_my_cx) * d / horse_my_F;
            float fog = 1 - expf(-fmaxf(0, d - 6.4f) / 7.5f), near = 1 - fog;
            float big = fbm(gx0 * .55f + 40, gy0 * .55f + 460), fine = noise(gx0 * 3.4f + 90, gy0 * 5.5f + 2300), blade = noise(gx0 * 11 + 300, gy0 * 9 + 4000);
            float l = .315f + near * (.26f * (big - .5f) + .06f * (fine - .5f) + .05f * (blade - .5f)) + .02f * fog;
            l *= 1 - .60f * sat(sq((x / PW - .47f) * 1.55f) + sq((y / PH - .60f) * 1.25f));
            l *= .18f + .82f * step3(.02f, .36f, y / PH);
            float tuft = blade + 1.5f * (lattice(i, j) - .5f) - .5f * fog;
            const char *kind = tuft > .92f ? (fine > .55f ? "/|;/," : fine > .40f ? "|;!|/" : "\\|;\\,") : tuft > .30f ? "~:~;-" : "~-~~-";
            field[0][k] = l, field[1][k] = fog, field[2][k] = gx0, field[3][k] = gy0, field[5][k] = strchr(horse_my_set, kind[(int)(g * 4.99f)]) - horse_my_set;
        }
}
static void horse_paint(void) {
    static const float deep[5] = {.86f, .60f, .35f, .10f, -.05f};
    Point sp[5];
    for (int k = 0; k < 5; k++)
        sp[k] = horse_spine(deep[k], NULL);
    float wind = lg_time * .05f, blink = sat(sinf(lg_time * 1.13f) * 40 - 39);
    for (int j = 0; j < horse_my_mh; j++)
        for (int i = 0; i < horse_my_mw; i++)
            horse_my_mist[j * horse_my_mw + i] = .6f * noise(i * .30f + 40 - wind * 3, j * .55f + 9) + .4f * noise(i * .62f + 90 - wind * 7, j * 1.1f + 50 + wind);
    memset(field[4], 0, sizeof(float) * GW * GH);
    for (int n = 0; n < HORSE_DUST; n++) {
        if (horse_my_dust[n].t >= 1)
            continue;
        V3 s = horse_see(horse_v(horse_my_dust[n].p.x, horse_my_dust[n].p.y, horse_my_dust[n].z));
        float r = (horse_my_dust[n].r + .10f * sqrtf(horse_my_dust[n].t)) * horse_my_F / HORSE_D, a = .30f * sq(1 - horse_my_dust[n].t) * sat(horse_my_dust[n].t * 12);
        for (int j = MAX(0, (int)((s.y - r * 1.6f) / CH)); j <= MIN(GH - 1, (int)((s.y + r * 1.6f) / CH)); j++)
            for (int i = MAX(0, (int)((s.x - r * 2) / CW)); i <= MIN(GW - 1, (int)((s.x + r * 2) / CW)); i++)
                field[4][j * GW + i] += a * horse_bell(hypotf(((i + .5f) * CW - s.x) / r, ((j + .5f) * CH - s.y) / (r * .75f)));
    }
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, g = grain[k], fog = field[1][k], ex = i * .125f, ey = j * .125f;
            int mi = ex, mj = ey;
            const float *mm = horse_my_mist + mj * horse_my_mw + mi;
            ex -= mi, ey -= mj;
            float mist = (mm[0] * (1 - ex) + mm[1] * ex) * (1 - ey) + (mm[horse_my_mw] * (1 - ex) + mm[horse_my_mw + 1] * ex) * ey;
            float r2 = (sq(x - mx) + sq(y - my)) / sq(PH), orb = r2 < .2f ? expf(-r2 * 34) : 0, core = r2 < .002f ? expf(-r2 * 4200) : 0, sh = 1;
            V3 q = {field[2][k], field[3][k], 0};
            float near = 1e9f;
            for (int n = 0; n < 5; n++)
                near = fminf(near, sq(q.x - sp[n].x) + sq(q.y - sp[n].y));
            if (near < 7) {
                sh = .30f + .70f * horse_shade(q, .010f, 3), sh *= 1 - .42f * expf(-near * 9);
                for (int n = 0; n < 4; n++)
                    if (horse_me.f[n].z < .1f)
                        sh *= 1 - .55f * (1 - horse_me.f[n].z * 10) * expf(-(sq(q.x - horse_me.f[n].p.x) + sq(q.y - horse_me.f[n].p.y)) * 260);
            }
            float haze = (.35f + .65f * fog) * (mist - .42f), l = field[0][k] * (1 + 1.1f * haze) * mixf(sh, 1, fog * .45f), dust = field[4][k];
            l = fmaxf(0, l) + dust * .30f;
            float R = l * .84f, G = l * .95f, B = l * 1.08f, warm = orb * (.25f + field[0][k] * 1.8f) * (.55f + .45f * sh);
            R += warm * .40f, G += warm * .26f, B += warm * .08f;
            float lum = .3f * R + .5f * G + .2f * B, C[3] = {0}, sm[6], sum = 0;
            int hits = 0, hairs = 0, top = -1;
            float zb = -1e9f;
            for (int e = 0; e < 6; e++) {
                int s = (j * HORSE_SY + e / 2) * horse_my_w + i * HORSE_SX + (e & 1);
                float z = horse_my_z[s];
                sm[e] = lum;
                if (z < -1e8f)
                    continue;
                const horse_Pix *o = horse_my_px + s;
                V3 p = horse_back((i * HORSE_SX + (e & 1) + .5f) * CW / HORSE_SX, (j * HORSE_SY + e / 2 + .5f) * CH / HORSE_SY, -z), V = horse_unit(add3(horse_my_cam, p, -1)), n = horse_unit(horse_v(o->n[0], o->n[1], o->n[2])), t = add3(horse_me.t, p, -1);
                float dl = sqrtf(horse_dot(t, t)) + 1e-3f, fall = dl < 1.6f ? expf(-sq(dl / .60f)) : 0, c[3], sky, key, sheen, rim, wl, ws;
                V3 Hv = horse_unit(add3(horse_my_moon, V, 1));
                t = horse_unit(t);
                if (o->id == HORSE_HAIR) {
                    float tl = horse_dot(n, horse_my_moon), th = horse_dot(n, Hv), sl = sqrtf(fmaxf(0, 1 - tl * tl)), s2 = fmaxf(0, 1 - th * th), lit = .30f + .70f * horse_shade(add3(p, horse_my_moon, .03f), .015f, 1);
                    float s8 = sq(sq(s2)), wt = horse_dot(n, horse_unit(add3(t, V, 1)));
                    sky = .70f, key = sl * lit * .55f, sheen = (.05f * s8 + .30f * sq(sq(s8))) * lit, rim = .025f, wl = fall * .8f, ws = fall * .30f * sq(sq(fmaxf(0, 1 - wt * wt)));
                    hairs++;
                } else {
                    float nl = horse_dot(n, horse_my_moon), nh = fmaxf(0, horse_dot(n, Hv)), nv = fmaxf(0, horse_dot(n, V)), lit = nl > -.1f ? horse_shade(add3(p, n, .012f), .010f, 1) : 0;
                    float h2 = nh * nh, h4 = h2 * h2, h8 = h4 * h4, h16 = h8 * h8, nw = fmaxf(0, horse_dot(n, horse_unit(add3(t, V, 1))));
                    float face = o->id == HORSE_HEAD || o->id == HORSE_EARS ? 1.5f : 1;
                    key = sat(nl) * lit, sky = (.55f + .62f * n.z) * face;
                    sheen = (.035f * h4 + .12f * h8 + .55f * h16 * h16) * lit + (face - 1) * .10f * h2;
                    rim = sq(1 - nv) * (1 - nv) * face * (.26f + .44f * sat(n.z * .8f + .35f));
                    nw *= nw, nw *= nw, nw *= nw;
                    wl = fall * sat(horse_dot(n, t) * .8f + .2f), ws = fall * (.20f * nw + .50f * sq(nw));
                }
                bool far = o->id >= HORSE_LEG && o->id < HORSE_HAIR && ((o->id - HORSE_LEG) % 4 > 1) == (cosf(horse_me.a) < 0);
                float dim = far ? .60f : 1, veil = far ? .020f : 0;
                c[0] = o->c[0] * (sky + key * 2.0f + wl * 5.2f) + o->g * dim * (sheen * .80f + ws) + rim * dim * .66f + dust * .10f + veil;
                c[1] = o->c[1] * (sky + key * 2.0f + wl * 3.5f) + o->g * dim * (sheen * .92f + ws * .68f) + rim * dim * .80f + dust * .115f + veil * 1.15f;
                c[2] = o->c[2] * (sky * 1.1f + key * 2.1f + wl * 1.6f) + o->g * dim * (sheen * 1.06f + ws * .30f) + rim * dim + dust * .14f + veil * 1.4f;
                sm[e] = .3f * c[0] + .5f * c[1] + .2f * c[2];
                for (int a = 0; a < 3; a++)
                    C[a] += c[a];
                hits++;
                if (z > zb)
                    zb = z, top = s;
            }
            int glyph;
            if (!hits)
                glyph = dust > .12f ? horse_dense(.25f + dust) : (int)field[5][k];
            else {
                float lo = 1e9f, hi = 0;
                for (int e = 0; e < 6; e++)
                    lo = fminf(lo, sm[e]), hi = fmaxf(hi, sm[e]), sum += sm[e];
                float in = 6 - hits;
                R = (C[0] + R * in) / 6, G = (C[1] + G * in) / 6, B = (C[2] + B * in) / 6, lum = sum / 6;
                if (hi - lo > .055f + .10f * lum)
                    glyph = horse_match(sm, 1 / fmaxf(.35f, fmaxf(R, B) / fmaxf(lum, 1e-3f)), lum);
                else if (hairs > 2) {
                    static const char *stroke[4] = {"-~=#", "\\\\%&", "||$8", "//%&"};
                    const horse_Pix *o = horse_my_px + top;
                    int d = (int)floorf(atan2f(o->hy, o->hx) / .785398f + .5f) & 3, m = lum < .10f ? 0 : lum < .20f ? 1 : lum < .32f ? 2 : 3;
                    glyph = strchr(horse_my_set, stroke[d][m]) - horse_my_set;
                } else
                    glyph = horse_dense(.34f + .95f * sqrtf(lum) + (g - .5f) * .10f);
            }
            float up = 1 / horse_my_ink[glyph][6];
            if (!hits)
                up = fminf(up, .97f / fmaxf(B, 1e-3f));
            R *= up, G *= up, B *= up;
            if (core > .25f)
                glyph = strchr(horse_my_set, core > .7f ? '@' : '*') - horse_my_set, R += core * 1.1f, G += core * .85f, B += core * .45f;
            tone(&R, &G, &B);
            cell(i, j, horse_my_set[glyph], R, G, B);
        }
    for (int s = 0; s < 2; s++) {
        V3 p = horse_see(horse_my_eye[s]), out = horse_unit(add3(horse_sum(horse_my_hd.s, s ? 1 : -1, horse_my_hd.u, .35f), horse_my_hd.f, .2f));
        int i = (int)floorf(p.x / CW), j = (int)floorf(p.y / CH), a = (int)(p.x * HORSE_SX / CW), b = (int)(p.y * HORSE_SY / CH);
        if (i < 1 || j < 1 || i >= GW - 1 || j >= GH - 1 || horse_dot(out, horse_unit(add3(horse_my_cam, horse_my_eye[s], -1))) < .12f || horse_my_z[b * horse_my_w + a] > p.z + .03f)
            continue;
        cell(i - 1, j, '#', .05f, .05f, .07f), cell(i + 1, j, '#', .05f, .05f, .07f);
        cell(i, j, blink > .5f ? '-' : '@', blink > .5f ? .2f : .86f, blink > .5f ? .22f : .84f, blink > .5f ? .28f : .80f);
    }
}
static void horse_reset(void) {
    horse_my_L = fminf(PH * .42f, PW * .285f), horse_my_F = horse_my_L * HORSE_D, horse_my_cx = PW * .5f, horse_my_cy = PH * .80f;
    horse_my_w = GW * HORSE_SX, horse_my_h = GH * HORSE_SY, horse_my_mw = GW / 8 + 2, horse_my_mh = GH / 8 + 2;
    free(horse_my_z), free(horse_my_px), free(horse_my_mist);
    horse_my_z = malloc(sizeof *horse_my_z * horse_my_w * horse_my_h), horse_my_px = malloc(sizeof *horse_my_px * horse_my_w * horse_my_h), horse_my_mist = malloc(sizeof *horse_my_mist * horse_my_mw * horse_my_mh);
    if (!horse_my_z || !horse_my_px || !horse_my_mist)
        exit(1);
    memset(&horse_me, 0, sizeof horse_me), memset(horse_my_hair, 0, sizeof horse_my_hair);
    for (int n = 0; n < HORSE_DUST; n++)
        horse_my_dust[n].t = 2;
    horse_my_l1 = horse_unit(horse_v(-horse_my_moon.y, horse_my_moon.x, 0)), horse_my_l2 = horse_cross(horse_my_moon, horse_my_l1);
    horse_inks(), horse_ground(), horse_aim();
    horse_me.act = -1, horse_me.a = horse_me.h = horse_me.pb = horse_me.t.x > 0 ? .1f : 3.04f, horse_me.ne = .9f, horse_me.hp = -1;
    horse_me.w = P(horse_me.t.x > 0 ? -.9f : .9f, -.2f), horse_me.old = P(99, 99);
    for (int n = 0; n < 4; n++)
        horse_me.f[n].p = horse_home(n, &horse_me.f[n].yaw), horse_me.f[n].load = 1;
    horse_pose();
    for (int n = 0; n < HORSE_HAIRS; n++) {
        float r = rand1(n * 17 + 5), t = n / (HORSE_MANE - 1.f);
        horse_my_hair[n].tone = rand1(n * 31 + 9), horse_my_hair[n].wave = .6f + .8f * rand1(n * 7 + 3);
        horse_my_hair[n].len = n >= HORSE_MANE + HORSE_LOCK ? .62f + .16f * r : n < HORSE_MANE ? (.27f + .09f * r) * (.75f + .5f * sinf(t * 2.6f)) : .15f + .04f * r;
        horse_root(n, &horse_my_hair[n].root, &horse_my_hair[n].dir);
        for (int k = 0; k < HORSE_HN; k++)
            horse_my_hair[n].p[k] = horse_my_hair[n].q[k] = add3(horse_my_hair[n].root, horse_my_hair[n].dir, horse_my_hair[n].len * k / (HORSE_HN - 1));
    }
    horse_hair(.0167f, 60);
}
static void horse(bool first) {
    float dt = lg_clock(first);
    if (first)
        horse_reset();
    horse_aim();
    if (first)
        horse_me.calm = P(mx, my);
    if (lg_flick(45, 1.4f) && horse_me.act < 0)
        horse_me.shake = 1;
    horse_me.leap += dt;
    if (energy > .2f)
        horse_me.wish = 0;
    else {
        if (horse_me.shake > 0 && (separation(horse_me.calm, P(mx, my)) < .5f * horse_my_L || horse_me.leap > 24))
            horse_me.wish = 6;
        horse_me.shake = 0, horse_me.calm = lerp(horse_me.calm, P(mx, my), 1 - expf(-dt * 6));
    }
    int sub = MAX(1, (int)ceilf(dt / .0168f));
    float h = dt / sub;
    for (int k = 0; k < sub && dt > 0; k++) {
        float want = 0, side = 0, turn = 0;
        horse_me.wish -= h;
        if (horse_me.act < 0) {
            horse_steer(h, &want, &side, &turn);
            if (horse_me.wish > 0 && energy < .2f && fabsf(horse_me.v) < .6f && fabsf(horse_me.om) < .5f && horse_me.f[0].load + horse_me.f[2].load > 1.9f && separation(horse_me.f[0].p, horse_home(0, NULL)) + separation(horse_me.f[2].p, horse_home(2, NULL)) < .32f && (horse_me.parked || (horse_me.far < .30f && fabsf(horse_arc(horse_me.pb - horse_me.a)) < .5f)))
                horse_me.act = horse_me.wish = horse_me.leap = 0;
        }
        horse_move(h, want, side, turn);
    }
    horse_pose();
    if (dt > 0)
        horse_hair(h, sub);
    horse_skin();
    horse_draw();
    horse_paint();
}
#undef HORSE_SX
#undef HORSE_SY
#undef HORSE_SM
#undef HORSE_VM
#undef HORSE_D
#undef HORSE_SE
#undef HORSE_CE
#undef HORSE_CL
#undef HORSE_HN
#undef HORSE_MANE
#undef HORSE_LOCK
#undef HORSE_TAIL
#undef HORSE_HAIRS
#undef HORSE_DUST
