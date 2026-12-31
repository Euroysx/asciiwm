enum scene { EYE, SKULL, INK, MATRIX, TORII, PEAKS, KNOT,
             BLACKHOLE, WHALE, WHEAT, FOREST, SWARM, CITY,
             DRAGON, KRAKEN, SPIDER, DUNGEON, LIGHTHOUSE, GEARS, HARP, LETTERS,
             UFO, SAKURA, OWL, ASTRONAUT, TORNADO, FIREWORKS, SILK, TRAIN,
             KAIJU, BAMBOO, PUPPET, SNOWGLOBE, PYRAMIDS, DANDELION, CAROUSEL, KOI,
             PLASMA, FROST, FOX, PINBALL,
             VINYL, JELLY, KALEIDO, HIGHWAY, BLOOM, CASTLE,
             SHRINE, TITAN, WAVE, PHOENIX, HOURGLASS,
             HOLLOW, THUNDER, CLASH, ANGLER,
             SHARK, PYTHON, SCORPION, CROCODILE, EAGLE, MANTA, TIGER,
             CENTIPEDE, HUMMINGBIRD, CUTTLEFISH, TURTLE, HORSE,
             JET, HELICOPTER, DRIFTCAR, SUBMARINE, MECHSPIDER,
             FERRO, PAWN, DIAMOND, KATANA, CRANE,
             STATUE, WORLDS, SLEEPER,
             UNSEAM, ADDRESS, ORCHARD, LOWTIDE, LOOSE_THREAD, SCENES };
static enum scene mode = EYE;
static const char *names[] = {"eye", "skull", "ink", "matrix", "torii", "peaks", "knot",
                              "blackhole", "whale", "wheat", "forest", "swarm", "city",
                              "dragon", "kraken", "spider", "dungeon", "lighthouse", "gears", "harp", "letters",
                              "ufo", "sakura", "owl", "astronaut", "tornado", "fireworks", "silk", "train",
                              "kaiju", "bamboo", "puppet", "snowglobe", "pyramids", "dandelion", "carousel", "koi",
                              "plasma", "frost", "fox", "pinball",
                              "vinyl", "jelly", "kaleido", "highway", "bloom", "castle",
                              "shrine", "titan", "wave", "phoenix", "hourglass",
                              "hollow", "thunder", "clash", "angler",
                              "shark", "python", "scorpion", "crocodile", "eagle", "manta", "tiger",
                              "centipede", "hummingbird", "cuttlefish", "turtle", "horse",
                              "jet", "helicopter", "driftcar", "submarine", "mechspider",
                              "ferro", "pawn", "diamond", "katana", "crane",
                              "statue", "worlds", "sleeper",
                              "unseam", "address", "orchard", "lowtide", "loosethread"};
static const char *layers[] = {"awm-vermilion", "awm-skull", "awm-ink",  "awm-matrix",
                               "awm-torii",     "awm-peaks", "awm-knot",
                               "awm-blackhole", "awm-whale", "awm-wheat", "awm-forest", "awm-swarm", "awm-city",
                               "awm-dragon", "awm-kraken", "awm-spider", "awm-dungeon", "awm-lighthouse",
                               "awm-gears", "awm-harp", "awm-letters",
                               "awm-ufo", "awm-sakura", "awm-owl", "awm-astronaut", "awm-tornado",
                               "awm-fireworks", "awm-silk", "awm-train",
                               "awm-kaiju", "awm-bamboo", "awm-puppet", "awm-snowglobe", "awm-pyramids",
                               "awm-dandelion", "awm-carousel", "awm-koi",
                               "awm-plasma", "awm-frost", "awm-fox", "awm-pinball",
                               "awm-vinyl", "awm-jelly", "awm-kaleido", "awm-highway", "awm-bloom", "awm-castle",
                               "awm-shrine", "awm-titan", "awm-wave", "awm-phoenix", "awm-hourglass",
                               "awm-hollow", "awm-thunder", "awm-clash", "awm-angler",
                               "awm-shark", "awm-python", "awm-scorpion", "awm-crocodile", "awm-eagle", "awm-manta", "awm-tiger",
                               "awm-centipede", "awm-hummingbird", "awm-cuttlefish", "awm-turtle", "awm-horse",
                               "awm-jet", "awm-helicopter", "awm-driftcar", "awm-submarine", "awm-mechspider",
                               "awm-ferro", "awm-pawn", "awm-diamond", "awm-katana", "awm-crane",
                               "awm-statue", "awm-worlds", "awm-sleeper",
                               "awm-unseam", "awm-address", "awm-orchard", "awm-lowtide", "awm-loosethread"};
static bool choose(const char *path) {
    const char *base = strrchr(path, '/');
    base = base ? base + 1 : path;
    for (int i = 0; i < SCENES; i++) {
        size_t n = strlen(names[i]);
        if (!strncmp(base, names[i], n) && (!base[n] || !strcmp(base + n, ".jpg"))) {
            mode = i;
            return true;
        }
    }
    return false;
}
typedef struct {
    float x, y;
} Point;
static Point P(float x, float y) { return (Point){x, y}; }
static Point lerp(Point a, Point b, float t) {
    return P(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
}
static float separation(Point a, Point b) { return hypotf(a.x - b.x, a.y - b.y); }
static const float tau = 6.283185307f;
static Point tail[20];
static float energy, tempo = 1;
static float after(float keep) { return tempo == 1 ? keep : powf(keep, tempo); }
static float ease(float part) { return tempo == 1 ? part : 1 - powf(1 - part, tempo); }
static bool started;
static float W, H, S;
static Point im_pointer;
static bool track(float x, float y) {
    Point p = P(sat(x), sat(y));
    im_pointer = p;
    if (!started) {
        for (int i = 0; i < 20; i++)
            tail[i] = p;
        started = true;
        return true;
    }
    float near = ease(.57f), lead = ease(.53f), speed = separation(tail[0], p) * lead / (.53f * tempo);
    bool dirty = false;
    for (int i = 0; i < 20; i++) {
        Point q = i ? tail[i - 1] : p;
        float gap = separation(tail[i], q);
        if (gap > .00029f) {
            tail[i] = lerp(tail[i], q, i ? near : lead);
            dirty = true;
        } else
            tail[i] = q;
    }
    energy = fmaxf(energy * after(.88f), sat(speed * 14));
    return dirty || energy > .009f;
}
static Point wake(int i) { return P(tail[i].x * W, tail[i].y * H); }