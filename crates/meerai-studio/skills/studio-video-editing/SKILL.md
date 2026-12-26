# Studio Video Editing & FFmpeg Mastering

Assemble, grade, caption, and master non-linear video timelines deterministically with `.timeline.json`, OpenTimelineIO (`.otio`), `.cube` LUTs, and opt-in `.meerai/bin/ffmpeg`.

## 1. Zero-GPL Policy & Binary Discovery

- MeerAI Studio never statically links GPL/LGPL FFmpeg libraries.
- Check availability with `studio_list_binaries`; if `ffmpeg` is missing, request operator opt-in via `studio_request_permission(kind: "binary", target: "ffmpeg")`.
- Timeline authoring, `.otio` round-trips, `.srt`/`.vtt`/`.ass` caption conversion, and `.cube` LUT checks always work offline even without `ffmpeg`.

## 2. Non-Destructive Assembly Workflow

1. **Probe source media first:** Inspect codec, frame rate, resolution, duration, and audio channels before cutting (`ffprobe -v error -print_format json -show_format -show_streams`).
2. **Author `.timeline.json`:** Keep source clips immutable under `assets/video/` and `assets/audio/`. Store cuts, speed ramps, opacity keyframes, transitions, and `gain_db` in `.timeline.json`.
3. **Round-trip interop:** Export `.otio` (`Timeline.1`) for DaVinci Resolve / Premiere / Blender VSE handoffs.
4. **Silence & scene cuts:** Detect dead air (`silencedetect`) or shot boundaries (`scdet`) to tighten pacing automatically.
5. **Color grading & captions:** Apply `.cube` 3D LUTs (`lut3d`) and burn or sidecar `.srt`/`.vtt`/`.ass` captions derived from exact measured timestamps.
6. **Master & verify:** Normalize integrated loudness to `-14 LUFS` / `-1.0 dBTP` true peak, encode delivery formats from `ffmpeg-recipes.md`, and inspect output duration, stream integrity, and sample frames.

## References

- `ffmpeg-recipes.md` — exact safe CLI flags for H.264, WebM VP9, ProRes, `xfade`, `lut3d`, subtitles, silence cuts, and two-pass `loudnorm`.
