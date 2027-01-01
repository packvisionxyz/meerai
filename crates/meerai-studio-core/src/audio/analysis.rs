use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::audio::wav::WavBuffer;
use crate::qa::{draw_ascii_text_rgba8, fill_rect_rgba8};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioHealthMetrics {
    pub pass: bool,
    pub dc_offset: f64,
    pub clipped_sample_ratio: f64,
    pub non_finite_samples: usize,
    pub silence_ratio: f64,
    pub rms_dbfs: f64,
    pub crest_factor_db: f64,
    pub stereo_correlation: Option<f64>,
    pub spectral_centroid_hz: f64,
    #[serde(default)]
    pub sub_bass_db: f64,
    #[serde(default)]
    pub bass_db: f64,
    #[serde(default)]
    pub mid_db: f64,
    #[serde(default)]
    pub high_db: f64,
    #[serde(default)]
    pub dominant_pitch_hz: Option<f64>,
    pub loop_seam_delta: f64,
    pub onset_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioAnalysisReport {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub waveform_peaks: Vec<f32>,
    pub spectrogram_bins: Vec<f32>,
    #[serde(default)]
    pub health: AudioHealthMetrics,
}

pub fn analyze_audio(buf: &WavBuffer) -> AudioAnalysisReport {
    let waveform_peaks = compute_waveform_peaks(buf, 64);
    let spectrogram_bins = compute_spectrogram_bins(buf, 128);
    let true_peak = compute_oversampled_true_peak(buf) as f64;
    let true_peak_dbtp = if true_peak > 1e-9 {
        20.0 * true_peak.log10()
    } else {
        -96.0
    };
    let integrated_lufs = compute_integrated_lufs(buf);
    let health = compute_audio_health(buf, true_peak_dbtp);
    AudioAnalysisReport {
        sample_rate: buf.sample_rate,
        channels: buf.channels,
        duration_ms: buf.duration_ms(),
        integrated_lufs: (integrated_lufs * 100.0).round() / 100.0,
        true_peak_dbtp: (true_peak_dbtp * 100.0).round() / 100.0,
        waveform_peaks,
        spectrogram_bins,
        health,
    }
}

fn compute_oversampled_true_peak(buf: &WavBuffer) -> f32 {
    if buf.samples.is_empty() {
        return 0.0;
    }
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    let mut peak = 0.0f32;
    for c in 0..ch {
        for f in 0..frames {
            let s0 = if f > 0 {
                buf.samples[(f - 1) * ch + c]
            } else {
                buf.samples[c]
            };
            let s1 = buf.samples[f * ch + c];
            let s2 = if f + 1 < frames {
                buf.samples[(f + 1) * ch + c]
            } else {
                s1
            };
            let s3 = if f + 2 < frames {
                buf.samples[(f + 2) * ch + c]
            } else {
                s2
            };
            peak = peak.max(s1.abs());
            for step in 1..4 {
                let t = step as f32 * 0.25;
                let a = -0.5 * s0 + 1.5 * s1 - 1.5 * s2 + 0.5 * s3;
                let b = s0 - 2.5 * s1 + 2.0 * s2 - 0.5 * s3;
                let c_coef = -0.5 * s0 + 0.5 * s2;
                let interp = ((a * t + b) * t + c_coef) * t + s1;
                peak = peak.max(interp.abs());
            }
        }
    }
    peak
}

pub fn compute_waveform_peaks(buf: &WavBuffer, bucket_count: usize) -> Vec<f32> {
    if bucket_count == 0 || buf.samples.is_empty() {
        return Vec::new();
    }
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    if frames == 0 {
        return Vec::new();
    }
    let mut peaks = Vec::with_capacity(bucket_count);
    for b in 0..bucket_count {
        let start = b * frames / bucket_count;
        let end = ((b + 1) * frames / bucket_count).max(start + 1).min(frames);
        let mut max_val = 0.0f32;
        for f in start..end {
            for c in 0..ch {
                let s = buf.samples[f * ch + c].abs();
                if s > max_val {
                    max_val = s;
                }
            }
        }
        peaks.push((max_val * 1000.0).round() / 1000.0);
    }
    peaks
}

pub fn compute_spectrogram_bins(buf: &WavBuffer, fft_size: usize) -> Vec<f32> {
    let n = fft_size.next_power_of_two().clamp(16, 1024);
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    let mut re = vec![0.0f32; n];
    let mut im = vec![0.0f32; n];
    for i in 0..n.min(frames) {
        let mono = (0..ch).map(|c| buf.samples[i * ch + c]).sum::<f32>() / ch as f32;
        let window = 0.5 * (1.0 - (2.0 * PI * i as f32 / (n - 1) as f32).cos());
        re[i] = mono * window;
    }
    fft_in_place(&mut re, &mut im);
    let half = n / 2;
    let mut mags = Vec::with_capacity(half);
    for i in 0..half {
        let m = (re[i] * re[i] + im[i] * im[i]).sqrt() / (half as f32);
        mags.push((m * 10000.0).round() / 10000.0);
    }
    mags
}

fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..(len / 2) {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + len / 2] * w_re - im[i + k + len / 2] * w_im;
                let v_im = re[i + k + len / 2] * w_im + im[i + k + len / 2] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + len / 2] = u_re - v_re;
                im[i + k + len / 2] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

#[derive(Clone, Copy)]
struct BiquadF64 {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl BiquadF64 {
    fn high_shelf_k_weight(sample_rate: f64) -> Self {
        let f0 = 1_681.974_450_955_533;
        let gain_db = 3.999_843_853_973_347;
        let q = 0.707_175_236_955_419_6;
        let k = (std::f64::consts::PI * f0 / sample_rate.max(8000.0)).tan();
        let vh = 10.0_f64.powf(gain_db / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Self {
            b0: (vh + vb * k / q + k * k) / a0,
            b1: 2.0 * (k * k - vh) / a0,
            b2: (vh - vb * k / q + k * k) / a0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn high_pass_rlb(sample_rate: f64) -> Self {
        let f0 = 38.135_470_876_024_44;
        let q = 0.500_327_037_323_877_3;
        let k = (std::f64::consts::PI * f0 / sample_rate.max(8000.0)).tan();
        let a0 = 1.0 + k / q + k * k;
        Self {
            b0: 1.0,
            b1: -2.0,
            b2: 1.0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

fn compute_integrated_lufs(buf: &WavBuffer) -> f64 {
    if buf.samples.is_empty() {
        return -70.0;
    }
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    if frames == 0 {
        return -70.0;
    }
    let sr = buf.sample_rate.max(8000) as f64;
    let mut pre = vec![BiquadF64::high_shelf_k_weight(sr); ch];
    let mut rlb = vec![BiquadF64::high_pass_rlb(sr); ch];
    let mut frame_energy = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut sum = 0.0f64;
        for c in 0..ch {
            let x = buf.samples[f * ch + c] as f64;
            let k = rlb[c].process(pre[c].process(x));
            sum += k * k;
        }
        frame_energy.push(sum / ch as f64);
    }

    let block_len = ((sr * 0.4).round() as usize).max(1);
    let step_len = ((sr * 0.1).round() as usize).max(1);
    if frames < block_len {
        let mean_sq = frame_energy.iter().sum::<f64>() / frames as f64;
        return if mean_sq <= 1e-10 {
            -70.0
        } else {
            -0.691 + 10.0 * mean_sq.log10()
        };
    }

    let mut block_energies = Vec::new();
    let mut start = 0usize;
    while start + block_len <= frames {
        let slice = &frame_energy[start..start + block_len];
        let z = slice.iter().sum::<f64>() / block_len as f64;
        let loudness = if z > 1e-10 {
            -0.691 + 10.0 * z.log10()
        } else {
            -120.0
        };
        if loudness > -70.0 {
            block_energies.push(z);
        }
        start += step_len;
    }
    if block_energies.is_empty() {
        return -70.0;
    }
    let abs_mean = block_energies.iter().sum::<f64>() / block_energies.len() as f64;
    let abs_lufs = -0.691 + 10.0 * abs_mean.log10();
    let rel_thresh = abs_lufs - 10.0;
    let gated: Vec<f64> = block_energies
        .into_iter()
        .filter(|&z| -0.691 + 10.0 * z.log10() > rel_thresh)
        .collect();
    if gated.is_empty() {
        return abs_lufs.max(-70.0);
    }
    let mean_sq = gated.iter().sum::<f64>() / gated.len() as f64;
    if mean_sq <= 1e-10 {
        -70.0
    } else {
        (-0.691 + 10.0 * mean_sq.log10()).max(-70.0)
    }
}

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn round4(val: f64) -> f64 {
    (val * 10000.0).round() / 10000.0
}

fn compute_audio_health(buf: &WavBuffer, true_peak_dbtp: f64) -> AudioHealthMetrics {
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    let sr = buf.sample_rate.max(8000) as f64;
    if frames == 0 || buf.samples.is_empty() {
        return AudioHealthMetrics {
            pass: false,
            silence_ratio: 1.0,
            rms_dbfs: -96.0,
            warnings: vec!["empty audio buffer".to_string()],
            ..AudioHealthMetrics::default()
        };
    }

    let mut sum = 0.0f64;
    let mut sq_sum = 0.0f64;
    let mut clipped = 0usize;
    let mut non_finite = 0usize;
    let mut peak = 0.0f64;
    let mut finite_count = 0usize;
    for &s in &buf.samples {
        if !s.is_finite() {
            non_finite += 1;
            continue;
        }
        let v = f64::from(s);
        sum += v;
        sq_sum += v * v;
        if v.abs() >= 0.999 {
            clipped += 1;
        }
        peak = peak.max(v.abs());
        finite_count += 1;
    }

    let dc_offset = if finite_count > 0 {
        sum / finite_count as f64
    } else {
        0.0
    };
    let clipped_sample_ratio = clipped as f64 / buf.samples.len() as f64;
    let rms = if finite_count > 0 {
        (sq_sum / finite_count as f64).sqrt()
    } else {
        0.0
    };
    let rms_dbfs = if rms > 1e-9 {
        20.0 * rms.log10()
    } else {
        -96.0
    };
    let crest_factor_db = if rms > 1e-9 && peak > 1e-9 {
        20.0 * (peak / rms).log10()
    } else {
        0.0
    };

    let win = ((sr * 0.02).round() as usize).max(16);
    let mut frame_rms_db = Vec::new();
    let mut silent_frames = 0usize;
    let mut pos = 0usize;
    while pos < frames {
        let end = (pos + win).min(frames);
        let mut energy = 0.0f64;
        let mut n = 0usize;
        for f in pos..end {
            for c in 0..ch {
                let s = buf.samples[f * ch + c];
                if s.is_finite() {
                    energy += f64::from(s) * f64::from(s);
                    n += 1;
                }
            }
        }
        let db = if n > 0 && energy > 0.0 {
            10.0 * (energy / n as f64).log10()
        } else {
            -96.0
        };
        if db < -60.0 {
            silent_frames += 1;
        }
        frame_rms_db.push(db);
        pos = end;
    }
    let silence_ratio = if !frame_rms_db.is_empty() {
        silent_frames as f64 / frame_rms_db.len() as f64
    } else {
        1.0
    };

    let mut onset_count = 0usize;
    let mut last_onset = usize::MAX;
    for i in 1..frame_rms_db.len() {
        let start = i.saturating_sub(5);
        let avg: f64 = frame_rms_db[start..i].iter().sum::<f64>() / (i - start) as f64;
        if frame_rms_db[i] > -48.0
            && frame_rms_db[i] - avg > 6.0
            && (last_onset == usize::MAX || i - last_onset >= 3)
        {
            onset_count += 1;
            last_onset = i;
        }
    }

    let stereo_correlation = if ch >= 2 {
        let mut sl = 0.0f64;
        let mut sr_sum = 0.0f64;
        let mut num = 0.0f64;
        let mut dl = 0.0f64;
        let mut dr = 0.0f64;
        let mut n = 0usize;
        for f in 0..frames {
            let l = buf.samples[f * ch];
            let r = buf.samples[f * ch + 1];
            if l.is_finite() && r.is_finite() {
                sl += f64::from(l);
                sr_sum += f64::from(r);
                n += 1;
            }
        }
        if n > 0 {
            let ml = sl / n as f64;
            let mr = sr_sum / n as f64;
            for f in 0..frames {
                let l = buf.samples[f * ch];
                let r = buf.samples[f * ch + 1];
                if l.is_finite() && r.is_finite() {
                    let a = f64::from(l) - ml;
                    let b = f64::from(r) - mr;
                    num += a * b;
                    dl += a * a;
                    dr += b * b;
                }
            }
            let den = (dl * dr).sqrt();
            (den > 1e-12).then(|| round4((num / den).clamp(-1.0, 1.0)))
        } else {
            None
        }
    } else {
        None
    };

    let mut loop_seam_delta = 0.0f64;
    if frames >= 2 {
        for c in 0..ch {
            let a = buf.samples[c];
            let b = buf.samples[(frames - 1) * ch + c];
            if a.is_finite() && b.is_finite() {
                loop_seam_delta = loop_seam_delta.max(f64::from((b - a).abs()));
            }
        }
    }

    let n_fft = 1024usize;
    let half = n_fft / 2;
    let hops = 32usize.min(frames.div_ceil(n_fft / 2).max(1));
    let mut freq_w_sum = 0.0f64;
    let mut mag_sum = 0.0f64;
    let mut band_energy = [0.0f64; 4];
    let mut band_count = [0usize; 4];
    let mut re = vec![0.0f32; n_fft];
    let mut im = vec![0.0f32; n_fft];
    for h in 0..hops {
        let start = if hops <= 1 || frames <= n_fft {
            0
        } else {
            h * (frames - n_fft) / (hops - 1)
        };
        for i in 0..n_fft {
            let fi = start + i;
            let mono = if fi < frames {
                (0..ch)
                    .map(|c| {
                        let s = buf.samples[fi * ch + c];
                        if s.is_finite() { s } else { 0.0 }
                    })
                    .sum::<f32>()
                    / ch as f32
            } else {
                0.0
            };
            let win_v = 0.5 * (1.0 - (2.0 * PI * i as f32 / (n_fft - 1) as f32).cos());
            re[i] = mono * win_v;
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im);
        for k in 1..half {
            let pwr = f64::from(re[k]) * f64::from(re[k]) + f64::from(im[k]) * f64::from(im[k]);
            let mag = pwr.sqrt();
            let hz = k as f64 * sr / n_fft as f64;
            freq_w_sum += hz * mag;
            mag_sum += mag;
            let b_idx = if (20.0..80.0).contains(&hz) {
                Some(0)
            } else if (80.0..250.0).contains(&hz) {
                Some(1)
            } else if (250.0..2000.0).contains(&hz) {
                Some(2)
            } else if hz >= 2000.0 {
                Some(3)
            } else {
                None
            };
            if let Some(bi) = b_idx {
                band_energy[bi] += pwr / (half as f64 * half as f64);
                band_count[bi] += 1;
            }
        }
    }
    let band_db = |bi: usize| -> f64 {
        if band_count[bi] > 0 && band_energy[bi] > 1e-12 {
            round2((10.0 * (band_energy[bi] / band_count[bi] as f64).log10()).clamp(-96.0, 0.0))
        } else {
            -96.0
        }
    };
    let sub_bass_db = band_db(0);
    let bass_db = band_db(1);
    let mid_db = band_db(2);
    let high_db = band_db(3);
    let dominant_pitch_hz = estimate_dominant_pitch_hz(buf);
    let spectral_centroid_hz = if mag_sum > 1e-12 {
        freq_w_sum / mag_sum
    } else {
        0.0
    };

    let mut warnings = Vec::new();
    let mut hard_fail = false;
    if non_finite > 0 {
        hard_fail = true;
        warnings.push(format!("{non_finite} NaN/Inf sample(s) detected"));
    }
    if silence_ratio >= 0.98 {
        hard_fail = true;
        warnings.push(format!(
            "audio is effectively silent ({:.1}%)",
            silence_ratio * 100.0
        ));
    }
    if clipped_sample_ratio > 0.01 {
        hard_fail = true;
        warnings.push(format!(
            "digital clipping: {:.2}% of samples",
            clipped_sample_ratio * 100.0
        ));
    }
    if true_peak_dbtp > -0.1 {
        hard_fail = true;
        warnings.push(format!(
            "true peak exceeds ceiling: {true_peak_dbtp:.2} dBTP"
        ));
    }
    if dc_offset.abs() > 0.05 {
        hard_fail = true;
        warnings.push(format!("excessive DC offset: {dc_offset:.4}"));
    }
    if let Some(corr) = stereo_correlation
        && corr < -0.2
    {
        warnings.push(format!(
            "stereo phase inversion risk: correlation {corr:.2}"
        ));
    }
    if loop_seam_delta > 0.15 {
        warnings.push(format!(
            "click risk at loop seam: delta {loop_seam_delta:.3}"
        ));
    }

    AudioHealthMetrics {
        pass: !hard_fail,
        dc_offset: round4(dc_offset),
        clipped_sample_ratio: round4(clipped_sample_ratio),
        non_finite_samples: non_finite,
        silence_ratio: round4(silence_ratio),
        rms_dbfs: round2(rms_dbfs),
        crest_factor_db: round2(crest_factor_db),
        stereo_correlation,
        spectral_centroid_hz: round2(spectral_centroid_hz),
        sub_bass_db,
        bass_db,
        mid_db,
        high_db,
        dominant_pitch_hz,
        loop_seam_delta: round4(loop_seam_delta),
        onset_count,
        warnings,
    }
}

fn estimate_dominant_pitch_hz(buf: &WavBuffer) -> Option<f64> {
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    let win = 2048usize.min(frames);
    if win < 256 {
        return None;
    }
    let sr = buf.sample_rate.max(8000) as f64;
    let mut best_start = 0usize;
    let mut best_energy = 0.0f64;
    let step = (win / 2).max(128);
    let mut pos = 0usize;
    while pos + win <= frames {
        let mut e = 0.0f64;
        for f in pos..(pos + win) {
            let s = buf.samples[f * ch];
            if s.is_finite() {
                e += f64::from(s) * f64::from(s);
            }
        }
        if e > best_energy {
            best_energy = e;
            best_start = pos;
        }
        pos += step;
    }
    if best_energy < 1e-4 {
        return None;
    }
    let mono: Vec<f64> = (0..win)
        .map(|i| {
            (0..ch)
                .map(|c| {
                    let v = buf.samples[(best_start + i) * ch + c];
                    if v.is_finite() { f64::from(v) } else { 0.0 }
                })
                .sum::<f64>()
                / ch as f64
        })
        .collect();
    let lag_min = (sr / 2000.0).floor().max(4.0) as usize;
    let lag_max = (sr / 55.0).ceil().min((win / 2) as f64) as usize;
    if lag_min >= lag_max {
        return None;
    }
    let mut corrs = Vec::with_capacity(lag_max - lag_min + 1);
    let mut best_corr = 0.0f64;
    for lag in lag_min..=lag_max {
        let mut num = 0.0f64;
        let mut d0 = 0.0f64;
        let mut d1 = 0.0f64;
        let len = win - lag;
        for i in 0..len {
            let a = mono[i];
            let b = mono[i + lag];
            num += a * b;
            d0 += a * a;
            d1 += b * b;
        }
        let den = (d0 * d1).sqrt();
        let corr = if den > 1e-9 { num / den } else { 0.0 };
        best_corr = best_corr.max(corr);
        corrs.push((lag, corr));
    }
    if best_corr <= 0.65 {
        return None;
    }
    let threshold = (best_corr * 0.9).max(0.65);
    let mut best_lag = 0usize;
    let mut in_peak = false;
    let mut peak_lag = 0usize;
    let mut peak_corr = 0.0f64;
    for (lag, corr) in corrs {
        if corr >= threshold {
            if !in_peak || corr > peak_corr {
                in_peak = true;
                peak_lag = lag;
                peak_corr = corr;
            }
        } else if in_peak {
            best_lag = peak_lag;
            break;
        }
    }
    if best_lag == 0 && in_peak {
        best_lag = peak_lag;
    }
    (best_lag > 0).then(|| round2(sr / best_lag as f64))
}

fn spectrogram_color(norm_db: f32) -> [u8; 3] {
    let t = norm_db.clamp(0.0, 1.0);
    if t < 0.25 {
        let u = t / 0.25;
        [
            (16.0 + 38.0 * u) as u8,
            (14.0 + 10.0 * u) as u8,
            (40.0 + 82.0 * u) as u8,
        ]
    } else if t < 0.55 {
        let u = (t - 0.25) / 0.30;
        [
            (54.0 + 148.0 * u) as u8,
            (24.0 + 18.0 * u) as u8,
            (122.0 + 10.0 * u) as u8,
        ]
    } else if t < 0.82 {
        let u = (t - 0.55) / 0.27;
        [
            (202.0 + 50.0 * u) as u8,
            (42.0 + 128.0 * u) as u8,
            (132.0 - 110.0 * u) as u8,
        ]
    } else {
        let u = (t - 0.82) / 0.18;
        [255, (170.0 + 82.0 * u) as u8, (22.0 + 180.0 * u) as u8]
    }
}

pub fn render_audio_diagnostic_rgba8(
    buf: &WavBuffer,
    report: &AudioAnalysisReport,
    width: u32,
    height: u32,
) -> (u32, u32, Vec<u8>) {
    let w = width.clamp(320, 1024);
    let h = height.clamp(240, 768);
    let mut out = vec![0u8; (w * h * 4) as usize];
    fill_rect_rgba8(&mut out, w, h, 0, 0, w, h, [14, 16, 24, 255]);

    let header_h = 24u32;
    fill_rect_rgba8(&mut out, w, h, 0, 0, w, header_h, [24, 28, 42, 255]);
    let status = if report.health.pass { "PASS" } else { "FAIL" };
    let header_txt = format!(
        "DUR {}MS  LUFS {:.1}  PK {:.1}  SIL {:.0}%  CLIP {:.1}%  CEN {:.0}HZ  {}",
        report.duration_ms,
        report.integrated_lufs,
        report.true_peak_dbtp,
        report.health.silence_ratio * 100.0,
        report.health.clipped_sample_ratio * 100.0,
        report.health.spectral_centroid_hz,
        status
    );
    let status_rgb = if report.health.pass {
        [152, 236, 176]
    } else {
        [255, 132, 132]
    };
    draw_ascii_text_rgba8(&mut out, w, h, 8, 8, &header_txt, status_rgb, 1);

    let left = 46u32;
    let right = 8u32;
    let plot_w = w.saturating_sub(left + right).max(32);
    let body_h = h.saturating_sub(header_h + 28);
    let wave_y = header_h + 4;
    let wave_h = (body_h * 22 / 100).max(40);
    let spec_y = wave_y + wave_h + 4;
    let spec_h = (body_h * 56 / 100).max(80);
    let rms_y = spec_y + spec_h + 4;
    let rms_h = h.saturating_sub(rms_y + 18).max(30);

    fill_rect_rgba8(
        &mut out,
        w,
        h,
        left,
        wave_y,
        plot_w,
        wave_h,
        [20, 24, 34, 255],
    );
    fill_rect_rgba8(
        &mut out,
        w,
        h,
        left,
        spec_y,
        plot_w,
        spec_h,
        [12, 12, 28, 255],
    );
    fill_rect_rgba8(
        &mut out,
        w,
        h,
        left,
        rms_y,
        plot_w,
        rms_h,
        [20, 24, 34, 255],
    );

    draw_ascii_text_rgba8(&mut out, w, h, 4, wave_y + 6, "WAVE", [180, 198, 224], 1);
    draw_ascii_text_rgba8(&mut out, w, h, 4, spec_y + 6, "NYQ", [180, 198, 224], 1);
    draw_ascii_text_rgba8(
        &mut out,
        w,
        h,
        4,
        spec_y + spec_h / 3,
        "4KHZ",
        [148, 166, 192],
        1,
    );
    draw_ascii_text_rgba8(
        &mut out,
        w,
        h,
        4,
        spec_y + spec_h * 2 / 3,
        "1KHZ",
        [148, 166, 192],
        1,
    );
    draw_ascii_text_rgba8(
        &mut out,
        w,
        h,
        4,
        spec_y + spec_h.saturating_sub(10),
        "50HZ",
        [148, 166, 192],
        1,
    );
    draw_ascii_text_rgba8(&mut out, w, h, 4, rms_y + 6, "RMS", [180, 198, 224], 1);

    let mid_y = wave_y + wave_h / 2;
    fill_rect_rgba8(&mut out, w, h, left, mid_y, plot_w, 1, [54, 68, 92, 255]);

    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    let sr = buf.sample_rate.max(8000) as f64;
    if frames > 0 {
        for px in 0..plot_w {
            let f0 = (px as usize * frames) / plot_w as usize;
            let f1 = (((px + 1) as usize * frames) / plot_w as usize)
                .max(f0 + 1)
                .min(frames);
            let mut min_s = 0.0f32;
            let mut max_s = 0.0f32;
            let mut clipped = false;
            let mut energy = 0.0f64;
            let mut count = 0usize;
            for f in f0..f1 {
                for c in 0..ch {
                    let s = buf.samples[f * ch + c];
                    if s.is_finite() {
                        min_s = min_s.min(s);
                        max_s = max_s.max(s);
                        if s.abs() >= 0.999 {
                            clipped = true;
                        }
                        energy += f64::from(s) * f64::from(s);
                        count += 1;
                    }
                }
            }
            let half_h = (wave_h / 2).saturating_sub(2) as f32;
            let y_top = (mid_y as f32 - max_s.clamp(-1.0, 1.0) * half_h).round() as u32;
            let y_bot = (mid_y as f32 - min_s.clamp(-1.0, 1.0) * half_h).round() as u32;
            let col_h = y_bot.saturating_sub(y_top).max(1);
            let color = if clipped {
                [255, 72, 72, 255]
            } else {
                [92, 208, 255, 255]
            };
            fill_rect_rgba8(&mut out, w, h, left + px, y_top, 1, col_h, color);

            let db = if count > 0 && energy > 0.0 {
                (10.0 * (energy / count as f64).log10()).clamp(-80.0, 0.0)
            } else {
                -80.0
            };
            let norm = (db + 80.0) / 80.0;
            let bar_h = (norm * (rms_h.saturating_sub(4) as f64)).round() as u32;
            if bar_h > 0 {
                fill_rect_rgba8(
                    &mut out,
                    w,
                    h,
                    left + px,
                    rms_y + rms_h.saturating_sub(2 + bar_h),
                    1,
                    bar_h,
                    [116, 232, 168, 255],
                );
            }
        }

        let n_fft = 1024usize;
        let half = n_fft / 2;
        let f_min = 50.0_f64;
        let f_max = (sr * 0.5).max(f_min + 1.0);
        let log_ratio = (f_max / f_min).ln();
        let mut re = vec![0.0f32; n_fft];
        let mut im = vec![0.0f32; n_fft];
        let mut mags = vec![0.0f32; half];
        for px in 0..plot_w {
            let center = (px as usize * frames) / plot_w as usize;
            let start = center.saturating_sub(n_fft / 2);
            for i in 0..n_fft {
                let fi = start + i;
                let mono = if fi < frames {
                    (0..ch)
                        .map(|c| {
                            let s = buf.samples[fi * ch + c];
                            if s.is_finite() { s } else { 0.0 }
                        })
                        .sum::<f32>()
                        / ch as f32
                } else {
                    0.0
                };
                let win_v = 0.5 * (1.0 - (2.0 * PI * i as f32 / (n_fft - 1) as f32).cos());
                re[i] = mono * win_v;
                im[i] = 0.0;
            }
            fft_in_place(&mut re, &mut im);
            for k in 0..half {
                mags[k] = (re[k] * re[k] + im[k] * im[k]).sqrt() / (half as f32);
            }
            for py in 0..spec_h {
                let frac = 1.0 - py as f64 / (spec_h.saturating_sub(1).max(1)) as f64;
                let hz = f_min * (log_ratio * frac).exp();
                let bin = ((hz * n_fft as f64 / sr).round() as usize).clamp(1, half - 1);
                let db = if mags[bin] > 1e-7 {
                    20.0 * mags[bin].log10()
                } else {
                    -96.0
                };
                let rgb = spectrogram_color((db + 80.0) / 80.0);
                let idx = (((spec_y + py) * w + (left + px)) * 4) as usize;
                out[idx] = rgb[0];
                out[idx + 1] = rgb[1];
                out[idx + 2] = rgb[2];
                out[idx + 3] = 255;
            }
        }
    }

    let f0_txt = report
        .health
        .dominant_pitch_hz
        .map(|hz| format!("{hz:.0}HZ"))
        .unwrap_or_else(|| "NONE".to_string());
    let footer = format!(
        "SUB {:.0}DB  BASS {:.0}DB  MID {:.0}DB  HIGH {:.0}DB  F0 {}",
        report.health.sub_bass_db,
        report.health.bass_db,
        report.health.mid_db,
        report.health.high_db,
        f0_txt
    );
    fill_rect_rgba8(
        &mut out,
        w,
        h,
        0,
        h.saturating_sub(14),
        w,
        14,
        [20, 24, 36, 255],
    );
    draw_ascii_text_rgba8(
        &mut out,
        w,
        h,
        8,
        h.saturating_sub(11),
        &footer,
        [188, 206, 232],
        1,
    );

    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_health_flags_defects_and_renders_diagnostic_chart() {
        let sr = 44100u32;
        let samples: Vec<f32> = (0..22050)
            .map(|i| (2.0 * PI * 440.0 * i as f32 / sr as f32).sin() * 0.5)
            .collect();
        let tone = WavBuffer {
            sample_rate: sr,
            channels: 1,
            samples,
        };
        let report = analyze_audio(&tone);
        assert!(report.health.pass);
        assert!(report.health.spectral_centroid_hz > 300.0);
        assert!(report.health.spectral_centroid_hz < 800.0);
        let pitch = report.health.dominant_pitch_hz.expect("pitch detected");
        assert!((420.0..=460.0).contains(&pitch), "got pitch {pitch}");
        assert!(report.health.mid_db > report.health.sub_bass_db);

        let (cw, ch, chart) = render_audio_diagnostic_rgba8(&tone, &report, 640, 420);
        assert_eq!((cw, ch), (640, 420));
        assert_eq!(chart.len(), 640 * 420 * 4);
        assert!(chart.as_chunks::<4>().0.iter().any(|p| p[0] > 150));

        let bad = WavBuffer {
            sample_rate: sr,
            channels: 1,
            samples: vec![1.0; 1024],
        };
        let bad_report = analyze_audio(&bad);
        assert!(!bad_report.health.pass);
        assert!(bad_report.health.clipped_sample_ratio > 0.99);
        assert!(bad_report.health.dc_offset > 0.9);

        let silent = WavBuffer {
            sample_rate: sr,
            channels: 1,
            samples: vec![0.0; 4096],
        };
        assert!(!analyze_audio(&silent).health.pass);
    }
}
