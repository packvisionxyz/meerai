# Studio Physics Simulation

Build deterministic, jitter-free rigid-body physics matching Studio's pure-Rust solver (`.physics.json`) and browser `@dimforge/rapier3d-compat` / `@dimforge/rapier2d-compat` runtimes.

## 1. Core Simulation Laws

- **Explicit WASM init:** Always `await RAPIER.init()` once before constructing `World`, `RigidBodyDesc`, or `ColliderDesc` in browser builds.
- **Fixed timestep:** Step physics strictly inside a clamped accumulator (`dt <= 0.1 s`, `FIXED_DT = 1 / 60`). Never pass variable `requestAnimationFrame` delta directly into `world.step()`.
- **Plain transform copy:** Copy `{ x, y, z }` and `{ x, y, z, w }` explicitly from Rapier bodies onto Three.js meshes (`mesh.position.set(t.x, t.y, t.z)`). Never assume Rapier return values are `THREE.Vector3` instances.
- **CCD for fast movers:** Enable `setCcdEnabled(true)` on projectiles, bullets, and thin fast bodies so they never tunnel through walls.
- **Single source of truth:** Keep `.physics.json` collider half-extents, radii, gravity, layer masks, joints, restitution, and friction aligned with TypeScript runtime definitions.

## 2. Studio Parity Verification

1. Author `.physics.json` worlds under `assets/physics/`.
2. Simulate deterministically in Studio (Desktop Physics Sandbox or `/physics/simulate-step`) across 120+ ticks to verify resting heights, contact resolution, collision layer filtering, and joint stability.
3. Preview bodies, colliders, and trajectories inside Studio Preview (`?kind=physics`).
4. Run `studio_apply_codegen` to keep `src/generated/physics.ts` synchronized with indexed `.physics.json` files.

## References

- `rapier-patterns.md` — character controllers, collision groups, joints, raycast queries, sleeping, vehicles, and ragdolls.
