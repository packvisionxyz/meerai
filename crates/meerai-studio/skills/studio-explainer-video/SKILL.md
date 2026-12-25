# Studio Code-Driven Explainer Video

Produce broadcast-ready explainer videos, product reels, and educational shorts deterministically in code (Three.js, Canvas, SVG, Motion Canvas) with zero AI video-generation API cost.

## 1. Script and Visual Beat Plan

Break the topic into tight narration beats (one idea per beat, 4–10 seconds each):

- For each beat record: spoken narration text, visual archetype, on-screen headline (max 6 words), key transition cue, and SFX marker.
- Keep source clips immutable and store scripts under `assets/scripts/`.

## 2. Audio-First Duration Lock

Synthesize voiceover **before** finalizing animation timing:

1. Generate one WAV/MP3 segment per beat via configured TTS (`studio_generate_media(modality: "tts")`) or local TTS tooling.
2. Measure exact duration of each audio segment in milliseconds.
3. Build a master beat timeline JSON where every scene transition starts at exact cumulative measured duration plus intentional pause gaps.

## 3. Deterministic Scene Authoring

Drive visuals strictly from measured timeline time `t`:

- Implement a pure `renderFrame(tSec)` entry point in Motion Canvas, Three.js, Canvas 2D, or SVG.
- Avoid wall-clock `Date.now()` or unseeded `Math.random()` inside render code.
- Load `templates-and-qa.md` for visual archetypes, dual-aspect safe areas, and automated QA gates.

## 4. Capture, Mix, and Master

1. Capture frames deterministically at fixed FPS (`30` or `60`) using a headless browser or Motion Canvas exporter.
2. Layer voiceover, subtle music bed (ducked under speech), and timed Foley cues.
3. Use opt-in user-installed `ffmpeg` (never statically linked) to mux video/audio and normalize loudness to `-14 LUFS` integrated / `-1.0 dBTP` true peak.
4. Generate synchronized `.srt` / `.vtt` captions directly from measured beat timestamps.

## 5. Dual-Aspect Verification

Check both `16:9` (`1920x1080`) and `9:16` (`1080x1920`) compositions for text clipping, safe-area violations, caption readability, and audio/video sync before publishing.
