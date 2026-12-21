precision highp float;
// graph-paper: minor + major lines in canvas space, density held constant on
// screen by picking a pitch from the zoom, like the dot grid does.
varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_zoom;

const vec3 BG    = vec3(0.043, 0.055, 0.098);
const vec3 MINOR = vec3(0.086, 0.145, 0.200);
const vec3 MAJOR = vec3(0.180, 0.380, 0.500);

float lineMask(float d, float w) { return 1.0 - smoothstep(w, w * 1.7, d); }

void main() {
    float z = clamp(u_zoom, 0.02, 8.0);
    float pitch = 32.0 * exp2(floor(-log2(z) + 0.75));   // canvas px per cell
    float camWrapped = 4096.0 * pitch;                   // keep floats small
    vec2 c = v_coords * size * z + mod(u_camera, camWrapped) * z;

    vec2 m = abs(mod(c + 0.5 * pitch * z, pitch * z) - 0.5 * pitch * z);
    vec2 M = abs(mod(c + 0.5 * 10.0 * pitch * z, 10.0 * pitch * z) - 0.5 * 10.0 * pitch * z);
    float minor = max(lineMask(m.x, 0.45), lineMask(m.y, 0.45));
    float major = max(lineMask(M.x, 0.75), lineMask(M.y, 0.75));

    vec3 col = BG;
    col = mix(col, MINOR, minor * 0.55);
    col = mix(col, MAJOR, major * 0.80);

    float v = smoothstep(0.95, 0.30, length((v_coords - 0.5) * vec2(1.04, 1.0)));
    col *= mix(0.80, 1.0, v);
    gl_FragColor = vec4(col, 1.0);
}
