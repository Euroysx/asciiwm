precision highp float;
// Slow colour drift, canvas-anchored so it scrolls with the view and never ends.
varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_time;

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5453);
}

void main() {
    vec2 c = (v_coords * size + mod(u_camera, 4096.0)) * 0.0009;
    float t = u_time * 0.05;
    float a = sin(c.x * 1.3 + t) + sin(c.y * 0.9 - t * 0.7) + sin((c.x + c.y) * 0.7 + t * 1.3);
    float b = sin(c.y * 1.1 - c.x * 0.5 - t * 0.8) + sin(c.x * 0.6 + t) * 0.6;

    vec3 col = mix(vec3(0.045, 0.060, 0.120), vec3(0.090, 0.360, 0.440), smoothstep(-1.2, 1.6, a) * 0.80);
    col += vec3(0.250, 0.090, 0.380) * smoothstep(0.3, 1.9, b) * 0.85;
    col += vec3(0.040, 0.170, 0.210) * smoothstep(1.1, 2.6, -b) * 0.75;

    // a little grain so the large gradients do not band on an 8-bit panel
    col += (hash(v_coords * size + fract(u_time) * 91.0) - 0.5) * 0.012;

    float v = smoothstep(0.95, 0.25, length((v_coords - 0.5) * vec2(1.03, 1.0)));
    col *= mix(0.78, 1.0, v);
    gl_FragColor = vec4(col, 1.0);
}
