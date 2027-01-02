# Studio Video Editing and FFmpeg Mastering

Assemble, grade, caption, and master non-linear video timelines deterministically with `.timeline.json`, OpenTimelineIO (`.otio`), `.cube` LUTs, and opt-in `ffmpeg`.

## 1. Zero-GPL Policy and Binary Discovery

- MeerAI Studio never statically links GPL/LGPL FFmpeg libraries.
- Check availability with `studio-list_binaries`; if `ffmpeg` or `ffprobe` is missing, request operator opt-in via `studio-request_permission(kind: "binary", target: "ffmpeg" | "ffprobe")`.
- Timeline authoring, `.otio` round-trips, `.srt`/`.vtt`/`.ass` caption conversion, and `.cube` LUT checks always work offline even without `ffmpeg`.

## 2. Non-Destructive Assembly Workflow

1. **Probe source media first:** Inspect codec, frame rate, resolution, duration, and audio channels before cutting (`ffprobe -v error -print_format json -show_format -show_streams`).
2. **Author `.timeline.json`:** Keep source clips immutable under `assets/video/` and `assets/audio/`. Store cuts, speed ramps, opacity keyframes, transitions, and `gain_db` in `.timeline.json`.
3. **Round-trip interop:** Export `.otio` (`Timeline.1`) for DaVinci Resolve, Premiere, or Blender VSE handoffs.
4. **Silence and scene cuts:** Detect dead air (`silencedetect`) or shot boundaries (`scdet`) to tighten pacing automatically.
5. **Color grading and captions:** Apply `.cube` 3D LUTs (`lut3d`) and burn or sidecar `.srt`/`.vtt`/`.ass` captions derived from exact measured timestamps.
6. **Master and encode:** Run `studio-audit_timeline` first to catch missing assets, uncovered black gaps, beat-cue drift, caption overlaps, and A/V delta, then render via `studio-render_timeline` (`-nostdin`, `bt709` color tags, `-14 LUFS` / `-1.0 dBTP` true peak) using flags from [ffmpeg-recipes.md](ffmpeg-recipes.md).

## Verification

1. Run `studio-audit_timeline` and confirm zero missing assets and zero uncovered gaps before rendering.
2. Probe the final rendered file to confirm codec, pixel format (`yuv420p` for H.264), even dimensions, sample rate (`48000 Hz`), duration, and stream integrity.
3. Verify measured two-pass loudness (`-14 LUFS +/- 1`, `<= -1.0 dBTP`) and visually inspect sample transition/caption frames with `studio-inspect_video` or `code-inspect_video`.
4. Report output path, file size, probe summary, loudness stats, and note whether human playback review is still needed.

## References

- [ffmpeg-recipes.md](ffmpeg-recipes.md) — safe CLI flags for H.264, WebM VP9, ProRes, `xfade`, `lut3d`, subtitles, silence cuts, and two-pass `loudnorm`.
