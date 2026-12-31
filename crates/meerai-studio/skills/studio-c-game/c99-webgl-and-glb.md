# C99 WebGL2 and Procedural GLB Reference

## Layout Rules

- `src/game.h` / `src/game.c`: pure C99 math (`Mat4`, `Vec3`), fixed-step simulation, and JSON state formatting.
- `src/game_test.c`: zero-dependency assert-based unit tests runnable with any C99 compiler.
- `src/shaders/main.vert` / `src/shaders/main.frag`: `#version 300 es` GLSL ES 3.00 shaders.
- `src/main.c`: Emscripten WebGL2 entry point with headless native fallback when `__EMSCRIPTEN__` is undefined.
- `tools/mesh_gen.c`: standalone procedural glTF 2.0 `.glb` writer (JSON chunk space-padded, BIN chunk zero-padded, 4-byte aligned).

## Emscripten Build Flags

- Use `-sUSE_WEBGL2=1 -sFULL_ES3=1` for WebGL2 context parity.
- Export `_main`, `_studio_set_camera`, `_studio_set_quality`, `_studio_step`, and `_studio_get_state_json`.
- Export `ccall` in `EXPORTED_RUNTIME_METHODS` and keep `./app.js` relative inside `dist/index.html`.

## Memory Safety Discipline

- Always pair `malloc`/`realloc` with `free` and check return values in tools and loaders.
- Clamp `dt_sec` to `[0.0, 0.1]` to keep simulation steps bounded across tab pauses.
- Bound all `snprintf` writes and prefer fixed stack buffers for small JSON telemetry payloads.
