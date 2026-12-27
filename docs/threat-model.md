# meerai Threat Model

This document defines the threat model for Pack Vision's `meerai` agent
harness: assets, trust boundaries, attacker-controlled inputs, implemented
controls, and explicit residual risks.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-07. Section 2.18 verified on 2026-12-15. |
| **Audience** | Security reviewers, operators, contributors |
| **Scope** | All crates; CI and release packaging (`.github/workflows/`, `deny.toml`) |
| **Related** | [harness-spec.md](harness-spec.md) · [acp.md](acp.md) · [token-efficiency.md](token-efficiency.md) · [harness-internals.md](harness-internals.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) |

## 1. Overview

meerai runs model output and repository content against the local
workspace. The security posture is layered: deterministic policy and
approval gates, in-process path guards, best-effort OS sandboxing, secret
scrubbing and redaction, heuristic injection screening, and bounded
budgets. No single layer is a guarantee; §5 states what each layer does
not cover. Extensions that run outside the harness (hooks, ACP backends,
and MCP servers) are explicitly outside policy enforcement and are
never described as security boundaries.

## 2. Implemented controls

### 2.1 Policy engine and approval gates

`PolicyEngine` (`meerai-policy/src/engine.rs`) decides every tool call.
The decision order is:

1. **`plan` gate.** Non-`Read` effects are denied before anything else, and
   every `mcp` call is denied even when its tool carries `readOnlyHint`.
   `plan` is hard read-only; no rule or grant can loosen it. In `plan` the
   request also omits non-read tool schemas, so a denied tool is not
   advertised.
2. **Effective deny.** A matching rule whose effective effect is `deny` is
   applied before grants, so a grant can never override an explicit deny.
3. **Grants.** A recorded grant allows the call. Grant resources are
   literal (glob-escaped), never patterns. Grants are recorded only through
   an explicit approval (`t` = Turn, `a` = Session); Turn grants clear at
   turn end. A grant outranks a matching `allow` or `ask` rule, but never a
   `deny`.
4. **Rules.** Ordered `action/resource/effect` rules, last match wins,
   evaluated over default sensitive rules → user rules → agent rules.
   Wildcards on action and resource; patterns without `/` match the
   basename at any depth, patterns with `/` match the workspace-relative
   path. Actions: `read`, `edit`, `shell`, `subagent`, `webfetch`,
   `external_directory`, `mcp`. Explicit `external_directory` rules match
   outside-workspace target paths directly; wildcard `*` allow rules do not
   bypass outside-workspace prompts.
5. **Tier defaults.** `ask`: Read allows, Write/Execute/External ask.
   `auto`: every tier default allows, but explicit `ask` and `deny` rules
   still win. An unmatched `mcp` call asks in both modes, so a remote
   server never inherits the generic allow.

`Ask` emits `ApprovalRequested` and suspends the tool item until a
decision. Denied calls return a structured refusal to the model and are
logged. A refusal caused by a matching `deny` rule says so, and no approval
is offered, because a grant could not override that deny; the user has to
change the rule. Outside-workspace access forces an approval unless an
explicit `external_directory` rule or a user-configured external directory
(`external_dirs` in user settings, or `--add-dir` / `--add-dir-rw` on the
CLI; ignored in project `.meerai/settings.yml`) covers it. An `AcceptOnce`
approval grants only that single tool call and is revoked right after it
runs. Turn grants clear at turn end, session grants clear on reset or
rewind, and Hub `UpdatePolicy` replaces active toolset and sandbox roots
together so revoked directories never persist in `code-shell` or sibling
toolsets. Headless runs fail fast on tool approvals (exit `2`);
Spend and external-agent approvals decline (exit `1` path for Spend).

**Default sensitive-file rules.** `PolicyEngine::default_sensitive_rules`
installs `Deny` rules active in every mode, and `is_sensitive_path`
(`meerai-tools/src/code/paths.rs`) blocks the same shapes at the tool
layer: `.env*` (exact `.env.example`/`.sample`/`.template` exempt),
key/cert extensions (`.pem`, `.key`, `.p12`, `.pfx`, `.jks`, `.keystore`),
SSH private material, `.aws/credentials`, `.docker/config.json`,
`.kube/config`, `.netrc`/`_netrc`/`.npmrc`/`.pypirc`/`auth.json`/
`credentials*`/`.htpasswd`, and non-source `*secret*`/`*credential*`
filenames. A `*secret*`/`*credential*` name with a `.md` or `.txt`
extension is blocked unless the path is under `docs/`, `doc/`,
`documentation/`, or `notes/`, or the name carries a documentation marker
(`readme`, `guide`, `example`, `template`, `sample`, `flow`, `doc`). The
policy layer denies `credentials.txt` and `credentials.md` by exact name
and `*secret*.txt` by pattern.

### 2.2 Path guards

`resolve_for_read`/`resolve_for_write` canonicalize every target (through
the nearest existing ancestor for new files) and confine reads to the
workspace plus readable roots and writes to the workspace plus writable
roots. Per-call `AcceptOnce` grants, turn-scoped grants, session-scoped
grants, and Hub live policy updates replace active roots across `CodeTools`,
`LspToolset`, and `CustomWorkspaceToolset` so revoked roots are removed
immediately. These are in-process policy checks, not a kernel boundary.

### 2.3 OS sandbox (`ExecutionWorld`)

`meerai-tools/src/world.rs`, wired by `meerai-engine`. `code-shell` runs with
a `WorkspaceWrite` policy and `sac-run_script` with `ReadOnly`; both default
to `NetworkPolicy::Deny` unless configured otherwise via `sandbox.network`
(tighten-only from project config) or Hub workspace/agent network capabilities
(always `Deny` in `plan` mode and `readonly` profiles).

- **macOS:** `SeatbeltWorld` via `/usr/bin/sandbox-exec`. Read-all except
  masked sensitive paths; writes only to workspace roots, writable roots,
  and temp (`/dev/null` only in `ReadOnly`); sets `GIT_CONFIG_GLOBAL=/dev/null`
  on sandboxed commands so `git` does not fail with `EPERM` on the masked
  `~/.gitconfig` while keeping `~/.gitconfig` and `~/.config/git` unreadable;
  network denied by default, all-allowed under `NetworkPolicy::AllowAll`, or
  restricted to the host-side loopback proxy port (`(allow system-socket)` +
  `(allow network-outbound (remote tcp "localhost:<port>"))`) under
  `NetworkPolicy::AllowHosts`.
- **Linux:** `BubblewrapWorld` via `bwrap`: `--ro-bind / /`, `--dev`,
  `--proc`, `--tmpfs /tmp`, `--bind` per writable root, `--unshare-net`
  when `NetworkPolicy::Deny`, `--die-with-parent`. Under `NetworkPolicy::AllowHosts`,
  `--unshare-net` is omitted so the child can reach the host loopback proxy
  via `HTTP_PROXY`/`HTTPS_PROXY` (proxy-bypassing clients are not blocked at
  the kernel boundary on Linux).
- **Allowlist proxy (`AllowlistProxy`):** `meerai-tools/src/net_proxy.rs`
  starts an ephemeral `127.0.0.1:0` HTTP/CONNECT proxy with a per-instance
  24-byte random `Basic` credential (`http://meerai:<token>@127.0.0.1:<port>`)
  and injects `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` (clearing `NO_PROXY`).
  Every request verifies `Proxy-Authorization` with constant-time
  comparison (`subtle::ConstantTimeEq`), returning `407` on mismatch. Plain
  HTTP requests strip `Proxy-Authorization`, normalize `Host` to the target
  URL authority, and reject conflicting `Transfer-Encoding` /
  `Content-Length` smuggling (`400`). Allowlist entries are anchored
  (`^(?:...)$`) case-insensitive regexes matched against `host` or
  `host:port`. Localhost, private, link-local, CGNAT, benchmark, TEST-NET,
  reserved IPv4/IPv6 (including NAT64, 6to4, Teredo, documentation, and
  site-local) addresses and `.local`/`.localhost` names are rejected before
  and after DNS resolution (`is_blocked_ip`), connections pin to the
  validated IP, and active client tunnels shut down on drop.
- **Sensitive-path masking:** both worlds deny reads (and writes in
  `WorkspaceWrite`) on `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`,
  `~/.docker`, `~/.config/gh`, `~/.config/gcloud`, `~/.azure`,
  `~/.config/op`, `~/.config/helm`, `~/.config/git`, `~/.config/hub`,
  `~/.config/heroku`, `~/.config/vercel`, `~/.config/netlify`,
  `~/.config/wrangler`, `~/.config/fly`, `~/.config/doctl`,
  `~/.config/terraform`, `~/.terraform.d`, `~/.config/rclone`,
  `~/.config/restic`, `~/.config/borg`, `~/.config/age`, `~/.config/sops`,
  `~/.config/1password`, `~/.config/Bitwarden`, `~/.config/Code`,
  `~/.config/google-chrome`, `~/.config/Signal`, `~/.config/Slack`,
  `~/.config/discord`, `~/.password-store`, `~/.local/share/keyrings`,
  `~/.mozilla`, `~/.cache/meerai`, `Library/Keychains`, `.netrc`, `_netrc`,
  `.npmrc`, `.pypirc`, `.git-credentials`, `.gitconfig`, `.bash_history`,
  `.zsh_history`, `.cargo/credentials`, `.cargo/credentials.toml`,
  `.gem/credentials`, `.m2/settings.xml`, `.pgpass`, `.my.cnf`, and the
  meerai config/data dirs, plus bounded workspace sensitive files
  (`is_sensitive_path`, depth ≤ 8, max 1024 files, including gitignored
  `.env*`). bwrap masks with `--tmpfs`/`--ro-bind /dev/null` after `--bind`.
- **Fallback:** `HostWorld` (path guards only) with a startup stderr
  warning when the probe fails or `MEERAI_DISABLE_SANDBOX` is set.
  `sandbox.require_for_shell`/`require_for_scripts` refuse `HostWorld`
  (fail closed). The CLI always injects a detected world; a library
  embedder that constructs `CodeTools::new` or `SearchAsCodeToolset::new`
  without one gets a `HostWorld` that carries a warning (§5.3).
- **Limits:** captured stdout/stderr capped at 1 MiB per stream while
  draining; on Unix `pre_exec` sets `RLIMIT_FSIZE` (1 GiB) and
  `RLIMIT_CORE` (0).
- **Strict environment:** `sandbox.strict_env` clears the child
  environment and keeps only `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`,
  `TERM`, `TMPDIR`, `PWD`, `LANG`, and `LC_*`; the secret scrub also runs
  on the child environment. Tighten-only from a project file.
- **Explicit escape:** a sandboxed `code-shell` run whose output matches a
  write-denial marker offers one `ApprovalKind::SandboxEscape`. An accepted
  rerun uses `SandboxPolicy::Unrestricted` with the same environment scrub.
  Turn and session grants cover later shell calls in that scope. `plan` mode
  and `sandbox.require_for_shell` never offer it, and the hidden
  `unsandboxed` flag is not in the model schema.
- **Interpreter hardening:** `sac-run_script` runs `python3 -I -B`; Node
  gets `--permission` (or `--experimental-permission`) with
  `--allow-fs-read=<cwd>` when the probe succeeds. Script `path` arguments
  pass `resolve_for_read`.

### 2.4 Secret handling

- **Environment scrub** (`scrub_command_env`, `meerai-tools/src/code/shell.rs`):
  before spawning `shell`, `sac-run_script`, or an LSP server, the child
  environment drops 56 named credential variables (provider keys,
  `MEERAI_VAULT_PASSPHRASE`, `MEERAI_HUB_VAULT_PASSPHRASE`,
  `GITHUB_TOKEN`, `GH_TOKEN`, `GITLAB_TOKEN`, `NPM_TOKEN`, `PYPI_TOKEN`,
  `CARGO_REGISTRY_TOKEN`, `HF_TOKEN`, `VAULT_TOKEN`, `SLACK_TOKEN`,
  `DISCORD_TOKEN`, AWS keys, and others) and any name ending in one of 22
  suffixes (`_API_KEY`, `_ACCESS_KEY`, `_API_TOKEN`, `_ACCESS_TOKEN`,
  `_AUTH_TOKEN`, `_SESSION_TOKEN`, `_REFRESH_TOKEN`, `_BEARER_TOKEN`,
  `_BOT_TOKEN`, `_SECRET`, `_SECRET_KEY`, `_CLIENT_SECRET`, `_PRIVATE_KEY`,
  `_PASSWORD`, `_PASSWD`, `_PASSPHRASE`, `_CREDENTIAL`, `_CREDENTIALS`),
  case-insensitively, plus caller-configured extras. The named list also
  covers path-pointer variables that redirect tools to unmasked files:
  `AWS_SHARED_CREDENTIALS_FILE`, `AWS_CONFIG_FILE`, `DOCKER_CONFIG`,
  `PGPASSFILE`, `NPM_CONFIG_USERCONFIG`, `GIT_CONFIG_GLOBAL`,
  `GIT_CONFIG_SYSTEM`, `NETRC`, `CURL_HOME`, `SSH_AUTH_SOCK`, and
  `GIT_ASKPASS`.
- **Redaction** (`redact_run_with_secrets`/`redact_text_with_secrets`/`redact_text`, `meerai-agents/src/redact.rs`):
  Three-layer redaction replaces matches with `[REDACTED:<kind>]`:
  1. exact literal scrubbing for known active Hub vault secrets and connector
     secrets (minimum 8 characters, matched longest-first);
  2. structural and unambiguous bare-token patterns — Anthropic `sk-ant-`,
     Stripe live keys (`sk_live_`/`rk_live_`), OpenAI/OpenRouter `sk-`, Google
     `AIza`, GitHub `gh[pousr]_`/`github_pat_`, AWS `AKIA`/`ASIA`, Slack
     `xox*`, JWTs, case-insensitive `Bearer` tokens, `Authorization`/API-key
     headers, URI userinfo credentials (`scheme://[user]:pass@`), sensitive URL
     query parameters, and PEM private keys (including alphanumeric labels);
  3. generic contextual key/value assignment matching for quoted and
     secret-shaped unquoted values on sensitive key stems (`*_api_key`,
     `*_token`, `*_secret`, `password`, `credentials`, etc.) while skipping
     placeholders (`$VAR`, `${VAR}`) and ordinary code identifiers.
  Applied to observation stdout/stderr/hint, `ToolOutput` text, `FileChange`
  diffs, dispatch errors, and connector server logs, immediately after a tool
  run and before spill, the session log, UI events, and model text. The
  original value is discarded; there is no log-only copy. Paths are not
  redacted.
- **Credential storage** (`meerai-providers/src/secrets/vault.rs`):
  `VaultSecretStore` encrypts both API keys and ChatGPT plan OAuth credentials
  with ChaCha20-Poly1305 in `vault_secrets`; the 256-bit DEK is generated on the
  first write and stored in the OS keychain (macOS Keychain, Linux Secret
  Service, Windows Credential Manager) under service `meerai` and a per-database
  `vault-master-key-v1-<id>` account. macOS reads via `/usr/bin/security` and
  writes via `/usr/bin/security -i` over stdin (after identifier validation
  and buffer zeroization so secrets never enter argv/`ps`). Because the
  keychain grants access to Apple's tool rather than to the meerai binary, a
  rebuild or upgrade keeps the grant, and any process that runs as the user can
  read the item through the same tool. The vault is an at-rest control, not a
  same-user boundary (see residual risk 7). Without a keychain,
  `MEERAI_VAULT_PASSPHRASE` derives the key with Argon2id and the vault fails
  closed rather than writing plaintext. Each write uses a fresh 96-bit nonce and
  the provider id as AAD; OAuth refresh is one `BEGIN IMMEDIATE` transaction.
  `list_providers`/`auth list` never print a token. Key resolution order: stored
  credential (API key or OAuth access token) → configured `api_key` → provider
  env vars from the bundled catalog. Config secrets support `${VAR|default}` and
  `{env:VAR}` expansion.

### 2.5 Injection screening

`screen_run`/`screen_untrusted_text` (`meerai-agents/src/screen.rs`) scan
tool output, repository instructions, and definition text with 10 static
heuristics: five instruction-override phrases (`ignore previous
instructions`, `disregard prior instructions`, `forget previous
instructions`, `override system prompt`, `new system instructions`) and
five spoofed role markers (`<|im_start|>system`, `<|system|>`, `[INST]`,
`### System:`, `<system-prompt>`). Flagged text is wrapped in
`<untrusted_content>` with an explicit warning header. Best-effort, not a
guarantee (§5.1).

### 2.6 Untrusted-input boundaries

- **Repository instructions.** `compose_system_prompt`
  (`meerai-agents/src/prompt.rs`) reads root `AGENTS.md` and
  `.meerai/instructions.md` (32 KiB per file, 64 KiB block, truncation
  markers) and screens them before insertion. Scoped directory `AGENTS.md`
  files (16 KiB, max 8 per turn) are injected as `RuntimeContext` user
  messages when an authorized tool touches their directory.
- **Agent and skill definitions.** `load_definitions`
  (`meerai-common/src/definitions.rs`) is read-only discovery at the
  project root: `.meerai/agents/*.md` and `.meerai/skills/*/SKILL.md`, then
  `.agents/...`, then `.claude/...`; `.meerai` wins duplicate ids; symlinks
  are skipped with a warning; nothing is copied or created. Definitions supply
  **prompt text** and, for agents, `permissions` that join a subagent's policy
  as agent rules. `allow` entries are dropped with a warning, so a definition
  tightens but never grants; `tools` and `allowed-tools` warn and are ignored.
  There is no tool registration, script, or sandbox implication. Skill
  descriptions enter the prompt
  as an untrusted, screened index capped at 8 KiB. The read-only `skill-load`
  tool returns `SKILL.md` or one supporting file, capped at 16 KiB. It accepts
  only a listed file name, rejects path separators and symlinks, and never
  leaves the skill directory. Explicit `--skill` text is capped at 16 KiB per
  definition and 32 KiB total. An agent `model` containing `:` is ignored (no
  provider switch).
- **Project configuration.** `merge_project_settings`
  (`meerai-common/src/settings.rs`) is tighten-only: permissions merge as
  project `ask` → user → project `deny` (`allow` dropped with a warning;
  invalid shapes drop the block); `context` overrides field by field with
  `max_session_tokens`/`max_turn_secs` clamped (a project cannot raise a
  cap, disable the turn clock, or introduce a clock the user did not set);
  `sandbox` flags can only tighten; `active_provider`, `active_model`,
  `providers`, `approval_mode`, `sessions`, and `hooks` blocks are ignored
  with warnings. A project `recovery_model` containing `:` is dropped. A
  malformed file warns and is ignored; startup never aborts.
- **Tool arguments.** Deserialized against schemars draft-07 schemas
  before execution; the lenient parser repairs malformed JSON and coerces
  values to the schema (`meerai-core/src/lenient.rs`). Invalid arguments
  return `ToolError::WrongArguments` without invoking the tool and are not
  retried.

### 2.7 Hooks

User hooks (`~/.config/meerai/hooks.json`) and project hooks
(`<project-root>/.meerai/hooks.json`) run shell commands on 13 lifecycle
events: `SessionStart`, `UserPromptSubmit`, `PreToolUse`,
`PermissionRequest`, `PostToolUse`, `PostToolUseFailure`, `Stop`,
`PreCompact`, `PostCompact`, `SubagentStart`, `SubagentStop`, `SessionEnd`,
`TurnFailed`.

- **Trust gate.** Project hooks load only with
  `MEERAI_TRUST_PROJECT_HOOKS=1|true|yes`, user `hooks.trust_project: true`,
  or the canonical project root in user `hooks.trusted_projects`
  (`meerai hooks trust|untrust|status`). The TUI path prompts once on a
  terminal and defaults to no. A project file cannot trust itself: its
  `hooks` settings block is discarded during merge. `hooks.enabled: false`
  disables both sources.
- **Execution.** Entries are
  `{ event, matcher, if, command, baseline_file, timeout_ms, fail_closed }`.
  Matching hooks run concurrently with a 10 s default timeout (60 s max;
  out-of-range values warn and reset). JSON on stdin carries `event`,
  `session_id`, `turn_id`, `tool_name`, `tool_input`, `tool_output`,
  `prompt`, `error`, `cwd`. Exit `0` passes (stdout JSON may carry a
  decision), exit `2` blocks with the stderr reason, other codes pass with
  a recorded `exit code N` reason. Spawn/timeout failures pass unless
  `fail_closed`. Decisions: `hookSpecificOutput.permissionDecision` for
  `PreToolUse`; `decision: "block"` for `Stop` (continues the turn once).
  `UserPromptSubmit` block fails the turn with `ErrorCode::Config`.
  `TurnFailed` is observational.
- **Tighten-only.** A hook `Allow` converts a tier-default `Ask` to
  `Allow` only when no explicit rule matched and the path is inside the
  workspace; it cannot override `plan`, an explicit `deny`/`ask` rule, or
  the outside-workspace approval. `Ask` can raise `Allow` to `Ask`;
  `Deny`/`Block` always deny, including reads in `plan`.
- **Logging.** Every firing logs `HookFired` (with `HookDetail`) and emits
  `AgentEvent::HookCompleted`; the TUI shows a System line and headless
  NDJSON carries the event. `meerai hooks verify` installs a user `Stop`
  hook with a per-project failure baseline (first failing run records, later
  runs block only new names, a pass clears).
- **Boundary.** Hooks run host commands with the user's privileges
  **outside** `ExecutionWorld`. Hook output is untrusted and truncated,
  not redacted (§5.8).

### 2.8 Subagents

`SubagentToolset` (`meerai-agents/src/subagent.rs`) enforces structural
containment:

- **Depth-1 isolation:** `ChildToolsetFilter` rejects any `subagent-*`
  tool; children cannot spawn children.
- **Read-only built-ins:** `explore` (4 steps) and `plan` (16 steps) are
  restricted to `READ_ONLY_SUBAGENT_TOOLS` (`code-read_file`,
  `code-list_dir`, `code-grep`, `code-glob`, `retrieval-repo_map`,
  `lsp-go_to_definition`, `lsp-find_references`, `lsp-get_diagnostics`)
  and forced into `ApprovalMode::Plan`. `build` (32 steps) and `general`
  (16 steps) write under the parent's mode. A finite step budget clamps to a
  finite parent `max_steps_per_turn`; the default parent budget is unlimited.
- **Custom definitions:** a repository-defined agent is offered to
  `subagent-run` only when its `mode` is `all` or `subagent`. It runs
  write-capable under the parent's mode, inherits the parent rules, and adds its
  own `permissions` after them. `allow` entries are dropped, so a definition
  can tighten but never grant; a definition that denies `edit` stays read-only
  in practice.
- **Forwarded approvals and inherited world:** child approvals route to
  the parent overlay; the parent session token cap propagates; child tools
  inherit the parent's `ExecutionWorld`. Usage rolls up into parent
  counters. `question-ask` and `acp-run` are not registered for children.

### 2.9 ACP external backends

`meerai --acp` spawns `agy acp`; `AcpWorker` mirrors turns into the session
log and forwards permission requests as `ApprovalKind::ExternalAgent`.
The native agent can delegate one task via `acp-run` in a child session.
The decision is **advisory**: the external process executes its own tools
under its own policies. meerai's rules, path guards, `ExecutionWorld`, and
redaction do not apply; the adapter inherits provider credentials. `plan`
refuses `--acp` and denies `acp-run`. Full boundary: [acp.md](acp.md) §5.

### 2.10 MCP servers

`meerai-mcp` connects external servers declared in `.mcp.json`. A server is a
new capability and a new trust boundary, so it gets four controls.

**Trust is per project and content-bound.** A project `.mcp.json` never runs on
its own. `McpSettings::trusted_projects` stores the SHA-256 of the file bytes
next to the project root, so editing the file drops trust and the next run asks
again. A path-only record would let a pushed change to `command` execute
silently. The first interactive run prompts once; a headless run, a piped stdin,
or a declined prompt leaves the project untrusted and the servers listed as
`needs trust` rather than silently absent. A project file can only tighten a
user-declared server: disable it, mark it `read_only`, or narrow its tool
allowlist. It cannot add one.

**Every call is a policy decision.** MCP tools carry `PermissionAction::Mcp`
with a `"<server>/<tool>"` resource. They do not inherit `webfetch` rules. `plan`
mode is a hard gate: no server is registered and no MCP process starts, and
`PolicyEngine` denies every `mcp` call regardless of rules, grants, a `read_only`
declaration, or a tool's `readOnlyHint`. An unmatched `mcp` call asks in `ask`
and `auto` rather than falling to a generic allow, and an explicit `deny`
outranks a grant for the same resource.

**Server text is untrusted.** Tool schemas, descriptions, and outputs come from
a peer. Descriptions are withheld entirely when `detect_injection_signals`
matches, rather than wrapped, because a wrapper would become permanent prompt
boilerplate. Length is capped at 1 KiB. Results pass the normal
`redact`/`screen_run`/spill pipeline like any other tool output.

**Admission is budgeted.** A server whose schemas exceed about 2,000 tokens is
not admitted in full. `McpToolset` exposes that server's own
`mcp__<server>__load_tool_schema` plus one line per tool, and a schema enters the
prompt only when the model asks for it. Loaded schemas are capped at 12 entries
and about 4,000 tokens per toolset, so a long turn cannot refill the prompt
through repeated loads. `contain()` accepts a tool name only once its schema is
loaded, so a tool that was never admitted cannot be called. Tool definitions are
rebuilt between steps, which is what lets a mid-turn admission reach the next
request.

**Admission and startup are bounded.** Each indexed server gets its own
`mcp__<server>__load_tool_schema`, and the listing it emits is capped at the
full admission budget, so a large server cannot flood the prompt. A connection
attempt, including the handshake and the tool listing, is bounded by the
server's `timeout_ms`, and one attempt per server is shared by concurrent
callers. Diagnostic text is sanitized and capped before it reaches any report.

**Built-in toolsets use the same admission.** `meerai_core::LazyToolset`
wraps a toolset whose schemas exceed 800 tokens. It exposes one
`<toolset>-load_tool` loader plus a one-line index, and a schema enters the
prompt only when the model asks for it. Loaded schemas are capped at 12
entries and 4,000 tokens per toolset. `contain()` accepts a tool name only
once its schema is loaded, so a tool that was never admitted cannot be called.
The loader is a `Read` effect. The host wraps the Hub manager toolset and the
MCP auth toolset; the wrapper is a context control, not a policy change, so
`PolicyEngine`, hooks, and the approval gates still decide every call.

**The child is env-scrubbed.** A stdio server inherits the process environment
minus every name from `meerai_core::redact::SENSITIVE_ENV_NAMES` and the
sensitive suffix list. `${VAR}`/`{env:VAR}` references in `.mcp.json` expand
only at connect time, so the parsed config, session log, and error messages
never hold the value. A stdio server's stderr is piped into a bounded 200-line
tail and appended to a connect failure, so launcher output never reaches the
terminal or the alternate screen. `readOnlyHint` is a server claim: `read_only`
in the file is the user's assertion, and the hint alone never widens policy.

What these controls do not do: a stdio server runs as the user, outside
`CodeTools` and `ExecutionWorld`. It has its own filesystem view and its own
network access. MCP is an extension, not a sandbox boundary.

### 2.11 Budgets and circuit breakers

`max_steps_per_turn` can cap the turn (default `0`, unlimited; a positive value
caps it, and `step_limit_continuations` (default 2) can extend a cap; the
absolute final step strips tools and asks for a summary; subagents get no
continuations). The per-turn idle deadline
(`max_turn_secs`, default 1800, `0` disables; restarted by each stream event
and each completed step, with human waits paused out; cumulative across
recovery and `loop_auto_continue` turns for one user prompt; a subagent child
gets the parent's remaining turn time minus a 5 s margin, with a 1 s minimum,
so it normally fails its own turn first), per-tool timeout (default 120 s; `0`
normalized to none; transient retries restricted to `EffectClass::Read`),
`no_progress_fail_steps` (default 12; a turn that stalls on file edits or
execute/external calls without a file change, non-file write, or mutating
delegation fails; read-only steps do not count; a diagnostic notice fires at
two thirds), and an optional session token cap with a Spend approval pause
bound runaway execution by default. `FailureTracker` uses per-tool streaks
and a bounded sliding window (`16` entries) with hex/number-normalized
failures and per-tool success resets: the 3rd identical failing call injects
a diagnostic and the 4th fails the turn (the 3rd identical multi-tool batch
diagnoses and the 4th reports `loop detected`); `NoProgress` is disabled in
`plan` and without mutating tools. Dynamic polling tools
(`loop-status`, `hub-observe`, `hub-follow`, `lsp-get_diagnostics`) are
exempt from `RepeatedRead`; `RepeatedRead` diagnoses on the 4th repeat and
fails the 6th; `ReadOnlyDrift` diagnoses at 24 and fails at 40 consecutive
read-only steps (or diagnoses at 6 and fails at 10 redundant read-only steps;
both configurable via tighten-only settings and exempt in `plan` mode);
`StreamRepetition` aborts runaway text/reasoning repetition mid-stream,
discards the partial item, retries once with `STREAM_REPETITION_NOTICE`, and
fails on a second hit or after 3 consecutive similar tool-less replies;
`LoopState::total_rounds` enforces a monotonic cap
(`MAX_TOTAL_LOOP_ROUNDS = 96`) even when `loop-plan` resets `rounds`. Provider
retries are status-classified, 3 attempts, jittered backoff capped to remaining
turn time; `MAX_RECOVERY_ATTEMPTS` (`1`) and `Budget`/`StepLimit` tracking
stay cumulative per user prompt across follow-up turns.

Credential vault initialization is silent when the OS keychain is available:
meerai generates a 256-bit data key on the first write and stores it under
service `meerai`. On a host without a keychain it requires
`MEERAI_VAULT_PASSPHRASE` and fails closed; it never falls back to plaintext.
Per-database keychain accounts prevent two databases from sharing a key. A
missing key is terminal: meerai does not guess or silently replace it. The
operator must restore the key or run `meerai auth reset-vault`, which deletes
all ciphertext and creates a new key. Reset is explicit and confirmed.

Model routing adds a USD ledger: `RoutingCoordinator` caps spend from the
default route's `max_cost_usd`, shares global and per-provider semaphore
permits across the main turn, compaction, and subagents, and raises a Spend
approval before the next step. Manual subagents are clamped: `plan` forces a
read-only child, the child mode cannot exceed the parent, `allowed_tools` can
only narrow a preset, and step/token/cost caps stay within the parent.

### 2.12 Session privacy and retention

Session directories are `0700` and the SQLite database plus session lock files
are `0600` on Unix, re-tightened on open. Private file helpers (`fs_perms`)
write atomically via `0600` (`O_CREAT | O_EXCL`), `sync_all`, and `rename`,
and both `write_private_sync` and `set_mode_sync` inspect `symlink_metadata`
and refuse symlinks. The `sessions` row records cwd, git
branch/SHA, title, model, approval mode, lineage, and timestamps.
Retention is user-controlled only: manual `sessions prune`, opt-in
`sessions.auto_prune_days`/`keep` (active session always spared), and
startup cleanup of empty sessions older than six hours that are not open.
A project file cannot control retention. Windows has no mode enforcement (§5.4). Cross-process `SessionLock`
(`session.lock`, `0600` on Unix) uses `std::fs::File::try_lock` so two
processes cannot write or delete the same live session concurrently;
`Session::fork_stored` reads events without taking the write lock.

### 2.13 Headless API daemon (`meerai-daemon`, `daemon` feature) & Flutter desktop bridge

- **Archived browser SPA & native FFI bridge boundary:** The legacy React/Wasm browser SPA and Hub Flow Board are archived under `archive/` and no longer served by `meerai daemon`. The standalone Flutter desktop app (`meerai-desktop`) connects exclusively over HTTP/SSE (`AgentApiClient` strictly scoped to `/api/*`, `HubApiClient` strictly scoped to `/api/hub/*`). Its bundled native Rust C-ABI bridge (`meerai-desktop/rust`, wrapping `meerai-client-core` and `meerai-protocol`) performs in-memory parsing, markdown AST generation, syntax highlighting, slash-command completion, and DTO validation, and additionally exposes an opt-in local PTY (`rust/src/pty.rs`) for the Agent drawer Terminal tab. The PTY spawns a user-level shell directly under the desktop user's OS account and inherits its own OS policy (it is not a sandbox). The bridge holds zero daemon vault, policy, or network authority. Remote target bearer tokens use the dedicated `remote_api_token` keychain slot and never fall back to sending the local operator Basic secret to a remote URL.

- **Exposure modes & bind policy:** Default `ExposureMode::LocalOnly` binds strictly to `127.0.0.1` (default port `28860`). `ExposureMode::LocalTunnel` keeps the `127.0.0.1` bind (zero inbound LAN/WAN ports) while allowlisting explicit `https://` `public_origins` for reverse-proxy or Cloudflare Tunnel access. `ExposureMode::RemoteServer` permits configuring a non-loopback `bind_addr` behind an `https://` TLS-terminating reverse proxy. Host server defaults live only in `<config_dir>/meerai/server.yml`, never in project `.meerai/`.
- **Fail-closed authentication:**
  - `LocalOnly` launch surfaces default to Basic auth (`meerai` / `12345678`, constant-time compare via `subtle`) unless `--password`, `MEERAI_SERVE_SECRET`, or `--auth` sets another password (never written to `server.yml`, session logs, or browser storage). Server instances configured with `ServeAuth::None` fail closed (`401`) on privileged parity endpoints; snapshot, SSE, session creation, and prompt routes stay open on loopback.
  - `LocalTunnel` and `RemoteServer` fail closed on startup if `ServeAuth::None` is combined with no Cloudflare Access config, or if `DEFAULT_SERVE_SECRET` (`12345678`) is configured.
  - **Session cookies & local bootstrap:** `POST /api/auth/login` verifies credentials and issues a CSPRNG opaque `meerai_session` cookie (`HttpOnly; SameSite=Lax`, plus `Secure` when accessed over a non-loopback public origin), stored server-side as a SHA-256 hash. `GET /api/auth/bootstrap` consumes a single-use short-lived token for local launcher redirects.
  - **Cloudflare Access JWT verification:** When `CloudflareAccessConfig` is configured, requests carrying `Cf-Access-Jwt-Assertion` (or `CF_Authorization` cookie) are verified against the team's JWKS (`RS256`, `iss`, `aud`, `exp`, and optional `allowed_emails`), failing closed (`401`, `403` for email mismatch, `503` when JWKS is unavailable with no valid cached key). Basic-auth and Cloudflare JWT failure backoffs are isolated so unauthenticated Basic probes cannot lock out valid JWT requests.
  - **Opt-in Bearer API tokens (`api_token`):** External API clients can authenticate with `Authorization: Bearer <token>` when configured via `MEERAI_API_TOKEN` or the OS keychain slot `daemon-api-token` (`meerai daemon secret --slot api_token`). `BearerToken` validates length/characters, refuses `DEFAULT_SERVE_SECRET`, stores only the SHA-256 hash in memory, compares in constant time (`subtle`), redacts `Debug`, and uses an isolated `bearer_backoff` bucket so invalid Bearer probes cannot lock out Basic or Cloudflare Access auth.
  - **Fail-closed CORS allowlist (`cors_allowed_origins`):** Default empty (`[]`) emits zero CORS headers and rejects `OPTIONS` with `405`. Non-empty lists require `LocalTunnel` or `RemoteServer` exposure and validated `https://` `PublicOrigin` entries (no wildcards `*`, paths, queries, or userinfo). `Host` validation runs first and is never relaxed by CORS. Listed cross-origins receive exact single-origin `Access-Control-Allow-Origin`, `Access-Control-Allow-Headers: Authorization, Content-Type, Last-Event-ID`, and `Vary: Origin`; unlisted cross-origins receive `403` with zero CORS headers.
  - **Health vs daemon status & webhooks:** `GET /api/health` is an unauthenticated liveness check returning exposure/port/hub flags only; `GET /api/daemon/status` is a privileged authenticated route. `POST /api/hub/hooks/{id}` remains authenticated by per-trigger webhook secrets (not operator Basic/JWT auth) and requires a scoped edge bypass if routed through Cloudflare Access.
- **Opt-in desktop plugins (`meerai-desktop`):** Desktop integrations (including `cloudflared`) are disabled by default in `<config_dir>/meerai/desktop.yml` (`0o600` on Unix) and perform zero binary probes, keychain reads, tray additions, or subprocess spawns while disabled. When enabled, `cloudflared` resolves a user-installed binary only (never bundled) and runs as an external OS process that keeps its own OS policy (not a sandbox). Managed tunnel tokens live in the OS keychain (`plugin-cloudflared-token` via `meerai daemon secret --slot cloudflared_token`), pass solely through the `TUNNEL_TOKEN` environment variable (never CLI args, YAML, or logs), and are scrubbed from captured plugin logs. Enabling `cloudflared` never weakens `ExposureMode` or fail-closed origin auth.
- **CSRF / cross-origin guards:** Mutating `POST`/`PUT`/`PATCH`/`DELETE` `/api/*` requests verify `Host` against `OriginPolicy` (loopback `127.0.0.1:<port>`/`localhost:<port>` plus configured `https://` `public_origins`), an exact matching `Origin`, and `application/json` content type for body-carrying methods (`DELETE` ignores `Content-Type`).
- **Session root containment:** `POST /api/sessions` accepts a `cwd`, which is how
  the browser opens a second session at a new root. The path is canonicalized,
  must be a directory, and must resolve to the launched workspace or below it.
  With `ServeAuth::None` a `cwd` outside that root returns `401`, the same rule an
  ACP session follows, so an unauthenticated loopback caller cannot root a
  session and its file tools anywhere on disk.
- **No secret exposure in HTTP or Wasm:** API keys and OAuth tokens are never
  returned by `/api/providers` or `/api/snapshot` (`configured` + status badge
  only) and never persisted in browser storage.
- **Host filesystem listing:** `GET /api/fs/list` is a privileged route, so it
  needs Basic auth and fails closed under `ServeAuth::None`. It lists directory
  names and paths only, never file contents, and it is the only route that reads
  outside the workspace. An attachment path outside the workspace still needs a
  granted external working directory before a read tool can open it, so listing
  does not widen tool authority. The route returns forward-slash paths on every
  platform and strips Windows verbatim (`\\?\`) prefixes, so a returned path is
  safe to echo back as a query parameter.
- **Flutter output hardening:** The native Flutter client renders model, tool,
  file, diff, title, and repository text as text widgets. Markdown HTML stays
  text, links are scheme-checked, and theme values are validated before use.
  The archived React SPA under `archive/` is not served by the daemon.

### 2.14 Supply chain

- **CI audit:** `deny.toml` + `EmbarkStudios/cargo-deny-action@v2` run
  `--all-features check advisories licenses bans sources` on every
  push/PR, denying known vulnerabilities and yanked crates and enforcing
  permissive OSI licenses.
- **Release integrity:** three targets build with per-archive `.sha256`
  files and `SHA256SUMS.txt`; installers verify checksums.
- **Conditional signing:** `release.yml` signs macOS binaries
  (`codesign` + `notarytool`) when `APPLE_CERTIFICATE` and notarization
  secrets are set, and Windows binaries (`signtool`, SHA-256 + timestamp)
  when `WINDOWS_CERTIFICATE` is set. Without those secrets, archives
  publish unsigned (§5.6).

### 2.15 Web tools

- **Policy.** `web-fetch` and `web-search` (`meerai-tools/src/web/`) declare
  `EffectClass::External` with the `webfetch` action. `plan` denies and
  hides them; `ask` requests an approval; `auto` allows them. A project
  file cannot grant them.
- **URL guard.** `web-fetch` accepts `http`/`https` only, rejects URL
  userinfo, and resolves the host before each request. Loopback, private,
  link-local, CGNAT, benchmark (`198.18.0.0/15`), TEST-NET, reserved IPv4/IPv6
  (NAT64, 6to4, Teredo, documentation, site-local), broadcast, multicast, and
  IPv4-mapped private addresses are refused, as are `localhost` and `.local`
  names. Both `web-fetch` and `web-search` connect through a client pinned to
  the addresses just validated, so a second DNS lookup cannot swap in an
  address the guard never saw. Redirects are followed manually in `web-fetch`,
  at most five, with the guard re-applied to each hop. A redirect must stay on
  the approved host and port, and may only upgrade `http` to `https`; any other
  destination is refused before the next request and has to be fetched on its
  own, so a single approval cannot be spent on an origin the user never
  allowed. Policy and execution share one URL parser, so the `url`, `uri`, and
  `link` argument forms always authorize exactly the URL that is fetched.
- **Limits.** Bodies stop at 2 MiB and output at 60,000 characters. HTML is
  reduced to plain text; binary content is refused.
- **Search.** `web-search` queries DuckDuckGo over HTTPS without an
  account through the same `resolve_target` + DNS-pinned `client_for` guard.
  It returns titles, URLs, and snippets only; it does not fetch
  pages and reports a blocked provider without retrying.
- **Residual risk.** A configured HTTP proxy still resolves names itself, so
  the pin does not apply through a proxy; a proxy is outside the guard's
  reach. The tools are policy gates, not a kernel boundary. In
  `auto` mode the model can send arbitrary URLs and queries, so treat this
  as an egress channel.

### 2.16 Hub workspace tools and channel connectors

- **SHA-256 workspace tools trust.** Custom scripts under `<workspace>/.meerai/tools/*.yml`
  are SHA-256 hashed (`hub_trusted_tools`). Pre-existing tool definitions stay `NeedsTrust` until
  explicitly trusted by the operator (or modified via Hub Workspace Settings). Non-`full`
  `support` and `content` Hub workers may execute enabled custom tools only when the workspace's
  tools hash is `Trusted` and the `custom-<id>` tool is granted by exact name or explicit
  `custom-*` prefix in `capabilities.tools` (`allow` or `ask`, honoring last-rule-wins `deny` and
  never matching catch-all `*`/`**` wildcards); `code-shell` stays hidden.
- **Channel connectors.** Per-workspace connector manifests live in
  `<workspace>/.meerai/connectors/*.yml` (plus optional bridge-server files under
  `<workspace>/.meerai/connectors/<id>/`) with zero hardcoded platform templates. Trust is
  per-connector SHA-256 bound (`hub_trusted_connectors_v2`, refusing symlinks and capping asset
  dirs at 512 files / 16 MiB); untrusted or disabled connectors never run, resolve secrets, or
  request secrets, and `base_url` allows only `https://` or loopback `http://127.0.0.1` /
  `http://localhost` / `http://[::1]` without userinfo, query, or fragment. Secrets live
  AEAD-encrypted in Hub `vault_secrets` (`kind = 'env'`, isolated from provider keys). Connector
  HTTP requests disable redirects (`redirect::Policy::none()`) and `reqwest` errors map to fixed
  static strings without secret substrings. Connectors support `push` and `poll` transports only so
  `meerai daemon` remains loopback-only (`127.0.0.1`); inbound webhooks stay on Hub webhook triggers.
  Optional Hub-managed local connector servers (`server:` block, max 4 per workspace) spawn
  directly via `argv` inside workspace-contained `cwd`, scrub host credentials via
  `is_sensitive_env_with`, inject an ephemeral 256-bit `MEERAI_CONNECTOR_TOKEN` plus only
  declared vault secrets, redact captured logs with `redact_text`, and run as external host
  processes outside `ExecutionWorld` (not a sandbox). Inbound channel events enforce `sender_policy`
  (`allowlist` default), `check_agent_and_workspace_budget`, `screen_untrusted_text`, `hub-ops`
  blocking with `connector:<id>:<thread_key>` namespacing, and workspace/connector/pending/chat/sender
  checks before invoking existing `HubRunner` decision methods. Declarative connector UI rows (`ui.panel`)
  render strictly via allowlisted UI primitives (no raw HTML or scripts), validate `link` rows to
  `http://`/`https://`, bound and `redact_text`-filter optional `hub_v1` `GET /ui` responses, and
  dispatch `custom` panel actions only for `action_id` entries declared in the trusted manifest.
- **Worktree isolation and run chains.** `GitWorktree` workers resolve worktree
  directories via collision-resistant hashes (`worktree.rs`), serialize per-path
  creation and removal under an in-process mutex table, and honor the worktree
  CWD in both `open_or_create_thread` and `open_or_create_latest_thread`. Hub
  agent run chains enforce bounded chain depth alongside per-window cost limits.

### 2.17 Hub audit log, run retention, and the MCP endpoint

- **Audit log is append-only and secret-free.** `hub_audit` (schema v15) records
  `actor_kind`, `actor_id`, `action`, `target_kind`, `target_id`, `outcome`,
  `detail`, and `source_ip` for every operator, orchestrator, scheduler, and
  webhook action. Refusals are recorded as `denied`, so probing leaves a trace.
  `detail` is truncated to 2 000 characters, and webhook tokens are recorded only
  as `rotated` or `revoked` — never the token text. A failed audit write logs to
  stderr and never fails the caller, so audit cannot become a denial-of-service
  path.
- **Retention prunes projections, not history.** `prune_finished_runs_before`
  deletes only terminal `hub_runs` rows (`done`, `failed`, `cancelled`,
  `interrupted`) older than the cutoff, plus their `hub_webhook_dedup` rows. It
  never touches `session_events`, so the session log stays authoritative and a
  pruned run remains readable in its thread. `run_retention_days` defaults to `0`
  (pruning disabled) and a positive value enables it; `audit_retention_days` defaults
  to `0` too.
- **MCP endpoint is off by default and adds no authority.** `POST /mcp`
  (`crates/meerai-hub/src/mcp_server.rs`) answers MCP `2026-07-28` JSON-RPC
  (with legacy `2025-11-25`/`2025-06-18` fallback) only when
  `mcp_server_enabled` is `true`; otherwise it answers `404`. `GET` and `DELETE`
  return `405` (`Allow: POST`). It is dispatched after `authenticate_operator`,
  so it inherits the same operator auth and `Host` checks as every other route,
  and it binds no second listener. To support machine-to-machine MCP clients,
  `POST /mcp` allows an absent `Origin` header, while rejecting any present
  invalid or duplicate `Origin` with `403 Forbidden`. All `/api/*`
  state-changing routes still require `Origin`. Its six tools read hub state
  (`readOnlyHint: true`) and one (`hub_run_agent`, `readOnlyHint: false`) starts
  a run through `run_manual_with_attachments`, which means `PolicyEngine`, spend
  caps, workspace scoping, and approval gates apply unchanged. Every tool call
  and every refusal writes an audit row. Tool results are capped at 32 000
  characters.

### 2.18 Native LLM proxy

The [profile loader](../crates/meerai-common/src/llm_network.rs) reads
`llm_network` from `config.yml` once per profile at startup. In `require_proxy`
mode, only a literal loopback socket can act as the proxy. In `wireguard` mode,
the [WireGuard module](../crates/meerai-providers/src/wireguard/mod.rs)
reads either a `.conf` file specified by `llm_network.config` in `config.yml`
or the profile's encrypted `vault.wireguard.v1` config from the
[AEAD vault](../crates/meerai-providers/src/secrets/vault.rs), rejects
routing/hook directives (`PreUp`, `PostUp`, `Table`), zeroizes plaintext
keys in memory, and runs one userspace `wgproxyrs` (`boringtun` +
`smoltcp`) stack per profile behind an authenticated ephemeral loopback
CONNECT listener (`ProxyAuth` random per-tunnel password). Setting
`llm_network.config` in `config.yml` leaves the WireGuard private key in
plaintext on disk (restrict the `.conf` file to mode `0600`); using
`import-wireguard` stores it encrypted in the vault.

The [inference transport](../crates/meerai-providers/src/network.rs)
applies `llm_network` to remote providers only; local `ollama` and `llama-cpp`
providers bypass it to reach local inference servers directly. For remote
providers it requires HTTPS and retains certificate verification. It rejects
redirects and never retries directly when the proxy or tunnel fails. The policy
does not change the tool network policy or the separate OAuth and model catalog
clients. Model probing (`probe_http_client`) follows the same split: loopback
endpoints connect directly, and remote custom providers stay subject to
`llm_network`.

Managed `llama-server` (`crates/meerai-providers/src/llama_server.rs`) is an
external process and runs outside the harness sandbox and policy engine. It is
started only by explicit user action (and confirmed before stopping a managed
process), never auto-started from repository files. It binds to loopback hosts
only (`127.0.0.1`, `localhost`, or `::1`), rejects wildcard or remote bind
addresses, attaches to an already-running server without spawning or stopping
it, reads its preset from the profile's user config
(`<config_dir>/llama-cpp/models.ini`, mode `0600` in a `0700` dir, isolated
between Agent and Hub), and removes `MEERAI_VAULT_PASSPHRASE` and
`MEERAI_HUB_VAULT_PASSPHRASE` from the child environment.

Standalone Hugging Face downloads (`crates/meerai-providers/src/hf_download.rs`,
`crates/meerai-common/src/hf.rs`) invoke the local `hf` or `huggingface-cli`
binary directly (no shell) outside the harness sandbox and policy engine.
Requests run only on explicit user action, validate `owner/repo` IDs (or
`huggingface.co` URLs), reject option-like or traversal `--include` /
`--revision` values, target `<root>/local-models/<owner>--<repo>`, and scrub
`MEERAI_VAULT_PASSPHRASE` and `MEERAI_HUB_VAULT_PASSPHRASE` from the child
environment. Project `.meerai/settings.yml` ignores `hf` settings
(`hf.download_dir`) with a warning so repositories cannot redirect downloads.
Local repo deletion (`delete_local_hf_repo`) validates the repo ID, refuses
symlinks and non-directories, and requires explicit confirmation in both TUI
and desktop clients. Hub routes under `/api/hub/hf/*` are protected by the Hub
worker session guard.

For `require_proxy`, the operator must trust the process listening on that
port; other local processes could use the proxy or take over an unused port,
and meerai cannot verify that an external proxy uses a VPN or stops on
tunnel loss. For `wireguard`, provider DNS queries run inside the tunnel,
but a hostname `Endpoint` still resolves on the host at tunnel startup;
prefer a literal IP `Endpoint` when host DNS leaks are out of policy. In
both modes, do not install a TLS interception certificate. A missing file, a
different profile directory or a binary without this feature can restore
normal routing at startup. See [VPN verification](llm-vpn-plan.md).

### 2.19 Studio Mode profile isolation, asset boundaries, and non-sandboxed playtest

- **Profile and crate isolation:** `RuntimeProfile::Studio` runs with separate config, data, SQLite (`studio/meerai.db`), and encrypted vault directories. `MEERAI_STUDIO_VAULT_PASSPHRASE` is scrubbed alongside `MEERAI_HUB_VAULT_PASSPHRASE`. `scripts/check-crate-boundaries.py` forbids cross-imports between `meerai-hub` and `meerai-studio*` and forbids `meerai-studio*` in `meerai-tui`.
- **Fail-closed asset streaming:** `/api/studio/projects/{id}/assets/{aid}/file` fails closed under `ServeAuth::None`, enforces `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'` and `Cache-Control: no-store`, canonicalizes paths inside the project root, rejects symlinks and sensitive files (`.env`, `.git`, keys, credentials, secrets), and caps reads at `MAX_ASSET_BYTES`.
- **Read-only cross-project links:** `studio_project_links` enforces `read_only = true`, forbids self-links, restricts access to `allowed_roots` prefixes inside the linked project's canonical root, blocks traversal and symlinks, and verifies optional `pinned_sha256` digests before returning bytes.
- **Parser bomb resistance and licensing:** Parsers enforce `MAX_TEXTURE_PX`, `MAX_BONES`, and bounded JSON nesting depth without panicking. Studio uses zero GPL FFmpeg linking (only opt-in user-installed external `ffmpeg`) and clean-room Apache-2.0 Spine 4.2 parsing/evaluation with an explicit notice.
- **Non-sandboxed playtest:** External preview and playtest launches require explicit operator confirmation and disclose that they run as supervised host processes inheriting user OS policy and are **NOT** a sandbox.

## 3. Planned controls

| Item | Description | Gate |
| --- | --- | --- |
| Windows sandbox | Job Objects / AppContainer for `ExecutionWorld`; today Windows always uses `HostWorld` | Platform work |
| Linux in-process fallback | Landlock + seccomp when `bwrap` is absent | Platform work |
| LSP sandboxing | Spawn language servers inside `ExecutionWorld`; today they are env-scrubbed only (request and write timeouts exist) | Tools work |
| Read allowlist mounts | Optional allowlist-only reads for `ReadOnly` sandbox policies | Read-prefix matrix ([token-efficiency.md](token-efficiency.md) §5) |
| Release signing secrets | Populate `APPLE_CERTIFICATE` / `WINDOWS_CERTIFICATE` in GitHub Actions | Operator configuration |
| Sandbox warning in TUI | Surface `ExecutionWorld::warning()` in the statusline | TUI design |

## 4. Reference

### 4.1 Protected assets

| Asset | Location / surface | Primary threats |
| --- | --- | --- |
| Workspace code & files | Workspace root + `writable_roots` | Destructive modification, malicious injection, exfiltration |
| Host filesystem & network | Paths outside the workspace, local services, external endpoints | Arbitrary read/write via `shell`, exfiltration, SSRF |
| Web tools | `web-fetch` URLs and `web-search` queries | Data exfiltration through the URL or query; SSRF into local services; hostile page content |
| MCP servers | `.mcp.json` commands and endpoints, and their tool schemas, descriptions, and results | Malicious server config in a cloned repository, prompt injection through a tool description, credential injection into a child process, unsandboxed process execution |
| Provider API keys | Encrypted `vault_secrets` in `meerai.db`, process env | Leakage via child processes, tool output, logs, model context |
| ChatGPT plan OAuth tokens | Encrypted `vault_secrets` in `meerai.db`, process memory | Refresh-token theft, token in an error body or log, shared-machine access |
| Repository & user secrets | `.env*`, SSH keys, `.aws/credentials`, `.kube/config`, `.docker/config.json`, `*.pem`/`*.key` | Disclosure into prompts/transcripts or exfiltration |
| Session transcripts & blobs | `$XDG_DATA_HOME/meerai/meerai.db` (`0600` on Unix); `sessions/<id>/session.lock` | Local multi-user disclosure, secret persistence |
| Supply chain & artifacts | `Cargo.lock`, workspace crates, release binaries | Vulnerable/yanked/unlicensed deps, tampered binaries |

### 4.2 Trust boundaries

1. **User & user configuration (trusted):** CLI flags, approval decisions,
   user config (`~/.config/meerai/`).
2. **Repository & workspace content (untrusted):** source files,
   `.meerai/settings.yml`, `AGENTS.md`, `.meerai/instructions.md`, scoped
   `AGENTS.md`, `.agents/` and `.claude/` definitions. A checked-out
   repository may be attacker-controlled.
3. **LLM responses & tool arguments (untrusted):** model text and calls
   may carry indirect prompt injection. Every call crosses the policy and
   schema boundary before execution.
4. **Child processes & tool outputs (untrusted):** `code-shell`,
   `sac-run_script`, LSP servers, and file reads cross back into the model
   context and the log through scrub → redact → screen → spill.
5. **External extensions (outside harness enforcement):** hooks, ACP
   backends, and MCP servers run outside `CodeTools`/
   `PolicyEngine` path enforcement. An MCP tool still passes a `PolicyEngine`
   decision by action and resource, but its own process is not sandboxed.

### 4.3 Tool-output pipeline

Every `ToolRun` passes a fixed pipeline in
`meerai-agents/src/multi_turn_agent/tools.rs` before spill, logging, UI
emission, or model consumption: environment scrub at spawn (§2.4) →
`redact_run` → `screen_run` → spill of large outputs
(`spill_max_inline_tokens`, default 12 500) → `ToolResult` log →
`ItemCompleted` → model text. Dispatch errors go through `redact_text`.

## 5. Residual risks and non-guarantees

1. **Best-effort redaction and screening.** Redaction uses exact known
   secret values plus static/generic regex patterns with no entropy detection:
   novel bare token formats without a sensitive key/header/query context,
   encoded or split secrets, and file paths are not redacted. Screening uses 10
   English/token-marker heuristics: paraphrased, encoded, split, or
   non-English injections do not match, and `<untrusted_content>` wrapping
   does not guarantee the model ignores embedded instructions.
2. **`auto` mode.** `auto` allows every tier default (explicit `ask`/`deny`
   rules, sensitive defaults, and sandbox confinement still apply).
   Malicious repository instructions or model hallucinations can modify or
   delete workspace files and run workspace-scoped commands without
   confirmation.
3. **Sandbox fallback.** When the probe fails (for example an unprivileged
   container without user namespaces) or `MEERAI_DISABLE_SANDBOX` is set,
   execution degrades to `HostWorld` with a warning unless
   `require_for_shell`/`require_for_scripts` fail closed. Under `HostWorld`
   there is no kernel filesystem or network isolation (Node `--permission`
   still restricts JS reads when available). A library embedder that builds
   `CodeTools::new` or `SearchAsCodeToolset::new` without injecting a world
   gets a `HostWorld` that carries a warning; the CLI always injects one.
4. **Windows.** No OS sandbox (always `HostWorld`) and no ACL equivalent of
   the Unix `0700`/`0600` enforcement on sessions and the vault database.
5. **Broad read visibility; unscoped LSP.** Both sandbox worlds mask the
   listed sensitive locations but allow other host reads so toolchains
   work; files beyond the scan cap/depth remain readable. The mask is
   path-based, so a tool that follows a path-pointer environment variable
   can still reach an unmasked file; the scrub removes the known pointer
   variables (`AWS_SHARED_CREDENTIALS_FILE`, `DOCKER_CONFIG`, `PGPASSFILE`,
   `NPM_CONFIG_USERCONFIG`, `GIT_CONFIG_GLOBAL`, `NETRC`, `CURL_HOME`,
   `SSH_AUTH_SOCK`, `GIT_ASKPASS`), but a user-defined pointer variable is
   not covered. LSP servers are
   env-scrubbed but run unsandboxed; requests time out after 15 s, a
   stalled stdin write retires the server, and `read_frame` caps headers at 64,
   header lines at 8 KiB, and `Content-Length` at 16 MiB, but there is no
   kernel isolation for the server process.
6. **Unsigned releases.** Until signing secrets are configured, macOS and
   Windows archives publish unsigned; Gatekeeper/SmartScreen may warn.
   Verify `SHA256SUMS.txt`.
7. **Keychain access and fallback.** macOS reads and writes the DEK through
   `/usr/bin/security`. That stable Apple signature keeps the keychain grant
   across meerai rebuilds and upgrades. The grant covers the tool, not meerai:
   any process that runs as the user can read the item with
   `security find-generic-password -w`, though writes go through `security -i`
   stdin rather than argv. Use another OS account or host
   isolation for a same-user boundary. Without Secret Service/`secret-tool` (or
   with `MEERAI_DISABLE_KEYCHAIN`), the vault requires
   `MEERAI_VAULT_PASSPHRASE` and fails closed; it never falls back to plaintext.
   The passphrase is held in process memory for the vault lifetime.
8. **Hooks are unsandboxed host commands.** A trusted project hook or a
   user hook can read, write, or exfiltrate anything the user can; `plan`
   and policy rules do not restrict the hook itself. Hooks fail open by
   default (set `fail_closed` on `PreToolUse` to deny on failure). Hook
   stdout/stderr and reasons are untrusted and truncated, not redacted.
9. **ACP is outside local policy.** Rules, grants, path guards, redaction,
   and the sandbox do not constrain the external agent; permissions are
   advisory; the adapter inherits credentials and can reach the network.
   The badge and header are an external-engine warning, not a safety
   claim.
10. **MCP servers are unsandboxed and their hints are claims.** A stdio
    server runs as the user with its own filesystem and network access, so
    `plan` and `read_only` restrict what meerai asks for, not what the
    server process does. `readOnlyHint` is asserted by the server; a server
    that lies gets a write attempt past the annotation check. MCP results
    reach the model through the normal screening pipeline, but nothing
    filters what a server chooses to send before that.
11. **A deny outranks a grant, but a grant outranks `ask`.** A grant is
    recorded only through an explicit approval. If rules later change so an
    `ask` or `allow` applies, the grant still covers the same literal
    resource; a new `deny` for that resource takes effect immediately, and the
    refusal names the deny instead of prompting for an approval that could not
    apply. Grants never widen to globs and cannot loosen `plan`.
12. **Desktop credentials and rendered output.** Basic auth over loopback HTTP
    is not encrypted; a local root user or a process with packet-capture
    privileges can read the credential or the traffic. The Flutter desktop
    holds the operator secret in memory and in the OS keychain; restarting
    the server with a new secret revokes it. The Flutter client renders text
    widgets with the HTML-as-text rule and link scheme checks, which reduce
    the injection risk, but a bug in a custom renderer could still misrender
    untrusted content. Remote exposure must use HTTPS (tunnel or TLS proxy).
13. **Approved sandbox escape.** An accepted `SandboxEscape` reruns the
    approved shell command with `SandboxPolicy::Unrestricted`: the command can
    read and write anything the user can and can reach the network, with no
    kernel boundary. The approval is explicit and never derived from model
    input, but a turn or session grant covers later shell commands in that
    scope until the turn ends or the session resets. A denied escape keeps the
    sandboxed failure.
