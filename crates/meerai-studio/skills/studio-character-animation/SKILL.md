# Studio Character Animation

Build expressive, clean-transitioning 3D skeletal and 2D Spine 4.2 character animation systems with deterministic playback, grounded contacts, and synchronized gameplay events. Use `studio-2d-sprites` for frame-based 2D sprite sheets, video-to-sprite extraction, and `.sprite.json` atlases.

## 1. Isolate the Fault Layer First

When a character looks wrong, inspect in order and fix only the lowest faulty layer on a copy:

1. **Model:** Bad silhouette, pivot, or proportions in the rest pose.
2. **Skinning:** Bones move cleanly while the mesh pinches, thins, or drags a neighbor.
3. **Motion:** Bones jump, stall, or slide with the mesh hidden.
4. **Runtime:** Correct in the source tool, wrong in engine (influence limits, compression overshoot, retargeting, blend order, import scale).

## 2. Authoring Route Selection (Avoid Dense Raw Keyframe Tables)

Avoid hand-coding dense per-frame Euler keyframe tables for multi-bone rigs. Pick the route that matches the asset:

- **Organic 3D characters:** Export a static T/A-pose `.glb` and rig via Blender Rigify scripts or template-free auto-riggers (`UniRig`, `RigAnything`, or Mixamo-compatible standard humanoid skeletons) with retargeted motion clips.
- **Pre-rigged procedural `.glb` assets:** Build deterministic skeletal `.glb` files with bound bones (`JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`), parent-blended weights, and phase-lagged procedural presets (`idle_breathe`, `walk_cycle`, `gesture_cue`, `secondary_sway`) via `studio-build_rigged_glb`.
- **Mechanical rigs, cranes, turrets, and stylized creatures:** Drive motion with **analytic procedural math rigs**—closed-form damped harmonic springs, phase-coupled oscillators, 2-bone analytic IK, and volume-preserving squash-and-stretch (`scale_x = scale_z = 1 / sqrt(scale_y)`).
- **2D cutout / Spine 4.2:** Author `4–6` extreme storytelling poses (`anticipation`, `contact`, `passing`, `peak`, `follow-through`) with explicit easing curves (`cubic-bezier`), avoiding uniform linear interpolation.

## 3. 3D GLTF Skeletal Pipeline

- **Instancing rigged characters:** Clone skinned scenes with `SkeletonUtils.clone(gltf.scene)` instead of `.clone(true)` so each entity owns an independent bone matrix hierarchy.
- **AnimationMixer and single timeline:** Create one `THREE.AnimationMixer(root)` per character and step `mixer.update(fixedDt)` on the rules clock. Give each action one duration and contact timestamp shared by rules, animation, sound, and telegraphs; warp clip time piecewise-linearly so contact hits match at any attack speed.
- **Source of truth and GPU queue:** Edit source `.blend`/procedural scripts, never exported `.glb` binaries. Run heavy GPU jobs (generation, auto-rigging, preview renders) one at a time in a queue.
- **Distance-driven gait:** Measure stride directly from each clip's planted feet, blend stride between walk and run, advance phase by `distance / stride`, cap cadence during short bursts, and switch gait before speed looks frantic. Subtract moving-support velocity at the contact point, blend to a planted pose at low speed, and trigger footsteps from accepted contacts with a distance fallback.
- **Transitions and secondary motion:** Crossfade (`0.15–0.25 s`) cleanly, align locomotion transitions by the **supporting limb** to avoid leg pops, solve secondary springs in closed form (frame-rate independent), end visual-only gestures immediately when rules act, try the smallest readable pose change first, map actions to fallback clip lists (never snap to bind pose), and cap skinning at 4 bones per vertex.
- **Curve compression check:** Compare packed clips against source at every frame (`<= 2.5 deg` rotation error and `<= 0.5%` character height). Resampling and limiting rotation delta between keys cures up to `180 deg` compression overshoot. Check pivots, deformation, and equipment attachments in the **hardest expected pose** before building variants.

See [rigging-and-blending.md](rigging-and-blending.md) for bone hierarchy, blend trees, swing-twist separation, and event markers.

## 4. Clean-Room 2D Spine 4.2 and Frame-Sprite Parity

- Store cutout skeletons under `assets/sprites/*.spine.json` (zero Esoteric Software Spine Runtime code).
- Validate FK bone hierarchies, animated `rotate`/`translate`/`scale` timelines, 2-bone IK targets, path offsets, physics sway, and lossless clipping blocks with `/spine/evaluate` and `SpineEditorView`.
- Pair gameplay state transitions and frame-locked SFX/hitbox triggers inside `.anim-sm.json` documents.
- **2D frame-based sprite rules:** Author durations in integer 60 Hz ticks (avoid uneven `80 ms` stutter), hold enemy telegraphs `>= 28` ticks (`~467 ms`), reserve `pingpong` for symmetrical idles (never walks or reverse-played attacks), name side-view limbs **NEAR / FAR**, and crossfade via single-draw premultiplied or `4x4` Bayer-dither dissolves (drawing two `50%` alpha sprites dips combined opacity to `75%`). Use `studio-2d-sprites` for `.sprite.json` sheets and `studio-pack_atlas`.

## Verification

1. Run `studio-inspect_3d` on rigged `.glb` assets to check clip counts, bone hierarchies, skinning caps, and `rig_health` (cycles, weight normalization, rotation jumps, loop seams).
2. Run `studio-spine_eval(sample_frames: 6, onion_skin: true)` on `.spine.json` clips to inspect motion-health curves, foot slide, loop-seam delta, and onion-skin arcs.
3. Run `studio-browser_probe(filmstrip_frames: 6, onion_skin: true)` on animated rigs and inspect motion arcs, spacing, clipping, and loop-seam deltas across `1–2` self-refinement passes before handoff.
3. Scrub start, mid-pose, peak action, and loop seam frames in Studio Preview (`?kind=model3d` / `?kind=model2d`) across idle, acceleration, turns, stops, reversals, slopes, and interrupted actions.
4. Add deterministic tests for foot slide over a recorded loop, worst one-frame bone turn, and packed-vs-source clip error.
5. Report the fault layer, motion owner (controller vs root motion), worst drift/timing offset, refinement passes run, and states needing art review.

## References

- [rigging-and-blending.md](rigging-and-blending.md) — humanoid bone hierarchy, swing-twist rigging, locomotion blend trees, IK, event markers, and regression checks.
