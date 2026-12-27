precision highp float;

varying vec2 v_coords;
uniform sampler2D tex;

uniform vec2 u_camera;
uniform vec2 u_output_size;
uniform vec2 u_texture_size;
uniform vec4 u_canvas_rect;
uniform float u_zoom;

const float ROOM = 1.3;

const float DEPTH = 0.2;

const float MIN_ROOM = 1.05;

void main() {
    vec2 view = u_output_size;

    float room = max(ROOM * pow(u_zoom, DEPTH), MIN_ROOM);
    vec2 picture = u_texture_size
        * max(view.x / u_texture_size.x, view.y / u_texture_size.y) * room;

    vec2 center = u_camera + view * 0.5;
    vec2 progress = clamp((center - u_canvas_rect.xy) / max(u_canvas_rect.zw, 1.0), 0.0, 1.0);

    progress = mix(vec2(0.5), progress, step(1.0, u_canvas_rect.zw));

    vec2 offset = progress * (picture - view);
    vec2 uv = (offset + v_coords * view) / picture;

    gl_FragColor = vec4(texture2D(tex, uv).rgb, 1.0);
}
