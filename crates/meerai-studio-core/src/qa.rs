use serde::{Deserialize, Serialize};

use crate::extended::PixelDiffBox;
use crate::kernel::KernelError;

const TILE_SIZE: usize = 64;
const MIN_FLICKER_FRAMES: usize = 4;
const MIN_FRAME_TIME_SAMPLES: usize = 20;
const JITTER_TOLERANCE: f64 = 1.1;
const MAX_COMPARE_DIM: u32 = 512;
const MAX_DIFF_PANEL_W: u32 = 320;
const MAX_ONION_FRAMES: usize = 12;
const MAX_ONION_DIM: u32 = 512;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlickerHotspot {
    pub tile_x: u32,
    pub tile_y: u32,
    pub reversal_pct: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualPopEvent {
    pub step_index: usize,
    pub tile_x: u32,
    pub tile_y: u32,
    pub delta_above_median: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlickerAnalysisReport {
    pub frame_count: usize,
    pub width: u32,
    pub height: u32,
    pub luma_threshold: f32,
    pub flickering_pixel_pct: f64,
    pub hotspots: Vec<FlickerHotspot>,
    pub pops: Vec<VisualPopEvent>,
    pub pass: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameTimeHitch {
    pub frame_index: usize,
    pub at_seconds: f64,
    pub ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameTimeReport {
    pub pass: bool,
    pub reasons: Vec<String>,
    pub target_fps: f64,
    pub budget_ms: f64,
    pub frames: usize,
    pub seconds: f64,
    pub average_fps: f64,
    pub one_percent_low_fps: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub over_budget_pct: f64,
    pub hitches: Vec<FrameTimeHitch>,
}

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn round3(val: f64) -> f64 {
    (val * 1000.0).round() / 1000.0
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let at = (sorted.len() - 1) as f64 * q;
    let low = at.floor() as usize;
    let high = at.ceil() as usize;
    let frac = at - low as f64;
    sorted[low] + (sorted[high] - sorted[low]) * frac
}

pub fn rgba8_to_luma(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 4);
    for px in rgba.as_chunks::<4>().0 {
        let l = 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]);
        out.push(l.round().clamp(0.0, 255.0) as u8);
    }
    out
}

fn tile_means(
    width: usize,
    height: usize,
    tile_rows: usize,
    tile_cols: usize,
    values: &[f32],
) -> Vec<f64> {
    let mut sums = vec![0.0f64; tile_rows * tile_cols];
    let mut counts = vec![0usize; tile_rows * tile_cols];
    for y in 0..height {
        let tr = y / TILE_SIZE;
        let row_off = y * width;
        for x in 0..width {
            let tc = x / TILE_SIZE;
            let idx = tr * tile_cols + tc;
            sums[idx] += f64::from(values[row_off + x]);
            counts[idx] += 1;
        }
    }
    sums.into_iter()
        .zip(counts)
        .map(|(s, c)| if c > 0 { s / c as f64 } else { 0.0 })
        .collect()
}

pub fn analyze_luma_frame_burst(
    width: u32,
    height: u32,
    frames_luma: &[Vec<u8>],
    luma_threshold: f32,
) -> Result<FlickerAnalysisReport, KernelError> {
    if frames_luma.len() < MIN_FLICKER_FRAMES {
        return Err(KernelError::Validation(format!(
            "flicker analysis requires at least {MIN_FLICKER_FRAMES} frames"
        )));
    }
    if width == 0 || height == 0 {
        return Err(KernelError::Validation(
            "frame dimensions must be positive".to_string(),
        ));
    }
    let w = width as usize;
    let h = height as usize;
    let pixel_count = w
        .checked_mul(h)
        .ok_or_else(|| KernelError::Validation("frame dimensions overflow".to_string()))?;
    for (idx, frame) in frames_luma.iter().enumerate() {
        if frame.len() != pixel_count {
            return Err(KernelError::Validation(format!(
                "frame {idx} has {} pixels, expected {pixel_count}",
                frame.len()
            )));
        }
    }
    let threshold = if luma_threshold.is_finite() && luma_threshold >= 0.0 {
        luma_threshold
    } else {
        12.0
    };

    let tile_rows = h.div_ceil(TILE_SIZE);
    let tile_cols = w.div_ceil(TILE_SIZE);
    let tile_count = tile_rows * tile_cols;

    let mut reversals = vec![0u32; pixel_count];
    let mut last_visible_delta = vec![0.0f32; pixel_count];
    let mut age = vec![0u32; pixel_count];
    let mut abs_delta_buf = vec![0.0f32; pixel_count];
    let mut step_tile_changes: Vec<Vec<f64>> = Vec::with_capacity(frames_luma.len() - 1);

    let first_frame = &frames_luma[0];
    let second_frame = &frames_luma[1];
    for i in 0..pixel_count {
        let diff = f32::from(second_frame[i]) - f32::from(first_frame[i]);
        abs_delta_buf[i] = diff.abs();
        if diff.abs() > threshold {
            last_visible_delta[i] = diff;
        }
    }
    step_tile_changes.push(tile_means(w, h, tile_rows, tile_cols, &abs_delta_buf));

    for idx in 2..frames_luma.len() {
        let prev = &frames_luma[idx - 1];
        let next = &frames_luma[idx];
        for i in 0..pixel_count {
            let diff = f32::from(next[i]) - f32::from(prev[i]);
            abs_delta_buf[i] = diff.abs();
            let visible = diff.abs() > threshold;
            age[i] = age[i].saturating_add(1);
            if visible && last_visible_delta[i] * diff < 0.0 && age[i] <= 2 {
                reversals[i] = reversals[i].saturating_add(1);
            }
            if visible {
                last_visible_delta[i] = diff;
                age[i] = 0;
            }
        }
        step_tile_changes.push(tile_means(w, h, tile_rows, tile_cols, &abs_delta_buf));
    }

    let denom = (frames_luma.len() - 2) as f64;
    let mut rates = vec![0.0f32; pixel_count];
    let mut flickering_pixels = 0usize;
    for i in 0..pixel_count {
        if reversals[i] >= 2 {
            rates[i] = (reversals[i] as f64 / denom) as f32;
            flickering_pixels += 1;
        }
    }
    let flickering_pixel_pct = round3(100.0 * flickering_pixels as f64 / pixel_count as f64);

    let mean_rates = tile_means(w, h, tile_rows, tile_cols, &rates);
    let mut ranked_tiles: Vec<(usize, f64)> = mean_rates
        .into_iter()
        .enumerate()
        .filter(|(_, rate)| *rate > 0.005)
        .collect();
    ranked_tiles.sort_by(|a, b| b.1.total_cmp(&a.1));
    let hotspots: Vec<FlickerHotspot> = ranked_tiles
        .into_iter()
        .take(5)
        .map(|(tile_idx, rate)| {
            let tr = tile_idx / tile_cols;
            let tc = tile_idx % tile_cols;
            FlickerHotspot {
                tile_x: (tc * TILE_SIZE) as u32,
                tile_y: (tr * TILE_SIZE) as u32,
                reversal_pct: round2(rate * 100.0),
            }
        })
        .collect();

    let mut tile_medians = vec![0.0f64; tile_count];
    let mut col_vals = Vec::with_capacity(step_tile_changes.len());
    for t in 0..tile_count {
        col_vals.clear();
        for step in &step_tile_changes {
            col_vals.push(step[t]);
        }
        col_vals.sort_by(f64::total_cmp);
        tile_medians[t] = quantile(&col_vals, 0.5);
    }

    let mut pops: Vec<VisualPopEvent> = Vec::new();
    for (step_index, step) in step_tile_changes.iter().enumerate() {
        for (t, &change) in step.iter().enumerate() {
            let normal = tile_medians[t];
            if change > 4.0 * normal + 3.0 {
                let tr = t / tile_cols;
                let tc = t % tile_cols;
                pops.push(VisualPopEvent {
                    step_index,
                    tile_x: (tc * TILE_SIZE) as u32,
                    tile_y: (tr * TILE_SIZE) as u32,
                    delta_above_median: round2(change - normal),
                });
            }
        }
    }
    pops.sort_by(|a, b| b.delta_above_median.total_cmp(&a.delta_above_median));
    pops.truncate(5);

    let pass = hotspots.is_empty() && pops.is_empty();
    Ok(FlickerAnalysisReport {
        frame_count: frames_luma.len(),
        width,
        height,
        luma_threshold: threshold,
        flickering_pixel_pct,
        hotspots,
        pops,
        pass,
    })
}

pub fn grade_frame_times(
    frames_ms: &[f64],
    target_fps: f64,
    warmup_sec: f64,
) -> Result<FrameTimeReport, KernelError> {
    if !target_fps.is_finite() || target_fps <= 0.0 {
        return Err(KernelError::Validation(
            "target_fps must be finite and positive".to_string(),
        ));
    }
    if !warmup_sec.is_finite() || warmup_sec < 0.0 {
        return Err(KernelError::Validation(
            "warmup_sec must be finite and non-negative".to_string(),
        ));
    }
    let budget_ms = 1000.0 / target_fps;
    let warmup_ms = warmup_sec * 1000.0;
    let mut keep: Vec<(usize, f64, f64)> = Vec::new();
    let mut clock_ms = 0.0f64;
    for (i, &ms) in frames_ms.iter().enumerate() {
        if !ms.is_finite() || ms <= 0.0 {
            continue;
        }
        clock_ms += ms;
        if clock_ms > warmup_ms {
            keep.push((i, clock_ms / 1000.0, ms));
        }
    }
    if keep.len() < MIN_FRAME_TIME_SAMPLES {
        return Err(KernelError::Validation(format!(
            "need at least {MIN_FRAME_TIME_SAMPLES} usable frame-time samples, got {}",
            keep.len()
        )));
    }

    let mut sorted: Vec<f64> = keep.iter().map(|(_, _, ms)| *ms).collect();
    sorted.sort_by(f64::total_cmp);
    let p50 = quantile(&sorted, 0.5);
    let p95 = quantile(&sorted, 0.95);
    let p99 = quantile(&sorted, 0.99);
    let max_ms = *sorted.last().unwrap_or(&0.0);
    let total_ms: f64 = sorted.iter().sum();
    let mean_ms = total_ms / sorted.len() as f64;
    let slow_count = ((sorted.len() as f64 / 100.0).round() as usize).max(1);
    let slowest_mean: f64 =
        sorted[sorted.len() - slow_count..].iter().sum::<f64>() / slow_count as f64;
    let over_budget_count = sorted
        .iter()
        .filter(|&&ms| ms > budget_ms * JITTER_TOLERANCE)
        .count();

    let mut hitches: Vec<FrameTimeHitch> = keep
        .iter()
        .filter(|(_, _, ms)| *ms > 1.6 * budget_ms && *ms > 1.6 * p50)
        .map(|&(frame_index, at_seconds, ms)| FrameTimeHitch {
            frame_index,
            at_seconds: round2(at_seconds),
            ms: round2(ms),
        })
        .collect();
    hitches.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    hitches.truncate(10);

    let mut reasons = Vec::new();
    if p99 > budget_ms * JITTER_TOLERANCE {
        reasons.push(format!(
            "p99 {:.2} ms is over the {:.2} ms budget",
            p99, budget_ms
        ));
    }
    if !hitches.is_empty() {
        reasons.push(format!(
            "{} hitch(es): frames that missed their slot",
            hitches.len()
        ));
    }

    Ok(FrameTimeReport {
        pass: reasons.is_empty(),
        reasons,
        target_fps,
        budget_ms: round2(budget_ms),
        frames: keep.len(),
        seconds: round2(total_ms / 1000.0),
        average_fps: (10000.0 / mean_ms).round() / 10.0,
        one_percent_low_fps: (10000.0 / slowest_mean).round() / 10.0,
        p50_ms: round2(p50),
        p95_ms: round2(p95),
        p99_ms: round2(p99),
        max_ms: round2(max_ms),
        over_budget_pct: round2(100.0 * over_budget_count as f64 / sorted.len() as f64),
        hitches,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelHealthReport {
    pub width: u32,
    pub height: u32,
    pub pass: bool,
    pub non_background_ratio: f64,
    pub near_black_ratio: f64,
    pub near_white_ratio: f64,
    pub border_black_ratio: f64,
    #[serde(default)]
    pub largest_dark_block_ratio: f64,
    pub luminance_mean: f64,
    pub luminance_stddev: f64,
    pub saturation_mean: f64,
    pub unique_color_bins: u32,
    pub shannon_entropy_bits: f64,
    pub edge_density: f64,
    pub edge_jaggedness_ratio: f64,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageCropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasHudRect {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default = "default_true")]
    pub interactive: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpatialEntityBox {
    pub id: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    #[serde(default)]
    pub grounded: bool,
    #[serde(default, alias = "groundY")]
    pub ground_y: f64,
    #[serde(default)]
    pub trigger: bool,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default, alias = "allowedOverlaps")]
    pub allowed_overlaps: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialFindingKind {
    SmallTouchTarget,
    HudOverlap,
    HudOcclusion,
    FloatingEntity,
    ClippingOverlap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialSeverity {
    Minor,
    Major,
    Blocker,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialAuditFinding {
    pub kind: SpatialFindingKind,
    pub severity: SpatialSeverity,
    pub entity_ids: Vec<String>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpatialSceneReport {
    pub pass: bool,
    pub entity_count: usize,
    pub hud_rect_count: usize,
    pub small_hud_targets: usize,
    pub hud_overlap_pairs: usize,
    pub hud_occlusion_ratio: f64,
    pub floating_entities: usize,
    pub clipping_pairs: usize,
    pub findings: Vec<SpatialAuditFinding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualCompareReport {
    pub baseline_width: u32,
    pub baseline_height: u32,
    pub candidate_width: u32,
    pub candidate_height: u32,
    pub compared_width: u32,
    pub compared_height: u32,
    pub resampled: bool,
    pub threshold: u8,
    pub changed_pixel_pct: f64,
    pub mean_abs_error: f64,
    pub psnr_db: f64,
    pub ssim: f64,
    pub luminance_delta: f64,
    pub saturation_delta: f64,
    pub palette_l1_distance: f64,
    pub bounding_box: Option<PixelDiffBox>,
    pub baseline_health: PixelHealthReport,
    pub candidate_health: PixelHealthReport,
}

fn validate_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<(), KernelError> {
    if width == 0 || height == 0 {
        return Err(KernelError::Validation(
            "image dimensions must be positive".to_string(),
        ));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| KernelError::Validation("image dimensions overflow".to_string()))?;
    if rgba.len() != expected {
        return Err(KernelError::Validation(format!(
            "RGBA8 buffer has {} bytes, expected {expected}",
            rgba.len()
        )));
    }
    Ok(())
}

fn round4(val: f64) -> f64 {
    (val * 10000.0).round() / 10000.0
}

fn pixel_luma_f64(r: u8, g: u8, b: u8) -> f64 {
    0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)
}

fn dominant_border_rgb(width: usize, height: usize, rgba: &[u8]) -> [u8; 3] {
    let mut counts = std::collections::HashMap::<[u8; 3], usize>::new();
    let step_x = (width / 32).max(1);
    let step_y = (height / 32).max(1);
    let mut record = |x: usize, y: usize| {
        let i = (y * width + x) * 4;
        let bin = [rgba[i] & 0xF0, rgba[i + 1] & 0xF0, rgba[i + 2] & 0xF0];
        *counts.entry(bin).or_insert(0) += 1;
    };
    for x in (0..width).step_by(step_x) {
        record(x, 0);
        record(x, height - 1);
    }
    for y in (0..height).step_by(step_y) {
        record(0, y);
        record(width - 1, y);
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(rgb, _)| rgb)
        .unwrap_or([0, 0, 0])
}

pub fn analyze_rgba8_pixel_health(
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<PixelHealthReport, KernelError> {
    validate_rgba8(width, height, rgba)?;
    let w = width as usize;
    let h = height as usize;
    let total = w * h;
    let bg = dominant_border_rgb(w, h, rgba);
    let border_x = (w / 10).max(1);
    let border_y = (h / 10).max(1);

    let mut non_bg = 0usize;
    let mut near_black = 0usize;
    let mut near_white = 0usize;
    let mut border_total = 0usize;
    let mut border_black = 0usize;
    let mut luma_sum = 0.0f64;
    let mut luma_sq_sum = 0.0f64;
    let mut sat_sum = 0.0f64;
    let mut bins = vec![false; 4096];
    let mut luma_hist = [0usize; 64];
    let mut luma = Vec::with_capacity(total);

    for y in 0..h {
        let on_border_y = y < border_y || y >= h.saturating_sub(border_y);
        for x in 0..w {
            let i = (y * w + x) * 4;
            let (r, g, b) = (rgba[i], rgba[i + 1], rgba[i + 2]);
            let dr = r.abs_diff(bg[0]);
            let dg = g.abs_diff(bg[1]);
            let db = b.abs_diff(bg[2]);
            if dr.max(dg).max(db) > 12 {
                non_bg += 1;
            }
            let y_val = pixel_luma_f64(r, g, b);
            luma.push(y_val);
            luma_sum += y_val;
            luma_sq_sum += y_val * y_val;
            if y_val < 10.0 {
                near_black += 1;
            }
            if y_val > 245.0 {
                near_white += 1;
            }
            if on_border_y || x < border_x || x >= w.saturating_sub(border_x) {
                border_total += 1;
                if y_val < 10.0 {
                    border_black += 1;
                }
            }
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            if max_c > 0 {
                sat_sum += f64::from(max_c - min_c) / f64::from(max_c);
            }
            let bin = (((r >> 4) as usize) << 8) | (((g >> 4) as usize) << 4) | ((b >> 4) as usize);
            bins[bin] = true;
            let lbin = ((y_val / 4.0) as usize).min(63);
            luma_hist[lbin] += 1;
        }
    }

    let total_f = total as f64;
    let non_background_ratio = non_bg as f64 / total_f;
    let near_black_ratio = near_black as f64 / total_f;
    let near_white_ratio = near_white as f64 / total_f;
    let border_black_ratio = if border_total > 0 {
        border_black as f64 / border_total as f64
    } else {
        0.0
    };
    let luminance_mean = luma_sum / total_f;
    let variance = (luma_sq_sum / total_f - luminance_mean * luminance_mean).max(0.0);
    let luminance_stddev = variance.sqrt();
    let saturation_mean = sat_sum / total_f;
    let unique_color_bins = bins.iter().filter(|&&b| b).count() as u32;
    let shannon_entropy_bits = luma_hist
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / total_f;
            -p * p.log2()
        })
        .sum::<f64>();

    let mut edge_count = 0usize;
    let mut jagged_count = 0usize;
    let mut interior_total = 0usize;
    if w >= 3 && h >= 3 {
        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                interior_total += 1;
                let tl = luma[(y - 1) * w + (x - 1)];
                let tc = luma[(y - 1) * w + x];
                let tr = luma[(y - 1) * w + (x + 1)];
                let ml = luma[y * w + (x - 1)];
                let mc = luma[y * w + x];
                let mr = luma[y * w + (x + 1)];
                let bl = luma[(y + 1) * w + (x - 1)];
                let bc = luma[(y + 1) * w + x];
                let br = luma[(y + 1) * w + (x + 1)];
                let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
                let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
                if (gx * gx + gy * gy).sqrt() > 32.0 {
                    edge_count += 1;
                }
                let h_spike =
                    (mc - ml) * (mc - mr) > 0.0 && (mc - ml).abs() > 48.0 && (mc - mr).abs() > 48.0;
                let v_spike =
                    (mc - tc) * (mc - bc) > 0.0 && (mc - tc).abs() > 48.0 && (mc - bc).abs() > 48.0;
                if h_spike || v_spike {
                    jagged_count += 1;
                }
            }
        }
    }
    let edge_density = if interior_total > 0 {
        edge_count as f64 / interior_total as f64
    } else {
        0.0
    };
    let edge_jaggedness_ratio = if interior_total > 0 {
        jagged_count as f64 / interior_total as f64
    } else {
        0.0
    };

    let mut warnings = Vec::new();
    let mut hard_fail = false;
    if unique_color_bins <= 3 {
        hard_fail = true;
        warnings.push(format!("flat frame: only {unique_color_bins} color bins"));
    }
    if shannon_entropy_bits < 0.8 {
        hard_fail = true;
        warnings.push(format!(
            "low entropy: {shannon_entropy_bits:.2} bits (blank or blown out)"
        ));
    }
    if luminance_mean < 12.0 {
        hard_fail = true;
        warnings.push(format!(
            "frame too dark: luminance_mean {luminance_mean:.1}"
        ));
    }
    if luminance_mean > 245.0 {
        hard_fail = true;
        warnings.push(format!(
            "frame blown out: luminance_mean {luminance_mean:.1}"
        ));
    }
    if non_background_ratio < 0.05 {
        hard_fail = true;
        warnings.push(format!(
            "mostly background: non_background_ratio {:.3}",
            non_background_ratio
        ));
    }
    if near_black_ratio > 0.25 {
        warnings.push(format!(
            "large near-black area: {:.1}%",
            near_black_ratio * 100.0
        ));
    }
    if border_black_ratio > 0.25 {
        warnings.push(format!(
            "black void on outer border: {:.1}%",
            border_black_ratio * 100.0
        ));
    }
    if saturation_mean < 0.12 {
        warnings.push(format!(
            "desaturated frame: saturation_mean {saturation_mean:.3}"
        ));
    }
    if edge_density < 0.005 {
        warnings.push(format!("very low edge density: {edge_density:.4}"));
    }
    if edge_jaggedness_ratio > 0.06 {
        warnings.push(format!(
            "high 1px aliasing/z-fighting speckle ratio: {:.1}%",
            edge_jaggedness_ratio * 100.0
        ));
    }

    let largest_dark_block_ratio = compute_largest_dark_block_ratio(w, h, &luma);
    if largest_dark_block_ratio > 0.18 {
        warnings.push(format!(
            "large contiguous dark void region: {:.1}%",
            largest_dark_block_ratio * 100.0
        ));
    }

    Ok(PixelHealthReport {
        width,
        height,
        pass: !hard_fail,
        non_background_ratio: round4(non_background_ratio),
        near_black_ratio: round4(near_black_ratio),
        near_white_ratio: round4(near_white_ratio),
        border_black_ratio: round4(border_black_ratio),
        largest_dark_block_ratio: round4(largest_dark_block_ratio),
        luminance_mean: round2(luminance_mean),
        luminance_stddev: round2(luminance_stddev),
        saturation_mean: round4(saturation_mean),
        unique_color_bins,
        shannon_entropy_bits: round3(shannon_entropy_bits),
        edge_density: round4(edge_density),
        edge_jaggedness_ratio: round4(edge_jaggedness_ratio),
        warnings,
    })
}

fn compute_largest_dark_block_ratio(width: usize, height: usize, luma: &[f64]) -> f64 {
    const GRID: usize = 16;
    let mut dark = [false; GRID * GRID];
    for gy in 0..GRID {
        let y0 = gy * height / GRID;
        let y1 = ((gy + 1) * height / GRID).max(y0 + 1).min(height);
        for gx in 0..GRID {
            let x0 = gx * width / GRID;
            let x1 = ((gx + 1) * width / GRID).max(x0 + 1).min(width);
            let mut sum = 0.0f64;
            let mut count = 0usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += luma[y * width + x];
                    count += 1;
                }
            }
            if count > 0 && sum / (count as f64) < 12.0 {
                dark[gy * GRID + gx] = true;
            }
        }
    }
    let mut visited = [false; GRID * GRID];
    let mut best = 0usize;
    let mut queue = std::collections::VecDeque::new();
    for start in 0..(GRID * GRID) {
        if !dark[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        queue.push_back(start);
        let mut size = 0usize;
        while let Some(idx) = queue.pop_front() {
            size += 1;
            let gx = idx % GRID;
            let gy = idx / GRID;
            for (nx, ny) in [
                (gx.wrapping_sub(1), gy),
                (gx + 1, gy),
                (gx, gy.wrapping_sub(1)),
                (gx, gy + 1),
            ] {
                if nx < GRID && ny < GRID {
                    let ni = ny * GRID + nx;
                    if dark[ni] && !visited[ni] {
                        visited[ni] = true;
                        queue.push_back(ni);
                    }
                }
            }
        }
        best = best.max(size);
    }
    best as f64 / (GRID * GRID) as f64
}

pub fn crop_rgba8(
    src_w: u32,
    src_h: u32,
    src: &[u8],
    crop: ImageCropRect,
) -> Result<(u32, u32, Vec<u8>), KernelError> {
    validate_rgba8(src_w, src_h, src)?;
    if crop.width == 0 || crop.height == 0 {
        return Err(KernelError::Validation(
            "crop width and height must be positive".to_string(),
        ));
    }
    if crop.x >= src_w || crop.y >= src_h {
        return Err(KernelError::Validation(format!(
            "crop origin ({}, {}) outside {}x{} image",
            crop.x, crop.y, src_w, src_h
        )));
    }
    let cw = crop.width.min(src_w - crop.x);
    let ch = crop.height.min(src_h - crop.y);
    let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
    for row in 0..ch as usize {
        let srow = ((crop.y as usize + row) * src_w as usize + crop.x as usize) * 4;
        let drow = row * cw as usize * 4;
        let len = cw as usize * 4;
        out[drow..drow + len].copy_from_slice(&src[srow..srow + len]);
    }
    Ok((cw, ch, out))
}

fn blend_pixel_rgba8(buf: &mut [u8], bw: u32, bh: u32, x: u32, y: u32, rgb: [u8; 3], alpha: f32) {
    if x >= bw || y >= bh {
        return;
    }
    let i = ((y * bw + x) * 4) as usize;
    if i + 3 >= buf.len() {
        return;
    }
    let inv = 1.0 - alpha;
    buf[i] = (f32::from(buf[i]) * inv + f32::from(rgb[0]) * alpha).round() as u8;
    buf[i + 1] = (f32::from(buf[i + 1]) * inv + f32::from(rgb[1]) * alpha).round() as u8;
    buf[i + 2] = (f32::from(buf[i + 2]) * inv + f32::from(rgb[2]) * alpha).round() as u8;
    buf[i + 3] = 255;
}

pub fn draw_coordinate_grid_overlay_rgba8(width: u32, height: u32, rgba: &mut [u8]) {
    if width < 24 || height < 24 || rgba.len() < (width * height * 4) as usize {
        return;
    }
    const COLS: u32 = 6;
    const ROWS: u32 = 4;
    let line_rgb = [120u8, 224, 255];
    for c in 1..COLS {
        let x = c * width / COLS;
        for y in 0..height {
            blend_pixel_rgba8(rgba, width, height, x, y, line_rgb, 0.35);
        }
    }
    for r in 1..ROWS {
        let y = r * height / ROWS;
        for x in 0..width {
            blend_pixel_rgba8(rgba, width, height, x, y, line_rgb, 0.35);
        }
    }
    for r in 0..ROWS {
        let y0 = r * height / ROWS + 4;
        for c in 0..COLS {
            let x0 = c * width / COLS + 4;
            let col_ch = (b'A' + c as u8) as char;
            let label = format!("{col_ch}{}", r + 1);
            for py in y0..(y0 + 10).min(height) {
                for px in x0..(x0 + 16).min(width) {
                    blend_pixel_rgba8(rgba, width, height, px, py, [10, 14, 22], 0.65);
                }
            }
            draw_ascii_text_rgba8(
                rgba,
                width,
                height,
                x0 + 2,
                y0 + 2,
                &label,
                [255, 232, 132],
                1,
            );
        }
    }
    for c in 0..COLS {
        let x0 = c * width / COLS;
        if x0 + 28 < width && x0 > 0 {
            draw_ascii_text_rgba8(
                rgba,
                width,
                height,
                x0 + 2,
                height.saturating_sub(10),
                &x0.to_string(),
                [200, 220, 240],
                1,
            );
        }
    }
    for r in 0..ROWS {
        let y0 = r * height / ROWS;
        if y0 + 12 < height && y0 > 0 {
            draw_ascii_text_rgba8(
                rgba,
                width,
                height,
                width.saturating_sub(28),
                y0 + 2,
                &y0.to_string(),
                [200, 220, 240],
                1,
            );
        }
    }
}

pub fn audit_spatial_scene(
    viewport_w: f64,
    viewport_h: f64,
    payload: &serde_json::Value,
) -> SpatialSceneReport {
    let hud_raw = payload
        .get("hudRects")
        .or_else(|| payload.get("hud_rects"))
        .and_then(|v| v.as_array());
    let mut hud_rects: Vec<CanvasHudRect> = Vec::new();
    if let Some(arr) = hud_raw {
        for item in arr {
            if let Ok(rect) = serde_json::from_value::<CanvasHudRect>(item.clone())
                && rect.width > 0.0
                && rect.height > 0.0
            {
                hud_rects.push(rect);
            }
        }
    }
    let mut entities: Vec<SpatialEntityBox> = Vec::new();
    if let Some(arr) = payload.get("entities").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(ent) = serde_json::from_value::<SpatialEntityBox>(item.clone()) {
                entities.push(ent);
            }
        }
    }

    let mut findings = Vec::new();
    let mut small_hud_targets = 0usize;
    let mut hud_area = 0.0f64;
    for rect in &hud_rects {
        hud_area += rect.width * rect.height;
        if rect.interactive && rect.width.min(rect.height) < 44.0 {
            small_hud_targets += 1;
            findings.push(SpatialAuditFinding {
                kind: SpatialFindingKind::SmallTouchTarget,
                severity: SpatialSeverity::Major,
                entity_ids: vec![rect.id.clone()],
                detail: format!(
                    "HUD target '{}' is {:.1}x{:.1} px (< 44 px minimum)",
                    rect.id, rect.width, rect.height
                ),
            });
        }
    }

    let mut hud_overlap_pairs = 0usize;
    for i in 0..hud_rects.len() {
        if !hud_rects[i].interactive {
            continue;
        }
        for j in (i + 1)..hud_rects.len() {
            if !hud_rects[j].interactive {
                continue;
            }
            let a = &hud_rects[i];
            let b = &hud_rects[j];
            let ox = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
            let oy = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
            if ox > 0.0 && oy > 0.0 && ox * oy > 4.0 {
                hud_overlap_pairs += 1;
                findings.push(SpatialAuditFinding {
                    kind: SpatialFindingKind::HudOverlap,
                    severity: SpatialSeverity::Major,
                    entity_ids: vec![a.id.clone(), b.id.clone()],
                    detail: format!(
                        "interactive HUD rects '{}' and '{}' overlap by {:.1}x{:.1} px",
                        a.id, b.id, ox, oy
                    ),
                });
            }
        }
    }

    let vp_area = (viewport_w.max(1.0)) * (viewport_h.max(1.0));
    let hud_occlusion_ratio = round4((hud_area / vp_area).clamp(0.0, 2.0));
    if hud_occlusion_ratio > 0.35 {
        findings.push(SpatialAuditFinding {
            kind: SpatialFindingKind::HudOcclusion,
            severity: if hud_occlusion_ratio > 0.45 {
                SpatialSeverity::Blocker
            } else {
                SpatialSeverity::Minor
            },
            entity_ids: Vec::new(),
            detail: format!(
                "HUD rects cover {:.1}% of viewport",
                hud_occlusion_ratio * 100.0
            ),
        });
    }

    let mut floating_entities = 0usize;
    for ent in &entities {
        if ent.grounded && ent.min[1] > ent.ground_y + 0.05 {
            floating_entities += 1;
            findings.push(SpatialAuditFinding {
                kind: SpatialFindingKind::FloatingEntity,
                severity: SpatialSeverity::Major,
                entity_ids: vec![ent.id.clone()],
                detail: format!(
                    "grounded entity '{}' floats {:.3} units above ground_y={:.3}",
                    ent.id,
                    ent.min[1] - ent.ground_y,
                    ent.ground_y
                ),
            });
        }
    }

    let mut clipping_pairs = 0usize;
    for i in 0..entities.len() {
        let a = &entities[i];
        if a.trigger {
            continue;
        }
        for b in entities.iter().skip(i + 1) {
            if b.trigger {
                continue;
            }
            if let (Some(ga), Some(gb)) = (&a.group, &b.group)
                && ga == gb
            {
                continue;
            }
            if a.allowed_overlaps.iter().any(|x| x == &b.id)
                || b.allowed_overlaps.iter().any(|x| x == &a.id)
            {
                continue;
            }
            let ox = a.max[0].min(b.max[0]) - a.min[0].max(b.min[0]);
            let oy = a.max[1].min(b.max[1]) - a.min[1].max(b.min[1]);
            let oz = a.max[2].min(b.max[2]) - a.min[2].max(b.min[2]);
            if ox > 0.0 && oy > 0.0 && oz > 0.0 && ox * oy * oz > 1e-4 {
                clipping_pairs += 1;
                findings.push(SpatialAuditFinding {
                    kind: SpatialFindingKind::ClippingOverlap,
                    severity: SpatialSeverity::Major,
                    entity_ids: vec![a.id.clone(), b.id.clone()],
                    detail: format!(
                        "entities '{}' and '{}' interpenetrate (overlap {:.3}x{:.3}x{:.3})",
                        a.id, b.id, ox, oy, oz
                    ),
                });
            }
        }
    }

    let pass = small_hud_targets == 0
        && hud_overlap_pairs == 0
        && floating_entities == 0
        && clipping_pairs == 0
        && hud_occlusion_ratio <= 0.45;
    SpatialSceneReport {
        pass,
        entity_count: entities.len(),
        hud_rect_count: hud_rects.len(),
        small_hud_targets,
        hud_overlap_pairs,
        hud_occlusion_ratio,
        floating_entities,
        clipping_pairs,
        findings,
    }
}

pub fn resize_rgba8_bilinear(
    src_w: u32,
    src_h: u32,
    src: &[u8],
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    if src_w == 0
        || src_h == 0
        || dst_w == 0
        || dst_h == 0
        || src.len() < (src_w * src_h * 4) as usize
    {
        return vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    }
    if src_w == dst_w && src_h == dst_h {
        return src[..(src_w * src_h * 4) as usize].to_vec();
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    let x_ratio = if dw > 1 {
        (sw - 1) as f64 / (dw - 1) as f64
    } else {
        0.0
    };
    let y_ratio = if dh > 1 {
        (sh - 1) as f64 / (dh - 1) as f64
    } else {
        0.0
    };
    for y in 0..dh {
        let sy = y as f64 * y_ratio;
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f64;
        for x in 0..dw {
            let sx = x as f64 * x_ratio;
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f64;
            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;
            let out_i = (y * dw + x) * 4;
            for c in 0..4 {
                let top = f64::from(src[i00 + c]) * (1.0 - fx) + f64::from(src[i10 + c]) * fx;
                let bot = f64::from(src[i01 + c]) * (1.0 - fx) + f64::from(src[i11 + c]) * fx;
                let val = top * (1.0 - fy) + bot * fy;
                out[out_i + c] = val.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn fit_within(w: u32, h: u32, max_edge: u32) -> (u32, u32) {
    let longest = w.max(h).max(1);
    if longest <= max_edge {
        return (w.max(1), h.max(1));
    }
    let scale = max_edge as f64 / longest as f64;
    (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    )
}

fn rgb_histogram_64(rgba: &[u8]) -> [f64; 64] {
    let mut hist = [0.0f64; 64];
    let mut total = 0.0f64;
    for px in rgba.as_chunks::<4>().0 {
        let r = (px[0] >> 6) as usize;
        let g = (px[1] >> 6) as usize;
        let b = (px[2] >> 6) as usize;
        hist[(r << 4) | (g << 2) | b] += 1.0;
        total += 1.0;
    }
    if total > 0.0 {
        for v in &mut hist {
            *v /= total;
        }
    }
    hist
}

fn compute_ssim_luma(width: usize, height: usize, base: &[u8], cand: &[u8]) -> f64 {
    let c1 = (0.01_f64 * 255.0).powi(2);
    let c2 = (0.03_f64 * 255.0).powi(2);
    let tile = 16usize;
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for y0 in (0..height).step_by(tile) {
        let y1 = (y0 + tile).min(height);
        for x0 in (0..width).step_by(tile) {
            let x1 = (x0 + tile).min(width);
            let n = ((y1 - y0) * (x1 - x0)) as f64;
            if n < 1.0 {
                continue;
            }
            let (mut mx, mut my) = (0.0f64, 0.0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * width + x) * 4;
                    mx += pixel_luma_f64(base[i], base[i + 1], base[i + 2]);
                    my += pixel_luma_f64(cand[i], cand[i + 1], cand[i + 2]);
                }
            }
            mx /= n;
            my /= n;
            let (mut vx, mut vy, mut cov) = (0.0f64, 0.0f64, 0.0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * width + x) * 4;
                    let lx = pixel_luma_f64(base[i], base[i + 1], base[i + 2]) - mx;
                    let ly = pixel_luma_f64(cand[i], cand[i + 1], cand[i + 2]) - my;
                    vx += lx * lx;
                    vy += ly * ly;
                    cov += lx * ly;
                }
            }
            vx /= n;
            vy /= n;
            cov /= n;
            let num = (2.0 * mx * my + c1) * (2.0 * cov + c2);
            let den = (mx * mx + my * my + c1) * (vx + vy + c2);
            if den > 0.0 {
                sum += (num / den).clamp(-1.0, 1.0);
                count += 1;
            }
        }
    }
    if count > 0 { sum / count as f64 } else { 1.0 }
}

pub fn compare_rgba8_visual(
    base_w: u32,
    base_h: u32,
    base_rgba: &[u8],
    cand_w: u32,
    cand_h: u32,
    cand_rgba: &[u8],
    threshold: u8,
) -> Result<VisualCompareReport, KernelError> {
    let baseline_health = analyze_rgba8_pixel_health(base_w, base_h, base_rgba)?;
    let candidate_health = analyze_rgba8_pixel_health(cand_w, cand_h, cand_rgba)?;
    let (cw, ch) = fit_within(base_w, base_h, MAX_COMPARE_DIM);
    let resampled = base_w != cand_w || base_h != cand_h || cw != base_w || ch != base_h;
    let base_buf = if cw == base_w && ch == base_h {
        base_rgba
    } else {
        &[]
    };
    let base_owned = if base_buf.is_empty() {
        resize_rgba8_bilinear(base_w, base_h, base_rgba, cw, ch)
    } else {
        Vec::new()
    };
    let b = if base_buf.is_empty() {
        base_owned.as_slice()
    } else {
        base_buf
    };
    let cand_owned = if cw == cand_w && ch == cand_h {
        Vec::new()
    } else {
        resize_rgba8_bilinear(cand_w, cand_h, cand_rgba, cw, ch)
    };
    let c = if cand_owned.is_empty() {
        cand_rgba
    } else {
        cand_owned.as_slice()
    };

    let mut changed = 0u64;
    let mut abs_sum = 0.0f64;
    let mut sq_sum = 0.0f64;
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..ch {
        for x in 0..cw {
            let i = ((y as usize * cw as usize) + x as usize) * 4;
            let dr = b[i].abs_diff(c[i]);
            let dg = b[i + 1].abs_diff(c[i + 1]);
            let db = b[i + 2].abs_diff(c[i + 2]);
            let da = b[i + 3].abs_diff(c[i + 3]);
            abs_sum += f64::from(dr) + f64::from(dg) + f64::from(db);
            sq_sum += f64::from(dr) * f64::from(dr)
                + f64::from(dg) * f64::from(dg)
                + f64::from(db) * f64::from(db);
            if dr.max(dg).max(db).max(da) > threshold {
                changed += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    let total_px = u64::from(cw) * u64::from(ch);
    let total_ch = (total_px * 3) as f64;
    let mean_abs_error = if total_ch > 0.0 {
        abs_sum / total_ch
    } else {
        0.0
    };
    let mse = if total_ch > 0.0 {
        sq_sum / total_ch
    } else {
        0.0
    };
    let psnr_db = if mse <= 1e-9 {
        99.0
    } else {
        (10.0 * (255.0_f64 * 255.0 / mse).log10()).min(99.0)
    };
    let ssim = compute_ssim_luma(cw as usize, ch as usize, b, c);
    let h_base = rgb_histogram_64(base_rgba);
    let h_cand = rgb_histogram_64(cand_rgba);
    let palette_l1_distance: f64 = h_base
        .iter()
        .zip(h_cand.iter())
        .map(|(x, y)| (x - y).abs())
        .sum();
    let changed_pixel_pct = if total_px > 0 {
        round2(changed as f64 / total_px as f64 * 100.0)
    } else {
        0.0
    };
    let bounding_box = (changed > 0).then_some(PixelDiffBox {
        min_x,
        min_y,
        max_x,
        max_y,
    });
    let luminance_delta = round2(candidate_health.luminance_mean - baseline_health.luminance_mean);
    let saturation_delta =
        round4(candidate_health.saturation_mean - baseline_health.saturation_mean);

    Ok(VisualCompareReport {
        baseline_width: base_w,
        baseline_height: base_h,
        candidate_width: cand_w,
        candidate_height: cand_h,
        compared_width: cw,
        compared_height: ch,
        resampled,
        threshold,
        changed_pixel_pct,
        mean_abs_error: round2(mean_abs_error),
        psnr_db: round2(psnr_db),
        ssim: round4(ssim),
        luminance_delta,
        saturation_delta,
        palette_l1_distance: round4(palette_l1_distance),
        bounding_box,
        baseline_health,
        candidate_health,
    })
}

pub fn compute_loop_seam_delta(
    first_w: u32,
    first_h: u32,
    first_rgba: &[u8],
    last_w: u32,
    last_h: u32,
    last_rgba: &[u8],
) -> Result<f64, KernelError> {
    validate_rgba8(first_w, first_h, first_rgba)?;
    validate_rgba8(last_w, last_h, last_rgba)?;
    let (cw, ch) = fit_within(first_w, first_h, 256);
    let a = resize_rgba8_bilinear(first_w, first_h, first_rgba, cw, ch);
    let b = resize_rgba8_bilinear(last_w, last_h, last_rgba, cw, ch);
    let mut sum = 0.0f64;
    let pixels = (cw as usize) * (ch as usize);
    for i in 0..pixels {
        let off = i * 4;
        sum += f64::from(a[off].abs_diff(b[off]))
            + f64::from(a[off + 1].abs_diff(b[off + 1]))
            + f64::from(a[off + 2].abs_diff(b[off + 2]));
    }
    Ok(round4(sum / (pixels as f64 * 3.0 * 255.0)))
}

pub fn render_visual_diff_sheet_rgba8(
    base_w: u32,
    base_h: u32,
    base_rgba: &[u8],
    cand_w: u32,
    cand_h: u32,
    cand_rgba: &[u8],
    threshold: u8,
) -> Result<(u32, u32, Vec<u8>), KernelError> {
    validate_rgba8(base_w, base_h, base_rgba)?;
    validate_rgba8(cand_w, cand_h, cand_rgba)?;
    let (pw, ph) = fit_within(base_w, base_h, MAX_DIFF_PANEL_W);
    let base_r = resize_rgba8_bilinear(base_w, base_h, base_rgba, pw, ph);
    let cand_r = resize_rgba8_bilinear(cand_w, cand_h, cand_rgba, pw, ph);
    let gap = 4u32;
    let header_h = 18u32;
    let out_w = pw * 3 + gap * 4;
    let out_h = header_h + ph + gap * 2;
    let mut out = vec![0u8; (out_w * out_h * 4) as usize];
    fill_rect_rgba8(
        &mut out,
        out_w,
        out_h,
        0,
        0,
        out_w,
        out_h,
        [18, 22, 30, 255],
    );

    draw_ascii_text_rgba8(
        &mut out,
        out_w,
        out_h,
        gap + 4,
        5,
        "REF",
        [220, 232, 248],
        1,
    );
    draw_ascii_text_rgba8(
        &mut out,
        out_w,
        out_h,
        gap * 2 + pw + 4,
        5,
        "ACTUAL",
        [220, 232, 248],
        1,
    );
    draw_ascii_text_rgba8(
        &mut out,
        out_w,
        out_h,
        gap * 3 + pw * 2 + 4,
        5,
        "DIFF",
        [255, 192, 120],
        1,
    );

    let y_off = header_h + gap;
    blit_rgba8(&mut out, out_w, out_h, gap, y_off, pw, ph, &base_r);
    blit_rgba8(&mut out, out_w, out_h, gap * 2 + pw, y_off, pw, ph, &cand_r);

    let diff_x = (gap * 3 + pw * 2) as usize;
    for y in 0..ph as usize {
        for x in 0..pw as usize {
            let si = (y * pw as usize + x) * 4;
            let dr = base_r[si].abs_diff(cand_r[si]);
            let dg = base_r[si + 1].abs_diff(cand_r[si + 1]);
            let db = base_r[si + 2].abs_diff(cand_r[si + 2]);
            let delta = dr.max(dg).max(db);
            let di = ((y_off as usize + y) * out_w as usize + (diff_x + x)) * 4;
            if delta <= threshold {
                let l = (pixel_luma_f64(cand_r[si], cand_r[si + 1], cand_r[si + 2]) * 0.35).round()
                    as u8;
                out[di] = l;
                out[di + 1] = l.saturating_add(4);
                out[di + 2] = l.saturating_add(12);
                out[di + 3] = 255;
            } else {
                let t = ((f32::from(delta) - f32::from(threshold))
                    / (255.0 - f32::from(threshold)).max(1.0))
                .clamp(0.0, 1.0);
                out[di] = (140.0 + 115.0 * t).round() as u8;
                out[di + 1] = (210.0 * (1.0 - t * 0.85)).round() as u8;
                out[di + 2] = (40.0 + 160.0 * t).round() as u8;
                out[di + 3] = 255;
            }
        }
    }
    Ok((out_w, out_h, out))
}

pub fn render_contact_sheet_rgba8(
    frames: &[(String, u32, u32, Vec<u8>)],
    cols: u32,
    cell_w: u32,
    cell_h: u32,
    banner: Option<&str>,
) -> Result<(u32, u32, Vec<u8>), KernelError> {
    if frames.is_empty() {
        return Err(KernelError::Validation(
            "contact sheet requires at least one frame".to_string(),
        ));
    }
    let cols = cols.max(1).min(frames.len() as u32);
    let rows = (frames.len() as u32).div_ceil(cols);
    let cw = cell_w.clamp(64, 640);
    let ch = cell_h.clamp(48, 480);
    let gap = 4u32;
    let label_h = 16u32;
    let banner_h = if banner.is_some() { 20u32 } else { 0u32 };
    let out_w = cols * cw + (cols + 1) * gap;
    let out_h = banner_h + rows * (ch + label_h) + (rows + 1) * gap;
    let mut out = vec![0u8; (out_w * out_h * 4) as usize];
    fill_rect_rgba8(
        &mut out,
        out_w,
        out_h,
        0,
        0,
        out_w,
        out_h,
        [16, 20, 28, 255],
    );
    if let Some(text) = banner {
        draw_ascii_text_rgba8(&mut out, out_w, out_h, gap + 2, 6, text, [230, 238, 252], 1);
    }

    for (idx, (label, fw, fh, rgba)) in frames.iter().enumerate() {
        validate_rgba8(*fw, *fh, rgba)?;
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let x0 = gap + col * (cw + gap);
        let y0 = banner_h + gap + row * (ch + label_h + gap);
        fill_rect_rgba8(
            &mut out,
            out_w,
            out_h,
            x0,
            y0,
            cw,
            label_h,
            [28, 34, 48, 255],
        );
        draw_ascii_text_rgba8(
            &mut out,
            out_w,
            out_h,
            x0 + 4,
            y0 + 4,
            label,
            [220, 234, 255],
            1,
        );
        let scaled = resize_rgba8_bilinear(*fw, *fh, rgba, cw, ch);
        blit_rgba8(&mut out, out_w, out_h, x0, y0 + label_h, cw, ch, &scaled);
        draw_rect_outline_rgba8(
            &mut out,
            out_w,
            out_h,
            x0,
            y0,
            cw,
            ch + label_h,
            [58, 72, 96, 255],
        );
    }
    Ok((out_w, out_h, out))
}

pub fn render_onion_skin_rgba8(
    frames: &[(u32, u32, Vec<u8>)],
) -> Result<(u32, u32, Vec<u8>), KernelError> {
    if frames.len() < 2 {
        return Err(KernelError::Validation(
            "onion skin requires at least 2 frames".to_string(),
        ));
    }
    let slice = &frames[..frames.len().min(MAX_ONION_FRAMES)];
    let (w0, h0, _) = &slice[0];
    validate_rgba8(*w0, *h0, &slice[0].2)?;
    let (dw, dh) = fit_within(*w0, *h0, MAX_ONION_DIM);
    let n = slice.len();
    let mut accum = vec![0.0f32; (dw as usize) * (dh as usize) * 3];
    let mut w_sum = 0.0f32;
    for (idx, (fw, fh, rgba)) in slice.iter().enumerate() {
        validate_rgba8(*fw, *fh, rgba)?;
        let resized = resize_rgba8_bilinear(*fw, *fh, rgba, dw, dh);
        let t = idx as f32 / (n - 1) as f32;
        let weight = 0.2 + 0.8 * t * t;
        let tint = if idx + 1 == n {
            [1.0f32, 0.96, 0.88]
        } else {
            [0.45 + 0.55 * t, 0.72 + 0.2 * t, 1.0 - 0.35 * t]
        };
        for p in 0..((dw as usize) * (dh as usize)) {
            let si = p * 4;
            let ai = p * 3;
            accum[ai] += f32::from(resized[si]) * tint[0] * weight;
            accum[ai + 1] += f32::from(resized[si + 1]) * tint[1] * weight;
            accum[ai + 2] += f32::from(resized[si + 2]) * tint[2] * weight;
        }
        w_sum += weight;
    }
    let inv = if w_sum > 0.0 { 1.0 / w_sum } else { 1.0 };
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    for p in 0..((dw as usize) * (dh as usize)) {
        let oi = p * 4;
        let ai = p * 3;
        out[oi] = (accum[ai] * inv).round().clamp(0.0, 255.0) as u8;
        out[oi + 1] = (accum[ai + 1] * inv).round().clamp(0.0, 255.0) as u8;
        out[oi + 2] = (accum[ai + 2] * inv).round().clamp(0.0, 255.0) as u8;
        out[oi + 3] = 255;
    }
    Ok((dw, dh, out))
}

#[allow(clippy::too_many_arguments)]
pub fn fill_rect_rgba8(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    color: [u8; 4],
) {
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
pub fn draw_rect_outline_rgba8(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    color: [u8; 4],
) {
    if w == 0 || h == 0 {
        return;
    }
    fill_rect_rgba8(buf, bw, bh, x, y, w, 1, color);
    fill_rect_rgba8(buf, bw, bh, x, y + h - 1, w, 1, color);
    fill_rect_rgba8(buf, bw, bh, x, y, 1, h, color);
    fill_rect_rgba8(buf, bw, bh, x + w - 1, y, 1, h, color);
}

#[allow(clippy::too_many_arguments)]
fn blit_rgba8(dst: &mut [u8], dw: u32, dh: u32, dx: u32, dy: u32, sw: u32, sh: u32, src: &[u8]) {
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

#[allow(clippy::too_many_arguments)]
pub fn fill_circle_rgba8(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    cx: i32,
    cy: i32,
    radius: u32,
    color: [u8; 4],
) {
    let r = radius as i32;
    let r_sq = r.saturating_mul(r);
    let y0 = cy.saturating_sub(r).max(0);
    let y1 = cy.saturating_add(r).min(bh as i32 - 1);
    let x0 = cx.saturating_sub(r).max(0);
    let x1 = cx.saturating_add(r).min(bw as i32 - 1);
    for py in y0..=y1 {
        let dy = py - cy;
        let dy_sq = dy.saturating_mul(dy);
        for px in x0..=x1 {
            let dx = px - cx;
            if dx.saturating_mul(dx).saturating_add(dy_sq) <= r_sq {
                let i = ((py as u32 * bw + px as u32) * 4) as usize;
                if i + 3 < buf.len() {
                    buf[i] = color[0];
                    buf[i + 1] = color[1];
                    buf[i + 2] = color[2];
                    buf[i + 3] = color[3];
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_line_rgba8(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    thickness: u32,
    color: [u8; 4],
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let r = thickness.saturating_sub(1) / 2;
    let mut guard = (dx - dy).saturating_add(2);
    while guard > 0 {
        guard -= 1;
        if r == 0 {
            if x0 >= 0 && y0 >= 0 && (x0 as u32) < bw && (y0 as u32) < bh {
                let i = ((y0 as u32 * bw + x0 as u32) * 4) as usize;
                if i + 3 < buf.len() {
                    buf[i] = color[0];
                    buf[i + 1] = color[1];
                    buf[i + 2] = color[2];
                    buf[i + 3] = color[3];
                }
            }
        } else {
            fill_circle_rgba8(buf, bw, bh, x0, y0, r, color);
        }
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

#[allow(clippy::too_many_arguments)]
pub fn draw_ascii_text_rgba8(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    x: u32,
    y: u32,
    text: &str,
    rgb: [u8; 3],
    scale: u32,
) {
    let s = scale.max(1);
    let mut cx = x;
    for ch in text.chars() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col_idx in 0..5u32 {
                if (bits & (1 << (4 - col_idx))) != 0 {
                    fill_rect_rgba8(
                        buf,
                        bw,
                        bh,
                        cx + col_idx * s,
                        y + (row_idx as u32) * s,
                        s,
                        s,
                        [rgb[0], rgb[1], rgb[2], 255],
                    );
                }
            }
        }
        cx = cx.saturating_add(6 * s);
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
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        _ => [0x00; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_health_diffs_crop_grid_and_spatial_scene_audit() {
        let black = vec![0u8; 64 * 64 * 4];
        let black_report = analyze_rgba8_pixel_health(64, 64, &black).unwrap();
        assert!(!black_report.pass);
        assert!(black_report.border_black_ratio > 0.99);

        let mut frame = vec![0u8; 64 * 64 * 4];
        for y in 0..64u32 {
            for x in 0..64u32 {
                let i = ((y * 64 + x) * 4) as usize;
                frame[i] = ((x * 4) % 255) as u8;
                frame[i + 1] = ((y * 4) % 255) as u8;
                frame[i + 2] = (((x + y) * 2) % 255) as u8;
                frame[i + 3] = 255;
            }
        }
        let ok = analyze_rgba8_pixel_health(64, 64, &frame).unwrap();
        assert!(ok.pass);
        assert!(ok.shannon_entropy_bits > 2.5);

        let mut shifted = frame.clone();
        for px in shifted.as_chunks_mut::<4>().0 {
            px[0] = px[0].saturating_sub(80);
            px[2] = px[2].saturating_add(60);
        }
        let cmp = compare_rgba8_visual(
            64,
            64,
            &frame,
            32,
            32,
            &resize_rgba8_bilinear(64, 64, &shifted, 32, 32),
            12,
        )
        .unwrap();
        assert!(cmp.resampled);
        assert!(cmp.palette_l1_distance > 0.1);
        assert!(cmp.ssim < 0.99);
        let (dw, dh, diff_img) =
            render_visual_diff_sheet_rgba8(64, 64, &frame, 64, 64, &shifted, 12).unwrap();
        assert!(dw > 192 && dh > 64);
        assert_eq!(diff_img.len(), (dw * dh * 4) as usize);
        let (sw, sh, sheet) = render_contact_sheet_rgba8(
            &[
                ("A".to_string(), 64, 64, frame.clone()),
                ("B".to_string(), 64, 64, shifted.clone()),
            ],
            2,
            64,
            64,
            Some("TEST"),
        )
        .unwrap();
        assert!(sw > 128 && sh > 64);
        assert_eq!(sheet.len(), (sw * sh * 4) as usize);
        let (ow, oh, onion) =
            render_onion_skin_rgba8(&[(64, 64, frame.clone()), (64, 64, shifted.clone())]).unwrap();
        assert_eq!((ow, oh), (64, 64));
        assert_eq!(onion.len(), 64 * 64 * 4);
        assert!(compute_loop_seam_delta(64, 64, &frame, 64, 64, &frame).unwrap() < 1e-6);
        assert!(compute_loop_seam_delta(64, 64, &frame, 64, 64, &shifted).unwrap() > 0.05);

        let mut framed = vec![140u8; 64 * 64 * 4];
        for y in 16..48u32 {
            for x in 16..48u32 {
                let i = ((y * 64 + x) * 4) as usize;
                framed[i] = 2;
                framed[i + 1] = 2;
                framed[i + 2] = 2;
                framed[i + 3] = 255;
            }
        }
        let report = analyze_rgba8_pixel_health(64, 64, &framed).unwrap();
        assert!(report.largest_dark_block_ratio >= 0.20);
        assert!(report.border_black_ratio < 0.01);
        let (cw, ch, cropped) = crop_rgba8(
            64,
            64,
            &framed,
            ImageCropRect {
                x: 16,
                y: 16,
                width: 32,
                height: 32,
            },
        )
        .unwrap();
        assert_eq!((cw, ch), (32, 32));
        assert_eq!(cropped[0], 2);
        let mut grid_img = framed.clone();
        draw_coordinate_grid_overlay_rgba8(64, 64, &mut grid_img);
        assert_ne!(grid_img, framed);

        let scene = serde_json::json!({
            "hudRects": [
                { "id": "tiny", "x": 10, "y": 10, "width": 24, "height": 24, "interactive": true },
                { "id": "other", "x": 20, "y": 15, "width": 60, "height": 50, "interactive": true }
            ],
            "entities": [
                { "id": "crate", "min": [0, 0.4, 0], "max": [1, 1.4, 1], "grounded": true, "groundY": 0.0 },
                { "id": "wall", "min": [0.5, 0.0, 0.0], "max": [1.5, 2.0, 1.0] }
            ]
        });
        let audit = audit_spatial_scene(390.0, 844.0, &scene);
        assert!(!audit.pass);
        assert_eq!(audit.small_hud_targets, 1);
        assert_eq!(audit.hud_overlap_pairs, 1);
        assert_eq!(audit.floating_entities, 1);
        assert_eq!(audit.clipping_pairs, 1);
    }
}
