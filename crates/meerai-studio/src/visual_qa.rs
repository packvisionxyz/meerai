use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use meerai_core::ToolImage;
use meerai_studio_core::audio::{WavBuffer, decode_wav};
use meerai_studio_core::qa::resize_rgba8_bilinear;
use meerai_studio_render::encode_rgba8_png;

use crate::binaries::{find_binary_spec, resolve_binary_status};
use crate::sprite_png::decode_png_rgba8;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const MAX_INLINE_PNG_BYTES: usize = 2 * 1024 * 1024;
const MAX_RAW_TOOL_IMAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_FFMPEG_DECODED_BYTES: usize = 16 * 1024 * 1024;
const MAX_DOWNSCALE_EDGE: u32 = 1024;

pub fn resolve_project_ffmpeg(project_root: &Path, studio_data_dir: &Path) -> Option<PathBuf> {
    let spec = find_binary_spec("ffmpeg")?;
    let status = resolve_binary_status(project_root, Some(studio_data_dir), spec);
    status.resolved_path.map(PathBuf::from)
}

pub fn decode_image_file_rgba8(
    path: &Path,
    ffmpeg_path: Option<&Path>,
) -> Result<(u32, u32, Vec<u8>), String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    if bytes.len() >= 8 && bytes[..8] == PNG_SIGNATURE {
        return decode_png_rgba8(&bytes);
    }
    let Some(ffmpeg) = ffmpeg_path else {
        return Err(
            "non-PNG pixel decoding requires optional ffmpeg; install ffmpeg or pass a PNG file"
                .to_string(),
        );
    };
    let output = Command::new(ffmpeg)
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("image2pipe")
        .arg("-vcodec")
        .arg("png")
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("failed to invoke ffmpeg: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg image decode failed: {}", stderr.trim()));
    }
    if output.stdout.is_empty() || output.stdout.len() > MAX_FFMPEG_DECODED_BYTES {
        return Err("ffmpeg returned empty or oversized PNG output".to_string());
    }
    decode_png_rgba8(&output.stdout)
}

pub fn make_tool_image_from_png(png_bytes: &[u8], name: Option<String>) -> Option<ToolImage> {
    if png_bytes.is_empty() {
        return None;
    }
    let final_bytes = if png_bytes.len() <= MAX_INLINE_PNG_BYTES {
        png_bytes.to_vec()
    } else {
        let (w, h, rgba) = decode_png_rgba8(png_bytes).ok()?;
        let longest = w.max(h).max(1);
        let (nw, nh) = if longest > MAX_DOWNSCALE_EDGE {
            let scale = MAX_DOWNSCALE_EDGE as f64 / longest as f64;
            (
                ((w as f64 * scale).round() as u32).max(1),
                ((h as f64 * scale).round() as u32).max(1),
            )
        } else {
            (w, h)
        };
        let resized = resize_rgba8_bilinear(w, h, &rgba, nw, nh);
        let encoded = encode_rgba8_png(nw, nh, &resized);
        if encoded.len() > MAX_INLINE_PNG_BYTES {
            return None;
        }
        encoded
    };
    Some(ToolImage {
        mime_type: "image/png".to_string(),
        data_base64: BASE64.encode(&final_bytes),
        name,
    })
}

pub fn load_raw_tool_image(path: &Path, name: Option<String>) -> Result<ToolImage, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let mime_type = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return Err(format!("unsupported image format '.{ext}'")),
    };
    let bytes = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    if bytes.is_empty() {
        return Err("image file is empty".to_string());
    }
    if bytes.len() > MAX_RAW_TOOL_IMAGE_BYTES {
        if mime_type == "image/png"
            && let Some(img) = make_tool_image_from_png(&bytes, name.clone())
        {
            return Ok(img);
        }
        return Err(format!(
            "image exceeds inline limit ({} bytes > {MAX_RAW_TOOL_IMAGE_BYTES})",
            bytes.len()
        ));
    }
    Ok(ToolImage {
        mime_type: mime_type.to_string(),
        data_base64: BASE64.encode(&bytes),
        name,
    })
}

pub fn decode_wav_or_ffmpeg(path: &Path, ffmpeg_path: Option<&Path>) -> Result<WavBuffer, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "wav" {
        let bytes =
            fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        return decode_wav(&bytes).map_err(|e| e.to_string());
    }
    let Some(ffmpeg) = ffmpeg_path else {
        return Err(
            "non-WAV decoding requires optional ffmpeg; convert to .wav or install ffmpeg"
                .to_string(),
        );
    };
    let output = Command::new(ffmpeg)
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-f")
        .arg("wav")
        .arg("-acodec")
        .arg("pcm_s16le")
        .arg("-ar")
        .arg("44100")
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("failed to invoke ffmpeg: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg audio decode failed: {}", stderr.trim()));
    }
    if output.stdout.is_empty() || output.stdout.len() > MAX_FFMPEG_DECODED_BYTES {
        return Err("ffmpeg returned empty or oversized WAV output".to_string());
    }
    decode_wav(&output.stdout).map_err(|e| e.to_string())
}
