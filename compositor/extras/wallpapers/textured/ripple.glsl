precision highp float;

varying vec2 v_coords;
uniform sampler2D tex;

uniform vec2 u_camera;
uniform vec2 u_output_size;
uniform vec2 u_texture_size;
uniform float u_time;

const float WAVES = 4.0;
const float AMPLITUDE = 12.0;
const float SPEED = 0.8;

const float TAU = 6.2831853;

void main() {
    vec2 tile_uv =
        (v_coords * u_output_size + mod(u_camera, u_texture_size)) / u_texture_size;

    float t = u_time * SPEED;
    vec2 ripple = vec2(
        sin(tile_uv.y * TAU * WAVES + t),
        cos(tile_uv.x * TAU * WAVES + t * 1.3)
    ) * (AMPLITUDE / u_texture_size);

    vec3 col = texture2D(tex, fract(tile_uv + ripple)).rgb;

    float crest = sin(tile_uv.y * TAU * WAVES + t) * 0.5 + 0.5;
    col += crest * crest * 0.09;

    gl_FragColor = vec4(col, 1.0);
}
