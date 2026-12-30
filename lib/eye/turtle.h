#define TURTLE_F .80f
#define TURTLE_K .60f
#define TURTLE_TS 420
#define TURTLE_LS 256
#define TURTLE_LW 80
#define TURTLE_HS 160
#define TURTLE_HW 160
#define TURTLE_CT 128
#define TURTLE_O 256
#define TURTLE_RIM .845f
#define TURTLE_HEAD .415f
enum { TURTLE_SHELL, TURTLE_BELLY, TURTLE_WING, TURTLE_WINGLOW, TURTLE_PAD, TURTLE_PADLOW, TURTLE_FACE, TURTLE_TAIL };
typedef struct {
    float nx, ny, nz, a, b;
    int id;
} TURTLE_Px;
typedef struct {
    V3 p, n;
    float a, b, x, y, z;
} TURTLE_Vx;
static struct {
    float x, y, a, v, yr, bank, ph, act, eff, look, nod, roll, wish, still, ox, oy, sense, wait, gy, lift, pitch, rud, fold, drift, stuck, tuck;
    int todo;
    bool on;
} turtle_s;
static TURTLE_Px *turtle_px;
static float *turtle_z, turtle_b, turtle_net[TURTLE_CT][TURTLE_CT], turtle_shape[NG][6], turtle_ink[NG], turtle_out[TURTLE_O + 1], turtle_arc[TURTLE_O + 1], turtle_ext[4], turtle_eyes[2][3];
static float turtle_tshell[TURTLE_TS][TURTLE_TS][3], turtle_tbelly[TURTLE_TS][TURTLE_TS][3], turtle_tlimb[2][TURTLE_LS][TURTLE_LW][3], turtle_thead[TURTLE_HS][TURTLE_HW][3];
static int turtle_box[4];
static V3 turtle_fw, turtle_rt, turtle_up;

static float turtle_wrap(float a) { return atan2f(sinf(a), cosf(a)); }
static float turtle_lim(float a, float m) { return fmaxf(-m, fminf(m, a)); }
static float turtle_ease(float dt, float tc) { return 1 - expf(-dt / tc); }
static float turtle_curve(const float (*t)[2], int n, float x) {
    int i = 0;
    while (i < n - 2 && x > t[i + 1][0])
        i++;
    float h = t[i + 1][0] - t[i][0], u = sat((x - t[i][0]) / h), a = t[i][1], b = t[i + 1][1];
    float ma = i ? (b - t[i - 1][1]) / (t[i + 1][0] - t[i - 1][0]) * h : b - a, mb = i < n - 2 ? (t[i + 2][1] - a) / (t[i + 2][0] - t[i][0]) * h : b - a;
    return a + u * (ma + u * (3 * (b - a) - 2 * ma - mb + u * (2 * (a - b) + ma + mb)));
}
static float turtle_wide(int rear, float s) {
    static const float front[][2] = {{0, .165f}, {.14f, .195f}, {.33f, .222f}, {.52f, .198f}, {.72f, .152f}, {.88f, .108f}, {1, .060f}};
    static const float back[][2] = {{0, .180f}, {.30f, .180f}, {.60f, .190f}, {.80f, .180f}, {1, .120f}};
    float w = rear ? turtle_curve(back, 5, s) : turtle_curve(front, 7, s), e = rear ? .75f : .93f;
    return w * (s > e ? sqrtf(fmaxf(.0004f, 1 - sq((s - e) / (1 - e)))) : 1);
}
static float turtle_side(float x) {
    static const float t[][2] = {{-.43f, .150f}, {-.36f, .110f}, {-.255f, .062f}, {-.17f, .122f}, {-.09f, .080f}, {-.005f, .138f}, {.080f, .086f}, {.165f, .140f}, {.250f, .088f}, {.42f, .150f}};
    int i = 0;
    while (i < 8 && x > t[i + 1][0])
        i++;
    return mixf(t[i][1], t[i + 1][1], sat((x - t[i][0]) / (t[i + 1][0] - t[i][0])));
}
static float turtle_at(const float *t, float th) {
    float f = sat(fabsf(th) / LG_PI) * (TURTLE_O - .01f);
    int i = f;
    return mixf(t[i], t[i + 1], f - i);
}
static void turtle_outline(void) {
    static const float p[][2] = {{.468f, 0}, {.482f, .07f}, {.478f, .14f}, {.440f, .225f}, {.365f, .305f}, {.250f, .370f}, {.100f, .402f}, {-.050f, .392f}, {-.185f, .345f}, {-.310f, .258f}, {-.415f, .152f}, {-.485f, .055f}, {-.505f, 0}};
    enum { N = 1200 };
    int n = sizeof p / sizeof *p, last0 = 0;
    float was = 0, wr = p[0][0], len = 0, px = p[0][0], py = 0;
    turtle_out[0] = wr, turtle_arc[0] = 0;
    for (int k = 1; k <= N; k++) {
        float f = k * (n - 1.f) / N, v[2];
        int i = MIN((int)f, n - 2);
        f -= i;
        for (int q = 0; q < 2; q++) {
            float a = i ? p[i - 1][q] : (q ? -p[1][1] : p[1][0]), b = p[i][q], c = p[i + 1][q], d = i < n - 2 ? p[i + 2][q] : (q ? -p[n - 2][1] : p[n - 2][0]);
            v[q] = b + .5f * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
        }
        len += hypotf(v[0] - px, v[1] - py), px = v[0], py = v[1];
        float th = k == N ? LG_PI : atan2f(fmaxf(v[1], 0), v[0]), r = hypotf(v[0], v[1]);
        int to = MIN(TURTLE_O, (int)(th / LG_PI * TURTLE_O + (k == N ? .5f : 0)));
        for (int q = last0 + 1; q <= to; q++) {
            float u = sat((q * LG_PI / TURTLE_O - was) / fmaxf(th - was, 1e-6f));
            turtle_out[q] = mixf(wr, r, u), turtle_arc[q] = len;
        }
        last0 = MAX(last0, to), was = th, wr = r;
    }
    for (int q = 0; q <= TURTLE_O; q++)
        turtle_arc[q] /= len;
}
static float turtle_dome(float rho, float x, float y) {
    float c = cosf(fminf(rho, 1) * 1.5708f);
    return .235f * powf(fmaxf(c, 0), .86f) * (1 + .10f * x) + .010f * expf(-sq(y / .030f)) * step3(.95f, .6f, rho) - .012f * step3(.93f, 1, rho);
}
static void turtle_blur(float *t, int h, int w, int r) {
    float *row = malloc(sizeof(float) * 3 * MAX(h, w));
    if (!row)
        exit(1);
    for (int pass = 0; pass < 2 && r > 0; pass++) {
        int n = pass ? h : w, m = pass ? w : h, step = pass ? w * 3 : 3, over = pass ? 3 : w * 3;
        for (int j = 0; j < m; j++) {
            float *p = t + (size_t)j * over;
            for (int i = 0; i < n; i++)
                for (int c = 0; c < 3; c++) {
                    float s = 0;
                    for (int q = -r; q <= r; q++)
                        s += p[(size_t)MIN(n - 1, MAX(0, i + q)) * step + c];
                    row[i * 3 + c] = s / (2 * r + 1);
                }
            for (int i = 0; i < n; i++)
                for (int c = 0; c < 3; c++)
                    p[(size_t)i * step + c] = row[i * 3 + c];
        }
    }
    free(row);
}
static void turtle_gap(const unsigned char *id, float *d) {
    const int n = TURTLE_TS;
    for (int j = 0; j < n; j++)
        for (int i = 0; i < n; i++) {
            int k = j * n + i;
            d[k] = (i + 1 < n && id[k] != id[k + 1]) || (j + 1 < n && id[k] != id[k + n]) || (i && id[k] != id[k - 1]) || (j && id[k] != id[k - n]) ? .5f : 1e3f;
        }
    for (int j = 1; j < n; j++)
        for (int i = 1; i < n - 1; i++) {
            float *p = d + j * n + i;
            *p = fminf(fminf(*p, p[-1] + 1), fminf(p[-n] + 1, fminf(p[-n - 1], p[-n + 1]) + 1.414f));
        }
    for (int j = n - 2; j >= 0; j--)
        for (int i = n - 2; i > 0; i--) {
            float *p = d + j * n + i;
            *p = fminf(fminf(*p, p[1] + 1), fminf(p[n] + 1, fminf(p[n - 1], p[n + 1]) + 1.414f));
        }
}
static void turtle_bake_shell(void) {
    const int n = TURTLE_TS;
    unsigned char *id = malloc((size_t)n * n);
    float *d = malloc(sizeof(float) * n * n), line = fmaxf(.0132f, 3.0f / turtle_b);
    if (!id || !d)
        exit(1);
    static const float seam[] = {.250f, .080f, -.090f, -.255f}, cx[] = {.165f, -.005f, -.17f}, ck[] = {.20f, -.08f, -.42f};
    for (int j = 0; j < n; j++)
        for (int i = 0; i < n; i++) {
            float x = (j + .5f) / n * 1.1f - .55f, y = (i + .5f) / n * 1.1f - .55f, w = fabsf(y), th = atan2f(w, x), rho = hypotf(x, y) / turtle_at(turtle_out, th), arc = turtle_at(turtle_arc, th);
            int q = 0;
            if (rho > TURTLE_RIM) {
                int m = arc < .045f ? -1 : MIN(11, (int)((arc - .045f) / .955f * 12));
                q = m < 0 ? 20 : 21 + m + (y > 0 ? 12 : 0);
            } else if (w < turtle_side(x)) {
                while (q < 4 && x < seam[q] - .10f * w * (q < 3 ? 1 : -1))
                    q++;
                q += 1;
            } else {
                while (q < 3 && x < cx[q] + ck[q] * (w - .13f))
                    q++;
                q += 6 + (y > 0 ? 4 : 0);
            }
            id[j * n + i] = q;
        }
    turtle_gap(id, d);
    for (int j = 0; j < n; j++)
        for (int i = 0; i < n; i++) {
            float x = (j + .5f) / n * 1.1f - .55f, y = (i + .5f) / n * 1.1f - .55f, w = fabsf(y), ox, oy, gap = d[j * n + i] * 1.1f / n;
            int q = id[j * n + i];
            static const float vx[] = {.275f, .105f, -.065f, -.232f, -.375f}, sx[] = {.195f, .025f, -.150f, -.315f}, sy[] = {.175f, .165f, .155f, .120f};
            float th = atan2f(w, x), rho = hypotf(x, y) / turtle_at(turtle_out, th), c[3];
            if (q < 6)
                ox = vx[q - 1], oy = 0;
            else if (q < 20)
                ox = sx[(q - 6) & 3], oy = sy[(q - 6) & 3];
            else {
                float want = q == 20 ? 0 : .045f + .955f * ((q - 21) % 12 + .80f) / 12;
                int m = 0;
                while (m < TURTLE_O && turtle_arc[m] < want)
                    m++;
                ox = turtle_out[m] * .99f * cosf(m * LG_PI / TURTLE_O), oy = turtle_out[m] * .99f * sinf(m * LG_PI / TURTLE_O);
            }
            float dx = x - ox, dy = w - oy, r = hypotf(dx, dy), a = q < 6 ? atan2f(dy, dx) : atan2f(dx * .6f + dy * .8f, dx * .8f - dy * .6f);
            float turn = a / (q < 6 ? .628f : q < 20 ? .52f : .80f) + rand1(q * 5 + 1) + .55f * (noise(a * 1.7f + q * 13 + 40, r * 9 + q) - .5f), tri = fabsf(turn - floorf(turn) - .5f) * 2, fat = .47f + .55f * (noise(floorf(turn) * 3.7f + q * 11 + 60, r * 8 + q) - .5f);
            float ray = step3(fat + .16f, fat - .16f, tri) * step3(.012f, .040f, r);
            float hue = sat(noise(x * 7 + 20, y * 7 + 30) * .9f - .15f + r * 2.2f), mott = .86f + .28f * noise(x * 30 + 50, y * 30 + 50);
            static const float amber[] = {1.0f, .52f, .11f}, olive[] = {.56f, .52f, .14f}, dark[] = {.135f, .058f, .022f}, pale[] = {1.0f, .90f, .60f};
            float edge = step3(line * 1.25f, line * .65f, gap), rim = q >= 20 ? step3(.965f, .985f, rho) : 0, inner = step3(line * 3.0f, line * 1.5f, gap);
            for (int k = 0; k < 3; k++) {
                c[k] = mixf(amber[k], olive[k], hue) * mott;
                c[k] = mixf(c[k], dark[k], ray * .93f);
                c[k] *= 1 - .45f * inner;
                turtle_tshell[j][i][k] = mixf(c[k], pale[k], fmaxf(edge, rim));
            }
        }
    static const float ps[] = {.330f, .215f, .065f, -.115f, -.270f};
    for (int j = 0; j < n; j++)
        for (int i = 0; i < n; i++) {
            float x = (j + .5f) / n * 1.1f - .55f, y = (i + .5f) / n * 1.1f - .55f, w = fabsf(y), th = atan2f(w, x), arc = turtle_at(turtle_arc, th), rho = hypotf(x, y) / turtle_at(turtle_out, th);
            float half = .255f * sqrtf(sat(1.06f - sq((x + .02f) / .46f)));
            int q = 0;
            if (rho > .86f)
                q = 30 + (int)(arc * 12) + (y > 0 ? 14 : 0);
            else if (w > half)
                q = 60 + (int)((x + .6f) * 5.5f) + (y > 0 ? 10 : 0);
            else {
                while (q < 5 && x < ps[q] - .16f * w * (q < 2 ? -1 : 1) * (q == 2 ? .3f : 1))
                    q++;
                q += y > 0 ? 7 : 0;
            }
            id[j * n + i] = q;
        }
    turtle_gap(id, d);
    for (int j = 0; j < n; j++)
        for (int i = 0; i < n; i++) {
            float x = (j + .5f) / n * 1.1f - .55f, y = (i + .5f) / n * 1.1f - .55f, gap = d[j * n + i] * 1.1f / n, m = .86f + .20f * noise(x * 9 + 9, y * 9 + 9) + .06f * noise(x * 40, y * 40 + 70);
            int q = id[j * n + i];
            float edge = step3(line * 1.2f, line * .6f, gap), blot = q >= 30 && q < 60 ? .55f * step3(line * 2, line * 4, gap) : 0;
            static const float cream[] = {1.0f, .90f, .58f}, seam0[] = {.30f, .17f, .06f};
            for (int k = 0; k < 3; k++)
                turtle_tbelly[j][i][k] = mixf(cream[k] * m, seam0[k], fmaxf(edge * .95f, blot));
        }
    free(id), free(d);
    int r = (int)(1.3f / turtle_b * n / 1.1f + .5f);
    turtle_blur(&turtle_tshell[0][0][0], n, n, r), turtle_blur(&turtle_tbelly[0][0][0], n, n, r);
}
static float turtle_cells(const Point *p, int n, float x, float y, int *who) {
    float a = 9, b = 9;
    for (int k = 0; k < n; k++) {
        float d = sq(p[k].x - x) + sq(p[k].y - y);
        if (d < a)
            b = a, a = d, *who = k;
        else if (d < b)
            b = d;
    }
    return .5f * (sqrtf(b) - sqrtf(a));
}
static void turtle_bake_skin(void) {
    static const float cream[] = {.95f, .83f, .51f}, scale0[] = {.240f, .165f, .066f}, scale1[] = {.100f, .068f, .032f}, horn[] = {.86f, .66f, .30f};
    static Point p[400];
    float line = fmaxf(.0062f, 2.5f / turtle_b);
    for (int rear = 0; rear < 2; rear++) {
        float len = rear ? .31f : .76f, gap = fmaxf(.086f, 30 / turtle_b), high = gap * .87f;
        int n = 0;
        for (int j = -4; j <= 4; j++)
            for (float x = -gap; x < len + gap && n < 400; x += gap)
                p[n] = P(x + (j & 1) * gap * .5f + (rand1(n * 3 + 5 + rear) - .5f) * gap * .34f, j * high + (rand1(n * 7 + 9) - .5f) * gap * .24f + .012f), n++;
        for (int i = 0; i < TURTLE_LS; i++)
            for (int j = 0; j < TURTLE_LW; j++) {
                float s = i / (TURTLE_LS - 1.f), v = j / (TURTLE_LW - 1.f) * 2 - 1, w = turtle_wide(rear, s) * .5f;
                int who = 0;
                float e = turtle_cells(p, n, s * len, v * w, &who), net = step3(line * 1.35f, line * .55f, e), in = step3(line, line * 4, e), g = .75f + .5f * rand1(who * 11 + 3);
                net = fmaxf(net, step3(line * 1.9f, line * .9f, w * (1 - fabsf(v))) * (v > 0 ? .75f : 1));
                for (int k = 0; k < 3; k++)
                    turtle_tlimb[rear][i][j][k] = mixf(mixf(scale0[k], scale1[k], in * .8f) * g, cream[k], net);
            }
    }
    static const float top[][2] = {{.322f, .032f}, {.268f, 0}, {.205f, .040f}, {.262f, .074f}, {.318f, .098f}, {.200f, .118f}, {.262f, .150f}, {.330f, .160f}, {.140f, 0}, {.138f, .080f}, {.138f, .160f}, {.075f, .040f}, {.075f, .120f}, {.010f, 0}, {.010f, .080f}, {.010f, .160f}};
    int n = 0;
    for (int k = 0; k < (int)(sizeof top / sizeof *top); k++) {
        p[n++] = P(top[k][0], top[k][1]);
        if (top[k][1] > 0)
            p[n++] = P(top[k][0], -top[k][1]);
    }
    for (int i = 0; i < TURTLE_HS; i++)
        for (int j = 0; j < TURTLE_HW; j++) {
            float l = i * TURTLE_HEAD / (TURTLE_HS - 1), w = (j / (TURTLE_HW - 1.f) * 2 - 1) * LG_PI, y = w * .092f, u = fabsf(w);
            int who = 0;
            float e = turtle_cells(p, n, l, y, &who), net = step3(line * 1.5f, line * .6f, e) * mixf(.70f, 1, step3(.13f, .17f, l)), in = step3(line, line * 4, e), under = step3(1.75f, 2.15f, u + .25f * step3(.3f, .38f, l)), beak = step3(.350f, .362f, l + .018f * sat(u - .4f));
            float lip = expf(-sq((u - 1.72f) / .10f)) * step3(.29f, .32f, l);
            for (int k = 0; k < 3; k++) {
                float c = mixf(mixf(scale0[k], scale1[k], in * .7f) * (.85f + .4f * rand1((who + 1) / 2 * 5 + 2)), cream[k], net);
                c = mixf(c, cream[k] * .92f, under), c = mixf(c, horn[k] * (.75f + .4f * noise(w * 6 + 20, l * 60)), beak);
                turtle_thead[i][j][k] = c * (1 - .75f * lip);
            }
        }
}
static void turtle_bake(void) {
    turtle_outline(), turtle_bake_shell(), turtle_bake_skin();
    for (int j = 0; j < TURTLE_CT; j++)
        for (int i = 0; i < TURTLE_CT; i++) {
            const int N = 6;
            float a = 9, b = 9, x = i * (float)N / TURTLE_CT, y = j * (float)N / TURTLE_CT;
            for (int v = (int)y - 1; v <= (int)y + 1; v++)
                for (int u = (int)x - 1; u <= (int)x + 1; u++) {
                    int id = ((v + N) % N) * N + (u + N) % N;
                    float d = hypotf(u + rand1(id * 5 + 11) - x, v + rand1(id * 9 + 12) - y);
                    if (d < a)
                        b = a, a = d;
                    else if (d < b)
                        b = d;
                }
            turtle_net[j][i] = expf(-(b - a) * 9);
        }
    for (int g = 0; g < NG; g++) {
        float all = 0;
        for (int q = 0; q < 6; q++) {
            float a = 0;
            for (int y = 0; y < 4; y++)
                for (int x = 0; x < 4; x++)
                    a += font[g][(q / 2) * 4 + y][(q & 1) * 3 + x];
            turtle_shape[g][q] = fminf(1, a / (16 * 255.f) * 1.9f);
        }
        for (int y = 0; y < CH; y++)
            for (int x = 0; x < CW; x++)
                all += font[g][y][x];
        turtle_ink[g] = all / (255.f * CW * CH);
    }
}

static V3 turtle_world(V3 q) { return add3(add3(add3((V3){0}, turtle_fw, q.x * turtle_b), turtle_rt, q.y * turtle_b), turtle_up, q.z * turtle_b); }
static void turtle_axes(void) {
    float ca = cosf(turtle_s.a), sa = sinf(turtle_s.a), cp = cosf(turtle_s.pitch), sp = sinf(turtle_s.pitch), q = sat(turtle_s.roll);
    float w = turtle_s.bank + turtle_s.sense * tau * mixf(q, q * q * (3 - 2 * q), .8f), cr = cosf(w), sr = sinf(w);
    V3 r = {-sa, ca, 0}, u = {-ca * sp, -sa * sp, cp};
    turtle_fw = (V3){ca * cp, sa * cp, sp};
    turtle_rt = add3(add3((V3){0}, r, cr), u, -sr), turtle_up = add3(add3((V3){0}, u, cr), r, sr);
}
static float turtle_goal(float *cx, float *cy, float *ra, float *rb) {
    float b = turtle_b, hx = PW * .5f, hy = PH * .48f / TURTLE_F, mid = PH * .525f / TURTLE_F, x = mx - hx, y = my / TURTLE_F - mid, f = turtle_s.fold, sx = mixf(.94f, .80f, f), sy = mixf(.84f, .74f, f);
    float a0 = fminf(.72f, fmaxf(.36f, (hx - fabsf(x)) / b - sx)), b0 = fminf(.58f, fmaxf(.33f, (hy - fabsf(y)) / b - sy)), px = fmaxf(0, hx - (a0 + sx) * b), py = fmaxf(0, hy - (b0 + sy) * b);
    *ra = a0 * b, *rb = b0 * b, *cx = hx + turtle_lim(x, px), *cy = mid + turtle_lim(y, py);
    return hypotf(fmaxf(0, fabsf(x) - px), fmaxf(0, fabsf(y) - py)) / b;
}
static void turtle_step(float h) {
    float b = turtle_b, cx, cy, ra, rb;
    float out = turtle_goal(&cx, &cy, &ra, &rb), ca = cosf(turtle_s.a), sa = sinf(turtle_s.a);
    turtle_s.fold += (fmaxf(step3(.15f, .70f, out), sat(turtle_s.tuck)) - turtle_s.fold) * turtle_ease(h, .5f);
    if (fabsf(mx - turtle_s.ox) + fabsf(my - turtle_s.oy) > PH * .004f)
        turtle_s.still = 0, turtle_s.ox = mx, turtle_s.oy = my;
    turtle_s.still += h;
    float ty = PH / TURTLE_F, sx = (.80f + .06f * fabsf(sa)) * b, sy = (.70f + .10f * fabsf(sa)) * b;
    float ux = mx - turtle_s.x, uy = my / TURTLE_F - turtle_s.y, ul = 1 / fmaxf(hypotf(ux, uy), 1), round0 = .27f * turtle_s.sense;
    ux *= ul, uy *= ul;
    cx = fmaxf(sx, fminf(PW - sx, mx - (ux * cosf(round0) - uy * sinf(round0)) * .84f * b));
    cy = fmaxf(sy + .17f * b, fminf(ty - sy - (.13f + .17f * sat(.8f - 1.8f * sa)) * b, my / TURTLE_F - (uy * cosf(round0) + ux * sinf(round0)) * .84f * b));
    float lx = cx - turtle_s.x, ly = cy - turtle_s.y, d = hypotf(lx, ly) / b, gaze = step3(1.1f, .45f, d), ll = 1 / fmaxf(d * b, 1);
    turtle_s.stuck = d < .05f && turtle_s.roll <= 0 ? turtle_s.stuck + h : 0;
    if (d > 1.05f && turtle_s.roll <= 0)
        turtle_s.sense = ly * ca - lx * sa >= 0 ? 1 : -1;
    else if (turtle_s.stuck > 2.5f)
        turtle_s.sense = -turtle_s.sense, turtle_s.stuck = 0;
    float tx0 = mixf(lx * ll, ux, gaze), ty0 = mixf(ly * ll, uy, gaze), tl = 1 / fmaxf(hypotf(tx0, ty0), 1e-3f);
    float fx = turtle_s.x + ca * turtle_s.v * .60f, fy = turtle_s.y + sa * turtle_s.v * .60f;
    turtle_s.tuck = (fmaxf(0, sx - fx) + fmaxf(0, fx - PW + sx) + fmaxf(0, sy + .16f * b - fy) + fmaxf(0, fy - ty + sy)) / (.30f * b);
    tx0 = tx0 * tl + (fmaxf(0, sx - fx) - fmaxf(0, fx - PW + sx)) / (.22f * b) * (1 - gaze), ty0 = ty0 * tl + (fmaxf(0, sy + .16f * b - fy) - fmaxf(0, fy - ty + sy)) / (.22f * b) * (1 - gaze);
    float err = turtle_wrap(atan2f(ty0, tx0) - turtle_s.a);
    float rush = sat((d - 1.0f) / 1.7f), push = fmaxf(0, -cosf(turtle_s.ph)) * turtle_s.act;
    float vt = b * (.30f + 1.95f * rush) * (.50f + .50f * sat(cosf(err) * 1.25f)) * (.86f + .42f * push), most = 1.5f + 1.5f * sat(rush * 3);
    bool rolling = turtle_s.roll > 0;
    if (rolling)
        vt = b * .24f, most = 1.4f;
    vt = mixf(vt, fmaxf(-.10f * b, fminf(.9f * b, (lx * ca + ly * sa) * 1.5f)), gaze), most = mixf(most, 1.7f, gaze);
    turtle_s.v += (vt - turtle_s.v) * turtle_ease(h, vt > turtle_s.v ? .28f : .38f);
    turtle_s.yr += (turtle_lim(err * 2.8f, most) - turtle_s.yr) * turtle_ease(h, .16f);
    turtle_s.a = turtle_wrap(turtle_s.a + turtle_s.yr * h);
    turtle_s.x += cosf(turtle_s.a) * turtle_s.v * h, turtle_s.y += sinf(turtle_s.a) * turtle_s.v * h;
    float side = turtle_lim((ly * ca - lx * sa) * 1.1f, .28f * b) * gaze;
    turtle_s.drift += (side - turtle_s.drift) * turtle_ease(h, .35f);
    turtle_s.x -= sinf(turtle_s.a) * turtle_s.drift * h, turtle_s.y += cosf(turtle_s.a) * turtle_s.drift * h;
    turtle_s.bank += (.66f * tanhf(turtle_s.yr * .75f) - turtle_s.bank) * turtle_ease(h, .30f);
    turtle_s.rud += (turtle_lim(err, 1) - turtle_s.rud) * turtle_ease(h, .20f);
    if (turtle_s.wish > 0 && !rolling) {
        float ex = turtle_s.x + ca * .7f * b, ey = turtle_s.y + sa * .7f * b;
        turtle_s.wish -= h;
        if (d < 1.5f && turtle_s.still > .15f && ((ex > .85f * b && ex < PW - .85f * b && ey > .85f * b && ey < ty - .75f * b) || turtle_s.wish < .5f))
            turtle_s.wish = 0, turtle_s.roll = 1e-4f;
    }
    if (rolling && (turtle_s.roll += h / 3.2f) >= 1)
        turtle_s.roll = 0, turtle_s.todo = 2, turtle_s.on = true;
    turtle_s.eff += ((turtle_s.todo > 0 ? .75f : rush) - turtle_s.eff) * turtle_ease(h, .30f);
    turtle_s.wait -= h;
    if (!turtle_s.on && !rolling && (rush > .02f || turtle_s.wait < 0))
        turtle_s.on = true;
    if (turtle_s.on) {
        turtle_s.ph += h * tau * (.34f + .62f * turtle_s.eff) * (cosf(turtle_s.ph) < 0 ? 1.12f : .92f);
        if (turtle_s.ph >= tau) {
            turtle_s.ph -= tau;
            if (turtle_s.todo > 0)
                turtle_s.todo--;
            if (rolling || (rush < .02f && !turtle_s.todo))
                turtle_s.on = false, turtle_s.ph = 0, turtle_s.wait = 3.6f + 2.2f * rand1((uint32_t)(lg_time * 100));
        }
    }
    turtle_s.act += ((turtle_s.on ? .66f + .40f * turtle_s.eff : .06f) - turtle_s.act) * turtle_ease(h, turtle_s.on ? .30f : .55f);
    turtle_s.lift += (-.035f * turtle_s.act * sinf(turtle_s.ph - .5f) + .008f * sinf(lg_time * .9f) - turtle_s.lift) * turtle_ease(h, .15f);
    turtle_s.pitch = .07f * turtle_s.act * sinf(turtle_s.ph + .9f);
    float hx = turtle_s.x + cosf(turtle_s.a) * .40f * b, hy = turtle_s.y + sinf(turtle_s.a) * .40f * b, far = atan2f(my / TURTLE_F - hy, mx - hx), see = turtle_wrap(far - turtle_s.a);
    if (fabsf(see) > 2.5f)
        see = turtle_s.look > 0 ? fabsf(see) : -fabsf(see);
    turtle_s.gy = see;
    if (rolling)
        see *= 1 - .8f * sinf(LG_PI * turtle_s.roll);
    turtle_s.look += turtle_lim((turtle_lim(see, 1.42f) - turtle_s.look) * turtle_ease(h, .085f), 7.5f * h);
    turtle_s.nod += (.05f * sinf(lg_time * .7f) - .4f * turtle_s.pitch - turtle_s.nod) * turtle_ease(h, .3f);
}

static void turtle_tri(const TURTLE_Vx *p, const TURTLE_Vx *q, const TURTLE_Vx *r, int id) {
    int w = GW * 2, h = GH * 3;
    int x0 = MAX(0, (int)ceilf(fminf(p->x, fminf(q->x, r->x)))), x1 = MIN(w - 1, (int)floorf(fmaxf(p->x, fmaxf(q->x, r->x))));
    int y0 = MAX(0, (int)ceilf(fminf(p->y, fminf(q->y, r->y)))), y1 = MIN(h - 1, (int)floorf(fmaxf(p->y, fmaxf(q->y, r->y))));
    float area = (q->x - p->x) * (r->y - p->y) - (q->y - p->y) * (r->x - p->x);
    if (x1 < x0 || y1 < y0 || fabsf(area) < 1e-7f)
        return;
    turtle_box[0] = MIN(turtle_box[0], x0 / 2), turtle_box[1] = MIN(turtle_box[1], y0 / 3), turtle_box[2] = MAX(turtle_box[2], x1 / 2), turtle_box[3] = MAX(turtle_box[3], y1 / 3);
    area = 1 / area;
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            float v = ((i - p->x) * (r->y - p->y) - (j - p->y) * (r->x - p->x)) * area, t = ((q->x - p->x) * (j - p->y) - (q->y - p->y) * (i - p->x)) * area, u = 1 - v - t;
            if (u < -1e-4f || v < -1e-4f || t < -1e-4f)
                continue;
            float z = u * p->z + v * q->z + t * r->z;
            int k = j * w + i;
            if (z <= turtle_z[k])
                continue;
            turtle_z[k] = z;
            turtle_px[k] = (TURTLE_Px){u * p->n.x + v * q->n.x + t * r->n.x, u * p->n.y + v * q->n.y + t * r->n.y, u * p->n.z + v * q->n.z + t * r->n.z, u * p->a + v * q->a + t * r->a, u * p->b + v * q->b + t * r->b, id};
        }
}
static V3 turtle_see(V3 p) {
    float sy = p.y * TURTLE_F - p.z * TURTLE_K, z = p.y * TURTLE_K + p.z * TURTLE_F, big = 1 / (1 - z / (6 * turtle_b));
    return (V3){turtle_s.x + p.x * big, turtle_s.y * TURTLE_F - turtle_s.lift * turtle_b * TURTLE_K + sy * big, z};
}
static void turtle_mesh(TURTLE_Vx *m, int nu, int nv, bool ring, int id, V3 cap) {
    for (int j = 0; j < nv; j++)
        for (int i = 0; i < nu; i++) {
            TURTLE_Vx *p = m + j * nu + i;
            int l0 = i ? i - 1 : ring ? nu - 2 : 0, r0 = i < nu - 1 ? i + 1 : ring ? 1 : nu - 1;
            V3 a = add3(m[j * nu + r0].p, m[j * nu + l0].p, -1), d = add3(m[MIN(j + 1, nv - 1) * nu + i].p, m[MAX(j - 1, 0) * nu + i].p, -1);
            V3 n = {a.y * d.z - a.z * d.y, a.z * d.x - a.x * d.z, a.x * d.y - a.y * d.x};
            float l = sqrtf(n.x * n.x + n.y * n.y + n.z * n.z);
            p->n = l < 1e-3f ? cap : (V3){n.x / l, n.y / l, n.z / l};
            if (p->n.x * cap.x + p->n.y * cap.y + p->n.z * cap.z < 0 && (id == TURTLE_SHELL || id == TURTLE_BELLY))
                p->n = (V3){-p->n.x, -p->n.y, -p->n.z};
            V3 s = turtle_see(p->p);
            turtle_ext[0] = fminf(turtle_ext[0], s.x), turtle_ext[1] = fminf(turtle_ext[1], s.y), turtle_ext[2] = fmaxf(turtle_ext[2], s.x), turtle_ext[3] = fmaxf(turtle_ext[3], s.y);
            p->x = s.x * 2 / CW - .5f, p->y = s.y * 3 / CH - .5f, p->z = s.z;
        }
    for (int j = 0; j + 1 < nv; j++)
        for (int i = 0; i + 1 < nu; i++) {
            TURTLE_Vx *p = m + j * nu + i;
            turtle_tri(p, p + 1, p + nu, id), turtle_tri(p + 1, p + nu + 1, p + nu, id);
        }
}
static TURTLE_Vx turtle_vx[97 * 24];
static void turtle_limb(int side, int rear) {
    enum { N = 34, M = 11 };
    float len = rear ? .31f : .76f, ph = turtle_s.ph, act = turtle_s.act, idle = .045f * sinf(lg_time * .8f + side * .4f);
    V3 at = rear ? (V3){-.315f, .185f, -.035f} : (V3){.300f, .255f, -.035f}, rows[N][3];
    for (int k = 0; k < N; k++) {
        float s = k / (N - 1.f), sw, el, tw;
        if (rear) {
            sw = 1.02f + .35f * s + side * turtle_s.rud * .30f, el = -.10f - .10f * s + act * .16f * sinf(ph * 1 - 1.2f * s + 2.2f) + idle, tw = .20f * side * turtle_s.rud + act * .18f * cosf(ph - s);
        } else {
            float q = ph - .95f * s;
            sw = -.38f + 1.66f * s + turtle_s.fold * .46f - act * .20f * sinf(ph) + idle * .5f, el = .07f + .10f * s + act * (sinf(q) > 0 ? .70f - .28f * turtle_s.fold : .70f) * sinf(q) * (.72f + .28f * s) + idle * (1 + s), tw = act * .62f * cosf(q - .15f) * (.35f + .65f * s) + .05f;
        }
        float cs = cosf(sw), ss = sinf(sw), ce = cosf(el), se = sinf(el), ct = cosf(tw), st = sinf(tw);
        V3 dir = {-ss * ce, cs * ce, se}, c = {cs, ss, 0}, n = {ss * se, -cs * se, ce};
        if (k)
            at = add3(at, dir, len / (N - 1));
        rows[k][0] = at, rows[k][1] = add3(add3((V3){0}, c, ct), n, st), rows[k][2] = add3(add3((V3){0}, n, ct), c, -st);
    }
    for (int low = 0; low < 2; low++) {
        for (int k = 0; k < N; k++) {
            float s = k / (N - 1.f), w = turtle_wide(rear, s) * .5f, th = (rear ? mixf(.050f, .012f, sat(s * 1.5f)) : mixf(.058f, .024f, sat(s * 2.6f)) * mixf(1, .42f, s)) * sqrtf(sat((1.02f - s) * 9));
            for (int j = 0; j < M; j++) {
                float g = j * LG_PI / (M - 1), cu = cosf(g), su = sinf(g) * (low ? -.75f : 1) * (1 + .35f * cu);
                V3 q = add3(add3(rows[k][0], rows[k][1], cu * w), rows[k][2], su * th);
                TURTLE_Vx *p = turtle_vx + k * M + j;
                q.y *= side, p->p = turtle_world(q), p->a = s, p->b = cu;
            }
        }
        turtle_mesh(turtle_vx, M, N, false, (rear ? TURTLE_PAD : TURTLE_WING) + low, turtle_up);
    }
}
static void turtle_neck(void) {
    enum { N = 24, M = 25 };
    static const float wide[][2] = {{0, .118f}, {.08f, .112f}, {.140f, .098f}, {.180f, .104f}, {.230f, .116f}, {.280f, .110f}, {.325f, .086f}, {.365f, .058f}, {.392f, .034f}, {TURTLE_HEAD, .012f}};
    static const float top[][2] = {{0, .064f}, {.08f, .068f}, {.140f, .068f}, {.180f, .080f}, {.230f, .094f}, {.280f, .094f}, {.325f, .078f}, {.365f, .054f}, {.392f, .030f}, {TURTLE_HEAD, .002f}};
    static const float low[][2] = {{0, .074f}, {.08f, .074f}, {.140f, .068f}, {.180f, .068f}, {.230f, .070f}, {.280f, .064f}, {.325f, .058f}, {.365f, .056f}, {.392f, .058f}, {TURTLE_HEAD, .052f}};
    V3 at = {.385f, 0, -.050f};
    float was = 0;
    for (int k = 0; k < N; k++) {
        float l = k == N - 1 ? TURTLE_HEAD : TURTLE_HEAD * powf(k / (N - 1.f), .88f), yaw = turtle_s.look * step3(0, .21f, l), pit = .24f * step3(0, .10f, l) - .20f * step3(.13f, .24f, l) + turtle_s.nod * step3(.05f, .2f, l);
        float cy = cosf(yaw), sy = sinf(yaw), cp = cosf(pit), sp = sinf(pit), w = turtle_curve(wide, 10, l), hi = turtle_curve(top, 10, l), lo = turtle_curve(low, 10, l);
        V3 f = {cy * cp, sy * cp, sp}, r = {-sy, cy, 0}, u = {-cy * sp, -sy * sp, cp};
        at = add3(at, f, l - was), was = l;
        for (int j = 0; j < M; j++) {
            float g = (j / (M - 1.f) * 2 - 1) * LG_PI, c = cosf(g), s = sinf(g);
            TURTLE_Vx *p = turtle_vx + k * M + j;
            p->p = turtle_world(add3(add3(at, r, s * w * (1 - .10f * c * (l > .15f))), u, c * (c > 0 ? hi : lo))), p->a = l, p->b = g;
        }
        if (l < .312f)
            for (int side = 0; side < 2; side++) {
                float g = (side ? 1 : -1) * 1.02f, o = 1.04f;
                V3 e = turtle_see(turtle_world(add3(add3(add3(at, f, .312f - l), r, sinf(g) * w * .92f * o), u, cosf(g) * hi * o)));
                turtle_eyes[side][0] = e.x, turtle_eyes[side][1] = e.y, turtle_eyes[side][2] = e.z;
            }
    }
    turtle_mesh(turtle_vx, M, N, true, TURTLE_FACE, turtle_fw);
    for (int k = 0; k < 8; k++)
        for (int j = 0; j < 9; j++) {
            float t = k / 7.f, g = j * tau / 8, r = .036f * sqrtf(1 - t * t * .98f);
            TURTLE_Vx *p = turtle_vx + k * 9 + j;
            p->p = turtle_world((V3){-.44f - .145f * t, sinf(g) * r - turtle_s.rud * .05f * t, -.035f + cosf(g) * r * .8f - .02f * t}), p->a = t, p->b = g;
        }
    turtle_mesh(turtle_vx, 9, 8, true, TURTLE_TAIL, turtle_fw);
}
static void turtle_hull(void) {
    enum { N = 97, M = 20 };
    float puff = 1 + .012f * sinf(lg_time * 1.3f);
    for (int low = 0; low < 2; low++) {
        for (int j = 0; j < M; j++) {
            float rho = powf(j / (M - 1.f), .80f);
            for (int i = 0; i < N; i++) {
                float th = (i / (N - 1.f) * 2 - 1) * LG_PI, m = (turtle_at(turtle_arc, th) - .045f) / .955f * 12, saw = m - floorf(m);
                float r = rho * turtle_at(turtle_out, th) * (1 + .030f * (saw - .5f) * step3(6, 9, m) * step3(.85f, 1, rho) * step3(11.9f, 11.4f, m)), x = r * cosf(th), y = r * sinf(th);
                TURTLE_Vx *p = turtle_vx + j * N + i;
                float z = low ? -.012f - .120f * sqrtf(fmaxf(0, 1 - powf(rho, 5))) * (1 - .35f * sq(rho)) : turtle_dome(rho, x, y) * puff;
                p->p = turtle_world((V3){x, y, z}), p->a = x, p->b = y;
            }
        }
        turtle_mesh(turtle_vx, N, M, true, low ? TURTLE_BELLY : TURTLE_SHELL, low ? (V3){-turtle_up.x, -turtle_up.y, -turtle_up.z} : turtle_up);
    }
}

static void turtle_tex(const float *t, int h, int w, float y, float x, float *c) {
    y = fminf(fmaxf(y, 0), 1) * (h - 1.01f), x = fminf(fmaxf(x, 0), 1) * (w - 1.01f);
    int j = y, i = x;
    float v = y - j, u = x - i;
    const float *a = t + (j * w + i) * 3, *b = a + w * 3;
    for (int k = 0; k < 3; k++)
        c[k] = (a[k] * (1 - u) + a[k + 3] * u) * (1 - v) + (b[k] * (1 - u) + b[k + 3] * u) * v;
}
static float turtle_caus(float x, float y) {
    x = (x - floorf(x)) * TURTLE_CT, y = (y - floorf(y)) * TURTLE_CT;
    int m = TURTLE_CT - 1, i = (int)x & m, j = (int)y & m, k = (i + 1) & m, l = (j + 1) & m;
    float u = x - floorf(x), v = y - floorf(y);
    return mixf(mixf(turtle_net[j][i], turtle_net[j][k], u), mixf(turtle_net[l][i], turtle_net[l][k], u), v);
}
static void turtle_light(int k, float sx, float sy, float *out) {
    const TURTLE_Px *p = turtle_px + k;
    float z = turtle_z[k], l = 1 / fmaxf(sqrtf(p->nx * p->nx + p->ny * p->ny + p->nz * p->nz), 1e-6f), c[3], wet = 1, shut = 1, b = turtle_b;
    V3 n = {p->nx * l, p->ny * l, p->nz * l};
    float face = n.y * TURTLE_K + n.z * TURTLE_F;
    if (face < 0)
        n = (V3){-n.x, -n.y, -n.z}, face = -face;
    switch (p->id) {
    case TURTLE_SHELL:
        turtle_tex(&turtle_tshell[0][0][0], TURTLE_TS, TURTLE_TS, (p->a + .55f) / 1.1f, (p->b + .55f) / 1.1f, c), wet = 1.3f;
        break;
    case TURTLE_BELLY:
        turtle_tex(&turtle_tbelly[0][0][0], TURTLE_TS, TURTLE_TS, (p->a + .55f) / 1.1f, (p->b + .55f) / 1.1f, c), wet = .5f;
        break;
    case TURTLE_WING:
    case TURTLE_PAD:
        turtle_tex(&turtle_tlimb[p->id == TURTLE_PAD][0][0][0], TURTLE_LS, TURTLE_LW, p->a, p->b * .5f + .5f, c);
        shut = p->id == TURTLE_PAD ? .55f + .45f * step3(.12f, .45f, p->a) : .50f + .50f * step3(.10f, .30f, p->a);
        break;
    case TURTLE_WINGLOW:
    case TURTLE_PADLOW: {
        turtle_tex(&turtle_tlimb[p->id == TURTLE_PADLOW][0][0][0], TURTLE_LS, TURTLE_LW, p->a, p->b * .5f + .5f, c);
        float t = .82f - .55f * step3(.72f, .95f, p->a);
        c[0] = mixf(c[0], .98f, t), c[1] = mixf(c[1], .88f, t), c[2] = mixf(c[2], .58f, t), wet = .5f;
        break;
    }
    case TURTLE_FACE:
        turtle_tex(&turtle_thead[0][0][0], TURTLE_HS, TURTLE_HW, p->a / TURTLE_HEAD, p->b / tau + .5f, c);
        shut = .26f + .74f * step3(.09f, .19f, p->a);
        break;
    default:
        c[0] = .42f, c[1] = .34f, c[2] = .17f, shut = .8f;
    }
    float ry = (sy - (turtle_s.y * TURTLE_F - turtle_s.lift * b * TURTLE_K)), wx0 = sx, wy0 = turtle_s.y + ry * TURTLE_F + z * TURTLE_K, h = -ry * TURTLE_K + z * TURTLE_F, t = lg_time, s = 1.30f / b;
    float sun = sat(n.x * -.56f + n.y * -.42f + n.z * .714f), sky = .5f + .5f * n.z, net = 0;
    if (n.z > .05f)
        net = fminf(turtle_caus(wx0 * s + t * .023f, (wy0 + h * .5f) * s + t * .015f), turtle_caus(wx0 * s * 1.27f - t * .019f + .37f, (wy0 + h * .5f) * s * 1.27f + t * .021f + .61f)), net *= net * sat(n.z * 1.4f);
    V3 to = {mx - sx, my / TURTLE_F - wy0, .55f * b - h};
    float r = to.x * to.x + to.y * to.y + to.z * to.z, near = expf(-r / sq(.62f * b)) * sat(.25f + .75f * (to.x * n.x + to.y * n.y + to.z * n.z) / sqrtf(r + 1));
    float key = (.21f + .29f * sky + (p->id == TURTLE_BELLY || p->id == TURTLE_WINGLOW ? .14f : 0) + 1.12f * sun * sqrtf(sun)) * shut, gl = sat(n.x * -.29f + n.y * .14f + n.z * .945f), rim = 1 - face;
    gl *= gl, gl *= gl, gl *= gl, gl *= gl, rim *= rim * rim;
    float spec = gl * gl * .16f * wet * shut, glow = net * .95f * shut;
    out[0] = c[0] * (key * .98f + glow * .8f + near * .75f) + spec * .8f + glow * .05f + rim * .05f * sky;
    out[1] = c[1] * (key * 1.02f + glow * 1.1f + near * .58f) + spec + glow * .13f + rim * .20f * sky;
    out[2] = c[2] * (key * 1.10f + glow * 1.1f + near * .34f) + spec * 1.05f + glow * .13f + rim * .24f * sky;
}
static char turtle_glyph(const float *v) {
    static const char set[] = " .'`,:;-_=+/\\|^\"~x*o$%#&8@M";
    float best = 1e9f;
    char ch = ' ';
    for (const char *c = set; *c; c++) {
        const float *g = turtle_shape[*c - 32];
        float e = sq(v[0] - g[0]) + sq(v[1] - g[1]) + sq(v[2] - g[2]) + sq(v[3] - g[3]) + sq(v[4] - g[4]) + sq(v[5] - g[5]);
        if (e < best)
            best = e, ch = *c;
    }
    return ch;
}
static void turtle_eye(int k) {
    float x = turtle_eyes[k][0], y = turtle_eyes[k][1], z = turtle_eyes[k][2];
    int i = (int)floorf(x / CW), j = (int)floorf(y / CH), n = MAX(1, (int)(turtle_b * .024f / CW + .5f)), m = MAX(0, (int)(turtle_b * .016f / CH));
    int si = (int)floorf(x * 2 / CW), sj = (int)floorf(y * 3 / CH);
    if (i < n + 1 || j < m + 1 || i >= GW - n - 1 || j >= GH - m - 1 || turtle_z[(size_t)sj * GW * 2 + si] > z + .030f * turtle_b)
        return;
    for (int b = -m; b <= m; b++)
        for (int a = -n; a <= n; a++) {
            float r = sq(a / (n + .35f)) + sq(b / (m + .6f));
            if (r < 1 && turtle_z[(size_t)((j + b) * 3 + 1) * GW * 2 + (i + a) * 2] > -1e8f)
                cell(i + a, j + b, '#', .035f, .030f, .030f);
        }
    cell(i, j - (m > 0), m > 0 ? '8' : '*', 1, 1, .95f);
}

static void turtle(bool first) {
    float dt = lg_clock(first);
    const int wide = GW * 2;
    size_t count = (size_t)wide * GH * 3;
    if (first) {
        turtle_b = fminf(PH * .440f, PW * .250f);
        free(turtle_px), free(turtle_z);
        turtle_px = calloc(count, sizeof *turtle_px), turtle_z = malloc(count * sizeof *turtle_z);
        if (!turtle_px || !turtle_z)
            exit(1);
        for (size_t k = 0; k < count; k++)
            turtle_z[k] = -1e9f;
        turtle_box[0] = turtle_box[1] = 0, turtle_box[2] = turtle_box[3] = -1;
        turtle_bake();
        memset(&turtle_s, 0, sizeof turtle_s);
        float cx, cy, ra, rb;
        turtle_goal(&cx, &cy, &ra, &rb);
        turtle_s.sense = 1, turtle_s.x = cx - ra * .8f, turtle_s.y = cy + rb * .7f, turtle_s.a = -2.2f, turtle_s.v = .3f * turtle_b, turtle_s.wait = 2, turtle_s.ox = mx, turtle_s.oy = my;
        for (int k = 0; k < 90; k++)
            turtle_step(.0167f);
        for (int j = 0, k = 0; j < GH; j++)
            for (int i = 0; i < GW; i++, k++)
                field[5][k] = fbm(i * CW / (PH * .42f), j * CH / (PH * .30f));
    }
    if (lg_flick(45, 3) && turtle_s.roll <= 0)
        turtle_s.wish = 4;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        turtle_step(fminf(left, .0167f));
    for (int j = turtle_box[1] * 3; j < (turtle_box[3] + 1) * 3; j++)
        for (int i = turtle_box[0] * 2; i < (turtle_box[2] + 1) * 2; i++)
            turtle_z[(size_t)j * wide + i] = -1e9f;
    turtle_box[0] = GW, turtle_box[1] = GH, turtle_box[2] = turtle_box[3] = -1;
    turtle_ext[0] = turtle_ext[1] = 1e9f, turtle_ext[2] = turtle_ext[3] = -1e9f;
    turtle_axes();
    turtle_hull(), turtle_neck();
    for (int side = -1; side <= 1; side += 2)
        turtle_limb(side, 0), turtle_limb(side, 1);

    float t = lg_time;
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, v = y / PH, u = x / PW, g = grain[k], r2 = (sq(x - mx) + sq(y - my)) / sq((float)PH);
            float sun = expf(-1.5f * (sq(u - .16f) + sq(v + .12f))), murk = field[5][k] - .5f, orb = r2 < .4f ? expf(-r2 * 26) : 0, core = r2 < .02f ? expf(-r2 * 1100) : 0;
            float R = .012f + .024f * sun + orb * .085f + core * .30f, G = .110f + .190f * sun + murk * .06f + orb * .120f + core * .28f, B = .165f + .225f * sun + murk * .07f + orb * .095f + core * .18f;
            float d = .22f + .24f * sun + murk * .16f + orb * .14f + core * .4f;
            char ch = 0;
            if (i >= turtle_box[0] && i <= turtle_box[2] && j >= turtle_box[1] && j <= turtle_box[3]) {
                float c[3] = {0}, w[6], hi = 0, lo = 9, all = 0, sum = 0, back = (.3f * R + .5f * G + .2f * B) * .5f;
                int n = 0;
                for (int q = 0; q < 6; q++) {
                    size_t s = (size_t)(j * 3 + q / 2) * wide + i * 2 + (q & 1);
                    w[q] = back;
                    if (turtle_z[s] > -1e8f) {
                        float o[3];
                        turtle_light(s, (i + .25f + .5f * (q & 1)) * CW, (j + (q / 2 + .5f) / 3) * CH, o);
                        float l = .3f * o[0] + .5f * o[1] + .2f * o[2] + .004f;
                        w[q] = l, all += l, sum += l * l, n++;
                        for (int e = 0; e < 3; e++)
                            c[e] += o[e] * l;
                    }
                    hi = fmaxf(hi, w[q]), lo = fminf(lo, w[q]);
                }
                if (n > 1) {
                    float mean = (all + (6 - n) * back) / 6, top = fmaxf(hi, .10f);
                    if (n < 6) {
                        for (int q = 0; q < 6; q++)
                            w[q] = w[q] / top * (.62f + .38f * sat(hi * 1.4f));
                        ch = turtle_glyph(w);
                    } else
                        ch = shade(.40f + .58f * sqrtf(sat(mean * 1.3f)), g * .5f);
                    float gain = mean * .60f / (.17f + .83f * turtle_ink[ch - 32]) / (sum / fmaxf(all, 1e-5f));
                    gain = fminf(gain, 1.35f / fmaxf(all / n, 1e-4f) * mean);
                    R = c[0] / all * gain, G = c[1] / all * gain, B = c[2] / all * gain;
                    tone(&R, &G, &B);
                }
            }
            cell(i, j, ch ? ch : shade(d, g), R, G, B);
        }
    if (turtle_box[2] >= 0)
        turtle_eye(0), turtle_eye(1);
    for (int q = 0; q < MIN(90, 12 + GW * GH / 420); q++) {
        float z = .3f + .7f * rand1(q + 11), fx = rand1(q * 3 + 500) + t * .003f * z + .008f * sinf(t * .3f + q), fy = rand1(q * 5 + 900) + t * .0045f * z;
        int i = (int)((fx - floorf(fx)) * GW), j = (int)((fy - floorf(fy)) * GH);
        if (i >= GW || j >= GH || turtle_z[(size_t)(j * 3 + 1) * wide + i * 2] > -1e8f || turtle_z[(size_t)(j * 3 + 1) * wide + i * 2 + 1] > -1e8f)
            continue;
        float near = expf(-(sq(i * CW - mx) + sq(j * CH - my)) / sq(PH * .17f)), l = z * .26f + .65f * near;
        cell(i, j, z > .75f || near > .4f ? 'o' : '*', l * .85f, l * 1.05f, l * .92f);
    }
}
#undef TURTLE_F
#undef TURTLE_K
#undef TURTLE_TS
#undef TURTLE_LS
#undef TURTLE_LW
#undef TURTLE_HS
#undef TURTLE_HW
#undef TURTLE_CT
#undef TURTLE_O
#undef TURTLE_RIM
#undef TURTLE_HEAD
