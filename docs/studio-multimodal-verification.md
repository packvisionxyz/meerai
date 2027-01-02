# Studio Multimodal Verification Pipeline

Architecture and reference for verifying LLM-authored 3D, 2D, animation, shader, and audio outputs in `meerai` Studio using deterministic oracles, annotated diagnostic media, and inline critic review.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2027-01-01 |
| **Audience** | Contributors, Studio operators, QA reviewers |
| **Scope** | `crates/meerai-{studio-core,studio-render,studio,core}`, `docs/` |
| **Related** | [studio.md](studio.md) · [architecture.md](architecture.md) · [threat-model.md](threat-model.md) · [../AGENTS.md](../AGENTS.md) |

## 1. Overview

LLMs cannot reliably validate programmatic 3D scenes, 2D interfaces, motion sequences, shaders, or synthesized audio by reading source code alone. Studio closes that gap with a three-layer **Render-in-the-Loop (RITL)** verification pipeline:

1. **Deterministic oracles** check exact math, geometry, pixels, frame times, shaders, and DSP metrics before visual judgment.
2. **Annotated diagnostic views** render compact PNG composites (6-angle contact sheets, wireframe/normal/depth passes, 3-panel diff heatmaps, onion-skin motion strips, and 2D log-frequency spectrograms) attached directly via `ToolRun::with_images`.
3. **Critic review** inspects those inline images alongside oracle metrics inside `readonly` QA profiles (`critic-qa`) to report defects as anchored review pins.

### Real-world prototype gaps addressed

Auditing two Studio prototype games surfaced the concrete failures this pipeline catches:

- **2D/isometric Three.js game (`DefenceInDepth`):** Approved renders showed large unframed black corner voids, desaturated palette drift away from `sample/sample.webp`, and oversized opaque chrome panels. Previously, `studio-browser_probe` returned text paths only (forcing extra reads or skipped visual checks) and had no pixel-health or cross-resolution reference-diff oracle.
- **3D Rust/wgpu game (`Towers`):** Approved renders kept z-fighting/notched edges on the ground platform, floating background props, clipping meshes, and unverified audio cues. Previously, `studio-inspect_3d` had no world-space geometry health or ephemeral multi-pass contact sheet, `studio-verify_change_request` auto-detected only `cargo check` (skipping `cargo test`), and `audio::analysis` computed only a single FFT over the start of a clip.

## 2. Three-Layer Architecture

```mermaid
flowchart LR
    Code["LLM-Authored Code & Assets"] --> Oracles["Layer 1: Deterministic Oracles\n(pixel health, mesh health, DSP, naga, cargo/bun)"]
    Code --> Render["Layer 2: Diagnostic Media\n(contact sheets, diff heatmap, filmstrip, onion skin, spectrogram)"]
    Oracles --> ToolRun["ToolRun::with_images\n(JSON report + inline PNGs)"]
    Render --> ToolRun
    ToolRun --> Critic["Layer 3: critic-qa (readonly)\n(review pins, binary rubric, verdict)"]
    Critic -->|"request_changes"| Code
```

## 3. Implemented

### 3.1 Pure-Rust Visual, Diff, Filmstrip, and Onion-Skin Oracles (`meerai-studio-core/src/qa.rs`)

Zero new dependencies (respects `scripts/check-crate-boundaries.py` `ONLY` allowlist for `meerai-studio-core`):

- `analyze_rgba8_pixel_health` -> `PixelHealthReport`: checks `non_background_ratio`, `near_black_ratio`, `near_white_ratio`, `border_black_ratio` (outer 10% ring), `largest_dark_block_ratio` (16x16 grid BFS for interior dark voids), `luminance_mean`, `luminance_stddev`, `saturation_mean`, `unique_color_bins` (4-bit quantized RGB), `shannon_entropy_bits` (64-bin luma), `edge_density` (Sobel), and `edge_jaggedness_ratio` (1 px alternating spikes). Hard-fails blank/black/blown-out/flat frames; emits warnings for border voids, interior dark blocks (`> 18%`), low saturation, low detail, and high aliasing/z-fighting speckle ratios.
- `crop_rgba8` / `ImageCropRect` and `draw_coordinate_grid_overlay_rgba8`: support 1:1 region zoom crops and labeled `A1..F4` coordinate grid + pixel ruler overlays on inline diagnostic images.
- `audit_spatial_scene` -> `SpatialSceneReport`: audits `window.__MEERAI_STUDIO__.inspectScene()` payloads for Canvas HUD touch targets (`< 44 px`), overlapping interactive HUD pairs, viewport HUD occlusion (`> 35%` warning, `> 45%` fail), grounded entities floating above `groundY + 0.05`, and interpenetrating non-trigger 3D entity AABBs.
- `compare_rgba8_visual` -> `VisualCompareReport`: compares baseline and candidate RGBA8 images (bilinearly resampled to a `<= 512 px` bounded grid when dimensions differ). Computes `changed_pixel_pct`, `mean_abs_error`, `psnr_db`, tile-averaged `ssim`, `luminance_delta`, `saturation_delta`, 64-bin RGB `palette_l1_distance`, `bounding_box`, and embedded `PixelHealthReport` for both inputs.
- `render_visual_diff_sheet_rgba8`: renders a labeled 3-panel `[REF | ACTUAL | DIFF]` heatmap composite (`<= 320 px` per panel).
- `render_contact_sheet_rgba8`: stitches labeled frames into one compact grid with an optional header banner.
- `render_onion_skin_rgba8`: blends 2–12 frames with temporal color tinting (cool early frames, warm final frame) to reveal motion arcs, spacing, and loop closure.
- `compute_loop_seam_delta`: returns normalized mean absolute RGB delta (`0.0..1.0`) between first and last frames.
- Internal 5x7 ASCII bitmap text and rectangle drawing helpers (`draw_ascii_text_rgba8`, `fill_rect_rgba8`, `draw_rect_outline_rgba8`).

### 3.2 Audio DSP Health Oracle & 2D Log-Frequency Spectrogram (`meerai-studio-core/src/audio/analysis.rs`)

Preserves all existing `AudioAnalysisReport` fields and attaches `#[serde(default)] pub health: AudioHealthMetrics`:

- `AudioHealthMetrics`: computes `dc_offset`, `clipped_sample_ratio` (`|s| >= 0.999`), `non_finite_samples`, `silence_ratio` (20 ms frames < -60 dBFS), `rms_dbfs`, `crest_factor_db`, `stereo_correlation` (when `channels >= 2`), full-clip 1024-point STFT `spectral_centroid_hz`, 4-band spectral balance (`sub_bass_db`, `bass_db`, `mid_db`, `high_db`), autocorrelation `dominant_pitch_hz` (`55..2000 Hz`), `loop_seam_delta`, and `onset_count` (> 6 dB positive frame jumps). Hard-fails on NaN/Inf samples, effective silence (`>= 98%`), clipping (`> 1%`), true peak `> -0.1 dBTP`, or DC offset (`> 0.05`).
- `render_audio_diagnostic_rgba8`: renders a `640x420` (clamped `320..1024` x `240..768`) diagnostic RGBA8 chart with a summary header (`DUR`, `LUFS`, `PK`, `SIL`, `CLIP`, `CEN`, `PASS/FAIL`), waveform min/max envelope with red clip markers, full-buffer **1024-point** Hann-windowed STFT **log-frequency spectrogram** (50 Hz to Nyquist, `-80..0 dBFS`), short-term RMS curve, and band-balance/pitch footer (`SUB`, `BASS`, `MID`, `HIGH`, `F0`).

### 3.3 3D Mesh Geometry Health & Multi-Pass Contact Sheets (`meerai-studio-render`)

Uses `miniz_oxide` (workspace dependency) to deflate-compress `encode_rgba8_png` IDAT chunks for compact inline `ToolImage` payloads:

- `analyze_glb_geometry_health` / `analyze_obj_geometry_health` (`gltf_mesh.rs`) -> `MeshGeometryHealth`: inspects unnormalized world-space geometry for `bounds_min`/`bounds_max`/`dimensions`, `floor_offset_y`, `nan_or_inf_vertices`, `degenerate_triangles`, `inverted_normal_triangles`, `open_boundary_edges`, `non_manifold_edges`, and `is_watertight`. Hard-fails empty meshes, NaN/Inf vertices, or > 10% inverted normals.
- `extract_glb_geometry` / `extract_obj_geometry` (`gltf_mesh.rs`): preserve per-primitive PBR `baseColorFactor`, `metallicFactor`, `roughnessFactor`, and `COLOR_0` / OBJ vertex colors onto `MeshTriangle`.
- `RenderPassMode` (`raster.rs`): `Beauty` (true PBR/vertex colors when present + metallic/roughness shading + floor reference grid), `Clay` (monochrome silhouette tint + floor grid), `Wireframe` (z-buffered interior + cyan edges), `Normal` (world-space RGB normals), and `Depth` (linear eye-space depth grayscale).
- `render_mesh_contact_sheet_png`: renders 6 canonical labeled views (`FRONT 0`, `RIGHT 90`, `BACK 180`, `LEFT 270`, `ISO 35`, `TOP 78`) into a single `3x2` contact-sheet PNG with mode banner and axis hint.
- `render_scene3d_contact_sheet_png`: renders a 6-angle `Scene3dSpec` contact sheet with Set-of-Mark numeric badges on up to 9 projected nodes.

### 3.4 Studio Multimodal QA Helpers & Tools (`meerai-studio/src/visual_qa.rs`, `browser.rs`, `game.rs`, `toolset.rs`)

- **Helpers (`visual_qa.rs`):** PNG decoding via `sprite_png::decode_png_rgba8`, optional `ffmpeg` fallback for non-PNG images and non-WAV audio, inline PNG downscale/cap (`<= 2 MiB` encoded), and direct raw image loading (`<= 4 MiB` for `.png`, `.jpg`, `.webp`, `.gif`).
- **Non-vision model guard (`meerai-agents/src/multi_turn_agent/{mod,tools}.rs`, `meerai-engine/src/host.rs`):** `VisionSupportResolver` checks catalog `supports_vision` (and explicit `llama-cpp` `mmproj` status) before attaching `ToolImage` blobs. When a model is known text-only (`Some(false)`), tool images convert cleanly to a text omission notice instead of sending `ContentBlock::Image` / `ContentPart::Binary` payloads.
- **Browser probe (`browser.rs`):** `studio-browser_probe` computes `pixel_health` and optional `spatial_audit` (from `window.__MEERAI_STUDIO__.inspectScene()`) per capture, attaches inline PNGs (or a single labeled contact sheet when multiple cameras are captured) by default (`attach_images: true`, `contact_sheet: true`), supports `grid_overlay: true`, deterministic `filmstrip_frames` (2–12) with `onion_skin`, and optional live WebAudio PCM capture (`capture_audio_ms: 100..5000`) via an injected `AudioDestinationNode` tap producing `audio_analysis` + `live_webaudio_diagnostic.png`. HTTP callers keep the JSON-only `probe_browser_url_with_root` API (`attach_images: false`).
- **Shader probe (`browser.rs`):** `studio-probe_shader` validates WGSL/GLSL with `naga` first, then (when static validation passes, stage is fragment/unspecified, and Chromium is available) renders a headless 2x2 time-sweep HTML harness in an isolated per-run temp dir (cleaned up after exit), computes `PixelHealthReport` and inter-quadrant `temporal_delta` (warning on static `u_time` output), and attaches the sweep PNG inline.
- **Turntable (`game.rs`):** `capture_turntable_with_options` accepts optional `rel_path`, `render_mode`, and `contact_sheet` (default `true`), saves turntable snapshots, and attaches the labeled contact-sheet PNG inline.
- **Read-only QA tools (`toolset.rs`):** All four new tools (`studio-inspect_image`, `studio-compare_renders`, `studio-inspect_audio`, `studio-probe_shader`) and ephemeral `studio-inspect_3d(render_contact_sheet: true)` are `EffectClass::Read` and available in `readonly` profiles (`critic-qa`). `studio-inspect_image` and `studio-compare_renders` accept optional `crop` and `grid_overlay` parameters.
- **Inspect-first blind review & Evidence Gate (`change_requests.rs`, `toolset.rs`, `prompt.rs`):** Automated AI review prompts list discovered visual references (`studio/renders/baseline`, `assets/concepts`, `sample`) and place `<dataSource:worker-handoff>` last to reduce VLM sycophancy. `studio-submit_cr_review(verdict: "approve")` in `readonly` mode rejects CRs modifying visual, 3D, shader, or audio files unless at least one multimodal verification tool ran in the session (or `unverified_reason` is explicitly supplied).
- **Starter templates (`crates/meerai-studio/templates/{ts-webgpu,rust-gpu}/`):** Include procedural roughness/bump texture breakup, sky gradient + horizon fog, grounded contact shadow, ACES filmic tone mapping, and built-in `window.__MEERAI_STUDIO__.inspectScene()` payloads.
- **Verify detection (`verify_detect.rs`):** Projects containing `Cargo.toml` now auto-detect both `cargo check` and `cargo test`.
- **Prompt & QA skill alignment (`meerai-core/src/prompt.rs`, `meerai-studio/src/workers.rs`, `crates/meerai-studio/skills/studio-qa-release/`):** `STUDIO_CRITIC_QA_INSTRUCTIONS` (kept within the 240-byte cap) directs critics to flag voids, clipping, contrast, and palette drift; `workers.rs` advertises the multimodal QA tools in Worker Capabilities and read-only QA prompts.

## 4. Planned

| Item | Description | Gate |
| --- | --- | --- |
| Native `ToolAudio` attachments | Extend `ToolRun` and `meerai-session::event::ContentBlock` with audio references so audio-capable models hear bounced WAV/MP3 clips directly alongside spectrogram PNGs. | Requires cross-interface compatibility decision (session replay, headless NDJSON, TUI, Desktop) per `AGENTS.md`. |
| Local perceptual scorers (CLAP / LPIPS) | Optional external or sidecar model scorers for semantic audio-text similarity and learned perceptual image similarity. | Optional binary/provider packaging and opt-in budget policy. |
| Native headless `wgpu` shader runner | Render WGSL shaders directly with `wgpu` offscreen buffers without Chromium, supporting compute/bind-group sweeps and float NaN/Inf pixel readback. | Dependency size/GPU CI evaluation (`meerai-studio-render` currently keeps pure-Rust deps + `naga`). |
| DCC multi-pass render bridge | Optional Blender/FreeCAD MCP integration for PBR raytraced beauty, AO, clay, and rigging contact sheets. | External DCC MCP configuration by operator. |

## 5. Reference

### Tool matrix

| Tool | Effect | Readonly (`critic-qa`) | Inline Image Attached |
| --- | --- | --- | --- |
| `studio-browser_probe` | `Read` | Yes (`save_snapshots=true` blocked) | Capture / contact sheet + optional filmstrip & onion skin (max 4) |
| `studio-inspect_image` | `Read` | Yes | Raw image (default `true`) |
| `studio-compare_renders` | `Read` | Yes | 3-panel `REF \| ACTUAL \| DIFF` sheet (or raw pair if non-PNG without `ffmpeg`) |
| `studio-inspect_3d` | `Read` | Yes | Optional 6-angle labeled contact sheet (`beauty`/`clay`/`wireframe`/`normal`/`depth`) + skeletal `rig_health` |
| `studio-build_rigged_glb` | `Write` | No | 6-angle beauty contact sheet for built static or rigged `.glb` |
| `studio-audit_3d_scene` | `Read` | Yes | 6-angle blockout contact sheet for `.map3d.json` scenes |
| `studio-spine_eval` | `Read` | Yes | Optional multi-frame filmstrip + onion-skin PNG + `motion_health` |
| `studio-inspect_motion` | `Read` | Yes | Multi-frame filmstrip + onion-skin PNG + `MotionChoreographyHealth` |
| `studio-render_pose_guide` | `Write` | No | Pose-skeleton contact sheet + hand-protected mask previews |
| `studio-audit_timeline` | `Read` | Yes | None (JSON audit + FFmpeg render plan) |
| `studio-render_timeline` | `Execute` | No | None (pre-flight audit + FFmpeg master output) |
| `studio-capture_turntable` | `Write` | No | 6-angle labeled contact sheet (`contact_sheet: true`, `attach_image: true`) |
| `studio-probe_shader` | `Read` | Yes | 2x2 time-sweep PNG when fragment shader runs in Chromium |
| `studio-inspect_audio` | `Read` | Yes | 2D log-frequency spectrogram + waveform + RMS PNG |
| `studio-audio_bounce` | `Execute` | No | 2D log-frequency spectrogram + waveform + RMS PNG |

### Hard-fail oracle thresholds

| Oracle | Hard-Fail Conditions (`pass = false`) | Warning Conditions |
| --- | --- | --- |
| `PixelHealthReport` | `unique_color_bins <= 3`, `shannon_entropy_bits < 0.8`, `luminance_mean < 12` or `> 245`, `non_background_ratio < 0.05` | `near_black_ratio > 0.25`, `border_black_ratio > 0.25`, `largest_dark_block_ratio > 0.18`, `saturation_mean < 0.12`, `edge_density < 0.005`, `edge_jaggedness_ratio > 0.06` |
| `AudioHealthMetrics` | `non_finite_samples > 0`, `silence_ratio >= 0.98`, `clipped_sample_ratio > 0.01`, `true_peak_dbtp > -0.1`, `abs(dc_offset) > 0.05` | `stereo_correlation < -0.2`, `loop_seam_delta > 0.15` |
| `MeshGeometryHealth` | `triangle_count == 0`, `nan_or_inf_vertices > 0`, `inverted_normal_triangles > triangle_count / 10` | Any inverted/degenerate triangles, open boundary edges, non-manifold edges, `abs(floor_offset_y) > 0.05` |
| `MeshRigHealth` | Node hierarchy cycle, invalid skin joint ref, out-of-range `JOINTS_0`, unnormalized `WEIGHTS_0` (`\|sum - 1.0\| > 0.02`) | Rotation step `> 55 deg`, cyclic clip loop seam `> 12 deg` |
| `SpineMotionHealth` | Requested animation missing from skeleton | Linear-only animated keys (`>= 2`), step turn `> 45 deg`, planted foot slide `> 8.0` units |
| `MotionChoreographyHealth` | Native `16:9` clipped layers or unreachable `dotLottie` states | `linear_keyframe_ratio > 0.75`, 3+ simultaneous layer entrances, `9:16` / `1:1` clipped layers |
| `PoseGuideAuditReport` | `head_to_shoulder_ratio` outside `[0.35, 0.72]` or out-of-frame joints | Max cue wrist error `> 24 px` |
| `TimelineStructureAudit` | Missing referenced assets or uncovered video gaps (`> 16 ms`) | Audio/video duration delta `> 100 ms`, beat-marker offset `> 2` frames |

## 6. Invariants and Non-Guarantees

- **Session log compatibility:** All inline diagnostic images reuse the existing `ToolRun::with_images` -> `ImageRef` pipeline; `SessionEvent` and `ContentBlock` schemas are unchanged.
- **Crate isolation:** `meerai-studio-core` retains its exact 6-dependency `ONLY` allowlist; PNG encoding stays in `meerai-studio-render` / `meerai-studio`.
- **Non-PNG / non-WAV decoding:** Without optional user-installed `ffmpeg`, `studio-compare_renders` falls back to attaching raw images without pixel-level diff metrics, and `studio-inspect_audio` supports `.wav` only.
- **Standalone shader probe scope:** `studio-probe_shader` renders standalone fragment shaders expecting standard fullscreen uniforms (`u_time`, `u_resolution` for GLSL; `vs_main`/`fs_main` for WGSL). Shaders requiring custom textures or bind groups still receive full `naga` static validation and report `incompatible_standalone_shader` cleanly.
- **Heuristics are not aesthetic proof:** Pixel health, SSIM, palette L1 distance, and DSP thresholds catch objective failures and drift, but cannot replace human art direction or audio listening on final releases.
