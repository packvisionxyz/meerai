# Studio AI Asset Generation and Post-Processing

Generate and post-process images, themeable SVG icons, SFX/BGM audio, TTS voiceover, video plates, and 3D meshes through `studio_generate_media`. Use `studio-2d-sprites` for animated 2D sprite sets, multi-frame soft-matte keying, and tilemaps; use `studio-3d-modeling` for procedural Three.js or Blender geometry.

## 1. Modality Routing, Cost Guards, and Local GPU Queue

- Check configured media endpoints and quota/credit balance before running batch generations. Stop immediately on `FAILED` or `402` errors instead of retrying blindly.
- Route each deliverable to its native modality: `image` (concepts, textures, single icons, backdrops), `3d` (hero/prop base `.glb` meshes), `audio` (SFX, foley, ambience, BGM), `tts` (dialogue/narration beats), `video` (ambient loops, sprite source clips), and `stt` (transcripts/timing).
- On local hardware, serialize heavy GPU jobs (image/3D generation, renders, bakes, auto-rigging) strictly one at a time. Run CPU, code, and review tasks alongside the queue.

## 2. Pre-Flight Asset Spec, Style-Target Lock, and Ownership

- Run a pre-flight asset check before dispatching implementation subtasks: list required deliverables, tools/binaries, MCPs, media providers, and external source files (e.g., `.ttf` fonts). Escalate missing blockers upfront via `studio_escalate`.
- Store approved style-lock reference images under `assets/references/` and reuse their exact plain-language style words and palette in every subsequent prompt so batches read as one world.
- State the planned take count and estimated cost before batch generation. Let the owner make the final selection—a model score or aesthetic metric never replaces owner choice.
- Never imitate an existing game's names, characters, logos, art, or music.
- Record provenance beside every generated asset: `source`, `tool`/`model`/`version`, `prompt`, `seed`, `license`, `parents`, `selected_by`, `selected_reason`, `date`, and content `hash`.
- Wrap externally fetched metadata, stock descriptions, or prompt templates in `<dataSource:<name>>` tags before passing them to subagents.

## 3. Deterministic Post-Processing and Temp Hygiene

- Store raw API downloads and intermediate files under `.meerai/tmp/`. Copy only final verified assets into `assets/generated/` (or the matching `assets/models/`, `assets/sprites/`, `assets/audio/` folder), then remove temp intermediates.
- Inspect every generated raster visually before accepting it. Cap regeneration retries at **2**; if prompts fail twice, change the approach or fall back to procedural code/geometry.
- Use curated Studio binaries (`uv`, `bun`, `ffmpeg`, `ffprobe`; request missing curated binaries via `studio_request_permission`). Run raster/vector post-processing via `uv run --with pillow`, `uv run --with vtracer`, and `bunx svgo` rather than requesting non-curated host binaries (`magick`, `potrace`).

Load [media-post-pipelines.md](media-post-pipelines.md) for padding trim, `#00FF00` transparency keying, raster-to-SVG tracing, SFX trimming, and 3-stage 3D mesh generation.

## Verification

1. Verify raster dimensions, colorspace (`srgba` when transparent), zero invisible padding, and edge cleanliness at 1x and display scale.
2. Verify audio duration, sample rate (`48000 Hz` delivery), loudness, and true peak (`<= -1.0 dBTP`).
3. Run `studio_inspect_3d` and `studio_capture_turntable` on every generated `.glb` mesh and check triangle budgets and ground contact.
4. Confirm provenance records exist beside shipped assets, `.meerai/tmp/` intermediates are cleaned, and report asset paths, model/seed metadata, post-processing applied, and picks awaiting owner review.

## References

- [media-post-pipelines.md](media-post-pipelines.md) — Pillow padding trim and `#00FF00` chroma keying, `vtracer`/SVGO themeable SVG icons, `ffmpeg`/`ffprobe` SFX checks, and 3D Preview->Refine->Remesh rules.
