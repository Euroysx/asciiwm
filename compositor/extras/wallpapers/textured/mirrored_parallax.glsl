precision highp float;

varying vec2 v_coords;
uniform sampler2D tex;

uniform vec2 u_camera;
uniform vec2 u_output_size;
uniform vec2 u_texture_size;

const float PARALLAX_FACTOR = 0.2;

void main() {
    vec2 parallax_camera = u_camera * PARALLAX_FACTOR;

    vec2 wrapped_camera = mod(parallax_camera, u_texture_size * 2.0);

    vec2 tile_uv = (v_coords * u_output_size + wrapped_camera) / u_texture_size;

    vec2 mirrored_uv = 1.0 - abs(mod(tile_uv, 2.0) - 1.0);

    vec3 col = texture2D(tex, mirrored_uv).rgb;

    gl_FragColor = vec4(col, 1.0);
}
