#define _GNU_SOURCE
#include "lock-protocol.h"
#include "viewporter.h"
#include <errno.h>
#include <fcntl.h>
#include <locale.h>
#include <math.h>
#include <poll.h>
#include <pwd.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <syslog.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include <wayland-cursor.h>
#include <xkbcommon/xkbcommon-compose.h>
#include <xkbcommon/xkbcommon-keysyms.h>
#include <xkbcommon/xkbcommon.h>
#ifdef WORDS
#include <pango/pangocairo.h>
#undef MIN
#undef MAX
#endif
#if !defined LOCK_TEST_PASSWORD && !defined LOGIN
#include <security/pam_appl.h>
#endif
static int64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000LL + t.tv_nsec / 1000;
}
static float day_seconds(void) {
    struct timespec t;
    struct tm tm;
    clock_gettime(CLOCK_REALTIME, &t);
    localtime_r(&t.tv_sec, &tm);
    return tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec + t.tv_nsec * 1e-9f;
}
static struct wl_compositor *comp;
static struct wl_shm *shm;
static struct wl_surface *surface;
static struct wl_display *display;
static struct wl_callback *frame;
static int width, height, trace;
static bool redraw = true;
#include "paint.h"
#include "sheet.h"

enum { OPENED, REFUSED = 10, NO_PROTOCOL, NO_DISPLAY, NO_PAM, FAILED };
#define GONE (opened ? OPENED : NO_DISPLAY)
#define LONGEST 512
#define SECOND 1000000LL
#ifdef LOGIN
#include "login.h"
#endif
struct question {
    char password[LONGEST];
    int who, desk;
};

struct answer {
    int verdict;
    char text[160];
};
static bool all(int fd, void *data, size_t n, bool out) {
    for (char *p = data; n;) {
        ssize_t k = out ? write(fd, p, n) : read(fd, p, n);
        if (k < 0 && errno == EINTR)
            continue;
        if (k <= 0)
            return false;
        p += k, n -= k;
    }
    return true;
}
#ifdef LOGIN
static const char *user_name(void) { return people[who].name; }
static const char *service(void) { return "greetd"; }
static void pass_on(const char *text, int tell) {
    struct answer a = {.verdict = -1};
    snprintf(a.text, sizeof a.text, "%s", text);
    all(tell, &a, sizeof a, true);
}
static bool check(const struct question *q, int tell) { return sign_in(people[q->who].name, q->password, q->desk, pass_on, tell); }
#else
#ifdef LOCK_TEST_PASSWORD
static const char *user_name(void) { return "you"; }
static const char *service(void) { return "test"; }
static bool verify(const char *password, int tell) {
    usleep(300000);
    return !strcmp(password, LOCK_TEST_PASSWORD);
}
#else
static const char *user_name(void) {
    struct passwd *who = getpwuid(getuid());
    return who ? who->pw_name : NULL;
}
static const char *service(void) {
    static const char *known[] = {"awm-lock", "system-auth", "common-auth", "base-auth", "swaylock", "gtklock", "hyprlock", "login"};
    static const char *folders[] = {"/etc/pam.d", "/usr/lib/pam.d"};
    char path[96];
    for (size_t k = 0; k < sizeof known / sizeof *known; k++)
        for (size_t f = 0; f < sizeof folders / sizeof *folders; f++) {
            snprintf(path, sizeof path, "%s/%s", folders[f], known[k]);
            if (!access(path, R_OK))
                return known[k];
        }
    return NULL;
}
struct talk {
    const char *password;
    int tell;
};
static int converse(int n, const struct pam_message **ask, struct pam_response **reply, void *data) {
    struct talk *t = data;
    if (n < 1 || n > PAM_MAX_NUM_MSG)
        return PAM_CONV_ERR;
    struct pam_response *r = calloc(n, sizeof *r);
    if (!r)
        return PAM_BUF_ERR;
    for (int i = 0; i < n; i++)
        if (ask[i]->msg_style == PAM_PROMPT_ECHO_OFF || ask[i]->msg_style == PAM_PROMPT_ECHO_ON)
            r[i].resp = strdup(t->password);
        else if (t->tell >= 0 && ask[i]->msg) {
            struct answer a = {.verdict = -1};
            snprintf(a.text, sizeof a.text, "%s", ask[i]->msg);
            all(t->tell, &a, sizeof a, true);
        }
    *reply = r;
    return PAM_SUCCESS;
}
static bool verify(const char *password, int tell) {
    struct talk t = {password, tell};
    struct pam_conv conv = {converse, &t};
    pam_handle_t *pam;
    const char *user = user_name();
    if (!user || pam_start(service(), user, &conv, &pam) != PAM_SUCCESS)
        return false;
    int rc = pam_authenticate(pam, 0);
    if (rc == PAM_SUCCESS)
        pam_setcred(pam, PAM_REFRESH_CRED);
    pam_end(pam, rc);
    return rc == PAM_SUCCESS;
}
#endif
static bool check(const struct question *q, int tell) { return verify(q->password, tell); }
#endif
static void checker(int in, int out) {
    struct question q;
    mlock(&q, sizeof q);
    signal(SIGUSR1, SIG_IGN);
    while (all(in, &q, sizeof q, false)) {
        q.password[LONGEST - 1] = 0;
        struct answer a = {.verdict = check(&q, out)};
        explicit_bzero(&q, sizeof q);
        if (!all(out, &a, sizeof a, true))
            break;
    }
    _exit(0);
}

struct screen {
    struct wl_output *output;
    uint32_t id;
    int scale, w, h;
    struct wl_surface *surface;
    struct ext_session_lock_surface_v1 *role;
    struct wp_viewport *viewport;
    struct wl_buffer *dark;
    struct screen *next;
};
static struct screen *screens, *here;
static struct ext_session_lock_manager_v1 *manager;
static struct ext_session_lock_v1 *lock;
static struct wl_subcompositor *subs;
static struct wl_seat *seat;
static struct wl_pointer *pointer;
static struct wl_keyboard *keyboard;
static bool plain, locked, finished, opened, asleep;
static bool dream, freely, left_freely;
static float drowsy;
#ifndef DOZE
#define DOZE 60
#endif
#define STILL 600
static int said = -1;
static volatile sig_atomic_t told_to_open;

static char password[LONGEST];
static int used, marks;
static int64_t born[LONGEST];
static bool caps, checking, again, empty_once;
static int tries;
static char status[200], layout[48];
static bool bad;
static int64_t wrong_at = -10 * SECOND, asked_at, touched_at, typed_at = -10 * SECOND, status_until;
static int ask = -1, hear = -1;
static float ax = .5f, ay = .4f;
static bool pointing, face_due = true;
static float accent[3] = {.37f, .85f, .82f};

static int held = -1;
static char kind(void) {
    char c = 0;
    return pread(held, &c, 1, 0) == 1 ? c : 0;
}
static void set_kind(char c) {
    if (pwrite(held, &c, 1, 0) != 1)
        exit(FAILED);
}
static int make_it_lock(void) {
    for (int k = 0, sure = 0; k < 1000; k++) {
        if (!flock(held, LOCK_EX | LOCK_NB))
            return OPENED;
        char c = kind();
        sure = c == 'K' ? sure + 1 : 0;
        if (sure > 1)
            return REFUSED;
        if (c != 'K')
            set_kind('L');
        usleep(30000);
    }
    return FAILED;
}

#define FACE_W 640
#ifdef LOGIN
#define FACE_H 330
#else
#define FACE_H 292
#endif
struct sheet {
    struct wl_buffer *buf;
    uint32_t *ptr;
    size_t bytes;
    bool busy;
};
static struct sheet sheets[3];
static struct wl_surface *face;
static struct wl_subsurface *face_role;
static int fscale = 1, face_x, face_y;
struct letters {
    int cw, ch;
    unsigned char *px;
};
static struct letters small, large;
static cairo_surface_t *night_cloud;
static const char heavy[] = "-=+*x%#@";

static struct letters cast(int w, int h, float size, float baseline) {
    struct letters l = {w * fscale, h * fscale, NULL};
    l.px = calloc((size_t)95 * l.cw, l.ch);
    cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, l.cw, l.ch);
    cairo_t *cr = cairo_create(s);
    cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, size * fscale);
    for (int k = 0; l.px && k < 95; k++) {
        cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
        cairo_paint(cr);
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
        char c[] = {k + 32, 0};
        cairo_text_extents_t e;
        cairo_text_extents(cr, c, &e);
        cairo_move_to(cr, (l.cw - e.x_advance) / 2, baseline * fscale);
        cairo_show_text(cr, c);
        cairo_surface_flush(s);
        for (int j = 0; j < l.ch; j++)
            memcpy(l.px + (size_t)(k * l.ch + j) * l.cw,
                   cairo_image_surface_get_data(s) + j * cairo_image_surface_get_stride(s), l.cw);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(s);
    return l;
}
static inline void over(uint32_t *to, const float *c, int a) {
    uint32_t d = *to, back = 255 - a, out = 0;
    for (int n = 0; n < 3; n++)
        out |= (uint32_t)(((int)(sat(c[n]) * 255) * a + (d >> (16 - 8 * n) & 255) * back) / 255) << (16 - 8 * n);
    *to = out | (a + (d >> 24) * back / 255) << 24;
}
static void put_letter(uint32_t *px, const struct letters *l, float x, float y, int ch, const float *ink, float a, const float *block) {
    int w = FACE_W * fscale, h = FACE_H * fscale, left = lrintf(x * fscale), top = lrintf(y * fscale);
    const unsigned char *g = l->px && ch > 32 && ch < 127 ? l->px + (size_t)(ch - 32) * l->ch * l->cw : NULL;
    for (int j = MAX(0, -top); j < l->ch && top + j < h; j++)
        for (int i = MAX(0, -left); i < l->cw && left + i < w; i++) {
            uint32_t *to = px + (size_t)(top + j) * w + left + i;
            if (block)
                over(to, block, 255 * a);
            if (g && g[j * l->cw + i])
                over(to, ink, g[j * l->cw + i] * a);
        }
}
static float warmth(float x, float y, float reach) {
    if (!pointing || !here)
        return 0;
    return expf(-(sq(x - (ax * here->w - face_x)) + sq(y - (ay * here->h - face_y))) / (2 * reach * reach));
}
static void hue(float *out, float k) {
    static const float night[3] = {.016f, .027f, .05f};
    for (int n = 0; n < 3; n++) {
        float c = checking || now() - wrong_at > 1500000 ? accent[n] : (float[]){1, .30f, .28f}[n];
        out[n] = k <= 1 ? night[n] + (c - night[n]) * k : c + (1 - c) * (k - 1);
    }
}
#define ROWS 12
#define DEEP 3
static void draw_clock(uint32_t *px, const char *text) {
    static char drawn[96];
    static unsigned char *ink;
    static int cols;
    if (!ink || strcmp(drawn, text)) {
        cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, 8, 8);
        cairo_t *cr = cairo_create(s);
        cairo_text_extents_t e;
        cairo_select_font_face(cr, "DejaVu Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        cairo_set_font_size(cr, 200);
        cairo_text_extents(cr, text, &e);
        cairo_destroy(cr);
        cairo_surface_destroy(s);
        if (e.width < 1 || e.height < 1)
            return;
        cols = MIN(84, (int)ceil(e.width / e.height * ROWS * 9 / 6));
        s = cairo_image_surface_create(CAIRO_FORMAT_A8, cols, ROWS);
        cr = cairo_create(s);
        cairo_scale(cr, cols / e.width, ROWS / e.height);
        cairo_select_font_face(cr, "DejaVu Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        cairo_set_font_size(cr, 200);
        cairo_move_to(cr, -e.x_bearing, -e.y_bearing);
        cairo_show_text(cr, text);
        cairo_surface_flush(s);
        free(ink);
        ink = malloc(cols * ROWS);
        for (int j = 0; ink && j < ROWS; j++)
            memcpy(ink + j * cols, cairo_image_surface_get_data(s) + j * cairo_image_surface_get_stride(s), cols);
        cairo_destroy(cr);
        cairo_surface_destroy(s);
        snprintf(drawn, sizeof drawn, "%s", text);
        if (!ink)
            return;
    }
#define FULL(i, j) ((i) >= 0 && (j) >= 0 && (i) < cols && (j) < ROWS && ink[(j) * cols + (i)] > 110)
    static const char words[] = "lock(screen){while(!you)watch(mouse);}//who_goes_there?";
    float x0 = (FACE_W - (cols + DEEP) * 6) / 2.f, y0 = 8 + 84 * drowsy;
    float breath = 1 - drowsy * (.16f + .14f * sinf(now() % (600 * SECOND) / 1e6f * 1.3f));
    for (int j = 0; j < ROWS + DEEP; j++)
        for (int i = 0; i < cols + DEEP; i++) {
            int depth = -1;
            for (int q = 0; q <= DEEP && depth < 0; q++)
                if (FULL(i - q, j - (q + 1) / 2))
                    depth = q;
            if (depth < 0)
                continue;
            float x = x0 + i * 6, y = y0 + j * 9, heat = warmth(x + 3, y + 4.5f, 46);
            float dx = x - (ax * here->w - face_x), dy = y - (ay * here->h - face_y), d = hypotf(dx, dy) + 1;
            float back[3], front[3];
            bool roof = !depth && !FULL(i, j - 1);
            hue(back, (depth ? .16f : roof ? .75f : .52f) * breath);
            hue(front, (depth ? .45f : roof ? 2 : 1.35f) * breath + heat * .7f);
            put_letter(px, &large, x + dx / d * heat * 9, y + dy / d * heat * 9,
                depth ? '/' : roof ? '=' : heat > .25f ? heavy[MIN(7, (int)(heat * 8))] : words[(i + j * 23) % (sizeof words - 1)],
                front, 1, back);
        }
}
enum { TYPE_IT, WAKES_IT, CHECKING, CAPS_ON, WRONG, WRONG_AGAIN, DATE_ORDER, DAY_NAMES, MONTH_NAMES = DAY_NAMES + 7, PHRASES = MONTH_NAMES + 12 };
#ifdef WORDS
static char *phrases[PHRASES];
static bool translated;
static PangoLanguage *tongue;
static void learn_words(void) {
    const char *given = getenv("AWM_WORDS"), *which = getenv("AWM_LANG");
    if (!given || !which || strlen(given) > 4000 || !g_utf8_validate(given, -1, NULL))
        return;
    char *rest = strdup(given), *line;
    int n = 0;
    while (rest && (line = strsep(&rest, "\n")))
        if (n == PHRASES || !*line || strlen(line) > 150)
            return;
        else
            phrases[n++] = line;
    tongue = pango_language_from_string(which);
    translated = n == PHRASES;
}
static const char *in_words(int k, const char *english) {
    return translated ? phrases[k] : english;
}
static void write_words(cairo_t *cr, const char *text, float y, float size, const float *c) {
    PangoLayout *l = pango_cairo_create_layout(cr);
    PangoFontDescription *font = pango_font_description_from_string("DejaVu Sans Mono Bold");
    int w, h;
    pango_context_set_language(pango_layout_get_context(l), tongue);
    pango_layout_set_single_paragraph_mode(l, TRUE);
    pango_layout_set_text(l, text, -1);
    for (int again = 0; again < 2; again++) {
        pango_font_description_set_absolute_size(font, size * PANGO_SCALE);
        pango_layout_set_font_description(l, font);
        pango_layout_get_pixel_size(l, &w, &h);
        if (w <= FACE_W - 20)
            break;
        size *= (FACE_W - 20.f) / w;
    }
    cairo_move_to(cr, (FACE_W - w) / 2.f, y - pango_layout_get_baseline(l) / (float)PANGO_SCALE);
    cairo_set_source_rgb(cr, c[0], c[1], c[2]);
    pango_cairo_show_layout(cr, l);
    pango_font_description_free(font);
    g_object_unref(l);
}
#else
#define in_words(k, english) (english)
#endif
static void name_day(char *out, size_t size, const struct tm *tm) {
#ifdef WORDS
    if (translated) {
        size_t n = 0;
        for (const char *p = phrases[DATE_ORDER]; *p && n + 1 < size; p++) {
            int more = 1;
            if (*p != '%')
                out[n] = *p;
            else if (*++p == 'A')
                more = snprintf(out + n, size - n, "%s", phrases[DAY_NAMES + (tm->tm_wday + 6) % 7]);
            else if (*p == 'B')
                more = snprintf(out + n, size - n, "%s", phrases[MONTH_NAMES + tm->tm_mon]);
            else if (*p == 'e')
                more = snprintf(out + n, size - n, "%d", tm->tm_mday);
            else
                break;
            n = MIN(size - 1, n + more);
        }
        out[n] = 0;
        return;
    }
#endif
    if (!strftime(out, size, "%A, %e %B", tm))
        *out = 0;
}
static void write_line(cairo_t *cr, const char *text, float y, float size, const float *c) {
#ifdef WORDS
    if (translated) {
        write_words(cr, text, y, size, c);
        return;
    }
#endif
    cairo_text_extents_t e;
    cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, size);
    cairo_text_extents(cr, text, &e);
    if (e.x_advance > FACE_W - 20) {
        cairo_set_font_size(cr, size * (FACE_W - 20) / e.x_advance);
        cairo_text_extents(cr, text, &e);
    }
    cairo_move_to(cr, (FACE_W - e.x_advance) / 2, y);
    cairo_set_source_rgb(cr, c[0], c[1], c[2]);
    cairo_show_text(cr, text);
}
static void draw_snore(uint32_t *px) {
    const float every = 5.4f, t = now() % (int64_t)(every * 1000 * SECOND) / 1e6f;
    for (int k = 0; k < 3; k++) {
        float p = fmodf(t / every + k / 3.f, 1), a = sat(p * 7) * sat((1 - p) * 3.2f) * drowsy, c[3];
        int size = p < .30f ? 1 : p < .64f ? 3 : 4, wide = size == 1 ? 1 : size + 2;
        float x = FACE_W / 2 + 196 + p * 66 + 7 * sinf(p * 9 + k), y = 112 - p * 150;
        for (int j = 0; j < size; j++)
            for (int i = 0; i < wide; i++) {
                if (size > 1 && j && j < size - 1 && i != (size - 1 - j) * (wide - 1) / (size - 1))
                    continue;
                float u = x + i * 9, v = y + j * 10, heat = warmth(u + 4, v + 9, 55);
                float dx = u - (ax * here->w - face_x), dy = v - (ay * here->h - face_y), d = hypotf(dx, dy) + 1;
                hue(c, 1.25f + heat * .7f);
                put_letter(px, &small, u + dx / d * heat * 26, v + dy / d * heat * 26, size == 1 ? 'z' : 'Z', c, a, NULL);
            }
    }
}
#ifdef LOGIN
enum { NOWHERE, PERSON, BEFORE, AFTER, POWER, SCENERY = POWER + 3, KEEP, BACK, ITEM };
static struct {
    float x, y, w;
    int what;
} spots[128];
static int spotted;
static void spot(float x, float y, int letters, int what) {
    if (spotted < (int)(sizeof spots / sizeof *spots))
        spots[spotted].x = x, spots[spotted].y = y, spots[spotted].w = letters * 9, spots[spotted++].what = what;
}
static bool choosing;
static int spot_at(float x, float y) {
    int wide = choosing ? 0 : 6, high = choosing ? 0 : 3;
    for (int k = 0; k < spotted; k++)
        if (x >= spots[k].x - wide && x < spots[k].x + spots[k].w + wide && y >= spots[k].y - high && y < spots[k].y + 18 + high)
            return spots[k].what;
    return NOWHERE;
}
static int under_pointer(void) { return pointing && here ? spot_at(ax * here->w - face_x, ay * here->h - face_y) : NOWHERE; }
static void draw_row(uint32_t *px, const char *text, float x, float y, int what, bool hot) {
    float c[3], back[3];
    bool over = what && under_pointer() == what;
    hue(back, over || hot ? .34f : .08f);
    for (int i = 0; text[i]; i++) {
        hue(c, (hot ? 1.8f : over ? 1.6f : .95f) + warmth(x + i * 9 + 4, y + 9, 70) * .6f);
        put_letter(px, &small, x + i * 9, y, text[i], c, .92f, back);
    }
    spot(x, y, strlen(text), what);
}
static void draw_choices(uint32_t *px) {
    char text[80];
    snprintf(text, sizeof text, " %.52s ", desktops[desk].name);
    float x = (FACE_W - strlen(text) * 9.f) / 2;
    if (desks > 1) {
        draw_row(px, " < ", x - 27, 240, BEFORE, false);
        draw_row(px, " > ", x + strlen(text) * 9, 240, AFTER, false);
    }
    draw_row(px, text, x, 240, desks > 1 ? AFTER : NOWHERE, false);
    if (armed >= 0 && now() > armed_until)
        armed = -1;
    x = (FACE_W - 60 * 9) / 2.f;
    for (int k = 0; k < 3; k++) {
        snprintf(text, sizeof text, armed == k ? " Sure? %s " : " %s ", powers[k].text + (armed == k ? 3 : 0));
        float w = strlen(powers[k].text) + 2;
        draw_row(px, text, x + (w - strlen(text)) * 4.5f, 300, POWER + k, armed == k);
        x += (w + 3) * 9;
    }
    draw_row(px, " F4 Background ", x, 300, SCENERY, false);
}
#define ACROSS 5
#define DOWN 13
#define WIDE 69
#define EACH 13
static int marked, top_row, before_pick;
static int64_t show_at;
static int pick_at(int item) { return item ? listed[item - 1] : -1; }
static int item_of(int scene) {
    for (int k = 0; scene >= 0 && k < SCENES; k++)
        if (listed[k] == scene)
            return k + 1;
    return 0;
}
static void keep_in_view(void) {
    int rows = (SCENES + ACROSS - 1) / ACROSS, row = marked ? (marked - 1) / ACROSS : 0;
    top_row = MAX(0, MIN(MAX(0, rows - DOWN), MAX(row - DOWN + 1, MIN(row, top_row))));
}
static void draw_list(uint32_t *px) {
    float x0 = (FACE_W - WIDE * 9) / 2, c[3], back[3];
    int rows = (SCENES + ACROSS - 1) / ACROSS;
    char line[WIDE + 1], text[80];
    for (int r = 0; r < DOWN + 3; r++) {
        bool edge = !r || r == DOWN + 2;
        memset(line, edge ? r ? '-' : '=' : ' ', WIDE);
        line[WIDE] = 0;
        line[0] = line[WIDE - 1] = edge ? '+' : '|';
        if (!r)
            memcpy(line + 3, "[ Background ]", 14);
        if (r == 2 && top_row)
            line[WIDE - 1] = '^';
        if (r == DOWN + 1 && top_row + DOWN < rows)
            line[WIDE - 1] = 'v';
        for (int i = 0; i < WIDE; i++) {
            float x = x0 + i * 9, y = r * 18, heat = warmth(x + 4, y + 9, 60);
            hue(back, .07f);
            hue(c, .62f + heat * 1.1f);
            put_letter(px, &small, x, y, (line[i] == '-' || line[i] == '=') && heat > .16f ? heavy[MIN(7, (int)(heat * 8))] : line[i], c, .94f, back);
        }
    }
    snprintf(text, sizeof text, desktop_scene < 0 ? " same as your desktop " : " same as your desktop (%s) ", desktop_scene < 0 ? "" : names[desktop_scene]);
    draw_row(px, text, x0 + 2 * 9, 18, ITEM, !marked);
    for (int k = top_row * ACROSS; k < MIN(SCENES, (top_row + DOWN) * ACROSS); k++) {
        snprintf(text, sizeof text, " %-*.*s", EACH - 2, EACH - 2, names[listed[k]]);
        draw_row(px, text, x0 + (2 + k % ACROSS * EACH) * 9, (2 + k / ACROSS - top_row) * 18, ITEM + 1 + k, marked == k + 1);
    }
    draw_row(px, " Enter keeps it ", FACE_W / 2 - 18 * 9, 300, KEEP, false);
    draw_row(px, " Esc goes back ", FACE_W / 2 + 3 * 9, 300, BACK, false);
}
static void darken(struct screen *s);
static void show_scene(void) {
    int to = pick_at(marked);
    show_at = 0;
    if (to < 0)
        to = desktop_scene;
    plain = to < 0;
    if (plain) {
        if (here)
            darken(here);
        return;
    }
    unsigned rgb = colour_of(to);
    for (int n = 0; n < 3; n++)
        accent[n] = (rgb >> (16 - 8 * n) & 255) / 255.f;
    if (to != mode || !slots[0].valid) {
        swap_scene(to, slots, 2);
        set_detail(fixed_detail < 0 ? 0 : fixed_detail);
    }
    redraw = face_due = true;
}
static void open_list(void) {
    marked = before_pick = item_of(picked);
    keep_in_view();
    choosing = face_due = true;
}
static void close_list(bool keep) {
    if (!choosing)
        return;
    if (!keep)
        marked = before_pick;
    show_scene();
    if (keep)
        keep_pick(pick_at(marked));
    choosing = false, face_due = true;
}
static void go_to(int item, bool soon) {
    marked = MAX(0, MIN(SCENES, item));
    keep_in_view();
    show_at = now() + (soon ? 0 : 160000);
    face_due = true;
}
static bool list_key(xkb_keysym_t sym, const char *text) {
    if (!choosing)
        return false;
    if (sym == XKB_KEY_Return || sym == XKB_KEY_KP_Enter || sym == XKB_KEY_ISO_Enter || sym == XKB_KEY_F4)
        close_list(true);
    else if (sym == XKB_KEY_Escape)
        close_list(false);
    else if (sym == XKB_KEY_Left || sym == XKB_KEY_Right)
        go_to(marked + (sym == XKB_KEY_Left ? -1 : 1), false);
    else if (sym == XKB_KEY_Up)
        go_to(marked > ACROSS ? marked - ACROSS : 0, false);
    else if (sym == XKB_KEY_Down)
        go_to(marked ? marked + ACROSS : 1, false);
    else if (sym == XKB_KEY_Page_Up || sym == XKB_KEY_Page_Down)
        go_to(marked + (sym == XKB_KEY_Page_Up ? -1 : 1) * ACROSS * (DOWN - 1), false);
    else if (sym == XKB_KEY_Home || sym == XKB_KEY_End)
        go_to(sym == XKB_KEY_Home ? 0 : SCENES, false);
    else if (text && *text >= 'a' && *text <= 'z' && !text[1])
        for (int k = 0; k < SCENES; k++) {
            int item = (marked + k) % SCENES + 1;
            if (*names[listed[item - 1]] == *text) {
                go_to(item, false);
                break;
            }
        }
    return true;
}
#endif
#define BOX 48
static void draw_box(uint32_t *px) {
    int64_t t = now();
    float since = (t - wrong_at) / 1e6f, shake = since < .5f ? sinf(since * 50) * 11 * (1 - since * 2) : 0;
    float x0 = (FACE_W - BOX * 9) / 2.f + shake, y0 = 176, c[3], back[3];
    const char *user = user_name();
    char row[BOX + 1];
    for (int r = 0; r < 3; r++) {
        memset(row, r == 1 ? ' ' : r ? '-' : '=', BOX);
        row[BOX] = 0;
        row[0] = row[BOX - 1] = r == 1 ? '|' : '+';
        if (!r) {
            char name[40];
#ifdef LOGIN
            int n = snprintf(name, sizeof name, persons > 1 ? "[ < %.24s > ]" : "[ %.28s ]", user);
            spot(x0 + 3 * 9, y0, n, PERSON);
#else
            int n = snprintf(name, sizeof name, "[ %.28s ]", user ? user : "you");
#endif
            memcpy(row + 3, name, MIN(n, (int)sizeof name - 1));
        }
        for (int i = 0; i < BOX; i++) {
            float x = x0 + i * 9, y = y0 + r * 18, heat = warmth(x + 4, y + 9, 60);
            if (checking) {
                float around = fmodf((t - asked_at) / 1e6f * 1.4f, 1) * 2 * BOX, at = r == 2 ? 2 * BOX - i : i;
                if (r != 1)
                    heat = fmaxf(heat, expf(-sq(fminf(fabsf(around - at), 2 * BOX - fabsf(around - at)) / 5)));
            }
            int ch = row[i];
            if ((ch == '-' || ch == '=') && heat > .16f)
                ch = heavy[MIN(7, (int)(heat * 8))];
            hue(back, .10f);
            hue(c, .62f + heat * 1.1f + (r ? 0 : .25f));
            put_letter(px, &small, x, y, ch, c, .92f, back);
        }
    }
    int room = BOX - 9, n = MIN(marks, room);
    hue(c, 1.5f);
    put_letter(px, &small, x0 + 2 * 9, y0 + 18, '>', c, 1, NULL);
    for (int i = 0; i < n; i++) {
        float x = x0 + (4 + i) * 9, y = y0 + 18, age = (t - born[marks - n + i]) / 1e6f, heat = warmth(x + 4, y + 9, 40);
        int ch = age < .28f ? glyphs[2 + (int)(rand1(i * 7919u + (uint32_t)(t / 45000)) * 13)] : heat > .3f ? '@' : '*';
        hue(c, 2 - fminf(age, .5f) * 1.2f + heat);
        put_letter(px, &small, x, y + 2 - sinf(fminf(age / .28f, 1) * 3.14159f) * 5, ch, c, 1, NULL);
    }
    if (!checking && !asleep && (t / 530000) % 2) {
        hue(c, 1.6f);
        put_letter(px, &small, x0 + (4 + n) * 9, y0 + 18, '_', c, 1, NULL);
    }
}
static void free_sheet(void *p, struct wl_buffer *b) { ((struct sheet *)p)->busy = false; }
static const struct wl_buffer_listener sheet_free = {free_sheet};
static void drop_sheets(void) {
    for (int k = 0; k < 3; k++) {
        if (sheets[k].buf) {
            wl_buffer_destroy(sheets[k].buf);
            munmap(sheets[k].ptr, sheets[k].bytes);
        }
        sheets[k] = (struct sheet){0};
    }
}
static struct wl_buffer *picture(int w, int h, uint32_t format, uint32_t **ptr) {
    size_t bytes = (size_t)w * h * 4;
    int fd = memfd_create("awm-lock", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, bytes)) {
        if (fd >= 0)
            close(fd);
        return NULL;
    }
    *ptr = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    struct wl_buffer *b = NULL;
    if (*ptr != MAP_FAILED) {
        struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, bytes);
        b = wl_shm_pool_create_buffer(pool, 0, w, h, w * 4, format);
        wl_shm_pool_destroy(pool);
    }
    close(fd);
    return b;
}
#ifndef LOGIN
#define choosing false
#endif
static void draw_face(void) {
    if (!face_due || !here || !face)
        return;
    struct sheet *s = NULL;
    for (int k = 0; k < 3 && !s; k++)
        if (!sheets[k].busy)
            s = &sheets[k];
    if (!s)
        return;
    int w = FACE_W * fscale, h = FACE_H * fscale;
    if (!s->buf) {
        s->bytes = (size_t)w * h * 4;
        s->buf = picture(w, h, WL_SHM_FORMAT_ARGB8888, &s->ptr);
        if (!s->buf)
            exit(FAILED);
        wl_buffer_add_listener(s->buf, &sheet_free, s);
    }
    cairo_surface_t *img = cairo_image_surface_create_for_data((unsigned char *)s->ptr, CAIRO_FORMAT_ARGB32, w, h, w * 4);
    cairo_t *cr = cairo_create(img);
    if (!night_cloud) {
        night_cloud = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w, h);
        cairo_t *sc = cairo_create(night_cloud);
        cairo_pattern_t *g = cairo_pattern_create_radial(0, 0, 0, 0, 0, 1);
        cairo_pattern_add_color_stop_rgba(g, 0, .012, .02, .04, .86);
        cairo_pattern_add_color_stop_rgba(g, .62, .012, .02, .04, .74);
        cairo_pattern_add_color_stop_rgba(g, 1, .012, .02, .04, 0);
        cairo_translate(sc, w / 2., h / 2.);
        cairo_scale(sc, w / 2., h / 2.);
        cairo_set_source(sc, g);
        cairo_paint(sc);
        cairo_pattern_destroy(g);
        cairo_destroy(sc);
    }
    cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
    cairo_set_source_surface(cr, night_cloud, 0, 0);
    cairo_paint(cr);
    cairo_surface_flush(img);
    time_t stamp = time(NULL);
    struct tm tm;
    localtime_r(&stamp, &tm);
    char text[96], day[200], dated[256];
    const char *hours = getenv("AWM_CLOCK");
    bool half = hours && !strcmp(hours, "12");
    if (half)
        snprintf(text, sizeof text, "%d:%02d", tm.tm_hour % 12 ? tm.tm_hour % 12 : 12, tm.tm_min);
    else
        strftime(text, sizeof text, "%H:%M", &tm);
    if (!choosing)
        draw_clock(s->ptr, text);
#ifdef LOGIN
    spotted = 0;
    if (choosing)
        draw_list(s->ptr);
    else if (drowsy < .35f)
        draw_choices(s->ptr);
#endif
    if (choosing)
        ;
    else if (drowsy < .35f)
        draw_box(s->ptr);
    else
        draw_snore(s->ptr);
    cairo_surface_mark_dirty(img);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    cairo_scale(cr, fscale, fscale);
    float c[3];
    name_day(day, sizeof day, &tm);
    if (*day && !choosing) {
        snprintf(dated, sizeof dated, "%s%s", !half ? "" : tm.tm_hour < 12 ? "AM  \u00b7  " : "PM  \u00b7  ", day);
        hue(c, 1.5f);
        write_line(cr, dated, 162 + 84 * drowsy, 14, c);
    }
    const char *line = dream ? now() - touched_at > 4 * SECOND ? "" : freely ? in_words(WAKES_IT, "a key or a click wakes it") : in_words(TYPE_IT, "type your password")
                     : opened ? status : checking && !*status ? in_words(CHECKING, "checking") : *status ? status : caps ? in_words(CAPS_ON, "Caps Lock is on") : layout;
    if (*line && !choosing) {
        if (bad && line == status)
            memcpy(c, (float[]){1, .55f, .50f}, sizeof c);
        else
            hue(c, 1.4f);
        write_line(cr, line, dream ? 274 : FACE_H > 292 ? 282 : 252, 13, c);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(img);
    wl_surface_attach(face, s->buf, 0, 0);
    if (wl_surface_get_version(face) >= WL_SURFACE_DAMAGE_BUFFER_SINCE_VERSION)
        wl_surface_damage_buffer(face, 0, 0, w, h);
    else
        wl_surface_damage(face, 0, 0, FACE_W, FACE_H);
    wl_surface_commit(face);
    s->busy = true;
    face_due = false;
}
static void tell(const char *text, bool wrong, float seconds) {
    snprintf(status, sizeof status, "%s", text);
    for (char *p = status; *p; p++)
        if ((unsigned char)*p < 32)
            *p = ' ';
    bad = wrong;
    status_until = seconds ? now() + (int64_t)(seconds * SECOND) : 0;
    face_due = true;
}

static void darken(struct screen *s) {
    if (!s->w || !s->h)
        return;
    uint32_t *px;
    int w = s->viewport ? 1 : s->w, h = s->viewport ? 1 : s->h;
    struct wl_buffer *b = picture(w, h, WL_SHM_FORMAT_XRGB8888, &px);
    if (!b)
        exit(FAILED);
    for (size_t i = 0; i < (size_t)w * h; i++)
        px[i] = 0xff04070d;
    munmap(px, (size_t)w * h * 4);
    if (s->viewport)
        wp_viewport_set_destination(s->viewport, s->w, s->h);
    wl_surface_attach(s->surface, b, 0, 0);
    wl_surface_damage(s->surface, 0, 0, s->w, s->h);
    wl_surface_commit(s->surface);
    if (s->dark)
        wl_buffer_destroy(s->dark);
    s->dark = b;
}
static void leave_screen(void) {
    if (frame)
        wl_callback_destroy(frame);
    frame = NULL;
    for (int k = 0; k < 2; k++) {
        if (slots[k].buf) {
            wl_buffer_destroy(slots[k].buf);
            munmap(slots[k].ptr, (size_t)slots[k].w * slots[k].h * 4);
            free(slots[k].cells);
        }
        slots[k] = (struct slot){0};
    }
    if (face_role)
        wl_subsurface_destroy(face_role);
    if (face)
        wl_surface_destroy(face);
    face_role = NULL, face = NULL, here = NULL;
    drop_sheets();
}
static void settle(void) {
    surface = here->surface, viewport = here->viewport;
    width = here->w, height = here->h;
    bw = bh = 0;
    set_detail(fixed_detail < 0 ? detail : fixed_detail);
    if (fscale != here->scale || !small.px) {
        fscale = here->scale;
        drop_sheets();
        free(small.px);
        free(large.px);
        small = cast(9, 18, 14, 13.5f);
        large = cast(6, 9, 9.5f, 7.5f);
        if (night_cloud)
            cairo_surface_destroy(night_cloud);
        night_cloud = NULL;
    }
    face_x = (width - FACE_W) / 2;
    face_y = MAX(0, MIN(height - FACE_H, (int)(height * .97f) - FACE_H));
    wl_subsurface_set_position(face_role, face_x, face_y);
    if (wl_surface_get_version(face) >= WL_SURFACE_SET_BUFFER_SCALE_SINCE_VERSION)
        wl_surface_set_buffer_scale(face, fscale);
    face_due = redraw = true;
}
static void move_to(struct screen *s) {
    if (here == s || !s->w)
        return;
    struct screen *old = here;
    leave_screen();
    if (old)
        darken(old);
    here = s;
    face = wl_compositor_create_surface(comp);
    face_role = wl_subcompositor_get_subsurface(subs, face, s->surface);
    wl_subsurface_set_desync(face_role);
    struct wl_region *none = wl_compositor_create_region(comp);
    wl_surface_set_input_region(face, none);
    wl_region_destroy(none);
    settle();
    wl_surface_commit(s->surface);
}
static void sized(void *p, struct ext_session_lock_surface_v1 *role, uint32_t serial, uint32_t w, uint32_t h) {
    struct screen *s = p;
    ext_session_lock_surface_v1_ack_configure(role, serial);
    if (!w || !h || w > 16384 || h > 16384 || (uint64_t)w * h > 33554432)
        return;
    bool same = s->w == (int)w && s->h == (int)h;
    s->w = w, s->h = h;
    if (!same || !s->dark)
        darken(s);
    if (!here)
        move_to(s);
    else if (here == s && !same)
        settle();
}
static const struct ext_session_lock_surface_v1_listener role_events = {sized};
static void cover(struct screen *s) {
    s->surface = wl_compositor_create_surface(comp);
    if (viewporter)
        s->viewport = wp_viewporter_get_viewport(viewporter, s->surface);
    s->role = ext_session_lock_v1_get_lock_surface(lock, s->surface, s->output);
    ext_session_lock_surface_v1_add_listener(s->role, &role_events, s);
}
static void out_geometry(void *p, struct wl_output *o, int32_t x, int32_t y, int32_t w, int32_t h, int32_t sub, const char *make,
                         const char *model, int32_t turn) {}
static void out_mode(void *p, struct wl_output *o, uint32_t flags, int32_t w, int32_t h, int32_t rate) {}
static void out_scale(void *p, struct wl_output *o, int32_t scale) {
    struct screen *s = p;
    s->scale = MAX(1, MIN(4, scale));
    if (here == s && face)
        settle();
}
static void out_done(void *p, struct wl_output *o) {}
static const struct wl_output_listener out_events = {.geometry = out_geometry, .mode = out_mode, .done = out_done, .scale = out_scale};
static void uncover(struct screen *s) {
    if (here == s)
        leave_screen();
    if (s->role)
        ext_session_lock_surface_v1_destroy(s->role);
    if (s->viewport)
        wp_viewport_destroy(s->viewport);
    if (s->surface)
        wl_surface_destroy(s->surface);
    if (s->dark)
        wl_buffer_destroy(s->dark);
    wl_output_destroy(s->output);
    free(s);
}

static struct xkb_context *xkb;
static struct xkb_keymap *keymap;
static struct xkb_state *keys;
static struct xkb_compose_state *compose;
static int64_t erase_next;
static uint32_t erase_key;
static int erase_wait = 500, erase_rate = 25;

static void stirred(void) {
    touched_at = now();
    asleep = false, face_due = true;
}
static void woke(void) {
    stirred();
    if (!freely)
        dream = false;
}
static void clear(void) {
    explicit_bzero(password, sizeof password);
    used = marks = 0;
    face_due = true;
}
static void erase_one(void) {
    if (!used)
        return;
    do
        used--;
    while (used && (password[used] & 0xc0) == 0x80);
    explicit_bzero(password + used, sizeof password - used);
    marks = MAX(0, marks - 1);
    face_due = true;
}
#ifdef LOGIN
static void act(int what, int step) {
    if (checking || opened || !what)
        return;
    face_due = true;
    if (what >= SCENERY) {
        if (what == SCENERY)
            open_list();
        else if (what < ITEM)
            close_list(what == KEEP);
        else
            go_to(what - ITEM, true);
        return;
    }
    if (what >= POWER) {
        int k = what - POWER;
        if (armed == k && now() < armed_until)
            armed = -1, power(k);
        else
            armed = k, armed_until = now() + 5 * SECOND;
        return;
    }
    if (what == PERSON) {
        if (persons < 2)
            return;
        who = (who + persons + step) % persons, desk = people[who].session;
        clear();
    } else
        people[who].session = desk = (desk + desks + (what == BEFORE ? -1 : 1)) % desks;
}
#endif
static void submit(void) {
    if (checking) {
        again = true;
        return;
    }
    if (!used && !empty_once) {
        empty_once = true;
        tell("Type your password. Enter again tries an empty one.", false, 4);
        return;
    }
    empty_once = false;
    struct question q = {0};
    memcpy(q.password, password, sizeof password);
#ifdef LOGIN
    q.who = who, q.desk = desk;
#endif
    bool sent = all(ask, &q, sizeof q, true);
    explicit_bzero(&q, sizeof q);
    if (!sent)
        exit(FAILED);
    clear();
    checking = true, asked_at = now();
    tell("", false, 0);
}
static void typed(xkb_keysym_t sym, const char *text) {
    bool ctrl = keys && xkb_state_mod_name_is_active(keys, XKB_MOD_NAME_CTRL, XKB_STATE_MODS_EFFECTIVE) > 0;
#ifdef LOGIN
    if (list_key(sym, text))
        return;
    int what = sym == XKB_KEY_Left ? BEFORE : sym == XKB_KEY_Right ? AFTER : sym == XKB_KEY_Up || sym == XKB_KEY_Down ? PERSON
             : sym >= XKB_KEY_F1 && sym <= XKB_KEY_F4 ? POWER + (int)(sym - XKB_KEY_F1) : NOWHERE;
    if (what) {
        act(what, sym == XKB_KEY_Up ? -1 : 1);
        return;
    }
#endif
    if (sym == XKB_KEY_Return || sym == XKB_KEY_KP_Enter || sym == XKB_KEY_ISO_Enter)
        submit();
    else if (sym == XKB_KEY_Escape || (ctrl && (sym == XKB_KEY_u || sym == XKB_KEY_U)))
        clear();
    else if (sym == XKB_KEY_BackSpace)
        erase_one();
    else if (!ctrl && text && (unsigned char)*text >= 32 && *text != 127) {
        size_t n = strlen(text);
        if (used + n >= sizeof password)
            return;
        memcpy(password + used, text, n);
        used += n;
        born[marks++] = typed_at = now();
        empty_once = false;
        if (status_until)
            tell("", false, 0);
        face_due = true;
    }
}
static void kb_keymap(void *p, struct wl_keyboard *k, uint32_t format, int fd, uint32_t size) {
    char *map = format == WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1 && size ? mmap(NULL, size, PROT_READ, MAP_PRIVATE, fd, 0) : MAP_FAILED;
    close(fd);
    if (map == MAP_FAILED)
        return;
    struct xkb_keymap *m = xkb_keymap_new_from_buffer(xkb, map, strnlen(map, size), XKB_KEYMAP_FORMAT_TEXT_V1, XKB_KEYMAP_COMPILE_NO_FLAGS);
    munmap(map, size);
    struct xkb_state *st = m ? xkb_state_new(m) : NULL;
    if (!st) {
        xkb_keymap_unref(m);
        return;
    }
    xkb_state_unref(keys);
    xkb_keymap_unref(keymap);
    keymap = m, keys = st;
}
static void kb_enter(void *p, struct wl_keyboard *k, uint32_t serial, struct wl_surface *s, struct wl_array *held) {}
static void kb_leave(void *p, struct wl_keyboard *k, uint32_t serial, struct wl_surface *s) { erase_next = 0; }
static void kb_key(void *p, struct wl_keyboard *k, uint32_t serial, uint32_t time, uint32_t key, uint32_t state) {
    static bool down;
    if (state != WL_KEYBOARD_KEY_STATE_PRESSED) {
        if (key == erase_key)
            erase_next = 0;
        left_freely |= down && freely;
        return;
    }
    down = true;
    woke();
    if (!keys || freely)
        return;
    xkb_keysym_t sym = xkb_state_key_get_one_sym(keys, key + 8);
    char text[64] = "";
    enum xkb_compose_status st = XKB_COMPOSE_NOTHING;
    if (compose && xkb_compose_state_feed(compose, sym) == XKB_COMPOSE_FEED_ACCEPTED)
        st = xkb_compose_state_get_status(compose);
    if (st == XKB_COMPOSE_COMPOSING)
        return;
    if (st == XKB_COMPOSE_CANCELLED) {
        xkb_compose_state_reset(compose);
        return;
    }
    if (st == XKB_COMPOSE_COMPOSED) {
        sym = xkb_compose_state_get_one_sym(compose);
        xkb_compose_state_get_utf8(compose, text, sizeof text);
        xkb_compose_state_reset(compose);
    } else
        xkb_state_key_get_utf8(keys, key + 8, text, sizeof text);
    typed(sym, text);
    explicit_bzero(text, sizeof text);
    if (sym == XKB_KEY_BackSpace && erase_rate > 0)
        erase_key = key, erase_next = now() + erase_wait * 1000LL;
}
static void kb_mods(void *p, struct wl_keyboard *k, uint32_t serial, uint32_t down, uint32_t latched, uint32_t fixed, uint32_t group) {
    if (!keys)
        return;
    xkb_state_update_mask(keys, down, latched, fixed, 0, 0, group);
    bool on = xkb_state_mod_name_is_active(keys, XKB_MOD_NAME_CAPS, XKB_STATE_MODS_LOCKED) > 0;
    char name[48] = "";
    if (xkb_keymap_num_layouts(keymap) > 1) {
        const char *l = xkb_keymap_layout_get_name(keymap, xkb_state_serialize_layout(keys, XKB_STATE_LAYOUT_EFFECTIVE));
        snprintf(name, sizeof name, "%s", l ? l : "");
    }
    if (on != caps || strcmp(name, layout))
        face_due = true;
    caps = on;
    memcpy(layout, name, sizeof layout);
}
static void kb_repeat(void *p, struct wl_keyboard *k, int32_t rate, int32_t wait) { erase_rate = rate, erase_wait = wait; }
static const struct wl_keyboard_listener kb_events = {kb_keymap, kb_enter, kb_leave, kb_key, kb_mods, kb_repeat};

static struct wl_surface *cursor_surface;
static struct wl_cursor_image *arrow;
static struct wl_buffer *arrow_buffer;
static uint32_t cursor_serial;
static bool cursor_shown;
static void show_cursor(bool on) {
    if (!pointer || !pointing)
        return;
    cursor_shown = on && arrow;
    wl_pointer_set_cursor(pointer, cursor_serial, cursor_shown ? cursor_surface : NULL, arrow ? arrow->hotspot_x : 0, arrow ? arrow->hotspot_y : 0);
}
static void at(wl_fixed_t x, wl_fixed_t y) {
    if (!here || !here->w || !here->h)
        return;
    ax = sat(wl_fixed_to_double(x) / here->w), ay = sat(wl_fixed_to_double(y) / here->h);
    typed_at = -10 * SECOND;
    if (dream)
        stirred();
    else
        woke();
}
static void ptr_enter(void *p, struct wl_pointer *q, uint32_t serial, struct wl_surface *s, wl_fixed_t x, wl_fixed_t y) {
    cursor_serial = serial, pointing = true;
    for (struct screen *k = screens; k; k = k->next)
        if (k->surface == s)
            move_to(k);
    at(x, y);
    show_cursor(true);
}
static void ptr_leave(void *p, struct wl_pointer *q, uint32_t serial, struct wl_surface *s) { pointing = cursor_shown = false, face_due = true; }
static void ptr_motion(void *p, struct wl_pointer *q, uint32_t time, wl_fixed_t x, wl_fixed_t y) {
    at(x, y);
    if (!cursor_shown)
        show_cursor(true);
}
static void ptr_button(void *p, struct wl_pointer *q, uint32_t serial, uint32_t time, uint32_t button, uint32_t state) {
    static bool down;
    left_freely |= !state && down && freely;
    down |= state;
#ifdef LOGIN
    static int meant;
    if (state)
        meant = drowsy ? NOWHERE : under_pointer();
    else if (meant && meant == under_pointer())
        act(meant, 1);
#endif
    woke();
}
static void ptr_axis(void *p, struct wl_pointer *q, uint32_t time, uint32_t axis, wl_fixed_t value) {
#ifdef LOGIN
    static float turned;
    if (!choosing || axis != WL_POINTER_AXIS_VERTICAL_SCROLL)
        return;
    turned += wl_fixed_to_double(value) / 10;
    int by = turned;
    turned -= by;
    top_row = MAX(0, MIN((SCENES + ACROSS - 1) / ACROSS - DOWN, top_row + by));
    woke();
#endif
}
static const struct wl_pointer_listener ptr_events = {.enter = ptr_enter, .leave = ptr_leave, .motion = ptr_motion, .button = ptr_button, .axis = ptr_axis};
static struct wl_touch *touch;
static void finger_down(void *p, struct wl_touch *q, uint32_t serial, uint32_t time, struct wl_surface *s, int32_t id, wl_fixed_t x, wl_fixed_t y) {
    pointing = true;
    at(x, y);
}
static void finger_up(void *p, struct wl_touch *q, uint32_t serial, uint32_t time, int32_t id) {
    left_freely |= freely;
#ifdef LOGIN
    if (!drowsy)
        act(under_pointer(), 1);
    pointing = false;
#endif
    woke();
}
static void finger_moved(void *p, struct wl_touch *q, uint32_t time, int32_t id, wl_fixed_t x, wl_fixed_t y) { at(x, y); }
static void finger_frame(void *p, struct wl_touch *q) {}
static const struct wl_touch_listener touch_events = {.down = finger_down, .up = finger_up, .motion = finger_moved, .frame = finger_frame, .cancel = finger_frame};
static void seat_can(void *p, struct wl_seat *s, uint32_t what) {
    if (what & WL_SEAT_CAPABILITY_TOUCH && !touch) {
        touch = wl_seat_get_touch(s);
        wl_touch_add_listener(touch, &touch_events, NULL);
    } else if (!(what & WL_SEAT_CAPABILITY_TOUCH) && touch) {
        wl_touch_destroy(touch);
        touch = NULL;
    }
    if (what & WL_SEAT_CAPABILITY_KEYBOARD && !keyboard) {
        keyboard = wl_seat_get_keyboard(s);
        wl_keyboard_add_listener(keyboard, &kb_events, NULL);
    } else if (!(what & WL_SEAT_CAPABILITY_KEYBOARD) && keyboard) {
        wl_keyboard_destroy(keyboard);
        keyboard = NULL, erase_next = 0;
    }
    if (what & WL_SEAT_CAPABILITY_POINTER && !pointer) {
        pointer = wl_seat_get_pointer(s);
        wl_pointer_add_listener(pointer, &ptr_events, NULL);
    } else if (!(what & WL_SEAT_CAPABILITY_POINTER) && pointer) {
        wl_pointer_destroy(pointer);
        pointer = NULL, pointing = false;
    }
}
static void seat_name(void *p, struct wl_seat *s, const char *name) {}
static const struct wl_seat_listener seat_events = {seat_can, seat_name};

static void add(void *p, struct wl_registry *r, uint32_t n, const char *iface, uint32_t version) {
    if (!strcmp(iface, "wl_shm"))
        shm = wl_registry_bind(r, n, &wl_shm_interface, 1);
    else if (!strcmp(iface, "wl_compositor"))
        comp = wl_registry_bind(r, n, &wl_compositor_interface, MIN(4, version));
    else if (!strcmp(iface, "wl_subcompositor"))
        subs = wl_registry_bind(r, n, &wl_subcompositor_interface, 1);
    else if (!strcmp(iface, "wp_viewporter"))
        viewporter = wl_registry_bind(r, n, &wp_viewporter_interface, 1);
    else if (!strcmp(iface, "ext_session_lock_manager_v1"))
        manager = wl_registry_bind(r, n, &ext_session_lock_manager_v1_interface, 1);
    else if (!strcmp(iface, "wl_seat") && !seat) {
        seat = wl_registry_bind(r, n, &wl_seat_interface, MIN(4, version));
        wl_seat_add_listener(seat, &seat_events, NULL);
    } else if (!strcmp(iface, "wl_output")) {
        struct screen *s = calloc(1, sizeof *s);
        if (!s)
            exit(FAILED);
        s->id = n, s->scale = 1;
        s->output = wl_registry_bind(r, n, &wl_output_interface, MIN(2, version));
        wl_output_add_listener(s->output, &out_events, s);
        s->next = screens, screens = s;
        if (lock)
            cover(s);
    }
}
static void removed(void *p, struct wl_registry *r, uint32_t n) {
    for (struct screen **q = &screens; *q; q = &(*q)->next)
        if ((*q)->id == n) {
            struct screen *gone = *q;
            *q = gone->next;
            uncover(gone);
            break;
        }
    for (struct screen *s = screens; s && !here; s = s->next)
        move_to(s);
}
static const struct wl_registry_listener registry_events = {add, removed};
#ifdef LOGIN
static void mark(const char *what);
#endif
static void on_locked(void *p, struct ext_session_lock_v1 *l) {
    locked = true;
#ifdef LOGIN
    mark("up");
#endif
    char done = 1;
    if (said >= 0 && write(said, &done, 1) < 0) {
    }
}
static void on_finished(void *p, struct ext_session_lock_v1 *l) { finished = true; }
static const struct ext_session_lock_v1_listener lock_events = {on_locked, on_finished};
static void on_signal(int n) { told_to_open = 1; }
#ifdef LOCK_TEST_PASSWORD
static volatile sig_atomic_t stuck;
static void get_stuck(int n) { stuck = 1; }
#endif

static void heard(void) {
    struct answer a;
    if (!all(hear, &a, sizeof a, false))
        exit(FAILED);
    a.text[sizeof a.text - 1] = 0;
    if (a.verdict < 0) {
        tell(a.text, false, 6);
        return;
    }
    checking = false;
    if (a.verdict) {
        opened = true;
        return;
    }
    wrong_at = now();
#ifdef LOCK_TEST_PASSWORD
    fprintf(stderr, "refused\n");
#endif
    if (!*status) {
        char text[200];
        const char *phrase = ++tries > 1 ? in_words(WRONG_AGAIN, "That is not it ({#0} tries)") : in_words(WRONG, "That is not it");
        const char *hole = strstr(phrase, "{#0}");
        if (hole)
            snprintf(text, sizeof text, "%.*s%d%s", (int)(hole - phrase), phrase, tries, hole + 4);
        else
            snprintf(text, sizeof text, "%s", phrase);
        tell(text, true, 4);
    } else
        bad = true, status_until = now() + 8 * SECOND;
    if (again)
        again = false, submit();
}
#ifdef LOGIN
static int64_t leaving;
static void mark(const char *what) {
    char path[300];
    const char *run = getenv("XDG_RUNTIME_DIR");
    snprintf(path, sizeof path, "%s/awm-login.%s", run ? run : "/nonexistent", what);
    int fd = open(path, O_WRONLY | O_CREAT | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd >= 0)
        close(fd);
}
static void quit_compositor(void) {
    if (fork())
        return;
#ifdef LOCK_TEST_PASSWORD
    fprintf(stderr, "quit\n");
#endif
    execl("./asciiwm", "asciiwm", "msg", "action", "quit", NULL);
    _exit(1);
}
#endif
static int draw(void) {
    int there[2], back[2];
    if (pipe2(there, O_CLOEXEC) || pipe2(back, O_CLOEXEC))
        return FAILED;
#ifdef LOGIN
    signal(SIGCHLD, SIG_IGN);
#endif
    pid_t parent = getpid(), child = fork();
    if (child < 0)
        return FAILED;
    if (!child) {
        prctl(PR_SET_PDEATHSIG, SIGKILL);
        if (getppid() != parent)
            _exit(0);
        close(there[1]);
        close(back[0]);
        if (said >= 0)
            close(said);
        checker(there[0], back[1]);
    }
    close(there[0]);
    close(back[1]);
    ask = there[1], hear = back[0];
    mlock(password, sizeof password);
    signal(SIGPIPE, SIG_IGN);
    struct sigaction open_up = {.sa_handler = on_signal};
    sigaction(SIGUSR1, &open_up, NULL);
#ifdef LOCK_TEST_PASSWORD
    signal(SIGUSR2, get_stuck);
#endif
    display = wl_display_connect(NULL);
    if (!display)
        return NO_DISPLAY;
    xkb = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    const char *locale = setlocale(LC_CTYPE, NULL);
    struct xkb_compose_table *table = xkb ? xkb_compose_table_new_from_locale(xkb, locale ? locale : "C", XKB_COMPOSE_COMPILE_NO_FLAGS) : NULL;
    if (table)
        compose = xkb_compose_state_new(table, XKB_COMPOSE_STATE_NO_FLAGS);
    struct wl_registry *r = wl_display_get_registry(display);
    wl_registry_add_listener(r, &registry_events, NULL);
    if (wl_display_roundtrip(display) < 0)
        return NO_DISPLAY;
    if (!manager || !shm || !comp || !subs || !xkb)
        return NO_PROTOCOL;
    const char *size = getenv("XCURSOR_SIZE");
    struct wl_cursor_theme *theme = wl_cursor_theme_load(getenv("XCURSOR_THEME"), size && atoi(size) > 0 ? atoi(size) : 24, shm);
    struct wl_cursor *c = theme ? wl_cursor_theme_get_cursor(theme, "left_ptr") : NULL;
    if (theme && !c)
        c = wl_cursor_theme_get_cursor(theme, "default");
    if (c && (arrow_buffer = wl_cursor_image_get_buffer(c->images[0]))) {
        arrow = c->images[0];
        cursor_surface = wl_compositor_create_surface(comp);
        wl_surface_attach(cursor_surface, arrow_buffer, 0, 0);
        wl_surface_damage(cursor_surface, 0, 0, arrow->width, arrow->height);
        wl_surface_commit(cursor_surface);
    }
    read_detail();
    lock = ext_session_lock_manager_v1_lock(manager);
    ext_session_lock_v1_add_listener(lock, &lock_events, NULL);
    for (struct screen *s = screens; s; s = s->next)
        cover(s);
    init_font();
    int64_t next = 0, drawn = 0, moved = now();
    bool covered = false;
    int minute = -1;
    freely = kind() == 's';
    drowsy = dream;
    touched_at = now();
    struct pollfd fds[] = {{wl_display_get_fd(display), POLLIN, 0}, {hear, POLLIN, 0}};
    while (true) {
        alarm(15);
#ifdef LOCK_TEST_PASSWORD
        while (stuck) {
        }
#endif
        if (wl_display_dispatch_pending(display) < 0)
            return GONE;
        if (finished) {
            if (!locked)
                return REFUSED;
            ext_session_lock_v1_destroy(lock);
            wl_display_roundtrip(display);
            return OPENED;
        }
        if (locked && kind() == 'L') {
            if (freely)
                stirred();
            freely = false;
            set_kind('K');
        }
#ifdef LOGIN
        if (opened && !leaving) {
            leaving = now();
            remember();
            char text[100];
            snprintf(text, sizeof text, "Starting %.60s", desktops[desk].name);
            tell(text, false, 0);
            mark("ok");
            quit_compositor();
        } else if (opened && now() - leaving > 6 * SECOND)
            return OPENED;
        if (!opened && armed >= 0 && now() > armed_until)
            face_due = true;
        told_to_open = left_freely = 0;
        if (false) {
#else
        if (opened || (locked && (told_to_open || (left_freely && freely)))) {
#endif
            clear();
            ext_session_lock_v1_unlock_and_destroy(lock);
            wl_display_roundtrip(display);
            return OPENED;
        }
        int64_t t = now();
        if (erase_next && t >= erase_next) {
            erase_one();
            erase_next = t + SECOND / MAX(1, erase_rate);
        }
        if (status_until && t > status_until)
            tell("", false, 0);
        time_t stamp = time(NULL);
        if (stamp / 60 != minute)
            minute = stamp / 60, face_due = true;
        if (!dream && !checking && t - touched_at > DOZE * SECOND) {
            dream = true;
#ifdef LOGIN
            close_list(false);
#endif
            clear();
            tell("", false, 0);
        }
        if (!asleep && dream && t - touched_at > STILL * SECOND)
            asleep = face_due = true;
#ifdef LOGIN
        if (show_at && t >= show_at)
            show_scene();
#endif
        bool sliding = drowsy != (dream ? 1 : 0);
        if (sliding) {
            float goal = dream ? 1 : 0, by = MIN(t - drawn, 40000) / 1e6f * 2.6f;
            if (t - drawn > 15000)
                drowsy = fabsf(goal - drowsy) <= by ? goal : drowsy + (goal > drowsy ? by : -by), face_due = true;
        }
        if (cursor_shown && t - touched_at > 4 * SECOND)
            show_cursor(false);
        bool lively = checking || (!asleep && marks && t - born[marks - 1] < SECOND * 6 / 10) || t - wrong_at < SECOND * 17 / 10 || sliding;
        int beat = dream && !lively ? 50000 : 33000;
        if (!asleep && !plain && here && t >= next) {
            bool box = t - typed_at < 2 * SECOND;
            float far = dream ? sat((t - touched_at - 5 * SECOND) / 3e6f) : 0, walk = t % (3600 * SECOND) / 1e6f;
            far *= far * (3 - 2 * far);
            float wx = .5f + .30f * sinf(walk * .43f) + .12f * sinf(walk * 1.03f), wy = .44f + .22f * sinf(walk * .61f + 1) + .08f * sinf(walk * 1.37f);
            if (box ? aim(.5f, (face_y + 200.f) / here->h) : aim(ax + (wx - ax) * far, ay + (wy - ay) * far))
                redraw = true, moved = t;
            next = t + (far > 0 ? MAX(pace, 40000) : mode == EYE ? 16667 : t - moved < SECOND ? pace : 100000);
        }
        if (!covered && here) {
            covered = true;
            draw_face();
            drawn = t;
            if (wl_display_flush(display) < 0 && errno != EAGAIN)
                return GONE;
        }
        if (!plain && !repaint())
            return FAILED;
        if ((lively || (dream && !asleep)) && t - drawn > beat)
            face_due = true;
        if (!dream && !lively && t - drawn > 530000)
            face_due = true;
        if (face_due && t - drawn > 15000) {
            draw_face();
            drawn = t;
        }
        fds[0].events = POLLIN;
        if (wl_display_flush(display) < 0) {
            if (errno != EAGAIN)
                return GONE;
            fds[0].events |= POLLOUT;
        }
        int64_t until = t + SECOND;
        if (!asleep && !plain && here)
            until = MIN(until, next);
        if (face_due)
            until = MIN(until, t + 16000);
        else if (lively || (dream && !asleep))
            until = MIN(until, drawn + beat);
        else if (!asleep)
            until = MIN(until, drawn + 530000);
        if (erase_next)
            until = MIN(until, erase_next);
#ifdef LOGIN
        if (show_at)
            until = MIN(until, show_at);
#endif
        alarm(0);
        int rc = poll(fds, 2, MAX(0, (until - now() + 999) / 1000));
        if (rc < 0) {
            if (errno == EINTR)
                continue;
            return FAILED;
        }
        alarm(15);
        if (fds[0].revents & (POLLHUP | POLLERR | POLLNVAL))
            return GONE;
        if (fds[1].revents & (POLLIN | POLLHUP))
            heard();
        if (fds[0].revents & POLLIN && wl_display_dispatch(display) < 0)
            return GONE;
    }
}

int main(int argc, char **argv) {
    setrlimit(RLIMIT_CORE, &(struct rlimit){0, 0});
#ifndef LOCK_TEST_PASSWORD
    prctl(PR_SET_DUMPABLE, 0);
#endif
    setlocale(LC_ALL, "");
    if (!service()) {
        fputs("awm-lock: no rules for a login in /etc/pam.d, so no password could open the screen again\n", stderr);
        return NO_PAM;
    }
#ifdef LOGIN
    look_around();
#else
    if (argc == 2 && !strcmp(argv[1], "--check")) {
        char typed_in[LONGEST] = "";
        if (!fgets(typed_in, sizeof typed_in, stdin))
            return 1;
        typed_in[strcspn(typed_in, "\n")] = 0;
        bool good = verify(typed_in, -1);
        explicit_bzero(typed_in, sizeof typed_in);
        printf("%s, by the rules of %s\n", good ? "accepted" : "refused", service());
        return !good;
    }
#endif
    unsigned rgb;
    bool ask_for_it = true;
    if (argc > 1 && !strcmp(argv[1], "--sleep")) {
        dream = true, ask_for_it = false;
        argc--, argv++;
        if (argc > 1 && !strcmp(argv[1], "--ask"))
            ask_for_it = true, argc--, argv++;
    }
    if (argc != 3 || sscanf(argv[2], "%6x", &rgb) != 1) {
        fputs("Usage: awm-lock [--sleep [--ask]] SCENE RRGGBB | awm-lock --check\n", stderr);
        return 2;
    }
    for (int n = 0; n < 3; n++)
        accent[n] = (rgb >> (16 - 8 * n) & 255) / 255.f;
    plain = !choose(argv[1]);
#ifdef LOGIN
    read_pick();
    desktop_rgb = rgb;
    desktop_scene = plain ? -1 : (int)mode;
    if (!plain && picked >= 0) {
        mode = picked, rgb = colour_of(picked);
        for (int n = 0; n < 3; n++)
            accent[n] = (rgb >> (16 - 8 * n) & 255) / 255.f;
    }
#endif
    const char *run = getenv("XDG_RUNTIME_DIR"), *where = getenv("WAYLAND_DISPLAY");
    char path[300];
    where = where ? where : "wayland-0";
    const char *leaf = strrchr(where, '/');
    if (!run || snprintf(path, sizeof path, "%s/awm-lock-%s", run, leaf ? leaf + 1 : where) >= (int)sizeof path)
        return NO_DISPLAY;
    held = open(path, O_CLOEXEC | O_CREAT | O_RDWR | O_NOFOLLOW, 0600);
    if (held < 0)
        return FAILED;
    if (flock(held, LOCK_EX | LOCK_NB)) {
        int rc = ask_for_it ? make_it_lock() : REFUSED;
        if (rc != OPENED)
            return rc == REFUSED ? 0 : rc;
    }
    set_kind(ask_for_it ? 'L' : 's');
    int done[2];
    if (pipe2(done, O_CLOEXEC))
        return FAILED;
    pid_t watcher = fork();
    if (watcher < 0)
        return FAILED;
    if (watcher) {
        close(done[1]);
        char ok;
        ssize_t n;
        while ((n = read(done[0], &ok, 1)) < 0 && errno == EINTR) {
        }
        if (n == 1)
            return 0;
        int rc;
        waitpid(watcher, &rc, 0);
        rc = WIFEXITED(rc) ? WEXITSTATUS(rc) : FAILED;
        fprintf(stderr, "awm-lock: %s\n",
                rc == REFUSED       ? "the screen is locked by another program already"
                : rc == NO_PROTOCOL ? "this desktop has no ext-session-lock"
                : rc == NO_DISPLAY  ? "no Wayland desktop here"
                                    : "it did not start");
        return rc;
    }
    close(done[0]);
    setsid();
#ifndef LOCK_TEST_PASSWORD
    int nowhere = open("/dev/null", O_RDWR | O_CLOEXEC);
    for (int fd = 0; fd < 3 && nowhere >= 0; fd++)
        dup2(nowhere, fd);
#endif
    signal(SIGUSR1, SIG_IGN);
    int tell_locked[2], rc = FAILED;
    bool was_locked = false;
    for (int round = 0; round < 12; round++) {
        if (pipe2(tell_locked, O_CLOEXEC))
            _exit(FAILED);
        pid_t self = getpid(), worker = fork();
        if (!worker) {
            prctl(PR_SET_PDEATHSIG, SIGKILL);
            if (getppid() != self)
                _exit(FAILED);
            close(tell_locked[0]);
            if (done[1] >= 0)
                close(done[1]);
            said = tell_locked[1];
#ifdef WORDS
            if (!round)
                learn_words();
#endif
            _exit(draw());
        }
        close(tell_locked[1]);
        char ok;
        ssize_t n;
        while ((n = read(tell_locked[0], &ok, 1)) < 0 && errno == EINTR) {
        }
        close(tell_locked[0]);
        if (n == 1 && !was_locked) {
            was_locked = true;
            if (write(done[1], &ok, 1) < 0) {
            }
            close(done[1]);
            done[1] = -1;
        }
        int state = 0;
        if (worker < 0 || waitpid(worker, &state, 0) < 0)
            _exit(FAILED);
        rc = WIFEXITED(state) ? WEXITSTATUS(state) : FAILED;
        if (rc == OPENED || rc == NO_DISPLAY || rc == NO_PROTOCOL || (rc == REFUSED && !was_locked))
            break;
#ifdef LOCK_TEST_PASSWORD
        fprintf(stderr, "stopped (%d), starting again\n", state);
#else
        syslog(LOG_USER | LOG_ERR, "the lock screen stopped (%d), starting again without the scene", state);
#endif
        plain = true;
        usleep(MIN(2000, 150 * (round + 1)) * 1000);
    }
#ifdef LOGIN
    if (rc != OPENED)
        quit_compositor();
#endif
    _exit(rc);
}
