# Archived Web UI and Board Code

This directory holds retired browser companion code kept in-repo for reference during the migration to the standalone Flutter desktop app ([docs/hub-v2-flutter-desktop-plan.md](../docs/hub-v2-flutter-desktop-plan.md)).

Everything under `archive/` is excluded from the Cargo workspace, `scripts/check-crate-boundaries.py`, and CI.

| Path | Original Location | Contents |
| :--- | :--- | :--- |
| `web-app/` | `crates/meerai-web/app/` | Agent web UI, Hub classic 6-tab UI, and Hub Flow Board (`@xyflow/react`) |
| `web-core/` | `crates/meerai-web-core/` | Wasm `cdylib` wrapper for markdown, syntax highlighting, and slash commands (pure-Rust logic extracted to `crates/meerai-client-core/`) |
| `web-bindgen/` | `tools/meerai-web-bindgen/` | `wasm-bindgen-cli-support` build helper |
| `scripts/build-web.py` | `scripts/build-web.py` | React + Wasm bundle builder |
| `hub-board/board.rs` | `crates/meerai-hub/src/board.rs` | `.meerai/board.json` canvas persistence for Hub Flow Board |
