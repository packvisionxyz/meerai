# Design Bible, Vertical Slice, and Level Readability

Checklists for agreeing on a game direction, cutting a vertical slice to the smallest testable promise, and validating spatial readability.

## 1. Design Bible Pages

Keep one short page per topic under `docs/` or linked from `CONSTITUTION.md`. Skip pages the game does not need. **Confirm Overview first** before writing any other page.

| Page | Required Content |
| --- | --- |
| Overview | One-sentence pitch, "what players tell a friend", 2–3 named audience groups, 3 falsifiable pillars, core loop, minute-by-minute first session, what exists vs what is needed, techniques learned from references (never borrowed content), top 3 risks with cheapest disproving test, open questions with dated owner answers |
| Story | Surface premise vs truth, beat spine where each beat costs or changes something, scene actions (not passive exposition), character want/wound/voice/role, ending resolution |
| World | Gameplay twist and orienting landmark per area, opponent families with clear roles, one rule taught safely before being broken |
| Look and Sound | Plain visual terms (no artist/studio/game names), reserved color law, lighting arc per area, silhouette tests at play size, asset and performance budgets, HUD-to-world link, audio mood and silence rules |
| Systems | Per-system feel goal and hard non-goals, handing numerical details to matching Studio craft skills |

For an existing game, reconstruct the bible from the build and code first. Mark what exists, what was planned, and escalate every contradiction to the owner rather than resolving it silently.

Decision records in `CONSTITUTION.md` list: date, who decided, constraint, alternatives considered, trade-off, evidence, sources read, and revisit trigger.

## 2. Concept Art Provenance Record

Store one record beside each concept or reference image:

- `source` and `tool` / `model` / `version`
- `prompt` and `seed`
- `license` and parent files (if derived)
- `selected_by`, `selected_reason`, and date
- content `hash`

Keep earlier versions, inspect any text rendered inside generated images against the bible, and generate credits tables from these records. Lock one **style target image** first and reuse its exact plain-language style description in every downstream prompt; paint highest-risk scenes first (hub, first area, major opponent, one UI screen). State take count and cost before generating, and let the owner pick—a metric or model preference never replaces owner selection. Never imitate an existing game's names, characters, art, logos, or music. Keep neutral flat-lit character turnarounds in **front, side, and back views**. Compare every finished asset side-by-side against its reference at play size.

## 3. Vertical Slice Cut Rules

- **Promise and quality bar:** Express the slice as one verb and one consequence (for example, "deduce a suspect and see who trusts you"). After graybox proves the core decision, bring one narrow stretch (roughly the first 15 minutes) to the **final quality bar** before adding breadth. Only expand the slice once you know what the next piece tests.
- **Existing build walk and preserved quiet:** From a clean profile, mark the first choice, first consequence, first recovery, and first voluntary repeat. Cut screens that sit in front of them without aiding a decision while keeping **essential context, consent, access settings, and deliberate quiet/authored pacing** (do not force frantic action into slow narrative openings).
- **Low-tech social/co-op test:** Prototype social mechanics by proving what each role knows and the exchange proving both contribute before building networking.
- **No silent double-fire:** Carry one visual or audio cue across the transition into play, define exact input ownership transfer, and test skipping so a confirmation press cannot trigger the first gameplay action.
- **Return loop:** Resolve the promise cleanly, preserve completion on restart, and let the same mechanics pose a new question (alternate solution, optional challenge, or replayable stage).
- **Cut list:** Return three concrete outputs: playable beat sequence, explicit cut list, and stopping test.

## 4. Level Readability and Navigation Checks

- **Single layout source and load validation:** Generate blockout, collision, spawns, lights, checkpoints, and help zones from one data file. Apply art overrides after generation rather than hand-editing generated output. Validate layout invariants on load (every tile belongs to a room, every door connects).
- **Pre-decoration decision graph:** Sketch entry, choices, goals, shortcuts, branches, and returns marking what the player can know at each choice. Block out the **longest uncertain stretch** at play scale before decorating.
- **Distance-transform clearance:** Check walkable ground minus props so every required passage clears at least half the body width plus a safety margin.
- **Camera-side sightlines and false-traversable props:** Keep tall foreground props off the camera side of paths, or fade/silhouette the player through cover. Check props for silhouettes that falsely look traversable, rechecking under alternate lighting and LOD levels.
- **Fork differentiation and linear exits:** Distinguish progression exits, optional branches, and locked routes with consistent silhouettes, materials, lighting, or labels. In linear action levels, prefer one exit per area with no forced return through cleared ground. Test that an open-objective marker can be shown on demand and after no progress.
- **Backtracking, wrong-turn replays, and non-spatial maps:** Walk routes forward, backward, and after state changes; confirm landmarks still orient from alternate angles. On wrong turns, freeze a replay just before the mistake (same camera/seed/state) and log visible exits, first attention pull, and competing cues. Use stable labels, connection styles, and state changes on non-spatial maps.
- **Generated maps:** Run state-space reachability (`location + inventory/keys`) so consumable keys cannot soft-lock a route. Save failing seeds as regression tests.
- **Pacing target:** Place the first meaningful challenge within about 60 seconds and a decision every few seconds, adjusted for genre.

A pathfinding query proves connectivity only. Track human navigability separately.
