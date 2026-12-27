# Studio Path Tracing and Look-Dev

Produce physically accurate global illumination, soft area-light shadows, caustics, and multi-bounce reflections in the browser (`three-gpu-pathtracer`) or through optional offline Blender Cycles MCP.

## 1. Choosing the Right Path Tracer

- **Instant asset look-dev (built-in, offline):** Open any `.glb`/`.obj`/`.ply` mesh in Studio Preview (`?kind=model3d`) and click **Path Trace** for a zero-dependency WebGL2 progressive Monte Carlo shader with sky dome, sun light, ground bounce, roughness/metallic sliders, and live sample accumulation.
- **Interactive web scenes (`three-gpu-pathtracer`):** Use `three-gpu-pathtracer` (MIT) + `three-mesh-bvh` (MIT) for complex Three.js scenes requiring glass, transmissive liquids, IES/area lights, HDRI importance sampling, and OIDN denoising.
- **Production offline stills and turntables:** Delegate heavy high-poly or volumetric renders to optional Blender Cycles MCP (`blender`) when connected.

## 2. Core Principles

- **Linear energy conservation:** Keep all lights, HDRIs, and textures in linear color space until the final ACES Filmic or AgX tone-mapping pass.
- **BVH acceleration off the main thread:** Build acceleration structures in a Web Worker (`GenerateMeshBVHWorker`) so the browser never freezes on hero scenes.
- **Variance and firefly control:** Clamp per-sample indirect radiance (`maxRadiance = 8..16`), enable multiple importance sampling (MIS), and reset progressive accumulation only on camera, material, or light edits.
- **Quality budgets and GPU queue:** Use `16–32 spp` for interactive previews, `128–256 spp` for look-dev approval frames, and `512–1024 spp` (with denoiser) for hero stills. On one machine, run heavy GPU path-tracing renders one at a time in a queue.

See [pathtracer-setup.md](pathtracer-setup.md) for lifecycle methods, BVH worker wiring, bounce counts, and firefly troubleshooting.

## Verification

1. Capture matched camera, light, and exposure A/B frames into `studio/renders/` comparing before/after material or lighting edits.
2. Check outward winding normals, finite HDR environment maxima, and explicit frame/sample caps in headless captures.
3. Report sample count, bounce count, denoiser state, render time, and any remaining fireflies or noise.

## References

- [pathtracer-setup.md](pathtracer-setup.md) — `WebGPUPathTracer`/`WebGLPathTracer` lifecycle, BVH worker setup, camera/light APIs, and convergence budgets.
