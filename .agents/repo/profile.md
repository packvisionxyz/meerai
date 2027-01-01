# Repository Profile — meerai (Pack Vision)

> Index for `.agents/skills/*`. Not a skill; not loaded automatically. `AGENTS.md` wins on
> conflict. Rules and pointers only — search the code or `docs/` for detail.

## 1. Snapshot

- Provider-agnostic terminal agent harness in Rust: modal TUI, headless CLI, browser companion
  (`daemon` feature), Hub engine inside `meerai daemon`.
- Workspace: `edition = "2024"`, toolchain `1.100.0`, `rust-version = "1.100"`, `max_width = 100`,
  Apache-2.0, `publish = false`.
- 21 crates in `crates/`, `meerai-cli` at the root, 1 dev tool in `tools/`, `meerai-desktop`
  (Flutter, outside the workspace).
- Milestones M1–M13 and M15 landed (`docs/harness-spec.md` §4.1); M14 and the OpenCode ACP preset
  are backlog.
- Data: `providers.yml`; optional `<root>/.meerai/settings.yml`; definitions in
  `~/.config/meerai/{agents,skills}`, trusted packs, and project `.meerai` → `.agents` → `.claude`;
  SQLite `$XDG_DATA_HOME/meerai/meerai.db` (`MEERAI_DB_PATH`).
- Local-first: outbound HTTPS to configured providers and an optional update check. No telemetry.

## 2. Layout

| Path | Holds |
| :--- | :--- |
| `crates/meerai-core/` | `Toolset`, `ToolOutput`/`ToolError`/`EffectClass`, `network`, prompt constants |
| `crates/meerai-macros/` | `#[tool]`, `#[derive(Toolset)]`, `insta` snapshots |
| `crates/meerai-store/` | SQLite, WAL + FTS5, schema v15, typed repos |
| `crates/meerai-session/` | `SessionEvent` log, projection, replay, fork/rewind, blobs, compaction |
| `crates/meerai-policy/` | `PolicyEngine`, `ApprovalMode`, grants, YAML rules |
| `crates/meerai-tools/` | `code-*` tools, path guards, `net_proxy`, `repo_map`, `lsp`, `search_as_code`, `web` |
| `crates/meerai-common/` | `jsonc`, `AppSettings`, project merge, definitions, hooks, packs, catalog, `secrets` |
| `crates/meerai-providers/` | genai client factory, AEAD `VaultSecretStore` |
| `crates/meerai-agents/` | `MultiTurnAgent`, `AgentHarness`, `AgentEvent`, interceptors, hooks, subagents, `acp-run`, redaction |
| `crates/meerai-skills/` | Built-in `goal`/`orchestrate`, `skill-load`, loop engine, `loop-*` tools |
| `crates/meerai-host/` | `SessionOpener`, `WorkspaceQuery`, `SessionRegistry`, host actions, diff/search/syntax/theme |
| `crates/meerai-hub/` | Hub engine: scheduler, budgets, locks, escalations, capabilities, vault, connectors |
| `crates/meerai-studio-core/` | Studio kernel, timeline, graph, diff, game/video/audio/design/dev/extended pure logic |
| `crates/meerai-studio-physics/` | Pure-Rust deterministic rigid-body solver (`.physics.json` parity with Rapier) |
| `crates/meerai-studio-render/` | GLB/OBJ turntable rasterizer, 3D metadata inspection, `naga` shader validator |
| `crates/meerai-studio/` | Studio runtime: projects, threads, board/CRs, watcher, workers, toolset, built-in skills |
| `crates/meerai-engine/` | Host/runtime composition; `RuntimeProfile::{Agent, Hub, Studio}` |
| `crates/meerai-protocol/` | Wasm-safe wire DTOs |
| `crates/meerai-daemon/` | Loopback/remote-ready HTTP/SSE API server (no embedded SPA) |
| `crates/meerai-client-core/` | Pure-Rust markdown AST, syntax highlighter, and slash-command helpers |
| `crates/meerai-commands/` | Single slash-command table for TUI and clients |
| `crates/meerai-tui/` | Modal TUI (`ui/`, `app/`), `input.rs` (`TextInput`), markdown |
| `crates/meerai-syntax/` | Tree-sitter highlighting + lexical fallback |
| `crates/meerai-acp/` | ACP client bridge, `AcpWorker` |
| `crates/meerai-mcp/` | MCP client on `rmcp` 3: `config`, `merge`, `client`, `toolset`, `budget`, `registry`, `setup`, `stderr` |
| `meerai-cli/` | `meerai` binary: flags, headless, `auth`/`config`/`sessions`/`tui`/`web`/`daemon` |
| `archive/` | Archived web SPA, `web-core`, `web-bindgen`, `build-web.py`, and Hub `board.rs` (excluded from workspace and CI) |
| `meerai-desktop/` | Flutter desktop app over `meerai daemon`; Rust C-ABI FFI bridge (`rust/`) with local PTY |
| `.meerai/agents/` | 7 workspace agents |
| `.agents/skills/` | 5 workspace skills + `.agents/templates/` |
| `.agents/repo/` | This profile, `patterns.md`, `infra.md` |
| `docs/` | 18 documents (§8) |
| `.github/workflows/` | `ci.yml`, `release.yml`, `release-desktop.yml`, `pages.yml`, `bump.yml`, `smoke.yml` |
| `site/` | Landing page + `install.sh` / `install.ps1` |

## 3. Commands

| Task | Command |
| :--- | :--- |
| Build / check | `cargo build --workspace`, `cargo check --workspace --all-targets` |
| Install | `make install` (`--features daemon`, headless API daemon) |
| Run | `make run` / `make run-web` (`ARGS="..."`) |
| Hot restart | `make dev` (`python3 scripts/dev.py`) |
| Format / lint | `cargo fmt --all`, `cargo clippy --workspace --all-targets` |
| Prompt lint | `make prompt-lint` (`cargo test -p meerai-core prompt::`) |
| Crate boundaries | `make crate-boundaries` (`python3 scripts/check-crate-boundaries.py`) |
| Test | `cargo test --workspace`; single: `cargo test -p meerai-macros test_snapshot` |
| Macro snapshots | `cargo insta test --review` or `INSTA_UPDATE=always cargo test -p meerai-macros` |
| Model catalog | `make sync-models` / `make models-check` |
| Reduced features | `cargo check -p meerai-cli --no-default-features`, `cargo check -p meerai-tui --no-default-features` |
| Local gate | `make verify` (= `make ci` = `crate-boundaries fmt-check lint prompt-lint test`) |
| Desktop | `make desktop-test`, `make run-desktop*`, `make package` |
| CI | `ci.yml`: `verify` (fmt, clippy, reduced-feature checks, tests), `audit` (`cargo-deny`), Flutter job. Docs/archive/site/`.agents`/`LICENSE`-only changes and release-bump pushes are skipped |
| Release / site | `release.yml` (3 web-enabled targets + GitHub Release), `pages.yml` (`site/`) |

Verify order is `fmt -> clippy -> test`. `meerai-core` sets `doctest = false`. Clippy is
warning-free. CI has no Windows runner.

## 4. Invariants

1. Stay a local harness + browser companion + single-operator daemon. No multi-user hosting, actor
   frameworks, or Dart deps in Rust crates.
2. Crates using `#[tool]`/`#[derive(Toolset)]` list `meerai-core`, `schemars`, `serde_json` as
   direct dependencies.
3. `#[derive(Toolset)]` generates a module-private `<Struct>Invoke` trait; the impl lives in the
   same module.
4. `schemars` 1.x (`= "1"`, locked 1.2.3); tool schemas use `SchemaSettings::draft07()`.
5. Runtime tool names are `"<toolset_snake>-<tool_snake>"`; coding tools are `code-*`.
6. `AgentEvent` and `SessionEvent` connect loop, TUI, headless NDJSON, and the log. Change them
   with every consumer and replay path in the same change.
7. Use adjacent serde tagging (`tag = "type", content = "data"`).
8. No `println!`/`eprintln!` progress output in library crates; emit `AgentEvent` instead.
9. No blocking sleeps in `async fn`; `BlobStore::put` runs through `spawn_blocking`.
10. Secrets live in the AEAD vault (`vault_secrets`, provider id as AAD); the DEK comes from the
    OS keychain or `MEERAI_VAULT_PASSPHRASE`. Fail closed; never write plaintext or log a key.
    Shell tool scrubs provider env vars. Redaction is best-effort.
11. `TerminalGuard` restores raw mode and the alternate screen in `Drop` and on panic.
12. `plan` is hard read-only before rules and grants; `auto` allows tier defaults but honors
    explicit `ask`/`deny`; `ask` keeps tier defaults.
13. `AcceptForSession` records a Session grant; `scope: Some(Turn)` comes from the TUI `t` key.
    Grant resources match literally; rule resources use globs.
14. Headless: tool approval fails fast with exit `2`; declined spend approval exits `1`; completed
    is `0`.
15. Session dirs `0700`, files `0600` (Unix). Provider/model/approval mode are per session.
    `sessions prune` is manual; `sessions.auto_prune_days` opts into startup pruning. Startup drops
    empty sessions older than six hours; a plain TUI start reuses the remembered empty session.
16. `.env` loads only with `MEERAI_LOAD_DOTENV=1|true|yes` or `--env-file <PATH>`.
17. Project settings are tighten-only: `permissions` merge as project `ask` → user rules → `deny`;
    project `allow` is dropped; project `active_provider`/`active_model`/`providers`/
    `approval_mode`/`sessions` are ignored with a warning; `context` limits clamp to tighten.
18. `redact_run` runs right after a tool run, before spill, log, UI, or model delivery.
19. Replay uses `replay_from_events`; forks zero inherited usage counters; `/btw` uses
    `Session::memory_fork` (plan mode, no row, no usage). `Session::load_events` is read-only and
    never heals.
20. Security roadmap (M11) is landed: path guards, sensitive-file rules, `plan` read-only,
    approvals, env scrub, redaction, injection screening, session perms, retention, budgets, OS
    sandbox with host fallback, AEAD vault, `cargo-deny`, signing, `docs/threat-model.md`.
21. Agent/skill definitions are untrusted text: read-only discovery, higher source wins, sorted by
    id. Frontmatter `name`, `description`, `model`, `steps`, `mode`, `permissions`,
    `disable-model-invocation`; `permissions` tighten only. `skill-load` reads one file (16 KiB
    cap). Built-in skills `goal` and `orchestrate` share the `loop-*` tools and `LoopInterceptor`;
    `/loop` shows the state in both clients.
22. ACP is not a safety boundary: it bypasses `PolicyEngine`, grants, path guards, redaction, and
    `ExecutionWorld`; `plan` refuses `--acp`. `acp-run` delegates one task in a child session.
23. `AssistantMessage.call_signatures` is index-aligned with `tool_calls`; never zero a stored
    signature (Gemini needs them).
24. `Session::open_inner` heals dangling tool calls by appending one error `ToolResult`; healing
    never repeats and never happens at projection time.
25. `context.prompt_caching` (default true) sets ephemeral cache control per step; usage reports
    cache reads; pricing stays token-only.
26. Compaction stubs old tool results outside `verbatim_window_turns`; pressure compaction runs at
    most twice per turn and once per step; never clear at log-write time.
27. No-progress breaker: warns at 8 write steps without a change, fails at 12; read-only steps do
    not count; disabled in `plan` and with no write tool.
28. One recovery turn per failure streak, queued by the worker, not in read-only or headless paths.
29. Retry classification uses the HTTP status first (408/409/425/429/5xx transient), message
    blocklist as fallback; never log or project partial stream text.
30. A delegated child gets the parent's remaining deadline minus 5 s (1 s minimum); requested
    `max_tokens` floors at 50,000 before clamping.
31. No step cap by default (`max_steps_per_turn = 0`); continuations log a notice and keep tools;
    subagents get `step_limit_continuations = 0`.
32. `meerai_host::parse_host_action`/`execute_host_action` is the single implementation of the
    host commands; both clients dispatch through it.
33. `ContextBreakdown` is emitted per step and after compaction, stored, and rebroadcast as
    `ContextUpdated`; pinned turns persist as `ContextTurnPinned`.
34. `MemoryToolset` is the only model-facing writer of `project_memories`; `MemoryCapture` runs
    only with `auto_memory`.
35. Vault key source never switches after init; a missing key needs `meerai auth reset-vault`.
36. Every user-facing command gets a panel or modal in both clients; destructive flows confirm the
    same way in both.
37. TUI `ActiveModal::{Context, Memory, Routing, Packs, SubagentSpawn}` and the browser
    `WorkspacePanel` read the same host data and send the same actions.
38. Both clients parse the same `comrak` extension set; soft breaks are line breaks in both.
39. `ModelInfo.effort_levels`: absent = unknown (all tiers), `Some([])` = no reasoning effort, a
    non-empty set gates the tier; a tier clamps down. Never hand-edit `models.yml`.
40. Every request resolves its own provider; `RuntimeProviderState.active_provider` is a UI default
    only and is never read to authenticate or route.
41. `web-fetch` allows http/https only, rejects userinfo, re-checks the address guard per redirect,
    and refuses private/loopback/link-local/CGNAT addresses after DNS.
42. Browser type ladder: body `text-sm`, trace `text-md`, headers `text-xs`, labels `text-2xs`,
    `text-3xs` for uppercase group labels; markdown internals use `em`; composer is `text-base`
    below `sm`.

## 5. Patterns

Canonical shapes and file references: [`patterns.md`](patterns.md).

| Layer | Seam |
| :--- | :--- |
| Provider | one `genai` client per provider (`build_genai_client_for`) |
| Toolset | `#[derive(Toolset)]` + same-module `Invoke` impl, or hand-written `impl Toolset` |
| Config | `AppSettings` + `find_project_root` + tighten-only project merge |
| Definitions | `load_definitions` → `.meerai` → `.agents` → `.claude`, built-ins merged |
| Session | `Session::append` + `derive_messages`; replay via `replay_from_events` |
| Policy | `PolicyEngine::decide` + `ApprovalMode` + grants |
| Loop | `Interceptor` chain (`before_step`, `before_tool`, `after_tool`, `turn_stopping`) |
| Hooks | `HookEngine` (not interceptors), trust gate in `meerai-cli` |
| MCP | `McpRegistry` + `McpToolset`, `mcp__<server>__<tool>` on `PermissionAction::Mcp` |
| UI | `ActiveModal` (TUI) and `WorkspacePanel` (browser) over shared host data |

## 6. Generated paths

- `crates/meerai-macros/src/tool/snapshots/` — `insta` snapshots; regenerate, do not hand-edit.
- `crates/meerai-common/models.yml` — generated by `scripts/sync-models.py`; regenerate and commit.
- `target/` — build artifacts.

## 7. Verification

Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`, and the tests for the
crates you touched; `make verify` covers the whole gate.

| Touched | Extra gate |
| :--- | :--- |
| `meerai-core` | `cargo test -p meerai-core` (includes prompt lint) |
| `meerai-macros` | `cargo test -p meerai-macros` |
| `meerai-client-core` | `cargo test -p meerai-client-core` |
| `meerai-daemon` | `cargo test -p meerai-daemon` |
| `meerai-cli` | `cargo test -p meerai-cli`, `cargo check -p meerai-cli --no-default-features` |
| `meerai-acp` | `cargo test -p meerai-acp`; live tests are `--ignored` |
| `meerai-desktop` | `make desktop-test` |
| Any other crate | `cargo test -p <crate>` |

Caveats: CI runs on `ubuntu-24.04` only; `meerai-core` has `doctest = false`; TUI tests use
`TestBackend`; no live-provider smoke test in CI.

## 8. Docs

12 files in `docs/`, all following `docs/_template.md`. Update the owning doc with the behavior.
`AGENTS.md` stays rules-only because it is injected into the system prompt.

Spec & security: `harness-spec.md` (includes token efficiency and prompt registry),
`harness-internals.md`, `architecture.md`, `threat-model.md` (includes SQLite vault control plane
and LLM proxy/VPN guide). Clients: `tui-design.md`, `desktop-and-remote-access.md` (includes daemon
API and archived browser SPA), `design-tokens.md`, `acp.md`. Hub: `hub.md` (includes Agent vs. Hub,
autonomy skeleton, delegation hardening, UI revamp, and Desktop v2), `hub-connectors.md`. Studio:
`studio.md` (includes workers, multi-repo, and history retention). Template: `_template.md`.

## 9. Infra

- CI `.github/workflows/ci.yml` (§3). `release.yml` derives the tag from
  `[workspace.package] version`, blocks artifacts on mismatch, skips a released version, builds 3
  web-enabled targets, publishes the GitHub Release. `release-desktop.yml` uses SwiftPM on macOS.
  `pages.yml` deploys `site/` to `meerai.packvision.xyz`.
- No IaC, containers, or self-hosted runners. Signing secrets are operator-configured; without
  them archives publish unsigned.
- Detail: [`infra.md`](infra.md).

## 10. Domain

- Personas: terminal developer (TUI or headless) and harness/tool author (`Toolset`).
- Glossary: `Toolset` (schemas + effects + invoke), `ToolOutput::{Text, Fail, Stop}`,
  `SessionEvent` (durable log), `AgentEvent` (item stream), `ApprovalMode` (`plan|ask|auto`),
  `EffectClass` (`read|write|execute|external`).
- No entitlement gating; model access comes from user-supplied provider keys.

## 11. Frozen decisions

§4.1–4.42 are frozen. The remaining decisions:

- Headless flags `--prompt`/`--print`, `--json`, `--continue`, `--resume <ID>`, `--env-file`;
  `-p`/`--provider`, `-m`/`--model`, `-V`/`--version` keep their meaning. Resume without
  `--prompt` opens the TUI and replays.
- Rewind only: the TUI sends `RewindScope::Both`; `Session::rewind` appends one `RewindApplied`.
  Capture is before write-class tools only; shell edits, gitignored files, symlinks, and files
  over 2 MiB are not restored.
- `/reset` appends one `ConversationReset` shadowing up to the newest `SystemMessage`; nothing is
  deleted. `/clear` is view-only.
- `meerai_commands::COMMANDS` is the single command table; a TUI test fails when a listed command
  has no dispatch arm.
- `question-ask` is read-classified, runs before the batch, records no grant, and is not registered
  for subagents; headless auto-cancels.
- `auto` mode emits `AgentEvent::AutoApproved` once per turn for unmatched Execute/External tools.
- Loop: `CheckpointInterceptor` captures checkpoints; the `LoopHandle` is on the main agent only;
  the worker owns across-turn continuation.
- Hooks: user `<config-dir>/hooks.json`; project `.meerai/hooks.json` only when trusted
  (`MEERAI_TRUST_PROJECT_HOOKS`, `hooks.trust_project`, `hooks.trusted_projects`). 10 s default
  timeout (60 s max), fail open unless `fail_closed`, cannot loosen `plan` or explicit rules, run
  outside `ExecutionWorld`.
- Sandbox escape: a write-denial marker asks `ApprovalKind::SandboxEscape`; never set the hidden
  `unsandboxed` flag from model input, in `plan`, or with `sandbox.require_for_shell`.
- Build surfaces: `meerai-tui` defaults `update`, `meerai-cli` defaults `tui`;
  `--no-default-features` drops ratatui, git2, comrak, and the TUI crate.
- TUI depends on `WorkspaceQuery`, never on `meerai-tools`. All TUI text fields use `TextInput`
  via `handle_text_key`; the browser uses `Textarea`.
- Diff modal: `s` stages, `u` unstages; browser uses `POST /api/workspace/stage`.
- Running work: statusline `N agents` / `N shells` open `ActiveModal::Runs`; shells are concurrent.
- `subagent-run`/`acp-run` accept an optional `name`, carried to both UIs and read from the
  recorded arguments on replay.
- Session titles: first user prompt, one line, 80 chars. `context.summarizer_model` overrides the
  compaction model.
- Prompt composition: base prompt + `Workspace root:` + optional `--system` + root `AGENTS.md` +
  `.meerai/instructions.md` (32 KiB/file, 64 KiB block); scoped `AGENTS.md` per touched directory
  (16 KiB, max 8 files); `Active model:` line appended per request.
- OpenAI plan usage uses the Sign in with ChatGPT OSS flow (`api.openai.com/v1/responses`), not
  the Codex backend; plan requests force `store:false`, `stream:true`, `instructions`, and omit
  `temperature` and cache retention.
- Windows: `cmd /C` shell, x64 only, no file-mode enforcement.
- Sampling tiers: `context.effort` = `low` 0.00, `medium` 0.20 (default), `high` 0.50,
  `extrahigh` 0.70, `max` 0.90; sets temperature when unset and the reasoning hint; both clients
  show the real value; `/effort` in both.
- Activity digests fold each run of thoughts/tools/subagents before the following visible message.
- Stale model ids are removable in both clients (`ctrl+d` in the TUI picker, `Forget` badge in the
  browser via `UpdateSettingsRequest.forget_model`).
- Hub is an integrated mode of `meerai daemon` mounted at `/api/hub/`; no `meerai hub` or
  `meerai serve`. Agent and Hub profiles isolate config dirs, data dirs, vaults, and stores.
  `meerai-tui` keeps zero hub code.
- Hub vs. Studio boundary: Hub (`meerai-hub`, `/api/hub/*`, `hub_*`) owns background
  autonomous operations (schedules, webhooks, connectors, inbox); Studio (`meerai-studio*`,
  `/api/studio/*`, `studio_*`, see `docs/studio.md`) owns interactive creative and AI
  production. Enforce mutual `FORBID` between `meerai-hub` and `meerai-studio*`; never add Studio
  features to Hub or Hub features to Studio. Put shared plumbing in neutral lower crates.
- Hub settings live in the Hub `Settings` tab (`Workspace`, `Orchestrator`, `Providers & models`,
  `Appearance`); Hub never reads Agent provider state.
- `validate_state_changing_with_method` requires JSON content type only for `POST`/`PUT`/`PATCH`;
  `DELETE` keeps Origin/Host checks only.
- Hub composer has no maintenance chrome: `/compact`, `/cancel`, `/mode`, `/model`, `/rewind`,
  `/new`, `/delete`, `/help` are slash commands. `/new` uses `RunNowRequest.new_thread`; internal
  wake-ups use the `hub-ops` thread, which webhooks reject. `/delete` confirms via
  `HubConfirmAction::DeleteThread`. Rewind is the only truncation.
- Hub model picker is Hub-scoped (`ModelScope`, `state::model_scope`, `state::use_model_choice`);
  effort/temperature use `POST /api/hub/sessions/{id}/sampling`; `HubRunner::set_session_model`
  rewrites the `sessions` row.
- An agent's provider/model is the source of truth for its live threads: `HubRunner::update_agent`
  pushes to live threads via `resolve_model_selection` + `SessionRegistry::set_model`.

## 12. Recon pointers

| Question | Start |
| :--- | :--- |
| Tool model | `crates/meerai-core/src/tools.rs` |
| Providers, auth, vault | `crates/meerai-providers/src/providers.rs`, `crates/meerai-providers/src/secrets/vault.rs` |
| Config and project merge | `crates/meerai-common/src/settings.rs` |
| Definitions and skills | `crates/meerai-common/src/definitions.rs`, `crates/meerai-skills/src/builtin.rs`, `crates/meerai-engine/src/toolsets.rs` |
| Session log, replay, fork | `crates/meerai-session/src/{session.rs,projection.rs,replay.rs}`, `crates/meerai-session/src/session/fork.rs` |
| Policy | `crates/meerai-policy/src/engine.rs` |
| Agent loop and harness | `crates/meerai-agents/src/multi_turn_agent/`, `harness.rs`, `events.rs` |
| Prompt composition | `crates/meerai-core/src/prompt.rs`, `crates/meerai-agents/src/prompt.rs`, `crates/meerai-agents/src/multi_turn_agent/instructions.rs` |
| Hooks | `crates/meerai-common/src/hooks.rs`, `crates/meerai-agents/src/hooks.rs` |
| MCP | `crates/meerai-mcp/src/`, `crates/meerai-engine/src/host.rs`, `crates/meerai-engine/src/host/opener.rs` |
| ACP | `crates/meerai-acp/src/`, `crates/meerai-agents/src/acp_subagent.rs`, `docs/acp.md` |
| TUI | `crates/meerai-tui/src/app/`, `ui/`, `input.rs` |
| CLI | `meerai-cli/src/{cli.rs,main.rs,sessions_cmd.rs,headless.rs}` |
| Web server and client | `crates/meerai-daemon/src/server.rs`, `archive/web-app/`, `docs/desktop-and-remote-access.md` |
| Hub | `crates/meerai-hub/src/`, `crates/meerai-engine/src/hub.rs`, `docs/hub.md` |
| Spec and plan | `docs/harness-spec.md` §4.1, `docs/architecture.md` |
