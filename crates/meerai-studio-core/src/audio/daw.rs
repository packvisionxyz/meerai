use std::collections::BTreeMap;
use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::audio::analysis::{AudioAnalysisReport, analyze_audio};
use crate::audio::wav::{WavBuffer, encode_wav_pcm16};
use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DawDspNode {
    Gain {
        db: f32,
    },
    LowPass {
        cutoff_hz: f32,
    },
    HighPass {
        cutoff_hz: f32,
    },
    Eq3Band {
        low_db: f32,
        mid_db: f32,
        high_db: f32,
        #[serde(default = "default_low_hz")]
        low_hz: f32,
        #[serde(default = "default_high_hz")]
        high_hz: f32,
    },
    Reverb {
        mix: f32,
    },
    Compressor {
        threshold_db: f32,
        ratio: f32,
    },
    Limiter {
        ceiling_db: f32,
    },
    SineSynth {
        freq_hz: f32,
        amplitude: f32,
    },
}

fn default_low_hz() -> f32 {
    200.0
}

fn default_high_hz() -> f32 {
    4000.0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DawRippleCut {
    pub cut_start_ms: u64,
    pub cut_end_ms: u64,
    pub crossfade_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DawClip {
    pub id: String,
    pub asset_rel_path: String,
    pub start_ms: u64,
    pub duration_ms: u64,
    #[serde(default)]
    pub in_ms: u64,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default)]
    pub fade_in_ms: u64,
    #[serde(default)]
    pub fade_out_ms: u64,
    #[serde(default)]
    pub ripple_cuts: Vec<DawRippleCut>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DawTrack {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub dsp_nodes: Vec<DawDspNode>,
    #[serde(default)]
    pub clips: Vec<DawClip>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DawProject {
    pub id: String,
    #[serde(default = "default_sr")]
    pub sample_rate: u32,
    pub duration_ms: u64,
    #[serde(default)]
    pub master_gain_db: f32,
    #[serde(default)]
    pub tracks: Vec<DawTrack>,
}

fn default_sr() -> u32 {
    48000
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DawBounceResult {
    pub wav_bytes: Vec<u8>,
    pub analysis: AudioAnalysisReport,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DawStemOutput {
    pub track_id: String,
    pub track_name: String,
    pub wav_bytes: Vec<u8>,
    pub analysis: AudioAnalysisReport,
}

pub fn parse_daw_project(raw: &str) -> Result<DawProject, KernelError> {
    let daw: DawProject = parse_jsonc(raw)?;
    if daw.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "daw project id must not be empty".to_string(),
        ));
    }
    if !(8000..=192000).contains(&daw.sample_rate) {
        return Err(KernelError::Validation(
            "daw sample_rate must be between 8000 and 192000".to_string(),
        ));
    }
    Ok(daw)
}

fn render_track_buffer(
    track: &DawTrack,
    sr: u32,
    total_frames: usize,
    assets: &BTreeMap<String, WavBuffer>,
) -> Vec<f32> {
    let mut track_buf = vec![0.0f32; total_frames * 2];
    for clip in &track.clips {
        let start_frame = ((clip.start_ms as f64 / 1000.0) * sr as f64).round() as usize;
        let len_frames = ((clip.duration_ms as f64 / 1000.0) * sr as f64).round() as usize;
        let in_frame = ((clip.in_ms as f64 / 1000.0) * sr as f64).round() as usize;
        let clip_gain = db_to_lin(clip.gain_db);
        if let Some(src) = assets.get(&clip.asset_rel_path) {
            let rendered = render_clip_with_cuts_and_fades(src, sr, clip, in_frame, len_frames);
            let out_frames = rendered.len() / 2;
            for i in 0..out_frames {
                let dst_f = start_frame + i;
                if dst_f >= total_frames {
                    break;
                }
                track_buf[dst_f * 2] += rendered[i * 2] * clip_gain;
                track_buf[dst_f * 2 + 1] += rendered[i * 2 + 1] * clip_gain;
            }
        }
    }

    for node in &track.dsp_nodes {
        apply_dsp(&mut track_buf, sr, node);
    }

    let gain = db_to_lin(track.gain_db);
    let pan = track.pan.clamp(-1.0, 1.0);
    let pan_l = ((1.0 - pan) * 0.5).sqrt();
    let pan_r = ((1.0 + pan) * 0.5).sqrt();
    for f in 0..total_frames {
        track_buf[f * 2] *= gain * pan_l;
        track_buf[f * 2 + 1] *= gain * pan_r;
    }
    track_buf
}

fn render_clip_with_cuts_and_fades(
    src: &WavBuffer,
    sr: u32,
    clip: &DawClip,
    in_frame: usize,
    requested_len: usize,
) -> Vec<f32> {
    let src_ch = src.channels.max(1) as usize;
    let src_frames = src.samples.len() / src_ch;
    let sample_at = |frame_idx: usize| -> (f32, f32) {
        if frame_idx >= src_frames {
            return (0.0, 0.0);
        }
        let l = src.samples[frame_idx * src_ch];
        let r = if src_ch > 1 {
            src.samples[frame_idx * src_ch + 1]
        } else {
            l
        };
        (l, r)
    };

    let mut out = if clip.ripple_cuts.is_empty() {
        let len = requested_len.min(src_frames.saturating_sub(in_frame));
        let mut buf = Vec::with_capacity(len * 2);
        for i in 0..len {
            let (l, r) = sample_at(in_frame + i);
            buf.push(l);
            buf.push(r);
        }
        buf
    } else {
        let mut cuts = clip.ripple_cuts.clone();
        cuts.sort_by_key(|c| c.cut_start_ms);
        let mut total_cut_frames = 0usize;
        for c in &cuts {
            let s = ((c.cut_start_ms as f64 / 1000.0) * sr as f64).round() as usize;
            let e = ((c.cut_end_ms as f64 / 1000.0) * sr as f64).round() as usize;
            total_cut_frames = total_cut_frames.saturating_add(e.saturating_sub(s));
        }
        let source_span = requested_len
            .saturating_add(total_cut_frames)
            .min(src_frames.saturating_sub(in_frame));
        let mut buf: Vec<f32> = Vec::with_capacity(requested_len * 2);
        let mut cursor = 0usize;
        let mut pending_xfade = 0usize;
        for cut in &cuts {
            let cs = (((cut.cut_start_ms as f64 / 1000.0) * sr as f64).round() as usize)
                .min(source_span);
            let ce = (((cut.cut_end_ms as f64 / 1000.0) * sr as f64).round() as usize)
                .min(source_span);
            if ce <= cs || ce <= cursor {
                continue;
            }
            if cs > cursor {
                let seg_len = cs - cursor;
                let xf = pending_xfade.min(buf.len() / 2).min(seg_len);
                if xf > 0 {
                    let base = (buf.len() / 2) - xf;
                    for i in 0..xf {
                        let u = i as f32 / xf as f32;
                        let out_g = ((1.0 - u) * PI * 0.5).sin();
                        let in_g = (u * PI * 0.5).sin();
                        let (l, r) = sample_at(in_frame + cursor + i);
                        buf[(base + i) * 2] = buf[(base + i) * 2] * out_g + l * in_g;
                        buf[(base + i) * 2 + 1] = buf[(base + i) * 2 + 1] * out_g + r * in_g;
                    }
                    for i in xf..seg_len {
                        let (l, r) = sample_at(in_frame + cursor + i);
                        buf.push(l);
                        buf.push(r);
                    }
                } else {
                    for i in 0..seg_len {
                        let (l, r) = sample_at(in_frame + cursor + i);
                        buf.push(l);
                        buf.push(r);
                    }
                }
            }
            cursor = ce;
            pending_xfade = ((cut.crossfade_ms as f64 / 1000.0) * sr as f64).round() as usize;
        }
        if cursor < source_span {
            let seg_len = source_span - cursor;
            let xf = pending_xfade.min(buf.len() / 2).min(seg_len);
            if xf > 0 {
                let base = (buf.len() / 2) - xf;
                for i in 0..xf {
                    let u = i as f32 / xf as f32;
                    let out_g = ((1.0 - u) * PI * 0.5).sin();
                    let in_g = (u * PI * 0.5).sin();
                    let (l, r) = sample_at(in_frame + cursor + i);
                    buf[(base + i) * 2] = buf[(base + i) * 2] * out_g + l * in_g;
                    buf[(base + i) * 2 + 1] = buf[(base + i) * 2 + 1] * out_g + r * in_g;
                }
                for i in xf..seg_len {
                    let (l, r) = sample_at(in_frame + cursor + i);
                    buf.push(l);
                    buf.push(r);
                }
            } else {
                for i in 0..seg_len {
                    let (l, r) = sample_at(in_frame + cursor + i);
                    buf.push(l);
                    buf.push(r);
                }
            }
        }
        buf
    };

    let out_frames = out.len() / 2;
    let fade_in_frames = (((clip.fade_in_ms as f64 / 1000.0) * sr as f64).round() as usize)
        .min(out_frames);
    let fade_out_frames = (((clip.fade_out_ms as f64 / 1000.0) * sr as f64).round() as usize)
        .min(out_frames);
    if fade_in_frames > 0 {
        for i in 0..fade_in_frames {
            let g = (i as f32 / fade_in_frames as f32 * PI * 0.5).sin();
            out[i * 2] *= g;
            out[i * 2 + 1] *= g;
        }
    }
    if fade_out_frames > 0 {
        let start = out_frames - fade_out_frames;
        for i in 0..fade_out_frames {
            let g = ((fade_out_frames - i) as f32 / fade_out_frames as f32 * PI * 0.5).sin();
            out[(start + i) * 2] *= g;
            out[(start + i) * 2 + 1] *= g;
        }
    }
    out
}

pub fn bounce_daw_to_wav(
    daw: &DawProject,
    assets: &BTreeMap<String, WavBuffer>,
) -> Result<DawBounceResult, KernelError> {
    let sr = daw.sample_rate;
    let total_frames = ((daw.duration_ms as f64 / 1000.0) * sr as f64).round() as usize;
    let total_frames = total_frames.min((sr as usize).saturating_mul(120));
    let mut mix = vec![0.0f32; total_frames * 2];
    let any_solo = daw.tracks.iter().any(|t| t.solo);

    for track in &daw.tracks {
        let active = if any_solo { track.solo } else { !track.muted };
        if !active {
            continue;
        }
        let track_buf = render_track_buffer(track, sr, total_frames, assets);
        for i in 0..mix.len() {
            mix[i] += track_buf[i];
        }
    }

    let master_gain = db_to_lin(daw.master_gain_db);
    for s in &mut mix {
        *s = (*s * master_gain).clamp(-1.0, 1.0);
    }

    let buf = WavBuffer {
        sample_rate: sr,
        channels: 2,
        samples: mix,
    };
    let analysis = analyze_audio(&buf);
    let wav_bytes = encode_wav_pcm16(&buf);
    Ok(DawBounceResult {
        wav_bytes,
        analysis,
    })
}

pub fn bounce_daw_stems(
    daw: &DawProject,
    assets: &BTreeMap<String, WavBuffer>,
) -> Result<Vec<DawStemOutput>, KernelError> {
    let sr = daw.sample_rate;
    let total_frames = ((daw.duration_ms as f64 / 1000.0) * sr as f64).round() as usize;
    let total_frames = total_frames.min((sr as usize).saturating_mul(120));
    let any_solo = daw.tracks.iter().any(|t| t.solo);
    let mut stems = Vec::new();
    for track in &daw.tracks {
        let active = if any_solo { track.solo } else { !track.muted };
        if !active {
            continue;
        }
        let mut track_buf = render_track_buffer(track, sr, total_frames, assets);
        for s in &mut track_buf {
            *s = s.clamp(-1.0, 1.0);
        }
        let buf = WavBuffer {
            sample_rate: sr,
            channels: 2,
            samples: track_buf,
        };
        let analysis = analyze_audio(&buf);
        let wav_bytes = encode_wav_pcm16(&buf);
        stems.push(DawStemOutput {
            track_id: track.id.clone(),
            track_name: track.name.clone(),
            wav_bytes,
            analysis,
        });
    }
    Ok(stems)
}

fn db_to_lin(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

#[derive(Clone, Copy)]
struct BiquadF32 {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl BiquadF32 {
    fn from_raw(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        let inv = if a0.abs() > 1e-9 { 1.0 / a0 } else { 1.0 };
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    fn low_shelf(sr: f32, freq: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq.clamp(20.0, sr * 0.45) / sr.max(1.0);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() * 0.5 * (2.0_f32).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        Self::from_raw(
            a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
            a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
            (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
            (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
        )
    }

    fn high_shelf(sr: f32, freq: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq.clamp(20.0, sr * 0.45) / sr.max(1.0);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() * 0.5 * (2.0_f32).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        Self::from_raw(
            a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
            a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
            (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
            2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
            (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
        )
    }

    fn peaking(sr: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq.clamp(20.0, sr * 0.45) / sr.max(1.0);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        Self::from_raw(
            1.0 + alpha * a,
            -2.0 * cos_w0,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos_w0,
            1.0 - alpha / a,
        )
    }

    fn process_stereo(&mut self, buf: &mut [f32]) {
        for frame in buf.as_chunks_mut::<2>().0 {
            let xl = frame[0];
            let yl = self.b0 * xl + self.z1_l;
            self.z1_l = self.b1 * xl - self.a1 * yl + self.z2_l;
            self.z2_l = self.b2 * xl - self.a2 * yl;
            frame[0] = yl;

            let xr = frame[1];
            let yr = self.b0 * xr + self.z1_r;
            self.z1_r = self.b1 * xr - self.a1 * yr + self.z2_r;
            self.z2_r = self.b2 * xr - self.a2 * yr;
            frame[1] = yr;
        }
    }
}

fn apply_dsp(buf: &mut [f32], sr: u32, node: &DawDspNode) {
    match *node {
        DawDspNode::Gain { db } => {
            let g = db_to_lin(db);
            for s in buf.iter_mut() {
                *s *= g;
            }
        }
        DawDspNode::LowPass { cutoff_hz } => {
            let dt = 1.0 / sr.max(1) as f32;
            let rc = 1.0 / (2.0 * PI * cutoff_hz.max(20.0));
            let alpha = dt / (rc + dt);
            let mut prev_l = 0.0f32;
            let mut prev_r = 0.0f32;
            for frame in buf.as_chunks_mut::<2>().0 {
                prev_l += alpha * (frame[0] - prev_l);
                prev_r += alpha * (frame[1] - prev_r);
                frame[0] = prev_l;
                frame[1] = prev_r;
            }
        }
        DawDspNode::HighPass { cutoff_hz } => {
            let dt = 1.0 / sr.max(1) as f32;
            let rc = 1.0 / (2.0 * PI * cutoff_hz.max(20.0));
            let alpha = rc / (rc + dt);
            let mut prev_xl = 0.0f32;
            let mut prev_xr = 0.0f32;
            let mut prev_yl = 0.0f32;
            let mut prev_yr = 0.0f32;
            for frame in buf.as_chunks_mut::<2>().0 {
                let yl = alpha * (prev_yl + frame[0] - prev_xl);
                let yr = alpha * (prev_yr + frame[1] - prev_xr);
                prev_xl = frame[0];
                prev_xr = frame[1];
                prev_yl = yl;
                prev_yr = yr;
                frame[0] = yl;
                frame[1] = yr;
            }
        }
        DawDspNode::Eq3Band {
            low_db,
            mid_db,
            high_db,
            low_hz,
            high_hz,
        } => {
            let sr_f = sr.max(8000) as f32;
            let mid_hz = (low_hz.max(40.0) * high_hz.max(low_hz + 100.0)).sqrt();
            if low_db.abs() > 1e-3 {
                BiquadF32::low_shelf(sr_f, low_hz, low_db).process_stereo(buf);
            }
            if mid_db.abs() > 1e-3 {
                BiquadF32::peaking(sr_f, mid_hz, 0.9, mid_db).process_stereo(buf);
            }
            if high_db.abs() > 1e-3 {
                BiquadF32::high_shelf(sr_f, high_hz, high_db).process_stereo(buf);
            }
        }
        DawDspNode::Reverb { mix } => {
            let m = mix.clamp(0.0, 1.0);
            let delay = (sr as usize / 20).max(16) * 2;
            if buf.len() > delay {
                for i in delay..buf.len() {
                    buf[i] += buf[i - delay] * m * 0.4;
                }
            }
        }
        DawDspNode::Compressor {
            threshold_db,
            ratio,
        } => {
            let thresh = db_to_lin(threshold_db).max(1e-4);
            let r = ratio.max(1.0);
            for s in buf.iter_mut() {
                let a = s.abs();
                if a > thresh {
                    let over = a - thresh;
                    let compressed = thresh + over / r;
                    *s = s.signum() * compressed;
                }
            }
        }
        DawDspNode::Limiter { ceiling_db } => {
            let ceiling = db_to_lin(ceiling_db).clamp(1e-4, 1.0);
            let release = (-1.0 / (sr.max(8000) as f32 * 0.08)).exp();
            let mut env = 1.0f32;
            for frame in buf.as_chunks_mut::<2>().0 {
                let peak = frame[0].abs().max(frame[1].abs());
                let target_gain = if peak > ceiling {
                    ceiling / peak
                } else {
                    1.0
                };
                if target_gain < env {
                    env = target_gain;
                } else {
                    env = env * release + target_gain * (1.0 - release);
                }
                frame[0] = (frame[0] * env).clamp(-ceiling, ceiling);
                frame[1] = (frame[1] * env).clamp(-ceiling, ceiling);
            }
        }
        DawDspNode::SineSynth { freq_hz, amplitude } => {
            let amp = amplitude.clamp(0.0, 1.0);
            let step = 2.0 * PI * freq_hz.max(20.0) / sr.max(1) as f32;
            for (i, frame) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let s = (i as f32 * step).sin() * amp;
                frame[0] += s;
                frame[1] += s;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::wav::decode_wav;

    #[test]
    fn bounces_multitrack_daw_offline_with_solo_dsp_and_lufs() {
        let daw = parse_daw_project(
            r#"{
                "id": "theme",
                "sample_rate": 16000,
                "duration_ms": 200,
                "tracks": [
                    {
                        "id": "synth",
                        "name": "Lead",
                        "solo": true,
                        "dsp_nodes": [
                            { "type": "sine_synth", "freq_hz": 440.0, "amplitude": 0.5 },
                            { "type": "low_pass", "cutoff_hz": 1200.0 }
                        ],
                        "clips": []
                    },
                    {
                        "id": "muted",
                        "name": "Muted",
                        "muted": false,
                        "solo": false,
                        "dsp_nodes": [{ "type": "sine_synth", "freq_hz": 880.0, "amplitude": 0.9 }],
                        "clips": []
                    }
                ]
            }"#,
        )
        .unwrap();
        let res = bounce_daw_to_wav(&daw, &BTreeMap::new()).unwrap();
        assert_eq!(&res.wav_bytes[0..4], b"RIFF");
        assert_eq!(&res.wav_bytes[8..12], b"WAVE");
        assert!(res.analysis.integrated_lufs > -30.0);
        assert!(res.analysis.true_peak_dbtp <= 0.0);
        assert!(!res.analysis.waveform_peaks.is_empty());
        assert!(!res.analysis.spectrogram_bins.is_empty());
        let decoded = decode_wav(&res.wav_bytes).unwrap();
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.sample_rate, 16000);
    }

    #[test]
    fn applies_fades_ripple_cuts_eq_limiter_and_exports_stems() {
        let sr = 16000u32;
        let frames = 8000usize;
        let samples: Vec<f32> = (0..frames)
            .map(|i| {
                if (1600..3200).contains(&i) {
                    0.95
                } else {
                    (2.0 * PI * 440.0 * i as f32 / sr as f32).sin() * 0.8
                }
            })
            .collect();
        let mut assets = BTreeMap::new();
        assets.insert(
            "assets/audio/vo.wav".to_string(),
            WavBuffer {
                sample_rate: sr,
                channels: 1,
                samples,
            },
        );
        let daw = parse_daw_project(
            r#"{
                "id": "mix",
                "sample_rate": 16000,
                "duration_ms": 500,
                "tracks": [
                    {
                        "id": "vo",
                        "name": "Voice",
                        "dsp_nodes": [
                            { "type": "eq3_band", "low_db": -2.0, "mid_db": 2.0, "high_db": 1.0 },
                            { "type": "limiter", "ceiling_db": -3.0 }
                        ],
                        "clips": [{
                            "id": "c1",
                            "asset_rel_path": "assets/audio/vo.wav",
                            "start_ms": 0,
                            "duration_ms": 400,
                            "fade_in_ms": 20,
                            "fade_out_ms": 20,
                            "ripple_cuts": [{ "cut_start_ms": 100, "cut_end_ms": 200, "crossfade_ms": 15 }]
                        }]
                    },
                    {
                        "id": "bed",
                        "name": "Bed",
                        "dsp_nodes": [{ "type": "sine_synth", "freq_hz": 220.0, "amplitude": 0.25 }],
                        "clips": []
                    }
                ]
            }"#,
        )
        .unwrap();
        let res = bounce_daw_to_wav(&daw, &assets).unwrap();
        let decoded = decode_wav(&res.wav_bytes).unwrap();
        assert!(decoded.samples[0].abs() < decoded.samples[400].abs());

        let stems = bounce_daw_stems(&daw, &assets).unwrap();
        assert_eq!(stems.len(), 2);
        assert_eq!(stems[0].track_id, "vo");
        assert!(
            stems[0].analysis.true_peak_dbtp <= -2.8,
            "expected limiter ceiling near -3 dBTP, got {}",
            stems[0].analysis.true_peak_dbtp
        );
        assert_eq!(stems[1].track_id, "bed");
    }
}
