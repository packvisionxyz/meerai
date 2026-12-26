use std::collections::BTreeMap;
use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::audio::analysis::{AudioAnalysisReport, analyze_audio};
use crate::audio::wav::{WavBuffer, encode_wav_pcm16};
use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DawDspNode {
    Gain { db: f32 },
    LowPass { cutoff_hz: f32 },
    HighPass { cutoff_hz: f32 },
    Reverb { mix: f32 },
    Compressor { threshold_db: f32, ratio: f32 },
    SineSynth { freq_hz: f32, amplitude: f32 },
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
        let mut track_buf = vec![0.0f32; total_frames * 2];
        for clip in &track.clips {
            let start_frame = ((clip.start_ms as f64 / 1000.0) * sr as f64).round() as usize;
            let len_frames = ((clip.duration_ms as f64 / 1000.0) * sr as f64).round() as usize;
            let in_frame = ((clip.in_ms as f64 / 1000.0) * sr as f64).round() as usize;
            let clip_gain = db_to_lin(clip.gain_db);
            if let Some(src) = assets.get(&clip.asset_rel_path) {
                let src_ch = src.channels.max(1) as usize;
                let src_frames = src.samples.len() / src_ch;
                for i in 0..len_frames {
                    let dst_f = start_frame + i;
                    let src_f = in_frame + i;
                    if dst_f >= total_frames || src_f >= src_frames {
                        break;
                    }
                    let l = src.samples[src_f * src_ch];
                    let r = if src_ch > 1 {
                        src.samples[src_f * src_ch + 1]
                    } else {
                        l
                    };
                    track_buf[dst_f * 2] += l * clip_gain;
                    track_buf[dst_f * 2 + 1] += r * clip_gain;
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
            mix[f * 2] += track_buf[f * 2] * gain * pan_l;
            mix[f * 2 + 1] += track_buf[f * 2 + 1] * gain * pan_r;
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

fn db_to_lin(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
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
}
