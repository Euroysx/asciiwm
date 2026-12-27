precision highp float;
varying vec2 v_coords;
uniform float alpha;
uniform vec2 size;
uniform vec4 u_inner_rect;
uniform float u_inner_radius;
uniform float u_border_width;
uniform float u_outer_radius;
uniform float u_aa_scale;
uniform vec4 u_color;

float sd_rounded_box(vec2 p, vec2 half_size, float r) {
    vec2 q = abs(p) - half_size + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec2 pixel = v_coords * size;
    vec2 inner_center = u_inner_rect.xy + u_inner_rect.zw * 0.5;
    vec2 inner_half = u_inner_rect.zw * 0.5;
    vec2 p = pixel - inner_center;

    vec2 outer_half = inner_half + vec2(u_border_width);

    float sd_inner = sd_rounded_box(p, inner_half, u_inner_radius);
    float sd_outer = sd_rounded_box(p, outer_half, u_outer_radius);

    float a_outer = clamp(0.5 - sd_outer * u_aa_scale, 0.0, 1.0);
    float a_inner = clamp(0.5 + sd_inner * u_aa_scale, 0.0, 1.0);
    float coverage = a_outer * a_inner;

    gl_FragColor = u_color * coverage * alpha;
}
