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

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let l = normalize(u.light_dir.xyz);
    let view_pos = vec3<f32>(2.8, 1.9, 3.6);
    let v = normalize(view_pos - in.world_pos);
    let h = normalize(l + v);
    let grain = hash3(floor(in.world_pos * 18.0));
    let roughness = clamp(0.38 + (grain - 0.5) * 0.22, 0.15, 0.9);
    let ndotl = max(dot(n, l), 0.0);
    let spec_pow = mix(64.0, 8.0, roughness);
    let spec = pow(max(dot(n, h), 0.0), spec_pow) * (1.0 - roughness * 0.7) * 0.45;
    let hemi = mix(vec3<f32>(0.12, 0.16, 0.24), vec3<f32>(0.76, 0.86, 1.0), n.y * 0.5 + 0.5);
    let rim = pow(clamp(1.0 - max(dot(n, v), 0.0), 0.0, 1.0), 3.0) * 0.35;
    let albedo = u.base_color.rgb * (0.94 + grain * 0.12);
    let lit = albedo * (hemi * 0.46 + vec3<f32>(1.0, 0.95, 0.88) * ndotl * 0.92)
        + vec3<f32>(0.95, 0.97, 1.0) * spec
        + vec3<f32>(0.43, 0.68, 1.0) * rim;
    let fog_dist = length(in.world_pos - view_pos);
    let fog = clamp(1.0 - exp(-fog_dist * 0.045), 0.0, 0.65);
    let horizon = vec3<f32>(0.08, 0.10, 0.16);
    let blended = mix(lit, horizon, fog);
    let mapped = aces_filmic(blended);
    return vec4<f32>(pow(mapped, vec3<f32>(1.0 / 2.2)), u.base_color.a);
}
