# `three-gpu-pathtracer` Setup and Convergence Guide

## 1. Targeted Update Lifecycle

Never call `setScene(scene, camera)` every animation frame—rebuilding the BVH and material buffers destroys convergence and stalls the GPU.

- **Init once:** Call `pathTracer.setScene(scene, camera)` after loading assets and environment maps.
- **On camera drag:** Call `pathTracer.updateCamera()` (resets sample counter to `0` cheaply).
- **On material tweak:** Call `pathTracer.updateMaterials()`.
- **On light or HDRI tweak:** Call `pathTracer.updateLights()` or `pathTracer.updateEnvironment()`.
- **Per frame:** Call `pathTracer.renderSample()` until `pathTracer.samples >= targetSamples`.

## 2. WebGPU & WebGL2 Configuration

- Import `WebGPUPathTracer` from `three-gpu-pathtracer/webgpu` when targeting `three/webgpu` (`WebGPURenderer`), or `WebGLPathTracer` for WebGL2 fallback.
- Pass `GenerateMeshBVHWorker` so heavy GLTF meshes construct BVHs off the main thread.
- Use `PhysicalCamera` for true thin-lens depth of field (`fStop`, `focusDistance`, `bokehSize`).
- Use `ShapedAreaLight` for soft studio softboxes and architectural ceiling strips.
- Set `bounces = 4..6` for interiors and transmissive glass (`transmissiveBounces = 4..8`), or `2..3` for bright outdoor scenes.

## 3. Sample Convergence & Denoising Budgets

| Use Case | Bounces | Target SPP | Denoiser |
| --- | --- | --- | --- |
| Live orbit preview | `2` | `8–24` | Off (progressive) |
| Studio product look-dev | `4` | `128–256` | `OIDNDenoiser` optional |
| Glass / caustics hero shot | `6–8` | `512–1024` | Recommended |
| Animated trailer frames | `3–4` | `64–128` + denoiser | Required (temporal consistency) |

## 4. Common Pitfalls

- **Fireflies on glossy glass:** Raise `filterGlossyFactor` (`0.2–0.5`) and ensure environment maps have finite HDR maxima.
- **Black triangles:** Verify outward winding normals and avoid zero-area faces before BVH build.
- **Never freezing headless capture:** Await `samples >= target` with an explicit frame cap in `studio-browser_probe` or offline render scripts.
