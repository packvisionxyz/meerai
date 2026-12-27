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
- **Opening reachability:** Check `dodge_end + travel + windup < opening_end` for the slowest viable build.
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

- Time to first useful upgrade and longest drought.
- Duplicate share, upgrade count, and share still empty at the cutoff.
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

- Store learned lessons per player profile (or machine), never per save slot.
- Save hint acknowledgement separately from demonstrated mastery.
- Cancel queued hints immediately if the player solves the objective or enters danger.
- Draw button/key glyphs dynamically from active bindings and connected device; in shared play, show each player prompts when that player needs them.
