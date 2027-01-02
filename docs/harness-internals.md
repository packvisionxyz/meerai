# Harness Internals

Implementation reference for the `meerai` workspace: crate layout, macro conventions, configuration mechanics, loop invariants, and traps. Not injected into the model prompt.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-07 |
| **Audience** | Contributors and coding agents changing the harness |
| **Scope** | All crates; implementation-level invariants (not user-facing behavior) |
| **Related** | [AGENTS.md](../AGENTS.md) · [harness-spec.md](harness-spec.md) · [architecture.md](architecture.md) · [tui-design.md](tui-design.md) · [acp.md](acp.md) · [threat-model.md](threat-model.md) |

## 1. Overview

Rust workspace for Pack Vision's terminal agent harness (`meerai` binary built by `meerai-cli`; `cargo metadata --no-deps` lists crates). Milestones M1–M13 and M15 are implemented; M14 and backlog are tracked in [harness-spec.md](harness-spec.md) §4.1.

## 2. Implemented

### 2.1 Crate layout

Dependency spine: `core -> macros`, `core -> session -> agents -> cli`, `core -> policy -> agents/common/tui`, `core -> tools -> cli`, `common -> skills -> agents/cli`, `agents -> acp -> cli`, `input -> tui`, `host -> engine -> cli`, `hub -> web -> cli`, `web-protocol -> web-core -> web`. Checked by `make crate-boundaries`. See [architecture.md](architecture.md).

| Crate | Role |
| --- | --- |
| `meerai-core` | `Toolset` (`effect_of`, `effect_of_call`, `permission_spec`, `should_spill_output`, `grant_path_root`, `invoke_structured`), `ToolOutput::{Text,Fail,Stop}`, `ToolError`, `EffectClass`, `PermissionAction`, `ApprovalPreview`, `GrantScope`, `ToolObservation`, `ToolRun`, `FileDiff`, lenient helpers, `text`/`env`/`fs_perms`; re-exports `genai`, `async_trait`, `schemars::JsonSchema`. `doctest = false`. |
| `meerai-input` | Dependency-free `TextInput` model shared by TUI and browser (cursor, selection, motion, wrapping, row/col mapping). |
| `meerai-macros` | `#[tool]` and `#[derive(Toolset)]` (`darling` + `syn` + `quote`). |
| `meerai-session` | SQLite append-only `SessionEvent` log (`session_events`, FTS5 `session_events_fts`), crash recovery, healing, `derive_messages`, replay, fork/rewind (`latest_closed_turn`, `fork_latest`, `create_child`), `memory_fork` (`/btw`), `session_snapshots`, `session_blobs`, spill, compaction primitives, listing/deletion/pruning. |
| `meerai-policy` | `PolicyEngine` (globset ordered rules, last match wins: default → user → agent), `ApprovalMode`, literal grants, YAML parsing. |
| `meerai-tools` | `code` (`CodeTools`, seven `code-*` tools, path guards, diffs, `ToolRun`, env scrub, `workspace_search`), `repo_map` (`retrieval-repo_map`, tree-sitter + PageRank), `lsp` (`lsp-*` stdio JSON-RPC), `search_as_code` (`sac-run_script`), `web` (`web-fetch`, `web-search`), `world` (`ExecutionWorld`). |
| `meerai-store` | Embedded SQLite (`meerai.db`): WAL, FTS5, schema v2, `ConfigRepo`, `MemoryRepo`, `PackRepo`, `RoutesRepo`, `UsageRepo`, private-file perms. |
| `meerai-common` | SQLite-backed `AppSettings`, `find_project_root`, `load_project_settings`/`merge_project_settings`, `definitions`, `packs` (`meerai-pack.yml`), `hooks`, `ProviderCatalog` + `providers.yml` + generated `models.yml` (`context_window`, `max_output_tokens`, `input_cost_per_mtok`, `output_cost_per_mtok`, `effort_levels`, `model_info`), `RuntimeProviderState`, `KeyStatus`, `SecretStore`, `MemorySecretStore`, auth listing. |
| `meerai-providers` | `genai` client factory + AEAD `VaultSecretStore` (OS keychain DEK or `MEERAI_VAULT_PASSPHRASE` Argon2id). `build_genai_client_for(provider_id)` scopes auth/endpoint resolvers to one provider; `ProviderStreamer` caches one client per provider and routes by `ChatStreamer::stream_chat`'s provider id (`RuntimeProviderState.active_provider` is UI default only). |
| `meerai-agents` | `MultiTurnAgent`, `AgentHarness`/`HarnessConfig` (`TokenPricing`), `AgentEvent`/`AgentCommand`, `intercept` (`Interceptor`, `StepPlan`, `ToolPlan`, `ToolContext`, `ToolOutcome`, `StepAction`, `TurnStopAction`, async `before_tool`), `HookEngine`/`HookContext`/`HookReport`, `question-ask`, `prompt`, `spawn_worker`, `subagent`, `acp-run`, `redact`, `screen`, `shell_safety`. |
| `meerai-skills` | Built-in `goal`/`orchestrate` (`skills/`), `builtin` merge, `skill-load` (`SkillToolset`), four-phase loop (`LoopHandle`, `LoopInterceptor`, `LoopState`), `loop-{plan,act,observe,adjust,status}`. |
| `meerai-syntax` | Tree-sitter highlighting (20 languages) + lexical fallback (`highlight_block`), no UI dep. |
| `meerai-tui` | Modal TUI (`ui/`, `app/`) over `workspace::WorkspaceQuery` seam (no `meerai-tools`/`meerai-providers` dep). See [tui-design.md](tui-design.md). |
| `meerai-acp` | `AGY`/`CLAUDE`/`CODEX` presets, `connect`/`connect_with`, `AcpHandshake`, `AcpEvent`, `AcpWorker`, permission replies, cancel, `session/load`, stderr tail. `meerai-cli` only. |
| `meerai-mcp` | MCP client on `rmcp` 3.12 (`client` + `transport-child-process` + `transport-streamable-http-client-reqwest`, `default-features = false`). `config` (`.mcp.json`), `merge` (tighten-only), `client`, `toolset` (`McpToolset`/`ToolCaller`), `budget`, `registry` (`Arc` cache, `retire()`/`is_retired()`), `setup`, `stderr`. Env expansion deferred to `client::spawn_plan`. `meerai-cli` only (never `meerai-tui`). |
| `meerai-commands` | Shared TUI/browser slash-command table (`clients`, `takes_arg`). |
| `meerai-engine` | `SessionHost`, `EngineAcpSpawner`, isolated `RuntimeProfile::{Agent, Hub}` runtimes. |
| `meerai-host` | `SessionOpener`, `OpenedSession`, `WorkspaceQuery`, `SessionRegistry`, diff review, theme resolution, workspace search. |
| `meerai-hub` | Hub engine (`HubEngine`, `HubRunner`, scheduler, dispatcher, `hub-*`). No socket, lock, or static assets. |
| `meerai-daemon` | `hyper` HTTP/SSE server, `ServeAuth`, `daemon.lock`, embedded bundle. |
| `meerai-protocol` | Serde-only browser DTOs (`wasm32-unknown-unknown`). |
| `meerai-daemon-core` / `bindgen` | `wasm-bindgen` helpers (Markdown, syntax tokens, completion) and build helper (`wasm-bindgen-cli-support`). |
| `meerai-cli` | `meerai` binary: flags, headless runner, `auth`/`sessions`/`hooks`/`acp doctor`, TUI launcher, host wiring. |

### 2.2 Tool macro conventions

- `#[derive(Toolset)]` requires a hand-written `impl <ToolsetName>Invoke for <Struct>` in the same module (trait derives from toolset name, e.g. `RepoMapToolset` → `RetrievalInvoke`), with `async fn <snake_case_tool>(&self, args: &<Params>) -> Result<ToolOutput, ToolError>`.
- `CodeTools` hand-writes `impl Toolset` (`definition`, `contain`, `effect_of`, `invoke`, `invoke_structured`).
- Macro output references `meerai_core`, `schemars`, and `serde_json` by absolute path — consuming crates need all three as direct deps.
- Runtime names: `"<toolset_snake>-<tool_snake>"`. Free `#[tool(name = "Get Weather")] async fn get_weather` produces `GetWeatherToolset` (`get_weather-get_weather`).
- Params derive `JsonSchema` from `schemars` 1.x (locked 1.2.3, `SchemaSettings::draft07()`, `None` meta-schema).
- Snapshots: `meerai-macros/src/tool/snapshots/` (update via `cargo insta review` or `INSTA_UPDATE=always cargo test -p meerai-macros`).

### 2.3 Configuration and environment

- **User config:** `settings.yml` + `providers.yml` in `$XDG_CONFIG_HOME/meerai` (`~/.config/meerai`). `models:` supplies `context_window` (only when `context.context_window_tokens` is unset), pricing (`est_cost_usd` only when both per-million prices exist), and `effort_levels`. `meerai-common/models.yml` is generated by `scripts/sync-models.py` from models.dev — do not hand-edit.
- **Local/custom probing (`meerai-providers/src/probe.rs`):** `llama-cpp` and custom OpenAI-compatible providers (`adapter: openai` + `base_url`) probe `GET <base_url>/models` and `GET <server_root>/props` (`default_generation_settings.n_ctx` overrides `meta.n_ctx_train`; populates `modalities.vision`, `chat_template_caps.supports_tool_calls`/`supports_tools`, `reasoning_effort_levels`/`supports_reasoning_effort`). In `llama-server` router mode, `/props?model=<id>` runs only for `loaded` models when browsing (and on demand when selecting). Explicit `context_window_tokens` always wins. Ollama (`probe_ollama_server`) queries `/v1/models` with `/api/tags` fallback (no `/props`).
- **Managed `llama-server` (`meerai-common/src/llama_cpp.rs`, `meerai-providers/src/llama_server.rs`):** presets in `<config_dir>/llama-cpp/models.ini` (profile-isolated; never read from `.meerai/`). Multiple `[model-id]` + `[*]` defaults (`effective_preset` applies defaults); synced into `llama-cpp` catalog on list/probe/save. Routes: `POST /api/providers/llama-cpp/config/model/remove`, `POST /api/hub/providers/llama-cpp/config/model/remove`. Presets default to `load-on-startup` off (on-demand loading in router mode); explicitly setting `load-on-startup = true` on a preset or saving raw `models.ini` keeps only one preset `load-on-startup = true` (removes others, keeps `[*]` and explicit `false`). Loopback-only managed `llama-server --models-preset`; install on macOS arm64 via `scripts/install-llama.sh [tag]`. `llama-cpp` and custom providers do not record `recent_models`. Cache dir priority: `providers.llama-cpp.cache_dir` override (ignored from project config) → `LLAMA_CACHE` → `HF_HUB_CACHE` → `HF_HOME` → default; cleanup excludes `local-models/`.
- **Managed `mlx` (`crates/meerai-common/src/mlx.rs`, `crates/meerai-providers/src/mlx_server.rs`):** `http://127.0.0.1:11234/v1/` (no key), routes `/api/providers/mlx/server*`, `/api/providers/mlx/config`, `/api/hub/providers/mlx/server*`, `/api/studio/providers/mlx/server*`. Runs `mlx-serve --serve` with `--model <path>` or on-demand folder mode (`--model-dir` for existing `<hf_download_root>/local-models` and `~/.mlx-serve/models`). Persists optional server flags (`ctx_size`, `max_tokens`, `temp`, `kv_quant`, `prefix_cache_mem`, `prefix_cache_disk`, `no_splash`) in `local-models.json` and restarts when flags change. Missing binary hints: `scripts/install-mlx.sh` (and `uv tool install "huggingface_hub[cli]"` for missing `hf`/`huggingface-cli`).
- **Hardware probe & HF repo inspection (`crates/meerai-common/src/system_probe.rs`, `crates/meerai-providers/src/system_probe.rs`, `crates/meerai-providers/src/hf_inspect.rs`):** routes `GET /api/system/hardware` and `POST /api/hf/inspect` (plus `/api/hub/*`, `/api/studio/*`). Detects OS/arch, CPU/Apple Silicon unified memory, Linux RAM/`nvidia-smi` VRAM, free disk space via `statvfs`, runtime availability (`llama-server`, `mlx-serve`, `ollama`, `hf`), groups split GGUF files + `mmproj`/draft files, detects MLX repos, reads `config.json` `max_position_embeddings`, and recommends backend/quant/context sizes.
- **Agent local-model setup (`crates/meerai-engine/src/local_models_tool.rs`, `crates/meerai-skills/skills/local-model-setup/SKILL.md`):** Agent-only `LocalModelToolset` (`local_model-probe_system`, `local_model-inspect_hf`, `local_model-download_hf`, `local_model-configure_llama`, `local_model-manage_server`, force-indexed behind `local_model-load_tool`) and built-in `local-model-setup` skill guide users through probing, confirming quant/`mmproj`/`ctx-size`/backend flags via `question-ask`, downloading exact files, writing `models.ini`, and starting/restarting `llama-server` or `mlx-serve`. Filtered out of Hub, Studio, and read-only subagents.
- **Standalone HF downloads (`meerai-common/src/hf.rs`, `meerai-providers/src/hf_download.rs`):** routes `/api/hf/*`, `/api/hub/hf/*` (legacy `/api/.../providers/llama-cpp/hf-download*` aliases). Discovers GGUF and MLX `safetensors` (`config.json` + `*.safetensors`; Hub cache requires `mlx` in repo ID or `"quantization"` in `config.json`) without mutating `models.ini` (shared with `llama-cpp`, Ollama `hf.co/<owner>/<repo>:<quant>`, custom providers). Download root: request target dir → user `hf.download_dir` (ignored from project config) → `HF_HOME` → `HF_HUB_CACHE` → `LLAMA_CACHE` → default. Runs `hf` (fallback `huggingface-cli`) into `<download_root>/local-models/<owner>--<repo>`, writes `.meerai-hf.json`, sets `HF_HUB_DISABLE_PROGRESS_BARS=0` (PTY on Unix, pipe fallback), exposes `progress` (`percent`, `transferred`, `total`, `speed`, `eta`, `current_file`, `summary_line`) and `discovered_models` (with live dir byte/rate fallback).
- **`ContextSettings` (all `Option`; defaults in `HarnessConfig`):** `context_window_tokens` (128 000), `high_watermark_pct` (75), `spill_max_inline_tokens` (12 500), `verbatim_window_turns` (4), `reasoning_pruning` (true), `prompt_caching` (true), `rollback_on_verify_failure` (false), `recovery_model`, `max_steps_per_turn` (`0` unlimited), `no_progress_fail_steps` (12), `tool_timeout_ms` (120 000), `max_session_tokens` (unset), `max_turn_secs` (1800), `summarizer_model`, `post_edit_diagnostics` (false; 5 s timeout, 4 KiB cap, screened, `RuntimeContext`, read-gated, `/reload` resets to default), `temperature` (0.0..=2.0; `Temperature::effective` drops out-of-range so composer shows `temp default`). Composer displays merged user + project value.
- **Project config:** `<project-root>/.meerai/settings.yml` (`find_project_root` walks up to `.git` or `.meerai/settings.yml`, else CWD). Tighten-only merge: permissions `ask → user → deny` (`allow` dropped with warning); `context` field-by-field with budget clamps; `sandbox` tighten-only (overlapping `sandbox.network` `allowlist` regex groups intersected); `theme` field-by-field. `active_provider`, `active_model`, `providers`, `approval_mode`, `sessions`, `hooks` ignored with warnings. Malformed file warns and is ignored.
- **Retention & startup:** user-only `sessions.auto_prune_days`/`keep` (spares active session; prints `Pruned N sessions (older than N days)`). Startup removes empty unopen sessions > 6 h (`prune_empty_sessions`, `Removed N empty sessions`). Plain TUI start opens one empty tab, restores saved tabs in background, reuses remembered empty session. Manual: `sessions prune` (defaults: 30 days, keep 0).
- **Definitions:** read-only at project root (`.meerai` → `.agents` → `.claude`, duplicate keeps `.meerai` with warning, sorted by id, symlinks skipped). Frontmatter: `name`/`description`/`model`/`steps`/`mode`/`permissions`/`disable-model-invocation`. `mode` parses to `AgentMode`; `permissions` become child rules (`allow` dropped); `tools`/`allowed-tools` warn and ignored. Skills index: 8 KiB cap, screened; `skill-load`: 16 KiB cap. Built-in skills (`Builtin` source): `goal`, `orchestrate` (`meerai-skills::builtin`, shadowed by user/pack/project skills, drive `loop-*`). `--skill` bodies: 16 KiB/def, 32 KiB total. `--agent` takes one id; `--skill` repeatable. Model precedence: `--model` → `MEERAI_MODEL` → agent `model` (`:` ignored with warning) → settings/provider default.
- **Hooks:** user `<config-dir>/hooks.json`; project `<project-root>/.meerai/hooks.json` only with `MEERAI_TRUST_PROJECT_HOOKS=1|true|yes`, user `hooks.trust_project: true`, or canonical path in `hooks.trusted_projects` (`meerai hooks trust|untrust|status`; TUI prompts once on TTY, default no). 13 events ([threat-model.md](threat-model.md) §2.7). Default timeout 10 s / max 60 s. Exit `0` passes (stdout JSON), `2` blocks, others pass with `exit code N`. `hooks.enabled: false` disables both. Accepts list or `{ "hooks": [...] }`. `meerai hooks verify` installs user `Stop` hook with `<config>/verify-baselines/<hash>.txt` (`--reset-baseline` deletes without installing). `/reload` re-reads both and sends `AgentCommand::SetHooks`.
- **ACP & CLI help:** `--acp` is bare (conflicts with `--agent`/`--skill`, ignores `--mode` with warning, refused by `plan`); `acp doctor` prints handshake. CLI help generates from `COMMANDS`, `TUI_COMMANDS`, `OPTIONS` in `meerai-cli/src/cli.rs` (`help_tests`). Build features: `meerai-tui` defaults `update`; `meerai-cli` defaults `tui` (`--no-default-features` drops ratatui/git2/comrak/TUI; `genai` keeps reqwest).
- **Caching, theme, keys, storage, `sac`, headless:**
  - `context.prompt_caching` (default true) sets `CacheControl::Ephemeral`; headless prints `cached=<n>`, TUI shows `↻<n>`. `/reload` preserves resolved `context_window_tokens`/`token_pricing` when unset; `SetModel`/`ApplyAgent` carry host-resolved catalog window.
  - `theme` overrides palette tokens (`#rgb`, `#rrggbb`, terminal names) once via `theme::install`; render reads `theme::p()`.
  - AEAD vault encrypts API keys + ChatGPT plan OAuth in `vault_secrets`; 256-bit DEK in OS keychain (macOS `security -i` via stdin, `secret-tool`, Credential Manager) under `vault-master-key-v1-<id>`, or Argon2id from `MEERAI_VAULT_PASSPHRASE` (fail-closed). OAuth refresh uses `BEGIN IMMEDIATE`. Resolution: stored → `api_key` → catalog `env_vars`. Supports `${VAR|default}`, `{env:VAR}`.
  - DB: `$XDG_DATA_HOME/meerai/meerai.db` (`MEERAI_DB_PATH`). Tables: `sessions`, `session_events`, `session_events_fts`, `session_blobs`, `session_snapshots`. Only `session.lock` remains in `sessions/<id>/`. Unix `0700`/`0600`. `--continue` picks newest non-child (else newest overall).
  - `sac-run_script`: registers when `ScriptRuntime::detect()` (`OnceLock`; async `detect_async()`) finds `python3` (preferred) or `node`. Inline `script` or `path` (`resolve_for_read`), 15 s default / 60 s max, 64 KiB cap.
  - Headless non-`--json` stderr: `tokens: prompt=… completion=… total=…` (+ `cached=…`), cumulative from last `UsageUpdated`. Title: first non-empty line, 80 chars, no retitle. `MEERAI_PROVIDER`/`MEERAI_MODEL` set defaults; CLI wins. `.env` requires `MEERAI_LOAD_DOTENV=1|true|yes` or `--env-file <PATH>`.

#### Configuration traps

- **Repo root vs CWD:** project config & definitions resolve at **repo root**; tools, sessions, and prompt injection keep **CWD** as workspace. Never "fix" this.
- **Tighten-only rules & clocks:** never keep `allow` or append project `ask` after user rules (project `ask` must not downgrade user `deny`). `merge_max_session_tokens`/`merge_max_turn_secs` clamp budgets; project `0` cannot disable clock, and project alone cannot add a clock. Project `recovery_model` containing `:` drops silently.
- **Hooks:** caller-side trust (`load_hooks` takes `Some(path)` only when trusted); never add implicit trust prompt. `HookReport::reason()` can be non-empty for `Pass` — do not treat as a block. Keep new hook data in `HookDetail` or `#[serde(default)]` fields on `HookFired`.
- **Metadata & CLI flags:** model metadata lives in `ProviderCatalog` (`ModelInfo`), never `HarnessConfig`; bundled prices come only from models.dev. `-p` is `--provider` (not prompt); `--json` requires `--prompt`/`--print`.
- **Session persistence:** approval precedence `--mode` > stored session mode > `settings.approval_mode` > `ask`. Model precedence explicit `--provider`/`--model` (`MEERAI_PROVIDER`/`MEERAI_MODEL`/agent) > stored session provider/model > user settings > provider default. `/mode` persists via `SetPermissionMode`; model switches via `persist_model`. Forks, `/btw`, and subagents inherit source provider/model.
- **Headless exits:** tool approval fails fast (exit `2`, `--mode` hint); Spend approval prints preview + `max_session_tokens`/subagent `max_tokens` remedies, declines, exits `1` (`Failed { Budget }`); ACP permissions decline; `Completed` = `0`; others = `1`.

### 2.4 Turn loop and context engine

Implementation invariants for [harness-spec.md](harness-spec.md) §§2.2–2.7.

#### Projection and prompt

- Wire contracts (`AgentEvent`, `SessionItem`, `ItemDelta`, `SessionEvent`, id newtypes): update all consumers and replay paths together. Keep adjacent serde tagging (`tag = "type", content = "data"`) on `ItemDelta`/`AgentCommand`/`ContentBlock`.
- `session.derive_messages` borrows event slice (no clone), sorts/merges `shadowed_ranges` for binary search (`is_shadowed`), tracks pins in `HashSet`. `chat_history` is a mirror only. `request_messages` caches by `(event_count, policy)` (invalidated on `set_harness`, `reload_config`, `reset`). Static schemas (`CodeTools`, `LspToolset`, `WebTools`, `SearchAsCodeToolset`) cache in `OnceLock`; `tool_schema_cache` skips redundant `genai` conversions; `step_index > 0` appends new MCP tools without busting earlier prefixes.
- Prompt images store once in `session_blobs` (`image-<sha256>.<ext>` via `Session::put_image`); messages log `ContentBlock::Image` refs. `derive_messages` caches base64 per session (missing blob → text notice). Forks/`memory_fork` copy referenced image blobs. Estimate: `IMAGE_TOKEN_ESTIMATE`/image.
- `context.prompt_caching` applies `CacheControl::Ephemeral` + `apply_rolling_cache_breakpoints` on last two `User`/`Tool` messages per step and same-model compaction.
- System prompt: `base_system_prompt()` + `Workspace root:` + `--system` + root `AGENTS.md`/`.meerai/instructions.md` (32 KiB/file, 64 KiB block) via `ChatRequest::with_system`; scoped `AGENTS.md` (16 KiB, max 8/turn) as `RuntimeContext` user messages. All text lives in `crates/meerai-core/src/prompt.rs` (linted). `Active model:` appends bare model id (no adapter prefix) at request time (`set_model` refreshes). Startup `--skill`/`--agent` append to system prompt; TUI apply commands emit System messages at next step.
- `ProjectionPolicy`: `strip_ephemera`, `prune_reasoning` (`reasoning_pruning`), `verbatim_window_turns`, `clear_old_tool_results` (default true), `clear_epoch_turns` (default 1), `include_system_messages` (harness sets false), `pinned_turns` (persisted via `ContextTurnPinned`). Never clear at log write.
- Compaction: same-model reuses parent system/tools/history + `SUMMARY_INSTRUCTION` as last user message; distinct `summarizer_model` uses standalone transcript with clearing disabled. Pressure: ≤ 2/turn, ≤ 1/step, balanced `StepEnded` fallback. `run_compaction -> Result<bool, TurnError>` (`Ok(false)` skipped); `ContextOverflow` retries once only on `Ok(true)`.
- `AssistantMessage.call_signatures`: index-aligned with `tool_calls` (`#[serde(default)]`, skipped when all `None`); `turn.rs` captures and back-fills; `derive_messages` restores `thought_signatures` (required by Gemini 2.5/3). Never send `None` for a stored signature.

#### Tool batch, breakers, and recovery

- Log `AssistantMessage` before running tools; every planned call logs a `ToolResult`. Post-tool notes (interceptors, hooks, repair hints, post-edit diagnostics, scoped `AGENTS.md`, breakers) batch into one `RuntimeContext` message after the last `ToolResult`.
- `collect_stream` merges streamed chunks with captured calls (later replaces partial; captured fills missing thought signature).
- **Breakers (all reset per turn, `clear_rewind_state`, and `reset`):**
  - `FailureTracker`: per-tool streaks + 16-entry sliding window, normalized (whitespace, hex, numbers); `record_success` clears only that tool's streak. Identical failing call: diagnose 3 / fail 4 (`LoopDetected`, `RepeatedToolFailure`). Same tool + same error, varying args: `RepeatedSameToolError` (4/5). Consecutive failing steps: `RepeatedFailingSteps` (5/6).
  - `NoProgress` (`no_progress_fail_steps`, default 12, min 3; diagnostic at 2/3): counts unproductive edits (`code-edit_file`/`code-write_file` with no diff) and failed/unproductive `Execute`/`External` calls; resets on file diff, mutating delegation, non-file `Write`, or successful external action; disabled in `plan`/no mutating tools.
  - `RepeatedRead`: diagnose 4 / fail 6 (`REPEATED_READ_DIAGNOSTIC_COUNT`/`FAIL_COUNT`), canonical JSON args + outcome hash (changing output resets count to 1); exempt: `loop-status`, `hub-observe`, `hub-follow`, `lsp-get_diagnostics`, `studio-check_worker`, `studio-list_board`, `studio-list_services`.
  - `ReadOnlyDrift`: `read_only_drift_fail_steps` default 40 (diagnose 24), `redundant_read_fail_steps` default 10 (diagnose 6); min 3, tighten-only, exempt in `plan`. `ReadTracker` distinguishes novel reads (new target key including `include`/`glob`, `exclude`, `output_mode`, `context_lines`/`C`, `depth`/`max_depth`, and scalar filters; changed outcome hash; or ≤ 16 paginated chunks) from redundant re-reads.
  - `BatchCycleTracker`: runs post-execution over a 16-step coerced canonical window with FNV-1a outcome hashing (volatile JSON timestamp/timing keys stripped), workspace-epoch reset on file edits or `workspace-cd`, and defers `ReadOnly`/`Polling`/all-failing batches. Same-outcome mutating repeats diagnose 3 / fail 4 (interleaved window 4/5); varying-outcome repeats diagnose 5 / fail 7; period-2..=4 mutating oscillations diagnose 3 / fail 4 (polling entries require matching outcome). Emits `RepeatedToolCall` / `OscillatingToolCall` (`RepeatedIdenticalEdit` for file-edit batches) with tool-named `RuntimeContext` notices after `ToolResult`.
  - `StreamRepetitionDetector` (`multi_turn_agent/repetition.rs`): 8 KiB rolling tail checked every 64 bytes on text + reasoning (exact suffix periods [2× in fences], digit-normalized 10+ line loops, fuzzy Jaccard ≥ 0.60, 5-gram diversity ≤ 22% over 800 chars with ≤ 15% second-half novelty). Hit aborts stream, emits `ItemDiscarded`, retries once with `STREAM_REPETITION_NOTICE`, fails on 2nd hit. `ToollessStepRepetitionTracker` fails after 3 similar tool-less replies.
  - Tool retries (`run_tool_from`): `EffectClass::Read` only; `timeout_ms == Some(0)` means no timeout.
- **Healing:** `Session::open_inner` runs `heal_dangling_tool_calls`, closes open turns (`Interrupted`) and compactions (`Failed`). `run_turn` heals after `TurnEnded` on both success and failure. Idempotent; skips rewound/compacted ranges; read paths use `Session::load_events` (never `Session::open`).
- **Timeouts & retries:** `max_turn_secs` default 1800 (`0` disables; idle deadline reset by stream events/steps, pauses human waits; children get remaining − 5 s, min 1 s). Provider retries: 3 attempts, 250/500 ms + ≤ 50% jitter, status-classified (408/409/425/429 & 5xx transient; other 4xx permanent; blocklist fallback), wait capped to `clock.remaining()`. Stream: 120 s header / 120 s per-chunk read (heartbeats reset). Mid-stream fail after content emits `ItemDiscarded` and retries (nothing partial logged). Non-zero `completion_tokens` with empty content = normal end; zero = `EmptyStream` diagnostic. `content_filter`/`max_tokens`/`stop_sequence` = non-retryable error; captured reasoning counts as content.
- **Recovery & follow-ups:** `MAX_RECOVERY_ATTEMPTS = 1` cumulative per explicit user prompt (`prompt_started` wall clock also cumulative across `loop_auto_continue`). `follow_up_turn` triggers only on `TurnStopKind::StepLimit` or `Ok` (`Completed`/`MaxTokens`). `context.recovery_model` overrides recovery turn only (session meta unchanged). Headless waits for `RecoveryStarted` and exits `0` on completion.
- **Spend & step budget:** Spend `Accept` adds 1 context window, `AcceptForSession` removes cap, `Decline` fails with `Budget`. Positive `max_steps_per_turn` gets `step_limit_continuations` (default 2, `0` for subagents); continuation logs `STEP_CONTINUE_NOTICE` (keeps tools), absolute final step logs `STEP_LIMIT_NOTICE` (strips tools).
- **Telemetry:**
  - `ContextBreakdown` (`AgentEvent::ContextUpdated` / `RegistryEventKind::ContextUpdated`): per-bucket tokens, watermark/headroom, spilled, cleared, pinned, verbatim, cached.
  - `TurnActivityTracker` (`AgentEvent::TurnActivityUpdated` / `ViewEvent::TurnActivityUpdated`): phases (`RoutingWait`, `LlmConnecting`, `LlmWaiting`, `LlmStreaming`, `LlmToolArgs`, `LlmRetrying`, `Compacting`, `WaitingApproval`, `WaitingQuestion`, `RunningTools`, `RunningHook`), cumulative durations/counts, wire-level SSE `WireFrameSink`/`StreamProbe`, 5 s steady-stream heartbeat, last retry error.
  - `LoopUpdated` (live `AgentEvent` + durable `SessionEvent` at turn end; restored by `meerai_session::last_loop`), `LoopContinued`.
  - `AutoApproved { tool, effect }`: emitted once per turn in `auto` mode for silent `Execute`/`External` calls with no matching rule (`read`/`write` silent; `ask` never emits).
- **Lazy tools, routing, memory, history, manual subagents:**
  - `meerai_core::LazyToolset`: wraps toolsets > 800 tokens (Hub manager, MCP auth) behind `<toolset>-load_tool` (`Read`, max 12 entries / 4,000 tokens; `contain()` checks loaded state).
  - `RoutingCoordinator`: global/per-provider semaphores (`max_concurrency`), USD ledger (`note_cost`, default route `max_cost_usd` → `ApprovalKind::Spend`), route `effort`/`max_tokens_per_turn` (explicit `summarizer_model` beats `compact` route).
  - `MemoryToolset` (`memory-{search,save,delete}`) + `MemoryCapture` (writes `Progress`/`Decision` post-compaction when `auto_memory` true) + `compose_system_prompt_with_memory` (`## Project memory`, screened, turn-stable).
  - `HistoryToolset` (`history-{search,get}`, `Read`): reads `session_events_fts` scoped to `project_root` (+ subdirs), `bm25`-ranked.
  - `SpawnSubagent`/`CancelSubagent`: same `SubagentToolset` runtime with explicit `item_id`, parent-clamped mode/tools/caps; `ItemDelta::SubagentProgress` streams progress.

#### Extension points

- Extend the loop via `meerai_agents::intercept` (never branch in `turn.rs`): `before_step` (`StepAction::Stop`), async `before_tool` (returns `SessionEvent`s), `after_tool` (post-redaction/post-spill, optional note), `turn_stopping` (only when no tool calls; bounded by clock/tokens/steps; `Stop` hook runs until it blocks once).
- Built-ins: `CheckpointInterceptor` (`before_tool`, Write-effect only; atomic rollback in `SnapshotStore::restore`), `LoopInterceptor` (`MAX_LOOP_ROUNDS = 24`/turn, `MAX_TOTAL_LOOP_ROUNDS = 96` monotonic; max 4 continuation turns; `loop-*` tools are `Read`).
- Hooks use `HookEngine` (separate from interceptors — awaits host processes outside the loop).

#### Session, approvals, and commands

- `AgentCommand` has `Rewind { turn_id, scope }` (no `Fork`/`Revert`; no `RevertApplied` event). `Session::rewind` appends `RewindApplied { scope, restored, replaced }`. Capture excludes shell edits, external edits, gitignored files, symlinks, files > 2 MiB.
- `question-ask`: `QuestionAsked`/`AnswerQuestion` (`QuestionResolved`), no policy/grants, runs first in batch, excluded from subagents, headless auto-cancels.
- `Approve`: `AcceptForSession` (`a`) → Session grant; TUI `t` → `Accept` + `Some(Turn)`; `y`/Enter → `None`.
- `meerai_session::replay`: keeps user/steering, assistant text/reasoning, tool calls/results, questions/answers, compaction markers; skips system/runtime; unmatched → `Cancelled`; shadows rewound ranges, keeps compacted ranges + marker. `session_usage_from_events` seeds from last `UsageUpdated`. Without command channel, `Ask` auto-declines.

### 2.5 Tools, policy, and execution

#### Policy and workspace bounds

- Order: `plan` gate (non-Read & all `mcp` denied; non-read schemas omitted) → effective `deny` (default sensitive → user → agent, last match wins) → literal grants → remaining rules → tier defaults (`mcp` unmatched asks in both `ask` and `auto`).
- Outside-workspace access forces `Ask` unless covered by a session grant (`Toolset::grant_path_root`, cleared on reset/rewind).

#### Workspace switching

- Per-session root from `SessionMeta.cwd` (never launcher dir).
- `workspace-cd`: `EffectClass::External`, `PermissionAction::Read` on canonicalized `path` (reused for exec); handled in-loop beside `question-ask`.
- Carry queues per session and emits `RegistryEventKind::WorkspaceChanged` only after `TurnEndReason::Completed` (aborted turn drops it). Appends a system entry. Rewrites `SessionMeta.cwd`, closes old lock (`close_and_wait_session` / `POST /api/sessions/<id>/workspace`), reopens worker at new root via `SessionOpener::switch_workspace`. Never mutate `CliSessionHost.workspace_root`.

#### Tool names and arguments

- Runtime `code-<tool>`; policy strips `code-`/`code_`. Streamed calls adopt finalized `fn_arguments` from `StreamEnd.captured_tool_calls`, project via `tool_arguments_object` (always JSON object for Gemini `Struct` / Anthropic `tool_use.input`).
- `normalize_tool_arguments` (JSON-in-string unwrap, wrapper objects, max 64 levels) + `coerce_to_schema` (string num/bool, scalar→array, null strip). Aliases: `file`/`file_path`→`path`, `cmd`→`command`, `old_text`/`new_text`, `column`→`character`. `WrongArguments`/`InvalidFunctionName` not retried; repair hint logged.
- `edit_file` anchor repair: whitespace + `read_file` line prefix normalization (unique → apply with "Anchor repaired", ambiguous → line numbers, none → up to 3 closest lines).

#### Output handling

- `redact_run` runs before `screen_run`, spill, `ToolResult`, `ItemCompleted`, and model text (covers stdout/stderr/hint, `ToolOutput`, `FileChange` diffs; errors via `redact_text`). Original discarded; paths unredacted.
- Spill: `Success`/`Stopped` over budget (`code-read_file`, LSP, `sac`, `question-ask` exempt). Failure fails open.

#### Shell and environment

- `shell_safety::command_is_safe`: quote-aware split on `&&`, `;`, `|`; every segment must be an allowlisted read-only program (restricted `find`/`sort`/`date`/`sed`/`awk`/`git`/`rustup`/`command`). Rejects `||`, `&`, redirects, `$()`/`${}`, backticks, env prefixes, absolute paths, `..`, `~`, interpreter pipes. `rustup`: `show`/`toolchain list`/`toolchain show`/`target list`; `command`: `-v <prog>`. Auto-approves only when non-`plan`, `Ask`, and `matched_effect` is `None`.
- Unix `sh -c`, Windows `cmd /C`. `scrub_command_env` drops 56 named vars + 22 suffixes (incl. vault passphrases & path-pointers) for shell/`sac`/LSP. `sandbox.strict_env` allowlists before scrub. `run_command`: 1 MiB stream caps, Unix `RLIMIT_FSIZE` (1 GiB) / `RLIMIT_CORE` (0). `require_for_shell`/`require_for_scripts` fail closed on `HostWorld`.
- `SANDBOX_DENIED_HINT` triggers `ApprovalKind::SandboxEscape` → hidden `unsandboxed` rerun (`SandboxPolicy::Unrestricted`, same scrub). Never in `plan` or `require_for_shell`.
- LSP servers (`rust-analyzer`, `typescript-language-server --stdio`, `gopls`, `dart language-server --protocol=lsp`, `pyright-langserver --stdio`): env-scrubbed, outside `ExecutionWorld`, 15 s request timeout, stalled stdin write retires server, `read_frame` caps (64 headers, 8 KiB line, 16 MiB body).

### 2.6 ACP invariants

See [acp.md](acp.md). Traps:

- `session/load` replays before `Connected`; `AcpWorker` drains up to `Connected` (never process as new turn).
- `Session::fork` drops `harness`/`remote_session_id` (`AcpStart::New`) and zeroes inherited `Usage` fields in `AssistantMessage`/`AssistantAttempt`/`UsageUpdated`.
- `/btw` uses `Session::memory_fork` (healed prefix, forced `plan`, read-only tools, no hooks/memory/subagents/goal loop, no DB row).
- Adapter runs in process CWD (never mutate CWD globally).
- `plan` refuses `--acp`; other `--mode` ignored with warning; `SetPermissionMode` ignored. Worker handles only `SubmitPrompt`, `Cancel`, `Approve`, `Quit`. ACP calls are `EffectClass::External`; permissions advisory.

### 2.7 Security posture

Owned by [threat-model.md](threat-model.md). Implemented: path guards, sensitive blocks, `plan` hard read-only, approval gates, headless fail-fast, env scrub, best-effort redaction/screening, session perms, user retention, budgets, `ExecutionWorld` (+ `HostWorld` fallback), AEAD vault, `cargo-deny`, conditional signing. Hooks unsandboxed behind trust gate; ACP outside local policy. Gaps: operator signing secrets, Windows `HostWorld`, unsandboxed LSP.

## 3. Planned

Tracked by owning docs: incremental projection, stable prefix, MCP surfaces, and definition mapping ([harness-spec.md](harness-spec.md) §3), provider trait ([architecture.md](architecture.md) §2), M14 & ACP presets ([acp.md](acp.md) §3).

## 4. Reference: documentation map

Canonical fact ownership lives in [_template.md](_template.md) §4.

| Topic | File |
| --- | --- |
| Product behavior, milestones, backlog | [harness-spec.md](harness-spec.md) |
| Crate architecture and build surfaces | [architecture.md](architecture.md) |
| TUI design and keybindings | [tui-design.md](tui-design.md) |
| Desktop, daemon API, and archived browser UI | [desktop-and-remote-access.md](desktop-and-remote-access.md) |
| Hub engine and Agent/Hub profile split | [hub.md](hub.md) |
| Security controls and residual risk | [threat-model.md](threat-model.md) |
| ACP client and trust boundary | [acp.md](acp.md) |
| Working rules for agents | [../AGENTS.md](../AGENTS.md) |
