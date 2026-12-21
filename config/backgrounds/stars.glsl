precision highp float;
// A starfield that belongs to the canvas: cells hash to a star each, so it is
// infinite in every direction and needs no wrap. u_time makes them twinkle.
varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_zoom;
uniform float u_time;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 345.45));
    p += dot(p, p + 34.345);
    return fract(p.x * p.y);
}

void main() {
    vec3 col = vec3(0.030, 0.038, 0.075);
    col += vec3(0.05, 0.09, 0.14) * smoothstep(0.9, 0.0, length(v_coords - vec2(0.25, 0.75)));
    col += vec3(0.12, 0.06, 0.16) * smoothstep(0.9, 0.0, length(v_coords - vec2(0.85, 0.20)));

    float z = clamp(u_zoom, 0.02, 6.0);
    float cell = 96.0 * z;                        // screen px per cell
    vec2 p = (v_coords * size + mod(u_camera, 8192.0) * z) / cell;

    for (int i = 0; i < 2; i++) {
        vec2 q = p + float(i) * 17.31;
        vec2 id = floor(q);
        vec2 f = fract(q) - 0.5;
        float h = hash21(id);
        vec2 at = (vec2(hash21(id + 1.7), hash21(id + 9.3)) - 0.5) * 0.7;
        float d = length(f - at);
        float bright = 0.45 + 0.55 * hash21(id + 4.1);
        float twinkle = 0.75 + 0.25 * sin(u_time * (0.6 + h) + h * 6.28);
        float star = smoothstep(0.030, 0.0, d) * step(0.55, h) * bright * twinkle;
        col += vec3(0.75, 0.82, 0.95) * star;
    }
    gl_FragColor = vec4(col, 1.0);
}
