// ---- manta: a giant oceanic manta that banks after the plankton on your pointer.
// A real surface: height map over span and chord, bent by the wing beat, rasterised into
// a buffer of 2x2 samples per cell, then lit per sample. It lives on a level ground plane
// (x right, y towards you, z up) and the camera looks down on that at an angle.
#define MANTA_U 97  // vertices over the span
#define MANTA_C 30  // and from the front edge to the rear
#define MANTA_T 16  // tail joints
#define MANTA_CT 128
#define MANTA_F .80f // sine and cosine of the camera's height
#define MANTA_K .60f
enum { MANTA_BACK, MANTA_BELLY, MANTA_MOUTH, MANTA_LOBE, MANTA_TAIL, MANTA_FIN, MANTA_EYE };
typedef struct {
    float nx, ny, nz, a, b;
    int id;
} MANTA_Px;
typedef struct {
    V3 p, n;       // world, relative to the body centre
    float a, b;    // where on the skin: across, forward
    float x, y, z; // sample column, sample row, depth
} MANTA_Vx;
static struct {
    float x, y, a, v, yr, bank, ph, amp, eff, sense, head, unroll, gape, loop, wait, roll, still, next, ox, oy, spun, pitch;
    V3 tail[MANTA_T];
} manta_s;
static MANTA_Px *manta_px;
static float *manta_z, manta_caus[MANTA_CT][MANTA_CT], manta_b;
static struct {
    float x, y, d, e, s;
} *manta_pl; // plankton
static int manta_pn;
static V3 manta_fw, manta_rt, manta_up; // body axes in the world

// Outline in half spans, every tenth of the wing: disc 2.2 times wider than long.
static const float manta_le[] = {.385f, .380f, .335f, .312f, .280f, .232f, .165f, .078f, -.036f, -.186f, -.385f, -.62f};
static const float manta_te[] = {-.490f, -.470f, -.375f, -.292f, -.235f, -.203f, -.190f, -.196f, -.216f, -.272f, -.392f, -.54f};
static float manta_tab(const float *t, float u) {
    float f = fminf(fabsf(u), 1) * 9.999f;
    int i = f;
    f -= i;
    float a = i ? t[i - 1] : t[1], b = t[i], c = t[i + 1], d = t[MIN(i + 2, 11)];
    return b + .5f * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
}
static float manta_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float manta_ease(float dt, float tc) { return 1 - expf(-dt / tc); }
static V3 manta_world(V3 q) { return add3(add3(add3((V3){0}, manta_fw, q.x * manta_b), manta_rt, q.y * manta_b), manta_up, q.z * manta_b); }
static void manta_axes(void) {
    float ca = cosf(manta_s.a), sa = sinf(manta_s.a), cp = cosf(manta_s.pitch), sp = sinf(manta_s.pitch);
    float w = manta_s.bank + manta_s.spun, cr = cosf(w), sr = sinf(w);
    V3 r = {-sa, ca, 0}, u = {-ca * sp, -sa * sp, cp};
    manta_fw = (V3){ca * cp, sa * cp, sp};
    manta_rt = add3(add3((V3){0}, r, cr), u, -sr); // the inner wing goes down
    manta_up = add3(add3((V3){0}, u, cr), r, sr);
}
static V3 manta_centre(void) { // the loop is an offset on top of the way over the ground
    float R = manta_s.loop > 0 ? .36f * manta_b : 0, s = sinf(manta_s.pitch) * R, z = (1 - cosf(manta_s.pitch)) * R;
    return (V3){manta_s.x + cosf(manta_s.a) * s, manta_s.y + sinf(manta_s.a) * s, z - manta_b * .05f * manta_s.amp * sinf(manta_s.ph - .5f)};
}
static void manta_step(float h) {
    float b = manta_b, r = .36f * b, big = fmaxf(PH, PW * .5625f), edge = .20f * b;
    float gx0 = fminf(fmaxf(mx, edge), PW - edge), gy0 = fminf(fmaxf(my, edge), PH - edge) / MANTA_F;
    float dx = gx0 - manta_s.x, dy = gy0 - manta_s.y, d = hypotf(dx, dy) + 1e-3f, brg = atan2f(dy, dx), e0 = manta_wrap(brg - manta_s.a);
    if (fabsf(mx - manta_s.ox) + fabsf(my - manta_s.oy) > PH * .004f)
        manta_s.still = 0, manta_s.next = 8, manta_s.ox = mx, manta_s.oy = my;
    manta_s.still += h;
    if (d > 2 * r && fabsf(e0) < 2.7f)
        manta_s.sense = e0 > 0 ? 1 : -1;
    // Aim for the tangent of a circle round the pointer, so it arrives without a sharp corner.
    float off = d > r ? asinf(r / d) : 1.571f + (1 - d / r) * .9f, err = manta_wrap(brg - manta_s.sense * off - manta_s.a);
    float cruise = .125f * big, near = step3(1.7f * r, r, d);
    float vt = fminf(cruise + fmaxf(d - 1.15f * r, 0) * 2.5f, 1.65f * big) * (.28f + .72f * sat(cosf(err) * 1.25f));
    vt = fmaxf(vt, cruise);
    float most = 1.15f + 2.35f * sat((d - 1.2f * r) / r), want = err * 3.4f + near * manta_s.sense * manta_s.v / fmaxf(d, r);
    want = fmaxf(-most, fminf(most, want));
    bool looping = manta_s.loop > 0;
    if (looping)
        want = 0, vt = cruise;
    float hide = 1 - .42f * sat(-cosf(manta_s.a) * (want > 0 ? 1 : -1)); // tilt less when that turns it edge-on to the camera
    manta_s.bank += (1.08f * hide * tanhf(want * .56f) - manta_s.bank) * manta_ease(h, .15f);
    manta_s.yr += (want - manta_s.yr) * manta_ease(h, .15f);
    manta_s.v += (vt - manta_s.v) * manta_ease(h, vt > manta_s.v ? .26f : .20f);
    manta_s.a = manta_wrap(manta_s.a + manta_s.yr * h);
    manta_s.x += cosf(manta_s.a) * manta_s.v * h, manta_s.y += sinf(manta_s.a) * manta_s.v * h;
    // Somersault: wait for a moment if the pointer is far, then loop round it.
    if (manta_s.wait > 0 && !looping) {
        manta_s.wait -= h;
        if (d < 1.4f * b)
            manta_s.wait = 0, manta_s.loop = 1e-4f, manta_s.roll = 0, looping = true;
    }
    if (looping) {
        manta_s.loop += h / (d > 1.7f * b ? .9f : 1.9f); // hurry if the pointer has left
        float t = sat(manta_s.loop), k = manta_ease(h, .55f) * sat(t * 6);
        manta_s.x += (gx0 - cosf(manta_s.a) * .25f * b - manta_s.x) * k, manta_s.y += (gy0 + .22f * b - sinf(manta_s.a) * .25f * b - manta_s.y) * k;
        manta_s.pitch = tau * mixf(t, t * t * (3 - 2 * t), .85f);
        if (manta_s.loop >= 1)
            manta_s.loop = 0, manta_s.pitch = 0, manta_s.v = cruise * 2;
    } else
        manta_s.pitch = 0;
    // Now and then, when left alone, a slow roll that shows the belly.
    if (manta_s.roll <= 0 && manta_s.still > manta_s.next && !looping && manta_s.wait <= 0)
        manta_s.roll = 1e-4f, manta_s.next = manta_s.still + 19;
    if (manta_s.roll > 0) {
        manta_s.roll += h / (manta_s.still < .5f ? 1.6f : 4.4f);
        if (manta_s.roll >= 1)
            manta_s.roll = 0;
    }
    float q = manta_s.roll;
    manta_s.spun = manta_s.sense * tau * q * q * q * (q * (q * 6 - 15) + 10);
    float work = sat((manta_s.v - cruise * 1.3f) / (.75f * big));
    manta_s.eff += (work - manta_s.eff) * manta_ease(h, .30f);
    // Two or three easy beats, then a long glide.
    float easy = .50f * step3(-.15f, .45f, sinf(lg_time * .55f + 1.2f)), amp = fmaxf(.10f + easy, .25f * (work > .05f) + .55f * manta_s.eff);
    if (manta_s.loop > 0 || manta_s.roll > 0)
        amp = .30f;
    manta_s.amp += (amp - manta_s.amp) * manta_ease(h, .45f);
    manta_s.ph = fmodf(manta_s.ph + h * tau * (.27f + .75f * manta_s.eff), tau);
    float feed = manta_s.loop > 0 || manta_s.wait > 0;
    manta_s.unroll += (fmaxf(feed, .45f * near) - manta_s.unroll) * manta_ease(h, .22f);
    manta_s.gape += (feed - manta_s.gape) * manta_ease(h, .20f);
    float seen = manta_wrap(atan2f(my / MANTA_F - manta_s.y - sinf(manta_s.a) * .35f * b, mx - manta_s.x - cosf(manta_s.a) * .35f * b) - manta_s.a);
    seen = looping ? 0 : fmaxf(-1, fminf(1, seen)) * step3(3.1f, 2.5f, fabsf(seen));
    manta_s.head += (seen - manta_s.head) * manta_ease(h, .11f);
    // The tail trails on the path; near its root it is held in line with the body.
    manta_axes();
    float gap = .60f * b / (MANTA_T - 1);
    manta_s.tail[0] = add3(manta_centre(), manta_world((V3){-.475f, 0, .012f}), 1);
    for (int k = 1; k < MANTA_T; k++) {
        V3 *t = manta_s.tail + k, v = add3(*t, t[-1], -1), line = k > 1 ? add3(t[-1], t[-2], -1) : add3((V3){0}, manta_fw, -gap);
        float l = gap / fmaxf(sqrtf(v.x * v.x + v.y * v.y + v.z * v.z), 1e-3f), stiff = k < 3 ? .75f : .12f;
        v = add3(add3((V3){0}, v, l), line, stiff);
        l = gap / fmaxf(sqrtf(v.x * v.x + v.y * v.y + v.z * v.z), 1e-3f);
        *t = add3(t[-1], v, l);
    }
}

// ---- surface
static void manta_tri(const MANTA_Vx *p, const MANTA_Vx *q, const MANTA_Vx *r, int id) {
    int w = GW * 2, h = GH * 2;
    int x0 = MAX(0, (int)ceilf(fminf(p->x, fminf(q->x, r->x)))), x1 = MIN(w - 1, (int)floorf(fmaxf(p->x, fmaxf(q->x, r->x))));
    int y0 = MAX(0, (int)ceilf(fminf(p->y, fminf(q->y, r->y)))), y1 = MIN(h - 1, (int)floorf(fmaxf(p->y, fmaxf(q->y, r->y))));
    float area = (q->x - p->x) * (r->y - p->y) - (q->y - p->y) * (r->x - p->x);
    if (fabsf(area) < 1e-7f)
        return;
    area = 1 / area;
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            float v = ((i - p->x) * (r->y - p->y) - (j - p->y) * (r->x - p->x)) * area;
            float t = ((q->x - p->x) * (j - p->y) - (q->y - p->y) * (i - p->x)) * area, u = 1 - v - t;
            if (u < -1e-4f || v < -1e-4f || t < -1e-4f)
                continue;
            float z = u * p->z + v * q->z + t * r->z;
            int k = j * w + i;
            if (z <= manta_z[k])
                continue;
            manta_z[k] = z;
            manta_px[k] = (MANTA_Px){u * p->n.x + v * q->n.x + t * r->n.x, u * p->n.y + v * q->n.y + t * r->n.y, u * p->n.z + v * q->n.z + t * r->n.z,
                                     u * p->a + v * q->a + t * r->a, u * p->b + v * q->b + t * r->b, id};
        }
}
// Rows of nu vertices: finds the normals, projects and draws.
static void manta_mesh(MANTA_Vx *m, int nu, int nv, V3 at, int id) {
    for (int j = 0; j < nv; j++)
        for (int i = 0; i < nu; i++) {
            MANTA_Vx *p = m + j * nu + i;
            V3 a = add3(m[j * nu + MIN(i + 1, nu - 1)].p, m[j * nu + MAX(i - 1, 0)].p, -1), d = add3(m[MIN(j + 1, nv - 1) * nu + i].p, m[MAX(j - 1, 0) * nu + i].p, -1);
            V3 n = {a.y * d.z - a.z * d.y, a.z * d.x - a.x * d.z, a.x * d.y - a.y * d.x};
            float l = 1 / fmaxf(sqrtf(n.x * n.x + n.y * n.y + n.z * n.z), 1e-9f);
            p->n = (V3){n.x * l, n.y * l, n.z * l};
            float sx = p->p.x, sy = p->p.y * MANTA_F - p->p.z * MANTA_K, z = p->p.y * MANTA_K + p->p.z * MANTA_F;
            float big = 1 / (1 - z / (5.5f * manta_b)); // a touch of perspective
            p->x = (at.x + sx * big) * 2 / CW - .5f, p->y = (at.y * MANTA_F - at.z * MANTA_K + sy * big) * 2 / CH - .5f, p->z = z;
        }
    for (int j = 0; j + 1 < nv; j++)
        for (int i = 0; i + 1 < nu; i++) {
            MANTA_Vx *p = m + j * nu + i;
            manta_tri(p, p + 1, p + nu, id), manta_tri(p + 1, p + nu + 1, p + nu, id);
        }
}
static V3 manta_bend(V3 q) { // the back arches in a loop, the head turns to the pointer
    float k = manta_s.loop > 0 ? 1.45f * sinf(LG_PI * sat(manta_s.loop)) : .10f * manta_s.amp * sinf(manta_s.ph - 1.2f), a = k * q.x;
    if (fabsf(k) > 1e-3f)
        q = (V3){sinf(a) / k - q.z * sinf(a), q.y, (1 - cosf(a)) / k + q.z * cosf(a)};
    float f = fmaxf(q.x - .12f, 0) * step3(.42f, .16f, fabsf(q.y)), t = manta_s.head * .9f * f;
    q.x -= q.y * t * 1.2f, q.y += f * t * 2.2f;
    return q;
}
static float manta_beat(float u, float x) { // angle of the wing at |u|, wave running back and out
    float q = manta_s.ph - .75f * u + 1.35f * (x - .35f), s = sinf(q + .28f * sinf(q)) + .14f * sinf(2 * q + .5f);
    return manta_s.amp * (.20f + 1.20f * powf(u, 1.25f)) * step3(.06f, .34f, u) * s;
}
static void manta_draw(void) {
    static MANTA_Vx top[MANTA_U * MANTA_C], low[MANTA_U * MANTA_C], part[MANTA_U * 24];
    V3 at = manta_centre();
    const int mid = MANTA_U / 2;
    const float du = 1.f / mid, gape = manta_s.gape;
    for (int j = 0; j < MANTA_C; j++) {
        float c = powf(j / (MANTA_C - 1.f), 1.35f);
        for (int side = -1; side <= 1; side += 2) {
            float y = 0, z = 0;
            for (int i = 0; i <= mid; i++) {
                float u = i * du, lead = manta_tab(manta_le, u), rear = manta_tab(manta_te, u), x = mixf(lead, rear, c);
                float tilt = manta_beat(u, x) * (1 - .22f * side * manta_s.bank) + .05f + .10f * u + 1.1f * sq(fmaxf(u - .55f, 0)) * (1 + manta_s.amp) - .12f * u * manta_s.unroll;
                float ct = cosf(tilt), st = sinf(tilt);
                if (i)
                    y += du * ct, z += du * st;
                x -= .10f * u * u * fabsf(st) * (1 - .3f * c); // a raised wing also sweeps back
                // Half thickness: a thin wing, plus the body, which is blunt at the mouth.
                float head = step3(.21f, .15f, u), nose = step3(0, .16f, c), wing = .030f * powf(1 - u, .7f) * sqrtf(sat(c * 5)) * powf(1 - c, .8f);
                float body = expf(-sq(u / .155f) * (1 + sq(u * 3))) * step3(1.02f, .45f, c) * mixf(mixf(nose, 1, .42f * head), 1, nose);
                float hi = wing + .088f * body + .010f * expf(-sq(u * 26)) * step3(1, .6f, c) * nose, lo = wing * .8f + .070f * body;
                float lip = head * step3(.16f, 0, c) * gape;
                hi += .020f * lip, lo += .105f * lip;
                MANTA_Vx *p = top + j * MANTA_U + mid + side * i, *q = low + j * MANTA_U + mid + side * i;
                p->p = manta_world(manta_bend((V3){x, side * (y - st * hi), z + ct * hi}));
                q->p = manta_world(manta_bend((V3){x - .035f * lip, side * (y + st * lo), z - ct * lo}));
                p->a = q->a = side * u, p->b = q->b = mixf(lead, rear, c);
            }
        }
    }
    manta_mesh(top, MANTA_U, MANTA_C, at, MANTA_BACK);
    manta_mesh(low, MANTA_U, MANTA_C, at, MANTA_BELLY);
    // The open front between the lips.
    for (int i = 0; i < MANTA_U; i++)
        for (int j = 0; j < 4; j++) {
            MANTA_Vx p = top[i];
            p.p = add3(add3((V3){0}, top[i].p, 1 - j / 3.f), low[i].p, j / 3.f);
            p.b = j / 3.f;
            part[j * MANTA_U + i] = p;
        }
    manta_mesh(part, MANTA_U, 4, at, MANTA_MOUTH);
    for (int side = -1; side <= 1; side += 2) {
        // Cephalic lobe: one sheet, rolled up like a scroll for the way, a paddle for feeding.
        const int nl = 16, nw = 13;
        float open = manta_s.unroll, dir = manta_s.head * .55f * side - .10f + .10f * open;
        V3 o = {.335f, .150f, .016f};
        for (int j = 0; j < nl; j++) {
            float t = j / (nl - 1.f), wide = mixf(.100f, .125f, open) * (1 - mixf(.62f, .40f, open) * t * t) * (j == nl - 1 ? .35f : 1), roll = mixf(5.4f, 1.0f, open), r = wide / roll, p0 = mixf(.7f, 1.15f, open);
            float fall = (-.02f + .42f * t) * mixf(.8f, 1.15f, open), len = mixf(.215f, .245f, open) / (nl - 1);
            if (j)
                o.x += len * cosf(fall) * cosf(dir - .25f * t), o.y += len * sinf(dir - .25f * t), o.z -= len * sinf(fall);
            for (int i = 0; i < nw; i++) {
                float w = i / (nw - 1.f), a = p0 - w * roll, rr = r * (1 - .22f * w * (1 - open));
                MANTA_Vx *p = part + j * nw + i;
                p->p = manta_world(manta_bend((V3){o.x, side * (o.y + rr * (cosf(a) - cosf(p0))), o.z + rr * (sinf(a) - sinf(p0))}));
                p->a = w, p->b = t;
            }
        }
        manta_mesh(part, nw, nl, at, MANTA_LOBE);
        // Eye, on the side of the head at the base of the lobe.
        for (int j = 0; j < 7; j++)
            for (int i = 0; i < 11; i++) {
                float a = j * LG_PI / 6, w = i * tau / 10, s = sinf(a) * .023f;
                MANTA_Vx *p = part + j * 11 + i;
                p->p = manta_world(manta_bend((V3){.318f + s * cosf(w) * 1.25f, side * (.187f + s * sinf(w)), .014f + .024f * cosf(a)}));
                p->a = a, p->b = w;
            }
        manta_mesh(part, 11, 7, at, MANTA_EYE);
    }
    for (int j = 0; j < 6; j++) // the small dorsal fin
        for (int i = 0; i < 8; i++) {
            float t = i / 7.f, s = j / 5.f;
            MANTA_Vx *p = part + j * 8 + i;
            p->p = manta_world(manta_bend((V3){-.375f - .105f * t - .035f * s * (1 - t * .4f), 0, .022f + .060f * s * powf(sinf(LG_PI * (.12f + .80f * t)), .6f) * (.55f + .45f * t)}));
            p->a = t, p->b = s;
        }
    manta_mesh(part, 8, 6, at, MANTA_FIN);
    for (int j = 0; j < MANTA_T; j++) { // whip
        V3 q = add3(manta_s.tail[j], at, -1);
        float t = j / (MANTA_T - 1.f), r = manta_b * mixf(.017f, .0045f, sqrtf(t));
        V3 v = add3(manta_s.tail[MIN(j + 1, MANTA_T - 1)], manta_s.tail[MAX(j - 1, 0)], -1), s = {-v.y, v.x, 0};
        float l = 1 / fmaxf(hypotf(s.x, s.y), 1e-3f);
        if (hypotf(v.x, v.y) < .2f * fabsf(v.z))
            s = manta_rt, l = 1;
        for (int i = 0; i < 9; i++) {
            float w = i * tau / 8;
            MANTA_Vx *p = part + j * 9 + i;
            p->p = add3(add3(q, s, l * r * cosf(w)), (V3){0, 0, 1}, r * sinf(w));
            p->a = w, p->b = t;
        }
    }
    manta_mesh(part, 9, MANTA_T, at, MANTA_TAIL);
}

// ---- skin and light
static float manta_net(float x, float y) { // bright net of focused light, tiles
    x -= floorf(x), y -= floorf(y);
    x *= MANTA_CT, y *= MANTA_CT;
    int i = (int)x & (MANTA_CT - 1), j = (int)y & (MANTA_CT - 1), k = (i + 1) & (MANTA_CT - 1), l = (j + 1) & (MANTA_CT - 1);
    float u = x - floorf(x), v = y - floorf(y);
    return mixf(mixf(manta_caus[j][i], manta_caus[j][k], u), mixf(manta_caus[l][i], manta_caus[l][k], u), v);
}
static void manta_skin(int k, float sx, float sy, float *out) {
    const MANTA_Px *p = manta_px + k;
    float z = manta_z[k], l = 1 / fmaxf(sqrtf(p->nx * p->nx + p->ny * p->ny + p->nz * p->nz), 1e-6f);
    V3 n = {p->nx * l, p->ny * l, p->nz * l}, at = manta_centre();
    float face = n.y * MANTA_K + n.z * MANTA_F;
    if (face < 0)
        n = (V3){-n.x, -n.y, -n.z}, face = -face;
    float ry = sy - (at.y * MANTA_F - at.z * MANTA_K), wx0 = sx, wy0 = at.y + ry * MANTA_F + z * MANTA_K, wz0 = at.z - ry * MANTA_K + z * MANTA_F;
    float u = fabsf(p->a), x = p->b, y = p->a, alb = .13f, wet = 1;
    float grit = noise(y * 46 + 90, x * 46 + 50), blur = noise(y * 9 + 30, x * 9 + 70);
    switch (p->id) {
    case MANTA_BACK: {
        alb = .030f + .045f * blur * blur + .030f * grit;
        // Shoulder patches: straight front edge along the head, inner edge along the spine,
        // the rear edge runs out to the shoulder. What stays black between them is the T.
        float wob = (blur - .5f) * .05f + (grit - .5f) * .02f, front = .215f - .16f * u * u, back = -.045f + .26f * powf(sat((u - .05f) / .50f), .8f);
        float patch = step3(front + .012f, front - .016f, x + wob * .3f) * step3(back - .075f, back + .075f, x + wob) * step3(.040f, .066f, u + wob * .2f) * step3(.60f, .47f, u + wob);
        alb = mixf(alb, .80f + .10f * grit, patch);
        float rear = x - manta_tab(manta_te, u);
        alb += .16f * step3(.05f, .0f, rear) * step3(.20f, .45f, u) + .12f * step3(.86f, .98f, u);
        alb += .10f * expf(-sq((x + .36f) * 16) - sq((u - .035f - (x + .30f) * -.35f) * 30)); // pale chevron before the fin
        break;
    }
    case MANTA_BELLY: {
        float lead = manta_tab(manta_le, u), rear = manta_tab(manta_te, u), c = (lead - x) / fmaxf(lead - rear, 1e-3f), wob = (blur - .5f) * .10f;
        alb = .84f + .08f * grit;
        alb = mixf(alb, .24f, step3(.58f, .90f, c + wob) * step3(.14f, .34f, u)); // grey rear edge
        alb = mixf(alb, .22f, step3(.80f, .97f, u + wob * .6f));
        alb = mixf(alb, .30f, step3(.05f, .015f, lead - x) * step3(.2f, .4f, u));
        alb = mixf(alb, .20f, step3(.285f, .325f, x + wob * .3f) * step3(.24f, .19f, u)); // dark round the mouth
        for (int g = 0; g < 5; g++) { // gill slits, bowed, closer together to the rear
            float gx = .205f - .060f * g + .35f * sq(u - .06f) - .10f * (u - .11f), in = .052f + .004f * g, ou = .165f - .013f * g;
            float cut = expf(-sq((x - gx) / .0085f)) * step3(in - .012f, in + .010f, u) * step3(ou + .014f, ou - .008f, u);
            float flare = expf(-sq((x - gx + .012f) / .018f)) * expf(-sq((u - ou) / .022f)) * (g == 4 ? 1 : .35f);
            alb *= 1 - .88f * cut, alb *= 1 - .75f * flare;
        }
        for (int s = 0; s < 15; s++) { // everyone's own spots, on the abdomen between and behind the gills
            float qx = -.02f - .30f * rand1(s * 77 + 5), qy = (rand1(s * 91 + 3) - .5f) * .36f, q = .010f + .015f * rand1(s * 13 + 8);
            alb *= 1 - .84f * step3(1.25f, .75f, hypotf((x - qx) * .8f, y - qy) / q);
        }
        wet = .5f;
        break;
    }
    case MANTA_MOUTH: {
        float in = step3(0, .12f, p->b) * step3(1, .88f, p->b) * manta_s.gape;
        alb = mixf(.20f, .015f + .10f * step3(.3f, 1, sinf(y * 130)) * p->b, in);
        wet = 0;
        break;
    }
    case MANTA_LOBE:
        alb = .07f + .05f * grit + .10f * step3(.75f, 1, p->a) * manta_s.unroll;
        break;
    case MANTA_EYE:
        alb = .03f;
        break;
    default:
        alb = .12f + .03f * grit;
    }
    float sky = sat(.5f + .5f * n.z), up = sat(n.z), t = lg_time, s = 1.05f / manta_b;
    float net = fminf(manta_net(wx0 * s + t * .021f, (wy0 + wz0 * .5f) * s + t * .013f), manta_net(wx0 * s * 1.31f - t * .017f + .37f, (wy0 + wz0 * .5f) * s * 1.31f + t * .019f + .61f));
    float light = .30f + .95f * sky * sky + 2.4f * net * up;
    if (p->id < MANTA_MOUTH) { // the fold beside the body, and muscle running out along the wing
        light *= 1 - .26f * expf(-sq((u - .215f) / .055f)) * step3(.30f, .18f, x);
        light *= (.60f + .40f * face) * (.86f + .28f * noise(y * 7 + 20, (x + .5f * u * u) * 34 + 60) * step3(.16f, .30f, u) + .07f);
    }
    float rim = powf(1 - face, 2.6f) * (.25f + .75f * sky);
    if (p->id < MANTA_MOUTH) // the thin front edge catches the light from above
        rim = fmaxf(rim, .75f * step3(.028f, .004f, manta_tab(manta_le, u) - x) * step3(.12f, .30f, u) * (.35f + .65f * sky));
    else if (p->id == MANTA_LOBE)
        rim += .22f * sky + .35f * step3(.80f, 1, p->a) + .35f * step3(.16f, 0, p->a);
    float shine = powf(sat(n.y * .15f + n.z * .98f), 22) * wet;
    float g = expf(-(sq(sx - mx) + sq(sy - my)) / sq(PH * .17f)) * (.4f + .6f * face);
    float pale = sat(alb * 2 - .3f), R = alb * light * mixf(.30f, .87f, pale), G = alb * light * mixf(.70f, 1, pale), B = alb * light * mixf(1.25f, 1.09f, pale);
    R += .008f * sky, G += .022f * sky, B += .046f * sky;
    R += rim * .34f + shine * .05f + net * net * up * .16f, G += rim * .74f + shine * .11f + net * net * up * .42f, B += rim * .88f + shine * .15f + net * net * up * .50f;
    R += g * alb * .35f, G += g * (alb * .95f + .035f), B += g * (alb * .85f + .035f);
    if (p->id == MANTA_EYE && n.z > .82f)
        R += .45f, G += .55f, B += .6f;
    float far = sat(.10f - z / manta_b * .16f); // the lower wing sinks into the blue
    out[0] += mixf(R, .02f, far), out[1] += mixf(G, .15f, far), out[2] += mixf(B, .29f, far);
}

static void manta(bool first) {
    float dt = lg_clock(first);
    manta_b = fminf(PW * .285f, PH * .56f);
    size_t n4 = (size_t)GW * GH * 4;
    if (first) {
        free(manta_px), free(manta_z), free(manta_pl);
        manta_pn = MIN(9000, GW * GH / 17);
        manta_px = calloc(n4, sizeof *manta_px), manta_z = malloc(n4 * sizeof *manta_z), manta_pl = calloc(manta_pn + 1, sizeof *manta_pl);
        if (!manta_px || !manta_z || !manta_pl)
            exit(1);
        memset(&manta_s, 0, sizeof manta_s);
        float q = 2.65f, r = .36f * manta_b, edge = .20f * manta_b;
        manta_s.x = fminf(fmaxf(mx, edge), PW - edge) + cosf(q) * r, manta_s.y = fminf(fmaxf(my, edge), PH - edge) / MANTA_F + sinf(q) * r;
        manta_s.a = q - 1.571f, manta_s.sense = -1, manta_s.v = .125f * PH, manta_s.yr = -.6f, manta_s.bank = -.26f, manta_s.next = 8, manta_s.ph = 2.2f, manta_s.amp = .5f, manta_s.ox = mx, manta_s.oy = my, manta_s.unroll = .45f;
        manta_axes();
        for (int k = 0; k < MANTA_T; k++)
            manta_s.tail[k] = add3(manta_centre(), manta_world((V3){-.475f - .04f * k, .0016f * k * k, .012f}), 1);
        for (int k = 0; k < manta_pn; k++)
            manta_pl[k].x = rand1(k * 3 + 1), manta_pl[k].y = rand1(k * 7919 + 2), manta_pl[k].d = rand1(k * 31 + 3), manta_pl[k].s = rand1(k * 57 + 4);
        for (int j = 0; j < MANTA_CT; j++) // caustic net: borders of drifting cells
            for (int i = 0; i < MANTA_CT; i++) {
                float a = 9, b = 9;
                const int N = 6;
                float x = i * (float)N / MANTA_CT, y = j * (float)N / MANTA_CT;
                for (int v = (int)y - 1; v <= (int)y + 1; v++)
                    for (int u = (int)x - 1; u <= (int)x + 1; u++) {
                        int id = ((v + N) % N) * N + (u + N) % N;
                        float d = hypotf(u + rand1(id * 5 + 11) - x, v + rand1(id * 9 + 12) - y);
                        if (d < a)
                            b = a, a = d;
                        else if (d < b)
                            b = d;
                    }
                manta_caus[j][i] = expf(-(b - a) * 7.5f);
            }
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++)
                field[5][k] = fbm(i * CW / (PH * .30f), j * CH / (PH * .22f));
    }
    if (lg_flick(45, 3) && manta_s.loop <= 0 && manta_s.wait <= 0)
        manta_s.wait = 1.8f;
    int steps = MAX(1, (int)ceilf(dt / .02f));
    for (int k = 0; k < steps && dt > 0; k++)
        manta_step(dt / steps);
    manta_axes();
    for (size_t k = 0; k < n4; k++)
        manta_z[k] = -1e9f;
    manta_draw();
    float t = lg_time;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, g = grain[k], r2 = (sq(x - mx) + sq(y - my)) / sq((float)PH);
            float slant = (x / PH - .75f) / (1.25f + v * .9f);
            float ray = sq(noise(slant * 8 + 40 + .02f * t, t * .06f)) * sq(noise(slant * 19 + 9 - .03f * t, t * .09f + 7) * .6f + .5f) * powf(1 - v * .86f, 1.6f);
            float murk = field[5][k] - .5f, orb = expf(-r2 * 34) + .8f * expf(-r2 * 700), deep = 1 - v;
            float R = .020f + .024f * deep + ray * .12f + orb * .05f, G = .185f + .185f * deep + ray * .50f + orb * .22f + murk * .05f, B = .37f + .25f * deep + ray * .50f + orb * .20f + murk * .07f;
            float d = .36f + .14f * deep + ray * .42f + orb * .16f + murk * .14f;
            float sum[3] = {0}, hit = 0;
            for (int q = 0; q < 4; q++) {
                int s = (j * 2 + (q >> 1)) * GW * 2 + i * 2 + (q & 1);
                if (manta_z[s] > -1e8f)
                    hit += .25f, manta_skin(s, (i + .25f + .5f * (q & 1)) * CW, (j + .25f + .5f * (q >> 1)) * CH, sum);
            }
            if (hit > 0) {
                float in = .25f / hit, sr = sum[0] * in, sg = sum[1] * in, sb = sum[2] * in;
                tone(&sr, &sg, &sb);
                float lum = .3f * sr + .5f * sg + .2f * sb;
                R = mixf(R, sr, hit), G = mixf(G, sg, hit), B = mixf(B, sb, hit), d = mixf(d, .36f + .55f * sqrtf(lum), hit);
            }
            cell(i, j, shade(d, g), R, G, B);
        }
    // Plankton: dim specks that flash where the pointer or a wing tip stirs the water.
    V3 at = manta_centre();
    Point tip[2];
    for (int s = 0; s < 2; s++) {
        V3 q = add3(at, manta_world((V3){-.33f, s ? .93f : -.93f, .12f}), 1);
        tip[s] = P(q.x, q.y * MANTA_F - q.z * MANTA_K);
    }
    float fade = expf(-dt / 1.7f), stir = manta_s.v / PH;
    for (int k = 0; k < manta_pn; k++) {
        float x = (manta_pl[k].x + .012f * sinf(t * .21f + k)) * PW, y = manta_pl[k].y + t * .0035f * (.4f + manta_pl[k].d);
        y = (y - floorf(y)) * PH;
        float hot = expf(-(sq(x - mx) + sq(y - my)) / sq(PH * (.045f + .085f * manta_pl[k].s)));
        for (int s = 0; s < 2; s++)
            hot = fmaxf(hot, sat(.25f + stir * 2) * expf(-(sq(x - tip[s].x) + sq(y - tip[s].y)) / sq(PH * .055f)));
        manta_pl[k].e = fmaxf(manta_pl[k].e * fade, hot);
        int i = (int)floorf(x / CW), j = (int)(y / CH);
        if ((unsigned)i >= (unsigned)GW || (unsigned)j >= (unsigned)GH)
            continue;
        bool over = manta_z[j * 2 * GW * 2 + i * 2] > -1e8f;
        float e = manta_pl[k].e * (.75f + .25f * sinf(t * 2.3f + k * 1.7f));
        if (over && manta_pl[k].d < .72f)
            continue;
        if (e < .06f && (manta_pl[k].s > .16f || over))
            continue;
        uint32_t c = cells[j * GW + i];
        char ch = e > .55f ? '8' : e > .25f ? 'o' : e > .06f ? '*' : '+'; // never thinner than the water, or it reads as a hole
        cell(i, j, ch, (c >> 16 & 255) / 255.f * .85f + .05f + e * .50f, (c >> 8 & 255) / 255.f * .85f + .08f + e * .95f, (c & 255) / 255.f * .85f + .08f + e * .80f);
    }
}
#undef MANTA_U
#undef MANTA_C
#undef MANTA_T
#undef MANTA_CT
#undef MANTA_F
#undef MANTA_K
