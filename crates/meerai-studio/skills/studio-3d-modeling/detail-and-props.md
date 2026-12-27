# Architectural Detail, Close-Up Prop Craft, and Material Bevels

Concrete modeling and diagnosis rules for streets, buildings, close-up props, and material-matched edges.

## 1. Mode and Epistemic Discipline

Classify the request before acting:

- **Prompt-only:** Return copy-ready instructions naming the target object, real scale, structural change, and inspection camera angles.
- **Screenshot- or video-only diagnosis:** Separate directly visible defects from unverified hypotheses. Never fabricate triangle counts, clearances, material parameters, or internal root causes from pixels alone.
- **Live repo edit:** Edit authoritative source generators, `.blend` files, or instance data—never exported `.glb` binaries overwritten on re-export. Preserve the original asset as a rollback baseline.

When no runtime environment is available, deliver executable steps and list missing checks without claiming edits or tests ran.

## 2. Architectural and Street Detail

- **Functional silhouette differentiation:** Vary bay width, eave height, ridge orientation, and setback by real building function while preserving district scale, shared materials, entrances, interaction points, and street clearance (for example: bakery oven joined to flue + corbels under jetting upper floor; fishmonger washable stone slab + drainage gutter; warehouse wide freight door + hoist beam aligned over loading hatch). Inspect both street ends in untextured flat gray. Never differentiate copies by uniform whole-building random scaling.
- **Window and door reveals:** Preserve clear opening width. Build interior jambs, head/lintel, and a thick projecting outer sill sloped outward for drainage with an underside drip edge. Recess the frame inside wall thickness and set glass behind glazing beads; attach operable sash hinges directly to wood. Inspect from a **wall-parallel oblique angle** where the near jamb occludes part of the far glass—if still flat, fix real depth, normals, and backface culling before adjusting glass reflections.
- **Roof eaves and tiles:** Build eaves-first (rafter tails, fascia board, starter edge, ridge caps matching truss pitch). Lay tiles bottom-to-top so upper rows overlap lower ones; close gable verges, corners, and chimney junctions. Preserve exposed tile thickness and staggered courses up close and use cheap normal/color breakup far away. Inspect along the eave line and backlit for sky leaks, floating rows, or paper-thin edges; never randomly rotate individual tiles.
- **Arches, gatehouses, and passages:** Size clearance from character collider and vehicle width and lock the walkable surface. Lay wedge-shaped voussoirs along the inner arch curve seated on piers with a proper crown closure. Build continuous depth across outer face, interior soffit (intrados), and rear face. Keep chips, deposits, and repairs near wall bases instead of one uniform bevel radius. Inspect obliquely from below for light leaks, then traverse both directions for collision traps, shadow jumps, and missing backfaces.
- **Cobblestones, road crown, and wheel ruts:** Size stones to stride, wheel width, and curb. Stagger individual near stones with visible side faces and subtle crowned tops over a visible compacted bedding substrate so joints never open into void. Carve two continuous shallow wheel ruts along real cart paths with a slightly crowned center draining to side gutters (never per-stone independent random height). Keep walkable collision smooth and separate from visual relief. Test from a grazing view and full walk-speed pass for bob, snagging, shimmer, and tiling.

## 3. Close-Up Hero Prop Craft

- **Woven baskets:** Replace thick stacked rings or tubes with an **even** count of flat vertical stakes (e.g., 32 for close-up hero) so alternating closed-loop weaving closes cleanly without seam gaps. Weave flat strips over-odd / under-even on row 1 and reversed on row 2. Finish the rim with a two-strand twist and bind handles back into stakes. Add subtle load deformation (no uniform sine ripples). Verify a **half-step lateral camera shift swaps front/back occlusion**; for LODs, keep rim, handle, outer silhouette, and camera-facing weave while baking distant crossings.
- **Spoked wheels and multi-point sloped grounding:** Split into hub aligned to axle, spokes seated in both hub and wooden felloe, and outer iron tire. On sloped terrain, sample the real surface independently at **both left/right lowest wheel contact patches and support legs**, then set overall vehicle height, pitch, and roll. Never stretch one wheel independently or rely only on object origin. Rotate the wheel `360 deg` on its axle to check wobble and rubbing, inspect at ground level, and report exact gap or penetration with units.
- **Coopered barrels and stranded ropes:** Build tapered vertical staves (bulged belly, wood grain along each stave's long axis), recessed heads, and thick iron hoops fitted to local cross-sections with overlap rivets (neither sinking at the belly nor floating at edges). For coiled ropes, define one continuous curve first, twist strands along the path with continuous cross-sections around bends (no twist flips), and terminate ends onto the lid or lower coil. Inspect in grazing backlight; keep coil silhouette at distance and swap fine fibers to texture.
- **Tensioned awnings:** Anchor wall brackets to posts and support legs to the ground first. Lock anchor points, let mid-span sag lightly by span width, keep tensioned edges taut, and radiate folds from tie points along real pull vectors (never apply a whole-sheet sine wave). Add hemmed edge thickness facing the player. Test UV stretch with stripes and inspect from beneath looking out and from across the street for missing backfaces, pole clipping, doorway blockage, and water runoff.
- **Natural fruit piles and shelving:** Combine a few varied fruit forms with shoulders, calyx/stem hollow, stems, and sparse leafy twigs; vary size and tint within one cultivar. Place the bottom layer first and settle upper pieces into lower gaps so gravity is supported (never grid rows). Give shelf boards end thickness and support brackets; place bruises only at contact/pressure points. Spot-check a topmost piece and confirm which lower pieces support it.

## 4. Material-Specific Bevel Ramp and Pillowing Check

Compare adjacent stone, timber, and iron side-lit in **untextured gray** at real scale:

- **Stone:** Chiseled arrises with sparse, localized chips.
- **Timber:** Lightly planed bevel running along the grain.
- **Thin iron:** Narrow, crisp bright edge catchlight.

Ramp bevel width upward from zero until play-camera catchlights appear—never apply one bevel value across different scales or materials. Scrub laterally across the face to confirm continuous highlight flow. If a flat face pillows or bulges, fix smooth normals and supporting topology rather than widening the bevel.
