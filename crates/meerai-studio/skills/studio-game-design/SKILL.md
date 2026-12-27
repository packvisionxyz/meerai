# Studio Game Design

Plan concepts, vertical slices, readable levels, encounters, progression, boring-game diagnosis, and onboarding before committing production art or content. Use `studio-gameplay-systems` for fixed-step loops, input handling, movement math, saves, and co-op sync.

## 1. Concept and Design Bible

Write a concise design bible in `CONSTITUTION.md` or `docs/` before building:

- **Core loop:** State in one sentence what the player does, what they risk, what they get, and why they repeat.
- **Pillars:** Define three falsifiable rules that every feature passes or fails.
- **Early decisions:** Lock target platforms, primary input scheme, output mode (real-time vs offline render), save versioning, and multiplayer authority early because they are costly to change later.
- **Factual assets:** Keep real logos, copy, brand hex colors, and measured dimensions separate from creative choices.
- **Decision log:** Record key choices in `CONSTITUTION.md` with date, constraint, trade-off, and revisit trigger.
- **Concept art provenance:** Store source, tool, model, prompt, seed, license, owner pick, and hash beside each concept image. Keep flat-lit neutral character turnarounds separate from expressive key art so dramatic lighting does not bake into sprites or textures.

See [design-bible-and-slice.md](design-bible-and-slice.md) for bible page checklists and concept-art provenance fields.

## 2. Vertical Slice and Early Architecture

Prove the riskiest interaction with plain gray shapes before spending time on production art:

- **First ten seconds:** Open with play, not a menu wall or long exposition. Cut or defer screens that delay the first meaningful choice.
- **One core, thin edges:** Keep rules, economy, and progression in pure deterministic modules (commands and seed in, state and events out), separate from rendering, input, storage, and platform glue.
- **Explicit phases:** Model any flow that would take three or more booleans (cutscenes, loading, menus, rewards) as a phase state machine.
- **Shared action timeline:** Give each action one duration and contact timestamp shared by rules, animation, sound, and telegraphs.
- **Slice tooling:** Ship each slice with a jump-to-state entry and an automated test from clean start to ending, retry, and skip.

## 3. Level Readability, Encounters, and Progression

- **Level readability:** Drive blockout, collision, spawns, lights, and checkpoints from one data layout. Match visible solid art to collision shapes. Check walkable clearance (`>=` half body width plus margin) with a distance transform. Give each area one orienting landmark and distinguish main exits from optional branches.
- **Encounters:** Align telegraphs to the real damage volume and action timeline (`~0.45 s` normal enemy, `~0.9 s` boss; track for the first half, then commit). Limit simultaneous attackers per player with attack tokens (`2–3` melee, `1` ranged, `~0.3 s` stagger). Keep post-dodge openings reachable by the slowest viable approach.
- **Loot and progression:** Drive drops from per-player kill budgets with pity counters and dry-streak guarantees for consumables. Simulate hundreds of seeded runs across short-session, specialist, and near-complete cohorts. Separate rarity tiers by silhouette, light height, and sound, not color alone.
- **Onboarding and fun diagnosis:** Teach one action safely before combining two. Run stuck detectors on the rules clock and suppress hints once solved or during danger. Draw glyphs from active bindings. Diagnose boring loops with a 3-persona choice-gap audit and balance nested Micro/Core/Session/Meta loops with positive snowball caps and honest streaks.

Load [encounters-loot-onboarding.md](encounters-loot-onboarding.md) for default starting numbers, cohort metrics, stuck-detector rules, boring-game diagnosis, and nested retention loops.

## Verification

1. Have a fresh reader state the core loop and three pillars after reading only the overview.
2. Check every planned feature against a pillar; cut or defer features that serve none.
3. Run seeded simulations for encounter clear times, telegraph-to-hit alignment, and loot drought cutoffs (`p90` included; mark unfinished runs explicitly).
4. Validate layout connectivity under real key and ability rules, then walk the first session from a clean state without narration.
5. Report what was **measured** (simulations and automated tests), **observed** (playthrough captures), and **untested** (still needing a human player).

## References

- [design-bible-and-slice.md](design-bible-and-slice.md) — design bible page checklists, vertical-slice cut rules, level readability checks, and concept-art provenance fields.
- [encounters-loot-onboarding.md](encounters-loot-onboarding.md) — starting numbers for telegraphs, attack tokens, budget drops, pity counters, seeded cohorts, stuck detectors, boring-game diagnosis, and nested loops.
