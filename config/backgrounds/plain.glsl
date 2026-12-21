precision highp float;
// Flat colour with a soft vignette - the calmest option.
varying vec2 v_coords;

const vec3 BASE = vec3(0.041, 0.052, 0.082);   // edit these two lines
const vec3 EDGE = vec3(0.020, 0.026, 0.045);

void main() {
    float v = smoothstep(0.95, 0.25, length((v_coords - 0.5) * vec2(1.03, 1.0)));
    gl_FragColor = vec4(mix(EDGE, BASE, v), 1.0);
}
