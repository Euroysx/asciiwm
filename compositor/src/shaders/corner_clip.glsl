// Per-element surface clipping to a rounded rectangle in geometry-space.
// Wraps every WaylandSurfaceRenderElement of a window (root toplevel and all
// subsurfaces), mapping each element's buffer UV into the window's geometry-
// normalized [0,1] space via `input_to_geo`. Pixels outside geometry are
// discarded; pixels near the rounded corners get alpha-faded.
//
// Combines clipped-surface and rounding-alpha logic into one fragment shader.
//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;

#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform float aa_scale; // output_scale * zoom — keeps AA band ~1 output px wide
uniform vec2 geo_size; // the clip rect as drawn, in logical px (device px / aa_scale)
uniform vec4 corner_radius; // (top_left, top_right, bottom_right, bottom_left)
uniform mat3 input_to_geo; // buffer UV → geometry-normalized [0,1]²
uniform vec4 sample_bounds; // (min, max) buffer UV of the painted texels

float corner_alpha(vec2 coords, vec2 size, vec4 r) {
    vec2 center;
    float radius;
    if (coords.x < r.x && coords.y < r.x) {
        radius = r.x;
        center = vec2(radius, radius);
    } else if (size.x - r.y < coords.x && coords.y < r.y) {
        radius = r.y;
        center = vec2(size.x - radius, radius);
    } else if (size.x - r.z < coords.x && size.y - r.z < coords.y) {
        radius = r.z;
        center = vec2(size.x - radius, size.y - radius);
    } else if (coords.x < r.w && size.y - r.w < coords.y) {
        radius = r.w;
        center = vec2(radius, size.y - radius);
    } else {
        return 1.0;
    }
    float dist = distance(coords, center);
    float t = clamp((dist - radius) * aa_scale + 0.5, 0.0, 1.0);
    return 1.0 - t * t * (3.0 - 2.0 * t);
}

#if defined(ASCII)
// Characters on the empty parts of an app. A cell gets one only where the app shows
// a single flat colour in the cell and around it, so text, pictures and lines stay
// as the app drew them. Nothing here depends on time: the characters lie still.
uniform vec4 ascii_light; // ink on a dark app; a is the strength
uniform vec4 ascii_dark; // ink on a light app

const vec2 CELL = vec2(8.0, 14.0); // logical px
const vec2 GLYPH = vec2(5.0, 7.0);

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

// How full the cell is, 0 to 1: folded waves that bend each other, with a little grain.
float relief(vec2 cell) {
    vec2 p = cell * vec2(0.11, 0.19);
    p += 1.3 * sin(p.yx * vec2(0.83, 0.71) + vec2(1.7, 4.1));
    p += 0.8 * sin(p.yx * vec2(1.57, 1.31) + vec2(0.4, 2.6));
    float ridge = 1.0 - abs(sin(p.x + 0.6 * p.y));
    float hill = 0.5 + 0.5 * sin(0.7 * p.y - 0.4 * p.x);
    return clamp(0.75 * ridge * ridge + 0.4 * hill + 0.1 * (hash(cell) - 0.5), 0.0, 0.999);
}

// Rows of a 5 by 7 letter, 5 bits each, top row first: four rows in x, three in y.
vec2 glyph(float level) {
    if (level < 1.0) return vec2(0.0, 128.0); // .
    if (level < 2.0) return vec2(4096.0, 4.0); // :
    if (level < 3.0) return vec2(458752.0, 0.0); // -
    if (level < 4.0) return vec2(14336.0, 14.0); // =
    if (level < 5.0) return vec2(1020032.0, 132.0); // +
    if (level < 6.0) return vec2(1030816.0, 686.0); // *
    if (level < 7.0) return vec2(345088.0, 17732.0); // x
    if (level < 8.0) return vec2(139875.0, 25378.0); // %
    if (level < 9.0) return vec2(359754.0, 10591.0); // #
    return vec2(718382.0, 30781.0); // @
}

// 2 to the power of -n for a whole n below 32, exact on every GPU; exp2 need not be.
float half_to(float n) {
    float p = 1.0;
    if (n >= 16.0) { p *= 0.0000152587890625; n -= 16.0; }
    if (n >= 8.0) { p *= 0.00390625; n -= 8.0; }
    if (n >= 4.0) { p *= 0.0625; n -= 4.0; }
    if (n >= 2.0) { p *= 0.25; n -= 2.0; }
    return n >= 1.0 ? p * 0.5 : p;
}

float dot_at(vec2 rows, vec2 at) {
    if (any(lessThan(at, vec2(0.0))) || any(greaterThanEqual(at, GLYPH)))
        return 0.0;
    float n = at.x + 5.0 * at.y;
    // Half a bit up, so that rounding still lands on the right one.
    return n < 20.0 ? mod(floor((rows.x + 0.5) * half_to(n)), 2.0) : mod(floor((rows.y + 0.5) * half_to(n - 20.0)), 2.0);
}

// The part of this output pixel the letter covers.
float covered(vec2 rows, vec2 at) {
    float wide = min(1.0 / aa_scale, 1.0);
    vec2 low = at - 0.5 * wide;
    vec2 base = floor(low);
    vec2 next = clamp((low + wide - base - 1.0) / wide, 0.0, 1.0);
    if (next.x + next.y < 0.004)
        return dot_at(rows, base);
    return mix(mix(dot_at(rows, base), dot_at(rows, base + vec2(1.0, 0.0)), next.x),
               mix(dot_at(rows, base + vec2(0.0, 1.0)), dot_at(rows, base + vec2(1.0, 1.0)), next.x),
               next.y);
}

vec4 app_at(vec2 at) {
    vec2 uv = (at / geo_size - input_to_geo[2].xy) / vec2(input_to_geo[0][0], input_to_geo[1][1]);
    vec4 c = texture2D(tex, clamp(uv, sample_bounds.xy, sample_bounds.zw));
    #ifdef NO_ALPHA
    c.a = 1.0;
    #endif
    return c;
}

bool differs(vec4 a, vec4 b) {
    return any(greaterThan(abs(a - b), vec4(0.006)));
}

float off_paper(vec2 at, vec4 paper) {
    vec4 d = abs(app_at(at) - paper);
    return max(max(d.r, d.g), max(d.b, d.a));
}

// Samples sit on the corners between pixels, so linear filtering makes each see four.
// They form a checkerboard: a line one pixel wide cannot slip between them.
bool empty(vec2 corner, vec4 paper) {
    float most = 0.0;
    // First further out: a button or a gap between two lines of text is not a background.
    vec2 centre = corner + CELL * 0.5;
    for (int n = 0; n < 3; n++) {
        float along = float(n) * 3.0 - 3.0;
        most = max(most, off_paper(centre + vec2(-17.0, along), paper));
        most = max(most, off_paper(centre + vec2(17.0, along), paper));
        most = max(most, off_paper(centre + vec2(along, -20.0), paper));
        most = max(most, off_paper(centre + vec2(along, 20.0), paper));
    }
    if (most > 0.006)
        return false;
    for (int y = 0; y < 5; y++) {
        for (int x = 0; x < 3; x++) {
            vec2 at = corner + vec2(float(x), float(y)) * 4.0 - 1.0;
            most = max(most, off_paper(at, paper));
            most = max(most, off_paper(at + 2.0, paper));
        }
    }
    return most <= 0.006;
}

vec4 with_characters(vec4 color, vec2 at) {
    // Too small to read when zoomed out: fade instead of shimmering.
    float shown = smoothstep(0.45, 0.8, aa_scale) * ascii_light.a;
    vec2 cell = floor(at / CELL);
    vec2 corner = cell * CELL;
    if (shown <= 0.0 || corner.x + CELL.x > geo_size.x || corner.y + CELL.y > geo_size.y)
        return color;
    // Cheapest first: most pixels are between the letters or not on the paper.
    vec2 spot = at - corner - vec2(1.0, 3.0);
    float edge = 0.5 * min(1.0 / aa_scale, 1.0);
    if (any(lessThanEqual(spot, vec2(-edge))) || any(greaterThanEqual(spot, GLYPH + edge)))
        return color;
    vec4 paper = app_at(corner + floor(CELL * 0.5));
    if (paper.a < 0.05 || differs(color, paper))
        return color;
    float full = relief(cell);
    float ink = covered(glyph(floor(full * 10.0)), spot);
    if (ink <= 0.0 || !empty(corner, paper))
        return color;
    float light = dot(paper.rgb / paper.a, vec3(0.299, 0.587, 0.114));
    vec3 tint = light < 0.5 ? ascii_light.rgb : ascii_dark.rgb;
    return vec4(mix(color.rgb, tint * color.a, ink * shown * (0.3 + 0.7 * full)), color.a);
}
#endif

void main() {
    vec3 coords_geo = input_to_geo * vec3(v_coords, 1.0);

    vec4 color = texture2D(tex, clamp(v_coords, sample_bounds.xy, sample_bounds.zw));
    #ifdef NO_ALPHA
    color = vec4(color.rgb, 1.0);
    #endif

    if (coords_geo.x < 0.0 || 1.0 < coords_geo.x
            || coords_geo.y < 0.0 || 1.0 < coords_geo.y) {
        color = vec4(0.0);
    } else {
        #if defined(ASCII)
        color = with_characters(color, coords_geo.xy * geo_size);
        #endif
        color = color * corner_alpha(coords_geo.xy * geo_size, geo_size, corner_radius);
    }

    color = color * alpha;

    #if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
    #endif

    gl_FragColor = color;
}
