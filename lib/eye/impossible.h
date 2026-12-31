typedef void (*ImDraw)(bool, float, float, float);
static float im_phase;
static bool im_shake(bool reset, float dt, Point p) {
    static Point path[64];
    static float age[64];
    static int count;
    if (reset)
        count = 0;
    int keep = 0;
    for (int k = 0; k < count; k++) {
        if (age[k] + dt <= .29f && keep < 63) {
            age[keep] = age[k] + dt;
            path[keep++] = path[k];
        }
    }
    path[keep] = p;
    age[keep] = 0;
    count = keep + 1;
    float distance = 0;
    for (int k = keep - 1; k >= 0; --k) {
        distance += separation(path[k + 1], path[k]);
        if (distance > .185f && separation(p, path[k]) < .22f * distance)
            return true;
    }
    return false;
}
static void im_render(bool first, ImDraw draw) {
    static Point shown;
    static int64_t last_sample;
    int64_t sample = now();
    float dt = lg_clock(first);
    bool reset = first || (!lg_step && sample - last_sample > 320000);
    last_sample = sample;
    if (first)
        im_phase = 0;
    bool playing = im_phase > 0;
    bool shake = im_shake(reset || playing, dt, im_pointer);
    if (playing) {
        im_phase += dt / 2.15f;
        if (im_phase >= 1)
            im_phase = 0;
    } else if (shake)
        im_phase = .0001f;
    alive = im_phase > 0;
    pace = 16000;
    if (!first && !playing && !alive && shown.x == tail[0].x && shown.y == tail[0].y)
        return;
    shown = tail[0];
    draw(first, shown.x, shown.y, im_phase);
    lg_show(.94f, .84f);
}
