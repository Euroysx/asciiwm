precision highp float;
// Deep space that belongs to the canvas: nebulae and dust are anchored in world
// coordinates, so they pan and zoom with the windows instead of sliding in
// screen space. Three star layers give parallax depth at every zoom.
varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_zoom;
uniform float u_time;

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.23);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
               mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
    float v = 0.0, a = 0.5;
    for (int i = 0; i < 5; i++) {
        v += a * vnoise(p);
        p = p * 2.03 + vec2(11.3, 7.7);
        a *= 0.5;
    }
    return v;
}

// One star layer. cell is the average spacing in world px, so zooming in spreads
// the layer apart exactly like the windows around it.
float stars(vec2 world, float cell, float density, float seed, float phase) {
    vec2 q = world / cell + seed;
    vec2 id = floor(q);
    vec2 f = fract(q) - 0.5;
    float h = hash21(id + seed);
    if (h > density) return 0.0;
    vec2 at = (vec2(hash21(id + 1.7), hash21(id + 9.3)) - 0.5) * 0.7;
    float d = length(f - at);
    float bright = 0.35 + 0.65 * hash21(id + 4.1);
    float twinkle = 0.82 + 0.18 * sin(u_time * (0.5 + h) + phase + h * 6.28);
    float core = smoothstep(0.045, 0.0, d);
    float halo = smoothstep(0.15, 0.0, d) * 0.16;
    return (core + halo) * bright * twinkle;
}

void main() {
    float z = clamp(u_zoom, 0.02, 8.0);
    vec2 world = (v_coords * size) / z + u_camera;

    // Deep field: near-black blue with a faint vertical falloff.
    vec3 col = mix(vec3(0.008, 0.011, 0.024), vec3(0.020, 0.026, 0.050),
                   smoothstep(0.0, 1.0, v_coords.y));

    // Nebula clouds, two scales so zooming in never reveals one flat blob.
    vec2 n1 = world / 2200.0;
    vec2 n2 = world / 620.0;
    float cloud = fbm(n1) * 0.55 + fbm(n2) * 0.36 + fbm(n2 * 2.4) * 0.22;
    float hue = fbm(n1 * 1.7 + vec2(3.1, 9.4)) * 0.55 + fbm(n2 * 1.15 + vec2(0.4, 5.2)) * 0.65;

    vec3 teal = vec3(0.045, 0.230, 0.300);
    vec3 violet = vec3(0.260, 0.090, 0.380);
    vec3 rose = vec3(0.360, 0.110, 0.230);
    vec3 neb = mix(teal, violet, smoothstep(0.35, 0.72, hue));
    neb = mix(neb, rose, smoothstep(0.62, 0.95, fbm(n1 * 3.3 + vec2(5.0, 1.0))) * 0.7);

    float mask = smoothstep(0.40, 0.88, cloud);
    col += neb * mask * 0.95;
    // Brighter cores inside the densest clouds.
    col += vec3(0.10, 0.16, 0.26) * smoothstep(0.72, 0.98, cloud) * 0.8;

    // Dust lanes: dark filaments carved out of the clouds.
    float lane = fbm(n2 * 2.4 + vec2(1.7, 8.2));
    col *= 0.72 + 0.42 * smoothstep(0.25, 0.85, lane);

    // A tilted galactic band, warped by the same field so it is not a stripe.
    vec2 dir = normalize(vec2(0.82, 0.57));
    float warp = (fbm(n2 * 0.9) - 0.5) * 0.9;
    float band = exp(-pow((dot(world / 2600.0, vec2(-dir.y, dir.x)) + warp) * 2.4, 2.0));
    col += vec3(0.10, 0.12, 0.22) * band * (0.35 + 0.65 * fbm(n2 * 1.6));

    // Stars: far, mid, near. The near layer also twinkles hardest.
    col += vec3(0.72, 0.80, 1.00) * stars(world, 330.0, 0.55, 3.0, 0.0) * 0.55;
    col += vec3(0.86, 0.90, 1.00) * stars(world, 118.0, 0.42, 11.0, 1.7) * 0.75;
    col += vec3(1.00, 0.94, 0.86) * stars(world, 44.0, 0.28, 23.0, 3.1) * 0.82;

    // Fine dust grain so flat areas never band on an 8-bit panel.
    col += (hash21(floor(v_coords * size) + 0.5) - 0.5) * 0.012;

    gl_FragColor = vec4(col, 1.0);
}