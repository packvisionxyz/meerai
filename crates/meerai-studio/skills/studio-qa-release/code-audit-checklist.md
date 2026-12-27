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

## 2. Severity Tiers

| Tier | Rule |
| --- | --- |
| Blocker | Unintended loss of progress, crash, hard lock, inaccessible critical path, or broken promised experience. Traced faults qualify without runtime repro. (Use High only when the game itself offers a clear in-game escape preserving progress.) |
| Suspected blocker | Critical fault with one inferred step; list after confirmed blockers and name the settling check. |
| High | Frequent or severe core-loop issue undermining control, understanding, fairness, or trust. |
| Medium | Meaningful friction in a narrower flow with a workaround. |
| Polish | Minor refinement that does not change what the player can do or decide. |

## 3. Startup Loading Milestones and Fault Injection

Track three separate milestones on the target device with empty cache and warm cache:

1. **First visible response** — depends on nothing beyond entry HTML/executable (inline minimal art/font; keep game script inert until start).
2. **First responsive control** — required bindings, save migration, and core input ready.
3. **First playable state** — required scene, collision, and audio ready; defer optional areas, skins, and cinematics.

- **Progress truthfulness:** Expose completed units with a stable denominator (measured weights when phases differ) or an indeterminate indicator for unknown work. Reset stall timers on useful work, not elapsed time.
- **Fault matrix:** Exercise cold launch, cached restart, delayed dependency, missing required file (visible title-screen error), and retry while the prior request is still in flight. Confirm one active scene and one input handler set.
- **Build identity:** Derive build id from a content hash so stale tabs/clients detect version mismatch cleanly.

## 4. Ranked Audit Report Template

1. **Verdict and scope:** One-line verdict, one-line blocker list, what ran vs only read, evidence sources, and limits.
2. **Ranked findings:** One unified numbered list ordered by tier. For each Blocker/High/milestone-Medium include: impact, evidence label + location, repro/verification step, cause + confidence, smallest fix, relative effort, and pass condition. Place remaining items under **Also found** (tier, label, location, consequence).
3. **Coverage and strengths:** Per-area status (`working`, `read-only clean`, `needs work`, `missing`, `untested`, `inapplicable`), strengths to protect, and top unknown.
4. **Roadmap:** Next session, next milestone, later polish, cut option for tight deadlines.
5. **Next action:** One ready-to-run task with constraints and before/after check.
