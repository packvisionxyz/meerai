# AGENTS.md

Rust workspace for Pack Vision's terminal agent harness: twenty-one library crates plus the
`meerai` binary (`meerai-cli`), `meerai-web-bindgen`, and the dev-only `meerai-autonomy`
supervisor (excluded from `meerai-cli` releases). This file holds working rules only.

It is injected into the system prompt with a 32 KiB cap. Keep it rules-only and short. Put
implementation detail in `docs/`, not here.

## Read first

| Topic | File |
| --- | --- |
| Crate layout, configuration, loop internals, traps | [docs/harness-internals.md](docs/harness-internals.md) |
| Product behavior, milestones, backlog | [docs/harness-spec.md](docs/harness-spec.md) |
| Target architecture and migration | [docs/architecture.md](docs/architecture.md) |
| TUI behavior and keybindings | [docs/tui-design.md](docs/tui-design.md) |
| Local browser UI and parity | [docs/browser-ui.md](docs/browser-ui.md) |
| Security controls and residual risk | [docs/threat-model.md](docs/threat-model.md) |
| ACP client and trust boundary | [docs/acp.md](docs/acp.md) |
| Long-running agent hub (hub mode of the web client) | [docs/hub.md](docs/hub.md) |
| Hub autonomous skeleton & Telegram integration | [docs/hub-autonomy-skeleton.md](docs/hub-autonomy-skeleton.md) |
| Agent mode vs. Hub mode comparison & `.meerai/` rules | [docs/agent-vs-hub.md](docs/agent-vs-hub.md) |
| Autonomy supervisor (dev-only Hub self-coding harness) | [docs/autonomy.md](docs/autonomy.md) |
| MCP config, trust, and policy | [README.md](README.md#mcp-servers), [docs/threat-model.md](docs/threat-model.md) §2.10 |

## Commands

```sh
cargo fmt --all                                # rustfmt: edition 2024, max_width 100
cargo clippy --workspace --all-targets         # rust-analyzer checks with clippy
cargo test --workspace
cargo test -p meerai-macros --test derive_toolset_pass   # single integration test file
cargo test -p meerai-macros test_snapshot                # single test by name
cargo check -p meerai-cli --no-default-features          # headless-only build surface
cargo check -p meerai-tui --no-default-features          # TUI without reqwest/update
make verify                                    # fmt --check + clippy + test (alias: make ci)
```

- Verify order is `fmt -> clippy -> test`. CI runs the same gate on `ubuntu-24.04`.
- CI has no Windows runner. Windows shell and session-id paths are unit-tested only.
- The toolchain is pinned to Rust 1.100.0 (`rust-toolchain.toml`), edition 2024.
- `bump.yml` is the only writer of `[workspace.package] version`. `release.yml` runs only on a
  `main` push that changes `Cargo.toml` with the bump commit subject, and only for an unreleased
  version that matches the workspace version.
- Update macro snapshots with `cargo insta review` or `INSTA_UPDATE=always cargo test -p meerai-macros`.

## Rules

### Contracts

- `AgentEvent`, `SessionItem`, `ItemDelta`, and the `SessionEvent` vocabulary are wire contracts.
  Change them and the TUI fold, host registry/web mapper, headless NDJSON, and session replay in the same change.
- Use adjacent serde tagging (`tag = "type", content = "data"`) for enums with string-carrying
  variants. Internally tagged enums cannot hold them.
- `meerai-tui` must not depend on `meerai-tools`, `meerai-providers`, or `meerai-web`. Use
  `meerai_host::WorkspaceQuery`, `meerai-common`, and `meerai-syntax` instead.
- Provider model metadata belongs in `ProviderCatalog`, not `HarnessConfig`.
- Keep one `impl Toolset` per toolset. Macro-generated code needs `meerai_core`, `schemars`, and
  `serde_json` as direct dependencies of the consuming crate.

### Turn loop

- Extend the loop through `meerai_agents::intercept`, not by adding branches to `turn.rs`. Hooks are
  not interceptors: they await host processes outside the loop.
- Requests come from `Session::derive_messages`. `chat_history` is only a mirror.
- Keep every assistant tool call adjacent to its results. Batch post-tool notes and log them after
  the last `ToolResult` of the batch.
- Never send `None` for a stored reasoning signature.
- Do not clear tool results at log-write time. Clearing is a projection rule.
- Heal dangling tool calls only through the idempotent helper. Never call `Session::open` from a
  read path.
- Keep the cache-aware summarizer default. Do not switch to a standalone summary request without
  accounting for the prompt cache.
- Do not send a second `SubmitPrompt` while a turn runs.

### Config and security

- A project file can tighten, never grant: drop `allow`, ignore `approval_mode`, `providers`, and
  `sessions`, and clamp project budgets.
- Hooks tighten or ask, never loosen. Project hooks need explicit trust. Do not add an implicit
  trust prompt, and never let a project file trust itself.
- `plan` mode is hard read-only.
- Do not bypass the outside-workspace approval. Grant resources are literal; rule resources are
  globs.
- Shell runs in the OS sandbox. A sandbox-escape rerun needs an explicit `SandboxEscape` approval.
  Never set the hidden `unsandboxed` flag from model input, in `plan` mode, or from a project file.
- Redaction keeps no log-only copy of a secret.
- Keep the shell-safety allowlist conservative.
- Do not let a project file control session retention.
- Agent and skill definitions are read-only inputs. They supply prompt text, and an agent
  definition adds `permissions` that tighten only. `skill-load` may read files inside a skill
  directory; nothing grants tools or permissions. Discovery order is `.meerai`, then `.agents`,
  then `.claude`: never copy or import definitions.
- Never describe agent or skill definitions, hooks, an ACP backend, or an MCP server as a
  security boundary. Hooks run unsandboxed host commands; an ACP backend and an MCP server keep
  their own tools and policy.

### MCP

- `.mcp.json` is the MCP config surface for standalone Agent/TUI runs: `.mcp.json` at the project root,
  plus `$XDG_CONFIG_HOME/meerai/.mcp.json`. Hub workspaces also store workspace-managed MCP servers in
  `<workspace>/.meerai/mcp.json` (while still discovering root `.mcp.json`), auto-trust workspace MCP on
  explicit Hub workspace creation (`create_workspace`) and Workspace Settings edits (pre-existing repos
  on auto-registration stay untrusted until explicitly trusted), and store MCP OAuth 2.1, Bearer, and
  env credentials encrypted in SQLite `vault_secrets` (never inside `.mcp.json`).
- In standalone Agent/TUI runs, trust is per project and bound to the SHA-256 of the file bytes. An
  edited file drops trust and asks again. Never fall back to path-only trust, and never let a project
  file trust itself.
- The first interactive run in a project may prompt once for MCP trust. Headless runs, a piped
  stdin, and a declined prompt stay untrusted. An untrusted project file must list its servers as
  `needs trust` in the statusline, sidebar, and panel; never render it as "no servers".
- A project `.mcp.json` may tighten only: disable a server, set `read_only`, or narrow `tools.allow`.
  It never adds a server, enables a disabled one, or widens an allowlist.
- Expand `${VAR}`, `{env:VAR}`, and `${VAR|default}` at connect time only, in
  `meerai_mcp::client::spawn_plan`. A parsed `McpServerConfig` must never hold a secret.
- MCP tools are `PermissionAction::Mcp` with a `<server>/<tool>` resource and
  `EffectClass::External`. Never let a `webfetch` rule or an `External` default authorize one.
- `plan` mode registers no MCP server and starts no MCP process, and `PolicyEngine` denies every `mcp`
  call in `plan` regardless of rules. `readOnlyHint` is the server's claim; it never widens policy.
- Withhold a tool description outright when `detect_injection_signals` matches; never wrap it.
  Never let a server's annotations, schemas, or descriptions decide policy.
- Keep MCP admission budgeted: over the schema budget, expose `load_tool_schema` and one line per
  tool, and gate `contain()` on a loaded schema. Never inline a schema the model did not ask for
  once indexed, and keep the loaded cap so a turn cannot refill the prompt.
- Tool names are `mcp__<server>__<tool>`; the double-underscore prefix must not collide with a
  built-in toolset. `meerai-tui` must not depend on `meerai-mcp`.
- Share one `Arc` connection per server through `McpRegistry`. Never spawn a server per subagent.
- Workspace `.meerai/tools/*.yml` and `.meerai/telegram.yml` require SHA-256 trust before use by
  non-`full` workers or `HubTelegramBridge`. Never write Telegram bot tokens into `telegram.yml`,
  DTOs, or errors; store them encrypted in `vault_secrets` (`kind = 'telegram'`) or `token_env`.

### TUI and Web

- Always keep `meerai-tui` and `meerai-web` / `meerai-web-client` at feature parity. Every
  user-facing workflow, slash command, approval/question flow, session action, and live event
  must work in both clients via `meerai-host` and `meerai-web-protocol`, without duplicating
  business logic. Update `docs/tui-design.md` and `docs/browser-ui.md` in the same change.
- The hub is an integrated mode of `meerai web` and `meerai-web-client`. `meerai-hub` is a pure-Rust,
  UI-agnostic engine (no HTTP, no socket, no lock, no static assets). `meerai-engine` boots shared
  agent/hub runtimes and `meerai-web` mounts `/api/hub/` on the web server port with a single
  `ServeAuth` gate. The webhook ingest route (`/api/hub/hooks/{id}`) bypasses `ServeAuth` and
  authenticates only by the trigger's own secret. Never gate an external webhook on a browser session.
- `meerai tui` (multi-instance) and `meerai web` (single-instance via `web.lock`) are the two
  top-level UI commands. Do not reintroduce `meerai hub`, `meerai serve`, or TUI `/serve`.
- Agent and Hub profiles keep strictly isolated config dirs (`meerai` vs `meerai/hub`), data dirs,
  store DBs, credential vaults (`MEERAI_VAULT_PASSPHRASE` vs `MEERAI_HUB_VAULT_PASSPHRASE`), and
  session registries. `meerai auth [--hub]` and `meerai config [--hub]` target the chosen profile.
- Subagents and Hub workers support per-agent `provider` + `model` overrides for multi-LLM execution.
- The TUI has no hub surface and must keep zero `meerai-hub` dependency.
- All Hub browser views live natively in Leptos inside `meerai-web-client` (`styles/app.css` `--m-*`
  tokens). Do not reintroduce vanilla-JS UI assets inside `meerai-hub`.
- Rebuild the TUI transcript only when its fingerprint changes. Hover is an overlay, never a
  rebuild. Bump `transcript_version` at every transcript mutation.
- The turn-anchor rail projects the wrapped transcript: draw it after the transcript, and never
  rebuild for rail hover.
- Open modals block all mouse input except scroll.
- Keep new TUI dialogs narrow; use the width caps in `docs/tui-design.md`.
- Neither UI spawns tool processes: `!` commands go through `SessionOpener::run_user_shell`.
- `meerai-web-client` reducers carry no DOM types; UI side effects become explicit `UiEffect` values.
- Both clients render the same Markdown feature set in `markdown.rs`. Change the TUI and
  browser renderers together. Keep the TUI width fitting and the browser table alignment in
  sync.
- Modal text fields use `meerai_input::TextInput` and the composer editing keys. Do not add a
  `String`-backed or append-only field. `Enter` submits and `shift`/`alt`/`ctrl+enter` inserts a
  newline.
- MCP server status is a statusline counter plus a `McpServers` modal, and both clients show it. Keep the
  failed count and the error text visible: a server that failed to connect must never look connected.
- Every user-facing command and workflow gets a dedicated panel or modal in both
  `meerai-tui` and `meerai-web-client`. Do not ship a transcript-only flow in
  one client, or require a typed confirmation argument in one client and a
  panel in the other. Add the command, modal state, renderer, key handling, and
  tests in both clients in the same change. Destructive flows use the same
  explicit confirmation in both.

### Docs

- Update `README.md`, the matching `docs/` file, and `.agents/repo/profile.md` in the same change
  when behavior or a documented invariant changes.

### Commit

- One commit, one line. Squash every change set into a single commit whose message is a single line:
  no body, no bullet list, no paragraphs.
- Never add a second commit above the base, and never merge.

### File size and error handling

- 900 production lines is a target per file, not a build gate. A file above it is a review prompt.
  Do not split one coherent file into two coupled halves to reach the number. Every `mod.rs` stays a
  declaration file: no production logic, no test modules.
- `unwrap`, `expect`, and `panic!` are allowed in production code only in `meerai-tui`,
  `meerai-cli`, and `meerai-web-client`. Those three are application ends: a panic there is a crash
  with no caller to mislead. Every other crate is library surface that an external consumer can
  call, so it returns a typed error. This includes `meerai-host` and `meerai-web`, which are
  libraries even though they sit next to the applications.
- `.expect()` counts the same as `.unwrap()`. Both panic. A message helps only the reader of the
  crash, not the caller.
- Test code is exempt. An `unwrap` inside `#[cfg(test)]`, an external `*_tests` module, or a crate
  `tests/` directory is correct usage and must not be counted against the rule.

### Code style

- Default to **no comments** (including doc comments). Only add a comment when it is truly crucial:
  changing that code without knowing the invariant would break the application.
- Treat every struct you touch as a design review. Choose the narrowest correct type for each field:
  an enum over a `bool` or a stringly-typed flag, a newtype over a bare primitive when the value has
  invariants, and `Option<T>` only when absence is a real state. Group related fields, order them by
  identity, then state, then metadata, and refactor the struct instead of appending fields to its
  end. Keep serde names and order stable unless the change is intentional.

### Communication

- Respond to the user in ASD-STE100 Simplified Technical English: short sentences, one idea per
  sentence, active voice, no idioms.
- Use BLUF (Bottom Line Up Front): state the result or decision first, then the support.
- Use SBAR (Situation, Background, Assessment, Recommendation) for handovers and status updates.
- These rules do not apply to code, generated files, commit/PR messages, or when the user asks
  otherwise.
