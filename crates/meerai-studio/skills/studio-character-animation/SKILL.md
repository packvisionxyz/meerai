# Studio Character Animation

Build expressive, clean-transitioning 3D skeletal and 2D Spine 4.2 character animation systems with deterministic playback and synchronized gameplay events.

## 1. 3D GLTF Skeletal Pipeline

- **Instancing rigged characters:** Always clone skinned scenes with `SkeletonUtils.clone(gltf.scene)` instead of `.clone(true)` so each entity owns an independent bone matrix hierarchy.
- **AnimationMixer lifecycle:** Create one `THREE.AnimationMixer(root)` per character; step `mixer.update(fixedDt)` on the simulation tick so animations match physics and offline captures.
- **Smooth transitions:** Use `nextAction.reset().setEffectiveWeight(1).crossFadeFrom(prevAction, 0.15..0.25, true).play()` instead of snapping poses abruptly.
- **Morph targets & blendshapes:** Drive facial visemes/expressions smoothly with damped interpolation (`0..1`), keeping active morph targets minimal for GPU skinning budgets.
- **Root-motion sync:** For game characters, prefer capsule-driven locomotion with matched clip speed over raw root motion, or extract delta displacement each tick and feed it to the character controller.

## 2. Clean-Room 2D Spine 4.2 Pipeline

- Store skeletons under `assets/sprites/*.spine.json` (contains zero Esoteric Software Spine Runtime code).
- Validate FK bone hierarchies, animated `rotate`/`translate`/`scale` timelines, 2-bone IK targets, path offsets, physics sway, and lossless clipping blocks using Studio's `/spine/evaluate` endpoint and `SpineEditorView`.
- Pair gameplay state transitions and frame-locked SFX/hitbox triggers inside `.anim-sm.json` documents.

## 3. Verification

- Inspect clip counts and node hierarchies with `studio_inspect_3d`.
- Preview rigged `.glb` animation clips and `.spine.json` timelines in Studio Preview (`?kind=model3d` / `?kind=model2d`) scrubbing start, mid-pose, peak action, and loop seam frames.

## References

- `rigging-and-blending.md` — humanoid bone hierarchy, locomotion blend trees, animation event sync, and skinning caps.
