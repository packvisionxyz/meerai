# meerai — canonical patterns

Reference implementations a reviewer compares against. Rules and invariants live in
[`profile.md`](profile.md) §4; this file names the canonical shape and the file that owns it.

## Workspace & dependency direction

- `core -> session -> agents -> tui -> cli`; `core -> policy -> agents`; `core -> tools -> cli/engine`;
  `core -> common -> providers -> cli/engine`; `macros -> (consumers)`. The binary lives in
  `meerai-cli`.
- Shared versions and workspace metadata live in root `Cargo.toml` under `[workspace.dependencies]`
  and `[workspace.package]`, inherited with `{ workspace = true }`.
- `scripts/check-crate-boundaries.py` enforces direct dependencies: `meerai-tui` forbids
  `meerai-acp`, `meerai-hub`, `meerai-mcp`, `meerai-providers`, `meerai-tools`, `meerai-web`;
  `meerai-hub` forbids `meerai-tui`, `meerai-web`, `hyper`, `ratatui`, `crossterm`;
  `meerai-commands` has no dependencies; `meerai-web-protocol` allows only `serde` and `ts-rs`;
  `meerai-web-core` allows only `comrak`, `meerai-commands`, `serde`, `serde_json`, `wasm-bindgen`.

## Tool definitions (`meerai-core`, `meerai-macros`, `meerai-tools`)

Three canonical shapes:

1. **Struct toolset (`#[derive(Toolset)]`):** `#[toolset(name = "...", tools(...))]`; implement the
   generated module-private `<Struct>Invoke` trait in the **same module** with
   `async fn <snake_case_tool>(&self, args: &<Params>) -> Result<ToolOutput, ToolError>` (omit `args`
   for zero-arg tools). Reference: `crates/meerai-macros/tests/derive_toolset_pass.rs`.
2. **Free-function tool (`#[tool(...)]`):** attribute on an `async fn`; infers the parameter type
   from the first argument (do not declare `params`) and generates `<PascalName>Toolset`. Reference:
   `crates/meerai-macros/tests/attribute_tool_pass.rs`.
3. **Hand-written `impl Toolset` (coding tools):** `crates/meerai-tools/src/code/mod.rs` implements
   `name`, `definition`, `contain`, `effect_of`, `invoke`, and `invoke_structured` directly. Schemas
   come from `schemars::generate::SchemaSettings::draft07()` with `meta_schema = None`.

Rules: parameter structs derive `serde::{Deserialize, Serialize}` and `JsonSchema` (schemars 1.x);
consuming crates declare `meerai-core`, `schemars`, and `serde_json`; runtime names are
`"<toolset_snake>-<tool_snake>"`; macro changes update `crates/meerai-macros/src/tool/snapshots/`.

## LLM providers (`meerai-providers`)

- `genai` 0.7: `ProviderCatalog` + `RuntimeProviderState` + `build_genai_client_for` in
  `crates/meerai-providers/src/providers.rs`. One client per provider; resolvers close over the
  provider id. `RuntimeProviderState.active_provider` is a UI default only.
- Provider ids are canonicalized (`canonical_provider_id`); `MEERAI_PROVIDER` / `MEERAI_MODEL` and
  CLI flags select the active pair.
- API-key resolution: stored credential → configured `api_key` → catalog `env_vars`. `.env` is
  opt-in; never add an implicit `dotenvy::dotenv()`.

## Configuration & secrets (`meerai-common`)

- `AppSettings` loads from the SQLite `user_config` key `settings` via `load_settings_from`; fields
  are additive `Option`s. User providers live in `<config-dir>/providers.yml`.
- Project config is `<project-root>/.meerai/settings.yml`: `find_project_root` walks up from CWD to
  `.git` or `.meerai/settings.yml`, else CWD; tools and sessions stay CWD-relative.
  `load_project_settings` + `merge_project_settings` (`settings/merge.rs`) apply the tighten-only
  rules in profile §4.12.
- `context.summarizer_model` is an optional `provider:model` spec for compaction; summarizer usage
  counts toward `max_session_tokens`. Environment expansion supports `${VAR}`, `${VAR|default}`,
  and `{env:VAR}` (`settings::expand_config_secret`).
- Credentials use the AEAD `VaultSecretStore` (`vault_secrets`): per-database DEK in the OS keychain
  (macOS `/usr/bin/security`; the grant covers the tool, not meerai) or `MEERAI_VAULT_PASSPHRASE`
  (Argon2id); fails closed, no plaintext fallback. `MEERAI_DISABLE_KEYCHAIN` skips the keychain.
- Redaction is `redact_run` in `crates/meerai-agents/src/redact.rs`, after the tool run and before
  spill, log, UI, or model text. Known secret shapes become `[REDACTED:<kind>]`; the original is
  discarded; paths are not redacted. Pattern-based, not a guarantee.

## Agent & skill definitions (`meerai-common::definitions`, M12)

- `load_definitions(&project_root)` → `DefinitionCatalog { agents, skills, warnings }`. Read-only
  discovery at the project root: `.meerai` → `.agents` → `.claude`; duplicate id keeps the higher
  source and warns both paths; sorted by id; no copies, no import lock; symlinks skipped.
- Frontmatter: `name`, `description`, `model`, `steps`, `mode`, `permissions`,
  `disable-model-invocation`. `mode` is `all`/`primary`/`subagent` and filters `--agent`, pickers,
  and `subagent-run`. `permissions` apply to a subagent after parent rules and drop `allow` with a
  warning; `tools`/`allowed-tools` warn and are not applied; invalid frontmatter warns and skips.
- Skill index: `compose_definition_prompt` appends `## Skills` (`<id>: <description>`) for skills
  with a description and no `disable-model-invocation`, capped at 8 KiB and screened. `skill-load`
  (`crates/meerai-agents/src/skill_tool.rs`) returns `SKILL.md` or one listed supporting file
  (16 KiB cap), rejecting separators and symlinks.
- Startup: `--agent` takes one id (repeating is an error); `--skill` is repeatable. Model precedence
  is `--model` → `MEERAI_MODEL` → agent `model` → settings/provider default; a `:` model is ignored.
- TUI: `/agent`/`/skill` send `AgentCommand::ApplyAgent`/`ApplySkill`; `@` opens Mentions (agents,
  skills, files; Tab accepts, Enter accepts without submitting, Esc dismisses); accepted mentions
  render as `<id>` chips and are stripped from the submitted prompt. `/agents`/`/skills` open the
  panels; there is no definition editor.
- Definitions are untrusted prompt text: no tool execution, permission mapping, scripts, sandbox,
  or MCP.

## Session log (`meerai-session`)

- Append-only in SQLite (`session_events`, `seq` ordered); committed events are never rewritten.
  `Session::append` writes one event in a transaction and updates metadata on `TurnEnded`.
- `derive_messages` is the pure projection: skips shadowed ranges, keeps only the current turn's
  `RuntimeContext` when `strip_ephemera` is on.
- Session dirs `0700`, files `0600` on Unix. Metadata lives in the `sessions` row.
- `list_sessions`/`latest_session`/`delete_session` back `sessions` and `--continue`, ordered by
  `updated_at_ms`. `select_prunable` sorts newest first, skips `--keep N` (default 0), deletes
  sessions older than `--days N` (default 30), and prints `removed N sessions`.
- `auto_prune_sessions` is the opt-in startup path (`sessions.auto_prune_days` + `keep`), excludes
  the active session, warns instead of aborting, and never reads a project `sessions` block.
- TUI resume is `transcript_from_events`; `session_usage_from_events` and `set_harness` seed token
  counters from the last `UsageUpdated`; a fork zeroes inherited usage. Compaction is bracketed by
  `CompactionStarted`/`CompactionEnded`; recovery closes open turns and compactions on open.

## Agent loop & prompt (`meerai-agents`)

- `MultiTurnAgent` + `AgentHarness`; requests come from `session.derive_messages`, not
  `chat_history`. Emit `AgentEvent` only; no `println!`/`eprintln!` in library crates.
- Provider retries: 3 attempts, 250/500 ms backoff plus up to 50% jitter, transient errors only
  (HTTP 408/409/425/429 and 5xx; blocklist fallback). Context overflow triggers one compaction retry.
- Tool retries: fixed 250 ms sleep, `max_retries` (default 3). Read-only calls run concurrently via
  `join_all`; mutating calls run one at a time. `ToolOutput::Stop` halts the batch and marks later
  calls `Cancelled`. `max_turn_secs` defaults to 1800 (`0` disables).
- Approvals: `Ask` emits `ApprovalRequested` and resumes on `AgentCommand::Approve`.
  `AcceptForSession` records a Session grant; `scope: Some(Turn)` comes from the TUI `t` key.
- Session title: first non-empty line, whitespace collapsed, 80 chars, only when the session has no
  title and no earlier `InputSource::User` message.
- Compaction uses `harness.config.summarizer_model` when set, else the session model; summary usage
  counts toward the session token cap.
- Headless non-`--json` prints `tokens: prompt=… completion=… total=…` on stderr from the last
  cumulative `UsageUpdated`; the TUI statusline adds `session ↑… ↓… Σ…`. `est_cost_usd` comes from
  `TokenPricing` when the model has input and output prices.
- Prompt composition: `BASE_SYSTEM_PROMPT` + `Workspace root:` + optional `--system` + root
  `AGENTS.md` + `.meerai/instructions.md` (32 KiB/file, 64 KiB block); scoped `AGENTS.md` injected
  once per turn when a tool touches its directory (16 KiB, max 8 files). All model-facing prompt
  text lives in `crates/meerai-core/src/prompt.rs`; the lint test fails on prompt prose elsewhere, a
  base prompt over 900 bytes, or a tool description over 160 bytes.

## Coding & retrieval toolsets & modal TUI

- `meerai-tools`: `CodeTools` (`code-*`), `RepoMapToolset` (`retrieval-repo_map`), `LspToolset`
  (`lsp-*`), `SearchAsCodeToolset` (`sac-run_script`, `python3 -I` / `node -e`, env scrub,
  `EffectClass::Execute`), `WebTools` (`web-fetch`, `web-search`).
- `shell` runs `sh -c` (Unix) or `cmd /C` (Windows) through `tokio::process`: pinned workspace cwd,
  120 s default timeout, 32 KiB capped output, no streaming, provider secrets removed from env.
- Path guards: `resolve_for_read`/`resolve_for_write`; writes confined to the workspace plus
  writable roots, reads to the workspace plus readable roots (including the session dir).
- `meerai-tui` renders via `ratatui` + `crossterm`, decoupled from providers/tools through
  `AgentEvent`/`AgentCommand` channels; use `tokio::select!` in the UI loop.
- TUI surface: `NOR`/`INS` modes, tabs, `/` commands (`completion.rs`), `/sessions` picker,
  `@` Mentions, approval overlay (`y`/Enter, `t`, `a`, `n`, `r`, Esc), sidebar, diff/search modals,
  replay on resume, `ctrl+b` sidebar, `ctrl+t` thinking, `ctrl+c` cancel-then-quit, `TextInput` in
  `crates/meerai-tui/src/input.rs` for modal text fields.

## Security posture (M11)

- **Landed:** path guards and sensitive-file blocks (`is_sensitive_path`,
  `PolicyEngine::default_sensitive_rules`), `plan` hard read-only, approval gates with headless
  fail-fast, provider-secret env scrub, best-effort `redact_run`/`redact_text`, heuristic injection
  screening (`screen_run`/`screen_untrusted_text`), session permissions, opt-in retention, token
  budgets, `ExecutionWorld` (`SeatbeltWorld`/`BubblewrapWorld`, `HostWorld` fallback), AEAD vault,
  `deny.toml` + `cargo-deny` CI audit, conditional release signing, `docs/threat-model.md`.
- **M12 definitions are prompt text:** they grant no tool, permission, script, MCP, or sandbox
  capability; `tools`/`allowed-tools` are warning-only and `permissions` only tighten. Do not
  describe discovery as a security control.
- **Residual limits (`docs/threat-model.md`):** Windows uses `HostWorld` and lacks Unix file modes;
  the sandbox allows host-wide reads outside the workspace; `LspToolset` is not wrapped in
  `ExecutionWorld`; redaction and screening are regex best-effort; archives stay unsigned without
  signing secrets. Source of truth: `docs/harness-spec.md` §9.6.

## Common review rejections

- Actor frameworks, web/desktop GUIs, or unrelated bot integrations.
- Missing `meerai-core`, `schemars`, or `serde_json` direct dependency in a crate using tool macros.
- `<Struct>Invoke` in a different module from `#[derive(Toolset)]`.
- `schemars` 0.8 APIs/attributes instead of schemars 1.x `#[derive(schemars::JsonSchema)]`.
- `println!`/`eprintln!` in `meerai-agents` or `meerai-tools` (corrupts TUI raw mode).
- `std::thread::sleep` or blocking `std::fs` in hot async paths.
- Panicking on missing user config, missing env vars, or malformed tool arguments
  (`ToolError::WrongArguments`).
- Macro codegen changes without updated `insta` snapshots.
- Describing `plan`/`auto` as advisory, treating grant resources as globs, or removing the TUI `t`
  turn-grant key.
- Implicit `.env`, bypassing sensitive-file blocks, or claiming `HostWorld`/Windows is sandboxed.
- Claiming screening/redaction are guarantees, `LspToolset` runs in `ExecutionWorld`, or archives
  are signed without signing secrets.
- Resolving the workspace to the project root: `find_project_root` locates policy only.
- Letting a project `sessions` block affect retention, or pruning the active session.
- Keeping project `allow` rules or letting `active_provider`/`active_model`/`providers`/
  `approval_mode` leak from a project file.
- Retaining the original secret in a log-only file, redacting paths, or claiming redaction is a
  guarantee.
- Retitling a session that already has a user message, or dropping the resume seed for token
  counters.
- Adding a definition directory without updating the precedence chain, copying/importing
  definitions, or writing an import lock.
- Applying definition `tools`/`allowed-tools`, treating `steps` as a primary-agent budget, letting
  definition `permissions` carry `allow`, or switching provider from an agent `model` with `:`.
