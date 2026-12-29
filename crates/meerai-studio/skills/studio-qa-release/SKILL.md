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

1. **Clean production build:** Run `bun run build` (request `bun` with `studio_request_permission(kind: "binary", target: "bun")` if missing) with zero TypeScript or bundler errors and relative `base: './'` paths. Strip dev-only flags, menus, and unused records with an allowlist.
2. **No placeholders and provenance:** Assert every data row (perks, items, levels, achievements) has live behavior and every referenced asset ships in `dist/` with a valid license/provenance record.
3. **Startup milestones and budgets:** Measure cold and warm starts separately across three milestones: **first visible response** (zero-fetch entry screen), **first responsive control**, and **first playable state**. Track empty-cache bytes separately from CPU construction time; inject missing/delayed asset faults to verify truthful progress, stall recovery, and no duplicate scenes.
4. **Loopback browser probe (`studio_browser_probe`):** Pass `static_dir: "dist"` to `studio_browser_probe` so Studio serves the built output on an ephemeral loopback port outside the shell sandbox (or pass `url` for an already-running loopback server). Capture desktop (`1280x720`, native display `device_scale_factor`) and mobile (`390x844`, `mobile: true`, `device_scale_factor: 2`), and check zero console errors, exceptions, or failed requests. Also verify audio actually plays in the packaged release build.
5. **Flicker, frame time, and pixel health:** Pass `burst_frames: 12` (pixel flicker reversals / LOD pops) and `measure_frame_times_ms: 1500` with `target_fps: 60` (`p99_ms`, `1% low FPS`, hitches). Score frames against [release-gates-and-metrics.md](release-gates-and-metrics.md).
6. **Deterministic bot playtest:** Drive `window.__MEERAI_STUDIO__.step(1/60)` with a fixed `?seed=<n>`, exercise `title -> playing -> paused -> gameover -> title`, and assert matching state hashes across two identical runs.
7. **Visual baseline and sign-off:** Compare against `studio/renders/baseline/`, file anchored pins (`studio_create_review`) for regressions or blockers, and resolve verified pins with `studio_update_review`. For enumerable sweeps (routes, screens, assets, shaders), prove count-in equals count-out.

## 3. Hard Fail Conditions

- Any uncaught JS exception, rejected promise, or WebGL/WebGPU validation error.
- Blank canvas, solid-black bloom blackout, or near-zero color entropy on title/hero screen.
- Missing asset (`404`) when loading built `dist/` under a sub-path.
- Clipped HUD controls or horizontal scroll overflow on `390x844` mobile viewport.
- Memory/geometry count climbing across repeated restart cycles.
- Dev-only shortcut, URL flag, or placeholder row reachable in the release build.

## Verification

1. Follow the sequence above and record real command outputs and screenshot paths.
2. Confirm zero open Blocker review pins and zero unverified claims marked as passing.
3. Write release notes in plain player outcomes ("The gate reopens after retry"), listing affected modes, required actions, and remaining untested platforms or coverage gaps.

## References

- [code-audit-checklist.md](code-audit-checklist.md) — 7-class code fault pass, evidence labels, severity tier rules, startup loading fault matrix, and ranked audit report format.
- [release-gates-and-metrics.md](release-gates-and-metrics.md) — canvas-pixel health heuristics, static-hosting checks, visual-regression baselines, and sign-off report template.
