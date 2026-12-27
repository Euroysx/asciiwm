precision highp float;

varying vec2 v_coords;
uniform vec2 size;

uniform vec2 u_camera;

const vec4 BG_COLOR = vec4(0.0, 0.0, 0.0, 1.0);
const vec4 DOT_COLOR = vec4(1.0, 1.0, 1.0, 1.0);
const float DOT_SPACING = 80.0;
const float DOT_RADIUS = 1.0;

void main() {
    vec2 screen_pixel = v_coords * size;
    vec2 canvas_pos = screen_pixel + mod(u_camera, DOT_SPACING);

    vec2 grid = mod(canvas_pos, DOT_SPACING);
    vec2 dist = min(grid, DOT_SPACING - grid);
    float d = length(dist);

    float dot_alpha = 1.0 - smoothstep(DOT_RADIUS - 0.5, DOT_RADIUS + 0.5, d);

    gl_FragColor = mix(BG_COLOR, DOT_COLOR, dot_alpha);
}
