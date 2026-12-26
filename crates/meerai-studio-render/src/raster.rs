use serde::{Deserialize, Serialize};

use crate::gltf_mesh::RenderError;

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

pub fn encode_rgba8_png(width: u32, height: u32, rgba8: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        let start = y * row_bytes;
        let end = (start + row_bytes).min(rgba8.len());
        raw.extend_from_slice(&rgba8[start..end]);
    }
    let idat = zlib_stored(&raw);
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

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    out.push(0x78);
    out.push(0x01);
    let mut offset = 0usize;
    while offset < data.len() {
        let len = (data.len() - offset).min(65535);
        let is_last = offset + len == data.len();
        out.push(if is_last { 0x01 } else { 0x00 });
        let l16 = len as u16;
        out.extend_from_slice(&l16.to_le_bytes());
        out.extend_from_slice(&(!l16).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
    }
    if data.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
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
}
