# Rapier 3D/2D & `.physics.json` Patterns

## 1. Collision Groups and Layer Masks

Encode membership and filter bitmasks consistently (`(membership << 16) | filter`):

- `Layer 0` (`1`): Static world / terrain
- `Layer 1` (`2`): Player controller
- `Layer 2` (`4`): Dynamic props / debris
- `Layer 3` (`8`): Enemies / NPCs
- `Layer 4` (`16`): Projectiles (CCD enabled)
- `Layer 5` (`32`): Sensor triggers (no impulse response)

## 2. Kinematic Character Controller

Prefer a kinematic capsule body driven by `KinematicCharacterController` instead of a tumbling dynamic rigid body:

- Enable autostep (`maxHeight: 0.35`, `minWidth: 0.2`) for stairs and curbs.
- Set `maxSlopeClimbAngle` (`45 deg`) and `minSlopeSlideAngle` (`30 deg`).
- Enable `enableSnapToGround(0.3)` so moving down slopes never hops into fall states.
- Combine with `80–120 ms` jump buffering and coyote time.

## 3. Joint Types and Stability

| Joint | `.physics.json` Kind | Use Case |
| --- | --- | --- |
| Rigid weld | `fixed` | Breakable attachments, carried props |
| Hinge | `revolute` | Doors, wheels, levers, pendulums |
| Tether | `distance` | Chains, hanging signs, cranes |
| Suspension | `spring` | Buoyancy bobbers, shock absorbers, ragdoll muscles |

Keep mass ratios between joined bodies under `10:1` and increase `substeps` (`4–8`) when stacking or chaining multiple joints.

## 4. Raycast and Shape Queries

- Filter out the shooter's own collider and sensor layers during weapon/camera raycasts.
- Use capsule/sphere casts for third-person camera collision avoidance so the lens never clips inside thin walls.
- Reuse raycast hit objects or simple structs in hot loops to avoid GC churn.

## 5. Sleeping and Rest Hygiene

- Tune `linear_damping` (`0.02–0.1`) and `angular_damping` (`0.05–0.15`) so crates settle cleanly without perpetual micro-jitter.
- Treat bodies resting below velocity epsilon as settled in `.physics.json` validation tests.
