# Studio Cinematic Three.js

Turn a look brief or concept image into a film-grade, real-time Three.js scene or multi-shot trailer cut to music. Use `studio-world-direction` for interactive world blockouts, presets, and lighting scorecards.

## 1. Reference-to-3D Look Brief

Distill the reference frame into measurable parameters before building:

- **Aspect ratio:** `2.39:1` anamorphic, `16:9` broadcast, or `9:16` vertical reel.
- **Camera and lens:** Focal length, sensor distance, movement style (locked tripod, slow push-in, tracking crane).
- **Light key:** Sun elevation, azimuth, key-to-fill color temperature split, and exposure.
- **Atmosphere:** Ground mist, volumetric haze, cloud density, god-ray direction.
- **Material wear:** Edge dust, rust, rain streaks, roughness variation across hero surfaces.

## 2. Film-Lens Post-Processing Chain

Apply subtle, physically ordered film cues instead of raw engine defaults:

1. Linear HDR lighting with ACES Filmic (or AgX) tone mapping.
2. Atmospheric depth haze and selective volumetric light shafts.
3. Controlled bloom with a soft knee for bright practicals and sky glare.
4. Subtle warm halation bleeding outward from peak highlights.
5. Light radial chromatic aberration near frame corners only.
6. Shallow depth of field calibrated to subject distance.
7. Fine luminance-weighted film grain and gentle vignette.

Load [post-chain-and-shots.md](post-chain-and-shots.md) for focal-length guidance, pass order, shot-schedule JSON, and audio mastering targets.

## 3. Multi-Shot Choreography and Sync

- Define every cut in a structured shot list (`tStart`, `tEnd`, camera pose, focal length, haze override, lighting tint).
- Snap major cuts, reveals, and title hits to measured audio beat timestamps.
- Keep motion continuous across camera moves using smooth ease curves; reserve hard cuts for beat drops and scale contrasts.
- Expose a deterministic `renderAt(timeSec)` hook, play/pause toggle, free-cam debug mode, and quality selector for inspection and offline export.

## 4. Visual Audit and Export

- Capture one hero frame per shot into `studio/renders/` via `studio_browser_probe`. Compare before/after edits from identical fixed cameras using a blind A/B critique (unlabeled frames plus look brief, top 5 defects worst first) on major passes.
- Check transitions for camera snaps, fog pops, missing LODs, shadow acne, deprecated APIs (`THREE.Clock`, `PCFSoftShadowMap`), or double-gamma textures against [bug-catalogue-and-materials.md](bug-catalogue-and-materials.md).
- Raise anchored pins via `studio_create_review` for remaining defects before sign-off.
- Render frame sequences offline at fixed timestep (`1/24` or `1/30` s) into `.meerai/tmp/frames/` when exporting 1080p/4K video via opt-in `ffmpeg`.

## Verification

1. Verify one captured frame per shot against the look brief and zero WebGL/WebGPU console errors.
2. Check shot boundaries for snaps, fog pops, shadow acne, and banding in dark gradients.
3. Report shot capture paths, audio sync offset, blind A/B outcome (if run), and any unverified export settings.

## References

- [post-chain-and-shots.md](post-chain-and-shots.md) — focal-length framing guide, pass order, shot schedule schema, and trailer mix targets.
- [bug-catalogue-and-materials.md](bug-catalogue-and-materials.md) — weathered hero PBR rules, volumetric clouds, visual QA loop, offline 4K capture, and Three.js/WebGL bug catalogue.
