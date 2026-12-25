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
    let true_peak = buf.samples.iter().fold(0.0f32, |acc, &s| acc.max(s.abs())) as f64;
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

fn compute_integrated_lufs(buf: &WavBuffer) -> f64 {
    if buf.samples.is_empty() {
        return -70.0;
    }
    let ch = buf.channels.max(1) as usize;
    let frames = buf.samples.len() / ch;
    if frames == 0 {
        return -70.0;
    }
    let mut energy = 0.0f64;
    for f in 0..frames {
        let mut frame_sum = 0.0f64;
        for c in 0..ch {
            let s = buf.samples[f * ch + c] as f64;
            frame_sum += s * s;
        }
        energy += frame_sum / ch as f64;
    }
    let mean_sq = energy / frames as f64;
    if mean_sq <= 1e-10 {
        -70.0
    } else {
        -0.691 + 10.0 * mean_sq.log10()
    }
}
