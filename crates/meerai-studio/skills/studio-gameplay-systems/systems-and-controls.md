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

Repair keybinding maps after every change so each action stays bound and no key owns two jobs in the same context. Additional input guards:

- **Menu frame clearing:** Clear menu presses **every render frame** (prevents 144 Hz double-fires). On entering a menu, mark held keys as spent **except movement**.
- **Browser shortcuts and rollover:** Call `preventDefault()` only on keys the game actually uses. Default browser-claimed combos (such as `Shift + Right-Click`) to a toggle or visible button. Avoid combos exceeding common keyboard rollover limits.
- **Boundary direction priority:** Define explicit priority when a held direction conflicts with an eligible move (for example, wall jump takes initial direction from contact normal while permitting steering afterward).
- **Buffer clearing and device reconnect:** Clear buffered actions on incompatible state changes and display a readable reason when cooldown exceeds the buffer. Never replay stale held presses on reconnect.
- **9-stage diagnostic trace:** Before editing movement code, log `device -> context -> focus -> raw event -> mapped action -> consumption -> simulation tick -> eligibility -> outcome`.

For 2D web engines (`PixiJS` / `Phaser` / Canvas2D), pool bullets, particles, and floating text objects and keep atlases packed with `studio_pack_atlas`.

## 2. Movement and Step Order

Inside one fixed rules step, run work in this order:

1. Timers (rules clock)
2. Buffered actions
3. Support probe
4. Speed along ground tangent
5. Jump and gravity
6. Collision and move (sub-step `<= 40%` of body radius)
7. Landing and one-step events (retained until draw so a second step still triggers SFX)

- **Platformer baselines and camera stability:** Start near `~0.36 s` time to apex and `< 0.1 s` to full ground speed. Lead slightly in travel direction for side views; keep mouse-aimed cameras centered on the character by default (cursor drift feels unsteady).
- **Jump multipliers and geometry checks:** After adding lighter apex gravity or heavier falling gravity, re-measure actual apex height and time because constant-gravity formulas no longer match directly. Prototype a seam, ledge, ramp, and moving support first; check slope crests and concave joins (`dot(normal, up) >= cos(maxSlopeAngle)`) from both directions with varied body sizes. For grid games, assert highlighted cells equal the actual reachable set.
- **4-layer jitter isolation:** Separate (1) authoritative position, (2) collider, (3) displayed pose, and (4) camera. When only pixels jump, isolate presentation before simulation; report added presentation latency and exact support-change boundaries.
- **One-way platforms:** Collide only from above while falling when the previous position was above the surface.
- **Ground snapping:** Snap downward a short distance only while grounded and not rising.
- **Moving supports:** Rotate and translate support before rider; for pixel art, snap final camera-relative positions rather than rounding camera and actor separately.

## 3. Game Feel and Feedback

- **Hit-stop:** Take the maximum of overlapping stops instead of summing them. Zero the step accumulator after hit-stop ends to prevent catch-up bursts. In networked play, freeze only the attacker's view while rules keep running.
- **Shake exclusions and zero-able sliders:** Skip screen shake while a menu is open and for off-screen events. Provide visual and audio effect sliders that reach `0%`.
- **One bright core and coalescing:** Give the primary hit target full impact VFX; give secondary targets smaller sparks. Coalesce simultaneous hits without hiding total cost. Assign persistent state to readable markers and transient feedback to changes; align cues to confirmed events only and deduplicate playback on replay/reconciliation. Reduce ally VFX intensity in crowded scenes and drop ambient particles before gameplay effects.
- **Warning hysteresis:** Derive entry from incoming damage percentiles segmented by encounter/defense/difficulty (example: if 90% of hits deal up to `31%` HP, enter at `35%` and exit at `39%`). One-shot hazards need advance warnings, not low-HP alarms. Specify initial load, max-HP change, death, and respawn behavior; play the alarm once on entry only. Unit-test exact sequence (`entry=20, exit=25: [26,20,22,19,25] -> [off,on,on,on,off]`). Drive vignette, bar, and audio pulse from one beat (`1.2 s` -> `0.75 s` interval as danger rises).
- **Hidden threats:** Show an edge indicator on the vector toward off-screen attackers and flare during wind-up in the danger color.
- **WCAG 2.2 flash check:** Unit-test composed output over sliding windows (`<= 2–3` flashes/s), not individual emitters.

## 4. Recovery, Pause, and Atomic Saves

- **Death to control and recovery options:** Target `~1.0 s` (fade out, reset world and snap camera at midpoint, fade in, restore control). Evaluate local retry, deliberate run reset, **alternate story outcome**, and **rescue** (for example companion catch) rather than defaulting to hard restart. Give co-op a `~20 s` revive window while a teammate stands.
- **Pause, reset, and cutscene hygiene:** Cancel the old run's timers, listeners, and pending loads before building the fresh run. Discard elapsed wall time on resume so nothing jumps; if shared play cannot pause the world, state that explicitly on the pause screen. Sync cutscene clocks to their music, refund costly actions interrupted before taking effect, and give each area a puzzle reset routine after fall/load.
- **Fall rescue:** Record safe ledges after `~0.25 s` of grounded stand time.
- **Party wipe:** Restore at checkpoint with minimum health/resources and cleared cooldowns; keep killed enemies dead and skip repeated boss intros.
- **Explicit checkpoint split:** Save character gains immediately; save world/story flags at explicit checkpoints. Never save during forced movement or unavoidable damage. Invisible checkpoints trigger only on stable ground, never behind the current checkpoint or past an unfinished gate.
- **Atomic save write:** Write temp file -> flush -> read back and validate -> atomic rename. Keep the last good backup. On read: treat saves as untrusted, convert older schemas on a copy, refuse newer versions without modifying them, and quarantine corrupt files under a backup name with a clear notice.
- **Scripted-wait exit table and adversarial tests:** Document completion signal, cancel/skip path, timeout fallback, audio/camera/HUD restoration, and durable reward-grant ID (in shared play, authority resolves once for late clients). Test skipping before/during/after state change, dropped or doubled completion signals, fall/quit/save at every step, long pauses during cooldowns/warnings, and missing/truncated/older/invalid/interrupted writes.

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

- **Security and competitive boundary:** Host authority fits co-op only; competitive play requires a trusted server. Cap inbound messages by **size and rate per message type**. Stop stale clients (such as an old browser tab) without saving.
- **Reconciliation order and seats:** Restore snapshot + revision -> apply ordered deltas -> reconcile inventory, health, quest flags, position, and local UI before re-enabling input. Define duplicate-connection and occupied-seat policy without evicting an unrelated player. In couch co-op, distinguish a disconnected controller from leaving the party. If host migration is unsupported, provide a safe exit stating what progress survives rather than rolling the whole party back.
- **Network test suite:** Run 10 minutes of lossy inputs with zero dropped/doubled presses, on-time guest evasion check, bandwidth budget check, and disconnects before/after reward commit, during transition, after seat expiry, and from a stale client. Distinguish simulated vs real network tests.
