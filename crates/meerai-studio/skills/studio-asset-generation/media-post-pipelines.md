# Deterministic Post-Processing Pipelines for Generated Media

Step-by-step deterministic cleanup commands for outputs returned by `studio_generate_media`. Run intermediates inside `.meerai/tmp/`.

## 1. Raster Padding Detection and Recenter

Generative image models frequently insert invisible uniform margins around centered subjects. Trim transparent or uniform corner-matched margins and recenter with `uv run --with pillow`:

```sh
uv run --with pillow python -c "
from PIL import Image, ImageChops, ImageOps
img = Image.open('.meerai/tmp/raw.png').convert('RGBA')
bg = Image.new('RGBA', img.size, img.getpixel((0, 0)))
diff = ImageChops.difference(img, bg)
bbox = diff.getbbox()
print('raw:', img.size, 'bbox:', bbox)
cropped = img.crop(bbox) if bbox else img
out = ImageOps.pad(cropped, (1024, 1024), Image.Resampling.LANCZOS, color=(0, 0, 0, 0))
out.save('assets/generated/icon_centered.png')
"
```

## 2. Single-Asset Green-Screen Transparency

Image generators do not emit true alpha channels. Prompt isolated assets on a solid flat `#00FF00` background with `"clean crisp edges, zero green spill, no drop shadow"`, then key, erode the fringe, trim, and confirm `RGBA` output:

```sh
uv run --with pillow --with numpy python -c "
import numpy as np
from PIL import Image
arr = np.array(Image.open('.meerai/tmp/raw.png').convert('RGBA'), dtype=np.int16)
dist = np.linalg.norm(arr[..., :3] - np.array([0, 255, 0]), axis=-1)
alpha = np.where(dist < 90, 0, 255).astype(np.uint8)
# 1px alpha erosion to strip green fringe
padded = np.pad(alpha, 1, constant_values=0)
eroded = np.minimum.reduce([padded[1:-1,1:-1], padded[:-2,1:-1], padded[2:,1:-1], padded[1:-1,:-2], padded[1:-1,2:]])
arr[..., 3] = eroded
img = Image.fromarray(arr.astype(np.uint8), 'RGBA')
bbox = img.getbbox()
out = img.crop(bbox) if bbox else img
out.save('assets/generated/prop_cutout.png')
print('mode:', out.mode, 'size:', out.size)
"
```

Confirm output reports `mode: RGBA`. Calibrate the RGB distance threshold and erosion passes only when needed:

| Source Quality | RGB Distance Threshold | Erosion Passes |
| --- | --- | --- |
| Clean studio flat color | `60` | `1` (or none) |
| Default AI-generated raster | `90` | `1` |
| Heavy green spill / JPEG fringe | `130` | `2` |
| Last resort (inspect fine details) | `165+` | `3` |

For multi-frame character sprite sets, video-to-sprite extraction, border-ring drift repair, despill, or temporal alpha hysteresis, switch to `studio-2d-sprites`.

## 3. Raster-to-Themeable SVG Icon Pipeline

1. Generate a `1024x1024` centered pure white silhouette on pure black (`#FFFFFF` on `#000000`, bold simple shapes, zero gradients, zero drop shadows).
2. Inspect the raw PNG visually before tracing. If cluttered or thin, retry up to 2 times with simpler wording.
3. Trace to SVG with `uv run --with vtracer`:
   ```sh
   uv run --with vtracer python -c "
   import vtracer
   vtracer.convert_image_to_svg_py('.meerai/tmp/icon_raw.png', '.meerai/tmp/icon_traced.svg', colormode='binary')
   "
   ```
4. Optimize paths with `bunx svgo .meerai/tmp/icon_traced.svg -o assets/generated/icon.svg` (or a small `uv run` cleanup script). Replace hardcoded `fill="#000000"` values with `fill="currentColor"` and tighten `viewBox` to the real content bounds so icons theme cleanly in UI.

## 4. Audio, SFX, and BGM Post-Processing

- **Probe delivered audio first:** Inspect codec, sample rate, channels, and duration with `ffprobe`:
  ```sh
  ffprobe -v error -print_format json -show_format -show_streams assets/audio/ui_click.wav
  ```
- **Minimum-duration workaround:** When an SFX provider enforces a `0.5 s` minimum (for example crisp `0.2–0.3 s` UI clicks), generate `0.5 s` into `.meerai/tmp/` and trim cleanly with `ffmpeg -nostdin` and anti-click fades:
  ```sh
  ffmpeg -nostdin -y -i .meerai/tmp/click_raw.wav \
    -af "atrim=0:0.3,afade=t=in:d=0.01,afade=t=out:st=0.285:d=0.015" \
    -ar 48000 assets/audio/ui_click.wav
  ```
- **Ambience and BGM loops:** Pass loop flags (`loop` / `instrumental` / `"loopable"`) when supported. If reverb tails cross the loop point, render 3 consecutive cycles and slice the middle cycle so start and end amplitudes match.
- Trim `80–120 ms` leading silence from stock/generated impact SFX so transients land on visual contact.

## 5. Three-Stage 3D Mesh Generation Pipeline

1. **Preview:** Generate untextured base form and inspect silhouette proportions.
2. **Refine:** Run texture/PBR pass (`enable_pbr: true`) once silhouette passes.
3. **Quad Remesh:** Remesh to clean topology (`topology: "quad"`, `target_formats: ["glb"]`) sized to the asset class budget (`<= 30k` hero character, `<= 12k` hero weapon/gadget, `<= 4k` architecture/prop, `<= 1.5k` small prop).

- Set `pose_mode: "t-pose"` or `"a-pose"` for humanoid characters destined for skeletal rigging.
- Format prompts as `[Subject], [Material/Style], [Details], [Setting/Context]` under **800 characters** using 3–5 concrete material/style descriptors. Omit full scenes, camera directions, and abstract aura filler.
- Verify every exported `.glb` with `studio_inspect_3d` and `studio_capture_turntable`.
