# Rigging, Blend Trees, and Event Synchronization

## 1. Standard Humanoid Bone Hierarchy

Keep naming predictable for clean retargeting and procedural look-at/IK:

```text
root (y=0 ground anchor)
└─ hips
   ├─ spine -> chest -> neck -> head
   ├─ left_shoulder -> left_upper_arm -> left_lower_arm -> left_hand
   ├─ right_shoulder -> right_upper_arm -> right_lower_arm -> right_hand
   ├─ left_upper_leg -> left_lower_leg -> left_foot -> left_toe
   └─ right_upper_leg -> right_lower_leg -> right_foot -> right_toe
```

- Place joint pivots inside the real limb volume. Many bad deformations come from misplaced pivots.
- Separate swing from twist and distribute twist along the limb with helper bones.
- Set explicit weight ownership before smoothing; blind smoothing and nearest-surface transfer leak across limbs and shells.
- Cap vertex skinning influences to **4 bones per vertex** (standard glTF/WebGPU limit).
- Keep non-uniform scale strictly at `1.0` on animated bones to prevent skewed normals and broken IK.

## 2. Locomotion Blend Tree Targets

| State | Blend Parameter | Transition Duration | Loop |
| --- | --- | --- | --- |
| `idle` | `speed < 0.1` | `0.22 s` | Yes |
| `walk` | `0.1 <= speed < 3.2` | `0.18 s` | Yes |
| `run` | `speed >= 3.2` | `0.15 s` | Yes |
| `jump_start` | `airborne && vy > 0` | `0.06 s` | No |
| `fall` | `airborne && vy <= 0` | `0.14 s` | Yes |
| `land` | `just_grounded` | `0.08 s` | No |
| `attack` | `trigger_attack` | `0.08 s` | No (upper-body mask when moving) |

Match playback rate, measured planted-foot stride, and stride phase to ground speed so feet stay planted. Align transitions by supporting limb, cap cadence during short bursts, and ease speed into the blend so sudden stops do not snap the hips. Never apply both root motion and controller displacement on the same step.

## 3. Procedural 2-Bone IK and Look-At

- Use analytic 2-bone IK (law of cosines, continuous pole vector) for foot grounding on slopes and hand placement on props. Soften IK near full extension to prevent knee snap.
- Blend IK weight smoothly (`mix in [0, 1]`) during enter/exit transitions.
- Clamp head/neck look-at yaw to `+/- 65 deg` and pitch to `+/- 35 deg`. Lead motion with eyes, then head, then body.

## 4. Animation Event Markers and Regression Checks

Record frame-accurate markers in `.anim-sm.json`:

- Footsteps (`sfx:footstep_stone`) at exact heel-strike frames; deduplicate blended clips and suppress footsteps while airborne or sliding.
- Weapon active frames (`hitbox:on` / `hitbox:off`) aligned with anticipation, peak, and recovery phases.
- VFX bursts (`vfx:slash_arc`) timed 1 frame ahead of impact peak.
- **Automated checks:** assert max foot slide over a recorded loop, worst single-frame bone rotation (catches hitches/overshoot), and compressed-vs-source error (`<= 2.5 deg`, `<= 0.5%` height).
