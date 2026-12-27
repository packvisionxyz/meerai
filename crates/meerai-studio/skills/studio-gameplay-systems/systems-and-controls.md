# Systems, Controls, Recovery, and Co-op Reference

Baseline mechanics and edge-case rules adapted from shipped games. Tune each number against measured runs.

## 1. Controls and Input Ownership

| Rule | Starting Default | Why It Matters |
| --- | --- | --- |
| Pressed/released lifetime | Cleared only after a rules step reads them | Preserves taps shorter than one frame; stops multi-step frames firing twice |
| Action buffer | `0.13–0.16 s` on rules clock | Absorbs slightly early presses; refuse immediately if cooldown exceeds buffer |
| Buffer priority | Evasion replaces other buffered actions | Keeps defense responsive; attacks never overwrite an evade |
| Radial stick dead zone | `~0.20` with soft curve | Removes stick drift without snapping diagonal motion |
| Menu repeat | `0.34 s` initial, then `0.11 s` | Prevents accidental double navigation |
| Chord window | `~30 ms` | Treats near-simultaneous dual presses as one chord |
| Browser Escape guard | Ignore second `Escape` within `~300 ms` | Prevents exiting fullscreen from immediately opening pause |

Repair keybinding maps after every change so each action stays bound and no key owns two jobs in the same context. For 2D web engines (`PixiJS` / `Phaser` / Canvas2D), pool bullets, particles, and floating text objects and keep atlases packed with `studio_pack_atlas`.

## 2. Movement and Step Order

Inside one fixed rules step, run work in this order:

1. Timers (rules clock)
2. Buffered actions
3. Support probe
4. Speed along ground tangent
5. Jump and gravity
6. Collision and move (sub-step `<= 40%` of body radius)
7. Landing and one-step events (retained until draw so a second step still triggers SFX)

- **Jump multipliers:** After adding lighter apex gravity or heavier falling gravity, re-measure actual apex height and time because constant-gravity formulas no longer match directly.
- **One-way platforms:** Collide only from above while falling when the previous position was above the surface.
- **Ground snapping:** Snap downward a short distance only while grounded and not rising.
- **Moving supports:** Rotate and translate support before rider; for pixel art, snap final camera-relative positions rather than rounding camera and actor separately.

## 3. Game Feel and Feedback

- **Hit-stop:** Take the maximum of overlapping stops instead of summing them. Zero the step accumulator after hit-stop ends to prevent catch-up bursts. In networked play, freeze only the attacker's view while rules keep running.
- **One bright core:** Give the primary hit target full impact VFX; give secondary targets smaller sparks. Reduce ally VFX intensity in crowded scenes and drop ambient particles before gameplay effects.
- **Warning hysteresis:** Derive entry from incoming damage percentiles (example: if 90% of hits deal up to `31%` HP, enter at `35%` and exit at `39%`). Drive vignette, bar, and audio pulse from one beat (`1.2 s` -> `0.75 s` interval as danger rises).
- **Hidden threats:** Show an edge indicator on the vector toward off-screen attackers and flare during wind-up in the danger color.
- **WCAG 2.2 flash check:** Measure composed output over sliding windows (`<= 2–3` flashes/s), not individual emitters.

## 4. Recovery, Pause, and Atomic Saves

- **Death to control:** Target `~1.0 s` (fade out, reset world and snap camera at midpoint, fade in, restore control).
- **Fall rescue:** Record safe ledges after `~0.25 s` of grounded stand time.
- **Party wipe:** Restore at checkpoint with minimum health/resources and cleared cooldowns; keep killed enemies dead and skip repeated boss intros.
- **Explicit checkpoint split:** Save character gains immediately; save world/story flags at explicit checkpoints. Invisible checkpoints trigger only on stable ground, never behind the current checkpoint or past an unfinished gate.
- **Atomic save write:** Write temp file -> flush -> read back and validate -> atomic rename. Keep the last good backup. On read: treat saves as untrusted, convert older schemas on a copy, refuse newer versions without modifying them, and quarantine corrupt files under a backup name with a clear notice.
- **Scripted-wait exit table:** Document completion signal, cancel/skip path, timeout fallback, audio/camera/HUD restoration, and durable reward-grant ID for every cutscene or forced wait.

## 5. Co-op Authority and Rejoin Contract

| Mechanism | Starting Default | Rule |
| --- | --- | --- |
| Guest input send rate | `~30 Hz`, repeat last few presses | Number inputs so loss/duplicates never drop or double a press |
| Guest silence hold | `~0.25 s` held axes only | Never repeat discrete presses on silence |
| Interpolation delay | `80–330 ms` for remote actors | Predict local player; keep one code path with solo as zero-guest session |
| Fair-evasion bound | `~0.66 s` rewind window | Hold hit until host receives guest inputs from the seen frame |
| Snapshots | Diffs fast, full snapshot `~2/s` | Thin diffs per over-budget guest; measure bandwidth per guest |
| Seat reservation | `~120 s` via per-session key | Never trust display names, ports, or transport IDs; invalidate old connection generation |
| Host handoff | Immediate on goodbye, few seconds on silence | Longest-present guest assumes host; put browser join codes in URL fragment (`#`) |

Separate reward entitlement from delivery so retried packets grant once. Build-hash check rejects mismatched peers at join.
