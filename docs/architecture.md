# Architecture

Crate layout, dependency direction, and build surfaces for the meerai workspace.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-07 |
| **Audience** | Contributors and reviewers |
| **Scope** | Workspace crates, dependency direction, build surfaces, design boundaries |
| **Related** | [harness-spec.md](harness-spec.md) · [harness-internals.md](harness-internals.md) · [agent-vs-hub.md](agent-vs-hub.md) · [studio-mode-plan.md](studio-mode-plan.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [AGENTS.md](../AGENTS.md) |

Agent mode serves the terminal, headless CLI, and the standalone Flutter desktop app (`meerai-desktop`). These surfaces share runtime composition in `meerai-engine` and the host interface in `meerai-host`. Session history is the source of truth; clients render projections of that history.

Hub mode is served through the headless `meerai daemon` HTTP/SSE API and rendered by `meerai-desktop` (no active browser SPA; legacy web UIs and the Hub Flow Board are archived under `archive/`). `meerai-daemon` mounts the Agent and Hub APIs; `meerai-hub` owns Hub behavior, not HTTP or UI. Agent and Hub share implementation, not profiles or credentials. See [Agent vs. Hub](agent-vs-hub.md) and the [threat model](threat-model.md).

## 1. Implementation entry points

- Use the workspace `Cargo.toml` and `cargo metadata --no-deps --format-version 1` for the crate list and edges. `make crate-boundaries` checks selected direct production dependency boundaries. CI also compiles reduced-feature CLI and TUI builds and the standalone native Rust FFI bridge in `meerai-desktop/rust/`.
- `meerai-session/src/event.rs` defines the durable vocabulary. `meerai-agents/src/events.rs` exposes the live protocol. `meerai-protocol` defines HTTP/SSE DTOs; pure-Rust markdown AST, syntax highlighting, and slash-command helpers live in `meerai-client-core`. The standalone two-mode Flutter desktop app (`meerai-desktop`) connects to `meerai daemon` over HTTP/SSE and loads `meerai-desktop/rust` via `dart:ffi`. Legacy React/Wasm web packages live under `archive/` and are excluded from the Cargo workspace and CI.
- See [harness specification](harness-spec.md) for behavior, [harness internals](harness-internals.md) for implementation, [browser UI](browser-ui.md) and [TUI](tui-design.md) for interface contracts, and [ACP](acp.md) for the external harness boundary.

## 2. Planned

Defer a new provider trait until a backend needs an abstraction beyond genai. The [harness specification](harness-spec.md) owns milestones; the [browser UI](browser-ui.md) and [ACP](acp.md) documents own their follow-ups.

A third isolated profile, **Studio** (`RuntimeProfile::Studio`), is in progress (see [studio-mode-plan.md](studio-mode-plan.md)): Phase 1 kernel crates (`meerai-studio-core`, `meerai-studio`), SQLite v21, `/api/studio/*`, and the `meerai-desktop` Studio shell/template gallery are implemented, while `meerai-studio-physics`, `meerai-studio-render`, and Studio Phases 2–9 remain Planned. `scripts/check-crate-boundaries.py` enforces mutual `FORBID` edges between `meerai-hub` and `meerai-studio*` and forbids `meerai-studio*` in `meerai-tui`. Shared plumbing stays in neutral lower crates.

## 3. Design boundaries

### 3.1 Non-goals

- No multi-user or multi-tenant browser hosting, and no actor framework. Single-operator remote URL access (`ExposureMode::LocalTunnel` / `RemoteServer`) and the external Flutter desktop shell (`meerai-desktop`) follow [desktop-and-remote-access.md](desktop-and-remote-access.md) without adding GUI dependencies to the Rust Cargo workspace; see [Hub](hub.md) for its single-operator design.
- Use lexical and structural retrieval for live code, not embeddings.
- Preserve history across rewind and compaction; prefer shadowing to destructive rewrites.
- Use startup composition, hooks, and definitions rather than a dynamically hot-swappable plugin runtime.
