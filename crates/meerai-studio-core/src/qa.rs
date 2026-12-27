use serde::{Deserialize, Serialize};

use crate::kernel::KernelError;

const TILE_SIZE: usize = 64;
const MIN_FLICKER_FRAMES: usize = 4;
const MIN_FRAME_TIME_SAMPLES: usize = 20;
const JITTER_TOLERANCE: f64 = 1.1;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flicker_analyzer_passes_steady_and_detects_oscillation_and_pop() {
        let w = 64u32;
        let h = 64u32;
        let steady: Vec<Vec<u8>> = (0..6).map(|_| vec![100u8; (w * h) as usize]).collect();
        let report = analyze_luma_frame_burst(w, h, &steady, 12.0).unwrap();
        assert!(report.pass);
        assert!(report.hotspots.is_empty());
        assert!(report.pops.is_empty());

        let mut osc: Vec<Vec<u8>> = Vec::new();
        for f in 0..8 {
            let mut frame = vec![40u8; (w * h) as usize];
            let val = if f % 2 == 0 { 220 } else { 20 };
            for y in 0..8 {
                for x in 0..8 {
                    frame[y * w as usize + x] = val;
                }
            }
            osc.push(frame);
        }
        let osc_report = analyze_luma_frame_burst(w, h, &osc, 12.0).unwrap();
        assert!(!osc_report.pass);
        assert!(!osc_report.hotspots.is_empty());
        assert_eq!(osc_report.hotspots[0].tile_x, 0);
        assert_eq!(osc_report.hotspots[0].tile_y, 0);

        let mut pop_frames: Vec<Vec<u8>> = (0..6).map(|_| vec![50u8; (w * h) as usize]).collect();
        pop_frames[3].fill(200);
        let pop_report = analyze_luma_frame_burst(w, h, &pop_frames, 12.0).unwrap();
        assert!(!pop_report.pass);
        assert!(!pop_report.pops.is_empty());

        assert!(analyze_luma_frame_burst(w, h, &steady[..3], 12.0).is_err());

        let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
        let luma = rgba8_to_luma(&rgba);
        assert_eq!(luma, vec![76, 150]);
    }

    #[test]
    fn frame_time_grader_scores_pass_p99_fail_and_hitch() {
        let smooth = vec![16.6; 60];
        let ok = grade_frame_times(&smooth, 60.0, 0.0).unwrap();
        assert!(ok.pass);
        assert!(ok.reasons.is_empty());
        assert!(ok.hitches.is_empty());

        let slow = vec![24.0; 60];
        let fail_p99 = grade_frame_times(&slow, 60.0, 0.0).unwrap();
        assert!(!fail_p99.pass);
        assert!(fail_p99.reasons.iter().any(|r| r.contains("p99")));

        let mut hitched = vec![16.0; 60];
        hitched[30] = 45.0;
        let fail_hitch = grade_frame_times(&hitched, 60.0, 0.0).unwrap();
        assert!(!fail_hitch.pass);
        assert_eq!(fail_hitch.hitches.len(), 1);
        assert_eq!(fail_hitch.hitches[0].frame_index, 30);

        assert!(grade_frame_times(&[16.0; 10], 60.0, 0.0).is_err());
    }
}
