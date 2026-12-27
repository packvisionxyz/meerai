use meerai_studio_core::kernel::MAX_TEXTURE_PX;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn read_u32_be(bytes: &[u8]) -> Result<u32, String> {
    let arr: [u8; 4] = bytes
        .try_into()
        .map_err(|_| "truncated PNG u32 field".to_string())?;
    Ok(u32::from_be_bytes(arr))
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn samples_at_bit_depth(row: &[u8], bit_depth: u8, width: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width);
    match bit_depth {
        1 => {
            for i in 0..width {
                let byte = row[i / 8];
                let shift = 7 - (i % 8);
                out.push((byte >> shift) & 0x01);
            }
        }
        2 => {
            for i in 0..width {
                let byte = row[i / 4];
                let shift = 6 - ((i % 4) * 2);
                out.push((byte >> shift) & 0x03);
            }
        }
        4 => {
            for i in 0..width {
                let byte = row[i / 2];
                let shift = if i % 2 == 0 { 4 } else { 0 };
                out.push((byte >> shift) & 0x0F);
            }
        }
        _ => out.extend_from_slice(&row[..width.min(row.len())]),
    }
    out
}

pub fn decode_png_rgba8(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if bytes.len() < 33 || bytes[..8] != PNG_SIGNATURE {
        return Err("invalid PNG signature".to_string());
    }
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut seen_ihdr = false;
    let mut seen_iend = false;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat = Vec::new();

    while pos + 8 <= bytes.len() {
        let len = read_u32_be(&bytes[pos..pos + 4])? as usize;
        pos += 4;
        let chunk_type = &bytes[pos..pos + 4];
        pos += 4;
        let end = pos
            .checked_add(len)
            .and_then(|v| v.checked_add(4))
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if end > bytes.len() {
            return Err("truncated PNG chunk".to_string());
        }
        let data = &bytes[pos..pos + len];
        pos = end;

        match chunk_type {
            b"IHDR" => {
                if seen_ihdr || data.len() != 13 {
                    return Err("invalid PNG IHDR chunk".to_string());
                }
                width = read_u32_be(&data[0..4])?;
                height = read_u32_be(&data[4..8])?;
                bit_depth = data[8];
                color_type = data[9];
                let compression = data[10];
                let filter = data[11];
                let interlace = data[12];
                if width == 0 || height == 0 {
                    return Err("PNG dimensions must be positive".to_string());
                }
                if width > MAX_TEXTURE_PX || height > MAX_TEXTURE_PX {
                    return Err(format!(
                        "PNG dimensions {width}x{height} exceed MAX_TEXTURE_PX ({MAX_TEXTURE_PX})"
                    ));
                }
                if compression != 0 || filter != 0 {
                    return Err("unsupported PNG compression or filter method".to_string());
                }
                if interlace != 0 {
                    return Err("interlaced PNG is not supported".to_string());
                }
                let valid_depth = match color_type {
                    0 => matches!(bit_depth, 1 | 2 | 4 | 8),
                    2 | 4 | 6 => bit_depth == 8,
                    3 => matches!(bit_depth, 1 | 2 | 4 | 8),
                    _ => false,
                };
                if !valid_depth {
                    return Err(format!(
                        "unsupported PNG color_type={color_type} bit_depth={bit_depth}"
                    ));
                }
                seen_ihdr = true;
            }
            b"PLTE" => {
                if !data.len().is_multiple_of(3) {
                    return Err("invalid PNG PLTE chunk length".to_string());
                }
                palette.clear();
                for entry in data.as_chunks::<3>().0 {
                    palette.push(*entry);
                }
            }
            b"tRNS" => {
                trns = data.to_vec();
            }
            b"IDAT" => {
                idat.extend_from_slice(data);
            }
            b"IEND" => {
                seen_iend = true;
                break;
            }
            _ => {}
        }
    }

    if !seen_ihdr || !seen_iend || idat.is_empty() {
        return Err("incomplete PNG stream".to_string());
    }

    let w = width as usize;
    let h = height as usize;
    let channels: usize = match color_type {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err(format!("unsupported PNG color_type={color_type}")),
    };
    let bits_per_pixel = channels * (bit_depth as usize);
    let bpp = bits_per_pixel.div_ceil(8);
    let stride = w
        .checked_mul(bits_per_pixel)
        .map(|b| b.div_ceil(8))
        .ok_or_else(|| "PNG row stride overflow".to_string())?;
    let expected_raw = (stride + 1)
        .checked_mul(h)
        .ok_or_else(|| "PNG raw buffer overflow".to_string())?;
    let limit = expected_raw
        .checked_add(1024)
        .ok_or_else(|| "PNG decompression limit overflow".to_string())?;

    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&idat, limit)
        .map_err(|e| format!("PNG zlib inflate failed: {e:?}"))?;
    if raw.len() < expected_raw {
        return Err("PNG decompressed data shorter than expected".to_string());
    }

    let mut prev = vec![0u8; stride];
    let mut curr = vec![0u8; stride];
    let out_len = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| "PNG RGBA8 output overflow".to_string())?;
    let mut rgba = Vec::with_capacity(out_len);

    for y in 0..h {
        let row_start = y * (stride + 1);
        let filter_type = raw[row_start];
        let src = &raw[row_start + 1..row_start + 1 + stride];
        match filter_type {
            0 => curr.copy_from_slice(src),
            1 => {
                for x in 0..stride {
                    let left = if x >= bpp { curr[x - bpp] } else { 0 };
                    curr[x] = src[x].wrapping_add(left);
                }
            }
            2 => {
                for x in 0..stride {
                    curr[x] = src[x].wrapping_add(prev[x]);
                }
            }
            3 => {
                for x in 0..stride {
                    let left = if x >= bpp { curr[x - bpp] } else { 0 };
                    let avg = ((left as u16 + prev[x] as u16) / 2) as u8;
                    curr[x] = src[x].wrapping_add(avg);
                }
            }
            4 => {
                for x in 0..stride {
                    let left = if x >= bpp { curr[x - bpp] } else { 0 };
                    let up = prev[x];
                    let up_left = if x >= bpp { prev[x - bpp] } else { 0 };
                    curr[x] = src[x].wrapping_add(paeth(left, up, up_left));
                }
            }
            other => return Err(format!("unsupported PNG scanline filter {other}")),
        }

        match color_type {
            0 => {
                let scale = match bit_depth {
                    1 => 255u8,
                    2 => 85u8,
                    4 => 17u8,
                    _ => 1u8,
                };
                let trns_gray = if trns.len() >= 2 {
                    Some(u16::from_be_bytes([trns[0], trns[1]]) as u8)
                } else {
                    None
                };
                for s in samples_at_bit_depth(&curr, bit_depth, w) {
                    let v = s.saturating_mul(scale);
                    let a = if trns_gray == Some(s) { 0 } else { 255 };
                    rgba.extend_from_slice(&[v, v, v, a]);
                }
            }
            2 => {
                let trns_rgb = if trns.len() >= 6 {
                    Some([
                        u16::from_be_bytes([trns[0], trns[1]]) as u8,
                        u16::from_be_bytes([trns[2], trns[3]]) as u8,
                        u16::from_be_bytes([trns[4], trns[5]]) as u8,
                    ])
                } else {
                    None
                };
                for px in curr.as_chunks::<3>().0 {
                    let a = if trns_rgb == Some(*px) { 0 } else { 255 };
                    rgba.extend_from_slice(&[px[0], px[1], px[2], a]);
                }
            }
            3 => {
                if palette.is_empty() {
                    return Err("indexed PNG missing PLTE chunk".to_string());
                }
                for idx in samples_at_bit_depth(&curr, bit_depth, w) {
                    let rgb = palette.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx as usize).copied().unwrap_or(255);
                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
                }
            }
            4 => {
                for px in curr.as_chunks::<2>().0 {
                    rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            6 => {
                rgba.extend_from_slice(&curr[..w * 4]);
            }
            _ => unreachable!(),
        }

        std::mem::swap(&mut prev, &mut curr);
    }

    Ok((width, height, rgba))
}
