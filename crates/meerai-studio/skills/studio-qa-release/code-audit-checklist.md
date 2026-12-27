# Code Audit Checklist, Startup Budgets, and Report Format

Reference for whole-game audits and milestone release readiness checks.

## 1. Seven Silent Code Fault Classes

List modes, per-run vs saved state, clocks, and waits first, then trace each class end-to-end:

| Class | What to Trace |
| --- | --- |
| Reset | Verify retry, restart, and return-to-title reset every per-run field (timers, queues, listeners, input locks, escalating difficulty) while keeping settings and lasting progress. |
| Clocks | Confirm every timer, cooldown, spawn, and wait uses the rules clock (freezes on pause) and stays frame-rate independent. |
| Saves | Compare written vs read fields, types, and defaults. Trace missing, older, newer, truncated, corrupt, and write-failed saves. |
| Ways out | Confirm every load, wait, lock, transition, and dialog handles failure, cancellation, and double trigger. Verify win/loss/progression fires once. |
| Rules and numbers | Compare constants with neighbors and UI text. Hunt reversed comparisons, off-by-one limits, unit mismatches, dead values, and warnings shorter than reaction time. |
| Input and feedback | Verify required actions work on every supported device, fire the right count per press/hold, and give clear feedback. |
| Tests | Read what passing tests assert, not just pass/fail. List high-risk paths with zero test coverage. |

Try to disprove every suspected fault by checking guards and callers elsewhere before reporting it.

### Player-Journey Walk and 12-Area Probes

Walk cold launch -> first choice -> normal loop -> failure & retry -> busy/late-game -> pause/interrupt -> save & return -> completion. Vary one condition at a time (input, viewport, difficulty, party size), capture normal camera/HUD before opening debug overlays, and reproduce highest-risk symptoms twice against a known-good state. Check cross-system interactions (whether a required decision/input occurs while a symptom is present, such as a valid warning hidden behind bloom or dialogue) across 12 areas including midgame/endgame choice collapse, muted audio cues, long localized text, and offline/entitlement checks.

- **Source discipline:** Distinguish implemented features, plans, and unused code; label developer notes as supplied evidence; cite video timecodes and state whether footage was actually watched; never treat a screenshot as latency proof or a crash log as root cause.
- **Genre-relative bar and follow-ups:** Benchmark against the game's own strongest representative moment, distinguishing deliberate exclusions from gaps. On follow-up audits, rerun identical paths and mark each prior finding `fixed`, `partially fixed`, `unchanged`, or `unverified`, reporting regressions before new polish.
- **Performance finding tag:** Name the scale/load where each perf issue hurts and tag `CONFIDENCE: static-provable` or `needs-runtime-confirmation` with the confirming profiler command.
- **Snapshot-safe refactors:** Before refactoring gameplay or shader code, copy target files to `.meerai/tmp/` snapshots (never revert with `git checkout` over uncommitted work). Diff behavior, edge cases, and callers against the snapshot, and never delete tests without runtime mutation proof.

## 2. Severity Tiers

| Tier | Rule |
| --- | --- |
| Blocker | Unintended loss of progress, crash, hard lock, inaccessible critical path, or broken promised experience. Traced faults qualify without runtime repro. (Use High only when the game itself offers a clear in-game escape preserving progress.) |
| Suspected blocker | Critical fault with one inferred step; list after confirmed blockers and name the settling check. |
| High | Frequent or severe core-loop issue undermining control, understanding, fairness, or trust. |
| Medium | Meaningful friction in a narrower flow with a workaround. |
| Polish | Minor refinement that does not change what the player can do or decide. |

State **confidence** separately from severity tier: weak proof never lowers a tier, strong proof never raises it. A rare trigger (such as a failed load) lowers rank inside Blockers rather than downgrading its tier. Requiring the player to quit, reload, or relaunch does not count as an in-game escape.

## 3. Startup Loading Milestones, Byte Budgets, and Fault Injection

Track three separate milestones on the target device with empty cache and warm cache:

1. **First visible response** — depends on nothing beyond entry HTML/executable (inline minimal art/font; keep game script inert until start).
2. **First responsive control** — required bindings, save migration, and core input ready.
3. **First playable state** — required scene, collision, and audio ready; defer optional areas, skins, and cinematics.

- **Starting browser byte budgets (empty cache):** `15 MB` first play, `8 MB` per later chapter, `~50 MB` total. Add an automated check measuring empty-cache download bytes from every starting point.
- **Behind-title prefetch and streaming:** Prefetch deferred content at low priority across `~2` lanes smallest-first, stream music, show placeholders until heavy models arrive, and **upload textures as they arrive** (not on first view). Yield during finalization so progress paints, verify the fastest gameplay route cannot outrun streaming, keep save migrations atomic, and ignore late completions from superseded load attempts. Use bounded retries for recoverable loads, fallbacks for optional assets, and safe exits for required ones.
- **Progress truthfulness:** Expose completed units with a stable denominator (measured weights when phases differ) or an indeterminate indicator for unknown work. Reset stall timers on useful work, not elapsed time.
- **Fault matrix:** Exercise cold launch, cached restart, delayed dependency, missing required file (visible title-screen error), and retry while the prior request is still in flight. Confirm one active scene and one input handler set.
- **Build identity:** Derive build id from a content hash so stale tabs/clients detect version mismatch cleanly.

## 4. Ranked Audit Report Template

1. **Verdict and scope:** One-line verdict, one-line blocker list, what ran vs only read, evidence sources, and limits.
2. **Ranked findings:** One unified numbered list ordered by tier. For each Blocker/High/milestone-Medium include: impact, evidence label + location, repro/verification step, cause + confidence, smallest fix, relative effort, and pass condition. Place remaining items under **Also found** (tier, label, location, consequence).
3. **Coverage and strengths:** Per-area status (`working`, `read-only clean`, `needs work`, `missing`, `untested`, `inapplicable`), strengths to protect, and top unknown.
4. **Roadmap:** Next session, next milestone, later polish, cut option for tight deadlines.
5. **Next action:** One ready-to-run task with constraints and before/after check.

## 5. Multi-Worker Coordination Discipline

When orchestrating parallel workers inside Studio:

- **Single-writer lock:** Name one writer per shared scene, prefab, binary asset, schema, or generated file. Parallelize only independent paths.
- **Single-machine GPU queue:** Run heavy GPU jobs (Blender renders, bakes, image/3D generation, auto-rigging, captures) strictly one at a time. Run CPU, code, and review tasks alongside the queue.
- **7-field task handoff brief:** Include (1) player goal + target device, (2) build revision + scene + repro steps, (3) owner + tools + allowed paths, (4) what stays unchanged, (5) shared file/dependency to leave alone, (6) pass condition + failure case, and (7) return changed paths, evidence, uncertainty, and next decision.
- **Cross-domain conflict isolation:** When visual and logic evidence disagree (for example warning visible in capture but dodge misses in play), align the first readable frame against event/input/damage traces before assigning art fixes.
- **Honest review and stop rule:** Never imply an independent second opinion from a role played by the same agent. Stop retries that produce no new evidence and record last verified state plus the next test.
