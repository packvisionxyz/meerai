# World Direction Presets and QA Checklist

Starting numerical parameters for Three.js WebGPU/WebGL2 scenes (ACES Filmic tone mapping, linear workflow).

## 1. Lighting and Atmosphere Presets

| Preset | Sun Elev. | Key Color / Intensity | Fill (Hemi) | Fog Color / Density | Exposure | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| Golden Hour Coastal | `11 deg` | `#ffd1a1` / `3.2` | `#7aa4d6` / `#473626` (`0.85`) | `#d8b8a4` / `0.0085` | `1.05` | Long shadows, warm rim glints, cool shadow bounce |
| Overcast Nordic | `38 deg` | `#d8e2ee` / `1.4` | `#b8c7d6` / `#3e4640` (`1.25`) | `#bcc6d0` / `0.0110` | `0.95` | Soft contrast, wet specular stone, muted greens |
| Noon Alpine | `62 deg` | `#fff8ee` / `3.6` | `#8ab8f0` / `#555c52` (`0.95`) | `#cfe2f5` / `0.0045` | `0.90` | Crisp clarity, strong blue sky bounce in snow/rock shadows |
| Neon Rain Dusk | `4 deg` | `#6d84c9` / `0.9` | `#2f3b6b` / `#16121f` (`0.70`) | `#1f2438` / `0.0160` | `1.15` | Low roughness puddles, warm practical accents `#ff8a47` |
| Studio Turntable | `32 deg` | `#fff5eb` / `2.6` | `#d8e4ff` / `#2c303a` (`0.90`) | None (gradient dome) | `1.00` | Rim light behind hero at `160 deg` azimuth, soft shadow floor |

## 2. Common-Defect Visual QA Checklist

- **Floating props:** Check contact shadows and base bounding-box `min.y` against terrain height.
- **Plastic surfaces:** Break uniform roughness with procedural noise between `0.25` and `0.85`.
- **Flat shadows:** Lower ambient intensity and split sky (cool) vs ground (warm) hemisphere fill.
- **Black silhouettes:** Pull fog color toward the horizon sky color and lift shadow fill slightly.
- **Tiling terrain:** Blend at least two octave scales or apply triplanar/rotated detail breakup.
- **Blown highlights:** Clamp emissives to intentional bloom thresholds and verify ACES/AgX tone mapping.
- **Camera clipping:** Confirm near plane `>= 0.1` and far plane covers fog fadeout without z-fighting.
- **Unreadable hero:** Check strong figure-ground value contrast from `?cam=hero` on a grayscale thumbnail.

## 3. HDR Bloom and Actionable Readability Baseline

- **Bloom starting recipe:** Start with neutral tone mapping at exposure `1.0` and a high bloom threshold (`~0.88`), driving glow intentionally through emissive values `> 1.0` so pale art never washes out. When bloom bleeds, isolate emissive source, threshold, blur radius, and tone mapping one at a time.
- **Actionable-edge separation:** Rim-light upward actionable edges, brighten tracked features (such as enemy eyes), and give hazards a distinct surface treatment. Test legibility when the player passes behind the brightest scene region while preserving intended concealment in stealth shadows.
- **Single-variable legibility test:** Place 2–3 HUD or VFX candidates on the exact same captured event (locked pose, camera, time, seed, exposure) varying one property at a time. Check crowded simultaneous numbers, overlaps, long localized text, and motion at the smallest supported window.
- **Cheapest perceptual match:** Keep the perceptual cue that sells the effect and test the cheapest approximation at play distance, checking motion artifacts and fallback quality tiers.
- **Automated color-law tests:** Assert that reserved danger/objective hues appear only in assigned roles and that danger marks stay visible above combat effects in a busy captured frame.
