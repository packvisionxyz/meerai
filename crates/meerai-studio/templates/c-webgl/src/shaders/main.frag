#version 300 es
precision highp float;

in vec3 v_world_normal;

uniform vec3 u_light_dir;
uniform vec3 u_base_color;

out vec4 frag_color;

void main() {
    vec3 n = normalize(v_world_normal);
    vec3 l = normalize(u_light_dir);
    float ndotl = max(dot(n, l), 0.0);
    vec3 hemi = mix(vec3(0.10, 0.12, 0.18), vec3(0.85, 0.90, 1.0), n.y * 0.5 + 0.5);
    float rim = pow(clamp(1.0 - max(n.z, 0.0), 0.0, 1.0), 3.0) * 0.32;
    vec3 lit = u_base_color * (hemi * 0.42 + vec3(1.0, 0.96, 0.90) * ndotl * 0.88)
        + vec3(0.43, 0.66, 1.0) * rim;
    vec3 mapped = lit / (lit + vec3(1.0));
    frag_color = vec4(pow(mapped, vec3(1.0 / 2.2)), 1.0);
}
