# Rigging, Blend Trees & Event Synchronization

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

Match playback rate of `walk`/`run` proportionally to ground speed (`clipRefSpeed`) so feet never slide across the floor.

## 3. Procedural 2-Bone IK & Look-At

- Use analytic 2-bone IK (law of cosines, bend-positive sign flag) for foot grounding on slopes and hand placement on props.
- Blend IK weight smoothly (`mix in [0, 1]`) during enter/exit transitions to eliminate knee/elbow popping.
- Clamp head/neck look-at yaw to `+/- 65 deg` and pitch to `+/- 35 deg`.

## 4. Animation Event Markers

Record frame-accurate markers in `.anim-sm.json`:

- Footsteps (`sfx:footstep_stone`) at exact heel-strike frames.
- Weapon active frames (`hitbox:on` / `hitbox:off`) aligned with anticipation/peak/recovery phases.
- VFX bursts (`vfx:slash_arc`) timed 1 frame ahead of impact peak for punchy readability.
