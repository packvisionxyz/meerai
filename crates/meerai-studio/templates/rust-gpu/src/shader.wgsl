struct Uniforms {
    mvp: mat4x4<f32>,
    model: mat4x4<f32>,
    light_dir: vec4<f32>,
    base_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) world_pos: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world = u.model * vec4<f32>(in.position, 1.0);
    out.clip_position = u.mvp * vec4<f32>(in.position, 1.0);
    out.world_normal = normalize((u.model * vec4<f32>(in.normal, 0.0)).xyz);
    out.world_pos = world.xyz;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let l = normalize(u.light_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let hemi = mix(vec3<f32>(0.10, 0.12, 0.18), vec3<f32>(0.85, 0.90, 1.0), n.y * 0.5 + 0.5);
    let rim = pow(clamp(1.0 - max(n.z, 0.0), 0.0, 1.0), 3.0) * 0.32;
    let lit = u.base_color.rgb * (hemi * 0.42 + vec3<f32>(1.0, 0.96, 0.90) * ndotl * 0.88)
        + vec3<f32>(0.43, 0.66, 1.0) * rim;
    let mapped = lit / (lit + vec3<f32>(1.0));
    return vec4<f32>(pow(mapped, vec3<f32>(1.0 / 2.2)), u.base_color.a);
}
