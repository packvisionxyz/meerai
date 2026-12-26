use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, MAX_ASSET_BYTES};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WavBuffer {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WavHeaderInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub audio_format: u16,
    pub duration_ms: u64,
}

impl WavBuffer {
    pub fn frame_count(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / self.channels as usize
        }
    }

    pub fn duration_ms(&self) -> u64 {
        if self.sample_rate == 0 {
            0
        } else {
            ((self.frame_count() as f64 / self.sample_rate as f64) * 1000.0).round() as u64
        }
    }
}

pub fn inspect_wav_header(bytes: &[u8]) -> Result<WavHeaderInfo, KernelError> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(KernelError::Validation(
            "invalid RIFF/WAVE header".to_string(),
        ));
    }
    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_len = 0u32;
    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        if chunk_id == b"fmt " && data_start + 16 <= bytes.len() {
            audio_format = u16::from_le_bytes([bytes[data_start], bytes[data_start + 1]]);
            channels = u16::from_le_bytes([bytes[data_start + 2], bytes[data_start + 3]]);
            sample_rate = u32::from_le_bytes([
                bytes[data_start + 4],
                bytes[data_start + 5],
                bytes[data_start + 6],
                bytes[data_start + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([bytes[data_start + 14], bytes[data_start + 15]]);
        } else if chunk_id == b"data" {
            data_len = chunk_size as u32;
            break;
        }
        let step = chunk_size.saturating_add(chunk_size & 1);
        pos = data_start.saturating_add(step);
    }
    if channels == 0 || sample_rate == 0 || bits_per_sample == 0 {
        return Err(KernelError::Validation("corrupt WAV fmt chunk".to_string()));
    }
    let bytes_per_frame = (channels as u64) * ((bits_per_sample as u64) / 8).max(1);
    let frames = (data_len as u64) / bytes_per_frame;
    let duration_ms = ((frames as f64 / sample_rate as f64) * 1000.0).round() as u64;
    Ok(WavHeaderInfo {
        sample_rate,
        channels,
        bits_per_sample,
        audio_format,
        duration_ms,
    })
}

pub fn decode_wav(bytes: &[u8]) -> Result<WavBuffer, KernelError> {
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(KernelError::Validation(format!(
            "WAV exceeds MAX_ASSET_BYTES ({MAX_ASSET_BYTES})"
        )));
    }
    let info = inspect_wav_header(bytes)?;
    let mut pos = 12usize;
    let mut pcm_slice: &[u8] = &[];
    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_size).min(bytes.len());
        if chunk_id == b"data" {
            pcm_slice = &bytes[data_start..data_end];
            break;
        }
        let step = chunk_size.saturating_add(chunk_size & 1);
        pos = data_start.saturating_add(step);
    }

    let samples = match (info.audio_format, info.bits_per_sample) {
        (1, 16) => pcm_slice
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c) as f32 / 32768.0)
            .collect(),
        (3, 32) => pcm_slice
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c).clamp(-1.0, 1.0))
            .collect(),
        (fmt, bits) => {
            return Err(KernelError::Validation(format!(
                "unsupported WAV format={fmt} bits={bits} (expected PCM16 or Float32)"
            )));
        }
    };
    Ok(WavBuffer {
        sample_rate: info.sample_rate,
        channels: info.channels,
        samples,
    })
}

pub fn encode_wav_pcm16(buf: &WavBuffer) -> Vec<u8> {
    let channels = buf.channels.max(1);
    let sample_rate = buf.sample_rate.max(8000);
    let data_bytes = (buf.samples.len() * 2) as u32;
    let byte_rate = sample_rate * channels as u32 * 2;
    let block_align = channels * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in &buf.samples {
        let q = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}
