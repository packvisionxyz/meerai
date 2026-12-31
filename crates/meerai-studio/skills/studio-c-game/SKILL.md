# Studio C99 WebGL2 & Native

Build engine-free, minimal-dependency C99 games with GLSL ES 3.00 shaders for WebGL2 browsers (`dist/`) and native testing.

## Core Rules

1. **Separate core from platform:** Keep simulation, math, camera, and deterministic state inside `src/game.c` and `src/game.h` with zero OS or GL headers so `just test` runs anywhere.
2. **Keep hardware glue thin:** Put WebGL2/GLES3 calls inside `src/main.c` and author standalone shaders under `src/shaders/` (`*.vert`, `*.frag`).
3. **One probe contract:** Keep `EMSCRIPTEN_KEEPALIVE` exports wired to `window.__MEERAI_STUDIO__` in `web/index.html` so `studio_browser_probe` tests `dist/` deterministically.
4. **Procedural GLB assets:** Generate parametric meshes with `tools/mesh_gen.c` into `assets/models/*.glb` using pure C99 and `-lm`.
5. **Follow strict compiler flags:** Compile with `-std=c99 -O2 -Wall -Wextra -Werror` as detailed in [c99-webgl-and-glb.md](c99-webgl-and-glb.md).

## Verification

- Run `just check` (`game_test` plus syntax checks on `src/main.c` and `tools/mesh_gen.c`).
- Run `just mesh-gen` and inspect generated `.glb` assets with Studio's turntable rasterizer.
- Validate `src/shaders/*.vert` and `src/shaders/*.frag` with `studio_validate_shader`.
- Run `just web` (requires `emcc`) and probe `dist/` with `studio_browser_probe`.

## References

- [c99-webgl-and-glb.md](c99-webgl-and-glb.md) — C99 architecture, Emscripten flags, and procedural GLB layout.
