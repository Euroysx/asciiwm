//_DEFINES
precision highp float;
varying vec2 v_coords;
uniform sampler2D tex;
uniform float alpha;

uniform vec2 u_camera;
uniform vec2 u_tile_size;
uniform vec2 u_output_size;

void main() {
    vec2 screen_pixel = v_coords * u_output_size;
#ifdef MIRROR
    vec2 canvas_pos = screen_pixel + mod(u_camera, 2.0 * u_tile_size);
    vec2 centered = canvas_pos + floor(u_tile_size * 0.5);
    vec2 uv = 1.0 - abs(1.0 - mod(centered / u_tile_size, 2.0));
#else
    vec2 canvas_pos = screen_pixel + mod(u_camera, u_tile_size);
    vec2 centered = canvas_pos + floor(u_tile_size * 0.5);
    vec2 uv = mod(centered, u_tile_size) / u_tile_size;
#endif
    vec4 color = texture2D(tex, uv);
    #ifdef NO_ALPHA
    color = vec4(color.rgb, 1.0);
    #endif
    gl_FragColor = color * alpha;
}
