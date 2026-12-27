# Shared Contracts ({{project_name}})

Store language-neutral API and event contracts here (for example OpenAPI, Protobuf, or JSON Schema).

- `apps/` — user-facing web, desktop, or mobile apps.
- `services/` — backend APIs, workers, and ML/data services (Go, Rust, TypeScript, Python, etc.).
- `packages/` — shared libraries.

Give each child directory a `justfile` with `build`, `check`, and `test` recipes so the root `justfile` delegates automatically.
