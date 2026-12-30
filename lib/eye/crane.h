#define U crane_u
#define DOT crane_dot
#define UNIT crane_unit
#define CROSS crane_cross
#define NODES 8
#define RIBS 9
#define RISE .52f
#define TEX 512
#define VMAX 200
#define FMAX 330
#define SPRINGS 9
#define SUN 224
enum { CRANE_X, CRANE_Y, CRANE_YAW, CRANE_PITCH, CRANE_ROLL, CRANE_LIFT, CRANE_BEND, CRANE_SWAY, CRANE_GUST };
enum { CRANE_WING = 2 * NODES * 5, CRANE_EDGE = CRANE_WING + 2 * RIBS * 4, CRANE_HUMP = CRANE_EDGE + 12, CRANE_HORN, CRANE_JAW = CRANE_HORN + 2, CRANE_CHIN, CRANE_LEG, CRANE_VERTS = CRANE_LEG + 12 };
typedef struct {
    short v[3], mate[3];
    unsigned char mark, back, seam, part;
} crane_Face;
typedef struct {
    float a[3], b[3], c[3], z[3], w[3], u[3], v[3], line[3], lit, dim, sky, cool, rim;
    V3 n, face;
    float red, soft, gild;
    bool rear;
} crane_Plane;
typedef struct {
    float fold, wing, strip, neck, tail, head;
} crane_Fold;
static float crane_u, crane_s[SPRINGS], crane_v[SPRINGS], crane_goal[SPRINGS], crane_calm, crane_act, crane_beat, crane_amp, crane_lx, crane_ly, crane_wish, crane_clock, crane_off;
static float crane_eye[2][3], crane_past[64][3], crane_head[2], crane_box[4];
static int crane_fig, crane_faces, crane_at, crane_cells[4];
static bool crane_rest;
static int crane_kind;
static crane_Face crane_f[FMAX];
static crane_Plane crane_p[FMAX];
static float crane_uv[2][VMAX][2], *crane_z, *crane_wall, *crane_soft, crane_tex[TEX][TEX], crane_gold[TEX][TEX];
static unsigned short *crane_id;
static float crane_map[SUN][SUN];
static V3 crane_sx, crane_sy, crane_sz, crane_mid;
static unsigned char *crane_many;
static V3 crane_q[VMAX], crane_see[VMAX], crane_F, crane_U, crane_R, crane_lamp;
static const char crane_set[] = " .,:;-~+=*o%#@'`^_/\\|!<>\"";
static const char crane_ramp[] = " .,:;~+=*%#@";
static float crane_ink[sizeof crane_set][7];
static bool crane_even[sizeof crane_set];
static const float crane_neck[2][7][2] = {{{44, .16f}, {54, .145f}, {62, .13f}, {66, .12f}, {58, .06f}, {-30, .14f}, {-34, .12f}}, {{24, .19f}, {60, .20f}, {84, .19f}, {66, .17f}, {30, .13f}, {-12, .20f}, {-20, .18f}}};
static const float crane_tail[2][7][2] = {{{40, .11f}, {44, .11f}, {46, .11f}, {46, .11f}, {44, .10f}, {42, .10f}, {40, .10f}}, {{-22, .17f}, {42, .20f}, {-34, .19f}, {44, .18f}, {-28, .16f}, {40, .14f}, {14, .20f}}};
static const float crane_slim[2][2][8] = {{{.17f, .130f, .108f, .094f, .082f, .086f, .052f, 0}, {.16f, .118f, .098f, .080f, .061f, .042f, .022f, 0}}, {{.17f, .135f, .112f, .098f, .090f, .150f, .104f, .034f}, {.17f, .118f, .108f, .098f, .086f, .066f, .165f, 0}}};

static float crane_dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 crane_cross(V3 a, V3 b) { return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 crane_unit(V3 a) { return add3((V3){0}, a, 1 / sqrtf(crane_dot(a, a) + 1e-12f)); }
static V3 crane_mix(V3 a, V3 b, float t) { return (V3){mixf(a.x, b.x, t), mixf(a.y, b.y, t), mixf(a.z, b.z, t)}; }
static V3 crane_sum(V3 a, float x, V3 b, float y, V3 c, float z) { return add3(add3(add3((V3){0}, a, x), b, y), c, z); }
static float crane_clamp(float x, float a, float b) { return fminf(b, fmaxf(a, x)); }
static int crane_rib(int side, int k, int j) { return CRANE_WING + side * RIBS * 4 + k * 4 + j; }
static int crane_node(int tail, int n, int k) {
    if (!n && (k == 1 || k == 3))
        return crane_rib(k == 3, tail ? 0 : RIBS - 1, 0);
    return (tail * NODES + n) * 5 + k;
}
static void crane_face(int a, int b, int c, int mark, bool back) {
    if (a != b && b != c && a != c && crane_faces < FMAX) {
        int n = crane_faces++;
        crane_f[n] = (crane_Face){{a, b, c}, {-1, -1, -1}, mark, back, n < 14 * 8, crane_kind};
    }
}
static void crane_quad(int a, int b, int c, int d, int mark, bool back) {
    crane_face(a, b, c, (mark & 1) | (mark & 2) | 0, back), crane_face(a, c, d, (mark & 4 ? 2 : 0) | (mark & 8 ? 4 : 0), back);
}
static V3 crane_finger(int k, int j) {
    static const V3 wrist = {.30f, .10f, .50f}, tip[5] = {{-.50f, 0, .16f}, {-.68f, 0, .50f}, {-.62f, .02f, .84f}, {-.36f, .04f, 1.10f}, {.04f, .06f, 1.24f}};
    V3 root = {mixf(-.34f, .34f, k / 8.f), 0, .12f}, arm, end;
    arm = crane_mix((V3){-.32f, .02f, .20f}, wrist, sat(k / 4.f));
    end = tip[k / 2];
    if (k & 1) {
        end = crane_mix(tip[k / 2], tip[k / 2 + 1], .5f);
        end = crane_mix(wrist, end, .84f), end.y -= .20f;
    }
    return j == 0 ? root : j == 1 ? arm : j == 3 ? end : crane_mix(arm, end, .52f);
}
static V3 crane_flat(int fig, int k, int j) {
    float x = mixf(-.38f, .38f, k / 8.f);
    if (!fig)
        return (V3){x * (1 - j / 3.f), 0, mixf(.13f, 1, j / 3.f)};
    V3 out = {(k - 4) * .125f, 0, 1 - abs(k - 4) * .125f}, in = {(k - 4) * .10475f, 0, .25f + .12f * (1 - abs(k - 4) * .25f)};
    return j == 0 ? (V3){x, 0, .13f} : j == 1 ? in : j == 3 ? out : crane_mix(in, out, .5f);
}
static void crane_hem(int fig, int back, int j, V3 *flat, V3 *fold) {
    float g = back ? -1 : 1;
    if (!fig) {
        V3 root = {.38f, 0, .13f}, way = UNIT((V3){-.38f, 0, .87f}), e = {.5f - j / 6.f, 0, .5f + j / 6.f}, d = add3(e, root, -1);
        V3 side = add3(d, way, -DOT(d, way));
        *flat = e, *fold = add3(e, side, -1.97f), fold->y = -.016f;
        flat->x *= g, fold->x = fold->x * g - .362f * (fold->z - .13f);
        return;
    }
    int k = back ? 0 : 8;
    V3 a = crane_flat(1, k, j), b = crane_flat(1, k - (int)g, j), c = crane_finger(k, j), d = crane_finger(k - (int)g, j);
    *flat = crane_mix(a, b, .6f), *fold = crane_mix(c, d, .55f), fold->y -= .02f;
}
static void crane_net(void) {
    crane_faces = 0;
    for (int t = 0; t < 2; t++)
        for (int n = 0; n < NODES - 1; n++)
            for (int k = 0; k < 4; k++)
                crane_quad(crane_node(t, n, k), crane_node(t, n + 1, k), crane_node(t, n + 1, k + 1), crane_node(t, n, k + 1), 15, false);
    for (int s = 0; s < 2; s++) {
        crane_kind = 1 + s;
        for (int k = 0; k < RIBS - 1; k++)
            for (int j = 0; j < 3; j++)
                crane_quad(crane_rib(s, k, j), crane_rib(s, k, j + 1), crane_rib(s, k + 1, j + 1), crane_rib(s, k + 1, j), 15, false);
        crane_kind = 0;
        for (int b = 0; b < 2; b++)
            for (int j = 0; j < 3; j++) {
                int e = CRANE_EDGE + s * 6 + b * 3, r = b ? 0 : RIBS - 1;
                if (j < 2)
                    crane_quad(crane_rib(s, r, j), crane_rib(s, r, j + 1), e + j + 1, e + j, 15, true);
                else
                    crane_face(crane_rib(s, r, 2), crane_rib(s, r, 3), e + 2, 7, true);
            }
        int m = crane_rib(s, 4, 0), k0 = crane_node(0, 0, s ? 4 : 0), k1 = crane_node(1, 0, s ? 4 : 0);
        for (int k = 0; k < RIBS - 1; k++)
            crane_face(CRANE_HUMP, crane_rib(s, k, 0), crane_rib(s, k + 1, 0), (k == 0) | 2 | (k == RIBS - 2) * 4, false);
        crane_face(CRANE_HUMP, crane_node(0, 0, 2), crane_rib(s, RIBS - 1, 0), 7, false), crane_face(CRANE_HUMP, crane_node(1, 0, 2), crane_rib(s, 0, 0), 7, false);
        crane_face(crane_rib(s, RIBS - 1, 0), k0, m, 3, true), crane_face(crane_rib(s, 0, 0), k1, m, 3, true), crane_face(k0, k1, m, 1, true);
        crane_kind = 3;
        crane_face(crane_node(0, 5, 2), crane_node(0, 5, s ? 3 : 1), CRANE_HORN + s, 7, true);
        crane_kind = 4;
        crane_face(crane_node(0, 5, s ? 3 : 1), CRANE_JAW, CRANE_CHIN, 7, true);
        crane_kind = 5;
        for (int l = 0; l < 2; l++)
            crane_face(CRANE_LEG + s * 6 + l * 3, CRANE_LEG + s * 6 + l * 3 + 1, CRANE_LEG + s * 6 + l * 3 + 2, 7, true);
    }
    for (int i = 0; i < crane_faces; i++)
        for (int a = 0; a < 3; a++)
            for (int k = 0; k < crane_faces && crane_f[i].mate[a] < 0; k++)
                for (int b = 0; k != i && b < 3; b++) {
                    int p = crane_f[i].v[a], q = crane_f[i].v[(a + 1) % 3], x = crane_f[k].v[b], y = crane_f[k].v[(b + 1) % 3];
                    if (((p == x && q == y) || (p == y && q == x)) && crane_f[k].back == crane_f[i].back)
                        crane_f[i].mate[a] = k;
                }
}
static void crane_chain(int fig, int tail, const crane_Fold *o, float aim, float bend, float sway) {
    float q = tail ? o->tail : o->neck, g = tail ? -1 : 1;
    const float(*t)[2] = tail ? crane_tail[fig] : crane_neck[fig];
    const float *slim = crane_slim[fig][tail];
    V3 at = {g * mixf(.34f, fig ? .36f : .33f, o->fold), mixf(0, fig ? .02f : -.03f, o->fold), 0}, way[NODES];
    for (int n = 0; n < NODES - 1; n++) {
        float p = t[n][0] * .0174533f + bend * n * (tail ? 1 : .5f), y = sway * (n + 1), f = tail || n < 5 ? q : o->head;
        if (!tail && n >= 5)
            p = aim + (n - 5) * -.08f;
        p *= f, y *= f;
        way[n] = (V3){g * cosf(p) * cosf(y), sinf(p), sinf(y)};
    }
    way[NODES - 1] = way[NODES - 2];
    for (int n = 0; n < NODES; n++) {
        float s = n / 7.f, f = tail || n < 6 ? q : o->head;
        V3 d = n ? UNIT(add3(way[n - 1], way[n], 1)) : way[0], side = UNIT(add3((V3){0, 0, 1}, d, -d.z)), up = add3((V3){0}, CROSS(side, d), g);
        if (n == 5 && !tail)
            d = way[5], side = UNIT(add3((V3){0, 0, 1}, d, -d.z)), up = CROSS(side, d);
        float sx = .34f + .66f * s, ix = mixf(.38f, 1, s), iy = .13f * (1 - s), ox = .5f + .5f * s, oy = .5f * (1 - s);
        float roof = (fig ? tail && n > 5 ? .35f : !tail && n > 4 ? .80f : 1.0f : 1.08f) * f, wide = mixf(iy, slim[n], f), more = mixf(oy - iy, slim[n] * .72f, f), turn = roof + 2.95f * f;
        float ahead = mixf(ix - sx, fig && tail && n == 6 ? -.07f : 0, f), after = mixf(ox - ix, 0, f);
        int base = (tail * NODES + n) * 5;
        crane_q[base + 2] = at;
        for (int k = -1; k <= 1; k += 2) {
            V3 in = crane_sum(d, ahead, side, k * cosf(roof) * wide, up, -sinf(roof) * wide), out;
            in = add3(at, in, 1);
            out = add3(in, crane_sum(d, after, side, k * cosf(turn) * more, up, -sinf(turn) * more), 1);
            if (!n) {
                V3 keel = fig ? (V3){tail ? -.26f : .24f, tail ? -.17f : -.25f, 0} : (V3){g * .05f, -.36f, 0};
                out = crane_mix((V3){g * .5f, 0, k * .5f}, keel, o->fold), out.y -= .18f * sinf(o->fold * LG_PI);
            }
            crane_q[base + 2 + k] = in, crane_q[base + 2 + 2 * k] = out;
        }
        if (n == 5 && !tail) {
            for (int k = 0; k < 2; k++)
                crane_q[CRANE_HORN + k] = crane_mix(crane_mix(at, crane_q[base + 1 + 2 * k], .5f), add3(at, crane_sum(d, -.30f, up, .10f, side, k ? .10f : -.10f), 1), fig * o->head);
            crane_q[CRANE_JAW] = add3(at, crane_sum(d, .27f, up, -.225f, side, 0), fig * o->head);
            crane_q[CRANE_CHIN] = add3(at, crane_sum(d, -.01f, up, -.125f, side, 0), fig * o->head);
        }
        if (n < NODES - 1)
            at = add3(at, way[n], mixf(.66f / 7, t[n][1], tail || n < 5 ? q : o->head));
    }
}
static V3 crane_hinge(V3 p, const float *turn, const float *at) {
    float y = 0, z = at[0], a = 0;
    if (p.z <= at[0])
        return p;
    for (int k = 0; k < 3; k++) {
        float end = k < 2 ? at[k + 1] : 9, l = fminf(p.z, end) - at[k];
        a += turn[k];
        y += sinf(a) * l, z += cosf(a) * l;
        if (p.z <= end)
            break;
    }
    return (V3){p.x, y + p.y * cosf(a), z - p.y * sinf(a)};
}
static void crane_pose(int fig, const crane_Fold *o, float aim) {
    float flap = crane_amp * sinf(crane_beat), lag = crane_amp * sinf(crane_beat - .9f), late = crane_amp * sinf(crane_beat - 1.7f), lift = crane_s[CRANE_LIFT], bend = crane_s[CRANE_BEND], sway = crane_s[CRANE_SWAY];
    static const float hold[2][3] = {{.36f, -.14f, -.18f}, {.52f, -.16f, -.18f}}, joint[2][3] = {{.13f, .42f, .71f}, {.12f, .50f, .86f}};
    crane_chain(fig, 0, o, aim, bend * .35f + lag * .05f, sway * .7f), crane_chain(fig, 1, o, 0, -bend - late * .06f, -sway);
    for (int s = 0; s < 2; s++) {
        float g = s ? 1 : -1, turn[3] = {(hold[fig][0] + lift + flap) * o->wing, (hold[fig][1] + lift * .5f + lag * .6f) * o->wing, (hold[fig][2] + lift * .6f + late * .6f) * o->wing};
        for (int k = 0; k < RIBS; k++)
            for (int j = 0; j < 4; j++) {
                V3 a = crane_flat(fig, k, j), b = fig ? crane_finger(k, j) : a;
                if (!fig)
                    b.y = .115f * (1 - abs(k - 4) * .25f) * (1 - j / 3.f), b.x = b.x * .95f - .105f * j;
                V3 p = crane_mix(a, b, fig ? o->strip : o->wing);
                if (fig && j)
                    p.y += .10f * sinf(o->strip * LG_PI) * (k & 1 ? -1 : 1);
                p = crane_hinge(p, turn, joint[fig]), p.z *= g;
                crane_q[crane_rib(s, k, j)] = p;
            }
        for (int b = 0; b < 2; b++)
            for (int j = 0; j < 3; j++) {
                V3 a, c, p;
                crane_hem(fig, b, j, &a, &c);
                float w = .5f - .5f * cosf(o->strip * LG_PI), l = .5f * sqrtf(DOT(add3(a, c, -1), add3(a, c, -1)));
                p = crane_mix(a, c, w), p.y -= sinf(o->strip * LG_PI) * l;
                p = crane_hinge(p, turn, joint[fig]), p.z *= g;
                crane_q[CRANE_EDGE + s * 6 + b * 3 + j] = p;
            }
        for (int l = 0; l < 2; l++) {
            static const V3 foot[2][3] = {{{.27f, -.08f, .10f}, {.12f, -.10f, .10f}, {.33f, -.47f, .19f}}, {{-.10f, -.08f, .10f}, {-.29f, -.07f, .10f}, {-.11f, -.45f, .19f}}};
            static const V3 idle[3] = {{.10f, 0, .20f}, {.20f, 0, .20f}, {.15f, 0, .30f}};
            for (int k = 0; k < 3; k++) {
                V3 a = idle[k], b = fig ? foot[l][k] : (V3){0, -.10f, 0};
                a.x = l ? -a.x : a.x;
                a = crane_mix(a, b, o->fold), a.z *= g;
                crane_q[CRANE_LEG + s * 6 + l * 3 + k] = a;
            }
        }
    }
    crane_q[CRANE_HUMP] = (V3){0, (fig ? .10f : .175f) * o->fold, 0};
}
static void crane_sheet(int fig) {
    crane_Fold flat = {0};
    float keep[SPRINGS], amp = crane_amp;
    memcpy(keep, crane_s, sizeof keep);
    memset(crane_s, 0, sizeof crane_s), crane_amp = 0;
    crane_pose(fig, &flat, 0);
    for (int k = 0; k < CRANE_VERTS; k++)
        crane_uv[fig][k][0] = crane_q[k].x, crane_uv[fig][k][1] = fig ? -crane_q[k].z : crane_q[k].z;
    memcpy(crane_s, keep, sizeof keep), crane_amp = amp;
}
static float crane_part(float a, float b) {
    float t = sat((crane_act - a) / (b - a));
    return t * t * t * (t * (6 * t - 15) + 10);
}
static V3 crane_spin(V3 a, V3 axis, float w) { return add3(crane_sum(a, cosf(w), CROSS(axis, a), sinf(w), a, 0), axis, DOT(axis, a) * (1 - cosf(w))); }
static void crane_frame(void) {
    int fig = crane_fig;
    crane_Fold o = {1, 1, 1, 1, 1, 1};
    float show = 0, flip = 0, size = 1;
    if (crane_act >= 0) {
        flip = LG_PI * crane_part(.55f, 1.70f), show = crane_part(.0f, .62f) * (1 - crane_part(1.55f, 2.25f)), size = 1 - .16f * show;
        if (flip < LG_PI * .5f)
            o = (crane_Fold){1 - crane_part(.12f, .72f), 1 - crane_part(.10f, .66f), 1 - crane_part(.05f, .75f), 1 - crane_part(.05f, .72f), 1 - crane_part(.0f, .66f), 1 - crane_part(.0f, .42f)};
        else
            fig = !fig, flip -= LG_PI, o = (crane_Fold){crane_part(1.42f, 2.05f), crane_part(1.42f, 2.10f), crane_part(1.38f, 2.12f), crane_part(1.46f, 2.18f), crane_part(1.40f, 2.12f), crane_part(1.80f, 2.30f)};
    }
    size *= mixf(1, .90f, fig * o.fold);
    float yaw = crane_s[CRANE_YAW], el = crane_s[CRANE_PITCH], c = cosf(RISE), s = sinf(RISE);
    V3 X = {1, 0, 0}, Y = {0, c, s}, Z = {0, -s, c}, F = crane_sum(X, cosf(yaw) * cosf(el), Y, sinf(el), Z, sinf(yaw) * cosf(el)), R = UNIT(CROSS(F, Y)), T = CROSS(R, F);
    T = crane_spin(T, F, crane_s[CRANE_ROLL]);
    V3 face = UNIT((V3){0, .52f, .85f});
    T = UNIT(crane_mix(T, face, show)), F = UNIT(add3(F, T, -DOT(F, T)));
    T = crane_spin(T, F, flip), R = CROSS(F, T);
    crane_F = F, crane_U = T, crane_R = R;
    V3 mid = {crane_s[CRANE_X], crane_s[CRANE_Y], 0}, to = add3(crane_lamp, mid, -1);
    float joint[2][2] = {{.70f, .48f}, {.68f, .66f}}, aim = atan2f(DOT(to, T) - joint[fig][1], DOT(to, F) - joint[fig][0]);
    aim = crane_clamp(atan2f(DOT(to, T) - joint[fig][1], fmaxf(.12f, DOT(to, F) - joint[fig][0])), -1.05f, .30f);
    crane_pose(fig, &o, aim);
    crane_box[0] = crane_box[1] = 1e9f, crane_box[2] = crane_box[3] = -1e9f;
    for (int k = 0; k < CRANE_VERTS; k++) {
        V3 p = add3(mid, crane_sum(F, crane_q[k].x, T, crane_q[k].y, R, crane_q[k].z), size);
        float x = PW * .5f + (mid.x + (p.x - mid.x) / (1 - p.z * .13f)) * U, y = PH * .5f - (mid.y + (p.y - mid.y) / (1 - p.z * .13f)) * U;
        crane_see[k] = (V3){x, y, p.z};
        crane_box[0] = fminf(crane_box[0], x), crane_box[1] = fminf(crane_box[1], y), crane_box[2] = fmaxf(crane_box[2], x), crane_box[3] = fmaxf(crane_box[3], y);
        crane_q[k] = p;
    }
    crane_head[0] = crane_see[(NODES - 1) * 5 + 2].x, crane_head[1] = crane_see[(NODES - 1) * 5 + 2].y;
    for (int e = 0; e < 2; e++) {
        int a = 5 * 5 + 2, b = 6 * 5 + 2, g = e ? 1 : -1;
        V3 p = crane_mix(crane_see[a], crane_see[b], .42f), q = crane_mix(crane_see[a + g], crane_see[b + g], .42f);
        crane_eye[e][0] = mixf(p.x, q.x, .50f), crane_eye[e][1] = mixf(p.y, q.y, .50f), crane_eye[e][2] = hypotf(p.x - q.x, p.y - q.y) > CW * 1.2f;
    }
    float flat = 1 - o.fold;
    V3 fan[3] = {{0}};
    for (int i = 0; i < crane_faces; i++) {
        const crane_Face *f = crane_f + i;
        crane_Plane *p = crane_p + i;
        const float *a = crane_uv[fig][f->v[0]], *b = crane_uv[fig][f->v[1]], *e = crane_uv[fig][f->v[2]];
        V3 A = crane_q[f->v[0]], n = CROSS(add3(crane_q[f->v[1]], A, -1), add3(crane_q[f->v[2]], A, -1));
        float turn = (b[0] - a[0]) * (e[1] - a[1]) - (b[1] - a[1]) * (e[0] - a[0]);
        n = UNIT(n), p->n = turn > 0 ? add3((V3){0}, n, -1) : n;
        for (int k = 0; k < 3; k++)
            p->u[k] = crane_uv[fig][f->v[k]][0], p->v[k] = crane_uv[fig][f->v[k]][1];
        if (f->part && f->part < 3)
            fan[f->part] = add3(fan[f->part], p->n, fabsf(DOT(n, n)) > .5f);
    }
    fan[1] = UNIT(fan[1]), fan[2] = UNIT(fan[2]);
    for (int i = 0; i < crane_faces; i++) {
        const crane_Face *f = crane_f + i;
        crane_Plane *p = crane_p + i;
        p->rear = p->n.z < 0;
        p->soft = f->seam ? i < 40 || i > 55 ? .30f : .46f : .05f;
        p->gild = f->part == 3 ? .85f : 0;
        p->red = f->seam || f->part > 2 || (f->back && f->v[0] < CRANE_HUMP && f->v[1] >= CRANE_WING && f->v[2] < CRANE_EDGE) ? mixf(p->rear, fig, step3(.3f, .8f, o.fold)) : p->rear;
        p->face = f->part && f->part < 3 ? UNIT(crane_sum(p->n, 1.9f, fan[f->part], -.9f, p->n, 0)) : p->n;
        V3 mid0 = add3(add3(crane_q[f->v[0]], crane_q[f->v[1]], 1), crane_q[f->v[2]], 1);
        for (int k = 0; k < 3; k++) {
            int m = f->mate[k];
            if (m < 0) {
                p->line[k] = .55f * (1 - flat * f->back);
                continue;
            }
            const crane_Face *h = crane_f + m;
            V3 far = add3(add3(crane_q[h->v[0]], crane_q[h->v[1]], 1), crane_q[h->v[2]], 1), nn = p->rear ? add3((V3){0}, p->n, -1) : p->n;
            float cosine = DOT(p->n, crane_p[m].n), bent = sat((1 - cosine) * 7), way = DOT(add3(far, mid0, -1), nn) > 0 ? -1 : 1;
            p->line[k] = bent * way * (way > 0 ? .55f + .25f * fig : 1.0f);
            if (f->mark >> k & 1)
                p->line[k] += ((f->v[k] + f->v[(k + 1) % 3]) & 1 ? .75f : -.95f) * flat;
        }
    }
}

static void crane_fill(void) {
    const float kx = 4.f / CW, ky = 6.f / CH;
    int w = GW * 4, h = GH * 6;
    for (int i = 0; i < crane_faces; i++) {
        crane_Plane *p = crane_p + i;
        V3 a = crane_see[crane_f[i].v[0]], b = crane_see[crane_f[i].v[1]], c = crane_see[crane_f[i].v[2]];
        float ax = a.x * kx, ay = a.y * ky, bx = b.x * kx, by = b.y * ky, cx = c.x * kx, cy = c.y * ky, area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if (!(fabsf(area) > .02f))
            continue;
        const float px[3] = {ax, bx, cx}, py[3] = {ay, by, cy};
        float in = 1 / area, low = fminf(ay, fminf(by, cy)), high = fmaxf(ay, fmaxf(by, cy)), slip = crane_f[i].back ? .010f : 0;
        for (int k = 0; k < 3; k++) {
            int m = (k + 1) % 3, n = (k + 2) % 3;
            p->a[k] = (py[m] - py[n]) * in, p->b[k] = (px[n] - px[m]) * in, p->c[k] = (px[m] * py[n] - px[n] * py[m]) * in;
        }
        const float z[3] = {a.z - slip, b.z - slip, c.z - slip};
        for (int k = 0; k < 3; k++) {
            int m = (k + 2) % 3;
            p->z[k] = z[k], p->w[k] = 1 / sqrtf(sq(p->a[m] * kx) + sq(p->b[m] * ky) + 1e-9f);
        }
        int y0 = MAX(0, (int)ceilf(low - .5f)), y1 = MIN(h - 1, (int)floorf(high - .5f));
        float zx = p->a[0] * z[0] + p->a[1] * z[1] + p->a[2] * z[2];
        for (int y = y0; y <= y1; y++) {
            float x0 = 0, x1 = w - 1, e[3];
            for (int k = 0; k < 3; k++) {
                float s = p->a[k];
                e[k] = s * .5f + p->b[k] * (y + .5f) + p->c[k];
                if (s > 1e-7f)
                    x0 = fmaxf(x0, -e[k] / s);
                else if (s < -1e-7f)
                    x1 = fminf(x1, -e[k] / s);
                else if (e[k] < 0)
                    x1 = -1;
            }
            int i0 = (int)ceilf(x0), i1 = (int)floorf(x1);
            if (i0 > i1)
                continue;
            float d = e[0] * z[0] + e[1] * z[1] + e[2] * z[2];
            size_t row = (size_t)y * w;
            crane_cells[0] = MIN(crane_cells[0], i0 / 4), crane_cells[1] = MIN(crane_cells[1], y / 6), crane_cells[2] = MAX(crane_cells[2], i1 / 4), crane_cells[3] = MAX(crane_cells[3], y / 6);
            for (int x = i0; x <= i1; x++) {
                float t = d + zx * x;
                crane_many[row + x]++;
                if (t > crane_z[row + x])
                    crane_z[row + x] = t, crane_id[row + x] = i + 1;
            }
        }
    }
}
static void crane_shade(void) {
    const float g = SUN / 2.9f;
    crane_mid = (V3){crane_s[CRANE_X], crane_s[CRANE_Y], 0};
    V3 to = add3(crane_lamp, crane_mid, -1);
    to.y += .30f, crane_sz = UNIT(to), crane_sx = UNIT(CROSS((V3){.12f, 1, .05f}, crane_sz)), crane_sy = CROSS(crane_sz, crane_sx);
    for (int k = 0; k < SUN * SUN; k++)
        crane_map[k / SUN][k % SUN] = -9;
    for (int i = 0; i < crane_faces; i++) {
        float x[3], y[3], z[3];
        for (int k = 0; k < 3; k++) {
            V3 p = add3(crane_q[crane_f[i].v[k]], crane_mid, -1);
            x[k] = DOT(p, crane_sx) * g + SUN * .5f, y[k] = DOT(p, crane_sy) * g + SUN * .5f, z[k] = DOT(p, crane_sz);
        }
        float area = (x[1] - x[0]) * (y[2] - y[0]) - (y[1] - y[0]) * (x[2] - x[0]);
        if (!(fabsf(area) > .05f))
            continue;
        float zx = ((z[1] - z[0]) * (y[2] - y[0]) - (z[2] - z[0]) * (y[1] - y[0])) / area, zy = ((z[2] - z[0]) * (x[1] - x[0]) - (z[1] - z[0]) * (x[2] - x[0])) / area;
        int y0 = MAX(0, (int)ceilf(fminf(y[0], fminf(y[1], y[2])) - .5f)), y1 = MIN(SUN - 1, (int)floorf(fmaxf(y[0], fmaxf(y[1], y[2])) - .5f));
        for (int j = y0; j <= y1; j++) {
            float a = 1e9f, b = -1e9f, m = j + .5f;
            for (int k = 0; k < 3; k++) {
                int n = (k + 1) % 3;
                if ((y[k] <= m) == (y[n] <= m))
                    continue;
                float t = x[k] + (x[n] - x[k]) * (m - y[k]) / (y[n] - y[k]);
                a = fminf(a, t), b = fmaxf(b, t);
            }
            for (int c = MAX(0, (int)ceilf(a - .5f)); c <= MIN(SUN - 1, (int)floorf(fminf(b, SUN) - .5f)); c++)
                crane_map[j][c] = fmaxf(crane_map[j][c], z[0] + (c + .5f - x[0]) * zx + (m - y[0]) * zy);
        }
    }
}
static float crane_sun(float x, float y, float z) {
    V3 p = {x, y, z};
    p = add3(p, crane_mid, -1);
    const float g = SUN / 2.9f;
    float u = DOT(p, crane_sx) * g + SUN * .5f - .5f, v = DOT(p, crane_sy) * g + SUN * .5f - .5f, d = DOT(p, crane_sz) + .045f, sum = 0;
    int i = (int)floorf(u), j = (int)floorf(v);
    if (i < 1 || j < 1 || i >= SUN - 2 || j >= SUN - 2)
        return 1;
    float a = u - i, b = v - j;
    for (int m = -1; m < 3; m++)
        for (int n = -1; n < 3; n++)
            sum += (crane_map[j + m][i + n] < d) * (n < 0 ? 1 - a : n > 1 ? a : 1) * (m < 0 ? 1 - b : m > 1 ? b : 1);
    return sum / 9;
}
static void crane_blur(float *f, float *t, int r) {
    float k = 1.f / (2 * r + 1);
    for (int j = 0; j < GH; j++) {
        float s = 0, *a = f + j * GW, *b = t + j * GW;
        for (int i = 0; i < r && i < GW; i++)
            s += a[i];
        for (int i = 0; i < GW; i++)
            s += (i + r < GW ? a[i + r] : 0) - (i > r ? a[i - r - 1] : 0), b[i] = s * k;
    }
    for (int i = 0; i < GW; i++) {
        float s = 0;
        for (int j = 0; j < r && j < GH; j++)
            s += t[j * GW + i];
        for (int j = 0; j < GH; j++)
            s += (j + r < GH ? t[(j + r) * GW + i] : 0) - (j > r ? t[(j - r - 1) * GW + i] : 0), f[j * GW + i] = s * k;
    }
}
static void crane_cast(void) {
    memset(crane_wall, 0, (size_t)GW * GH * sizeof(float));
    V3 l = {crane_lamp.x * U + PW * .5f, PH * .5f - crane_lamp.y * U, 2.6f};
    for (int i = 0; i < crane_faces; i++) {
        float x[3], y[3];
        for (int k = 0; k < 3; k++) {
            V3 p = crane_see[crane_f[i].v[k]];
            float g = 4.0f / (2.6f - fminf(p.z, 1.6f));
            x[k] = (l.x + (p.x - l.x) * g) / CW, y[k] = (l.y + (p.y - l.y) * g + .10f * U) / CH;
        }
        int y0 = MAX(0, (int)ceilf(fminf(y[0], fminf(y[1], y[2])) - .5f)), y1 = MIN(GH - 1, (int)floorf(fmaxf(y[0], fmaxf(y[1], y[2])) - .5f));
        for (int j = y0; j <= y1; j++) {
            float a = 1e9f, b = -1e9f, m = j + .5f;
            for (int k = 0; k < 3; k++) {
                int n = (k + 1) % 3;
                if ((y[k] <= m) == (y[n] <= m))
                    continue;
                float t = x[k] + (x[n] - x[k]) * (m - y[k]) / (y[n] - y[k]);
                a = fminf(a, t), b = fmaxf(b, t);
            }
            if (b < a)
                continue;
            for (int c = MAX(0, (int)ceilf(a - .5f)); c <= MIN(GW - 1, (int)floorf(fminf(b, GW) - .5f)); c++)
                crane_wall[j * GW + c] = 1;
        }
    }
    int r = MAX(1, (int)(U * .045f / CW));
    crane_blur(crane_wall, crane_soft, r), crane_blur(crane_wall, crane_soft, r);
}
static void crane_paint(int id, float x, float y, int many, float *o) {
    const crane_Plane *p = crane_p + id;
    float sx = x * 4 / CW - .0f, sy = y * 6 / CH, l[3], u = 0, v = 0, z = 0;
    for (int k = 0; k < 3; k++)
        l[k] = sat(p->a[k] * sx + p->b[k] * sy + p->c[k]), u += l[k] * p->u[k], v += l[k] * p->v[k], z += l[k] * p->z[k];
    V3 n = p->rear ? add3((V3){0}, p->face, -1) : p->face, d = {crane_lamp.x - (x - PW * .5f) / U, crane_lamp.y + .30f - (PH * .5f - y) / U, crane_lamp.z - z};
    float r2 = DOT(d, d), near = 1.42f / (.36f + r2), nl = DOT(n, d) / sqrtf(r2 + 1e-6f);
    int tu = MAX(0, MIN(TEX - 1, (int)((u * .5f + .5f) * TEX))), tv = MAX(0, MIN(TEX - 1, (int)((v * .5f + .5f) * TEX)));
    float fibre = crane_tex[tv][tu], gold = fmaxf(p->gild, id < 56 ? 0 : crane_gold[tv][tu]), wrap = fmaxf(0, nl * (1 - p->soft) + p->soft), front = wrap * (.42f + .72f * wrap), through = fmaxf(0, -nl * .9f + .22f);
    static const V3 sky = {-.42f, .74f, .53f}, side = {.66f, .10f, .74f};
    float cool = fmaxf(0, DOT(n, sky)), fill = fmaxf(0, DOT(n, side)), thin = expf(-.42f * fmaxf(0, many - 1));
    through *= (p->soft < .1f) * thin * near * (1 + 1.6f * fibre), front *= near * (1 + 1.1f * fibre), front *= .95f;
    float base[3] = {mixf(1.0f, mixf(.66f, .95f, gold), p->red), mixf(.955f, mixf(.092f, .64f, gold), p->red), mixf(.88f, mixf(.052f, .22f, gold), p->red)};
    float pass[3] = {1.0f, mixf(.72f, mixf(.20f, .42f, gold), p->red), mixf(.42f, .08f, p->red)};
    float amb = .045f + (.19f + .16f * p->red) * sq(cool) + .06f * fill, open = crane_sun((x - PW * .5f) / U, (PH * .5f - y) / U, z);
    open = mixf(p->soft, 1, open), front *= .14f + .86f * open;
    front = mixf(front, 1.25f * front / (.80f + .45f * front), p->red);
    o[0] = base[0] * (front * 1.05f + amb * .80f) + pass[0] * through * .62f;
    o[1] = base[1] * (front * .93f + amb * .98f) + pass[1] * through * .62f;
    o[2] = base[2] * (front * .74f + amb * 1.28f) + pass[2] * through * .62f;
    float wide = fmaxf(2.8f, U * .0118f), up = 0, down = 0;
    for (int k = 0; k < 3; k++) {
        float e = l[(k + 2) % 3] * p->w[k], g = p->line[k] * (e < wide * 2 ? expf(-sq(e / wide)) : 0);
        up = fmaxf(up, g), down = fmaxf(down, -g);
    }
    float glow = up * (.07f + .10f * p->red + .50f * near * (.35f + .65f * front));
    for (int k = 0; k < 3; k++)
        o[k] = o[k] * (1 - .72f * down) + glow * (const float[]){1.0f, .90f, .74f}[k] * mixf(1, (const float[]){1.0f, .70f, .34f}[k], p->red);
}
static void crane_paper(void) {
    for (int j = 0; j < TEX; j++)
        for (int i = 0; i < TEX; i++) {
            float x = i * 2.f / TEX - 1, y = j * 2.f / TEX - 1, a = 1 - fabsf(x) - fabsf(y);
            crane_tex[j][i] = .38f * (fbm(x * 5 + 20, y * 5 + 20) - .5f) + .16f * (noise(x * 26 + 60, y * 26 + 60) - .5f);
            float ring = expf(-sq((a - .075f) / .013f)) + .9f * expf(-sq((a - .125f) / .007f));
            crane_gold[j][i] = sat(ring);
        }
    for (int n = 0; n < 260; n++) {
        float x = rand1(n * 7 + 1) * TEX, y = rand1(n * 7 + 2) * TEX, a = rand1(n * 7 + 3) * tau, b = (rand1(n * 7 + 4) - .5f) * .035f, g = rand1(n * 7 + 5) > .35f ? .26f : -.24f;
        int l = 20 + 60 * rand1(n * 7 + 6);
        for (int k = 0; k < l; k++, x += cosf(a), y += sinf(a), a += b)
            for (int q = -2; q <= 2; q++)
                for (int p = -2; p <= 2; p++) {
                    int i = (int)x + p, j = (int)y + q;
                    if ((unsigned)i < TEX && (unsigned)j < TEX) {
                        float t = g * expf(-(p * p + q * q) * .55f) * step3(0, 8, k) * step3(l, l - 8, k);
                        crane_tex[j][i] = g > 0 ? fmaxf(crane_tex[j][i], t) : fminf(crane_tex[j][i], t);
                    }
                }
    }
}
static bool crane_shake(float dt) {
    crane_clock += dt;
    int now0 = crane_at++ & 63;
    crane_past[now0][0] = crane_clock, crane_past[now0][1] = crane_lx, crane_past[now0][2] = crane_ly;
    if (lg_flick(1e9f, .2f))
        crane_wish = .6f;
    if (crane_wish <= 0 || crane_act >= 0)
        return false;
    crane_wish -= dt;
    float path = 0, x = crane_lx, y = crane_ly, px = 0, py = 0;
    int turns = 0, n = MIN(crane_at, 63);
    for (int k = 1; k < n; k++) {
        const float *p = crane_past[(now0 - k) & 63];
        if (crane_clock - p[0] > .50f)
            break;
        float dx = x - p[1], dy = y - p[2], l = hypotf(dx, dy);
        if (l > PW * .004f) {
            turns += px * dx + py * dy < -.3f * l, px = dx / l, py = dy / l;
            path += l;
        }
        x = p[1], y = p[2];
    }
    const float *last = crane_past[(now0 - 1) & 63], net = hypotf(crane_lx - x, crane_ly - y);
    bool calm = hypotf(crane_lx - last[1], crane_ly - last[2]) < PW * .004f;
    if (path < PW * .10f || net > path * .25f || !((calm && turns > 0) || turns > 1))
        return false;
    crane_wish = 0;
    return true;
}
static float crane_clean(float yaw) { return .20f * cosf(yaw); }
static void crane_aim(void) {
    float X = crane_lx - PW * .5f, L = .235f * PW, w = .205f * PW, v = crane_ly / PH - .5f, act = crane_act >= 0 ? crane_part(0, .5f) * (1 - crane_part(1.30f, 2.0f)) : 0, kind = crane_act < 0 ? crane_fig : mixf(crane_fig, !crane_fig, crane_part(1.2f, 2.0f));
    float bias = X + .17f * PW * expf(-sq(X / (.34f * PW))), cx = X - L * bias / sqrtf(bias * bias + w * w), cy = (v * (.40f + mixf(.12f, .44f, kind) * fminf(v, 0)) + mixf(.030f, .045f, kind)) * PH;
    cx *= 1 - .45f * act, cy = mixf(cy, .02f * PH, act * .85f);
    crane_lamp = (V3){X / U, -v * PH / U, .74f};
    float *g = crane_goal;
    g[CRANE_X] = cx / U, g[CRANE_Y] = -cy / U;
    float dx = crane_lamp.x - g[CRANE_X], dy = crane_lamp.y - g[CRANE_Y], c = cosf(RISE), s = sinf(RISE), wy = dy * c + crane_lamp.z * s, wz = -dy * s + crane_lamp.z * c;
    g[CRANE_YAW] = atan2f(fmaxf(wz, .25f), dx), g[CRANE_PITCH] = crane_clamp(.62f * atan2f(wy - .20f, hypotf(dx, wz)), -.45f, .50f);
}
static void crane_step(float dt) {
    static const float pull[SPRINGS] = {7.4f, 7.4f, 10, 9, 9, 10, 9, 9, 12}, damp[SPRINGS] = {1, 1, .92f, .85f, .8f, .72f, .7f, .7f, 1};
    if (crane_act >= 0 && (crane_act += dt * 1.07f) > 2.32f)
        crane_act = -1, crane_fig = !crane_fig, crane_calm = fminf(crane_calm, .85f);
    crane_calm += dt;
    crane_aim();
    float *g = crane_goal, vx = crane_v[CRANE_X], vy = crane_v[CRANE_Y], speed = hypotf(vx, vy), turn = crane_v[CRANE_YAW], face = cosf(crane_s[CRANE_YAW]), hard = 1 + 1.3f * step3(.35f, .85f, crane_calm), gust = crane_s[CRANE_GUST];
    g[CRANE_ROLL] = crane_clean(g[CRANE_YAW]) + crane_clamp(turn * .16f, -.65f, .65f);
    g[CRANE_PITCH] += crane_clamp(vy * .16f - vx * face * .05f, -.40f, .40f);
    g[CRANE_LIFT] = crane_clamp(-vy * .17f + fabsf(vx) * .08f + gust * .55f, -.55f, .55f);
    g[CRANE_BEND] = crane_clamp(vy * .035f + (crane_goal[CRANE_PITCH] - crane_s[CRANE_PITCH]) * .10f, -.10f, .10f);
    g[CRANE_SWAY] = crane_clamp(turn * .022f, -.09f, .09f);
    g[CRANE_GUST] = 0;
    crane_beat += speed * dt * 5.2f + fabsf(turn) * dt * 1.6f;
    crane_amp += (.42f * sat(speed * .42f + fabsf(turn) * .06f) - crane_amp) * (1 - expf(-dt * 9 * hard));
    float worst = crane_amp * 2;
    for (int k = 0; k < SPRINGS; k++) {
        float w = pull[k] * hard, z = mixf(damp[k], 1, sat(hard - 1));
        crane_v[k] += ((g[k] - crane_s[k]) * w * w - 2 * z * w * crane_v[k]) * dt, crane_s[k] += crane_v[k] * dt;
        worst = fmaxf(worst, fmaxf(fabsf(g[k] - crane_s[k]), fabsf(crane_v[k]) * .12f));
    }
    crane_off = worst;
}
static bool crane_settle(void) {
    if (crane_act >= 0 || crane_calm < .12f || (crane_off > .0035f && crane_calm < 6))
        return false;
    for (int k = 0; k < 3; k++) {
        crane_amp = 0, memset(crane_v, 0, sizeof crane_v), crane_aim();
        for (int i = CRANE_ROLL; i < SPRINGS; i++)
            crane_goal[i] = i == CRANE_ROLL ? crane_clean(crane_goal[CRANE_YAW]) : 0;
        memcpy(crane_s, crane_goal, sizeof crane_s);
    }
    crane_beat = 0;
    return true;
}
static void crane_start(void) {
    U = fminf(PH * .435f, PW * .245f);
    size_t n = (size_t)GW * GH;
    free(crane_z), free(crane_id), free(crane_many), free(crane_wall), free(crane_soft);
    crane_z = malloc(n * 24 * sizeof(float)), crane_id = calloc(n * 24, sizeof *crane_id), crane_many = calloc(n * 24, 1), crane_wall = calloc(n, sizeof(float)), crane_soft = calloc(n, sizeof(float));
    if (!crane_z || !crane_id || !crane_many || !crane_wall || !crane_soft)
        exit(1);
    for (size_t k = 0; k < n * 24; k++)
        crane_z[k] = -1e9f;
    crane_cells[0] = GW, crane_cells[1] = GH, crane_cells[2] = crane_cells[3] = -1;
    for (int k = 0; k < (int)sizeof crane_set - 1; k++) {
        crane_ink[k][6] = 0, crane_even[k] = strchr(crane_ramp, crane_set[k]) != NULL;
        for (int z = 0; z < 6; z++) {
            int sum = 0;
            for (int y = 0; y < 4; y++)
                for (int x = z % 2 * 7; x < z % 2 * 7 + 7; x++)
                    sum += font[crane_set[k] - 32][z / 2 * 4 + y][x / 2];
            crane_ink[k][z] = .172f + .828f * sum / (28 * 255.f), crane_ink[k][6] += crane_ink[k][z] / 6;
        }
    }
    crane_paper(), crane_net();
    memset(crane_v, 0, sizeof crane_v), memset(crane_s, 0, sizeof crane_s), memset(crane_past, 0, sizeof crane_past);
    crane_fig = crane_at = 0, crane_act = -1, crane_amp = crane_beat = crane_wish = crane_clock = 0, crane_calm = 9, crane_off = 0, crane_rest = false;
    crane_sheet(0), crane_sheet(1);
    crane_lx = mx, crane_ly = my;
    crane_settle();
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW / PH, y = (j + .5f) * CH / PH, s = PW / (float)PH;
            field[0][k] = (.80f + .45f * (fbm(x * 1.7f + 5, y * 1.7f + 9) - .5f)) * (1 - .55f * (sq(x / s - .5f) * 2.4f + sq(y - .5f) * 2.0f));
        }
}
static void crane(bool first) {
    float dt = lg_clock(first);
    if (first)
        crane_start();
    float part = ease(.53f), px = first ? mx : lx + (mx - lx) / part, py = first ? my : ly + (my - ly) / part, move = hypotf(px - crane_lx, py - crane_ly);
    if (mx == lx && my == ly)
        px = mx, py = my;
    if (move > 0) {
        crane_v[CRANE_GUST] += fminf(move / PW * 60, 9), crane_rest = false;
        if (move > .2f)
            crane_calm = 0;
    }
    crane_lx = px, crane_ly = py;
    if (crane_shake(dt))
        crane_act = 0, crane_calm = 0, crane_rest = false;
    if (crane_rest && !first)
        return;
    for (float left = dt; left > 1e-5f; left -= .0167f)
        crane_step(fminf(left, .0167f));
    crane_rest = crane_settle();
    const int wide = GW * 4, edge = MAX(3, (int)(U * .011f * 4 / CW));
    for (int j = crane_cells[1] * 6; j < (crane_cells[3] + 1) * 6; j++)
        for (int i = crane_cells[0] * 4; i < (crane_cells[2] + 1) * 4; i++)
            crane_z[(size_t)j * wide + i] = -1e9f, crane_id[(size_t)j * wide + i] = 0, crane_many[(size_t)j * wide + i] = 0;
    crane_cells[0] = GW, crane_cells[1] = GH, crane_cells[2] = crane_cells[3] = -1;
    crane_frame(), crane_fill(), crane_shade(), crane_cast();
    float reach = 1 / sq(.30f * PH);
    for (int j = 0, k = 0; j < GH; j++)
        for (int i = 0; i < GW; i++, k++) {
            float x = (i + .5f) * CW, y = (j + .5f) * CH, r2 = (sq(x - crane_lx) + sq(y - crane_ly)) * reach, halo = 1 / (1 + r2 * 1.3f), core = r2 < .06f ? expf(-r2 * 130) : 0, dark = 1 - .80f * crane_wall[k];
            halo *= halo;
            float b = field[0][k], R = (.052f * b + .30f * halo * b) * dark + core * .55f, G = (.068f * b + .185f * halo * b) * dark + core * .44f, B = (.125f * b + .085f * halo * b) * dark + core * .24f;
            bool any = i >= crane_cells[0] && i <= crane_cells[2] && j >= crane_cells[1] && j <= crane_cells[3];
            float lum[6], C[3] = {0}, high = 0, low = 9, mean = 0;
            int solid = 0;
            for (int q = 0; any && q < 6; q++) {
                float s[3] = {0};
                int seen[4], num[4], many[4], kinds = 0;
                float deep[4];
                for (int e = 0; e < 4; e++) {
                    size_t at = (size_t)(j * 6 + q / 2 * 2 + e / 2) * wide + i * 4 + q % 2 * 2 + e % 2;
                    int id = crane_id[at], m = 0;
                    while (m < kinds && seen[m] != id)
                        m++;
                    if (m == kinds)
                        seen[kinds] = id, num[kinds] = 0, deep[kinds] = crane_z[at], many[kinds++] = crane_many[at];
                    num[m]++;
                }
                for (int m = 0; m < kinds; m++) {
                    float o[3] = {R, G, B};
                    if (seen[m]) {
                        crane_paint(seen[m] - 1, (i + .25f + .5f * (q % 2)) * CW, (j + (q / 2 + .5f) / 3) * CH, many[m], o), solid += num[m];
                        float over = -1e9f;
                        for (int e = 0; e < 4; e++) {
                            int a = i * 4 + q % 2 * 2 + (e == 0 ? -edge : e == 1 ? edge + 1 : 0), b1 = j * 6 + q / 2 * 2 + (e == 2 ? -edge : e == 3 ? edge + 1 : 0);
                            if (a >= 0 && b1 >= 0 && a < wide && b1 < GH * 6)
                                over = fmaxf(over, crane_z[(size_t)b1 * wide + a]);
                        }
                        float cut = 1 - .62f * step3(.05f, .16f, over - deep[m]);
                        o[0] *= cut, o[1] *= cut, o[2] *= cut;
                    }
                    for (int c = 0; c < 3; c++)
                        s[c] += o[c] * num[m] * .25f;
                }
                lum[q] = s[0] * .32f + s[1] * .52f + s[2] * .16f, mean += lum[q] / 6, high = fmaxf(high, lum[q]), low = fminf(low, lum[q]);
                for (int c = 0; c < 3; c++)
                    C[c] += s[c] / 6;
            }
            if (!solid) {
                static const unsigned char dusk[8] = {1, 1, 2, 1, 3, 1, 3, 4};
                float l = R * .32f + G * .52f + B * .16f;
                int g = dusk[(int)(sat(.10f + l * 3.4f + .30f * (grain[k] - .5f)) * 7.9f)];
                float ink = .646f / crane_ink[g][6];
                R *= ink, G *= ink, B *= ink;
                tone(&R, &G, &B);
                cell(i, j, crane_set[g], R, G, B);
                continue;
            }
            float top = fmaxf(C[0], fmaxf(C[1], C[2])) + 1e-4f, glow = .50f * (1 - expf(-2.5f * top)), want = .21f + .50f * glow;
            int pick = 1;
            float gain = 1, best = 1e9f;
            if (solid == 24 && high - low < .06f + .55f * mean) {
                for (int q = 1; q < (int)sizeof crane_set - 1; q++)
                    if (crane_even[q] && sq(crane_ink[q][6] - want) < best)
                        best = sq(crane_ink[q][6] - want), pick = q;
                gain = mean / crane_ink[pick][6];
            } else
                for (int q = 1; q < (int)sizeof crane_set - 1; q++) {
                    float a = 0, b2 = 0, e = 0;
                    const float *ink = crane_ink[q];
                    for (int z = 0; z < 6; z++)
                        a += lum[z] * ink[z], b2 += ink[z] * ink[z];
                    float l = a / b2;
                    for (int z = 0; z < 6; z++)
                        e += sq(lum[z] - l * ink[z]);
                    e = e / (6 * mean * mean + 1e-4f) + .40f * sq(ink[6] - want);
                    if (e < best)
                        best = e, pick = q, gain = l;
                }
            if (crane_fig ? crane_act < 0 || crane_act < .3f : crane_act > 2.1f)
                for (int e = 0; e < 2; e++)
                    if (i == (int)floorf(crane_eye[e][0] / CW) && j == (int)floorf(crane_eye[e][1] / CH) && solid > 12 && crane_eye[e][2] > 0) {
                        size_t at = (size_t)(j * 6 + 3) * wide + i * 4 + 2;
                        if (crane_id[at] > 32 && crane_id[at] <= 56)
                            pick = strchr(crane_set, '@') - crane_set, gain = 9, C[0] = 1, C[1] = .84f, C[2] = .38f, top = 1, glow = 9;
                    }
            gain *= glow / (top * (mean + 1e-5f)), gain = fminf(gain, 1 / top);
            R = C[0] * gain, G = C[1] * gain, B = C[2] * gain;
            cell(i, j, crane_set[pick], R, G, B);
        }
}
#undef U
#undef DOT
#undef UNIT
#undef CROSS
#undef NODES
#undef RIBS
#undef RISE
#undef TEX
#undef VMAX
#undef FMAX
#undef SPRINGS
#undef SUN
