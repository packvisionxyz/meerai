# Harness Internals

Implementation reference for the meerai workspace: crate layout, macro
conventions, configuration mechanics, loop internals, and the traps that
break the application when changed.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-07 |
| **Audience** | Contributors and coding agents changing the harness |
| **Scope** | All crates; implementation-level invariants (not user-facing behavior) |
| **Related** | [AGENTS.md](../AGENTS.md) (working rules) · [harness-spec.md](harness-spec.md) (behavior, milestones) · [architecture.md](architecture.md) (layout) · [tui-design.md](tui-design.md) · [acp.md](acp.md) · [threat-model.md](threat-model.md) |

This file is not injected into the model prompt.

## 1. Overview

Rust workspace for Pack Vision's terminal agent harness. `cargo metadata
--no-deps` is the crate list; the `meerai` binary is built by `meerai-cli`.
Milestones M1–M13 and M15 are implemented: session log, item protocol,
coding and retrieval tools, policy engine, context engine, prompt
composition, subagent runtime, CLI forking, project-root config discovery,
TUI replay, configurable retention, redaction, OS sandbox, injection
screening, keychain storage, CI audit, conditional signing, definitions
discovery, checkpoints/rewind v1, hooks v1 with an explicit trust gate, the
`agy`/`claude`/`codex` ACP client, and OpenAI plan usage. M14 and the
remaining backlog are tracked in [harness-spec.md](harness-spec.md) §4.1.

## 2. Implemented

### 2.1 Crate layout

Dependency spine: `core -> macros`, `core -> session -> agents -> cli`,
`core -> policy -> agents/common/tui`, `core -> tools -> cli`,
`common -> skills -> agents/cli`, `agents -> acp -> cli`,
`input -> tui`, `host -> engine -> cli`, `hub -> web -> cli`, and
`web-protocol -> web-core -> web`. `make crate-boundaries` checks the
selected direct production edges. The diagram and build surfaces are in
[architecture.md](architecture.md).

- `meerai-core` — `Toolset` trait (`effect_of`, `effect_of_call`,
  `permission_spec`, `should_spill_output`, `grant_path_root`,
  `invoke_structured`), `ToolOutput::{Text,Fail,Stop}`, `ToolError`,
  `EffectClass`, `PermissionAction`, `ApprovalPreview`, `GrantScope`,
  `ToolObservation`, `ToolRun`, `FileDiff`, lenient argument helpers,
  shared `text`/`env`/`fs_perms` helpers; re-exports `genai`,
  `async_trait`, `schemars::JsonSchema`. `doctest = false`.
- `meerai-input` — dependency-free `TextInput` model shared by the TUI and
  the browser client: cursor, selection, word and line motion, multiline
  insertion, visual wrapping, and row/column mapping.
- `meerai-macros` — `#[tool]` and `#[derive(Toolset)]` (darling + syn +
  quote; test-only deps are dev-dependencies).
- `meerai-session` — append-only `SessionEvent` log in SQLite
  (`session_events`, FTS5 `session_events_fts`), crash recovery, idempotent healing,
  `derive_messages`, replay, fork/rewind (`latest_closed_turn`,
  `fork_latest`, `create_child`), a memory-only fork for `/btw`
  (`memory_fork`), SQLite snapshot store
  (`session_snapshots`), SQLite blob store (`session_blobs`), spill,
  compaction primitives, listing/deletion/pruning.
- `meerai-policy` — `PolicyEngine`: ordered action/resource/effect rules
  (globset, last match wins over default → user → agent), `ApprovalMode`,
  literal grants, YAML parsing.
- `meerai-tools` — `code` (`CodeTools`, seven `code-*` tools, path guards,
  unified diffs, `ToolRun` observations, secret env scrub, shared
  `workspace_search`), `repo_map` (`retrieval-repo_map`, tree-sitter +
  PageRank, `#[derive(Toolset)]`), `lsp` (`lsp-*` stdio JSON-RPC),
  `search_as_code` (`sac-run_script`), `web` (`web-fetch`, `web-search`;
  private-address guard, redirect-hop checks, HTML-to-text), `world`
  (`ExecutionWorld`).
- `meerai-store` — embedded SQLite (`meerai.db`): WAL, FTS5, schema v2,
  typed repositories (`ConfigRepo`, `MemoryRepo`, `PackRepo`, `RoutesRepo`,
  `UsageRepo`), and private-file permissions.
- `meerai-common` — SQLite-backed `AppSettings`, `find_project_root`,
  `load_project_settings`/`merge_project_settings`, `definitions`
  (`load_definitions`, `AgentDefinition`, `SkillDefinition`,
  `DefinitionSource`, shadow diagnostics), `packs`
  (`meerai-pack.yml`, install/pin/trust state), `hooks` (`HookEvent`,
  `HookEntry`, `load_hooks`), `ProviderCatalog` + bundled `providers.yml`
  and generated `models.yml` model table, per-model metadata (`models:`
  entries: `context_window`, `max_output_tokens`, `input_cost_per_mtok`,
  `output_cost_per_mtok`, `effort_levels`; `model_info`),
  `RuntimeProviderState`, `KeyStatus`, `SecretStore` contract,
  `MemorySecretStore`, auth listing.
- `meerai-providers` — genai client factory plus the AEAD `VaultSecretStore`
  (OS keychain DEK or `MEERAI_VAULT_PASSPHRASE` Argon2id fallback); re-exports
  the client surface. `build_genai_client_for(provider_id)` closes its auth and
  endpoint resolvers over one provider, so a request cannot borrow another
  provider's key. `meerai-cli`'s `ProviderStreamer` keeps one client per
  provider and picks it from the provider id that `ChatStreamer::stream_chat`
  now carries. `RuntimeProviderState.active_provider` is a UI default only: it
  is never read to authenticate a turn.
- `meerai-agents` — `MultiTurnAgent`, `AgentHarness`/`HarnessConfig`
  (including `TokenPricing`), `AgentEvent`/`AgentCommand`, `intercept`
  (`Interceptor`, `StepPlan`, `ToolPlan`, `ToolContext`, `ToolOutcome`,
  `StepAction`, `TurnStopAction`, async `before_tool`), hook engine
  (`HookEngine`, `HookContext`, `HookReport`), `question-ask`,
  `prompt::{BASE_SYSTEM_PROMPT, compose_system_prompt}`, `spawn_worker`,
  `subagent` runtime, delegated `acp-run` (`acp_subagent`), `redact`,
  `screen`, `shell_safety`.
- `meerai-skills` — built-in `goal` and `orchestrate` skill bodies
  (`skills/`), `builtin` catalog merge, `skill-load` (`SkillToolset`), the
  shared four-phase loop engine (`LoopHandle`, `LoopInterceptor` policy,
  `LoopState`, render and continuation prompts), and `loop-*`
  (`loop-plan`/`loop-act`/`loop-observe`/`loop-adjust`/`loop-status`).
- `meerai-syntax` — tree-sitter highlighting for twenty languages plus
  a lexical fallback; `highlight_block` returns per-line `Token`s; no UI
  dependency.
- `meerai-tui` — modal TUI split into `ui/` panels and `app/` modules;
  `workspace::WorkspaceQuery` seam (no `meerai-tools`/`meerai-providers`
  dependency). Behavior and invariants: [tui-design.md](tui-design.md).
- `meerai-acp` — `AGY`/`CLAUDE`/`CODEX` presets, `connect`/`connect_with`,
  `AcpHandshake`, typed `AcpEvent`, `AcpWorker`, permission replies, cancel,
  `session/load`, stderr tail. Only `meerai-cli` depends on it.
- `meerai-mcp` — MCP client on `rmcp` 3.12 (`client` +
  `transport-child-process` + `transport-streamable-http-client-reqwest`,
  `default-features = false` so `server`, `macros`, `chrono`, and `auth` stay
  out). `config` parses `.mcp.json` (OpenCode shape: `type` `local`/`remote`,
  `command` string or array, `cwd`, `environment`), `merge` applies
  tighten-only project rules, `client` connects and calls a tool,
  `toolset` is `McpToolset` behind the `ToolCaller` seam, `budget` decides full
  versus indexed admission and renders the one-line index, `registry` caches one
  `Arc` connection per server with one attempt at a time and `retire()`/`is_retired()` for revocation, `setup` builds the `/mcp` report, and `stderr` keeps a bounded tail of a stdio child's
  stderr. Env expansion is deferred to `client::spawn_plan`, so a secret never enters the
  parsed config. Only `meerai-cli` depends on it; `meerai-tui` must not.
- `meerai-commands` — the slash-command table shared by the TUI and the
  browser client, with per-entry `clients` and `takes_arg` metadata.
- `meerai-engine` — runtime composition: shared `SessionHost`, `EngineAcpSpawner`,
  and the isolated `RuntimeProfile::{Agent, Hub}` runtimes.
- `meerai-host` — `SessionOpener`, `OpenedSession`, `WorkspaceQuery`,
  `SessionRegistry`, diff review, theme resolution, and workspace search.
- `meerai-hub` — Hub engine (`HubEngine`, `HubRunner`, scheduler, dispatcher,
  `hub-*` toolset). No socket, no lock, no static assets.
- `meerai-daemon` — `hyper` HTTP/SSE server, `ServeAuth`, `daemon.lock`, and the
  embedded browser bundle.
- `meerai-protocol` — serde-only browser DTOs; builds for
  `wasm32-unknown-unknown`.
- `meerai-daemon-core` — `wasm-bindgen` helpers for Markdown, syntax tokens, and
  command completion.
- `meerai-daemon-bindgen` — build helper that runs `wasm-bindgen-cli-support`.
- `meerai-cli` — `meerai` binary: flags, headless runner,
  `auth`/`sessions`/`hooks`/`acp doctor` subcommands, TUI launcher, host
  wiring.

### 2.2 Tool macro conventions

- `#[derive(Toolset)]` on a struct requires a hand-written
  `impl <Struct>Invoke for <Struct>` with
  `async fn <snake_case_tool>(&self, args: &<Params>) -> Result<ToolOutput, ToolError>`
  per declared tool. The generated `Invoke` trait is private to the
  expansion site: impl it in the same module. The trait is named from the
  toolset name, not the struct (`RepoMapToolset` → `RetrievalInvoke`).
- `CodeTools` does **not** use the derive; it hand-writes `impl Toolset`
  (`definition`, `contain`, `effect_of`, `invoke`, `invoke_structured`).
- Generated code references `meerai_core`, `schemars`, and `serde_json`
  by absolute path: consuming crates need all three as direct
  dependencies.
- Runtime names are `"<toolset_snake>-<tool_snake>"`. A free
  `#[tool(name = "Get Weather")] async fn get_weather` generates
  `GetWeatherToolset` (runtime `get_weather-get_weather`); params are
  inferred from the fn's first argument type.
- Params derive `JsonSchema` from schemars 1.x (workspace `schemars = "1"`,
  locked 1.2.3), not 0.8; there is no schema derive in `meerai-macros`.
  Tool schemas use `SchemaSettings::draft07()` with a `None` meta-schema.
- Expansion is snapshot-tested with insta
  (`meerai-macros/src/tool/snapshots/`, prettyplease). Update with
  `cargo insta review` or `INSTA_UPDATE=always cargo test -p meerai-macros`.

### 2.3 Configuration and environment

- Runtime config: `settings.yml` + `providers.yml` in
  `$XDG_CONFIG_HOME/meerai` (default `~/.config/meerai`). `providers.yml`
  accepts a `models:` list; the resolved `context_window` replaces the
  default only when `context.context_window_tokens` is unset, pricing
  fills `est_cost_usd` only when both per-million prices exist, and
  `effort_levels` gates the reasoning tier. The shipped model table lives in
  `meerai-common/models.yml`, generated by `scripts/sync-models.py` from
  models.dev; do not hand-edit it.
- Live local/custom model probing (`meerai-providers/src/probe.rs`): built-in
  `llama-cpp` and custom OpenAI-compatible providers (`adapter: openai` with a
  `base_url`) probe `GET <base_url>/models` and `GET <server_root>/props`.
  Runtime `default_generation_settings.n_ctx` overrides `meta.n_ctx_train` when
  present, while `modalities.vision`, `chat_template_caps.supports_tool_calls` /
  `supports_tools`, and `chat_template_caps.reasoning_effort_levels` (or
  `supports_reasoning_effort`) populate `ModelInfo`. In `llama-server` router
  mode, `/props?model=<id>` is queried only for `loaded` models during browsing
  (and on demand when selecting a model) so unloaded models are not forced into
  memory. Explicit user `context_window_tokens` overrides in `settings.yml`
  always take precedence over probed values.
- `llama-server` presets live in `<config_dir>/llama-cpp/models.ini` (isolated
  per Agent/Hub profile; never read from repository `.meerai/`). Multiple
  `[model-id]` sections are supported alongside `[*]` defaults;
  `effective_preset` applies `[*]` defaults when projecting catalog entries,
  and sections are synced directly into the `llama-cpp` provider catalog
  whenever providers are listed, probed, or `models.ini` is saved. Users can
  edit the INI, upsert or remove model sections
  (`POST /api/providers/llama-cpp/config/model/remove`,
  `POST /api/hub/providers/llama-cpp/config/model/remove`), pick a model
  directly from configured presets, and explicitly start/stop a loopback-only
  managed `llama-server --models-preset` process through both TUI and desktop
  clients (`meerai-common/src/llama_cpp.rs`,
  `meerai-providers/src/llama_server.rs`). Selecting a `llama-cpp` model
  marks only that preset `load-on-startup = true`; other explicit
  `load-on-startup = true` values in model sections are removed, while
  `[*]` defaults and explicit `false` values are preserved. The same
  normalization applies to preset upserts and raw `models.ini` saves.
  Install the managed server binary on macOS arm64 with
  `scripts/install-llama.sh [tag]` (defaults to the latest release tag). `llama-cpp` and custom providers do
  not record `recent_models` history. Status responses expose the resolved
  model cache directory (`override`, `LLAMA_CACHE`, `HF_HUB_CACHE`, `HF_HOME`,
  or default) and recent managed process logs (startup banner, cache path,
  stdout, and stderr). Users can store a profile-isolated `LLAMA_CACHE` override
  in `providers.llama-cpp.cache_dir` (injected into managed `llama-server` on
  start and ignored from project `.meerai/settings.yml`), open the cache folder,
  and remove cached model/lock artifacts with explicit confirmation. Cache
  cleanup excludes `local-models/` so standalone Hugging Face downloads are
  preserved.
  Ollama probing (`probe_ollama_server`) queries `/v1/models` with an
  `/api/tags` fallback without requiring `/props`.
  The bundled `mlx` provider targets `http://127.0.0.1:8080/v1/` with no API
  key and manages a loopback-only `mlx_lm.server` process
  (`crates/meerai-common/src/mlx.rs`,
  `crates/meerai-providers/src/mlx_server.rs`) exposed under
  `/api/providers/mlx/server*`, `/api/hub/providers/mlx/server*`, and
  `/api/studio/providers/mlx/server*`. When `mlx_lm.server` is missing, both
  clients suggest `uv tool install mlx-lm`; when `hf` / `huggingface-cli` is
  missing, both clients suggest `uv tool install "huggingface_hub[cli]"`.
  Standalone Hugging Face downloads and library discovery
  (`meerai-common/src/hf.rs`, `meerai-providers/src/hf_download.rs`) are
  decoupled from `llama-cpp` and exposed under `/api/hf/*` and `/api/hub/hf/*`
  (legacy `/api/.../providers/llama-cpp/hf-download*` routes remain as aliases).
  Library discovery also detects MLX `safetensors` directories (`config.json`
  plus `*.safetensors`; Hub cache entries require `mlx` in the repo ID or
  `"quantization"` in `config.json`) alongside GGUF models.
  Downloads invoke the local `hf` CLI (falling back to `huggingface-cli`) with
  validated repo ID, optional `--revision`, and `--include` glob patterns into
  `<download_root>/local-models/<owner>--<repo>`. Download root resolution
  prefers an explicit request target directory, then the user profile's
  `hf.download_dir` override (ignored from project `.meerai/settings.yml`), then
  `HF_HOME`, `HF_HUB_CACHE`, `LLAMA_CACHE`, and the default cache directory.
  After exit `0`, meerai writes `.meerai-hf.json` metadata and discovers local
  GGUF models (`local-models/` plus Hugging Face hub cache snapshots) without
  mutating `models.ini`. `llama-cpp`, Ollama (`hf.co/<owner>/<repo>:<quant>`),
  and custom providers can discover and consume models from the shared library.
  Downloads run in the background with `HF_HUB_DISABLE_PROGRESS_BARS=0` and live
  carriage-return progress streaming. On Unix, `hf` runs with a PTY attached
  (falling back to pipes on non-Unix platforms or PTY allocation failure) so
  nested `tqdm` and `hf_xet` per-file byte progress bars stay active. Status
  responses expose parsed `progress` (`percent`, `transferred`, `total`,
  `speed`, `eta`, `current_file`, `summary_line`) and `discovered_models`, and
  fall back to live target-directory byte and rate sampling while running when
  CLI logs do not yet include byte-level progress.
- `ContextSettings` fields (all `Option`; defaults live in
  `HarnessConfig`): `context_window_tokens` (128 000),
  `high_watermark_pct` (75), `spill_max_inline_tokens` (12 500),
  `verbatim_window_turns` (4), `reasoning_pruning` (true),
  `prompt_caching` (true), `rollback_on_verify_failure` (false),
  `recovery_model`, `max_steps_per_turn` (unlimited; `0`), `no_progress_fail_steps` (12),
  `tool_timeout_ms`
  (120 000), `max_session_tokens` (unset), `max_turn_secs` (1800),
  `summarizer_model`, `post_edit_diagnostics` (false), `temperature`
  (0.0..=2.0; `Temperature::effective` drops out-of-range values, so the
  provider default applies and the composer shows `temp default`). The
  composer displays the effective **merged** (user + project) value.
- Project config: `<project-root>/.meerai/settings.yml`;
  `find_project_root` walks up to `.git` (directory or file) or
  `.meerai/settings.yml`, else the CWD. Merge is tighten-only:
  permissions `ask` → user → `deny` (`allow` dropped with a warning);
  `context` field by field with budget clamps; `sandbox` tighten-only (including
  `sandbox.network`, where a project file cannot enable or widen user network
  settings and overlapping `allowlist` regex groups are intersected);
  `theme` field by field. `active_provider`, `active_model`, `providers`,
  `approval_mode`, `sessions`, and `hooks` blocks are ignored with
  warnings. A malformed file warns and is ignored.
- `sessions.auto_prune_days`/`keep` (user only) opt into startup pruning;
  the active session is always spared; output is
  `Pruned N sessions (older than N days)`. Startup also deletes empty
  sessions (no user message, no title, no parent) that are older than six
  hours and not open, via `prune_empty_sessions` (`Removed N empty
  sessions`). A plain TUI start opens one empty session tab, restores the
  saved tabs in the background, and reuses the remembered empty session.
  Manual retention: `sessions prune` (30 days, keep 0 defaults).
- Definitions: read-only discovery at the project root, `.meerai` before
  `.agents` before `.claude`, duplicate ids keep `.meerai` (warning names both
  paths), sorted by id, symlinks skipped. Frontmatter
  `name/description/model/steps/mode/permissions/disable-model-invocation`;
  `mode` parses to `AgentMode` and filters `--agent`/pickers/`subagent-run`;
  `permissions` become agent rules on a child policy and drop `allow` with a
  warning; `tools`/`allowed-tools` warn and are ignored; invalid frontmatter
  warns and skips; missing frontmatter uses the file/directory name. Skills
  advertise one prompt line each (`id: description`, 8 KiB cap,
  screened); `skill-load` reads `SKILL.md` or one supporting file inside the
  skill directory, 16 KiB cap. Two skills are built in (`Builtin` source):
  `goal` and `orchestrate`, merged by `meerai-skills::builtin` after user, pack,
  and project skills. A user, pack, or project skill with either id shadows the
  built-in. Both presets use the `loop-plan`/`loop-act`/`loop-observe`/
  `loop-adjust`/`loop-status` tools. Explicit `--skill` bodies keep the 16 KiB /
  32 KiB caps. `--agent` takes one id (repeat is a parse error); `--skill` is
  repeatable; unknown ids fail with the available list. Model precedence:
  `--model` → `MEERAI_MODEL` → agent `model` → settings/provider default;
  a `:` model is ignored with a warning; `steps` is note-only for a primary
  agent, and `mode` filters selection.
- Hooks: user `<config-dir>/hooks.json`; project
  `<project-root>/.meerai/hooks.json` only with
  `MEERAI_TRUST_PROJECT_HOOKS=1|true|yes`, user `hooks.trust_project: true`,
  or a canonical path in `hooks.trusted_projects`
  (`meerai hooks trust|untrust|status`; TUI prompts once on a terminal,
  default no). Entries:
  `{ event, matcher, if, command, baseline_file, timeout_ms, fail_closed }`.
  13 events (see [threat-model.md](threat-model.md) §2.7). Default timeout
  10 s, max 60 s; out-of-range warns and resets. Exit 0 passes (stdout JSON
  decisions), exit 2 blocks, other codes pass with an `exit code N`
  reason. `hooks.enabled: false` disables both sources. Files accept a
  JSON list or `{ "hooks": [...] }`. `meerai hooks verify` installs one
  user `Stop` hook with a per-project failure baseline
  (`<config>/verify-baselines/<hash>.txt`); `--reset-baseline` deletes the
  baseline and returns without installing. `/reload` re-reads both files
  and sends `AgentCommand::SetHooks`.
- ACP: `--acp` is a bare flag (no preset argument), conflicts with
  `--agent`/`--skill`, and ignores `--mode` with a warning; `plan` refuses
  it. `acp doctor` prints the handshake. Implementation invariants: §2.6.
- CLI help is generated from the `COMMANDS`, `TUI_COMMANDS`, and
  `OPTIONS` tables in `meerai-cli/src/cli.rs`; add a row there, not in a
  format string. `help_tests` asserts coverage and unique usages.
- Build surfaces: `meerai-tui` defaults `update` (reqwest); `meerai-cli`
  defaults `tui`. `--no-default-features` drops ratatui, git2, comrak, and
  the TUI crate; genai still pulls reqwest.
- `context.summarizer_model` selects the compaction model (default:
  session model); its usage counts toward `max_session_tokens`.
  `context.post_edit_diagnostics` runs `lsp-get_diagnostics` after a
  successful `code-edit_file`/`code-write_file` (5 s timeout, 4 KiB cap,
  screened, policy-gated as read, logged as one `RuntimeContext` message
  per edit; never prompts, never recourses into an edit). `/reload`
  re-applies it with reset-to-default semantics: removing the key turns
  the feature off. `/reload` also preserves the resolved
  `context_window_tokens` and `token_pricing` when the incoming settings
  do not set a window; an explicit settings window still wins. A model
  switch (`SetModel`/`ApplyAgent`) carries a host-resolved catalog window
  and applies it unless an explicit settings window pins it; the agent
  loop stays provider-agnostic (resolution lives in the TUI/catalog).
- `context.prompt_caching` (default true) sets request-level
  `CacheControl::Ephemeral` on every model step and the summary request.
  Cached/cache-write counts land in `Usage`; headless prints `cached=<n>`,
  the TUI shows `↻<n>`.
- `theme` overrides palette tokens field by field (user and project
  `.meerai/settings.yml`).
  Values: `#rgb`, `#rrggbb`, or terminal color names; invalid values warn
  and keep the default. `theme::install` sets the process palette once;
  render reads `theme::p()`. There is no separate working-directory
  overlay: a CWD that holds `.meerai/settings.yml` is itself the project
  root, so its theme applies through the project merge.
- Keys: the AEAD vault encrypts API keys and ChatGPT plan OAuth credentials in
  `vault_secrets`. The 256-bit DEK lives in the OS keychain (`security -i` via
  stdin on macOS so secrets stay off argv/process listings, `secret-tool` on
  Linux, Credential Manager on Windows) under a per-database
  `vault-master-key-v1-<id>` account; without a keychain,
  `MEERAI_VAULT_PASSPHRASE` derives the key with Argon2id and the vault fails
  closed. The macOS CLI keeps the keychain grant across rebuilds, but the grant
  covers `/usr/bin/security` rather than meerai, so it is not a per-application
  boundary. OAuth refresh uses one `BEGIN IMMEDIATE` transaction. Resolution:
  stored credential → configured `api_key` → provider `env_vars` from the
  bundled catalog. `${VAR|default}` and `{env:VAR}` expansion in config
  secrets.
- Sessions live in `$XDG_DATA_HOME/meerai/meerai.db` (`MEERAI_DB_PATH` overrides
  the file). `sessions`, `session_events`, `session_events_fts`,
  `session_blobs`, and `session_snapshots` hold metadata, the append-only event
  log, spilled output and prompt images, and checkpoints. Only `session.lock` remains in
  `sessions/<id>/`. Dirs `0700`, files `0600` on Unix. `--continue` picks the
  most recently updated non-child session (falls back to the newest overall
  when only children exist).
- `sac-run_script` registers only when `ScriptRuntime::detect()` (cached once
  per process via `OnceLock`; awaited via `ScriptRuntime::detect_async()` in
  engine setup) finds `python3` (preferred) or `node`. Inline `script` or
  `path` (validated via `resolve_for_read`); 15 s default timeout clamped to
  60 s; 64 KiB output cap. `prompt::append_script_guidance` tells the model to
  prefer one analysis script and derive paths from the workspace root.
- Headless non-`--json` prints `tokens: prompt=… completion=… total=…`
  (plus `cached=…`) on stderr; counters are session-cumulative and seed
  from the last logged `UsageUpdated` on resume. Session titles: first
  non-empty line of the first user prompt, 80 chars, no retitle once a
  title or user message exists.
- `MEERAI_PROVIDER`/`MEERAI_MODEL` set defaults; CLI flags win. `.env`
  loads only with `MEERAI_LOAD_DOTENV=1|true|yes` or `--env-file <PATH>`.

#### Configuration traps

- Project config is found at the **repository root**, not the CWD; tools,
  sessions, and prompt injection keep the CWD as the workspace. Do not
  "fix" this by resolving the workspace to the project root.
- Definitions are found at the project root too: `.meerai`, then `.agents`,
  then `.claude`. Never copy definitions or add an import lock.
- A project `ask` cannot downgrade a user `deny` (user rules match later);
  a project `deny` always adds a denial after user rules. Do not keep
  `allow` or append project `ask` after user rules.
  `merge_max_session_tokens`/`merge_max_turn_secs` clamp budgets; a
  project `0` cannot disable the turn clock, and a project alone cannot
  introduce a clock the user did not set. A project `recovery_model` with
  `:` is dropped silently (no warning).
- Hook trust is caller-side: `load_hooks` loads a project file only when
  the CLI passes `Some(path)`; a project file cannot trust itself. Do not
  add an implicit trust prompt.
- Hook output is untrusted. `HookReport::reason()` also returns a reason
  for `Pass` (for example a non-zero exit); callers must not treat a
  `Pass` reason as a block. Keep the reason caps.
- `SessionEvent::HookFired` carries an additive `detail: Option<HookDetail>`;
  keep new hook data inside `HookDetail` or add `#[serde(default)]`
  fields; do not retype `event`/`decision` in place.
- Provider model metadata belongs in `ProviderCatalog` (`ModelInfo`), not
  `HarnessConfig`; the catalog supplies defaults only, and bundled prices are
  copied from models.dev, never estimated.
- `-p` is **provider**, not prompt; headless input is `--prompt`/`--print`,
  and `--json` requires it.
- Approval mode, provider, and model are stored per session in the `sessions`
  row. Approval precedence: `--mode` > stored session mode >
  `settings.approval_mode` > `ask`. Model precedence: explicit
  `--provider`/`--model` (`MEERAI_PROVIDER`/`MEERAI_MODEL` or an agent model)
  > the resumed session's stored provider and model > user settings > provider
  default. A new session pins the resolved provider and model in its row.
  `/mode` persists through `SetPermissionMode`; a model switch persists the
  provider and model through `SetModel`/applied agent model (`persist_model`).
  Forks, `/btw`, and subagent child sessions inherit the source provider and
  model. Opening a session never applies another session's model.
- Headless approvals: tool-call approval fails fast with exit `2` and a
  `--mode` hint; a Spend approval prints the preview title with the
  `max_session_tokens` and subagent `max_tokens` remedies, declines, and
  exits `1` (`Failed { Budget }`); external-agent (ACP) permissions decline.
  Completed is `0`; other failures `1`.

### 2.4 Turn loop and context engine

Specified in [harness-spec.md](harness-spec.md) §§5–7; these are the
implementation invariants.

#### Projection and prompt

- `events.rs` (`AgentEvent`, `SessionItem`, `ItemDelta`) and the
  `SessionEvent` vocabulary plus id newtypes are wire contracts shared by
  the loop, the TUI fold, headless NDJSON, and the log. Nothing is frozen
  before the first release: change variants freely, but update every
  consumer and replay path in the same change.
- Serde tagging: internally tagged enums cannot hold newtype variants
  with bare strings. `ItemDelta`/`AgentCommand`/`ContentBlock` use
  adjacent tagging (`tag = "type", content = "data"`); keep that shape.
- With a harness attached, requests come from `session.derive_messages`,
  which borrows the event slice without cloning, sorts/merges
  `shadowed_ranges` for binary-search exclusion (`is_shadowed`), and tracks
  pinned turns in a `HashSet`; `chat_history` is a mirror, never the source of
  truth. `request_messages` caches the full projection keyed by
  `(event_count, policy)` and invalidates on `set_harness`, `reload_config`,
  and `reset`. Static tool schemas (`CodeTools`, `LspToolset`, `WebTools`,
  `SearchAsCodeToolset`) cache in `OnceLock`, `MultiTurnAgent::tool_schema_cache`
  avoids redundant `genai` conversions when tool sets stay unchanged, and
  `step_index > 0` appends newly loaded MCP tools without busting earlier
  cached prefixes.
- Prompt images are stored once with `Session::put_image` under an
  `image-<sha256>.<ext>` key in `session_blobs`. The user message logs a
  `ContentBlock::Image` reference, never the bytes. `derive_messages` loads the
  base64 into a per-session cache and emits a `genai` binary part; a missing
  blob becomes a text notice. Forks and `memory_fork` copy the image blobs
  that their inherited events reference. Context estimates count each image
  as `IMAGE_TOKEN_ESTIMATE` tokens.
- `context.prompt_caching` (default true) sets request-level
  `CacheControl::Ephemeral` and applies rolling message cache breakpoints
  (`apply_rolling_cache_breakpoints`) on the last two `User`/`Tool` messages per
  step and same-model compaction request. Cached/cache-write counts land in
  `Usage`; headless prints `cached=<n>`, the TUI shows `↻<n>`.
- System prompt composition is not the projection:
  `meerai_core::prompt::base_system_prompt()` + `Workspace root:` line +
  `--system` + root `AGENTS.md` + `.meerai/instructions.md` (32 KiB/file,
  64 KiB block) via `ChatRequest::with_system`; scoped `AGENTS.md` (16 KiB,
  max 8/turn) is injected as `RuntimeContext` user messages once per turn.
  All prompt text is owned by `crates/meerai-core/src/prompt.rs`, whose
  `lint` tests enforce the byte budgets and forbid prompt prose elsewhere.
  An `Active model:` identity line is appended at request time and refreshed
  by `set_model`. It carries the bare model id, not the provider adapter
  prefix: an Alibaba model on the `openai` adapter reports the model id, not
  `openai::<id>`. Startup `--skill`/`--agent` append to the system prompt;
  TUI apply commands use System-sourced messages at the next step
  boundary.
- Projection clearing is a rule, not a rewrite:
  `ProjectionPolicy::clear_old_tool_results` (default true) stubs results
  outside `verbatim_window_turns`, quantized by `clear_epoch_turns` (default 1);
  the call stays paired and a spilled stub names its blob. The same-model
  summarizer keeps the parent clearing policy; a distinct summarizer disables
  clearing. Never clear at log-write time or delete a result.
  `ProjectionPolicy` fields: `strip_ephemera`, `prune_reasoning`,
  `verbatim_window_turns`, `clear_old_tool_results`, `clear_epoch_turns`,
  `include_system_messages`, and `pinned_turns` (the harness sets
  `include_system_messages` to false; the config knob is
  `reasoning_pruning`). `SessionEvent::ContextTurnPinned` persists pins;
  `derive_messages` keeps a pinned turn's tool results verbatim even
  outside the window. `SetProjectionOverrides` also carries in-memory
  overrides and logs the pin change.
- Compaction is cache-aware: with no `summarizer_model`, the summary
  request reuses the parent system, tools, and projected history with
  `SUMMARY_INSTRUCTION` as the last user message. A distinct summarizer
  uses a standalone transcript request with the instruction in the system
  slot and clearing disabled. Pressure compaction applies at most twice
  per turn and once per step; the planner falls back to balanced
  `StepEnded` boundaries. `run_compaction` returns
  `Result<bool, TurnError>`; `Ok(false)` means skipped (open bracket, hook
  block, no boundary). `ContextOverflow` retries once, only on `Ok(true)`.
- Reasoning signatures travel per tool call:
  `AssistantMessage.call_signatures` is index-aligned with `tool_calls`
  (`#[serde(default)]`, skipped when all `None`); `turn.rs` captures the
  full vector and back-fills from captured calls; `derive_messages`
  restores `thought_signatures`. Gemini 2.5/3 reject a function-call loop
  without them. Never send `None` for a stored signature.

#### Tool batch, breakers, and recovery

- The loop logs `AssistantMessage` before executing tools; every planned
  call logs a `ToolResult` even when refused, cancelled, or failed.
  Post-tool notes (interceptor follow-ups, hook block reasons, argument
  repair hints, post-edit diagnostics, scoped `AGENTS.md`, breaker
  diagnostics) buffer per batch and log as one `RuntimeContext` user
  message after the last `ToolResult`, keeping calls adjacent to results.
- `collect_stream` merges streamed tool-call chunks with captured calls;
  a later chunk replaces an earlier partial for the same id, and a
  captured call fills a streamed call that carried no thought signature.
- Breakers: `FailureTracker` keeps per-tool streaks plus a bounded 16-entry
  sliding window, normalizing whitespace, hex addresses, and numbers so
  interleaved retries and changing PIDs/addresses cannot evade detection;
  `record_success` clears only the succeeded tool's failure streak. The 3rd
  identical failing call injects a diagnostic and the 4th fails with
  `LoopDetected` and logs `RepeatedToolFailure`; multi-tool identical batches
  diagnose on the 3rd repeat and fail on the 4th (`repeated identical tool
  calls`; single-tool batches fail on the 5th unless `FailureTracker` fires at
  4). The same tool failing with the same normalized error across varying
  arguments logs `RepeatedSameToolError` (4th diagnoses, 5th fails); 5/6
  consecutive failing steps log `RepeatedFailingSteps`. `NoProgress` counts
  write-intended steps (`code-edit_file`/`code-write_file` without file
  changes, or failed/unproductive `Execute`/`External` calls), treats
  non-filesystem `Write` tools and mutating subagent delegations as progress,
  and is disabled in `plan` mode and without mutating tools. Dynamic polling
  tools (`loop-status`, `hub-observe`, `hub-follow`, `lsp-get_diagnostics`) do
  not trip `RepeatedRead`; other repeated reads diagnose at 4 and fail at 6.
  `ReadOnlyDrift` diagnoses at 24 and fails at 40 consecutive read-only steps
  by default (`read_only_drift_fail_steps`), and diagnoses at 6 and fails at
  10 redundant read-only steps (`redundant_read_fail_steps`), both exempt in
  `ApprovalMode::Plan`. Both fail the turn with or without a
  harness; `log_event` is a no-op without one, so `CircuitBreaker` events
  appear only in a harnessed session. Tool retries (`run_tool_from`) apply only
  to `EffectClass::Read`, and `timeout_ms == Some(0)` is treated as no timeout.
- Breaker scope: `FailureTracker` and `ReadTracker` reset at the start of
  every turn, so no breaker state crosses a turn boundary. A recovery turn
  therefore starts clean and cannot re-trip the breaker that failed the
  previous turn. `clear_rewind_state` and `reset` also clear both.
- Healing: `Session::open_inner` runs `heal_dangling_tool_calls`, then
  closes open turns (`TurnEnded { Interrupted }`) and open compactions
  (`CompactionEnded { Failed }`). `run_turn` heals again after `TurnEnded`
  on both success and failure paths. The helper is idempotent, skips
  rewound/compacted ranges, and appends one error `ToolResult` ("tool
  execution interrupted before completion") per unpaired call.
  Read-only replay uses `Session::load_events` and never heals; never
  call `Session::open` from a read path, and never heal at projection
  time.
- `max_turn_secs` defaults to 1800 with a harness (`0` disables; without
  a harness the deadline is 0; subagent children get the parent's remaining
  deadline minus a 5 s margin, minimum 1 s, and normally fail their own turn
  first). It is an idle deadline: each stream event and each completed step
  restarts the clock, and human approval/question waits are paused out, so a
  turn that keeps producing output never fails on elapsed time. Provider
  retries: 3 attempts, 250/500 ms + up to 50% jitter, status-classified
  (408/409/425/429 and 5xx transient; other 4xx permanent; message
  blocklist fallback). Stream requests set a 120 s header timeout and a
  120 s per-chunk read timeout; heartbeats reset the read timer. A silent
  stall or a fully empty stream is transient and retried; a stream that
  fails after content discards the started `AgentMessage`/`Reasoning` items
  (`AgentEvent::ItemDiscarded`) and retries under the same classification;
  no partial text reaches the log. A stream with non-zero
  `completion_tokens` and no text/tool content is a normal end; streams without
  completion tokens trigger `EmptyStream`. An empty stream carries a
  diagnostic block (`provider`, `model`, `stop_reason`, `events`,
  `elapsed`, and a hint) into the turn error. Retry waits (`sleep_for_retry`)
  are capped to `clock.remaining()`. A provider stop reason of
  `content_filter`, `max_tokens`, or `stop_sequence` is reported as a
  non-retryable provider error instead of an empty transient stream, and
  captured reasoning counts as content. When the endpoint itself is
  blocked, route around it (proxy, VPN, another provider, `base_url`
  override); meerai uses plain HTTPS.
- The worker queues bounded recovery after a retryable provider or
  `LoopDetected` failure (`MAX_RECOVERY_ATTEMPTS = 1`, cumulative across all
  auto-continuations for the same explicit user prompt and only reset on a new
  explicit user prompt). Cumulative wall-clock deadlines (`prompt_started`)
  also gate recovery and `loop_auto_continue` follow-up turns, and
  `follow_up_turn` triggers only on `TurnStopKind::StepLimit` or `Ok` with
  `Completed`/`MaxTokens` (never on `WallClock` or spend decline). The
  user-visible prompt names the failure and runs before the next queued prompt;
  `context.recovery_model` overrides the model for that turn only and the
  session model is restored (meta keeps the session model). Headless one-shot
  runs go through `spawn_worker`, wait for recovery (`RecoveryStarted`), and
  exit `0` when it completes.
- Spend approval at the session token cap: `Accept` raises the cap by one
  context window, `AcceptForSession` removes it, `Decline` fails the turn
  with `Budget`.
- Step budget: no cap by default (`max_steps_per_turn = 0`). A positive
  `max_steps_per_turn` caps each budget, and `step_limit_continuations`
  (default 2) grants that many automatic continuations, so a cap of 32 gives
  96 steps in total. At each continuation boundary the loop logs
  `STEP_CONTINUE_NOTICE` ("Continue now and finish the task... Do not
  summarize or list next steps") and keeps the tools. Only the absolute final
  step logs `STEP_LIMIT_NOTICE` and strips tools. Subagents set
  `step_limit_continuations = 0`, so their preset caps stay exact.
- No-progress breaker: `no_progress_fail_steps` (default 12) fails the turn
  after that many counted steps without progress. A local edit with no file
  diff, an execute step, or an unsuccessful external call can increment the
  counter. A local edit with a diff or a successful mutating delegation,
  non-file write, or external action (such as a browser MCP click) resets it.
  Read-only steps do not increment it. At two thirds of the threshold the
  loop logs a `CircuitBreaker` diagnostic and injects `NO_PROGRESS_NOTICE`.
  The value is clamped to at least 3 so the notice always stays reachable.
- Read-only breakers: `RepeatedRead` and `ReadOnlyDrift` close the gap that
  `NoProgress` leaves open, because a loop of *different* successful reads
  trips neither the identical-batch check nor `NoProgress`. `RepeatedRead`
  uses fixed constants (`REPEATED_READ_DIAGNOSTIC_COUNT` 4,
  `REPEATED_READ_FAIL_COUNT` 6) with canonicalized JSON arguments.
  `ReadOnlyDrift` defaults to `DEFAULT_READ_ONLY_DRIFT_FAIL_STEPS` 40
  (diagnoses at 24) and `DEFAULT_REDUNDANT_READ_FAIL_STEPS` 10 (diagnoses at
  6), overridable via `context.read_only_drift_fail_steps` and
  `context.redundant_read_fail_steps` (clamped to at least 3 and tighten-only
  in project settings). `ReadTracker` distinguishes novel reads (new target
  or up to 4 paginated chunks of `code-read_file`) from redundant re-reads
  (normalized path/query targets) and reports unique/repeated target counts
  in the error and warning `AgentEvent::CircuitBreaker` payloads.
  `BatchCycleTracker` tracks a 12-step canonical batch window to catch
  period-2 and period-3 non-read oscillation cycles (diagnose at 3, fail at
  4). `StreamRepetitionDetector` (`multi_turn_agent/repetition.rs`) checks
  both text and reasoning streams over bounded 8 KiB rolling tails every
  64 bytes: exact suffix periods (doubled thresholds inside fenced code
  blocks), digit-normalized line loops (10+ lines outside fences/tables),
  fuzzy clause similarity (Jaccard >= 0.60 with low-diversity and
  new-code-token guards), and 5-gram diversity collapse (<= 22% unique over
  800 chars with <= 15% second-half novelty). On a hit, `collect_stream`
  aborts immediately and `request_step` emits `AgentEvent::ItemDiscarded`,
  retries once with `STREAM_REPETITION_NOTICE`, and fails on a second hit.
  `ToollessStepRepetitionTracker` also fails the turn after 3 consecutive
  similar tool-less replies. The drift thresholds stay above the 13-step
  read-only case that `tests/policy.rs` pins.
- Context telemetry: `ContextBreakdown` is computed from the projected
  event log plus `tool_schema_tokens` and the system/memory prompt split.
  `MultiTurnAgent` emits `AgentEvent::ContextUpdated` after each step,
  after compaction, and on `InspectContext`. `ContextBreakdown` includes
  per-bucket tokens, watermark/headroom, spilled blobs, cleared results,
  pinned turns, verbatim turns, and cached prompt tokens. The TUI stores
  the latest breakdown per tab; the host registry stores it per live
  session and rebroadcasts `RegistryEventKind::ContextUpdated`.
- Turn activity telemetry: `TurnActivityTracker` emits
  `AgentEvent::TurnActivityUpdated` (`TurnActivity` + `TurnPhase`) across turn
  transitions (`RoutingWait`, `LlmConnecting`, `LlmWaiting`, `LlmStreaming`,
  `LlmToolArgs`, `LlmRetrying`, `Compacting`, `WaitingApproval`,
  `WaitingQuestion`, `RunningTools`, `RunningHook`), tracking cumulative LLM
  and tool durations, request/retry/tool counts, wire-level SSE frame timing via
  `WireFrameSink` implementing `genai`'s `ChatFrameSink` (`StreamProbe` recording
  first raw SSE frame latency/event, first visible content/tool token latency,
  raw frame count, and latest raw event so request-upload/connect time is
  separated from silent pre-content frames such as `message_start`), the latest
  provider stream event timestamp (throttled to 5 s heartbeats during steady
  streaming), and any last retry error. Settled totals are emitted before
  `TurnCompleted` and preserved until the next `TurnStarted` or reset. The TUI
  and host registry store the latest `TurnActivity`, and the web server forwards
  `ViewEvent::TurnActivityUpdated` to the browser.
- Loop telemetry: `AgentEvent::LoopUpdated` carries the full `LoopState`
  after each step with an active loop. The TUI stores it per tab; the host
  stores it per record, adds it to the session detail, and rebroadcasts
  `RegistryEventKind::LoopUpdated`. The worker logs
  `SessionEvent::LoopUpdated` at turn end; `meerai_session::last_loop`
  restores it in `build_agent` and host `register_opened`.
  `AgentEvent::LoopContinued` announces an automatic follow-up turn and
  renders as a system row.
- Auto-approval notice: in `auto` mode a tool with no matching rule and an
  `Execute` or `External` effect is allowed silently. `authorize` then emits
  `AgentEvent::AutoApproved { tool, effect }` once per turn, and both clients
  render it as a system row. `read` and `write` effects stay silent, and
  `ask` mode never emits it because the prompt itself is the notice.
- Lazy tool admission: `meerai_core::LazyToolset` wraps a toolset whose
  schemas exceed 800 tokens. It exposes one `<toolset>-load_tool` loader plus
  a one-line index, admits a schema only when the model asks, and caps loaded
  schemas at 12 entries and 4,000 tokens. `contain()` accepts a tool only
  after its schema is loaded. The loader is a `Read` effect. The host wraps
  the Hub manager toolset and the MCP auth toolset; `PolicyEngine`, hooks,
  and approvals still decide every call.
- Routing and spend: `HarnessConfig::routing` holds `ModelRoute` entries.
  `RoutingCoordinator` owns a global and per-provider semaphore from
  `max_concurrency`, plus a USD ledger from `note_cost` and a cap from the
  default route's `max_cost_usd`. `collect_stream` holds a permit for one
  provider stream; compaction does the same. A spent cap raises
  `ApprovalKind::Spend` before the next step. Route `effort` and
  `max_tokens_per_turn` override the request options; an explicit
  `summarizer_model` wins over the `compact` route.
- Project memory: `MemoryToolset` exposes `memory-search` (Read),
  `memory-save`, and `memory-delete` (Write). `MemoryCapture` writes a
  `Progress` row and one `Decision` row per key decision after a successful
  compaction when `HarnessConfig::auto_memory` is true. `compose_system_prompt_with_memory`
  appends the store's bounded `prompt_block` under `## Project memory` and
  screens it with `screen_untrusted_text`. The block is stable for the turn,
  so the prompt-cache prefix stays warm.
- Session history: `HistoryToolset` exposes `history-search` and `history-get`
  (Read). Both read the existing `session_events_fts` index, scoped to the
  session's `project_root` and its subdirectories, and rank with `bm25`.
  `history-search` returns `session_id#seq` hits with a snippet;
  `history-get` returns the typed event text for one hit. The session log
  stays authoritative; the index is a projection. Both tools are available
  in read-only sessions and to subagents.
- Manual subagents: `SpawnSubagent` and `CancelSubagent` run through the
  same `SubagentToolset` runtime as `subagent-run`, with an explicit
  `item_id`. Approval modes are clamped to the parent (`plan` forces
  read-only), tools can only narrow the preset, and step/token/cost caps
  are bounded by the parent. `SubagentRun` carries model, mode, steps,
  usage, cost, and active tool; `ItemDelta::SubagentProgress` streams
  changes to both UIs.

#### Extension points

- Extend the loop through `meerai_agents::intercept`, not by adding
  branches to `turn.rs`. `before_step` may stop a turn
  (`StepAction::Stop`), async `before_tool` sees an authorized
  `ToolPlan`/`ToolContext` and returns `SessionEvent`s to log,
  `after_tool` sees the post-redaction/post-spill `ToolOutcome` and may
  return one model-visible note, and `turn_stopping` may continue the
  turn (consulted only when no tool calls were made). It can continue
  more than once, bounded by the turn clock, the token cap, and the step cap
  when one is set; the `Stop` hook
  keeps running at each stop until it blocks once. Checkpoint
  capture is the built-in `CheckpointInterceptor` on `before_tool`
  (Write-effect tools only), and `SnapshotStore::restore` rolls back earlier
  files atomically if a later file fails. The built-in `LoopInterceptor`
  continues the turn while the loop has an open item, up to
  `MAX_LOOP_ROUNDS` (24) per turn and `MAX_TOTAL_LOOP_ROUNDS` (96) monotonically
  across resets, at the phase the tool state names. When the turn still ends
  with an open item (`Completed`/`MaxTokens` or `StepLimit`), the worker logs
  `SessionEvent::LoopUpdated`, emits `AgentEvent::LoopUpdated` and
  `LoopContinued`, and pushes one continuation turn (max 4, bounded by the
  cumulative prompt wall clock and `MAX_TOTAL_LOOP_ROUNDS`). The
  `loop-plan`, `loop-act`, `loop-observe`, `loop-adjust`, and `loop-status`
  tools are Read-classified: they change session state only, never a
  workspace file. Hooks do **not** use the interceptor chain:
  they use `HookEngine`, because they await host processes at lifecycle
  points outside the loop.

#### Session, approvals, and commands

- `AgentCommand` has `Rewind { turn_id, scope }` and **no** `Fork` or
  `Revert` variant; the log has no `RevertApplied` event. The worker
  answers `Rewind` with `AgentEvent::RewindCompleted`. `Session::rewind`
  closes open turns and appends one
  `RewindApplied { scope, restored, replaced }`; `replaced` drives
  conversation shadowing. The TUI sends `Both` from the message menu and
  the `/rewind` menu (second option: code only). Capture happens before
  write-class tools only; shell edits, external edits, gitignored files,
  symlinks, and files over 2 MiB are not restored.
- Questions are not approvals: `question-ask` uses
  `QuestionAsked`/`AnswerQuestion` (live `QuestionResolved`), consults no
  policy, records no grant, runs before the rest of the batch, and is not
  registered for subagents. The log records
  `QuestionAsked`/`QuestionAnswered`; headless auto-cancels with a hint.
- `Approve { request_id, decision, scope }`: `AcceptForSession` always
  records a Session grant; the TUI `t` sends `Accept` with `Some(Turn)`
  (cleared at turn end), `y`/Enter sends `None`, `a` maps to
  `AcceptForSession`.
- Replay (`meerai_session::replay`) keeps user/steering messages,
  assistant text/reasoning, tool calls/results, questions and answers,
  and compaction markers; system/runtime events are skipped and unmatched
  calls become `Cancelled`. Replay shadows rewound ranges but still draws
  compacted ranges plus a "Compacted history" marker — the model
  projection drops them. `session_usage_from_events` seeds counters from
  the last `UsageUpdated`.
- With a harness but no command channel (`prompt`/`prompt_streaming`),
  every `Ask` auto-declines. The TUI and headless use `spawn_worker`,
  which supplies the inbox.

### 2.5 Tools, policy, and execution

#### Policy and workspace bounds

- Decision order: `plan` gate (non-Read denied before everything, and
  every `mcp` call denied even when a server marks a tool read-only) →
  an effective `deny` rule (default sensitive → user → agent, last match
  wins) → literal grants → remaining rules → tier defaults. An explicit
  deny therefore outranks a grant for the same literal resource; grants
  are recorded only through an explicit approval. An unmatched `mcp`
  call asks in both `ask` and `auto`, so a remote server never inherits
  a generic allow. In `plan`, the request omits non-read tool schemas.
- Outside-workspace access forces `Ask` unless a session grant covers the
  path; approval calls `Toolset::grant_path_root`, widening read/write
  resolution and the shell sandbox. `outside_grants` are session-scoped
  and cleared on reset/rewind. Do not bypass the guard for unapproved
  paths.

#### Workspace switching

- The workspace root is per session, read from `SessionMeta.cwd`, not from
  the launcher directory. `build_agent_scoped`, the policy engine, the
  readable and writable roots, the MCP project lookup, and the memory
  scope all derive from it.
- `workspace-cd` is `EffectClass::External` and asks with
  `PermissionAction::Read` on its `path` argument, so an outside path
  goes through the ordinary approval before the user answers the
  carry-or-new question. The policy resource is the canonicalized
  destination, and the tool reuses that same resolved path, so approval
  and execution cannot disagree. It applies to `carry` and `new` alike.
  The tool is handled in the loop, next to `question-ask`, and never
  reaches a process.
- A carry cannot run mid-turn: replacing the worker would drop the turn.
  The tool answers with the decision, and the registry queues it per
  session. The host emits `RegistryEventKind::WorkspaceChanged` only
  after that turn logs `TurnEndReason::Completed`; an aborted turn drops
  the queued change, so a cancelled turn never moves the workspace. Both
  clients react to the same event and never start the move themselves.
  The registry also appends a system entry, so the transcript records the
  move instead of the workspace changing without a word.
- A carry keeps the session id and the whole event log. It rewrites
  `SessionMeta.cwd` and reopens a worker at the new root, so the
  transcript survives. The old worker holds the session lock, so a carry
  must close it first: the TUI calls `close_and_wait_session`, then
  `SessionOpener::switch_workspace`. The browser posts to
  `/api/sessions/<id>/workspace`, which does the same in the host.
- Do not apply the switch by mutating `CliSessionHost.workspace_root`.
  That field stays the launch directory; display and policy follow the
  event.

#### Tool names and arguments

- Runtime names are `code-<tool>`; permission checks strip `code-`/`code_`
  before mapping. Streamed tool calls adopt finalized `fn_arguments` from
  `StreamEnd.captured_tool_calls`, normalize object/empty arguments before
  logging `AssistantMessage`, and project through
  `meerai_core::lenient::tool_arguments_object` so wire requests (including
  Gemini `google.protobuf.Struct` and Anthropic `tool_use.input`) always
  receive a JSON object. Arguments are normalized before parsing
  (`meerai_core::lenient::normalize_tool_arguments`: JSON-in-string
  unwrap, wrapper objects, up to 64 levels) and coerced to
  the schema (`coerce_to_schema`: string numbers/booleans, scalar→array,
  null removal). Field aliases: `file`/`file_path`→`path`,
  `cmd`→`command`, `old_text`/`new_text`, `column`→`character`.
  `WrongArguments` and `InvalidFunctionName` are not retried; a rejected
  call logs a schema-based repair hint.
- `edit_file` repairs a missing `old_string` by normalizing whitespace
  and `read_file` line prefixes: a unique match applies once ("Anchor
  repaired"), ambiguous matches report line numbers without editing, and
  no match suggests up to three closest lines.

#### Output handling

- `redact_run` runs immediately after a tool run and before `screen_run`,
  spill, `ToolResult`, `ItemCompleted`, and model text; it covers
  observation stdout/stderr/hint, `ToolOutput` text, and `FileChange`
  diffs. Dispatch errors go through `redact_text`. The original secret is
  discarded; never add a log-only copy. Paths are not redacted.
- Spill applies to `Success`/`Stopped` observations over the budget;
  `code-read_file`, LSP, `sac`, and `question-ask` opt out. Storage
  failure fails open. The log keeps only the retained content; the full
  value lives in the blob.

#### Shell and environment

- Safe shell commands auto-approve: `shell_safety::command_is_safe`
  splits quote-aware on `&&`, `;`, `|` and requires every segment to be a
  read-only program (with per-program restrictions for
  `find`/`sort`/`date`/`sed`/`awk`/`git`/`rustup`/`command`). It rejects
  `||`, background `&`, redirects, `$()`/`${}`, backticks, env prefixes,
  absolute paths, `..`, `~`, and pipes into interpreters. `rustup` allows
  only `show`, `toolchain list`, `toolchain show`, and `target list`;
  `command` allows only `-v` followed by program names. The agent converts
  `Ask` to `Allow` only when the mode is not `plan`, the decision is `Ask`,
  and no rule matched (`matched_effect` is `None`); an explicit `ask` or
  `deny` rule always wins, so a broad `resource: '*;*'` ask rule in
  `settings.yml` disables auto-approval for every chain. Keep the
  allowlist conservative. Chaining is preferred over one command per call
  (each extra call re-sends the conversation).
- Unix `sh -c`, Windows `cmd /C`. `scrub_command_env` drops 56 named
  credential variables and 22 secret suffixes (case-insensitive) for
  shell, `sac`, and LSP children. The named list includes the vault
  passphrases and the path-pointer variables (`AWS_SHARED_CREDENTIALS_FILE`,
  `DOCKER_CONFIG`, `PGPASSFILE`, `NPM_CONFIG_USERCONFIG`, `GIT_CONFIG_GLOBAL`,
  `NETRC`, `CURL_HOME`, `SSH_AUTH_SOCK`, `GIT_ASKPASS`).
  `sandbox.strict_env` clears the child
  environment to the allowlist (`PATH`, `HOME`, `USER`, `LOGNAME`,
  `SHELL`, `TERM`, `TMPDIR`, `PWD`, `LANG`, `LC_*`), then the scrub runs.
  `run_command` caps streams at 1 MiB and sets `RLIMIT_FSIZE` (1 GiB) /
  `RLIMIT_CORE` (0) on Unix. `require_for_shell`/`require_for_scripts`
  fail closed on `HostWorld`.
- A sandboxed `code-shell` run whose output matches a write-denial marker
  carries `SANDBOX_DENIED_HINT`. The agent asks for
  `ApprovalKind::SandboxEscape` and then reruns with the hidden
  `unsandboxed` argument (`SandboxPolicy::Unrestricted`, same env scrub).
  Turn/session grants apply to later shell calls until the turn ends or the
  session resets. `plan` mode and `sandbox.require_for_shell` never offer
  the escape, and the model schema does not expose the flag.
- LSP servers (`rust-analyzer`, `typescript-language-server --stdio`,
  `gopls`, `dart language-server --protocol=lsp`, `pyright-langserver
  --stdio`, overridable) are env-scrubbed but run outside `ExecutionWorld`.
  Requests time out after 15 s; a stalled stdin write times out and retires
  the cached server so the next call respawns it; `read_frame` caps header
  count (64), header line length (8 KiB), and body length (16 MiB).

### 2.6 ACP invariants

Specified in [acp.md](acp.md). The implementation traps:

- `session/load` replays history as text notifications **before**
  `Connected`; `AcpWorker` drains up to `Connected` so the local
  transcript is the source. Never process pre-`Connected` updates as a
  new turn.
- `Session::fork` does not copy `harness`/`remote_session_id`; the CLI
  fork path starts a new ACP session (`AcpStart::New`).
- A fork copies the event prefix but zeroes inherited `Usage` fields in
  `AssistantMessage`, `AssistantAttempt`, and `UsageUpdated` events. The child
  starts with empty token and cache counters while keeping the transcript.
- `/btw` uses `Session::memory_fork`, not `fork_stored`. It seeds an in-memory
  session with the stored prefix (including the in-flight turn, healed with an
  interrupted tool result), forces `plan` mode, and builds the worker with
  read-only tools, no hooks, no memory capture, no subagents, and no goal loop.
  It never creates a session row, so nothing reaches the parent log, the usage
  table, or the session list.
- The SDK cannot set the child working directory: the adapter runs in the
  process CWD. Do not change the process CWD globally.
- `plan` refuses `--acp`; other `--mode` values are ignored with a
  warning. The worker ignores `SetPermissionMode`, so `/mode` has no
  effect on an ACP tab.
- The worker handles `SubmitPrompt`, `Cancel`, `Approve`, `Quit` and
  ignores every other command. ACP tool calls are `EffectClass::External`
  regardless of the reported kind; permissions are advisory and local
  policy is never consulted.

### 2.7 Security posture

Controls and residual risks are owned by
[threat-model.md](threat-model.md). Summary: path guards, sensitive-file
blocks, `plan` hard read-only, approval gates, headless fail-fast, env
scrub, best-effort redaction and screening, session permissions,
user-controlled retention, budgets, `ExecutionWorld` with `HostWorld`
fallback, AEAD credential vault (keychain DEK or passphrase, fail-closed),
`cargo-deny` CI audit, and
conditional release signing are implemented. Hooks run unsandboxed host
commands behind an explicit trust gate. ACP backends are outside local
policy. Remaining gaps: signing secrets are operator-configured, Windows
uses host guards, and LSP servers are unsandboxed.

## 3. Planned

Implementation-level targets are owned by their documents: incremental
projection and stable prefix ordering
([token-efficiency.md](token-efficiency.md) §3), the provider trait
([architecture.md](architecture.md) §2), M14 and ACP preset catalog
([acp.md](acp.md) §3), MCP surfaces and definition mapping
([harness-spec.md](harness-spec.md) §3).

## 4. Reference: documentation map

The ownership map in [_template.md](_template.md) §4 is the single list of
which document owns which fact. This table only points at the entry points a
contributor needs first.

| Topic | File |
| --- | --- |
| Product behavior, milestones, backlog | [harness-spec.md](harness-spec.md) |
| Crate architecture and build surfaces | [architecture.md](architecture.md) |
| TUI design and keybindings | [tui-design.md](tui-design.md) |
| Browser companion | [browser-ui.md](browser-ui.md) |
| Agent and Hub profile split | [agent-vs-hub.md](agent-vs-hub.md) |
| Security controls and residual risk | [threat-model.md](threat-model.md) |
| ACP client and trust boundary | [acp.md](acp.md) |
| Token-efficiency initiative | [token-efficiency.md](token-efficiency.md) |
| Working rules for agents | [../AGENTS.md](../AGENTS.md) |
