use serde::{Deserialize, Serialize};

use crate::gltf_mesh::{MeshGeometry, RenderError};

const MAX_TURNTABLE_TOTAL_BYTES: usize = 16 * 1024 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraOrbit {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
}

impl Default for CameraOrbit {
    fn default() -> Self {
        Self {
            yaw_deg: 35.0,
            pitch_deg: 18.0,
            distance: 4.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3dNode {
    pub id: String,
    pub center: [f32; 3],
    pub radius: f32,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3dSpec {
    pub id: String,
    #[serde(default = "default_bg")]
    pub background: [u8; 3],
    #[serde(default)]
    pub colorway: String,
    #[serde(default)]
    pub nodes: Vec<Scene3dNode>,
}

fn default_bg() -> [u8; 3] {
    [16, 20, 28]
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene3dFrame {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaycastPickResult {
    pub node_id: Option<String>,
    pub screen_x: u32,
    pub screen_y: u32,
}

pub fn render_scene3d_rgba8(
    spec: &Scene3dSpec,
    camera: CameraOrbit,
    width: u32,
    height: u32,
) -> Scene3dFrame {
    let w = width.clamp(8, 1024);
    let h = height.clamp(8, 1024);
    let mut rgba8 = vec![0u8; (w * h * 4) as usize];
    for p in rgba8.as_chunks_mut::<4>().0 {
        p[0] = spec.background[0];
        p[1] = spec.background[1];
        p[2] = spec.background[2];
        p[3] = 255;
    }
    let yaw = camera.yaw_deg.to_radians();
    let cos_y = yaw.cos();
    let sin_y = yaw.sin();
    let scale = (w.min(h) as f32) * 0.6 / camera.distance.max(0.5);

    for node in &spec.nodes {
        let rx = node.center[0] * cos_y - node.center[2] * sin_y;
        let ry = node.center[1];
        let sx = (w as f32 * 0.5) + rx * scale;
        let sy = (h as f32 * 0.5) - ry * scale;
        let rad = (node.radius * scale).max(2.0);
        let x0 = (sx - rad).floor().max(0.0) as u32;
        let x1 = (sx + rad).ceil().min((w - 1) as f32) as u32;
        let y0 = (sy - rad).floor().max(0.0) as u32;
        let y1 = (sy + rad).ceil().min((h - 1) as f32) as u32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - sx;
                let dy = y as f32 - sy;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq <= rad * rad {
                    let nz = (1.0 - (dist_sq / (rad * rad))).sqrt();
                    let shade = (0.35 + 0.65 * nz).clamp(0.0, 1.0);
                    let idx = ((y * w + x) * 4) as usize;
                    rgba8[idx] = (node.color[0] as f32 * shade).round() as u8;
                    rgba8[idx + 1] = (node.color[1] as f32 * shade).round() as u8;
                    rgba8[idx + 2] = (node.color[2] as f32 * shade).round() as u8;
                    rgba8[idx + 3] = 255;
                }
            }
        }
    }
    Scene3dFrame {
        width: w,
        height: h,
        rgba8,
    }
}

pub fn pick_scene3d_node(
    spec: &Scene3dSpec,
    camera: CameraOrbit,
    width: u32,
    height: u32,
    screen_x: u32,
    screen_y: u32,
) -> RaycastPickResult {
    let yaw = camera.yaw_deg.to_radians();
    let cos_y = yaw.cos();
    let sin_y = yaw.sin();
    let scale = (width.min(height) as f32) * 0.6 / camera.distance.max(0.5);
    let mut hit = None;
    for node in &spec.nodes {
        let rx = node.center[0] * cos_y - node.center[2] * sin_y;
        let ry = node.center[1];
        let sx = (width as f32 * 0.5) + rx * scale;
        let sy = (height as f32 * 0.5) - ry * scale;
        let rad = (node.radius * scale).max(2.0);
        let dx = screen_x as f32 - sx;
        let dy = screen_y as f32 - sy;
        if dx * dx + dy * dy <= rad * rad {
            hit = Some(node.id.clone());
        }
    }
    RaycastPickResult {
        node_id: hit,
        screen_x,
        screen_y,
    }
}

pub fn render_6_angle_turntable_pngs(
    spec: &Scene3dSpec,
    width: u32,
    height: u32,
) -> Result<Vec<(f32, Vec<u8>)>, RenderError> {
    let angles = [0.0f32, 60.0, 120.0, 180.0, 240.0, 300.0];
    let mut out = Vec::with_capacity(6);
    let mut total_bytes = 0usize;
    for yaw_deg in angles {
        let frame = render_scene3d_rgba8(
            spec,
            CameraOrbit {
                yaw_deg,
                pitch_deg: 18.0,
                distance: 4.0,
            },
            width,
            height,
        );
        let png = encode_rgba8_png(frame.width, frame.height, &frame.rgba8);
        total_bytes = total_bytes.saturating_add(png.len());
        if total_bytes > MAX_TURNTABLE_TOTAL_BYTES {
            return Err(RenderError::LimitExceeded(
                "turntable batch exceeds 16 MiB cap".to_string(),
            ));
        }
        out.push((yaw_deg, png));
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderPassMode {
    #[default]
    Beauty,
    Clay,
    Wireframe,
    Normal,
    Depth,
}

impl RenderPassMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "beauty" | "shaded" | "pbr" => Some(Self::Beauty),
            "clay" | "silhouette" => Some(Self::Clay),
            "wireframe" | "wire" => Some(Self::Wireframe),
            "normal" | "normals" => Some(Self::Normal),
            "depth" | "z" => Some(Self::Depth),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Beauty => "beauty",
            Self::Clay => "clay",
            Self::Wireframe => "wireframe",
            Self::Normal => "normal",
            Self::Depth => "depth",
        }
    }
}

pub fn render_mesh_6_angle_turntable_pngs(
    geom: &MeshGeometry,
    background: [u8; 3],
    colorway: &str,
    width: u32,
    height: u32,
) -> Result<Vec<(f32, Vec<u8>)>, RenderError> {
    render_mesh_6_angle_turntable_pngs_with_mode(
        geom,
        RenderPassMode::Beauty,
        background,
        colorway,
        width,
        height,
    )
}

pub fn render_mesh_6_angle_turntable_pngs_with_mode(
    geom: &MeshGeometry,
    mode: RenderPassMode,
    background: [u8; 3],
    colorway: &str,
    width: u32,
    height: u32,
) -> Result<Vec<(f32, Vec<u8>)>, RenderError> {
    let base_color = colorway_rgb(colorway);
    let angles = [0.0f32, 60.0, 120.0, 180.0, 240.0, 300.0];
    let mut out = Vec::with_capacity(6);
    let mut total_bytes = 0usize;
    for yaw_deg in angles {
        let frame = render_mesh3d_rgba8_with_mode(
            geom,
            CameraOrbit {
                yaw_deg,
                pitch_deg: 18.0,
                distance: 3.6,
            },
            background,
            base_color,
            mode,
            width,
            height,
        );
        let png = encode_rgba8_png(frame.width, frame.height, &frame.rgba8);
        total_bytes = total_bytes.saturating_add(png.len());
        if total_bytes > MAX_TURNTABLE_TOTAL_BYTES {
            return Err(RenderError::LimitExceeded(
                "turntable batch exceeds 16 MiB cap".to_string(),
            ));
        }
        out.push((yaw_deg, png));
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderColorway {
    #[default]
    Slate,
    Obsidian,
    Amber,
    Emerald,
    Cobalt,
}

impl RenderColorway {
    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "obsidian" => Self::Obsidian,
            "amber" => Self::Amber,
            "emerald" => Self::Emerald,
            "cobalt" => Self::Cobalt,
            _ => Self::Slate,
        }
    }

    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::Obsidian => [72, 78, 92],
            Self::Amber => [226, 162, 72],
            Self::Emerald => [68, 196, 134],
            Self::Cobalt => [82, 146, 255],
            Self::Slate => [186, 198, 218],
        }
    }
}

fn colorway_rgb(colorway: &str) -> [u8; 3] {
    RenderColorway::parse_lossy(colorway).rgb()
}

pub fn render_mesh3d_rgba8(
    geom: &MeshGeometry,
    camera: CameraOrbit,
    background: [u8; 3],
    base_color: [u8; 3],
    width: u32,
    height: u32,
) -> Scene3dFrame {
    render_mesh3d_rgba8_with_mode(
        geom,
        camera,
        background,
        base_color,
        RenderPassMode::Beauty,
        width,
        height,
    )
}

pub fn render_mesh3d_rgba8_with_mode(
    geom: &MeshGeometry,
    camera: CameraOrbit,
    background: [u8; 3],
    base_color: [u8; 3],
    mode: RenderPassMode,
    width: u32,
    height: u32,
) -> Scene3dFrame {
    let w = width.clamp(8, 1024);
    let h = height.clamp(8, 1024);
    let mut rgba8 = vec![0u8; (w * h * 4) as usize];
    for p in rgba8.as_chunks_mut::<4>().0 {
        p[0] = background[0];
        p[1] = background[1];
        p[2] = background[2];
        p[3] = 255;
    }
    let mut zbuf = vec![f32::INFINITY; (w * h) as usize];

    let yaw = camera.yaw_deg.to_radians();
    let pitch = camera.pitch_deg.clamp(-85.0, 85.0).to_radians();
    let dist = camera.distance.max(1.2);
    let eye = [
        pitch.cos() * yaw.sin() * dist,
        pitch.sin() * dist,
        pitch.cos() * yaw.cos() * dist,
    ];
    let fwd = norm3([-eye[0], -eye[1], -eye[2]]);
    let right = norm3(cross3(fwd, [0.0, 1.0, 0.0]));
    let up = cross3(right, fwd);
    let fov_scale = 1.0 / (std::f32::consts::FRAC_PI_8).tan();
    let aspect = w as f32 / h as f32;
    let key_l = norm3([0.55, 0.85, 0.65]);
    let rim_l = norm3([-0.7, 0.35, -0.6]);
    let base_lin = [
        (base_color[0] as f32 / 255.0).powf(2.2),
        (base_color[1] as f32 / 255.0).powf(2.2),
        (base_color[2] as f32 / 255.0).powf(2.2),
    ];

    let project = |p: [f32; 3]| -> Option<(f32, f32, f32)> {
        let rel = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
        let cx = dot3(rel, right);
        let cy = dot3(rel, up);
        let cz = dot3(rel, fwd);
        if cz <= 0.1 {
            return None;
        }
        let ndc_x = (cx * fov_scale / aspect) / cz;
        let ndc_y = (cy * fov_scale) / cz;
        let sx = (ndc_x * 0.5 + 0.5) * w as f32;
        let sy = (0.5 - ndc_y * 0.5) * h as f32;
        Some((sx, sy, cz))
    };

    if matches!(
        mode,
        RenderPassMode::Beauty | RenderPassMode::Clay | RenderPassMode::Wireframe
    ) {
        let floor_y = geom.bounds_min[1];
        for i in -3..=3 {
            let t = i as f32 * 0.5;
            let color = if i == 0 { [58, 72, 92] } else { [34, 42, 56] };
            draw_line_3d(
                &mut rgba8,
                &zbuf,
                w,
                h,
                &project,
                [t, floor_y, -1.5],
                [t, floor_y, 1.5],
                color,
            );
            draw_line_3d(
                &mut rgba8,
                &zbuf,
                w,
                h,
                &project,
                [-1.5, floor_y, t],
                [1.5, floor_y, t],
                color,
            );
        }
    }

    let z_near = (dist - 1.8).max(0.2);
    let z_far = dist + 1.8;
    let z_span = (z_far - z_near).max(0.5);

    for tri in &geom.triangles {
        let (Some(p0), Some(p1), Some(p2)) =
            (project(tri.v[0]), project(tri.v[1]), project(tri.v[2]))
        else {
            continue;
        };
        let area = edge_fn(p0.0, p0.1, p1.0, p1.1, p2.0, p2.1);
        if area.abs() < 1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;
        let min_x = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as u32;
        let max_x = p0.0.max(p1.0).max(p2.0).ceil().min((w - 1) as f32) as u32;
        let min_y = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as u32;
        let max_y = p0.1.max(p1.1).max(p2.1).ceil().min((h - 1) as f32) as u32;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let w0 = edge_fn(p1.0, p1.1, p2.0, p2.1, px, py) * inv_area;
                let w1 = edge_fn(p2.0, p2.1, p0.0, p0.1, px, py) * inv_area;
                let w2 = edge_fn(p0.0, p0.1, p1.0, p1.1, px, py) * inv_area;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let depth = w0 * p0.2 + w1 * p1.2 + w2 * p2.2;
                let zi = (y * w + x) as usize;
                if depth >= zbuf[zi] {
                    continue;
                }
                zbuf[zi] = depth;
                let idx = zi * 4;
                match mode {
                    RenderPassMode::Wireframe => {
                        let min_w = w0.min(w1).min(w2);
                        if min_w < 0.045 {
                            rgba8[idx] = 176;
                            rgba8[idx + 1] = 238;
                            rgba8[idx + 2] = 255;
                        } else {
                            rgba8[idx] = 24;
                            rgba8[idx + 1] = 32;
                            rgba8[idx + 2] = 44;
                        }
                    }
                    RenderPassMode::Normal => {
                        let n = norm3([
                            w0 * tri.n[0][0] + w1 * tri.n[1][0] + w2 * tri.n[2][0],
                            w0 * tri.n[0][1] + w1 * tri.n[1][1] + w2 * tri.n[2][1],
                            w0 * tri.n[0][2] + w1 * tri.n[1][2] + w2 * tri.n[2][2],
                        ]);
                        rgba8[idx] = ((n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                        rgba8[idx + 1] = ((n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                        rgba8[idx + 2] = ((n[2] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                    RenderPassMode::Depth => {
                        let v = (1.0 - ((depth - z_near) / z_span).clamp(0.0, 1.0)).powf(0.9);
                        let g = (v * 255.0).round() as u8;
                        rgba8[idx] = g;
                        rgba8[idx + 1] = g;
                        rgba8[idx + 2] = g;
                    }
                    RenderPassMode::Beauty | RenderPassMode::Clay => {
                        let mut n = norm3([
                            w0 * tri.n[0][0] + w1 * tri.n[1][0] + w2 * tri.n[2][0],
                            w0 * tri.n[0][1] + w1 * tri.n[1][1] + w2 * tri.n[2][1],
                            w0 * tri.n[0][2] + w1 * tri.n[1][2] + w2 * tri.n[2][2],
                        ]);
                        let wp = [
                            w0 * tri.v[0][0] + w1 * tri.v[1][0] + w2 * tri.v[2][0],
                            w0 * tri.v[0][1] + w1 * tri.v[1][1] + w2 * tri.v[2][1],
                            w0 * tri.v[0][2] + w1 * tri.v[1][2] + w2 * tri.v[2][2],
                        ];
                        let view_d = norm3([eye[0] - wp[0], eye[1] - wp[1], eye[2] - wp[2]]);
                        if dot3(n, view_d) < 0.0 {
                            n = [-n[0], -n[1], -n[2]];
                        }
                        let (albedo_lin, metallic, roughness) =
                            if mode == RenderPassMode::Beauty && geom.has_material_colors {
                                let sr = w0 * tri.color[0][0] as f32
                                    + w1 * tri.color[1][0] as f32
                                    + w2 * tri.color[2][0] as f32;
                                let sg = w0 * tri.color[0][1] as f32
                                    + w1 * tri.color[1][1] as f32
                                    + w2 * tri.color[2][1] as f32;
                                let sb = w0 * tri.color[0][2] as f32
                                    + w1 * tri.color[1][2] as f32
                                    + w2 * tri.color[2][2] as f32;
                                (
                                    [
                                        (sr / 255.0).clamp(0.0, 1.0).powf(2.2),
                                        (sg / 255.0).clamp(0.0, 1.0).powf(2.2),
                                        (sb / 255.0).clamp(0.0, 1.0).powf(2.2),
                                    ],
                                    tri.metallic.clamp(0.0, 1.0),
                                    tri.roughness.clamp(0.05, 1.0),
                                )
                            } else {
                                (base_lin, 0.12, 0.55)
                            };
                        let diff = dot3(n, key_l).max(0.0);
                        let hemi = 0.5 + 0.5 * n[1];
                        let ndotv = dot3(n, view_d).max(0.0);
                        let rim = (1.0 - ndotv).powf(3.0) * (dot3(n, rim_l) + 0.45).max(0.0);
                        let half_v = norm3([
                            key_l[0] + view_d[0],
                            key_l[1] + view_d[1],
                            key_l[2] + view_d[2],
                        ]);
                        let spec_pow = (2.0 / (roughness * roughness).max(0.01)).clamp(4.0, 128.0);
                        let spec_strength = (1.0 - roughness * 0.7) * (0.25 + 0.55 * metallic);
                        let spec = dot3(n, half_v).max(0.0).powf(spec_pow) * spec_strength;
                        let diff_scale = 1.0 - 0.55 * metallic;
                        for c in 0..3 {
                            let spec_tint = if metallic > 0.3 {
                                albedo_lin[c] * metallic + (1.0 - metallic)
                            } else {
                                1.0
                            };
                            let lin = albedo_lin[c]
                                * (0.18 + 0.22 * hemi + 0.78 * diff * diff_scale)
                                + spec * spec_tint
                                + rim * if c == 2 { 0.42 } else { 0.24 };
                            let mapped = lin / (lin + 1.0);
                            let srgb = mapped.clamp(0.0, 1.0).powf(1.0 / 2.2);
                            rgba8[idx + c] = (srgb * 255.0).round() as u8;
                        }
                    }
                }
                rgba8[idx + 3] = 255;
            }
        }
    }

    Scene3dFrame {
        width: w,
        height: h,
        rgba8,
    }
}

pub fn render_mesh_contact_sheet_png(
    geom: &MeshGeometry,
    mode: RenderPassMode,
    background: [u8; 3],
    colorway: &str,
    cell_w: u32,
    cell_h: u32,
    header_label: Option<&str>,
) -> Result<Vec<u8>, RenderError> {
    let cw = cell_w.clamp(96, 384);
    let ch = cell_h.clamp(96, 384);
    let views: [(&str, CameraOrbit); 6] = [
        (
            "FRONT 0",
            CameraOrbit {
                yaw_deg: 0.0,
                pitch_deg: 10.0,
                distance: 3.6,
            },
        ),
        (
            "RIGHT 90",
            CameraOrbit {
                yaw_deg: 90.0,
                pitch_deg: 10.0,
                distance: 3.6,
            },
        ),
        (
            "BACK 180",
            CameraOrbit {
                yaw_deg: 180.0,
                pitch_deg: 10.0,
                distance: 3.6,
            },
        ),
        (
            "LEFT 270",
            CameraOrbit {
                yaw_deg: 270.0,
                pitch_deg: 10.0,
                distance: 3.6,
            },
        ),
        (
            "ISO 35",
            CameraOrbit {
                yaw_deg: 35.0,
                pitch_deg: 24.0,
                distance: 3.8,
            },
        ),
        (
            "TOP 78",
            CameraOrbit {
                yaw_deg: 0.0,
                pitch_deg: 78.0,
                distance: 3.8,
            },
        ),
    ];
    let base_color = colorway_rgb(colorway);
    let gap = 4u32;
    let label_h = 16u32;
    let banner_h = 20u32;
    let cols = 3u32;
    let rows = 2u32;
    let out_w = cols * cw + (cols + 1) * gap;
    let out_h = banner_h + rows * (ch + label_h) + (rows + 1) * gap;
    let mut out = vec![0u8; (out_w * out_h * 4) as usize];
    fill_rect(
        &mut out,
        out_w,
        out_h,
        0,
        0,
        out_w,
        out_h,
        [14, 18, 26, 255],
    );
    let title = header_label.map(ToOwned::to_owned).unwrap_or_else(|| {
        format!(
            "3D CONTACT SHEET  MODE: {}",
            mode.as_str().to_ascii_uppercase()
        )
    });
    draw_text(&mut out, out_w, out_h, gap + 2, 6, &title, [230, 238, 252]);

    for (idx, (label, cam)) in views.iter().enumerate() {
        let mut frame =
            render_mesh3d_rgba8_with_mode(geom, *cam, background, base_color, mode, cw, ch);
        if idx == 4 {
            draw_text(
                &mut frame.rgba8,
                cw,
                ch,
                6,
                ch.saturating_sub(12),
                "X-R Y-U Z-F",
                [180, 212, 255],
            );
        }
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let x0 = gap + col * (cw + gap);
        let y0 = banner_h + gap + row * (ch + label_h + gap);
        fill_rect(
            &mut out,
            out_w,
            out_h,
            x0,
            y0,
            cw,
            label_h,
            [28, 34, 48, 255],
        );
        draw_text(
            &mut out,
            out_w,
            out_h,
            x0 + 4,
            y0 + 4,
            label,
            [220, 234, 255],
        );
        blit(
            &mut out,
            out_w,
            out_h,
            x0,
            y0 + label_h,
            cw,
            ch,
            &frame.rgba8,
        );
    }
    Ok(encode_rgba8_png(out_w, out_h, &out))
}

pub fn render_scene3d_contact_sheet_png(
    spec: &Scene3dSpec,
    cell_w: u32,
    cell_h: u32,
) -> Result<Vec<u8>, RenderError> {
    let cw = cell_w.clamp(96, 384);
    let ch = cell_h.clamp(96, 384);
    let angles: [(&str, f32, f32); 6] = [
        ("FRONT 0", 0.0, 14.0),
        ("RIGHT 90", 90.0, 14.0),
        ("BACK 180", 180.0, 14.0),
        ("LEFT 270", 270.0, 14.0),
        ("ISO 35", 35.0, 22.0),
        ("HIGH 300", 300.0, 32.0),
    ];
    let gap = 4u32;
    let label_h = 16u32;
    let banner_h = 20u32;
    let out_w = 3 * cw + 4 * gap;
    let out_h = banner_h + 2 * (ch + label_h) + 3 * gap;
    let mut out = vec![0u8; (out_w * out_h * 4) as usize];
    fill_rect(
        &mut out,
        out_w,
        out_h,
        0,
        0,
        out_w,
        out_h,
        [14, 18, 26, 255],
    );
    draw_text(
        &mut out,
        out_w,
        out_h,
        gap + 2,
        6,
        &format!("SCENE: {}  NODES: {}", spec.id, spec.nodes.len()),
        [230, 238, 252],
    );

    for (idx, (label, yaw_deg, pitch_deg)) in angles.iter().enumerate() {
        let cam = CameraOrbit {
            yaw_deg: *yaw_deg,
            pitch_deg: *pitch_deg,
            distance: 4.0,
        };
        let mut frame = render_scene3d_rgba8(spec, cam, cw, ch);
        let yaw = cam.yaw_deg.to_radians();
        let scale = (cw.min(ch) as f32) * 0.6 / cam.distance.max(0.5);
        for (n_idx, node) in spec.nodes.iter().take(9).enumerate() {
            let rx = node.center[0] * yaw.cos() - node.center[2] * yaw.sin();
            let ry = node.center[1];
            let sx = ((cw as f32 * 0.5) + rx * scale)
                .round()
                .clamp(4.0, (cw - 12) as f32) as u32;
            let sy = ((ch as f32 * 0.5) - ry * scale)
                .round()
                .clamp(4.0, (ch - 12) as f32) as u32;
            fill_rect(&mut frame.rgba8, cw, ch, sx, sy, 9, 10, [16, 20, 28, 255]);
            draw_text(
                &mut frame.rgba8,
                cw,
                ch,
                sx + 2,
                sy + 1,
                &(n_idx + 1).to_string(),
                [255, 224, 128],
            );
        }
        let col = (idx as u32) % 3;
        let row = (idx as u32) / 3;
        let x0 = gap + col * (cw + gap);
        let y0 = banner_h + gap + row * (ch + label_h + gap);
        fill_rect(
            &mut out,
            out_w,
            out_h,
            x0,
            y0,
            cw,
            label_h,
            [28, 34, 48, 255],
        );
        draw_text(
            &mut out,
            out_w,
            out_h,
            x0 + 4,
            y0 + 4,
            label,
            [220, 234, 255],
        );
        blit(
            &mut out,
            out_w,
            out_h,
            x0,
            y0 + label_h,
            cw,
            ch,
            &frame.rgba8,
        );
    }
    Ok(encode_rgba8_png(out_w, out_h, &out))
}

#[allow(clippy::too_many_arguments)]
fn draw_line_3d<F>(
    rgba8: &mut [u8],
    zbuf: &[f32],
    w: u32,
    h: u32,
    project: &F,
    a: [f32; 3],
    b: [f32; 3],
    color: [u8; 3],
) where
    F: Fn([f32; 3]) -> Option<(f32, f32, f32)>,
{
    let (Some(p0), Some(p1)) = (project(a), project(b)) else {
        return;
    };
    let steps = (p1.0 - p0.0)
        .abs()
        .max((p1.1 - p0.1).abs())
        .ceil()
        .clamp(1.0, 1024.0) as i32;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let x = (p0.0 + (p1.0 - p0.0) * t).round() as i32;
        let y = (p0.1 + (p1.1 - p0.1) * t).round() as i32;
        let z = p0.2 + (p1.2 - p0.2) * t;
        if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
            let zi = (y as u32 * w + x as u32) as usize;
            if z < zbuf[zi] {
                let idx = zi * 4;
                rgba8[idx] = color[0];
                rgba8[idx + 1] = color[1];
                rgba8[idx + 2] = color[2];
                rgba8[idx + 3] = 255;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(buf: &mut [u8], bw: u32, bh: u32, x: u32, y: u32, w: u32, h: u32, color: [u8; 4]) {
    let x1 = x.saturating_add(w).min(bw);
    let y1 = y.saturating_add(h).min(bh);
    for py in y..y1 {
        for px in x..x1 {
            let i = ((py * bw + px) * 4) as usize;
            if i + 3 < buf.len() {
                buf[i] = color[0];
                buf[i + 1] = color[1];
                buf[i + 2] = color[2];
                buf[i + 3] = color[3];
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit(dst: &mut [u8], dw: u32, dh: u32, dx: u32, dy: u32, sw: u32, sh: u32, src: &[u8]) {
    let max_x = sw.min(dw.saturating_sub(dx));
    let max_y = sh.min(dh.saturating_sub(dy));
    for y in 0..max_y {
        let srow = (y * sw * 4) as usize;
        let drow = (((dy + y) * dw + dx) * 4) as usize;
        let len = (max_x * 4) as usize;
        if srow + len <= src.len() && drow + len <= dst.len() {
            dst[drow..drow + len].copy_from_slice(&src[srow..srow + len]);
        }
    }
}

fn draw_text(buf: &mut [u8], bw: u32, bh: u32, x: u32, y: u32, text: &str, rgb: [u8; 3]) {
    let mut cx = x;
    for ch in text.chars() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col_idx in 0..5u32 {
                if (bits & (1 << (4 - col_idx))) != 0 {
                    fill_rect(
                        buf,
                        bw,
                        bh,
                        cx + col_idx,
                        y + row_idx as u32,
                        1,
                        1,
                        [rgb[0], rgb[1], rgb[2], 255],
                    );
                }
            }
        }
        cx = cx.saturating_add(6);
        if cx >= bw {
            break;
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        _ => [0x00; 7],
    }
}

fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = dot3(a, a).sqrt();
    if l > 1e-6 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

pub fn encode_rgba8_png(width: u32, height: u32, rgba8: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        let start = y * row_bytes;
        let end = (start + row_bytes).min(rgba8.len());
        raw.extend_from_slice(&rgba8[start..end]);
    }
    let idat = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    let mut out = Vec::with_capacity(64 + idat.len());
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8);
    ihdr.push(6);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &idat);
    write_chunk(&mut out, b"IEND", &[]);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc_input);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gltf_mesh::{inspect_gaussian_splat, inspect_glb, inspect_obj};

    #[test]
    fn inspects_glb_obj_splat_picks_node_and_renders_6_turntable_pngs() {
        let json = br#"{"asset":{"version":"2.0"},"nodes":[{}],"meshes":[{}],"extensionsUsed":["KHR_gaussian_splatting"]}"#;
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(20u32 + json.len() as u32).to_le_bytes());
        glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(json);
        let summary = inspect_glb(&glb).unwrap();
        assert_eq!(summary.node_count, 1);
        assert!(summary.has_gaussian_splatting);

        let obj = inspect_obj("o Hero\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        assert_eq!(obj.node_count, 1);

        let mut spz = vec![0u8; 16];
        spz[8..12].copy_from_slice(&500u32.to_le_bytes());
        assert_eq!(
            inspect_gaussian_splat("spz", &spz).unwrap().splat_count,
            500
        );

        let spec = Scene3dSpec {
            id: "hero".to_string(),
            background: [12, 16, 24],
            colorway: "cobalt".to_string(),
            nodes: vec![Scene3dNode {
                id: "body".to_string(),
                center: [0.0, 0.0, 0.0],
                radius: 1.0,
                color: [64, 128, 255],
            }],
        };
        let pick = pick_scene3d_node(&spec, CameraOrbit::default(), 64, 64, 32, 32);
        assert_eq!(pick.node_id.as_deref(), Some("body"));

        let turntable = render_6_angle_turntable_pngs(&spec, 32, 32).unwrap();
        assert_eq!(turntable.len(), 6);
        for (_, png) in turntable {
            assert_eq!(&png[..8], &PNG_SIGNATURE);
        }
    }

    #[test]
    fn extracts_obj_and_glb_geometry_and_rasterizes_mesh_turntable() {
        let obj_src = "\
v -1 -1 -1\nv 1 -1 -1\nv 1 1 -1\nv -1 1 -1\n\
v -1 -1 1\nv 1 -1 1\nv 1 1 1\nv -1 1 1\n\
f 1 2 3 4\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";
        let geom = crate::gltf_mesh::extract_obj_geometry(obj_src).unwrap();
        assert_eq!(geom.triangles.len(), 12);
        let frame = render_mesh3d_rgba8(
            &geom,
            CameraOrbit::default(),
            [12, 16, 24],
            [82, 146, 255],
            64,
            64,
        );
        let shaded_pixels = frame
            .rgba8
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] != 12 || p[1] != 16 || p[2] != 24)
            .count();
        assert!(
            shaded_pixels > 50,
            "expected visible mesh pixels, got {shaded_pixels}"
        );

        let turntable =
            render_mesh_6_angle_turntable_pngs(&geom, [12, 16, 24], "amber", 48, 48).unwrap();
        assert_eq!(turntable.len(), 6);
        for (_, png) in turntable {
            assert_eq!(&png[..8], &PNG_SIGNATURE);
        }

        let mut bin = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let json = serde_json::json!({
            "asset": { "version": "2.0" },
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": bin.len() }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }]
        })
        .to_string();
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        let glb_geom = crate::gltf_mesh::extract_glb_geometry(&glb).unwrap();
        assert_eq!(glb_geom.triangles.len(), 1);

        let health = crate::gltf_mesh::analyze_obj_geometry_health(obj_src).unwrap();
        assert!(health.pass);
        assert!(health.is_watertight);
        assert_eq!(health.dimensions, [2.0, 2.0, 2.0]);
        for mode in [
            RenderPassMode::Beauty,
            RenderPassMode::Clay,
            RenderPassMode::Wireframe,
            RenderPassMode::Normal,
            RenderPassMode::Depth,
        ] {
            let sheet =
                render_mesh_contact_sheet_png(&geom, mode, [12, 16, 24], "cobalt", 96, 96, None)
                    .unwrap();
            assert_eq!(&sheet[..8], &PNG_SIGNATURE);
        }

        let mut red_mesh = crate::glb_writer::ProceduralMesh::new().with_material(
            crate::glb_writer::PbrMaterialSpec {
                base_color: [0.95, 0.12, 0.12, 1.0],
                metallic: 0.05,
                roughness: 0.75,
            },
        );
        red_mesh.add_box([0.0, 0.0, 0.0], [0.8, 0.8, 0.8]);
        let red_glb = red_mesh.to_glb_bytes("red_box").unwrap();
        let red_geom = crate::gltf_mesh::extract_glb_geometry(&red_glb).unwrap();
        assert!(red_geom.has_material_colors);
        let beauty = render_mesh3d_rgba8_with_mode(
            &red_geom,
            CameraOrbit::default(),
            [12, 16, 24],
            [82, 146, 255],
            RenderPassMode::Beauty,
            64,
            64,
        );
        let clay = render_mesh3d_rgba8_with_mode(
            &red_geom,
            CameraOrbit::default(),
            [12, 16, 24],
            [82, 146, 255],
            RenderPassMode::Clay,
            64,
            64,
        );
        let red_px = beauty
            .rgba8
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > p[1].saturating_add(60))
            .count();
        let clay_red_px = clay
            .rgba8
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > p[1].saturating_add(60))
            .count();
        assert!(red_px > 100, "expected red PBR pixels, got {red_px}");
        assert_eq!(clay_red_px, 0);
    }
}
