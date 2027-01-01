# Studio QA and Release Verification

Run reproducible code audits, startup checks, visual/functional probes, and packaging gates before shipping a Three.js game, spatial experience, or web app.

## 1. Whole-Build Audit and Evidence Labels

For a release or milestone review, default to a read-only audit first and classify every claim explicitly:

- **Observed:** Seen directly in a running build, capture, or test output.
- **Traced:** Followed in source from trigger to consequence without running it.
- **Inferred:** One step between evidence and conclusion remains assumed.
- **Untested:** Not checked in this run (report as a coverage gap, never a pass).

Rank findings by player impact across one unified list: **Blocker** (crash, hard lock, unintended progress loss, broken promised experience), **Suspected blocker** (inferred critical step with a settling check), **High**, **Medium**, and **Polish**. Use [code-audit-checklist.md](code-audit-checklist.md) for the seven silent fault classes (reset, clocks, saves, ways out, rules/numbers, input/feedback, tests).

## 2. Startup, Loading, and Release Verification Sequence

1. **Clean production build:** Run `bun run build` for web/Three.js (request `bun` with `studio_request_permission(kind: "binary", target: "bun")` if missing) or `cargo test` and `just web` for `rust_gpu`, with zero compiler or bundler errors and relative `base: './'` paths. Strip dev-only flags, menus, and unused records with an allowlist.
2. **No placeholders and provenance:** Assert every data row (perks, items, levels, achievements) has live behavior and every referenced asset ships in `dist/` with a valid license/provenance record.
3. **Startup milestones and budgets:** Measure cold and warm starts separately across three milestones: **first visible response** (zero-fetch entry screen), **first responsive control**, and **first playable state**. Track empty-cache bytes separately from CPU construction time; inject missing/delayed asset faults to verify truthful progress, stall recovery, and no duplicate scenes.
4. **Loopback browser probe (`studio_browser_probe`):** Pass `static_dir: "dist"` to `studio_browser_probe` so Studio serves the built output on an ephemeral loopback port outside the shell sandbox (or pass `url` for an already-running loopback server). Capture desktop (`1280x720`, native display `device_scale_factor`) and mobile (`390x844`, `mobile: true`, `device_scale_factor: 2`); inline screenshots, contact sheets, and `pixel_health` checks attach automatically. Check zero console errors, exceptions, or failed requests. Verify audio files via `studio_inspect_audio` (DSP health + 2D spectrogram PNG).
5. **Flicker, animation, shaders, 3D, and frame time:** Pass `burst_frames: 12` (pixel flicker reversals / LOD pops), `filmstrip_frames: 6` (keyframe strip + onion-skin + loop-seam delta), and `measure_frame_times_ms: 1500` with `target_fps: 60` (`p99_ms`, `1% low FPS`, hitches). For 3D assets run `studio_inspect_3d(render_contact_sheet: true, render_mode: "beauty"|"wireframe"|"normal"|"depth")`; for shaders run `studio_probe_shader`. Score frames against [release-gates-and-metrics.md](release-gates-and-metrics.md).
6. **Deterministic bot playtest:** Drive `window.__MEERAI_STUDIO__.step(1/60)` with a fixed `?seed=<n>`, exercise `title -> playing -> paused -> gameover -> title`, and assert matching state hashes across two identical runs.
7. **Visual baseline and reference diff sign-off:** Run `studio_compare_renders` against `studio/renders/baseline/` or project reference art (`REF | ACTUAL | DIFF` heatmap + SSIM/PSNR/palette L1 distance) and `studio_inspect_image` for standalone renders. File anchored pins (`studio_create_review`) for voids, clipping, contrast, palette drift, or regressions, and resolve verified pins with `studio_update_review`. For enumerable sweeps (routes, screens, assets, shaders), prove count-in equals count-out.

## 3. Hard Fail Conditions

- Any uncaught JS exception, rejected promise, or WebGL/WebGPU validation error.
- Blank canvas, solid-black bloom blackout, or near-zero color entropy on title/hero screen.
- Missing asset (`404`) when loading built `dist/` under a sub-path.
- Clipped HUD controls, overlapping translucent UI seams, or horizontal scroll overflow on `390x844` mobile viewport.
- Coplanar z-fighting, notched platform edges, inverted normals, or interpenetrating solid meshes.
- Floating background skylines, props, or grounded entities disconnected from a continuous ground plane or horizon mist.
- Bare single-primitive programmer art (one sphere + one cylinder trees, flat untextured boxes, faceted icosphere clouds) in hero or background views.
- Diffuse-lit muddy particles, blown-out radial sun blobs, oversized blurry star dots, or unreadable low-contrast floating labels over bright skies.
- Memory/geometry count climbing across repeated restart cycles.
- Dev-only shortcut, URL flag, or placeholder row reachable in the release build.

## Verification

1. Follow the sequence above and record real command outputs and screenshot paths.
2. Confirm zero open Blocker review pins and zero unverified claims marked as passing.
3. Write release notes in plain player outcomes ("The gate reopens after retry"), listing affected modes, required actions, and remaining untested platforms or coverage gaps.

## References

- [code-audit-checklist.md](code-audit-checklist.md) — 7-class code fault pass, evidence labels, severity tier rules, startup loading fault matrix, and ranked audit report format.
- [release-gates-and-metrics.md](release-gates-and-metrics.md) — canvas-pixel health heuristics, static-hosting checks, visual-regression baselines, and sign-off report template.
