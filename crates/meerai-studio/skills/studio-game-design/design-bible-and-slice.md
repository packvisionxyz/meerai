# Design Bible, Vertical Slice, and Level Readability

Checklists for agreeing on a game direction, cutting a vertical slice to the smallest testable promise, and validating spatial readability.

## 1. Design Bible Pages

Keep one short page per topic under `docs/` or linked from `CONSTITUTION.md`. Skip pages the game does not need.

| Page | Required Content |
| --- | --- |
| Overview | One-sentence pitch, 2–3 named audience groups, 3 falsifiable pillars, core loop, minute-by-minute first session, top 3 risks with cheapest disproving test, open questions with dated owner answers |
| Story | Surface premise vs truth, beat spine where each beat costs or changes something, scene actions (not passive exposition), character want/wound/voice/role, ending resolution |
| World | Gameplay twist and orienting landmark per area, opponent families with clear roles, one rule taught safely before being broken |
| Look and Sound | Plain visual terms (no artist/studio/game names), reserved color law, lighting arc per area, silhouette tests at play size, HUD-to-world link, audio mood and silence rules |
| Systems | Per-system feel goal and hard non-goals, handing numerical details to matching Studio craft skills |

For an existing game, reconstruct the bible from the build and code first. Mark what exists, what was planned, and every conflict.

## 2. Concept Art Provenance Record

Store one record beside each concept or reference image:

- `source` and `tool` / `model` / `version`
- `prompt` and `seed`
- `license` and parent files (if derived)
- `selected_by`, `selected_reason`, and date
- content `hash`

Keep earlier versions, inspect any text rendered inside generated images against the bible, and generate credits tables from these records.

## 3. Vertical Slice Cut Rules

- **Promise:** Express the slice as one verb and one consequence (for example, "deduce a suspect and see who trusts you").
- **Existing build walk:** From a clean profile, mark the first choice, first consequence, first recovery, and first voluntary repeat. Cut screens that sit in front of them without aiding a decision.
- **No silent double-fire:** Carry one visual or audio cue across the transition into play, define exact input ownership transfer, and test skipping so a confirmation press cannot trigger the first gameplay action.
- **Return loop:** Resolve the promise cleanly, preserve completion on restart, and let the same mechanics pose a new question (alternate solution, optional challenge, or replayable stage).
- **Cut list:** Return three concrete outputs: playable beat sequence, explicit cut list, and stopping test.

## 4. Level Readability and Navigation Checks

- **Single layout source:** Generate blockout, collision, spawns, lights, checkpoints, and help zones from one data file. Apply art overrides after generation rather than hand-editing generated output.
- **Distance-transform clearance:** Check walkable ground minus props so every required passage clears at least half the body width plus a safety margin.
- **Camera-side sightlines:** Keep tall foreground props off the camera side of paths, or fade/silhouette the player through cover.
- **Fork differentiation:** Distinguish progression exits, optional branches, and locked routes with consistent silhouettes, materials, lighting, or labels.
- **Backtracking and reverse approach:** Walk routes forward, backward, and after state changes; confirm landmarks still orient from alternate angles.
- **Generated maps:** Run state-space reachability (`location + inventory/keys`) so consumable keys cannot soft-lock a route. Save failing seeds as regression tests.
- **Pacing target:** Place the first meaningful challenge within about 60 seconds and a decision every few seconds, adjusted for genre.

A pathfinding query proves connectivity only. Track human navigability separately.
