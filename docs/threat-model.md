# meerai Threat Model

Assets, trust boundaries, attacker-controlled inputs, implemented controls, SQLite vault control plane, native LLM VPN/proxy routing, and explicit residual risks for `meerai`.

| | |
| --- | --- |
| **Status** | Verified against the tree (base 2026-12-07; §2.18 & VPN routing 2026-12-15; SQLite vault control plane Phase 5 2026-11-20). Live VPN qualification planned ([§3.1](#31-live-vpn-qualification)). |
| **Audience** | Security reviewers, operators, contributors |
| **Scope** | All crates; SQLite vault & control plane; native LLM proxy/WireGuard; CI and release packaging (`.github/workflows/`, `deny.toml`) |
| **Related** | [harness-spec.md](harness-spec.md) · [architecture.md](architecture.md) · [acp.md](acp.md) · [harness-internals.md](harness-internals.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [hub.md](hub.md) · [tui-design.md](tui-design.md) · [Setup](../README.md#require-a-local-proxy-or-wireguard-tunnel-for-llm-requests) |

## 1. Overview

Layered defenses: deterministic policy/approval gates, in-process path guards, best-effort OS sandboxing, secret scrubbing and redaction, AEAD vault storage on embedded SQLite, heuristic injection screening, optional native LLM proxy/WireGuard isolation, and bounded budgets. No single layer is a guarantee ([§5](#5-residual-risks-and-non-guarantees)). External extensions (hooks, ACP backends, MCP servers) run outside harness policy enforcement and are never security boundaries.

## 2. Implemented controls

### 2.1 Policy engine and approval gates

`PolicyEngine` (`meerai-policy/src/engine.rs`) evaluates every tool call in strict order:

1. **`plan` gate:** denies non-`Read` effects and every `mcp` call (even with `readOnlyHint`); omits non-read tool schemas. No rule or grant can loosen `plan`.
2. **Effective deny:** matching `deny` rule outranks grants.
3. **Grants:** literal (glob-escaped) resources recorded only via explicit approval (`t` = Turn, cleared at turn end; `a` = Session, cleared on reset/rewind). `AcceptOnce` grants a single call and revokes immediately after. Outranks `allow`/`ask`, never `deny`.
4. **Rules:** ordered `action/resource/effect` (last match wins) over default sensitive → user → agent rules. Actions: `read`, `edit`, `shell`, `subagent`, `webfetch`, `external_directory`, `mcp`. Patterns without `/` match basename at any depth; patterns with `/` match workspace-relative path. Explicit `external_directory` rules match outside-workspace targets; wildcard `*` allows do not bypass outside-workspace prompts.
5. **Tier defaults:** `ask` allows `Read`, asks on `Write`/`Execute`/`External`. `auto` allows tier defaults; explicit `ask`/`deny` still win. Unmatched `mcp` calls ask in both modes.

- `Ask` emits `ApprovalRequested`; `deny` refusals offer no approval prompt.
- Outside-workspace access forces approval unless covered by an explicit `external_directory` rule or user-configured `external_dirs` / `--add-dir` / `--add-dir-rw` (ignored in project `.meerai/settings.yml`).
- Hub `UpdatePolicy` replaces active toolset and sandbox roots together so revoked dirs never persist in `code-shell` or sibling toolsets.
- Headless: tool approvals fail fast (exit `2`); Spend and external-agent approvals decline (Spend exits `1`).
- **Default sensitive-file rules** (`PolicyEngine::default_sensitive_rules` + `is_sensitive_path` in `meerai-tools/src/code/paths.rs`): denies `.env*` (exempt: `.env.example`, `.sample`, `.template`), `.pem`/`.key`/`.p12`/`.pfx`/`.jks`/`.keystore`, SSH private material, `.aws/credentials`, `.docker/config.json`, `.kube/config`, `.netrc`/`_netrc`/`.npmrc`/`.pypirc`/`auth.json`/`credentials*`/`.htpasswd`, and non-source `*secret*`/`*credential*` filenames. `.md`/`.txt` names matching `*secret*`/`*credential*` are blocked unless under `docs/`, `doc/`, `documentation/`, or `notes/`, or containing `readme`, `guide`, `example`, `template`, `sample`, `flow`, `doc`. Policy denies `credentials.txt`, `credentials.md`, and `*secret*.txt`.

### 2.2 Path guards

`resolve_for_read`/`resolve_for_write` canonicalize targets (nearest existing ancestor for new files) and confine reads/writes to workspace plus active readable/writable roots. `AcceptOnce`, turn/session grants, and Hub live policy updates replace roots across `CodeTools`, `LspToolset`, and `CustomWorkspaceToolset` immediately. In-process policy checks only, not a kernel boundary.

### 2.3 OS sandbox (`ExecutionWorld`)

`meerai-tools/src/world.rs`, wired by `meerai-engine`. `code-shell` uses `WorkspaceWrite`; `sac-run_script` uses `ReadOnly`; both default to `NetworkPolicy::Deny` unless widened by user `sandbox.network` (tighten-only from project config) or Hub capabilities (always `Deny` in `plan` and `readonly` profiles).

- **macOS (`SeatbeltWorld`, `/usr/bin/sandbox-exec`):** reads all except masked sensitive paths; writes only to workspace, writable roots, and temp (`/dev/null` in `ReadOnly`); sets `GIT_CONFIG_GLOBAL=/dev/null` so `git` works while `~/.gitconfig` and `~/.config/git` stay masked. `AllowHosts` permits only `(allow system-socket)` + `(allow network-outbound (remote tcp "localhost:<port>"))`.
- **Linux (`BubblewrapWorld`, `bwrap`):** `--ro-bind / /`, `--dev`, `--proc`, `--tmpfs /tmp`, `--bind` per writable root, `--unshare-net` on `Deny`, `--die-with-parent`. On `AllowHosts`, `--unshare-net` is omitted so the child reaches the loopback proxy via `HTTP_PROXY`/`HTTPS_PROXY` (proxy-bypassing clients are not kernel-blocked on Linux).
- **Allowlist proxy (`AllowlistProxy`, `meerai-tools/src/net_proxy.rs`):** ephemeral `127.0.0.1:0` HTTP/CONNECT proxy with 24-byte random `Basic` auth (`http://meerai:<token>@127.0.0.1:<port>`), injected via `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` (`NO_PROXY` cleared). Constant-time `Proxy-Authorization` check (`subtle::ConstantTimeEq`, `407` on mismatch); plain HTTP strips `Proxy-Authorization`, normalizes `Host`, and rejects conflicting `Transfer-Encoding`/`Content-Length` (`400`). Entries are anchored (`^(?:...)$`) case-insensitive regexes against `host` or `host:port`. Rejects localhost, private, link-local, CGNAT, benchmark, TEST-NET, reserved IPv4/IPv6 (NAT64, 6to4, Teredo, documentation, site-local), and `.local`/`.localhost` before and after DNS resolution (`is_blocked_ip`), pins connections to the validated IP, and closes active tunnels on drop.
- **Sensitive-path masking:** denies reads (and writes in `WorkspaceWrite`) on `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`, `~/.docker`, `~/.config/gh`, `~/.config/gcloud`, `~/.azure`, `~/.config/op`, `~/.config/helm`, `~/.config/git`, `~/.config/hub`, `~/.config/heroku`, `~/.config/vercel`, `~/.config/netlify`, `~/.config/wrangler`, `~/.config/fly`, `~/.config/doctl`, `~/.config/terraform`, `~/.terraform.d`, `~/.config/rclone`, `~/.config/restic`, `~/.config/borg`, `~/.config/age`, `~/.config/sops`, `~/.config/1password`, `~/.config/Bitwarden`, `~/.config/Code`, `~/.config/google-chrome`, `~/.config/Signal`, `~/.config/Slack`, `~/.config/discord`, `~/.password-store`, `~/.local/share/keyrings`, `~/.mozilla`, `~/.cache/meerai`, `Library/Keychains`, `.netrc`, `_netrc`, `.npmrc`, `.pypirc`, `.git-credentials`, `.gitconfig`, `.bash_history`, `.zsh_history`, `.cargo/credentials`, `.cargo/credentials.toml`, `.gem/credentials`, `.m2/settings.xml`, `.pgpass`, `.my.cnf`, meerai config/data dirs, and bounded workspace sensitive files (`is_sensitive_path`, depth ≤ 8, max 1024 files, including gitignored `.env*`). bwrap masks with `--tmpfs`/`--ro-bind /dev/null` after `--bind`.
- **Fallback:** `HostWorld` (path guards only + startup warning) if probe fails or `MEERAI_DISABLE_SANDBOX` is set; `sandbox.require_for_shell`/`require_for_scripts` fail closed. CLI always injects a detected world; library embedders without one get warning-carrying `HostWorld` (§5.3).
- **Limits & env:** stdout/stderr capped at 1 MiB/stream; Unix `pre_exec` sets `RLIMIT_FSIZE` (1 GiB) and `RLIMIT_CORE` (0). `sandbox.strict_env` (tighten-only from project) allowlists `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `TMPDIR`, `PWD`, `LANG`, `LC_*`, then runs secret scrub.
- **Explicit escape:** write-denial marker in sandboxed `code-shell` offers one `ApprovalKind::SandboxEscape`; accepted rerun uses `SandboxPolicy::Unrestricted` with the same env scrub. Turn/session grants apply within scope. Never offered in `plan` or with `sandbox.require_for_shell`; hidden `unsandboxed` flag is omitted from the model schema.
- **Interpreter hardening:** `sac-run_script` runs `python3 -I -B`; Node adds `--permission` (or `--experimental-permission`) with `--allow-fs-read=<cwd>` when supported. Script `path` args pass `resolve_for_read`.

### 2.4 Secret handling

- **Environment scrub (`scrub_command_env`, `meerai-tools/src/code/shell.rs`):** drops 56 named vars (provider keys, `MEERAI_VAULT_PASSPHRASE`, `MEERAI_HUB_VAULT_PASSPHRASE`, `GITHUB_TOKEN`, `GH_TOKEN`, `GITLAB_TOKEN`, `NPM_TOKEN`, `PYPI_TOKEN`, `CARGO_REGISTRY_TOKEN`, `HF_TOKEN`, `VAULT_TOKEN`, `SLACK_TOKEN`, `DISCORD_TOKEN`, AWS keys, plus path-pointer vars `AWS_SHARED_CREDENTIALS_FILE`, `AWS_CONFIG_FILE`, `DOCKER_CONFIG`, `PGPASSFILE`, `NPM_CONFIG_USERCONFIG`, `GIT_CONFIG_GLOBAL`, `GIT_CONFIG_SYSTEM`, `NETRC`, `CURL_HOME`, `SSH_AUTH_SOCK`, `GIT_ASKPASS`) and 22 suffixes (`_API_KEY`, `_ACCESS_KEY`, `_API_TOKEN`, `_ACCESS_TOKEN`, `_AUTH_TOKEN`, `_SESSION_TOKEN`, `_REFRESH_TOKEN`, `_BEARER_TOKEN`, `_BOT_TOKEN`, `_SECRET`, `_SECRET_KEY`, `_CLIENT_SECRET`, `_PRIVATE_KEY`, `_PASSWORD`, `_PASSWD`, `_PASSPHRASE`, `_CREDENTIAL`, `_CREDENTIALS`), case-insensitively, plus caller-configured extras before spawning `shell`, `sac-run_script`, or LSP servers.
- **Redaction (`redact_run_with_secrets`/`redact_text_with_secrets`/`redact_text`, `meerai-agents/src/redact.rs`):** replaces matches with `[REDACTED:<kind>]` via three layers: (1) exact active Hub vault/connector secrets (≥ 8 chars, longest-first); (2) structural tokens (`sk-ant-`, `sk_live_`/`rk_live_`, `sk-`, `AIza`, `gh[pousr]_`/`github_pat_`, `AKIA`/`ASIA`, `xox*`, JWTs, case-insensitive `Bearer`, `Authorization`/API-key headers, URI userinfo `scheme://[user]:pass@`, sensitive query params, PEM private keys incl. alphanumeric labels); (3) contextual key/value assignments on sensitive stems (`*_api_key`, `*_token`, `*_secret`, `password`, `credentials`, etc.), skipping `$VAR`/`${VAR}` and ordinary identifiers. Applied to stdout/stderr/hint, `ToolOutput`, `FileChange` diffs, dispatch errors, and connector logs before spill/log/UI/model. Originals discarded; paths unredacted.
- **Credential storage (`VaultSecretStore`, `meerai-providers/src/secrets/vault.rs`, `meerai-providers/src/secrets.rs`):** encrypts `Credential::ApiKey` and `Credential::OAuth` (ChatGPT plan OAuth) with ChaCha20-Poly1305 (fresh 96-bit nonce, provider id as AAD) in SQLite `vault_secrets` under `BEGIN IMMEDIATE`. Single 256-bit DEK (`getrandom` + `Zeroizing`) lives in the OS keychain (service `meerai`, per-DB account `vault-master-key-v1-<id>`):
  - macOS: reads via `/usr/bin/security` and writes via `/usr/bin/security -i` over stdin (identifier-validated, zeroized; keeps secrets off argv/`ps`). Grant covers `/usr/bin/security`, not meerai — at-rest control only, not a same-user boundary (§5.7).
  - Linux: `secret-tool`.
  - Windows: `CredReadW` / `CredWriteW` / `CredDeleteW` / `CredFree` (`windows-sys`).
  - Headless fallback: when OS keychain is unavailable or `MEERAI_DISABLE_KEYCHAIN=1`, wraps DEK with Argon2id under `MEERAI_VAULT_PASSPHRASE` + per-DB salt in `meta`, failing closed (no plaintext downgrade, no keyfile fallback). Key source recorded in `meta` (`vault.key.v1`); missing key is terminal — restore or run confirmed `meerai auth reset-vault` (deletes ciphertext, creates new key).
  - `MemorySecretStore` stays in `meerai-client/src/secrets.rs` for tests. `list_providers`/`auth list` never print tokens. Resolution order: stored credential → configured `api_key` → catalog env vars. Supports `${VAR|default}` and `{env:VAR}`.

### 2.5 Injection screening

`screen_run`/`screen_untrusted_text` (`meerai-agents/src/screen.rs`) checks 10 static heuristics on tool output, repo instructions, and definitions: 5 override phrases (`ignore previous instructions`, `disregard prior instructions`, `forget previous instructions`, `override system prompt`, `new system instructions`) and 5 role markers (`<|im_start|>system`, `<|system|>`, `[INST]`, `### System:`, `<system-prompt>`). Wraps flagged text in `<untrusted_content>` with a warning header. Best-effort (§5.1).

### 2.6 Untrusted-input boundaries

- **Repo instructions (`compose_system_prompt`, `meerai-agents/src/prompt.rs`):** root `AGENTS.md` and `.meerai/instructions.md` (32 KiB/file, 64 KiB block, truncation markers) are screened before insertion. Scoped directory `AGENTS.md` (16 KiB, max 8/turn) inject as `RuntimeContext` user messages.
- **Agent/skill definitions (`load_definitions`, `meerai-common/src/definitions.rs`):** read-only project-root scan (`.meerai` → `.agents` → `.claude`; `.meerai` wins duplicates; symlinks skipped with warning; no copies). Supply prompt text plus subagent tighten-only `permissions` (`allow` dropped with warning; `tools`/`allowed-tools` ignored with warning). No tool/script/sandbox grant. Skill index screened and capped at 8 KiB; `skill-load` returns `SKILL.md` or one listed supporting file (no separators/symlinks, ≤ 16 KiB, stays inside skill dir). Explicit `--skill` capped at 16 KiB/def, 32 KiB total. Agent `model` containing `:` ignored.
- **Project config (`merge_project_settings`, `meerai-common/src/settings.rs`):** tighten-only — permissions merge `project ask → user → project deny` (`allow` dropped; invalid shape drops block); `context` clamps `max_session_tokens`/`max_turn_secs` (cannot raise cap, disable clock, or add clock user omitted); `sandbox` flags tighten-only; `active_provider`, `active_model`, `providers`, `routing`, `approval_mode`, `sessions`, `hooks` trust ignored with warnings; project `recovery_model` containing `:` dropped. Malformed file warns and is ignored.
- **Tool arguments:** lenient parser (`meerai-core/src/lenient.rs`) repairs/coerces to schemars draft-07 before execution. Invalid args return `ToolError::WrongArguments` without execution or retry.

### 2.7 Hooks

User (`~/.config/meerai/hooks.json`) and project (`<project-root>/.meerai/hooks.json`) shell hooks on 13 events: `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `PostToolUse`, `PostToolUseFailure`, `Stop`, `PreCompact`, `PostCompact`, `SubagentStart`, `SubagentStop`, `SessionEnd`, `TurnFailed`.

- **Trust gate:** project hooks require `MEERAI_TRUST_PROJECT_HOOKS=1|true|yes`, user `hooks.trust_project: true`, or canonical root in user `hooks.trusted_projects` (`meerai hooks trust|untrust|status`; TUI prompts once on TTY, default no). Project files cannot trust themselves. `hooks.enabled: false` disables both.
- **Execution:** `{ event, matcher, if, command, baseline_file, timeout_ms, fail_closed }`; concurrent per event, 10 s default / 60 s max timeout (out-of-range warns & resets). Stdin JSON: `event`, `session_id`, `turn_id`, `tool_name`, `tool_input`, `tool_output`, `prompt`, `error`, `cwd`. Exit `0` passes (optional stdout JSON decision), exit `2` blocks (stderr reason), others pass with `exit code N`. Spawn/timeout pass unless `fail_closed`. Decisions: `hookSpecificOutput.permissionDecision` (`PreToolUse`), `decision: "block"` (`Stop`, continues once); `UserPromptSubmit` block fails with `ErrorCode::Config`; `TurnFailed` is observational.
- **Tighten-only:** `Allow` converts tier-default `Ask` only when no explicit rule matched and path is inside workspace; cannot override `plan`, explicit `deny`/`ask`, or outside-workspace approval. `Ask` raises `Allow`→`Ask`; `Deny`/`Block` always deny (including reads in `plan`).
- **Logging & boundary:** logs `HookFired` (`HookDetail`) and emits `AgentEvent::HookCompleted`. `meerai hooks verify` installs a user `Stop` hook with per-project failure baseline. Runs **outside** `ExecutionWorld` as user; output truncated, not redacted (§5.8).

### 2.8 Subagents

`SubagentToolset` (`meerai-agents/src/subagent.rs`):

- **Depth-1:** `ChildToolsetFilter` rejects `subagent-*`; no `question-ask` or `acp-run` for children.
- **Profiles:** built-ins `explore` (4 steps) and `plan` (16 steps) use `READ_ONLY_SUBAGENT_TOOLS` (`code-read_file`, `code-list_dir`, `code-grep`, `code-glob`, `retrieval-repo_map`, `lsp-go_to_definition`, `lsp-find_references`, `lsp-get_diagnostics`) in forced `ApprovalMode::Plan`. `build` (32) and `general` (16) write under parent mode. Finite caps clamp to finite parent `max_steps_per_turn`.
- **Custom definitions:** offered to `subagent-run` only for `mode: all|subagent`; inherit parent rules plus own tighten-only `permissions` (`allow` dropped).
- **Forwarding:** approvals route to parent overlay; parent token cap and `ExecutionWorld` propagate; usage rolls up.

### 2.9 ACP external backends

`meerai --acp` spawns `agy acp`; `AcpWorker` mirrors logs and forwards permissions as `ApprovalKind::ExternalAgent`. `acp-run` delegates one task in a child session. Decisions are **advisory**: meerai rules, path guards, `ExecutionWorld`, and redaction do not apply; adapter inherits provider credentials. `plan` refuses `--acp` and denies `acp-run`. See [acp.md](acp.md) §5.

### 2.10 MCP servers

`meerai-mcp` connects `.mcp.json` servers:

- **Content-bound trust:** `McpSettings::trusted_projects` pins project root + SHA-256 of `.mcp.json` (edits revoke trust). First interactive run prompts; headless/piped/declined leaves servers as `needs trust`. Project files can only tighten user-declared servers (disable, `read_only`, narrow allowlist); cannot add one.
- **Policy gate:** tools use `PermissionAction::Mcp` with `"<server>/<tool>"` (do not inherit `webfetch`). `plan` registers/starts zero MCP processes and denies every `mcp` call regardless of `read_only` or `readOnlyHint`. Unmatched `mcp` asks in both `ask` and `auto`; explicit `deny` outranks grants.
- **Untrusted server text:** descriptions withheld if `detect_injection_signals` matches; capped at 1 KiB. Results run through `redact`/`screen_run`/spill.
- **Budgeted admission:** servers over ~2,000 schema tokens expose `mcp__<server>__load_tool_schema` + 1-line index (capped at full budget). Loaded schemas cap at 12 entries / ~4,000 tokens; `contain()` accepts only loaded tools. Connection attempts (handshake + list) share one in-flight attempt bounded by `timeout_ms`; diagnostics sanitized and capped.
- **Built-in lazy admission:** `meerai_core::LazyToolset` wraps toolsets over 800 tokens (Hub manager, MCP auth) behind `<toolset>-load_tool` (`Read`, max 12 entries / 4,000 tokens); policy/hooks/approvals still decide every call.
- **Env scrub & stderr:** stdio children drop `SENSITIVE_ENV_NAMES` and sensitive suffixes; `${VAR}`/`{env:VAR}` expand only at connect time (never stored in config/logs/errors); stderr goes to a 200-line tail. `readOnlyHint` is a server claim, never widens policy. Stdio servers run outside `CodeTools`/`ExecutionWorld` (not a sandbox).

### 2.11 Budgets and circuit breakers

- Defaults: `max_steps_per_turn = 0` (unlimited; positive caps use `step_limit_continuations = 2`, final step strips tools; subagents get `0`), `max_turn_secs = 1800` (`0` disables; idle deadline pausing human waits; cumulative per user prompt across recovery/`loop_auto_continue`; children get parent remaining − 5 s, min 1 s), per-tool timeout 120 s (`0` = none; retries `EffectClass::Read` only), `no_progress_fail_steps = 12` (disabled in `plan`/no mutating tools; diagnostic at 2/3), optional session token cap (Spend approval).
- Breakers: `FailureTracker` (per-tool streaks + 16-entry normalized sliding window; identical failing call diagnose 3 / fail 4; same tool+error 4/5; consecutive failing steps 5/6), post-execution `BatchCycleTracker` (16-step outcome-aware, volatile JSON timestamps ignored, workspace-epoch reset; same-outcome mutating repeat 3/4, window 4/5, varying 5/7, period-2..=4 mutating oscillation 3/4; emits `RepeatedToolCall` / `OscillatingToolCall` / `RepeatedIdenticalEdit`), `RepeatedRead` (diagnose 4 / fail 6; exempt: `loop-status`, `hub-observe`, `hub-follow`, `lsp-get_diagnostics`, `studio-check_worker`, `studio-list_board`, `studio-list_services`), `ReadOnlyDrift` (diagnose 24 / fail 40; redundant 6 / 10; tighten-only, exempt in `plan`), `StreamRepetition` (discard, retry once with `STREAM_REPETITION_NOTICE`, fail on 2nd hit or 3 similar tool-less replies), `MAX_TOTAL_LOOP_ROUNDS = 96` monotonic cap, `MAX_RECOVERY_ATTEMPTS = 1` cumulative per prompt, 3 jittered status-classified provider retries capped to remaining turn clock.
- Routing & subagent clamps: `RoutingCoordinator` enforces default route `max_cost_usd` USD ledger and shared global (`DEFAULT_GLOBAL_CONCURRENCY = 4`) / per-provider concurrency semaphores; manual subagents clamp mode, `allowed_tools`, and step/token/cost caps to parent.

### 2.12 Session privacy and retention

Unix dirs `0700`, SQLite DB and `session.lock` `0600` (re-tightened on open). `fs_perms` writes atomically (`O_CREAT | O_EXCL`, `sync_all`, `rename`); `write_private_sync`/`set_mode_sync` inspect `symlink_metadata` and refuse symlinks. Retention is user-only (`sessions prune`, `sessions.auto_prune_days`/`keep` sparing active session, startup deletion of empty unopen sessions > 6 h). Project files cannot set retention. Cross-process `SessionLock` uses `File::try_lock` (`fork_stored` reads lock-free). Windows lacks mode enforcement (§5.4).

### 2.13 Headless API daemon (`meerai-daemon`, `daemon` feature) & Flutter desktop bridge

- **Archived SPA & native bridge:** React/Wasm SPA and Hub Flow Board are archived under `archive/` (no longer served). `meerai-desktop` uses HTTP/SSE only (`AgentApiClient` → `/api/*`, `HubApiClient` → `/api/hub/*`). Its C-ABI bridge (`meerai-desktop/rust`) handles in-memory parsing/highlighting/completion/DTOs plus an opt-in local PTY (`rust/src/pty.rs`) running under the user's OS account (not a sandbox); zero daemon vault/policy/network authority. Remote bearer tokens use keychain slot `remote_api_token` (never fall back to local Basic secret).
- **Exposure modes (`<config_dir>/meerai/server.yml`, never project `.meerai/`):** `LocalOnly` binds `127.0.0.1:28860`; `LocalTunnel` keeps `127.0.0.1` + allowlists explicit `https://` `public_origins`; `RemoteServer` allows non-loopback `bind_addr` behind an `https://` TLS proxy.
- **Fail-closed auth:**
  - `LocalOnly` launch surfaces default to Basic auth (`meerai`/`12345678`, constant-time via `subtle`) unless `--password`, `MEERAI_SERVE_SECRET`, or `--auth` overrides. `ServeAuth::None` fails closed (`401`) on privileged parity routes (snapshot, SSE, session create, prompt stay open on loopback).
  - `LocalTunnel`/`RemoteServer` refuse startup with `ServeAuth::None` + no Cloudflare Access, or with `DEFAULT_SERVE_SECRET` (`12345678`).
  - `POST /api/auth/login` issues CSPRNG `meerai_session` cookie (`HttpOnly; SameSite=Lax`, plus `Secure` on non-loopback public origin), stored as SHA-256 hash. `GET /api/auth/bootstrap` consumes a single-use short-lived token.
  - Cloudflare Access JWT (`Cf-Access-Jwt-Assertion` or `CF_Authorization`): verifies `RS256`, `iss`, `aud`, `exp`, optional `allowed_emails` against JWKS (`401`/`403`/`503` fail-closed); backoff isolated from Basic auth.
  - Bearer API token (`MEERAI_API_TOKEN` or keychain slot `daemon-api-token` via `meerai daemon secret --slot api_token`): refuses `DEFAULT_SERVE_SECRET`, stores SHA-256 hash, constant-time compare, redacted `Debug`, isolated `bearer_backoff`.
- **CORS (`cors_allowed_origins`):** default `[]` (no CORS headers, `OPTIONS` → `405`). Non-empty requires `LocalTunnel`/`RemoteServer` + validated `https://` `PublicOrigin` entries (no wildcards/paths/queries/userinfo). `Host` checks run first; listed origins get exact `Access-Control-Allow-Origin`, `Access-Control-Allow-Headers: Authorization, Content-Type, Last-Event-ID`, `Vary: Origin`; unlisted get `403`.
- **Health, status & webhooks:** `GET /api/health` is unauthenticated liveness only; `GET /api/daemon/status` is privileged. `POST /api/hub/hooks/{id}` uses per-trigger webhook secrets (requires scoped edge bypass under Cloudflare Access).
- **Opt-in desktop plugins (`<config_dir>/meerai/desktop.yml`, `0o600`):** disabled by default (zero probes/keychain reads/tray/spawns). Enabled `cloudflared` uses a user-installed binary (external OS process, not a sandbox); token in keychain slot `plugin-cloudflared-token` (`meerai daemon secret --slot cloudflared_token`), passed only via `TUNNEL_TOKEN` env and scrubbed from logs; never weakens `ExposureMode` or origin auth.
- **CSRF / root containment / FS listing / secrets:** mutating `/api/*` checks `Host` against `OriginPolicy`, exact `Origin`, and `application/json` (except `DELETE`). `POST /api/sessions` canonicalizes `cwd` to a dir at/below launch workspace (`401` outside under `ServeAuth::None`). No API keys/OAuth tokens returned by `/api/providers` or `/api/snapshot`. `GET /api/fs/list` is privileged (fails closed on `ServeAuth::None`), lists names/paths only (forward-slash, strips `\\?\`), does not grant tool read authority.
- **Flutter output hardening:** renders all model/tool/file/diff/title/repo text as text widgets; Markdown HTML stays text; links scheme-checked; theme values validated.

### 2.14 Supply chain

- **CI:** `deny.toml` + `EmbarkStudios/cargo-deny-action@v2` runs `--all-features check advisories licenses bans sources` on push/PR (no known vulns/yanked crates; permissive OSI licenses).
- **Releases:** 3 targets with `.sha256` and `SHA256SUMS.txt` (verified by installers). Conditional signing in `release.yml`: macOS (`codesign` + `notarytool` via `APPLE_CERTIFICATE`), Windows (`signtool` SHA-256 + timestamp via `WINDOWS_CERTIFICATE`); otherwise unsigned (§5.6).

### 2.15 Web tools

- **Policy:** `web-fetch`/`web-search` (`meerai-tools/src/web/`) are `EffectClass::External`, action `webfetch` (`plan` denies/hides; `ask` prompts; `auto` allows; project files cannot grant).
- **URL & redirect guard:** `http`/`https` only, rejects userinfo, resolves before request, refuses loopback, private, link-local, CGNAT, benchmark (`198.18.0.0/15`), TEST-NET, reserved IPv4/IPv6 (NAT64, 6to4, Teredo, docs, site-local), broadcast, multicast, IPv4-mapped private, `localhost`, and `.local`. Both tools connect via DNS-pinned `client_for`. Manual redirects (max 5) re-run guard, require same approved host/port, and allow only `http`→`https` upgrade. Policy and execution share one URL parser (`url`/`uri`/`link`).
- **Limits & search:** 2 MiB body, 60,000-char output; HTML→text; binary refused. `web-search` queries DuckDuckGo over HTTPS (titles/URLs/snippets only, no retry on block).
- **Residual:** HTTP proxy resolves names itself (bypasses pin). Policy gate, not kernel boundary; `auto` mode exposes arbitrary egress.

### 2.16 Hub workspace tools and channel connectors

- **Workspace tools:** `<workspace>/.meerai/tools/*.yml` SHA-256 pinned in `hub_trusted_tools` (`NeedsTrust` until trusted). Non-`full` `support`/`content` workers run enabled `custom-<id>` only when trusted and granted by exact name or `custom-*` prefix in `capabilities.tools` (honors last-rule-wins `deny`; ignores catch-all `*`/`**`); `code-shell` stays hidden.
- **Channel connectors:** `<workspace>/.meerai/connectors/*.yml` (plus `<id>/`, max 512 files / 16 MiB, symlinks refused) pinned per connector in `hub_trusted_connectors_v2`. Untrusted/disabled connectors never run or resolve secrets. `base_url`: `https://` or loopback `http://` only (no userinfo/query/fragment). Secrets in Hub `vault_secrets` (`kind = 'env'`, isolated from provider keys). HTTP disables redirects (`redirect::Policy::none()`); static error strings only. `push`/`poll` transports only (`meerai daemon` stays loopback). Managed local servers (`server:`, max 4/workspace) spawn via `argv` inside workspace `cwd`, scrub via `is_sensitive_env_with`, inject ephemeral 256-bit `MEERAI_CONNECTOR_TOKEN` + declared vault secrets, redact logs with `redact_text`, and run outside `ExecutionWorld` (not a sandbox). Inbound events enforce `sender_policy` (`allowlist` default), `check_agent_and_workspace_budget`, `screen_untrusted_text`, `hub-ops` block with `connector:<id>:<thread_key>`, and ownership checks. UI rows (`ui.panel`) use allowlisted primitives only (`http://`/`https://` links, bounded `redact_text`-filtered `GET /ui`, declared `action_id` only).
- **Worktrees & chains:** `GitWorktree` uses collision-resistant hashes (`worktree.rs`) with per-path mutex serialization; run chains enforce bounded depth and per-window cost limits.

### 2.17 Hub audit log, run retention, and the MCP endpoint

- **Audit log (`hub_audit`, schema v15):** append-only secret-free records (`actor_kind`, `actor_id`, `action`, `target_kind`, `target_id`, `outcome`, `detail` ≤ 2 000 chars, `source_ip`). Refusals logged as `denied`; webhook tokens recorded only as `rotated`/`revoked`. Write failures log to stderr and never fail callers.
- **Retention:** `prune_finished_runs_before` removes only terminal `hub_runs` (`done`, `failed`, `cancelled`, `interrupted`) + `hub_webhook_dedup`; never touches `session_events`. `run_retention_days` and `audit_retention_days` default to `0` (disabled).
- **MCP endpoint (`POST /mcp`, `crates/meerai-hub/src/mcp_server.rs`):** off by default (`mcp_server_enabled`, else `404`); `GET`/`DELETE` return `405`. Supports MCP `2026-07-28` (fallback `2025-11-25`/`2025-06-18`) behind `authenticate_operator` and `Host` checks (no extra listener). Allows absent `Origin` for machine clients; rejects invalid/duplicate `Origin` (`403`). `/api/*` still requires `Origin`. Six read tools (`readOnlyHint: true`) + `hub_run_agent` (`readOnlyHint: false`, runs via `run_manual_with_attachments` under normal policy/caps/approvals). All calls/refusals audited; results capped at 32 000 chars.

### 2.18 Native LLM proxy

Routes native MeerAI model requests in CLI, TUI, browser Agent, and Hub through an isolated proxy or embedded rootless WireGuard tunnel. A host VPN routes model traffic automatically when its routes cover the provider on the MeerAI host (the server, for remote browser sessions). To isolate inference traffic explicitly, set `llm_network` in `config.yml`.

#### Modes

- **`mode: require_proxy`:** `MeerAI → loopback CONNECT proxy → VPN tunnel → VPN gateway → HTTPS provider` (allows only literal loopback proxy sockets).
- **`mode: wireguard`:** `MeerAI → authenticated loopback CONNECT → userspace WireGuard → UDP peer → HTTPS provider` (`wgproxyrs`: `boringtun` + `smoltcp`, rootless, no OS tunnel or host route changes).

#### Profile policy and transport

[Agent startup](../meerai-cli/src/main.rs) and [profile startup](../crates/meerai-engine/src/runtime.rs) load [profile policy](../crates/meerai-common/src/llm_network.rs) once per profile into the [provider catalog](../crates/meerai-common/src/providers.rs) (Agent vs Hub can use independent listeners/configs in one process). Policy file is separate from `providers.yml`; catalog fallback cannot alter it. Local `ollama` and `llama-cpp` providers bypass `llm_network`.

| Startup state | Result |
| --- | --- |
| File absent | Default HTTP client + environment proxy settings. |
| File invalid/unreadable | Remote client creation fails with safe profile diagnostic; local history and `ollama`/`llama-cpp` stay available. |
| `mode: require_proxy` | Uses configured loopback CONNECT listener; HTTP destinations and redirects fail. |
| `mode: wireguard` | Loads config from `llm_network.config` or profile vault and starts per-profile userspace tunnel; missing/invalid config blocks remote inference permanently. |

- Model switches, provider selection, retries, and child requests cannot clear the policy. [Turn loop](../crates/meerai-agents/src/multi_turn_agent/turn.rs) treats `InferenceBlocked` as permanent; connection failures may retry through the same proxy/tunnel (never falls back direct).
- [Streamer](../crates/meerai-engine/src/streamer.rs) (chat + [compaction](../crates/meerai-agents/src/multi_turn_agent/compaction.rs)) and [Hub writer](../crates/meerai-cli/src/instruction_writer.rs) use the [provider factory](../crates/meerai-providers/src/providers.rs) and [inference transport](../crates/meerai-providers/src/network.rs): preserves `genai` pooling and HTTP/2, applies 10 s connect timeout (no total generation timeout), requires HTTPS + certificate verification inside the [CONNECT](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.3.6) tunnel, and rejects redirects.
- Tool network policy, [OAuth](../crates/meerai-providers/src/oauth/token.rs), and [model discovery](../crates/meerai-providers/src/models.rs) use separate clients (unaffected). `probe_http_client` follows the same split (loopback direct, remote custom via `llm_network`). No event, session, or DB migration required.

#### WireGuard configuration and client

Provide config via `llm_network.config` in `config.yml` (relative to profile config dir, `~/...`, or absolute — `.conf` leaves private key plaintext on disk, restrict to `0600`) or encrypted in the vault via [CLI commands](../crates/meerai-cli/src/cli.rs):

- `meerai config [--hub] import-wireguard <PATH> [--replace]`
- `meerai config [--hub] remove-wireguard --yes`

- **Validation ([config.rs](../crates/meerai-providers/src/wireguard/config.rs)):** requires one `[Interface]` and one `[Peer]`, valid keys, unicast IPv4 `Address` (optional IPv6), reachable `DNS` inside `AllowedIPs`, and valid `Endpoint`; rejects `wg-quick` directives (`PreUp`, `PostUp`, `Table`).
- **Vault ([vault.rs](../crates/meerai-providers/src/secrets/vault.rs)):** stored as `vault.wireguard.v1`, isolated between Agent/Hub, excluded from `config export` and secret listings, plaintext zeroized in memory.
- **Manager ([mod.rs](../crates/meerai-providers/src/wireguard/mod.rs)):** one shared `wgproxyrs` engine per profile on ephemeral `127.0.0.1:0` with random per-tunnel HTTP Basic `ProxyAuth`. DNS resolves inside the tunnel via configured `DNS`. Drops cleanly when all profile provider clients drop.

#### Managed `llama-server` and standalone HF downloads

- **Managed `llama-server` (`crates/meerai-providers/src/llama_server.rs`):** external process outside sandbox/policy. Started only by explicit user action (stop confirmed), never auto-started from repo files. Loopback only (`127.0.0.1`, `localhost`, `::1`); attaches without spawning/stopping if already running; reads `<config_dir>/llama-cpp/models.ini` (`0600` in `0700` dir, isolated per profile); scrubs `MEERAI_VAULT_PASSPHRASE` and `MEERAI_HUB_VAULT_PASSPHRASE`.
- **Standalone HF downloads (`crates/meerai-providers/src/hf_download.rs`, `crates/meerai-common/src/hf.rs`):** invokes `hf`/`huggingface-cli` directly (no shell) outside sandbox/policy on explicit user action. Validates `owner/repo` IDs (or `huggingface.co` URLs), rejects option-like/traversal `--include`/`--revision`, targets `<root>/local-models/<owner>--<repo>`, scrubs `MEERAI_VAULT_PASSPHRASE` and `MEERAI_HUB_VAULT_PASSPHRASE`. Project `.meerai/settings.yml` ignores `hf.download_dir` with warning. `delete_local_hf_repo` validates repo ID, refuses symlinks/non-dirs, and requires confirmation in TUI and desktop. `/api/hub/hf/*` requires Hub worker session guard.
- **Agent local-model setup tools (`crates/meerai-engine/src/local_models_tool.rs`):** registered only in Agent mode (excluded from Hub, Studio, and read-only subagents). `local_model-probe_system` uses `PermissionAction::Read`; `local_model-inspect_hf` uses `PermissionAction::WebFetch` and strictly normalizes URLs/IDs to `huggingface.co` (optional `HF_TOKEN` sent only to `huggingface.co`); `local_model-download_hf` and `local_model-configure_llama` use `PermissionAction::Edit`; `local_model-manage_server` uses `PermissionAction::Shell`. `models.ini` writes stay isolated inside the profile's `config_dir` (`0600` in `0700` dir).

#### Trust limits

For `require_proxy`, trust the listening process (other local processes may use it or take an unused port; meerai cannot verify VPN usage or kill-switch behavior). For `wireguard`, provider DNS runs in-tunnel, but hostname `Endpoint` resolves on host at startup (prefer literal IP). Do not install TLS interception certs. Missing file, different profile dir, or feature-less binary restores normal routing at startup. See live VPN qualification ([§3.1](#31-live-vpn-qualification)) and local checks ([§4.5](#45-local-checks-and-verification)).

### 2.19 Studio Mode profile isolation, asset boundaries, and non-sandboxed playtest

- **Isolation:** `RuntimeProfile::Studio` uses separate config, data, SQLite (`studio/meerai.db`), and vault dirs. `MEERAI_STUDIO_VAULT_PASSPHRASE` scrubbed alongside `MEERAI_HUB_VAULT_PASSPHRASE`. `scripts/check-crate-boundaries.py` forbids `meerai-hub` ↔ `meerai-studio*` cross-imports and `meerai-studio*` in `meerai-tui`.
- **Asset streaming:** `/api/studio/projects/{id}/assets/{aid}/file` fails closed under `ServeAuth::None`; sets `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'` and `Cache-Control: no-store`; canonicalizes inside project root; rejects symlinks and sensitive files (`.env`, `.git`, keys, credentials, secrets); caps at `MAX_ASSET_BYTES`.
- **Cross-project links:** `studio_project_links` enforces `read_only = true`, forbids self-links, scopes to `allowed_roots` inside linked canonical root, blocks traversal/symlinks, verifies optional `pinned_sha256`.
- **Parsers & licensing:** enforces `MAX_TEXTURE_PX`, `MAX_BONES`, and bounded JSON nesting depth. Zero GPL FFmpeg linking (opt-in user-installed external `ffmpeg` only); clean-room Apache-2.0 Spine 4.2 parsing/evaluation.
- **Non-sandboxed playtest:** preview/playtest launches require explicit confirmation and disclose they inherit user OS policy (**NOT** a sandbox).

### 2.20 SQLite vault and control plane

Embedded SQLite control plane (`meerai-store`, `rusqlite` with `features = ["bundled"]`, MIT-compatible with [deny.toml](../deny.toml)) replacing flat-file storage (`~/.local/share/meerai/sessions/*.jsonl`, `meta.json`, `open-tabs.json`, `~/.config/meerai/auth.json`, `~/.config/meerai/settings.yml` are removed and not auto-migrated). `~1.2 MB` binary growth.

- **Config split:** user config, routing, provider settings, and open tabs live in SQLite (`user_config`, `model_routes`). `meerai config export` / `import <PATH>` provide manual YAML import/export. Project overlays (`.meerai/settings.yml`, `.meerai/hooks.json`, `AGENTS.md`, `.agents/`, `.claude/`) stay plain git-tracked files enforcing tighten-only rules.
- **Declarative packs only:** version-pinned packs (skills, agents, hooks, MCP declarations); dynamic in-process binary/JS plugins are a non-goal.
- **Crate layout:** `meerai-store` sits directly above `meerai-core`; `meerai-tui` remains decoupled from `meerai-providers`/`meerai-tools`; `meerai-web-protocol` and `meerai-web-client` remain Wasm-safe.

```mermaid
flowchart TD
    core[meerai-core] --> store[meerai-store]
    core --> policy[meerai-policy]
    store --> common[meerai-common]
    store --> providers[meerai-providers]
    store --> session[meerai-session]
    common --> client[meerai-client]
    client --> providers
    policy --> agents[meerai-agents]
    session --> agents
    common --> agents
    agents --> host[meerai-host]
    common --> host
    policy --> host
    session --> host
    host --> tui[meerai-tui]
    host --> web[meerai-web]
    proto[meerai-web-protocol Wasm] --> web
    proto --> webclient[meerai-web-client Wasm]
    providers --> cli[meerai-cli]
    tools[meerai-tools] --> cli
    tui --> cli
    web --> cli
```

#### SQLite schema (`meerai-store`)

Opened at `$XDG_DATA_HOME/meerai/meerai.db` (or `MEERAI_DB_PATH` / `:memory:`) with `journal_mode = WAL`, `synchronous = NORMAL`, `foreign_keys = ON`, `busy_timeout = 5000`, and `0700`/`0600` permissions via `meerai-core::fs_perms`. Dependencies: `rusqlite` (`bundled`), `chacha20poly1305`, `zeroize`, `argon2`, Windows `windows-sys` (`Win32_Foundation`, `Win32_Security_Credentials`).

```sql
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE vault_secrets (
    provider_id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,            -- 'api' | 'oauth'
    nonce BLOB NOT NULL,           -- 12-byte ChaCha20Poly1305 nonce
    ciphertext BLOB NOT NULL,      -- AEAD encrypted JSON payload (AAD = provider_id)
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE user_config (
    key TEXT PRIMARY KEY,          -- 'settings', 'ui_tabs', 'trusted_projects'
    json_value TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE model_routes (
    task_type TEXT PRIMARY KEY,    -- 'default','explore','plan','build','review','compact','recovery','memory'
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    effort TEXT,
    max_tokens_per_turn INTEGER,
    max_cost_usd REAL,
    max_concurrency INTEGER,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    project_root TEXT NOT NULL,
    cwd TEXT NOT NULL,
    title TEXT,
    provider TEXT,
    model TEXT,
    approval_mode TEXT,
    git_branch TEXT,
    git_sha TEXT,
    forked_from TEXT,
    inherited_event_count INTEGER,
    parent_session_id TEXT,
    harness TEXT,
    remote_session_id TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE session_events (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    ts_ms INTEGER NOT NULL,
    event_type TEXT NOT NULL,
    turn_id TEXT,
    payload_json TEXT NOT NULL,
    PRIMARY KEY (session_id, seq)
);

CREATE VIRTUAL TABLE session_events_fts USING fts5(session_id UNINDEXED, seq UNINDEXED, text_content);

CREATE TABLE session_blobs (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    blob_key TEXT NOT NULL,
    byte_len INTEGER NOT NULL,
    content_zstd BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (session_id, blob_key)
);

CREATE TABLE session_snapshots (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    turn_id TEXT NOT NULL,
    rel_path TEXT NOT NULL,
    existed INTEGER NOT NULL,
    content_zstd BLOB,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (session_id, turn_id, rel_path)
);

CREATE TABLE project_memories (
    id TEXT PRIMARY KEY,
    project_root TEXT NOT NULL,
    kind TEXT NOT NULL,            -- 'decision' | 'progress' | 'fact' | 'convention'
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    source_session_id TEXT,
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE VIRTUAL TABLE project_memories_fts USING fts5(id UNINDEXED, project_root UNINDEXED, title, body);

CREATE TABLE installed_packs (
    id TEXT PRIMARY KEY,
    source_kind TEXT NOT NULL,     -- 'git' | 'local'
    source_uri TEXT NOT NULL,
    pinned_rev TEXT NOT NULL,      -- git commit SHA or version tag
    manifest_json TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    trusted INTEGER NOT NULL DEFAULT 0,
    installed_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE usage_ledger (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_session_id TEXT,
    turn_id TEXT,
    agent_id TEXT,
    task_type TEXT,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    prompt_tokens INTEGER NOT NULL,
    completion_tokens INTEGER NOT NULL,
    cached_tokens INTEGER NOT NULL,
    est_cost_usd REAL,
    ts_ms INTEGER NOT NULL
);
```

#### Control-plane component contracts

Vault cryptography, keychain backends, Argon2id fallback, and `vault.key.v1` / `auth reset-vault` are owned by [§2.4](#24-secret-handling).

- **Sessions & config:** `meerai-session` stores metadata, `SessionEvent` rows, zstd spill blobs, and snapshots in SQLite while keeping crash healing, `derive_messages`, `replay_from_events`, `Session::search_events`, and `meerai sessions export <id> --jsonl`.
- **Memory ([memory.rs](../meerai-agents/src/memory.rs)):** `ProjectMemory` (`Decision | Progress | Fact | Convention`) keyed by canonical `project_root`. Auto-extracts from compaction/turn summaries (`context.auto_memory`), plus `MemoryToolset` (`memory-search`, `memory-save`, `memory-delete`, blocked in `plan` mode) and `/remember`/`/memory`. `compose_system_prompt` appends a bounded pinned/recent block (default 8 KiB) after root `AGENTS.md`, screened by `screen_untrusted_text` (KV-cache safe).
- **Context:** `ContextBreakdown` tracks window/watermark/total, per-bucket tokens (`system_prompt`, `tool_schemas`, `memory`, `user_messages`, `assistant`, `tool_results`, `reasoning`, `compaction_summary`), spilled blobs, cleared results, pinned turns, and cached prompt tokens. Commands/events: `AgentCommand::Compact { focus, from_turn_id }`, `SetProjectionOverrides { verbatim_window_turns, reasoning_pruning, clear_old_tool_results, pin_turns }`, `InspectContext`, `SessionEvent::ContextTurnPinned`, and `AgentEvent::ContextUpdated`.
- **Routing & subagents ([routing.rs](../meerai-agents/src/routing.rs)):** `ModelRoute` maps `TaskType` (`Default | Explore | Plan | Build | Review | Compact | Recovery | Memory | Custom(String)`) to `{ provider, model, effort, max_tokens_per_turn, max_cost_usd, max_concurrency }`. `RoutingCoordinator` shares global (`DEFAULT_GLOBAL_CONCURRENCY = 4`) and per-provider semaphores and enforces `max_cost_usd` via `ApprovalKind::Spend`. `AgentCommand::SpawnSubagent` / `CancelSubagent { item_id }` clamp against parent `plan` mode and user `deny` rules; `SessionItem::SubagentRun` and `ItemDelta::SubagentProgress` carry live step/usage/cost/active-tool telemetry.
- **Definitions & packs ([packs.rs](../meerai-common/src/packs.rs)):** discovers `~/.config/meerai/{skills,agents}`, trusted `~/.local/share/meerai/packs/<id>/`, and project `.meerai/` → `.agents/` → `.claude/`. Diagnostics record `source_path`, `shadowed_by`, `token_estimate`, `parse_warnings`, `supporting_files`. Frontmatter `tools`/`allowed-tools` are warning-only; agent `permissions` drop `allow` (tighten-only). `meerai-pack.yml` declares `name`, `version`, `skills`, `agents`, `hooks`, `mcp_servers` pinned via `git2`.
- **Host, API & CLI contracts:** `SessionOpener` covers memories, routes, packs, diagnostics, spill blobs, and tabs. Read routes: `GET /api/memories`, `GET /api/routes`, `GET /api/packs`, `GET /api/definitions/diagnostics`, `GET /api/sessions/{id}/context`. Compaction: `POST /api/sessions/{id}/compact`. Mutations share `POST /api/actions`. Matching TUI/Web panels: `/context`, `/memory` + `/remember`, `/subagent`, `/routing`, `/skills` + `/packs`. CLI commands: `config export`, `config import <PATH>`, `auth reset-vault`, `memory`, `routes`, `pack`, `sessions export`.

## 3. Planned controls

| Item | Description | Gate |
| --- | --- | --- |
| Windows sandbox | Job Objects / AppContainer for `ExecutionWorld` (currently `HostWorld`) | Platform work |
| Linux in-process fallback | Landlock + seccomp when `bwrap` is absent | Platform work |
| LSP sandboxing | Spawn language servers inside `ExecutionWorld` (currently env-scrubbed + timeouts only) | Tools work |
| Read allowlist mounts | Optional allowlist-only reads for `ReadOnly` sandbox policies | Read-prefix matrix ([harness-spec.md](harness-spec.md#46-open-questions)) |
| Release signing secrets | Populate `APPLE_CERTIFICATE` / `WINDOWS_CERTIFICATE` in GitHub Actions | Operator config |
| Sandbox warning in TUI | Surface `ExecutionWorld::warning()` in statusline | TUI design |

### 3.1 Live VPN qualification

A successful CONNECT cannot prove an external proxy uses the VPN. Record OS, mode, tunnel, expected VPN exit IP/subnet, and observations per deployment (no live setup certified on macOS, Linux, or Windows yet).

1. Prepare a controlled HTTPS test provider and live [WireGuard](https://www.wireguard.com/) gateway.
   - `require_proxy`: configure proxy to resolve DNS and connect outbound solely via VPN (IPv4 + IPv6) covering required destinations.
   - `wireguard`: set `llm_network.config` or run `meerai config [--hub] import-wireguard <PATH>` with `llm_network: { mode: wireguard }` (prefer literal IP `Endpoint`; confirm `DNS` and `AllowedIPs` cover provider).
2. Run on the MeerAI host:
   ```sh
   meerai --provider "${TEST_PROVIDER:?}" --model "${TEST_MODEL:?}" --prompt "Reply with OK" --json
   ```
3. Verify completed turn and expected source IP at provider. Confirm tunnel traffic via `wg show` handshake/transfer counters, interface counters, and gateway/proxy access logs (do not export TLS keys or store packet payloads).
4. Exercise TUI, browser Agent, native subagents, compaction, Hub workers, and summaries with separate profile listeners/configs. Confirm gateway/proxy logs match destinations and unrelated tools keep their routes.
5. Disconnect peer/tunnel during a streamed reply (keep origin reachable directly, and proxy running for `require_proxy`). Request must fail with zero direct IPv4/IPv6 connections or DNS leaks; check retry/replay for partial output.
6. Restore tunnel and verify a new request succeeds. Swap proxy or run `import-wireguard --replace`, restart MeerAI, and verify the new route.

Keep deployment disabled if an external proxy falls back to direct routing on outage. **Rollback:** stop MeerAI, remove `llm_network` from `config.yml` (optionally run `meerai config [--hub] remove-wireguard --yes`), and restart only when normal host routing is acceptable.

### 3.2 SQLite vault and control-plane follow-ups

- **UI parity:** neither client has a memory edit form (title/body/kind). TUI Packs panel lacks install/pin inputs (available via `/pack add|pin`; browser has forms). Browser Context panel uses per-turn buttons rather than TUI `j`/`k` selection. `meerai pack update` is unimplemented (`add`, `list`, `enable`, `disable`, `trust`, `untrust`, `pin`, `remove` exist).
- **Data model:** `sessions.project_root` stores workspace path, not repo root. `usage_ledger` is written per step ([turn.rs](../meerai-agents/src/multi_turn_agent/turn.rs), [mod.rs](../meerai-agents/src/multi_turn_agent/mod.rs)) but unread (`UsageRepo::list`/`total_cost` unused outside tests); USD cap is per-process and resets on restart; deleting a session cascades its ledger. `Session::search_events` (`session_events_fts`) has no CLI/TUI/Web caller yet.
- **Durability fixes (landed):** fork (`fill_forked`) and child creation (`link_child`) commit atomically and discard on error; rewind uses `append_batch`; session delete removes directory before DB row; snapshot `rollback` restores deleted files and duplicate path capture in a turn is a no-op; `create_parents` tolerates existing data dirs.
- **Wire contracts:** subagent progress uses `EntryUpdated` (no separate `SubagentProgressed`/`MemoriesUpdated`/`RoutesUpdated`/`PacksUpdated` variants). All resource mutations use `POST /api/actions` (no `/api/sessions/{id}/subagents` or `/context-policy` routes).
- **Definitions & packs:** diagnostics omit hooks. Pack hooks and `mcp_servers` are diagnostics-only (not executed/connected). `tools`/`permissions`/`allowed-tools` remain warning-only by design.
- **Verification gaps:** `cargo deny check` runs in CI only; 2 `oauth::callback` tests need loopback-capable CI; no live-provider run or manual TUI/browser session was executed in the 2026-11-20 revision.

## 4. Reference

### 4.1 Protected assets

| Asset | Location / surface | Primary threats |
| --- | --- | --- |
| Workspace code & files | Workspace root + `writable_roots` | Destructive edits, injection, exfiltration |
| Host FS & network | Outside workspace, local services, external endpoints | Arbitrary `shell` R/W, exfiltration, SSRF |
| Web tools | `web-fetch` URLs, `web-search` queries | URL/query exfiltration, SSRF, hostile content |
| MCP servers | `.mcp.json` commands/endpoints, schemas, descriptions, results | Malicious cloned config, description injection, child creds, unsandboxed exec |
| Provider API keys | Encrypted `vault_secrets`, process env | Child/output/log/context leaks |
| ChatGPT plan OAuth tokens | Encrypted `vault_secrets`, memory | Refresh-token theft, error/log leaks, shared-machine access |
| Repo & user secrets | `.env*`, SSH keys, `.aws/credentials`, `.kube/config`, `.docker/config.json`, `*.pem`/`*.key` | Prompt/transcript disclosure, exfiltration |
| Session transcripts & blobs | `$XDG_DATA_HOME/meerai/meerai.db` (`0600` Unix); `sessions/<id>/session.lock` | Multi-user local disclosure, persisted secrets |
| Supply chain & artifacts | `Cargo.lock`, crates, release binaries | Vulnerable/yanked/unlicensed deps, tampered binaries |

### 4.2 Trust boundaries

1. **User & user config (trusted):** CLI flags, approvals, `~/.config/meerai/`.
2. **Repo & workspace content (untrusted):** source files, `.meerai/settings.yml`, `AGENTS.md`, `.meerai/instructions.md`, scoped `AGENTS.md`, `.agents/`, `.claude/`.
3. **LLM responses & tool args (untrusted):** may carry indirect prompt injection; checked at policy + schema boundary.
4. **Child processes & tool outputs (untrusted):** `code-shell`, `sac-run_script`, LSP servers, file reads cross back via scrub → redact → screen → spill.
5. **External extensions (outside harness enforcement):** hooks, ACP backends, MCP servers (MCP tool calls pass `PolicyEngine` action/resource checks, but server processes are unsandboxed).

### 4.3 Tool-output pipeline

`meerai-agents/src/multi_turn_agent/tools.rs`: env scrub at spawn (§2.4) → `redact_run` → `screen_run` → spill (`spill_max_inline_tokens`, default 12 500) → `ToolResult` log → `ItemCompleted` → model text. Dispatch errors go through `redact_text`.

### 4.4 Security, vault, and runtime environment variables

| Variable | Effect |
| --- | --- |
| `MEERAI_DB_PATH` | Override SQLite DB path (or `:memory:`); defaults to `$XDG_DATA_HOME/meerai/meerai.db`. |
| `MEERAI_DISABLE_KEYCHAIN` | Skip OS keychain (`1`); requires `MEERAI_VAULT_PASSPHRASE` (fail-closed). |
| `MEERAI_VAULT_PASSPHRASE` | Argon2id passphrase for Agent vault DEK without keychain; scrubbed from child processes. |
| `MEERAI_HUB_VAULT_PASSPHRASE` | Hub vault passphrase; scrubbed from child processes. |
| `MEERAI_STUDIO_VAULT_PASSPHRASE` | Studio vault passphrase; scrubbed from child processes. |
| `MEERAI_DISABLE_SANDBOX` | Degrade `ExecutionWorld` to `HostWorld` with warning unless `require_for_*` fails closed. |
| `MEERAI_TRUST_PROJECT_HOOKS` | Trust project `.meerai/hooks.json` (`1\|true\|yes`). |
| `MEERAI_SERVE_SECRET` | Override daemon Basic auth secret (refuses default on non-loopback). |
| `MEERAI_API_TOKEN` | Daemon bearer API token (refuses `DEFAULT_SERVE_SECRET`). |

### 4.5 Local checks and verification

#### Native LLM proxy / WireGuard test matrix

Synthetic prompts/credentials (no live provider or VPN; network tests require loopback sockets).

| Test | Coverage |
| --- | --- |
| [Configuration](../crates/meerai-common/src/llm_network.rs) | Missing/malformed/unreadable files, loopback and `mode: wireguard` validation, snapshots, profile separation. |
| [Vault & config](../crates/meerai-providers/src/secrets/vault.rs) | Encrypted storage, tamper/wrong-passphrase rejection, Agent/Hub isolation, reset handling. |
| [Transport (proxy)](../crates/meerai-providers/src/network/tests.rs) | TLS via CONNECT, streaming/non-streaming, redirects, untrusted certs, HTTP rejection, stalled/closed proxies. |
| [Transport (WireGuard)](../crates/meerai-providers/src/wireguard/tests.rs) | `boringtun` + `smoltcp` peer with in-tunnel DNS/TLS, streaming/non-streaming, 407 auth, redirects, untrusted TLS, HTTP rejection, outage/recovery with zero direct fallback, cleanup. |
| [Headless CLI](../crates/meerai-cli/tests/llm_network.rs) | NDJSON, exit codes, proxy refusal, WireGuard fail-closed, env conflicts, invalid user policy, project isolation, default HTTP. |
| [Hub writer](../crates/meerai-cli/src/instruction_writer.rs) | Instructions and summaries across model change (`--features web`). |
| [Turn recovery](../crates/meerai-agents/src/multi_turn_agent/tests/provider.rs) | Stream interruption, partial output discard, retry. |

```sh
make verify
cargo test -p meerai-cli --features web --bin meerai hub_instructions_and_summaries
```

#### SQLite vault control-plane verification snapshot (2026-11-20)

```sh
make verify
cargo check -p meerai-cli --no-default-features
cargo check -p meerai-tui --no-default-features
cargo check -p meerai-web-client --target wasm32-unknown-unknown
python3 scripts/build-web.py
```

`cargo deny check` runs as a separate CI job against [deny.toml](../deny.toml) (not in `make verify`).

| Gate | Command | Result |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | pass |
| Lint | `cargo clippy --workspace --all-targets` | pass; warnings only |
| Tests | `cargo test --workspace --no-fail-fast` | 1094 pass, 11 fail (all loopback-blocked) |
| Headless / TUI / Wasm / Bundle | `cargo check` targets + `python3 scripts/build-web.py` | pass |
| Dependency audit | `cargo deny check` | not run locally (`cargo-deny` absent) |

All 11 test failures were sandbox loopback bind denials (`Operation not permitted (os error 1)`): 2 in `meerai-providers` (`oauth::callback`), 7 in `meerai-web/tests/server_baseline.rs`, 2 in a second `meerai-web` test file. The OAuth state gate itself (`evaluate_request` → `CallbackOutcome`) is covered by 6 non-socket unit tests (`200`, `400` mismatch/reject, `404` path/empty query, omitted state). Manual smoke checks: verify `vault_secrets.ciphertext` is encrypted with no `auth.json` after `meerai auth login openai`; exercise `/context`, `/memory`, `/remember`, `/subagent`, `/routing`, `/skills`, `/packs`, `/reload` in TUI and `make serve`.

## 5. Residual risks and non-guarantees

1. **Best-effort redaction and screening.** No entropy detection: novel bare tokens without sensitive key/header/query context, encoded/split secrets, and file paths are unredacted. Ten English/token heuristics miss paraphrased, encoded, split, or non-English injections; `<untrusted_content>` does not guarantee model compliance.
2. **`auto` mode.** Allows all tier defaults (explicit `ask`/`deny`, sensitive defaults, and sandbox still apply); malicious instructions or hallucinations can edit/delete workspace files and run workspace commands without confirmation.
3. **Sandbox fallback.** Failed probe or `MEERAI_DISABLE_SANDBOX` degrades to `HostWorld` with warning unless `require_for_shell`/`require_for_scripts` fail closed (no kernel FS/network isolation; Node `--permission` still restricts JS reads when available). Library embedders omitting a world get warning-carrying `HostWorld`; CLI always injects one.
4. **Windows.** Always `HostWorld`; no ACL equivalent to Unix `0700`/`0600`.
5. **Broad read visibility & unscoped LSP.** Sandbox masks listed paths but permits other host reads; files past scan cap/depth stay readable. User-defined path-pointer env vars are not scrubbed (known ones are: `AWS_SHARED_CREDENTIALS_FILE`, `DOCKER_CONFIG`, `PGPASSFILE`, `NPM_CONFIG_USERCONFIG`, `GIT_CONFIG_GLOBAL`, `NETRC`, `CURL_HOME`, `SSH_AUTH_SOCK`, `GIT_ASKPASS`). LSP servers are env-scrubbed with 15 s timeout, stalled-write retire, and `read_frame` caps (64 headers, 8 KiB line, 16 MiB body), but unsandboxed.
6. **Unsigned releases.** Without signing secrets, macOS/Windows archives ship unsigned (Gatekeeper/SmartScreen warnings). Verify `SHA256SUMS.txt`.
7. **Keychain access & fallback.** macOS `/usr/bin/security` grant persists across rebuilds, but covers the tool rather than meerai — any same-user process can read via `security find-generic-password -w` (writes use `security -i` stdin). Use another OS account/host for same-user isolation. Without keychain or with `MEERAI_DISABLE_KEYCHAIN`, requires `MEERAI_VAULT_PASSPHRASE` (fail-closed; held in memory for vault lifetime).
8. **Hooks are unsandboxed host commands.** User or trusted project hooks run with user privileges outside `plan`/policy; fail open unless `fail_closed` is set on `PreToolUse`. Output/reasons are truncated, not redacted.
9. **ACP is outside local policy.** Rules, grants, path guards, redaction, and sandbox do not apply; permissions are advisory; adapter inherits credentials and network.
10. **MCP servers are unsandboxed; hints are claims.** Stdio servers run with user FS/network; `plan`/`read_only` restrict only what meerai invokes. A lying `readOnlyHint` bypasses annotation checks; outputs enter the screening pipeline unfiltered beforehand.
11. **Grant precedence.** Explicit `deny` overrides grants immediately (refusal names the deny, no prompt). Grants outrank later `ask`/`allow` changes for the same literal resource only (never globs, never loosen `plan`).
12. **Desktop credentials & output.** Loopback HTTP Basic auth is unencrypted (readable by local root/packet capture). Desktop holds operator secret in memory + OS keychain (server restart with new secret revokes). Text widgets + HTML-as-text + link scheme checks reduce injection risk, though renderer bugs remain possible. Remote exposure must use HTTPS.
13. **Approved sandbox escape.** Accepted `SandboxEscape` reruns with `SandboxPolicy::Unrestricted` (full user FS/network, no kernel boundary); turn/session grants cover later shell calls in scope. Denied escape keeps the sandboxed failure.
