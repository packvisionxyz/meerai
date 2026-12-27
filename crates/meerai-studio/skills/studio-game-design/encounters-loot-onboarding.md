# Encounters, Loot, and Onboarding Defaults

Starting numerical defaults adapted from shipped games. Treat each value as a baseline to tune against measured runs and playtests.

## 1. Encounter Design Defaults

| Parameter | Starting Default | Notes |
| --- | --- | --- |
| Normal enemy telegraph | `~0.45 s` | Track target for the first half, then commit |
| Boss attack telegraph | `~0.90 s` | Keep fixed as party size or difficulty rises; offer assist extension |
| Melee attack tokens | `2–3` per player | Stagger starts by `~0.3 s`; fan attackers around the target |
| Ranged attack tokens | `1` per player | Keep off-screen directional cues active until danger clears |
| Wave trigger | When `<= N` remain | Short pause between waves; wake idle stragglers automatically |
| Assist trigger | After `3` deaths | Soften optional modifiers per wipe up to a cap |

- **Phase table:** Store health threshold, opening duration, pause between attacks, warning length, and minimum punish gap in one table per boss.
- **Stagger:** Fill stagger by skill weight, not hit count, so fast low-weight spam does not bypass poise rules.
- **Opening reachability and 6-point timeline:** Check `dodge_end + travel + windup < opening_end` for the slowest viable build (express turn-based openings in legal actions and resource costs). Mark `first perceivable cue -> target lock -> earliest harm -> last harm -> recovery -> next legal response` on both a loss and an unexpectedly easy win; cancel obsolete warnings immediately on interruption and keep cues for off-screen/underground sources.
- **Sim-driven HP and co-op scaling:** Set HP from simulated fights against a target duration and rerun whenever a new ability lands. With more players, raise HP, raise damage modestly, and keep telegraphs fixed. Measure the **longest stretch with no meaningful decision** and trim forced inactivity that adds no tension.
- **Automated encounter checks:** Assert that a bot clears every pack, fight length stays in range, and telegraph fill ends on the hit frame. Regress against **weak, typical, and strong builds** while preserving deliberate power moments.
- **Fast kills:** If enemies die before acting, adjust spacing, cover, or staggered arrival before raising health.

## 2. Loot and Progression Defaults

| Mechanic | Starting Default | Notes |
| --- | --- | --- |
| Budget drop trigger | Random threshold `0.65–1.35` | Each kill adds enemy share; force first threshold low and first drop as a clear upgrade |
| Tier weights | Per source, out of `1000` | Display exact pool odds matching the live draw rule |
| Tier pity counter | Per player | Guarantee each upper tier by a fixed drop count |
| Slot rescue | After several unequipped drops | Force a useful tier for the weakest equipped slot |
| Consumable drop chance | `~8%` base | Decay as held count rises; boost when low/empty; guarantee after `~16` dry kills |
| Party drops | Individual rolls | Never reduce one player's drops because another player joined |

### Seeded Cohort Simulation Checklist

Run hundreds of fixed-seed histories for at least three profiles: short session, single-build specialist, and near-complete collection. Report:

- Time to first useful upgrade and longest drought across **varying play frequencies** (casual vs frequent calendar-time droughts) and **varying starting inventories**. Run enough repetitions that cohort conclusions stabilize.
- Separate **rarity**, **usefulness**, and **excitement** (a common drop can complete a rare build). Define duplicate conversion value and storage limits, and verify solo vs party parity in automated tests.
- Duplicate share, upgrade count, and share still empty at the cutoff. Observe actual post-drop player choices (equip/use), not only drop visibility.
- If fewer than `90%` reach a target within the window, report `p90 > cutoff` instead of truncating unfinished runs.
- For independent rolls with probability `p`, sanity-check zero-success rate after `n` rolls against `(1 - p)^n`; test stateful pity with the real sequence.
- Verify reload cannot replay or duplicate an award, and boundary caps/zero-weight pools do not divide by zero or stall.
- Test rarity readability with audio muted and color removed (silhouette, light height, label, and sound motif).

## 3. Onboarding and Stuck-Detection Defaults

| Signal | Trigger (Rules Clock) | Guard / Suppression |
| --- | --- | --- |
| Lesson card | Show after `~1 s` of calm | Tick off lines as performed; step aside after `~20 s` unused with capped re-shows |
| Death detector | `~3` deaths, then `+3` more | Reset on section clear |
| No-progress detector | `~120 s` without `0.5 m` gain | Exclude fights, pauses, reading, and exploration |
| Repeated-attempt detector | `~5` attempts in small radius within `40 s` | Catches non-fatal quit points (for example missed climbs) |
| Calm-standing detector | `~9 s` outside combat | Cooldown between nudges; never interrupt exploration or reading |
| Waypoint marker | New step, post-fight, or `~12 s` no closer | Always offer manual toggle and off-screen edge tab |

- **4-way onboarding failure taxonomy:** Classify misses as **discovery**, **interpretation**, **execution**, or **interference**. A correct player action rejected by input or collision needs a mechanics fix, not more tutorial text.
- **3-stage scaffolding and escalation ladder:** Teach via (1) isolated low-cost attempt -> (2) **unscaffolded repeat** -> (3) combine with a prior action. Show the least revealing useful cue first, escalating to demos only on request or repeated failure, with a readable non-motion alternative. Never show a lesson to someone who already performed the action.
- Store learned lessons per player profile (or machine), never per save slot. Save hint acknowledgement separately from demonstrated mastery, and keep manual help always reachable.
- Cancel queued hints immediately if the player solves the objective or enters danger. Recheck both relevance and **screen space** before popping a queued hint.
- **Transfer test matrix:** Verify first unprompted use in a new context plus four traces: immediate success, repeated misses, **idle sightseer (must not trigger spoiler)**, solve while a card is queued, and mid-session input device swap.
- Draw button/key glyphs dynamically from active bindings and connected device; in shared play, show each player prompts when that player needs them.

## 4. Boring-Game Diagnosis and Nested Retention Loops

- **3-persona choice-gap audit:** Play as (1) a clueless newcomer reading nothing, (2) a skilled player, and (3) a breaker. Log every gap between meaningful choices; long gaps pinpoint boredom. Diagnose five root causes: one dominant answer, zero or excessive failure cost, rewards that change nothing, nothing new after minute 1, and invisible goals. Lead with the single biggest cause and separate measured defects from taste questions needing a human player.
- **Four nested loops:** **Micro** (seconds: crisp input/response), **Core** (minutes: `< 1 s` retry showing how close the miss was), **Session** (days: open honest goals and natural high-point exit), and **Meta** (weeks+: horizontal playstyles and synergies rather than raw stat inflation).
- **Feedback-loop stability:** Cap positive snowball duration before runaway leads erase tension. Pair with transparent negative stabilizers and daily economy source-vs-sink tracking (give newcomers enough soft currency to try the core shop before paying).
- **Session runway dead-air detector:** Log idle stretches (`~20 s` on the main screen with no unread cue, no active target in range, and no modal open) to spot missing loop sinks instead of spamming notifications.
- **Honest streaks and safe prestige:** Bank streaks on first daily claim using local calendar days without erasing earned progress on missed days. For prestige resets, track server-side item provenance, use idempotent receipt recovery, and protect favorited or active items.
