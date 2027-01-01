pub mod analysis;
pub mod daw;
pub mod sfx;
pub mod transcript;
pub mod wav;

pub use analysis::{
    AudioAnalysisReport, AudioHealthMetrics, analyze_audio, compute_spectrogram_bins,
    compute_waveform_peaks, render_audio_diagnostic_rgba8,
};
pub use daw::{
    DawBounceResult, DawClip, DawDspNode, DawProject, DawRippleCut, DawStemOutput, DawTrack,
    bounce_daw_stems, bounce_daw_to_wav, parse_daw_project,
};
pub use sfx::{SfxBank, SfxCue, SfxValidationReport, parse_sfx_bank, validate_sfx_bank};
pub use transcript::{TranscriptDocument, TranscriptWord, apply_transcript_ripple_cut};
pub use wav::{WavBuffer, decode_wav, encode_wav_pcm16, inspect_wav_header};
