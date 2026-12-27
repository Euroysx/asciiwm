//_DEFINES
precision highp float;
varying vec2 v_coords;
uniform sampler2D tex;
uniform float alpha;

void main() {
    vec3 color = texture2D(tex, v_coords).rgb;
    gl_FragColor = vec4(color, 1.0);
}
