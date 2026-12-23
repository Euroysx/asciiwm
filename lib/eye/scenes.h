// Scene names and the pointer trail shared by the character-cell scenes.
enum scene { EYE, SKULL, INK, MATRIX, TORII, PEAKS, KNOT,
             BLACKHOLE, WHALE, WHEAT, FOREST, SWARM, CITY,
             DRAGON, KRAKEN, SPIDER, DUNGEON, LIGHTHOUSE, GEARS, HARP, LETTERS,
             UFO, SAKURA, OWL, ASTRONAUT, TORNADO, FIREWORKS, SILK, TRAIN,
             KAIJU, BAMBOO, PUPPET, SNOWGLOBE, PYRAMIDS, DANDELION, CAROUSEL, KOI,
             PLASMA, FROST, FOX, PINBALL,
             VINYL, JELLY, KALEIDO, HIGHWAY, BLOOM, CASTLE,
             SHRINE, TITAN, WAVE, PHOENIX, HOURGLASS, SCENES };
static enum scene mode = EYE;
static const char *names[] = {"eye", "skull", "ink", "matrix", "torii", "peaks", "knot",
                              "blackhole", "whale", "wheat", "forest", "swarm", "city",
                              "dragon", "kraken", "spider", "dungeon", "lighthouse", "gears", "harp", "letters",
                              "ufo", "sakura", "owl", "astronaut", "tornado", "fireworks", "silk", "train",
                              "kaiju", "bamboo", "puppet", "snowglobe", "pyramids", "dandelion", "carousel", "koi",
                              "plasma", "frost", "fox", "pinball",
                              "vinyl", "jelly", "kaleido", "highway", "bloom", "castle",
                              "shrine", "titan", "wave", "phoenix", "hourglass"};
static const char *layers[] = {"castle-vermilion", "castle-skull", "castle-ink",  "castle-matrix",
                               "castle-torii",     "castle-peaks", "castle-knot",
                               "castle-blackhole", "castle-whale", "castle-wheat", "castle-forest", "castle-swarm", "castle-city",
                               "castle-dragon", "castle-kraken", "castle-spider", "castle-dungeon", "castle-lighthouse",
                               "castle-gears", "castle-harp", "castle-letters",
                               "castle-ufo", "castle-sakura", "castle-owl", "castle-astronaut", "castle-tornado",
                               "castle-fireworks", "castle-silk", "castle-train",
                               "castle-kaiju", "castle-bamboo", "castle-puppet", "castle-snowglobe", "castle-pyramids",
                               "castle-dandelion", "castle-carousel", "castle-koi",
                               "castle-plasma", "castle-frost", "castle-fox", "castle-pinball",
                               "castle-vinyl", "castle-jelly", "castle-kaleido", "castle-highway", "castle-bloom", "castle-castle",
                               "castle-shrine", "castle-titan", "castle-wave", "castle-phoenix", "castle-hourglass"};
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
static float energy;
static bool started;
static float W, H, S;
// A chain of low-pass filters makes a short, bounded wake. No clock-driven
// repaint once the last point has settled. Coordinates are relative to output.
static bool track(float x, float y) {
    Point p = P(sat(x), sat(y));
    if (!started) {
        for (int i = 0; i < 20; i++)
            tail[i] = p;
        started = true;
        return true;
    }
    float speed = separation(tail[0], p);
    bool dirty = false;
    for (int i = 0; i < 20; i++) {
        Point q = i ? tail[i - 1] : p;
        float gap = separation(tail[i], q);
        if (gap > .00029f) {
            tail[i] = lerp(tail[i], q, i ? .57f : .53f);
            dirty = true;
        } else
            tail[i] = q;
    }
    energy = fmaxf(energy * .88f, sat(speed * 14));
    return dirty || energy > .009f;
}
static Point wake(int i) { return P(tail[i].x * W, tail[i].y * H); }