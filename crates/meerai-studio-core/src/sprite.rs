use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, MAX_TEXTURE_PX, parse_jsonc};

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PngInfo {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_type: u8,
}

pub fn inspect_png_header(bytes: &[u8]) -> Result<PngInfo, KernelError> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return Err(KernelError::Validation("invalid PNG signature".to_string()));
    }
    if &bytes[12..16] != b"IHDR" {
        return Err(KernelError::Validation(
            "missing PNG IHDR chunk".to_string(),
        ));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return Err(KernelError::Validation(
            "PNG dimensions must be positive".to_string(),
        ));
    }
    if width > MAX_TEXTURE_PX || height > MAX_TEXTURE_PX {
        return Err(KernelError::Validation(format!(
            "PNG dimensions {width}x{height} exceed MAX_TEXTURE_PX ({MAX_TEXTURE_PX})"
        )));
    }
    let bit_depth = bytes[24];
    let color_type = bytes[25];
    Ok(PngInfo {
        width,
        height,
        bit_depth,
        color_type,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteSliceRect {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub fn slice_uniform_grid(
    sheet_w: u32,
    sheet_h: u32,
    cell_w: u32,
    cell_h: u32,
    margin: u32,
    spacing: u32,
) -> Result<Vec<SpriteSliceRect>, KernelError> {
    if cell_w == 0 || cell_h == 0 {
        return Err(KernelError::Validation(
            "cell_w and cell_h must be positive".to_string(),
        ));
    }
    if sheet_w > MAX_TEXTURE_PX || sheet_h > MAX_TEXTURE_PX {
        return Err(KernelError::Validation(format!(
            "spritesheet {sheet_w}x{sheet_h} exceeds MAX_TEXTURE_PX ({MAX_TEXTURE_PX})"
        )));
    }
    let mut rects = Vec::new();
    let mut y = margin;
    let mut row = 0u32;
    while y.saturating_add(cell_h) <= sheet_h.saturating_sub(margin) {
        let mut x = margin;
        let mut col = 0u32;
        while x.saturating_add(cell_w) <= sheet_w.saturating_sub(margin) {
            rects.push(SpriteSliceRect {
                id: format!("r{row}_c{col}"),
                x,
                y,
                width: cell_w,
                height: cell_h,
            });
            x = x.saturating_add(cell_w).saturating_add(spacing);
            col += 1;
        }
        y = y.saturating_add(cell_h).saturating_add(spacing);
        row += 1;
    }
    Ok(rects)
}

pub fn slice_alpha_islands(width: u32, height: u32, alpha_mask: &[u8]) -> Vec<SpriteSliceRect> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || alpha_mask.len() < w.saturating_mul(h) {
        return Vec::new();
    }
    let mut visited = vec![false; w * h];
    let mut out = Vec::new();
    let mut idx = 0usize;
    for y in 0..h {
        for x in 0..w {
            let pos = y * w + x;
            if visited[pos] || alpha_mask[pos] == 0 {
                continue;
            }
            visited[pos] = true;
            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;
            let mut q = VecDeque::new();
            q.push_back((x, y));
            while let Some((cx, cy)) = q.pop_front() {
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w && ny < h {
                        let np = ny * w + nx;
                        if !visited[np] && alpha_mask[np] != 0 {
                            visited[np] = true;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            out.push(SpriteSliceRect {
                id: format!("island_{idx}"),
                x: min_x as u32,
                y: min_y as u32,
                width: (max_x - min_x + 1) as u32,
                height: (max_y - min_y + 1) as u32,
            });
            idx += 1;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsepriteDirection {
    #[default]
    Forward,
    Reverse,
    Pingpong,
    PingpongReverse,
}

impl AsepriteDirection {
    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "reverse" => Self::Reverse,
            "pingpong" => Self::Pingpong,
            "pingpong_reverse" => Self::PingpongReverse,
            _ => Self::Forward,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsepriteFrameTag {
    pub name: String,
    pub from: u32,
    pub to: u32,
    #[serde(default)]
    pub direction: AsepriteDirection,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsepriteParsedFrame {
    pub name: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsepriteSheetSummary {
    pub frames: Vec<AsepriteParsedFrame>,
    pub tags: Vec<AsepriteFrameTag>,
}

pub fn parse_aseprite_json(raw: &str) -> Result<AsepriteSheetSummary, KernelError> {
    let value: serde_json::Value = parse_jsonc(raw)?;
    let mut frames = Vec::new();
    if let Some(obj) = value.get("frames").and_then(|v| v.as_object()) {
        for (name, entry) in obj {
            let f = entry.get("frame").unwrap_or(entry);
            frames.push(AsepriteParsedFrame {
                name: name.clone(),
                x: f.get("x").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                y: f.get("y").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                width: f.get("w").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                height: f.get("h").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                duration_ms: entry
                    .get("duration")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(100) as u32,
            });
        }
    }
    frames.sort_by(|a, b| a.name.cmp(&b.name));
    let tags = value
        .get("meta")
        .and_then(|m| m.get("frameTags"))
        .and_then(|t| t.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|tag| {
                    Some(AsepriteFrameTag {
                        name: tag.get("name")?.as_str()?.to_string(),
                        from: tag.get("from").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        to: tag.get("to").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        direction: tag
                            .get("direction")
                            .and_then(|v| v.as_str())
                            .map(AsepriteDirection::parse_lossy)
                            .unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(AsepriteSheetSummary { frames, tags })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasSpriteInput {
    pub id: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPackRequest {
    pub atlas_name: String,
    pub sprites: Vec<AtlasSpriteInput>,
    #[serde(default = "default_max_size")]
    pub max_size: u32,
    #[serde(default = "default_true")]
    pub power_of_two: bool,
    #[serde(default = "default_padding")]
    pub padding: u32,
    #[serde(default = "default_extrude")]
    pub extrude: u32,
    #[serde(default = "default_max_pages")]
    pub max_atlas_pages: u32,
}

fn default_max_size() -> u32 {
    2048
}
fn default_true() -> bool {
    true
}
fn default_padding() -> u32 {
    2
}
fn default_extrude() -> u32 {
    1
}
fn default_max_pages() -> u32 {
    4
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPlacement {
    pub id: String,
    pub page_index: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub extrude: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtlasPage {
    pub index: u32,
    pub image_name: String,
    pub width: u32,
    pub height: u32,
    pub utilization_pct: f64,
    pub placements: Vec<AtlasPlacement>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtlasPackOutput {
    pub atlas_name: String,
    pub pages: Vec<AtlasPage>,
    pub texture_packer_json: String,
    pub libgdx_atlas: String,
}

pub fn pack_atlas(req: &AtlasPackRequest) -> Result<AtlasPackOutput, KernelError> {
    if req.max_size == 0 || req.max_size > MAX_TEXTURE_PX {
        return Err(KernelError::Validation(format!(
            "atlas max_size must be between 1 and {MAX_TEXTURE_PX}"
        )));
    }
    if req.max_atlas_pages == 0 {
        return Err(KernelError::Validation(
            "max_atlas_pages must be positive".to_string(),
        ));
    }

    let mut sorted = req.sprites.clone();
    sorted.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then_with(|| b.width.cmp(&a.width))
            .then_with(|| a.id.cmp(&b.id))
    });

    let border = req.padding.saturating_add(req.extrude.saturating_mul(2));
    let mut pages: Vec<AtlasPage> = Vec::new();
    let mut cursor_x = req.padding;
    let mut cursor_y = req.padding;
    let mut shelf_h = 0u32;
    let mut used_w = 0u32;
    let mut used_h = 0u32;
    let mut used_area = 0u64;
    let mut current: Vec<AtlasPlacement> = Vec::new();

    let flush_page = |pages: &mut Vec<AtlasPage>,
                      placements: &mut Vec<AtlasPlacement>,
                      used_w: u32,
                      used_h: u32,
                      used_area: u64| {
        let index = pages.len() as u32;
        let width = if req.power_of_two {
            used_w.max(1).next_power_of_two().min(req.max_size)
        } else {
            used_w.max(1)
        };
        let height = if req.power_of_two {
            used_h.max(1).next_power_of_two().min(req.max_size)
        } else {
            used_h.max(1)
        };
        let total = (width as f64) * (height as f64);
        let utilization_pct = if total > 0.0 {
            ((used_area as f64 / total) * 10000.0).round() / 100.0
        } else {
            0.0
        };
        let image_name = if index == 0 {
            format!("{}.png", req.atlas_name)
        } else {
            format!("{}_{}.png", req.atlas_name, index)
        };
        pages.push(AtlasPage {
            index,
            image_name,
            width,
            height,
            utilization_pct,
            placements: std::mem::take(placements),
        });
    };

    for sprite in &sorted {
        let slot_w = sprite.width.saturating_add(border);
        let slot_h = sprite.height.saturating_add(border);
        if slot_w > req.max_size || slot_h > req.max_size {
            return Err(KernelError::Validation(format!(
                "sprite '{}' ({}x{}) exceeds atlas max_size {}",
                sprite.id, sprite.width, sprite.height, req.max_size
            )));
        }

        if cursor_x.saturating_add(slot_w) > req.max_size {
            cursor_x = req.padding;
            cursor_y = cursor_y.saturating_add(shelf_h).saturating_add(req.padding);
            shelf_h = 0;
        }
        if cursor_y.saturating_add(slot_h) > req.max_size {
            flush_page(&mut pages, &mut current, used_w, used_h, used_area);
            if pages.len() as u32 >= req.max_atlas_pages {
                return Err(KernelError::Validation(format!(
                    "atlas exceeds max_atlas_pages budget ({})",
                    req.max_atlas_pages
                )));
            }
            cursor_x = req.padding;
            cursor_y = req.padding;
            shelf_h = 0;
            used_w = 0;
            used_h = 0;
            used_area = 0;
        }

        let px = cursor_x.saturating_add(req.extrude);
        let py = cursor_y.saturating_add(req.extrude);
        current.push(AtlasPlacement {
            id: sprite.id.clone(),
            page_index: pages.len() as u32,
            x: px,
            y: py,
            width: sprite.width,
            height: sprite.height,
            extrude: req.extrude,
        });
        cursor_x = cursor_x
            .saturating_add(sprite.width)
            .saturating_add(req.extrude.saturating_mul(2))
            .saturating_add(req.padding);
        shelf_h = shelf_h.max(sprite.height.saturating_add(req.extrude.saturating_mul(2)));
        used_w = used_w.max(cursor_x);
        used_h = used_h.max(cursor_y.saturating_add(shelf_h).saturating_add(req.padding));
        used_area += (sprite.width as u64) * (sprite.height as u64);
    }

    if !current.is_empty() || pages.is_empty() {
        flush_page(&mut pages, &mut current, used_w, used_h, used_area);
    }

    let texture_packer_json = render_texture_packer_json(&pages)?;
    let libgdx_atlas = render_libgdx_atlas(&pages);
    Ok(AtlasPackOutput {
        atlas_name: req.atlas_name.clone(),
        pages,
        texture_packer_json,
        libgdx_atlas,
    })
}

pub fn render_texture_packer_json(pages: &[AtlasPage]) -> Result<String, KernelError> {
    let mut frames = BTreeMap::new();
    for page in pages {
        for p in &page.placements {
            frames.insert(
                p.id.clone(),
                serde_json::json!({
                    "page": page.image_name,
                    "frame": { "x": p.x, "y": p.y, "w": p.width, "h": p.height },
                    "rotated": false,
                    "trimmed": false,
                    "sourceSize": { "w": p.width, "h": p.height },
                    "extrude": p.extrude,
                }),
            );
        }
    }
    let meta = serde_json::json!({
        "app": "meerai-studio",
        "version": "1",
        "pages": pages.iter().map(|page| serde_json::json!({
            "image": page.image_name,
            "size": { "w": page.width, "h": page.height },
            "utilizationPct": page.utilization_pct,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&serde_json::json!({ "frames": frames, "meta": meta }))
        .map_err(|err| KernelError::Parse(err.to_string()))
}

pub fn render_libgdx_atlas(pages: &[AtlasPage]) -> String {
    let mut out = String::new();
    for (idx, page) in pages.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "\n{}\nsize: {},{}\nformat: RGBA8888\nfilter: Linear,Linear\nrepeat: none\n",
            page.image_name, page.width, page.height
        ));
        for p in &page.placements {
            out.push_str(&format!(
                "{}\n  rotate: false\n  xy: {}, {}\n  size: {}, {}\n  orig: {}, {}\n  offset: 0, 0\n  index: -1\n",
                p.id, p.x, p.y, p.width, p.height, p.width, p.height
            ));
        }
    }
    out
}

pub fn chroma_key_rgba8(
    width: u32,
    height: u32,
    rgba: &mut [u8],
    key_rgb: [u8; 3],
    fuzz_pct: u8,
    erode_diamond_px: u8,
) -> Result<usize, KernelError> {
    if fuzz_pct > 100 {
        return Err(KernelError::Validation(
            "fuzz_pct must be between 0 and 100".to_string(),
        ));
    }
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| KernelError::Validation("image dimensions overflow".to_string()))?;
    if rgba.len() != expected {
        return Err(KernelError::Validation(format!(
            "RGBA8 buffer must be {expected} bytes"
        )));
    }
    let max_dist = (3.0_f64 * 255.0 * 255.0).sqrt();
    let threshold = (f64::from(fuzz_pct) / 100.0) * max_dist;
    let mut keyed = 0usize;
    for px in rgba.as_chunks_mut::<4>().0 {
        let dr = f64::from(px[0]) - f64::from(key_rgb[0]);
        let dg = f64::from(px[1]) - f64::from(key_rgb[1]);
        let db = f64::from(px[2]) - f64::from(key_rgb[2]);
        let dist = (dr * dr + dg * dg + db * db).sqrt();
        if dist <= threshold && px[3] > 0 {
            px.fill(0);
            keyed += 1;
        }
    }
    let passes = erode_diamond_px.min(4);
    for _ in 0..passes {
        let prev_alpha: Vec<u8> = rgba.as_chunks::<4>().0.iter().map(|px| px[3]).collect();
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let mut a = prev_alpha[idx];
                if x > 0 {
                    a = a.min(prev_alpha[idx - 1]);
                }
                if x + 1 < w {
                    a = a.min(prev_alpha[idx + 1]);
                }
                if y > 0 {
                    a = a.min(prev_alpha[idx - w]);
                }
                if y + 1 < h {
                    a = a.min(prev_alpha[idx + w]);
                }
                let off = idx * 4;
                if a == 0 && rgba[off + 3] > 0 {
                    rgba[off..off + 4].fill(0);
                    keyed += 1;
                } else {
                    rgba[off + 3] = a;
                }
            }
        }
    }
    Ok(keyed)
}

pub fn trim_rgba8_padding(
    width: u32,
    height: u32,
    rgba: &[u8],
    alpha_threshold: u8,
) -> Result<(u32, u32, Vec<u8>), KernelError> {
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| KernelError::Validation("image dimensions overflow".to_string()))?;
    if rgba.len() != expected {
        return Err(KernelError::Validation(format!(
            "RGBA8 buffer must be {expected} bytes"
        )));
    }
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            let alpha = rgba[(y * w + x) * 4 + 3];
            if alpha > alpha_threshold {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !found {
        return Ok((width, height, rgba.to_vec()));
    }
    let new_w = max_x - min_x + 1;
    let new_h = max_y - min_y + 1;
    let mut out = Vec::with_capacity(new_w * new_h * 4);
    for y in min_y..=max_y {
        let start = (y * w + min_x) * 4;
        let end = start + new_w * 4;
        out.extend_from_slice(&rgba[start..end]);
    }
    Ok((new_w as u32, new_h as u32, out))
}

pub fn parse_hex_rgb(raw: &str) -> Result<[u8; 3], KernelError> {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(KernelError::Validation(format!(
            "invalid hex RGB color '{raw}'; expected #RRGGBB"
        )));
    }
    let r = u8::from_str_radix(&hex[0..2], 16)
        .map_err(|_| KernelError::Validation(format!("invalid hex RGB color '{raw}'")))?;
    let g = u8::from_str_radix(&hex[2..4], 16)
        .map_err(|_| KernelError::Validation(format!("invalid hex RGB color '{raw}'")))?;
    let b = u8::from_str_radix(&hex[4..6], 16)
        .map_err(|_| KernelError::Validation(format!("invalid hex RGB color '{raw}'")))?;
    Ok([r, g, b])
}

pub fn parse_hex_rgba(raw: &str) -> Result<[u8; 4], KernelError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("transparent") {
        return Ok([0, 0, 0, 0]);
    }
    let hex = trimmed.trim_start_matches('#');
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let rgb = parse_hex_rgb(trimmed)?;
        return Ok([rgb[0], rgb[1], rgb[2], 255]);
    }
    if hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&hex[0..2], 16)
            .map_err(|_| KernelError::Validation(format!("invalid hex RGBA color '{raw}'")))?;
        let g = u8::from_str_radix(&hex[2..4], 16)
            .map_err(|_| KernelError::Validation(format!("invalid hex RGBA color '{raw}'")))?;
        let b = u8::from_str_radix(&hex[4..6], 16)
            .map_err(|_| KernelError::Validation(format!("invalid hex RGBA color '{raw}'")))?;
        let a = u8::from_str_radix(&hex[6..8], 16)
            .map_err(|_| KernelError::Validation(format!("invalid hex RGBA color '{raw}'")))?;
        return Ok([r, g, b, a]);
    }
    Err(KernelError::Validation(format!(
        "invalid hex color '{raw}'; expected #RRGGBB, #RRGGBBAA, or transparent"
    )))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpritePerspective {
    TopDown4Dir,
    Iso8Dir,
    Side2d,
}

impl SpritePerspective {
    pub fn parse(raw: &str) -> Result<Self, KernelError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top_down_4dir" | "topdown" | "top_down" | "4dir" => Ok(Self::TopDown4Dir),
            "iso_8dir" | "isometric" | "iso" | "8dir" => Ok(Self::Iso8Dir),
            "side_2d" | "side2d" | "side" | "platformer" => Ok(Self::Side2d),
            other => Err(KernelError::Validation(format!(
                "invalid sprite perspective '{other}'"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopDown4Dir => "top_down_4dir",
            Self::Iso8Dir => "iso_8dir",
            Self::Side2d => "side_2d",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteMirrorRule {
    pub source_row: u32,
    pub target_row: u32,
    pub source_dir: String,
    pub target_dir: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteExtractOptions {
    pub cols: u32,
    pub rows: u32,
    pub target_cell_w: u32,
    pub target_cell_h: u32,
    pub key_rgb: Option<[u8; 3]>,
    pub fuzz_pct: u8,
    pub auto_mirror: bool,
    pub perspective: Option<SpritePerspective>,
    pub binary_alpha: bool,
    pub add_outline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteExtractMetrics {
    pub frame_count: usize,
    pub sheet_w: u32,
    pub sheet_h: u32,
    pub cell_w: u32,
    pub cell_h: u32,
    pub detected_key_rgb: [u8; 3],
    pub opaque_key_px: usize,
    pub edge_touches: usize,
    pub partial_alpha_px: usize,
    pub keyed_px: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteExtractResult {
    pub width: u32,
    pub height: u32,
    #[serde(skip)]
    pub rgba8: Vec<u8>,
    pub metrics: SpriteExtractMetrics,
    pub frame_names: Vec<String>,
    pub sprite_json: String,
    pub libgdx_atlas: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelMirrorAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelSpecMirror {
    pub name: String,
    pub from: String,
    pub axis: PixelMirrorAxis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PixelSpecShape {
    Rect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: String,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: String,
    },
    Line {
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        color: String,
    },
    Pixel {
        x: i32,
        y: i32,
        color: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PixelSpecFrame {
    #[serde(default)]
    pub pixels: Vec<String>,
    #[serde(default)]
    pub shapes: Vec<PixelSpecShape>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelSpecAnimation {
    pub name: String,
    #[serde(default)]
    pub duration_ms: Option<u32>,
    pub frames: Vec<PixelSpecFrame>,
}

fn default_frame_duration_ms() -> u32 {
    120
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelSpec {
    pub name: String,
    pub cell_w: u32,
    pub cell_h: u32,
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    #[serde(default)]
    pub background_hex: Option<String>,
    #[serde(default)]
    pub outline_hex: Option<String>,
    #[serde(default = "default_frame_duration_ms")]
    pub duration_ms: u32,
    pub animations: Vec<PixelSpecAnimation>,
    #[serde(default)]
    pub mirrors: Vec<PixelSpecMirror>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelSpecRenderResult {
    pub width: u32,
    pub height: u32,
    #[serde(skip)]
    pub rgba8: Vec<u8>,
    pub cols: u32,
    pub rows: u32,
    pub cell_w: u32,
    pub cell_h: u32,
    pub frame_names: Vec<String>,
    pub sprite_json: String,
    pub libgdx_atlas: String,
}

fn perspective_layout(
    perspective: SpritePerspective,
) -> (Vec<String>, Vec<String>, Vec<SpriteMirrorRule>) {
    match perspective {
        SpritePerspective::TopDown4Dir => (
            vec!["south".to_string(), "north".to_string(), "east".to_string()],
            vec![
                "south".to_string(),
                "north".to_string(),
                "east".to_string(),
                "west".to_string(),
            ],
            vec![SpriteMirrorRule {
                source_row: 2,
                target_row: 3,
                source_dir: "east".to_string(),
                target_dir: "west".to_string(),
            }],
        ),
        SpritePerspective::Iso8Dir => (
            vec![
                "s".to_string(),
                "se".to_string(),
                "e".to_string(),
                "ne".to_string(),
                "n".to_string(),
            ],
            vec![
                "s".to_string(),
                "se".to_string(),
                "e".to_string(),
                "ne".to_string(),
                "n".to_string(),
                "sw".to_string(),
                "w".to_string(),
                "nw".to_string(),
            ],
            vec![
                SpriteMirrorRule {
                    source_row: 1,
                    target_row: 5,
                    source_dir: "se".to_string(),
                    target_dir: "sw".to_string(),
                },
                SpriteMirrorRule {
                    source_row: 2,
                    target_row: 6,
                    source_dir: "e".to_string(),
                    target_dir: "w".to_string(),
                },
                SpriteMirrorRule {
                    source_row: 3,
                    target_row: 7,
                    source_dir: "ne".to_string(),
                    target_dir: "nw".to_string(),
                },
            ],
        ),
        SpritePerspective::Side2d => (vec!["right".to_string()], vec!["right".to_string()], vec![]),
    }
}

struct PixelCanvas<'a> {
    buf: &'a mut [u8],
    width: u32,
    height: u32,
}

impl<'a> PixelCanvas<'a> {
    fn new(buf: &'a mut [u8], width: u32, height: u32) -> Self {
        Self { buf, width, height }
    }

    fn put(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let off = ((y as u32 * self.width + x as u32) * 4) as usize;
        self.buf[off..off + 4].copy_from_slice(&rgba);
    }

    fn fill_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, rgba: [u8; 4]) {
        for dy in 0..h.max(0) {
            for dx in 0..w.max(0) {
                self.put(x0 + dx, y0 + dy, rgba);
            }
        }
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rgba: [u8; 4]) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let x_min = (cx - rx).floor() as i32;
        let x_max = (cx + rx).ceil() as i32;
        let y_min = (cy - ry).floor() as i32;
        let y_max = (cy + ry).ceil() as i32;
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                let nx = (x as f32 + 0.5 - cx) / rx;
                let ny = (y as f32 + 0.5 - cy) / ry;
                if nx * nx + ny * ny <= 1.0 {
                    self.put(x, y, rgba);
                }
            }
        }
    }

    fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, rgba: [u8; 4]) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.put(x0, y0, rgba);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
}

fn apply_cell_outline(cell: &mut [u8], cw: usize, ch: usize, outline: [u8; 3]) {
    let alpha_copy: Vec<u8> = cell.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    for y in 0..ch {
        for x in 0..cw {
            let idx = y * cw + x;
            if alpha_copy[idx] != 0 {
                continue;
            }
            let touches = (x > 0 && alpha_copy[idx - 1] > 0)
                || (x + 1 < cw && alpha_copy[idx + 1] > 0)
                || (y > 0 && alpha_copy[idx - cw] > 0)
                || (y + 1 < ch && alpha_copy[idx + cw] > 0);
            if touches {
                let off = idx * 4;
                cell[off..off + 4].copy_from_slice(&[outline[0], outline[1], outline[2], 255]);
            }
        }
    }
}

fn flip_cell_h(src: &[u8], cw: usize, ch: usize) -> Vec<u8> {
    let mut dst = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        for x in 0..cw {
            let s = (y * cw + x) * 4;
            let d = (y * cw + (cw - 1 - x)) * 4;
            dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    dst
}

fn flip_cell_v(src: &[u8], cw: usize, ch: usize) -> Vec<u8> {
    let mut dst = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        let s_row = y * cw * 4;
        let d_row = (ch - 1 - y) * cw * 4;
        dst[d_row..d_row + cw * 4].copy_from_slice(&src[s_row..s_row + cw * 4]);
    }
    dst
}

fn blit_cell(sheet: &mut [u8], sheet_w: u32, col: u32, row: u32, cell: &[u8], cw: u32, ch: u32) {
    let ox = (col * cw) as usize;
    let oy = (row * ch) as usize;
    let sw = sheet_w as usize;
    let cw_u = cw as usize;
    for y in 0..ch as usize {
        let src_start = y * cw_u * 4;
        let dst_start = ((oy + y) * sw + ox) * 4;
        sheet[dst_start..dst_start + cw_u * 4]
            .copy_from_slice(&cell[src_start..src_start + cw_u * 4]);
    }
}

struct SpriteMetadataInput<'a> {
    name: &'a str,
    action: &'a str,
    art_source: &'a str,
    sheet_w: u32,
    sheet_h: u32,
    cell_w: u32,
    cell_h: u32,
    cols: u32,
    dirs: &'a [String],
    duration_ms: u32,
    extra_meta: Option<serde_json::Value>,
}

fn build_sprite_metadata(
    input: SpriteMetadataInput<'_>,
) -> Result<(Vec<String>, String, String), KernelError> {
    let SpriteMetadataInput {
        name,
        action,
        art_source,
        sheet_w,
        sheet_h,
        cell_w,
        cell_h,
        cols,
        dirs,
        duration_ms,
        extra_meta,
    } = input;
    let mut frame_names = Vec::with_capacity(dirs.len() * cols as usize);
    let mut frames_map = BTreeMap::new();
    let mut tags = Vec::with_capacity(dirs.len());
    let mut placements = Vec::with_capacity(dirs.len() * cols as usize);

    for (row_idx, dir) in dirs.iter().enumerate() {
        let from = frame_names.len() as u32;
        for col in 0..cols {
            let fname = format!("{name}_{action}_{dir}_{col}");
            let x = col * cell_w;
            let y = (row_idx as u32) * cell_h;
            frames_map.insert(
                fname.clone(),
                serde_json::json!({
                    "frame": { "x": x, "y": y, "w": cell_w, "h": cell_h },
                    "rotated": false,
                    "trimmed": false,
                    "spriteSourceSize": { "x": 0, "y": 0, "w": cell_w, "h": cell_h },
                    "sourceSize": { "w": cell_w, "h": cell_h },
                    "duration": duration_ms,
                }),
            );
            placements.push(AtlasPlacement {
                id: fname.clone(),
                page_index: 0,
                x,
                y,
                width: cell_w,
                height: cell_h,
                extrude: 0,
            });
            frame_names.push(fname);
        }
        let to = frame_names.len().saturating_sub(1) as u32;
        tags.push(serde_json::json!({
            "name": format!("{action}_{dir}"),
            "from": from,
            "to": to,
            "direction": "forward",
        }));
    }

    let mut meta = serde_json::json!({
        "app": "meerai-studio",
        "version": "1",
        "image": format!("{name}.png"),
        "size": { "w": sheet_w, "h": sheet_h },
        "scale": "1",
        "art_source": art_source,
        "frameTags": tags,
    });
    if let (Some(obj), Some(serde_json::Value::Object(extra))) = (meta.as_object_mut(), extra_meta)
    {
        for (k, v) in extra {
            obj.insert(k, v);
        }
    }

    let sprite_json = serde_json::to_string_pretty(&serde_json::json!({
        "frames": frames_map,
        "meta": meta,
    }))
    .map_err(|e| KernelError::Parse(e.to_string()))?;

    let page = AtlasPage {
        index: 0,
        image_name: format!("{name}.png"),
        width: sheet_w,
        height: sheet_h,
        utilization_pct: 100.0,
        placements,
    };
    let libgdx_atlas = render_libgdx_atlas(&[page]);
    Ok((frame_names, sprite_json, libgdx_atlas))
}

fn resolve_spec_color(
    palette: &BTreeMap<String, String>,
    token: &str,
) -> Result<[u8; 4], KernelError> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("transparent") {
        return Ok([0, 0, 0, 0]);
    }
    if let Some(mapped) = palette.get(trimmed) {
        return parse_hex_rgba(mapped);
    }
    parse_hex_rgba(trimmed)
}

pub fn render_pixel_spec(spec: &PixelSpec) -> Result<PixelSpecRenderResult, KernelError> {
    let clean = spec.name.trim();
    if clean.is_empty() {
        return Err(KernelError::Validation(
            "pixel spec name is required".to_string(),
        ));
    }
    if spec.cell_w == 0 || spec.cell_h == 0 {
        return Err(KernelError::Validation(
            "cell_w and cell_h must be positive".to_string(),
        ));
    }
    if spec.animations.is_empty() {
        return Err(KernelError::Validation(
            "pixel spec must define at least one animation".to_string(),
        ));
    }
    for anim in &spec.animations {
        if anim.name.trim().is_empty() {
            return Err(KernelError::Validation(
                "animation name must not be empty".to_string(),
            ));
        }
        if anim.frames.is_empty() {
            return Err(KernelError::Validation(format!(
                "animation '{}' must contain at least one frame",
                anim.name
            )));
        }
    }

    let cols = spec
        .animations
        .iter()
        .map(|a| a.frames.len() as u32)
        .max()
        .unwrap_or(0);
    let rows = (spec.animations.len() + spec.mirrors.len()) as u32;
    let sheet_w = cols
        .checked_mul(spec.cell_w)
        .ok_or_else(|| KernelError::Validation("sheet width overflow".to_string()))?;
    let sheet_h = rows
        .checked_mul(spec.cell_h)
        .ok_or_else(|| KernelError::Validation("sheet height overflow".to_string()))?;
    if sheet_w > MAX_TEXTURE_PX || sheet_h > MAX_TEXTURE_PX {
        return Err(KernelError::Validation(format!(
            "pixel spec sheet {sheet_w}x{sheet_h} exceeds MAX_TEXTURE_PX ({MAX_TEXTURE_PX})"
        )));
    }

    let bg = match spec
        .background_hex
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(hex) => Some(resolve_spec_color(&spec.palette, hex)?),
        None => None,
    };
    let outline = match spec
        .outline_hex
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(hex) => {
            let rgba = resolve_spec_color(&spec.palette, hex)?;
            Some([rgba[0], rgba[1], rgba[2]])
        }
        None => None,
    };

    let mut rendered_rows: Vec<(String, u32, Vec<Vec<u8>>)> =
        Vec::with_capacity(spec.animations.len() + spec.mirrors.len());
    let mut anim_index: BTreeMap<String, usize> = BTreeMap::new();

    for anim in &spec.animations {
        let mut cells = Vec::with_capacity(anim.frames.len());
        let dur = anim.duration_ms.unwrap_or(spec.duration_ms);
        for frame in &anim.frames {
            let mut cell = vec![0u8; (spec.cell_w * spec.cell_h * 4) as usize];
            if let Some(bg_rgba) = bg {
                for px in cell.as_chunks_mut::<4>().0 {
                    px.copy_from_slice(&bg_rgba);
                }
            }
            {
                let mut canvas = PixelCanvas::new(&mut cell, spec.cell_w, spec.cell_h);
                for shape in &frame.shapes {
                    match shape {
                        PixelSpecShape::Rect { x, y, w, h, color } => {
                            let rgba = resolve_spec_color(&spec.palette, color)?;
                            canvas.fill_rect(*x, *y, *w, *h, rgba);
                        }
                        PixelSpecShape::Ellipse {
                            cx,
                            cy,
                            rx,
                            ry,
                            color,
                        } => {
                            let rgba = resolve_spec_color(&spec.palette, color)?;
                            canvas.fill_ellipse(*cx, *cy, *rx, *ry, rgba);
                        }
                        PixelSpecShape::Line {
                            x0,
                            y0,
                            x1,
                            y1,
                            color,
                        } => {
                            let rgba = resolve_spec_color(&spec.palette, color)?;
                            canvas.draw_line(*x0, *y0, *x1, *y1, rgba);
                        }
                        PixelSpecShape::Pixel { x, y, color } => {
                            let rgba = resolve_spec_color(&spec.palette, color)?;
                            canvas.put(*x, *y, rgba);
                        }
                    }
                }
                for (py, row_str) in frame.pixels.iter().enumerate() {
                    if py as u32 >= spec.cell_h {
                        break;
                    }
                    for (px, ch) in row_str.chars().enumerate() {
                        if px as u32 >= spec.cell_w {
                            break;
                        }
                        if ch == '.' || ch == ' ' {
                            continue;
                        }
                        let mut buf = [0u8; 4];
                        let key = ch.encode_utf8(&mut buf);
                        let hex = spec.palette.get(key).ok_or_else(|| {
                            KernelError::Validation(format!(
                                "unknown pixel palette key '{key}' in animation '{}'",
                                anim.name
                            ))
                        })?;
                        let rgba = parse_hex_rgba(hex)?;
                        canvas.put(px as i32, py as i32, rgba);
                    }
                }
            }
            if let Some(ol) = outline
                && bg.is_none()
            {
                apply_cell_outline(&mut cell, spec.cell_w as usize, spec.cell_h as usize, ol);
            }
            cells.push(cell);
        }
        let idx = rendered_rows.len();
        anim_index.insert(anim.name.clone(), idx);
        rendered_rows.push((anim.name.clone(), dur, cells));
    }

    for mirror in &spec.mirrors {
        let src_idx = *anim_index.get(&mirror.from).ok_or_else(|| {
            KernelError::Validation(format!(
                "mirror '{}' references unknown animation '{}'",
                mirror.name, mirror.from
            ))
        })?;
        let (_, dur, src_cells) = &rendered_rows[src_idx];
        let dur = *dur;
        let mirrored_cells: Vec<Vec<u8>> = src_cells
            .iter()
            .map(|c| match mirror.axis {
                PixelMirrorAxis::Horizontal => {
                    flip_cell_h(c, spec.cell_w as usize, spec.cell_h as usize)
                }
                PixelMirrorAxis::Vertical => {
                    flip_cell_v(c, spec.cell_w as usize, spec.cell_h as usize)
                }
            })
            .collect();
        let idx = rendered_rows.len();
        anim_index.insert(mirror.name.clone(), idx);
        rendered_rows.push((mirror.name.clone(), dur, mirrored_cells));
    }

    let mut rgba8 = vec![0u8; (sheet_w * sheet_h * 4) as usize];
    let mut frame_names = Vec::new();
    let mut frames_map = BTreeMap::new();
    let mut tags = Vec::with_capacity(rendered_rows.len());
    let mut placements = Vec::new();

    for (row_idx, (anim_name, dur, cells)) in rendered_rows.iter().enumerate() {
        let from = frame_names.len() as u32;
        for (col_idx, cell) in cells.iter().enumerate() {
            blit_cell(
                &mut rgba8,
                sheet_w,
                col_idx as u32,
                row_idx as u32,
                cell,
                spec.cell_w,
                spec.cell_h,
            );
            let fname = format!("{clean}_{anim_name}_{col_idx}");
            let x = (col_idx as u32) * spec.cell_w;
            let y = (row_idx as u32) * spec.cell_h;
            frames_map.insert(
                fname.clone(),
                serde_json::json!({
                    "frame": { "x": x, "y": y, "w": spec.cell_w, "h": spec.cell_h },
                    "rotated": false,
                    "trimmed": false,
                    "spriteSourceSize": { "x": 0, "y": 0, "w": spec.cell_w, "h": spec.cell_h },
                    "sourceSize": { "w": spec.cell_w, "h": spec.cell_h },
                    "duration": dur,
                }),
            );
            placements.push(AtlasPlacement {
                id: fname.clone(),
                page_index: 0,
                x,
                y,
                width: spec.cell_w,
                height: spec.cell_h,
                extrude: 0,
            });
            frame_names.push(fname);
        }
        let to = frame_names.len().saturating_sub(1) as u32;
        tags.push(serde_json::json!({
            "name": anim_name,
            "from": from,
            "to": to,
            "direction": "forward",
        }));
    }

    let meta = serde_json::json!({
        "app": "meerai-studio",
        "version": "1",
        "image": format!("{clean}.png"),
        "size": { "w": sheet_w, "h": sheet_h },
        "scale": "1",
        "art_source": "pixelspec",
        "frameTags": tags,
    });
    let sprite_json = serde_json::to_string_pretty(&serde_json::json!({
        "frames": frames_map,
        "meta": meta,
    }))
    .map_err(|e| KernelError::Parse(e.to_string()))?;
    let page = AtlasPage {
        index: 0,
        image_name: format!("{clean}.png"),
        width: sheet_w,
        height: sheet_h,
        utilization_pct: 100.0,
        placements,
    };
    let libgdx_atlas = render_libgdx_atlas(&[page]);

    Ok(PixelSpecRenderResult {
        width: sheet_w,
        height: sheet_h,
        rgba8,
        cols,
        rows,
        cell_w: spec.cell_w,
        cell_h: spec.cell_h,
        frame_names,
        sprite_json,
        libgdx_atlas,
    })
}

fn rgb_dist(a: [u8; 3], b: [u8; 3]) -> f64 {
    let dr = f64::from(a[0]) - f64::from(b[0]);
    let dg = f64::from(a[1]) - f64::from(b[1]);
    let db = f64::from(a[2]) - f64::from(b[2]);
    (dr * dr + dg * dg + db * db).sqrt()
}

fn key_dominance(px: [u8; 3], key: [u8; 3]) -> i16 {
    let mag_like = key[0] > 180 && key[2] > 180 && key[1] < 90;
    let grn_like = key[1] > 180 && key[0] < 90 && key[2] < 90;
    let blu_like = key[2] > 180 && key[0] < 90 && key[1] < 90;
    if mag_like {
        (px[0].min(px[2]) as i16) - (px[1] as i16)
    } else if grn_like {
        (px[1] as i16) - (px[0].max(px[2]) as i16)
    } else if blu_like {
        (px[2] as i16) - (px[0].max(px[1]) as i16)
    } else {
        (255.0 - rgb_dist(px, key)).clamp(0.0, 255.0) as i16
    }
}

fn median_u8(values: &mut [u8]) -> u8 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    values[values.len() / 2]
}

fn detect_border_key_rgb(rgba: &[u8], w: usize, h: usize) -> [u8; 3] {
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();
    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            let off = (y * w + x) * 4;
            if rgba[off + 3] > 200 {
                rs.push(rgba[off]);
                gs.push(rgba[off + 1]);
                bs.push(rgba[off + 2]);
            }
        }
    }
    for y in 0..h {
        for x in [0, w.saturating_sub(1)] {
            let off = (y * w + x) * 4;
            if rgba[off + 3] > 200 {
                rs.push(rgba[off]);
                gs.push(rgba[off + 1]);
                bs.push(rgba[off + 2]);
            }
        }
    }
    [median_u8(&mut rs), median_u8(&mut gs), median_u8(&mut bs)]
}

struct CellRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

fn sample_virtual_cell(src: &[u8], src_w: usize, rect: CellRect, dst: (usize, usize)) -> Vec<u8> {
    let CellRect { x0, y0, x1, y1 } = rect;
    let (dst_w, dst_h) = dst;
    let mut out = vec![0u8; dst_w * dst_h * 4];
    let cell_w = (x1 - x0).max(1);
    let cell_h = (y1 - y0).max(1);
    for dy in 0..dst_h {
        let sy0 = y0 + (dy * cell_h) / dst_h;
        let sy1 = (y0 + ((dy + 1) * cell_h) / dst_h).max(sy0 + 1).min(y1);
        for dx in 0..dst_w {
            let sx0 = x0 + (dx * cell_w) / dst_w;
            let sx1 = (x0 + ((dx + 1) * cell_w) / dst_w).max(sx0 + 1).min(x1);
            let mut counts: BTreeMap<[u8; 4], usize> = BTreeMap::new();
            let mut best = [0u8; 4];
            let mut best_count = 0usize;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let off = (sy * src_w + sx) * 4;
                    let px = [src[off], src[off + 1], src[off + 2], src[off + 3]];
                    let c = counts.entry(px).or_insert(0);
                    *c += 1;
                    if *c > best_count {
                        best_count = *c;
                        best = px;
                    }
                }
            }
            let d_off = (dy * dst_w + dx) * 4;
            out[d_off..d_off + 4].copy_from_slice(&best);
        }
    }
    out
}

fn pink_safe_key_cell(
    cell: &mut [u8],
    w: usize,
    h: usize,
    key: [u8; 3],
    fuzz_pct: u8,
    binary_alpha: bool,
    add_outline: bool,
) -> usize {
    let max_dist = (3.0_f64 * 255.0 * 255.0).sqrt();
    let threshold = (f64::from(fuzz_pct) / 100.0) * max_dist;
    let strict_key = key[0] > 180 && key[2] > 180 && key[1] < 90
        || key[1] > 180 && key[0] < 90 && key[2] < 90
        || key[2] > 180 && key[0] < 90 && key[1] < 90;
    let matches_key = |px: [u8; 4]| -> bool {
        if px[3] == 0 {
            return true;
        }
        let rgb = [px[0], px[1], px[2]];
        let d = rgb_dist(rgb, key);
        if strict_key {
            d <= threshold && key_dominance(rgb, key) >= 55
        } else {
            d <= threshold
        }
    };

    let mut visited = vec![false; w * h];
    let mut q = VecDeque::new();
    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            let idx = y * w + x;
            let off = idx * 4;
            if !visited[idx]
                && matches_key([cell[off], cell[off + 1], cell[off + 2], cell[off + 3]])
            {
                visited[idx] = true;
                q.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for x in [0, w.saturating_sub(1)] {
            let idx = y * w + x;
            let off = idx * 4;
            if !visited[idx]
                && matches_key([cell[off], cell[off + 1], cell[off + 2], cell[off + 3]])
            {
                visited[idx] = true;
                q.push_back((x, y));
            }
        }
    }

    let mut keyed = 0usize;
    while let Some((cx, cy)) = q.pop_front() {
        let off = (cy * w + cx) * 4;
        if cell[off + 3] > 0 {
            cell[off..off + 4].fill(0);
            keyed += 1;
        }
        for (nx, ny) in [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ] {
            if nx < w && ny < h {
                let np = ny * w + nx;
                if !visited[np] {
                    let noff = np * 4;
                    if matches_key([cell[noff], cell[noff + 1], cell[noff + 2], cell[noff + 3]]) {
                        visited[np] = true;
                        q.push_back((nx, ny));
                    }
                }
            }
        }
    }

    let mut pocket_visited = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let off = idx * 4;
            if pocket_visited[idx] || cell[off + 3] == 0 {
                continue;
            }
            let rgb = [cell[off], cell[off + 1], cell[off + 2]];
            if rgb_dist(rgb, key) > threshold * 0.7 || key_dominance(rgb, key) < 90 {
                continue;
            }
            let mut comp = Vec::new();
            let mut pq = VecDeque::new();
            pocket_visited[idx] = true;
            pq.push_back((x, y));
            while let Some((cx, cy)) = pq.pop_front() {
                comp.push((cx, cy));
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w && ny < h {
                        let np = ny * w + nx;
                        let noff = np * 4;
                        if !pocket_visited[np] && cell[noff + 3] > 0 {
                            let nrgb = [cell[noff], cell[noff + 1], cell[noff + 2]];
                            if rgb_dist(nrgb, key) <= threshold * 0.7
                                && key_dominance(nrgb, key) >= 90
                            {
                                pocket_visited[np] = true;
                                pq.push_back((nx, ny));
                            }
                        }
                    }
                }
            }
            if comp.len() >= 4 {
                for (px, py) in comp {
                    let poff = (py * w + px) * 4;
                    cell[poff..poff + 4].fill(0);
                    keyed += 1;
                }
            }
        }
    }

    if strict_key {
        let alpha_copy: Vec<u8> = cell.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if alpha_copy[idx] == 0 {
                    continue;
                }
                let on_edge = (x > 0 && alpha_copy[idx - 1] == 0)
                    || (x + 1 < w && alpha_copy[idx + 1] == 0)
                    || (y > 0 && alpha_copy[idx - w] == 0)
                    || (y + 1 < h && alpha_copy[idx + w] == 0);
                if on_edge {
                    let off = idx * 4;
                    if key[0] > 180 && key[2] > 180 && key[1] < 90 {
                        let cap = cell[off + 1].saturating_add(40);
                        cell[off] = cell[off].min(cap);
                        cell[off + 2] = cell[off + 2].min(cap);
                    } else if key[1] > 180 && key[0] < 90 && key[2] < 90 {
                        let cap = cell[off].max(cell[off + 2]).saturating_add(24);
                        cell[off + 1] = cell[off + 1].min(cap);
                    }
                }
            }
        }
    }

    if binary_alpha {
        for px in cell.as_chunks_mut::<4>().0 {
            if px[3] >= 128 {
                px[3] = 255;
            } else {
                px.fill(0);
            }
        }
    }

    if add_outline {
        apply_cell_outline(cell, w, h, [24, 22, 34]);
    }
    keyed
}

pub fn extract_sprite_sheet(
    src_w: u32,
    src_h: u32,
    src_rgba: &[u8],
    name: &str,
    opts: &SpriteExtractOptions,
) -> Result<SpriteExtractResult, KernelError> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err(KernelError::Validation(
            "sprite name is required".to_string(),
        ));
    }
    if opts.cols == 0 || opts.rows == 0 || opts.target_cell_w == 0 || opts.target_cell_h == 0 {
        return Err(KernelError::Validation(
            "cols, rows, target_cell_w, and target_cell_h must be positive".to_string(),
        ));
    }
    if opts.fuzz_pct > 100 {
        return Err(KernelError::Validation(
            "fuzz_pct must be between 0 and 100".to_string(),
        ));
    }
    let expected = (src_w as usize)
        .checked_mul(src_h as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| KernelError::Validation("source image dimensions overflow".to_string()))?;
    if src_rgba.len() != expected {
        return Err(KernelError::Validation(format!(
            "source RGBA8 buffer must be {expected} bytes"
        )));
    }
    if src_w > MAX_TEXTURE_PX || src_h > MAX_TEXTURE_PX {
        return Err(KernelError::Validation(format!(
            "source image exceeds MAX_TEXTURE_PX ({MAX_TEXTURE_PX})"
        )));
    }

    let cw = opts.target_cell_w;
    let ch = opts.target_cell_h;
    let (total_rows, mirror_rules, dirs) = match (opts.auto_mirror, opts.perspective, opts.rows) {
        (true, Some(SpritePerspective::TopDown4Dir), 3) => {
            let (_, all, rules) = perspective_layout(SpritePerspective::TopDown4Dir);
            (4u32, rules, all)
        }
        (true, Some(SpritePerspective::Iso8Dir), 5) => {
            let (_, all, rules) = perspective_layout(SpritePerspective::Iso8Dir);
            (8u32, rules, all)
        }
        (_, Some(p), r) => {
            let (canon, all, _) = perspective_layout(p);
            let labels = if r == canon.len() as u32 {
                canon
            } else if r == all.len() as u32 {
                all
            } else {
                (0..r).map(|i| format!("row{i}")).collect()
            };
            (r, Vec::new(), labels)
        }
        _ => (
            opts.rows,
            Vec::new(),
            (0..opts.rows).map(|i| format!("row{i}")).collect(),
        ),
    };

    let sheet_w = opts.cols * cw;
    let sheet_h = total_rows * ch;
    if sheet_w > MAX_TEXTURE_PX || sheet_h > MAX_TEXTURE_PX {
        return Err(KernelError::Validation(
            "extracted sheet exceeds MAX_TEXTURE_PX".to_string(),
        ));
    }

    let global_key = opts
        .key_rgb
        .unwrap_or_else(|| detect_border_key_rgb(src_rgba, src_w as usize, src_h as usize));
    let mut out_rgba = vec![0u8; (sheet_w * sheet_h * 4) as usize];
    let mut keyed_px = 0usize;
    let mut opaque_key_px = 0usize;
    let mut edge_touches = 0usize;
    let mut partial_alpha_px = 0usize;
    let mut canonical_cells: Vec<Vec<u8>> = Vec::with_capacity((opts.rows * opts.cols) as usize);

    for r in 0..opts.rows {
        let y0 = (r as usize * src_h as usize) / opts.rows as usize;
        let y1 = (((r + 1) as usize * src_h as usize) / opts.rows as usize).max(y0 + 1);
        for c in 0..opts.cols {
            let x0 = (c as usize * src_w as usize) / opts.cols as usize;
            let x1 = (((c + 1) as usize * src_w as usize) / opts.cols as usize).max(x0 + 1);
            let mut cell = sample_virtual_cell(
                src_rgba,
                src_w as usize,
                CellRect { x0, y0, x1, y1 },
                (cw as usize, ch as usize),
            );
            let cell_key = opts
                .key_rgb
                .unwrap_or_else(|| detect_border_key_rgb(&cell, cw as usize, ch as usize));
            keyed_px += pink_safe_key_cell(
                &mut cell,
                cw as usize,
                ch as usize,
                cell_key,
                opts.fuzz_pct,
                opts.binary_alpha,
                opts.add_outline,
            );
            for y in 0..ch as usize {
                for x in 0..cw as usize {
                    let off = (y * cw as usize + x) * 4;
                    let a = cell[off + 3];
                    if a > 0 && a < 255 {
                        partial_alpha_px += 1;
                    }
                    if a >= 128
                        && rgb_dist([cell[off], cell[off + 1], cell[off + 2]], cell_key) <= 48.0
                    {
                        opaque_key_px += 1;
                    }
                    if a > 16 && (x == 0 || y == 0 || x + 1 == cw as usize || y + 1 == ch as usize)
                    {
                        edge_touches += 1;
                    }
                }
            }
            blit_cell(&mut out_rgba, sheet_w, c, r, &cell, cw, ch);
            canonical_cells.push(cell);
        }
    }

    for rule in &mirror_rules {
        for c in 0..opts.cols {
            let idx = (rule.source_row * opts.cols + c) as usize;
            if let Some(src_cell) = canonical_cells.get(idx) {
                let flipped = flip_cell_h(src_cell, cw as usize, ch as usize);
                blit_cell(&mut out_rgba, sheet_w, c, rule.target_row, &flipped, cw, ch);
            }
        }
    }

    let metrics = SpriteExtractMetrics {
        frame_count: (opts.cols * total_rows) as usize,
        sheet_w,
        sheet_h,
        cell_w: cw,
        cell_h: ch,
        detected_key_rgb: global_key,
        opaque_key_px,
        edge_touches,
        partial_alpha_px,
        keyed_px,
    };
    let (frame_names, sprite_json, libgdx_atlas) = build_sprite_metadata(SpriteMetadataInput {
        name: clean,
        action: "extracted",
        art_source: "extracted",
        sheet_w,
        sheet_h,
        cell_w: cw,
        cell_h: ch,
        cols: opts.cols,
        dirs: &dirs,
        duration_ms: 120,
        extra_meta: Some(serde_json::json!({ "metrics": metrics })),
    })?;
    Ok(SpriteExtractResult {
        width: sheet_w,
        height: sheet_h,
        rgba8: out_rgba,
        metrics,
        frame_names,
        sprite_json,
        libgdx_atlas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_generic_pixel_spec_and_extracts_with_mirror() {
        let mut palette = BTreeMap::new();
        palette.insert("b".to_string(), "#3B82F6".to_string());
        palette.insert("e".to_string(), "#FFFFFF".to_string());
        let sprite_spec = PixelSpec {
            name: "bot".to_string(),
            cell_w: 8,
            cell_h: 8,
            palette: palette.clone(),
            background_hex: None,
            outline_hex: Some("#111111".to_string()),
            duration_ms: 100,
            animations: vec![PixelSpecAnimation {
                name: "east".to_string(),
                duration_ms: None,
                frames: vec![
                    PixelSpecFrame {
                        pixels: vec![
                            "........".to_string(),
                            "..bbbb..".to_string(),
                            "..bbbe..".to_string(),
                            "..bbbb..".to_string(),
                        ],
                        shapes: vec![PixelSpecShape::Line {
                            x0: 2,
                            y0: 5,
                            x1: 5,
                            y1: 5,
                            color: "b".to_string(),
                        }],
                    },
                    PixelSpecFrame {
                        pixels: vec![],
                        shapes: vec![PixelSpecShape::Ellipse {
                            cx: 4.0,
                            cy: 4.0,
                            rx: 2.0,
                            ry: 2.0,
                            color: "#22C55E".to_string(),
                        }],
                    },
                ],
            }],
            mirrors: vec![PixelSpecMirror {
                name: "west".to_string(),
                from: "east".to_string(),
                axis: PixelMirrorAxis::Horizontal,
            }],
        };
        let rendered = render_pixel_spec(&sprite_spec).unwrap();
        assert_eq!(rendered.width, 16);
        assert_eq!(rendered.height, 16);
        assert_eq!(rendered.cols, 2);
        assert_eq!(rendered.rows, 2);
        assert_eq!(rendered.frame_names.len(), 4);
        assert!(
            rendered
                .sprite_json
                .contains("\"art_source\": \"pixelspec\"")
        );
        assert!(
            rendered
                .rgba8
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| px[3] == 0 || px[3] == 255)
        );

        let mannequin_spec = PixelSpec {
            name: "bot_mann".to_string(),
            background_hex: Some("#FF00FF".to_string()),
            outline_hex: None,
            mirrors: vec![],
            ..sprite_spec
        };
        let mannequin = render_pixel_spec(&mannequin_spec).unwrap();
        let extracted = extract_sprite_sheet(
            mannequin.width,
            mannequin.height,
            &mannequin.rgba8,
            "bot_ext",
            &SpriteExtractOptions {
                cols: 2,
                rows: 1,
                target_cell_w: 8,
                target_cell_h: 8,
                key_rgb: None,
                fuzz_pct: 28,
                auto_mirror: false,
                perspective: Some(SpritePerspective::Side2d),
                binary_alpha: true,
                add_outline: true,
            },
        )
        .unwrap();
        assert_eq!(extracted.metrics.frame_count, 2);
        assert_eq!(extracted.metrics.partial_alpha_px, 0);
        assert!(extracted.metrics.keyed_px > 0);
    }
}
