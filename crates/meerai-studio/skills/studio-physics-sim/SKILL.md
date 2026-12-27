# Studio Physics Simulation

Build deterministic, jitter-free rigid-body physics matching Studio's pure-Rust solver (`.physics.json`) and browser `@dimforge/rapier3d-compat` / `@dimforge/rapier2d-compat` runtimes.

## 1. Core Simulation Laws

- **Explicit WASM init:** Call `await RAPIER.init()` once before constructing `World`, `RigidBodyDesc`, or `ColliderDesc` in browser builds.
- **Fixed timestep and sub-stepping:** Step physics inside a clamped accumulator (`dt <= 0.1 s`, `FIXED_DT = 1 / 60`). Never pass variable `requestAnimationFrame` delta into `world.step()`. Sub-step fast bodies so no step moves more than `40%` of body radius.
- **Plain transform copy:** Copy `{ x, y, z }` and `{ x, y, z, w }` explicitly from Rapier bodies onto Three.js meshes (`mesh.position.set(t.x, t.y, t.z)`). Never assume Rapier return values are `THREE.Vector3` instances.
- **CCD and slopes:** Enable `setCcdEnabled(true)` on projectiles, bullets, and thin fast bodies. Push bodies sideways off faces steeper than the climb limit so step-up and ground snapping never turn a rejected slope into a staircase.
- **Moving supports:** Step supports before riders, add support displacement once, and render both at the same interpolation fraction. Clear interpolation history on respawn or teleport.
- **Single source of truth:** Keep `.physics.json` collider half-extents, radii, gravity, layer masks, joints, restitution, and friction aligned with TypeScript runtime definitions.

## 2. Studio Parity Workflow

1. Author `.physics.json` worlds under `assets/physics/` using masks and joints from [rapier-patterns.md](rapier-patterns.md).
2. Preview bodies, colliders, and trajectories inside Studio Preview (`?kind=physics`).
3. Run `studio_apply_codegen` to keep `src/generated/physics.ts` synchronized with indexed `.physics.json` files.

## Verification

1. Simulate deterministically in Studio (Desktop Physics Sandbox or `/physics/simulate-step`) across 120+ ticks to verify resting heights, contact resolution, collision layer filtering, and joint stability.
2. Add tests for a slope just past the climb limit, a thin wall vs CCD projectile, and a rider on a moving support across mismatched refresh rates.
3. Report settled velocity/height drift, mass ratios on joints, and any parity gap between Rust solver and browser Rapier.

## References

- [rapier-patterns.md](rapier-patterns.md) — collision layer masks, kinematic character controllers, joint types, raycast queries, and sleeping hygiene.
