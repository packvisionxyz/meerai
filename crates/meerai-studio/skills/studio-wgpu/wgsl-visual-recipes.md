# WGSL Visual Quality Recipes

Copy-ready, `naga`-validated WGSL blocks for `wgpu` 24 games and tools. Keep every uniform struct 16-byte aligned and split lit surfaces, unlit VFX particles, and 2D SDF UI onto separate pipelines.

## 1. ACES Filmic Tone Mapping + Stylized PBR-Lite Surface (`fs_surface`)

Replaces naive Reinhard (`c / (c + 1)`) washout and flat solid shading with Narkowicz ACES Filmic tone mapping, warm-key / cool-hemisphere separation, Fresnel rim light, procedural world-space breakup, and height + distance fog.

```wgsl
struct SurfaceUniforms {
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    fog_color: vec4<f32>,
    sky_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: SurfaceUniforms;

struct SurfaceIn {
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) ao_glow: vec2<f32>,
};

fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn value_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let n000 = hash31(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, w.x);
    let nx10 = mix(n010, n110, w.x);
    let nx01 = mix(n001, n101, w.x);
    let nx11 = mix(n011, n111, w.x);
    let nxy0 = mix(nx00, nx10, w.y);
    let nxy1 = mix(nx01, nx11, w.y);
    return mix(nxy0, nxy1, w.z);
}

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    let num = x * (a * x + vec3<f32>(b));
    let den = x * (c * x + vec3<f32>(d)) + vec3<f32>(e);
    return clamp(num / den, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn safe_normalize(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len_sq = dot(v, v);
    if (len_sq <= 1e-8) {
        return fallback;
    }
    return v * inverseSqrt(len_sq);
}

@fragment
fn fs_surface(in: SurfaceIn) -> @location(0) vec4<f32> {
    let n = safe_normalize(in.world_normal, vec3<f32>(0.0, 1.0, 0.0));
    let l = safe_normalize(u.light_dir.xyz, vec3<f32>(0.4, 0.8, 0.4));
    let to_cam = u.camera_pos.xyz - in.world_pos;
    let dist = length(to_cam);
    let v = safe_normalize(to_cam, vec3<f32>(0.0, 0.0, 1.0));

    let grain = value_noise3(in.world_pos * 4.5) * 0.65 + value_noise3(in.world_pos * 13.0) * 0.35;
    let breakup = mix(0.90, 1.08, grain);
    let albedo = pow(max(in.color, vec3<f32>(1e-4)), vec3<f32>(2.2)) * breakup;

    let ndotl = max(dot(n, l), 0.0);
    let hemi = mix(vec3<f32>(0.18, 0.22, 0.34), vec3<f32>(0.68, 0.78, 0.96), n.y * 0.5 + 0.5);
    let key = vec3<f32>(1.0, 0.93, 0.82) * ndotl * 1.15;
    let ao = clamp(in.ao_glow.x, 0.2, 1.0);
    let fresnel = pow(max(1.0 - max(dot(n, v), 0.0), 1e-4), 3.0);
    let rim = u.fog_color.rgb * fresnel * 0.28;
    let emissive = albedo * max(in.ao_glow.y, 0.0) * 1.8;

    let linear = albedo * (hemi * 0.60 * ao + key) + rim + emissive;
    let fog_dist = 1.0 - exp(-pow(max(dist * max(u.sky_params.x, 0.001), 1e-4), 1.4));
    let fog_height = exp(-max(in.world_pos.y - u.sky_params.y, 0.0) * max(u.sky_params.z, 0.01));
    let fog_amt = clamp(fog_dist * mix(0.35, 1.0, fog_height), 0.0, 1.0);
    let fogged = mix(linear, u.fog_color.rgb, fog_amt);

    let mapped = aces_filmic(fogged);
    return vec4<f32>(pow(max(mapped, vec3<f32>(1e-4)), vec3<f32>(1.0 / 2.2)), 1.0);
}
```

## 2. Unlit 2D SDF VFX Particle Pass (`fs_fx`)

Keep stylized particles unlit (never call the scene diffuse lighting helper). Use `shape < 1.5` for multi-lobe cartoon dust puffs, `shape < 2.5` for crisp shockwave rings, and `shape >= 2.5` for 4-point star sparkle glints with hot-to-cool lifetime ramps.

```wgsl
struct FxIn {
    @location(0) local: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) shape: f32,
    @location(3) life_t: f32,
};

fn puff_sdf(p: vec2<f32>) -> f32 {
    let c0 = length(p - vec2<f32>(0.0, 0.05)) - 0.50;
    let c1 = length(p - vec2<f32>(-0.34, -0.10)) - 0.36;
    let c2 = length(p - vec2<f32>(0.34, -0.10)) - 0.36;
    let c3 = length(p - vec2<f32>(-0.18, 0.24)) - 0.30;
    let c4 = length(p - vec2<f32>(0.20, 0.22)) - 0.28;
    return min(min(min(c0, c1), min(c2, c3)), c4);
}

fn star4_mask(p: vec2<f32>) -> f32 {
    let a = abs(p);
    let r = length(p);
    let spike_x = pow(max(1.0 - a.y * 4.2, 1e-4), 2.2) * (1.0 - smoothstep(0.0, 0.98, a.x));
    let spike_y = pow(max(1.0 - a.x * 4.2, 1e-4), 2.2) * (1.0 - smoothstep(0.0, 0.98, a.y));
    let core = 1.0 - smoothstep(0.0, 0.32, r);
    return clamp(max(max(spike_x, spike_y), core * 1.15), 0.0, 1.0);
}

@fragment
fn fs_fx(in: FxIn) -> @location(0) vec4<f32> {
    let t = clamp(in.life_t, 0.0, 1.0);
    let p = in.local;
    let r = length(p);

    var mask = 0.0;
    var hot = 0.0;
    if (in.shape < 1.5) {
        let d = puff_sdf(p);
        mask = 1.0 - smoothstep(-0.08, 0.06, d);
        hot = clamp((1.0 - t) * 0.45 * (0.6 + 0.4 * (p.y * 0.5 + 0.5)), 0.0, 1.0);
    } else if (in.shape < 2.5) {
        let radius = mix(0.35, 0.86, t);
        let half_w = mix(0.11, 0.04, t);
        let band = abs(r - radius);
        mask = 1.0 - smoothstep(half_w * 0.45, half_w, band);
        hot = (1.0 - smoothstep(0.0, half_w * 0.65, band)) * (1.0 - t);
    } else {
        mask = star4_mask(p);
        hot = pow(max(mask, 1e-4), 2.0) * (1.0 - t * 0.5);
    }

    let cool_tail = in.color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.65, 0.72, 0.88), t);
    let rgb = mix(cool_tail, vec3<f32>(1.0, 0.98, 0.92), clamp(hot, 0.0, 1.0));
    let alpha = in.color.a * mask * (1.0 - smoothstep(0.72, 1.0, t));
    if (alpha < 0.01) {
        discard;
    }
    return vec4<f32>(rgb, alpha);
}
```

## 3. Single-Quad 2D SDF Rounded Panel & Border (`fs_ui_panel`)

Draws rounded pills, cards, crisp borders, and soft drop shadows from one quad per element—no overlapping translucent corner seams at any DPI. Pass `params = vec4(radius_px, border_w_px, shadow_blur_px, shadow_alpha)`.

```wgsl
struct UiPanelIn {
    @location(0) local_px: vec2<f32>,
    @location(1) half_size_px: vec2<f32>,
    @location(2) fill_color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) params: vec4<f32>,
};

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_ui_panel(in: UiPanelIn) -> @location(0) vec4<f32> {
    let radius = min(max(in.params.x, 0.0), min(in.half_size_px.x, in.half_size_px.y));
    let border_w = max(in.params.y, 0.0);
    let shadow_blur = max(in.params.z, 0.5);
    let shadow_alpha = clamp(in.params.w, 0.0, 1.0);

    let d = sd_rounded_box(in.local_px, in.half_size_px, radius);
    let aa = max(fwidth(d), 0.75);

    let outer_mask = 1.0 - smoothstep(-aa, aa, d);
    let inner_mask = 1.0 - smoothstep(-aa, aa, d + border_w);
    let border_mask = clamp(outer_mask - inner_mask, 0.0, 1.0);

    let shadow_d = sd_rounded_box(in.local_px - vec2<f32>(0.0, 3.0), in.half_size_px, radius);
    let shadow = (1.0 - smoothstep(0.0, shadow_blur, shadow_d)) * shadow_alpha * (1.0 - outer_mask);

    let panel_rgb = mix(in.border_color.rgb, in.fill_color.rgb, inner_mask);
    let panel_a = max(in.fill_color.a * inner_mask, in.border_color.a * border_mask);
    let out_a = clamp(panel_a + shadow * (1.0 - panel_a), 0.0, 1.0);
    if (out_a < 0.005) {
        discard;
    }
    let out_rgb = (panel_rgb * panel_a) / max(out_a, 1e-4);
    return vec4<f32>(out_rgb, out_a);
}
```

## 4. Stylized Procedural Sky, Sun Disc & Sub-Pixel Stars (`fs_sky`)

Produces a smooth horizon-to-zenith gradient with a crisp sun disc, subtle outer halo (no giant blown-out radial wash), and sharp jittered twinkling stars.

```wgsl
struct SkyUniforms {
    zenith_color: vec4<f32>,
    horizon_color: vec4<f32>,
    sun_dir: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> sky: SkyUniforms;

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: SkyOut;
    out.clip = vec4<f32>(pos[i], 1.0, 1.0);
    out.uv = pos[i] * 0.5 + vec2<f32>(0.5);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn star_layer(uv: vec2<f32>, aspect: f32, grid: f32, time: f32, threshold: f32) -> f32 {
    let scaled = uv * vec2<f32>(grid * aspect, grid);
    let cell = floor(scaled);
    let f = fract(scaled) - vec2<f32>(0.5);
    let h = hash21(cell);
    let jitter = vec2<f32>(hash21(cell + vec2<f32>(7.3, 1.9)), hash21(cell + vec2<f32>(2.1, 9.4))) - vec2<f32>(0.5);
    let d = length(f - jitter * 0.55);
    let pinpoint = 1.0 - smoothstep(0.015, 0.085, d);
    let twinkle = 0.65 + 0.35 * sin(time * 2.4 + h * 43.0);
    return select(0.0, pinpoint * twinkle, h > threshold);
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let time = sky.params.x;
    let aspect = max(sky.params.y, 0.1);
    let star_amount = clamp(sky.params.z, 0.0, 1.0);
    let h = clamp(in.uv.y, 0.0, 1.0);

    var col = mix(sky.horizon_color.rgb, sky.zenith_color.rgb, pow(max(h, 1e-4), 0.62));
    let sun_uv = sky.sun_dir.xy;
    let sd = length((in.uv - sun_uv) * vec2<f32>(aspect, 1.0));
    let sun_disc = 1.0 - smoothstep(0.028, 0.036, sd);
    let sun_halo = pow(max(1.0 - clamp(sd / 0.28, 0.0, 1.0), 1e-4), 3.2) * 0.38;
    let mie = exp(-h * 5.0) * 0.18;
    col += vec3<f32>(1.0, 0.90, 0.70) * (sun_halo + mie);
    col = mix(col, vec3<f32>(1.0, 0.98, 0.92), sun_disc);

    if (star_amount > 0.01) {
        let s0 = star_layer(in.uv, aspect, 42.0, time, 0.988);
        let s1 = star_layer(in.uv, aspect, 84.0, time * 1.3, 0.992) * 0.65;
        let vis = smoothstep(0.08, 0.45, h) * (1.0 - smoothstep(0.0, 0.10, sd));
        col += vec3<f32>(0.90, 0.94, 1.0) * (s0 + s1) * vis * star_amount;
    }

    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
```

## 5. Safe Inline Rust Procedural Geometry Rules

Use inline `MeshBuilder` only for simple primitives or when `CONSTITUTION.md` forbids external `.glb` files. Enforce these checks:

- **Crease normals:** Split sharp edges exceeding `35–45 deg` while averaging smooth normals across curved surfaces (spheres, cylinders, canopies, clouds) so specular highlights do not facet or pillow.
- **Real architectural depth:** Recess window and door openings into real jambs, lintels, and projecting sills. Avoid stacking coplanar decal quads `0.002` units in front of walls.
- **Non-overlapping bevels:** Clamp bevel width `b <= 0.35 * min(hx, hy, hz)` and derive corner rings from shared edge offsets so beveled boxes never emit overlapping or notched strips.
- **Geometry-health unit test:** Assert every generated mesh has finite positions, unit-length normals, zero degenerate zero-area triangles, consistent outward winding (`dot(cross(p1 - p0, p2 - p0), n) >= 0`), and grounded `min_y` bounds matching placement expectations.
