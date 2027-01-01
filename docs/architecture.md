# Architecture

Crate layout, dependency direction, and build surfaces for the meerai workspace.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-07 |
| **Audience** | Contributors and reviewers |
| **Scope** | Workspace crates, dependency direction, build surfaces, design boundaries |
| **Related** | [harness-spec.md](harness-spec.md) · [harness-internals.md](harness-internals.md) · [hub.md](hub.md) · [studio.md](studio.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [AGENTS.md](../AGENTS.md) |

Agent, Hub, and Studio run as three isolated profiles (`RuntimeProfile::{Agent, Hub, Studio}`). They share implementation, not stores, credentials, or cross-domain imports. Session history is the source of truth; clients render projections.

- **Agent:** terminal (`meerai-tui`), headless CLI, and Flutter desktop (`meerai-desktop`), composed through `meerai-engine` and `meerai-host`.
- **Hub:** headless `meerai daemon` HTTP/SSE API rendered by `meerai-desktop`. `meerai-daemon` mounts Agent and Hub APIs; `meerai-hub` owns Hub behavior (no HTTP/UI). Legacy web UIs are archived under `archive/`.
- **Studio:** `meerai-studio-core`, `meerai-studio-physics`, `meerai-studio-render`, `meerai-studio`, SQLite v22, `/api/studio/*`, and the `meerai-desktop` Studio v2 Split Chat-and-Stage UI ([studio.md](studio.md)).

## 1. Boundaries and entry points

- **Dependency direction & checks:** source of truth is workspace `Cargo.toml` and `cargo metadata --no-deps --format-version 1`. `make crate-boundaries` (`scripts/check-crate-boundaries.py`) enforces direct production boundaries, including mutual `FORBID` between `meerai-hub` and `meerai-studio*` and forbidding `meerai-studio*` in `meerai-tui`. Shared plumbing (`checkpoints`, `worktree`, `diff`) stays in neutral lower crates (`meerai-host`).
- **Core contracts:** `meerai-session/src/event.rs` (durable events), `meerai-agents/src/events.rs` (live protocol), `meerai-protocol` (HTTP/SSE DTOs), `meerai-client-core` (pure-Rust markdown AST, syntax highlighting, slash commands).
- **Desktop & FFI:** `meerai-desktop` (outside Cargo workspace) talks to `meerai daemon` over HTTP/SSE and loads `meerai-desktop/rust` via `dart:ffi`. `archive/` is excluded from the workspace and CI. CI also compiles reduced-feature CLI/TUI builds.

## 2. Non-goals and deferred work

- **Defer** a new provider trait until a backend needs an abstraction beyond `genai`. Milestones live in [harness-spec.md](harness-spec.md).
- **No** multi-user/multi-tenant hosting, actor framework, or GUI deps in the Rust workspace. Single-operator remote URL access follows [desktop-and-remote-access.md](desktop-and-remote-access.md).
- **No** embeddings for live code retrieval (use lexical/structural retrieval).
- **No** destructive history rewrites across rewind/compaction (prefer shadowing).
- **No** dynamically hot-swappable plugin runtime (use startup composition, hooks, and definitions).
