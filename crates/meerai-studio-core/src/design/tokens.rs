use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RgbaColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl RgbaColor {
    pub fn to_hex(self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }

    pub fn to_flutter_argb(self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("Color(0x{a:02X}{r:02X}{g:02X}{b:02X})")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignTokenEntry {
    pub path: String,
    pub token_type: String,
    pub raw_value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<RgbaColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignTokenFile {
    #[serde(default = "default_dtcg_version")]
    pub spec_version: String,
    pub tokens: Vec<DesignTokenEntry>,
}

fn default_dtcg_version() -> String {
    "2025.10".to_string()
}

impl DesignTokenFile {
    pub fn resolve_color(&self, token_or_color: &str) -> Option<RgbaColor> {
        let trimmed = token_or_color.trim();
        if let Some(name) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            return self
                .tokens
                .iter()
                .find(|t| t.path == name)
                .and_then(|t| t.color);
        }
        if let Some(entry) = self.tokens.iter().find(|t| t.path == trimmed)
            && entry.color.is_some()
        {
            return entry.color;
        }
        parse_color(trimmed).ok()
    }
}

pub fn parse_design_tokens(raw: &str) -> Result<DesignTokenFile, KernelError> {
    let value: Value = parse_jsonc(raw)?;
    let obj = value
        .as_object()
        .ok_or_else(|| KernelError::Validation("DTCG tokens root must be an object".to_string()))?;
    let mut entries = Vec::new();
    let mut inherited_type = obj
        .get("$type")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    collect_dtcg_tokens(obj, "", inherited_type.take().as_deref(), &mut entries);
    Ok(DesignTokenFile {
        spec_version: default_dtcg_version(),
        tokens: entries,
    })
}

fn collect_dtcg_tokens(
    obj: &serde_json::Map<String, Value>,
    prefix: &str,
    inherited_type: Option<&str>,
    out: &mut Vec<DesignTokenEntry>,
) {
    let group_type = obj.get("$type").and_then(Value::as_str).or(inherited_type);
    if let Some(val) = obj.get("$value") {
        let token_type = group_type.unwrap_or("unknown").to_string();
        let raw_value = match val {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let color = if token_type == "color" {
            parse_dtcg_color_value(val).ok()
        } else {
            None
        };
        let description = obj
            .get("$description")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        out.push(DesignTokenEntry {
            path: prefix.to_string(),
            token_type,
            raw_value,
            color,
            description,
        });
        return;
    }

    let mut keys: Vec<&String> = obj.keys().filter(|k| !k.starts_with('$')).collect();
    keys.sort();
    for key in keys {
        if let Some(child) = obj.get(key).and_then(Value::as_object) {
            let next_path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            collect_dtcg_tokens(child, &next_path, group_type, out);
        }
    }
}

fn parse_dtcg_color_value(val: &Value) -> Result<RgbaColor, KernelError> {
    if let Some(s) = val.as_str() {
        return parse_color(s);
    }
    if let Some(obj) = val.as_object() {
        let color_space = obj
            .get("colorSpace")
            .and_then(Value::as_str)
            .unwrap_or("srgb");
        let comps = obj
            .get("components")
            .and_then(Value::as_array)
            .ok_or_else(|| KernelError::Validation("missing DTCG color components".to_string()))?;
        if comps.len() < 3 {
            return Err(KernelError::Validation(
                "DTCG color requires 3 components".to_string(),
            ));
        }
        let c0 = comps[0].as_f64().unwrap_or(0.0);
        let c1 = comps[1].as_f64().unwrap_or(0.0);
        let c2 = comps[2].as_f64().unwrap_or(0.0);
        let a = obj.get("alpha").and_then(Value::as_f64).unwrap_or(1.0);
        return match color_space {
            "oklch" => Ok(oklch_to_srgb(c0, c1, c2, a)),
            "display-p3" => Ok(display_p3_to_srgb(c0, c1, c2, a)),
            _ => Ok(RgbaColor {
                r: c0.clamp(0.0, 1.0),
                g: c1.clamp(0.0, 1.0),
                b: c2.clamp(0.0, 1.0),
                a: a.clamp(0.0, 1.0),
            }),
        };
    }
    Err(KernelError::Validation(
        "unsupported color value".to_string(),
    ))
}

pub fn parse_color(raw: &str) -> Result<RgbaColor, KernelError> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 || hex.len() == 8 {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| KernelError::Validation(format!("invalid hex color: {raw}")))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| KernelError::Validation(format!("invalid hex color: {raw}")))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| KernelError::Validation(format!("invalid hex color: {raw}")))?;
            let a = if hex.len() == 8 {
                u8::from_str_radix(&hex[6..8], 16)
                    .map_err(|_| KernelError::Validation(format!("invalid hex color: {raw}")))?
            } else {
                255
            };
            return Ok(RgbaColor {
                r: r as f64 / 255.0,
                g: g as f64 / 255.0,
                b: b as f64 / 255.0,
                a: a as f64 / 255.0,
            });
        }
    }
    if let Some(inner) = s
        .strip_prefix("oklch(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let (coords, alpha) = split_alpha(inner);
        let nums = parse_float_list(coords);
        if nums.len() >= 3 {
            let l = if nums[0] > 1.0 {
                nums[0] / 100.0
            } else {
                nums[0]
            };
            return Ok(oklch_to_srgb(l, nums[1], nums[2], alpha));
        }
    }
    if let Some(inner) = s
        .strip_prefix("color(display-p3")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let (coords, alpha) = split_alpha(inner);
        let nums = parse_float_list(coords);
        if nums.len() >= 3 {
            return Ok(display_p3_to_srgb(nums[0], nums[1], nums[2], alpha));
        }
    }
    Err(KernelError::Validation(format!(
        "unsupported color syntax: {raw}"
    )))
}

fn split_alpha(inner: &str) -> (&str, f64) {
    if let Some((left, right)) = inner.split_once('/') {
        let a = right
            .trim()
            .strip_suffix('%')
            .and_then(|p| p.parse::<f64>().ok().map(|v| v / 100.0))
            .or_else(|| right.trim().parse::<f64>().ok())
            .unwrap_or(1.0);
        (left, a.clamp(0.0, 1.0))
    } else {
        (inner, 1.0)
    }
}

fn parse_float_list(raw: &str) -> Vec<f64> {
    raw.split_whitespace()
        .filter_map(|tok| {
            let cleaned = tok
                .strip_suffix('%')
                .map(|p| (p, true))
                .unwrap_or((tok, false));
            let val = cleaned.0.parse::<f64>().ok()?;
            Some(if cleaned.1 { val / 100.0 } else { val })
        })
        .collect()
}

fn oklch_to_srgb(l: f64, c: f64, h_deg: f64, alpha: f64) -> RgbaColor {
    let h = h_deg.to_radians();
    let a = c * h.cos();
    let b = c * h.sin();
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;
    let lr = 4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3;
    let lg = -1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3;
    let lb = -0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701_0 * s3;
    RgbaColor {
        r: linear_to_srgb(lr),
        g: linear_to_srgb(lg),
        b: linear_to_srgb(lb),
        a: alpha.clamp(0.0, 1.0),
    }
}

fn display_p3_to_srgb(pr: f64, pg: f64, pb: f64, alpha: f64) -> RgbaColor {
    let lr_p3 = srgb_to_linear(pr);
    let lg_p3 = srgb_to_linear(pg);
    let lb_p3 = srgb_to_linear(pb);
    let lr = 1.224_940_1 * lr_p3 - 0.224_940_1 * lg_p3;
    let lg = -0.042_056_9 * lr_p3 + 1.042_056_9 * lg_p3;
    let lb = -0.019_637_6 * lr_p3 - 0.078_636_1 * lg_p3 + 1.098_273_7 * lb_p3;
    RgbaColor {
        r: linear_to_srgb(lr),
        g: linear_to_srgb(lg),
        b: linear_to_srgb(lb),
        a: alpha.clamp(0.0, 1.0),
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

pub fn relative_luminance(color: RgbaColor) -> f64 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

pub fn contrast_ratio(fg: RgbaColor, bg: RgbaColor) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn token_color_map(file: &DesignTokenFile) -> BTreeMap<String, RgbaColor> {
    let mut map = BTreeMap::new();
    for entry in &file.tokens {
        if let Some(color) = entry.color {
            map.insert(entry.path.clone(), color);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dtcg_2025_10_oklch_display_p3_and_contrast() {
        let raw = r##"{
            "color": {
                "$type": "color",
                "bg": { "$value": "#0B0F17" },
                "fg": { "$value": "oklch(0.95 0.01 240)" },
                "accent": { "$value": "color(display-p3 0.25 0.55 1.0)" }
            }
        }"##;
        let file = parse_design_tokens(raw).unwrap();
        assert_eq!(file.spec_version, "2025.10");
        assert_eq!(file.tokens.len(), 3);
        let bg = file.resolve_color("{color.bg}").unwrap();
        let fg = file.resolve_color("{color.fg}").unwrap();
        assert!(contrast_ratio(fg, bg) > 10.0);
        assert!(file.resolve_color("{color.accent}").is_some());
    }
}
