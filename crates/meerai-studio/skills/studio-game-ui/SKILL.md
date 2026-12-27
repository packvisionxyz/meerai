# Studio Game UI & HUD Design

Design responsive, cohesive, genre-appropriate game HUDs, menus, overlays, and mobile touch controls that integrate cleanly with 3D/2D worlds.

## 1. Visual Hierarchy & World Cohesion

- **Match the world:** Mirror active lighting palette, accent hue, material finish, and typography mood instead of slapping generic dark SaaS cards over a game canvas. For HUD/menu layout references, operators can optionally enable the read-only `opengame-gui` MCP preset.
- **Uncluttered center:** Reserve the central `60%` of the viewport for gameplay sightlines. Pin persistent status (health, score, objective, minimap) tightly to outer corners with consistent safe-area padding.
- **Zero-HTML option:** When targeting `threejs_webgpu` game specs using `.screen.json`, keep runtime HUDs on MSDF Canvas UI rather than mixing DOM/CSS overlays over the canvas.

## 2. Required Game Overlay States

Wire every UI screen directly to the explicit game state machine:

- **Title screen:** Live background scene visible behind a crisp logo, short hook, primary **Play** button, and compact **Settings** toggle.
- **Active HUD:** Read-at-a-glance numeric counters (tabular numerals to prevent jitter), diegetic or bar meters, subtle objective cue, and compact pause button.
- **Pause overlay:** Resume, Restart, Audio Mute/Volume, Quality (`low`/`med`/`high`), and Controls hint.
- **Win / Lose summary:** Clear outcome banner, key run stats, best score, and instant zero-reload **Play Again** action.
- **Settings panel:** Independent Master/Music/SFX volume, quality tier, invert Y/sensitivity, and reduced motion toggle.

## 3. Text Fit, Contrast & Responsive Touch Rules

- **Strict safe areas:** Respect `env(safe-area-inset-*)` and keep interactive HUD controls inside `5%` margin on `16:9` and `9:16` screens.
- **Touch targets:** Keep every interactive button, joystick, and action pad `>= 44x44` CSS px on mobile/touch (`390x844`).
- **Text-fit discipline:** Bound button labels and counters cleanly (`white-space: nowrap` or ellipsis with tested worst-case numbers like `999,999`) so layouts never wrap or clip.
- **Readability:** Maintain WCAG AA contrast (`>= 4.5:1`) using subtle translucent plates or dark drop shadows over bright skies and VFX flashes.

## 4. Verification

1. Capture both desktop (`1280x720`) and mobile (`390x844`) states via `studio_browser_probe` across `title`, `playing`, `paused`, and `gameover`.
2. Check zero horizontal overflow, unobstructed gameplay center, and readable hit feedback.

Load `hud-and-touch-layouts.md` for genre HUD templates, touch control ergonomics, and Canvas/DOM overlay checklists.
