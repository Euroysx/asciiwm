struct senses {
    int64_t at;
    bool battery, tied;
};
static struct {
    float rate;
    int64_t at;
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
    float dt = brain.at ? fminf((s.at - brain.at) * 1e-6f, 1) : 0, want = fixed_rate ? fixed_rate : 45.4f;
    brain.at = s.at;
    brain.why = fixed_rate ? "fixed" : "full";
    if (!fixed_rate && brain.load)
        at_most(&want, brain.load > 1 ? 12 : 20, "busy");
    if (s.battery)
        at_most(&want, s.tied ? 30 : 20, "battery");
    brain.rate += (want - brain.rate) * (1 - expf(-dt / (want > brain.rate ? .06f : .7f)));
    if (!brain.rate || fabsf(want - brain.rate) < .05f)
        brain.rate = want;
    return 1000000 / brain.rate;
}
