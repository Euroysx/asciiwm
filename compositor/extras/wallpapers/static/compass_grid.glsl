precision highp float;

varying vec2 v_coords;
uniform vec2 size;

uniform vec2 u_camera;

const vec4 DOT_COLOR = vec4(1.0, 1.0, 1.0, 1.0);
const float DOT_SPACING = 80.0;
const float DOT_RADIUS = 1.0;

const float GRADIENT_SCALE = 1000.0;

const float TINT_STRENGTH = 0.45;

const vec3 BASE_COLOR = vec3(0.06, 0.06, 0.08);

const float WAVE_PERIOD = 2000.0;
const float WAVE_STRENGTH = 0.035;

const vec3 NORTH_COLOR = vec3(0.2, 0.35, 0.9);
const vec3 SOUTH_COLOR = vec3(0.9, 0.2, 0.2);
const vec3 EAST_COLOR  = vec3(0.9, 0.8, 0.15);
const vec3 WEST_COLOR  = vec3(0.15, 0.8, 0.3);

void main() {
    vec2 canvas_pos = v_coords * size + u_camera;

    vec2 norm = canvas_pos / (GRADIENT_SCALE + abs(canvas_pos));

    float north = max(-norm.y, 0.0);
    float south = max( norm.y, 0.0);
    float east  = max( norm.x, 0.0);
    float west  = max(-norm.x, 0.0);

    vec3 tint = north * NORTH_COLOR
              + south * SOUTH_COLOR
              + east  * EAST_COLOR
              + west  * WEST_COLOR;

    float dist = length(canvas_pos);
    float wave_phase = mod(dist, WAVE_PERIOD);
    float wave = sin(wave_phase / WAVE_PERIOD * 6.2832) * WAVE_STRENGTH;

    vec3 bg = BASE_COLOR + tint * TINT_STRENGTH + wave;

    vec2 canvas_mod = mod(canvas_pos, DOT_SPACING);
    vec2 dist_to_dot = min(canvas_mod, DOT_SPACING - canvas_mod);
    float d = length(dist_to_dot);
    float dot_alpha = 1.0 - smoothstep(DOT_RADIUS - 0.5, DOT_RADIUS + 0.5, d);

    gl_FragColor = vec4(mix(bg, DOT_COLOR.rgb, dot_alpha), 1.0);
}
