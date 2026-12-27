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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsepriteFrameTag {
    pub name: String,
    pub from: u32,
    pub to: u32,
    #[serde(default)]
    pub direction: String,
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
                            .unwrap_or("forward")
                            .to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_header_inspector_validates_and_blocks_bombs() {
        let mut hdr = Vec::new();
        hdr.extend_from_slice(&PNG_SIGNATURE);
        hdr.extend_from_slice(&13u32.to_be_bytes());
        hdr.extend_from_slice(b"IHDR");
        hdr.extend_from_slice(&64u32.to_be_bytes());
        hdr.extend_from_slice(&32u32.to_be_bytes());
        hdr.push(8);
        hdr.push(6);
        let info = inspect_png_header(&hdr).unwrap();
        assert_eq!(info.width, 64);
        assert_eq!(info.height, 32);

        let mut bomb = hdr.clone();
        bomb[16..20].copy_from_slice(&(MAX_TEXTURE_PX + 1).to_be_bytes());
        assert!(inspect_png_header(&bomb).is_err());
    }

    #[test]
    fn packs_12_sprites_deterministically_and_enforces_page_budget() {
        let sprites: Vec<AtlasSpriteInput> = (0..12)
            .map(|i| AtlasSpriteInput {
                id: format!("sprite_{i:02}"),
                width: 64 + (i % 3) * 16,
                height: 64 + (i % 4) * 16,
            })
            .collect();
        let req = AtlasPackRequest {
            atlas_name: "characters".to_string(),
            sprites,
            max_size: 512,
            power_of_two: true,
            padding: 2,
            extrude: 1,
            max_atlas_pages: 4,
        };
        let a = pack_atlas(&req).unwrap();
        let b = pack_atlas(&req).unwrap();
        assert_eq!(a.libgdx_atlas, b.libgdx_atlas);
        assert_eq!(a.texture_packer_json, b.texture_packer_json);
        assert!(a.pages[0].utilization_pct > 0.0);

        let tight = AtlasPackRequest {
            max_size: 128,
            max_atlas_pages: 1,
            ..req
        };
        assert!(pack_atlas(&tight).is_err());
    }

    #[test]
    fn slices_uniform_grid_and_alpha_islands() {
        let grid = slice_uniform_grid(64, 32, 32, 32, 0, 0).unwrap();
        assert_eq!(grid.len(), 2);
        let mask = [1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1];
        let islands = slice_alpha_islands(4, 3, &mask);
        assert_eq!(islands.len(), 2);
        assert_eq!(islands[0].width, 2);
        assert_eq!(islands[1].x, 2);
    }

    #[test]
    fn chroma_keys_erodes_and_trims_rgba8_sprites() {
        let w = 6u32;
        let h = 6u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let off = (y * w as usize + x) * 4;
                if (1..=4).contains(&x) && (1..=4).contains(&y) {
                    rgba[off..off + 4].copy_from_slice(&[220, 40, 40, 255]);
                } else {
                    rgba[off..off + 4].copy_from_slice(&[0, 255, 0, 255]);
                }
            }
        }
        let keyed = chroma_key_rgba8(w, h, &mut rgba, [0, 255, 0], 25, 1).unwrap();
        assert!(keyed > 20);
        let (tw, th, trimmed) = trim_rgba8_padding(w, h, &rgba, 0).unwrap();
        assert_eq!(tw, 2);
        assert_eq!(th, 2);
        assert_eq!(trimmed.len(), 2 * 2 * 4);
        assert_eq!(trimmed[0..4], [220, 40, 40, 255]);
    }
}
