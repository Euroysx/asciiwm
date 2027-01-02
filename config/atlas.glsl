precision highp float;
varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_zoom;
float wash(vec2 p){return exp(-dot(p,p));}
void main() {
    vec2 p = v_coords;
    vec2 xy = p * size + u_camera;
    vec3 ink = vec3(.048,.063,.109);
    ink += vec3(.049,.155,.171) * wash((p-vec2(.11,.16))*vec2(2.05,2.0));
    ink += vec3(.154,.087,.265) * wash((p-vec2(.95,.94))*vec2(2.6,1.75));
    float z = clamp(u_zoom,.025,15.0);
    float pitch = 32.0 * exp2(floor(-log2(z)+.75));
    vec2 cell = abs(mod(xy + .5*pitch,pitch) - .5*pitch)*z;
    float dotMask = 1.0-smoothstep(.42,1.55,length(cell));
    float major = 1.0-smoothstep(.2,1.5,length((mod(xy+4.0*pitch,8.0*pitch)-4.0*pitch)*z));
    ink += vec3(.40,.67,.78)*(.25*dotMask+.19*major);
    gl_FragColor = vec4(ink,1.0);
}
