struct senses {
    int64_t at;
    float speed, cost;
    bool over, behind, battery, tied;
};
static struct {
    float excitement, rate;
    int64_t at, touched;
    int load, higher, lower;
    const char *why;
} brain;
static float fixed_rate;

static void feel_load(float busy, float waiting) {
    int level = busy > .93f || (busy > .5f && waiting > .35f) ? 2 : busy > .75f || (busy > .5f && waiting > .1f) ? 1 : 0;
    brain.higher = level > brain.load ? brain.higher + 1 : 0;
    brain.lower = level < brain.load ? brain.lower + 1 : 0;
    if (brain.higher >= 2 || brain.lower >= 4) {
        brain.load = level;
        brain.higher = brain.lower = 0;
    }
}
static void at_most(float *want, float rate, const char *why) {
    if (*want > rate) {
        *want = rate;
        brain.why = why;
    }
}
static int64_t think(struct senses s) {
    float dt = brain.at ? fminf((s.at - brain.at) * 1e-6f, 1) : 0;
    brain.at = s.at;
    brain.excitement = fmaxf(s.speed, brain.excitement * expf(-dt / .5f));
    if (s.speed > .02f || !brain.touched)
        brain.touched = s.at;
    float heavy = sat((s.cost - 1.5f) / 2.5f);
    float need = fmaxf(1 - heavy, sat((brain.excitement - .12f) / .38f));
    float want = 30 + 15 * need;
    brain.why = need > .5f ? "fast" : "slow";
    if (s.tied) {
        want = 45;
        brain.why = "tied";
    }
    if (fixed_rate) {
        want = fixed_rate;
        brain.why = "fixed";
    } else {
        if (!s.tied && s.at - brain.touched > 8000000)
            at_most(&want, 24, "resting");
        if (!s.tied && s.over)
            at_most(&want, 30, "window");
        if (brain.load)
            at_most(&want, brain.load > 1 ? 12 : 20, "busy");
    }
    if (s.battery)
        at_most(&want, s.tied ? 30 : 20, "battery");
    if (s.behind)
        at_most(&want, 5, "covered");
    if (!brain.rate)
        brain.rate = want;
    brain.rate += (want - brain.rate) * (1 - expf(-dt / (want > brain.rate ? .06f : s.behind ? .25f : .7f)));
    return 1000000 / brain.rate;
}
