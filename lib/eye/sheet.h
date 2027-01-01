static struct slot slots[2];
static struct wp_viewporter *viewporter;
static struct wp_viewport *viewport;
static const float details[] = {1, 1.5f, 2, 3};
static int detail, fixed_detail = -1;
static bool saving;
static int bw, bh;
static float cost, busy;
static int strained;
static int timed, easy;
static int64_t processor(void) {
    struct timespec t;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t);
    return t.tv_sec * 1000000LL + t.tv_nsec / 1000;
}
static void set_detail(int d) {
    if (!viewport || width < 640 || height < 360)
        d = 0;
    detail = d;
    cost = timed = easy = strained = 0;
    int w = ceilf(width / details[d]), h = ceilf(height / details[d]);
    if (w == bw && h == bh)
        return;
    bw = w, bh = h, redraw = true;
    if (viewport)
        wp_viewport_set_destination(viewport, width, height);
}
static void weigh(int64_t spent) {
    timed++;
    cost += (spent - cost) * fmaxf(1.f / timed, .08f);
    if (timed < 6 || fixed_detail >= 0 || saving)
        return;
    const int most = sizeof details / sizeof *details - 1;
    float budget = mode == EYE ? 16667 : pace, cells1 = cost * details[detail] * details[detail];
    strained = cost > .75f * budget && busy <= .5f ? strained + 1 : 0;
    if (strained && detail < most) {
        if (timed > 60 && strained < 60)
            return;
        int d = detail + 1;
        while (d < most && cells1 / (details[d] * details[d]) > .4f * budget)
            d++;
        set_detail(d);
    } else if (detail && cells1 / (details[detail - 1] * details[detail - 1]) < .55f * budget) {
        if (++easy > 600)
            set_detail(detail - 1);
    } else
        easy = 0;
}
static void read_detail(void) {
    char word[16] = "";
    FILE *f = fopen("scene-detail", "r");
    if (f) {
        if (fscanf(f, "%15s", word) != 1)
            word[0] = 0;
        fclose(f);
    }
    int was = fixed_detail;
    fixed_detail = !strcmp(word, "full") ? 0 : !strcmp(word, "light") ? 2 : -1;
    if (fixed_detail != was && width)
        set_detail(fixed_detail < 0 ? 0 : fixed_detail);
}
static void free_buffer(void *p, struct wl_buffer *b) { ((struct slot *)p)->busy = false; }
static const struct wl_buffer_listener release = {free_buffer};
static bool allocate(struct slot *s) {
    if (s->w == bw && s->h == bh && s->buf)
        return true;
    if (s->buf) {
        wl_buffer_destroy(s->buf);
        munmap(s->ptr, (size_t)s->w * s->h * 4);
        free(s->cells);
    }
    *s = (struct slot){0};
    if (bw <= 0 || bh <= 0 || (unsigned)bw > 16384 || (unsigned)bh > 16384 || (uint64_t)bw * bh > 33554432)
        return false;
    size_t bytes = (size_t)bw * bh * 4;
    int fd = memfd_create("awm-eye", MFD_CLOEXEC);
    if (fd < 0)
        return false;
    if (ftruncate(fd, bytes)) {
        close(fd);
        return false;
    }
    void *ptr = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (ptr == MAP_FAILED) {
        close(fd);
        return false;
    }
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, bytes);
    struct wl_buffer *buf = pool ? wl_shm_pool_create_buffer(pool, 0, bw, bh, bw * 4, WL_SHM_FORMAT_XRGB8888) : NULL;
    if (pool)
        wl_shm_pool_destroy(pool);
    close(fd);
    if (!buf) {
        munmap(ptr, bytes);
        return false;
    }
    s->ptr = ptr;
    s->buf = buf;
    s->w = bw;
    s->h = bh;
    wl_buffer_add_listener(s->buf, &release, s);
    return true;
}
static void ready(void *p, struct wl_callback *cb, uint32_t t) {
    wl_callback_destroy(cb);
    frame = NULL;
}
static const struct wl_callback_listener frame_listener = {ready};
static void damage(int x, int y, int w, int h) {
    if (wl_surface_get_version(surface) >= WL_SURFACE_DAMAGE_BUFFER_SINCE_VERSION)
        wl_surface_damage_buffer(surface, x, y, w, h);
    else
        wl_surface_damage(surface, x, y, w, h);
}
static bool repaint(void) {
    if (!redraw || frame || !width || !height)
        return true;
    struct slot *s = slots[0].busy ? &slots[1] : &slots[0];
    if (s->busy)
        return true;
    if (!allocate(s))
        return false;
    int64_t start = now(), work = processor();
    bool first = !s->valid;
    render(s);
    work = processor() - work;
    wl_surface_attach(surface, s->buf, 0, 0);
    float radius = fminf(bw * .349f, bh * .625f);
    int rx = ceilf(.80f * radius) + CW, ry = ceilf(.43f * radius) + CH;
    if (!first && mode != EYE) {
        if (dmg[2] >= 0)
            damage(dmg[0] * CW, dmg[1] * CH, (dmg[2] - dmg[0] + 1) * CW, (dmg[3] - dmg[1] + 1) * CH);
    } else if (first)
        damage(0, 0, bw, bh);
    else
        damage(bw / 2 - rx, bh / 2 - ry, rx * 2, ry * 2);
    frame = wl_surface_frame(surface);
    wl_callback_add_listener(frame, &frame_listener, NULL);
    wl_surface_commit(surface);
    s->busy = true;
    redraw = false;
    if (trace)
        fprintf(stderr, "paint %ld %d %d %.4f %.4f %ld\n", (long)start, bw, bh, gx, gy,
                (long)(now() - start));
    if (!first)
        weigh(work);
    return true;
}
