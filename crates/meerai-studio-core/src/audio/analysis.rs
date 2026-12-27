use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::audio::wav::WavBuffer;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioAnalysisReport {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub waveform_peaks: Vec<f32>,
    pub spectrogram_bins: Vec<f32>,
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
    AudioAnalysisReport {
        sample_rate: buf.sample_rate,
        channels: buf.channels,
        duration_ms: buf.duration_ms(),
        integrated_lufs: (integrated_lufs * 100.0).round() / 100.0,
        true_peak_dbtp: (true_peak_dbtp * 100.0).round() / 100.0,
        waveform_peaks,
        spectrogram_bins,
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
