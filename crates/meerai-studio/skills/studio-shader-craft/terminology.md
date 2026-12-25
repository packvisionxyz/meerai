# VFX and Material Terminology Atlas

Compact lookup for naming, prompting, and implementing procedural shaders and materials.

| Term | Visual Effect | Core Formula / Technique | Key Uniforms |
| --- | --- | --- | --- |
| Fresnel / Rim Light | Grazing-angle edge glow on silhouettes | `pow(1.0 - max(dot(N, V), 0.0), power)` | `rimColor`, `rimPower`, `rimStrength` |
| Noise Dissolve / Erosion | Animated burn-away with glowing edge | Discard or alpha-mask `noise < threshold`; color band `[threshold, threshold + edgeWidth]` | `dissolve`, `edgeWidth`, `edgeColor`, `noiseScale` |
| Triplanar Mapping | Seamless textures on steep cliffs without UV stretching | Blend `xy`, `xz`, `yz` projections using `pow(abs(N), sharpness)` | `tileScale`, `blendSharpness` |
| Parallax Occlusion | Fake depth on brick, cobble, or relief surfaces | Raymarch view vector in tangent space against height map | `heightScale`, `minSteps`, `maxSteps` |
| Vertex Wind Sway | Organic grass, leaf, and banner movement | Offset XZ by `sin(t * speed + worldPos.x * freq) * heightMask` | `windDir`, `windSpeed`, `windStrength` |
| Flow Map | Directional scrolling without obvious UV repeats | Dual-phase sample shifted by `fract(t)` and `fract(t + 0.5)`, triangle-blended | `flowSpeed`, `flowStrength`, `phasePeriod` |
| Cooling Lava Crust | Glowing fissures between dark basalt plates | Domain-warped Voronoi/fBM ridge mask; dark high-roughness crust vs HDR emissive cracks | `crustThreshold`, `heatColor`, `flowSpeed`, `crackGlow` |
| Frost Shatter / Ice | Crystalline internal cracks and cold rim scatter | Cellular Voronoi normal perturbation + Fresnel + cool subsurface tint | `ior`, `crackDensity`, `frostAmount`, `scatterColor` |
| Water Caustics | Shimmering refracted light nets on shallow beds | Two counter-scrolling Voronoi layers multiplied and depth-attenuated | `causticScale`, `causticSpeed`, `depthFade` |
| Shore Swash & Wet Sand | Waves surging up banks and darkening dry sand | Signed shore distance + periodic wave envelope; lower sand albedo/roughness on retreat | `swashSpeed`, `wetnessDecay`, `foamThreshold` |
| Volumetric God Rays | Light shafts through fog, canopies, or windows | Radial blur from projected sun UV or raymarched Henyey-Greenstein scattering | `scatterDensity`, `rayDecay`, `raySamples` |
| Screen-Space Outline | Crisp cel-shaded or technical silhouette lines | Sobel/Roberts cross filter over scene depth and view normals | `depthThreshold`, `normalThreshold`, `outlineWidth` |
| Chromatic Aberration | Subtle lens color fringing near frame edges | Offset R/B samples radially scaled by `dot(uv - 0.5, uv - 0.5)` | `aberrationStrength` |
| Halation | Warm film glow bleeding around bright highlights | Threshold luminance -> warm red-orange tint -> wide blur -> additive blend | `threshold`, `tint`, `blurRadius`, `intensity` |
| Domain-Warped fBM | Swirling clouds, marble, ink, and plasma | `fbm(p + k * vec2(fbm(p + a), fbm(p + b)))` | `octaves`, `lacunarity`, `gain`, `warpStrength` |
| SDF Raymarching | Infinite-detail geometric scenes and soft shadows | Sphere-trace `d = map(p)`; estimate normal via tetrahedron finite differences | `maxSteps`, `surfEps`, `maxDist` |
| Bloom Thresholding | Selective glow on emissive highlights | Soft-knee curve preserving values below threshold and fading knee smoothly | `threshold`, `softKnee`, `strength` |
| Subsurface Approx. | Warm translucency on leaves, wax, and skin | Backlight wrap `pow(clamp(dot(V, -L + N * distort), 0.0, 1.0), power)` | `thickness`, `distort`, `subsurfaceColor` |
