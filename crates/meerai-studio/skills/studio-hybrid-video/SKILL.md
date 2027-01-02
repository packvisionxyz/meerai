# Studio Hybrid AI Video

Combine deterministic code-driven timing, proportion checks, skeleton pose guides, and protective garment masks with pixel-based AI video models. Code owns frame clocks, anatomy bounds, masks, and mastering; the video model synthesizes realistic skin, hair, cloth folds, and lighting.

## 1. Lock the Character Plate at Real Camera Distance

Run three checks on generated character references before spending video compute:

1. **Full-body framing:** Cast in the real outfit at the final dance or action camera distance so head-to-shoulder proportion errors cannot hide behind a close-up portrait.
2. **Explicit natural descriptors:** Specify age, eye shape, relaxed jaw, natural skin texture, and subtle lighting instead of vague style adjectives.
3. **Two-pose identity check:** Verify both an open stance and hands near the face so identity holds once limbs move.

Save locked references under `assets/references/` and pass them into `studio-generate_media(modality: "video", reference_paths: [...])`.

## 2. Audio-First Clock and Beat-Locked Pose Guides

1. Lock the 48 kHz audio track first with zero speed-ramping in post.
2. Record exact beat timestamps (in milliseconds and integer frames) for each gesture cue.
3. Author a `PoseGuideSpec` JSON under `assets/video/guides/` and run `studio-render_pose_guide`:
   - Reject specs where `head_to_shoulder_ratio` exceeds `0.72` (bobblehead distortion) or drops below `0.35`.
   - Confirm `out_of_frame_frames == 0` and `max_cue_wrist_error_px <= 24`.
   - Inspect `pose_contact_sheet.png` inline before calling a video provider.
   - Check `pose.mp4` generation when opt-in `ffmpeg` is installed via `studio-list_binaries`.

Read [pose-and-mask-conditioning.md](pose-and-mask-conditioning.md) for ControlNet release windows, overlapping edit ranges, and tight hand-cutout masks.

## 3. Generate One Base Take, Then Local Masked Edits

- **Base take (FL2VA / pose-conditioned video):** Pass `reference_paths`, `pose_rel_path`, `audio_rel_path`, `duration_sec`, `fps`, `aspect_ratio`, and `seed` to `studio-generate_media(modality: "video", ...)`.
- **Natural inertia:** Release ControlNet guidance around `85%` of the clip or sampling window so wide sleeves, hair, and skirts carry momentum after wrists stop.
- **Local outfit or prop swaps (Ref2VA):** Define `mask_windows` with `protect_head: true` and `protect_hands: true`. Inspect every `<window>_mask_preview.png` inline so black cutouts sit tightly on fingers and prevent color halos on cuffs or collars.
- **Overlap edit windows:** Leave a `10–12` frame overlap between adjacent outfit-swap windows so composited wipes land on the cleanest gesture frame.

## 4. Timeline Pre-Flight, Brightness Matching, and Mastering

1. Keep the base plate and generated passes immutable under `assets/video/`.
2. Assemble cuts, wipes, LUTs, captions, and locked audio inside `.timeline.json`.
3. Run `studio-audit_timeline` to catch missing assets, uncovered black gaps, beat-cue drift, caption overlaps, and A/V duration mismatch.
4. Render the final master with `studio-render_timeline` (`-nostdin`, `bt709` color tags, `-14 LUFS` / `-1.0 dBTP` loudness).

## Verification

1. Run `studio-render_pose_guide` and confirm `audit.pass == true` (`proportion_ok == true`, zero out-of-frame joints) before submitting video generation jobs.
2. Run `studio-audit_timeline` and confirm zero missing assets, zero uncovered video gaps, and `av_duration_delta_ms <= 100`.
3. Run `studio-inspect_video` on the mastered output to verify resolution, frame rate, codec, and beat-aligned frames across gesture transitions.
4. Report locked reference paths, cue timestamps, conditioning parameters, audit metrics, and whether human playback review remains open.

## References

- [pose-and-mask-conditioning.md](pose-and-mask-conditioning.md) — proportion bounds, phase-lagged gesture cues, 85% ControlNet release, overlapping mask windows, and opening-flash correction.
