# Local browser UI for meerai (archived)

> **Archived.** The React/Wasm browser SPA described below is archived under `archive/` and is no longer served by `meerai daemon` (non-API paths return JSON `404`). The supported desktop UI is the native Flutter app in `meerai-desktop/`; see [desktop-and-remote-access.md](desktop-and-remote-access.md). This document is retained as the historical record of the archived client.

This document defines the loopback browser companion: the implemented host, protocol, server, `meerai-web-core` Wasm library, and the React + TypeScript browser UI (`meerai-web/app`), including Hub classic and Flow views ([hub-ui-revamp-plan.md](hub-ui-revamp-plan.md)).

| | |
| --- | --- |
| **Status** | Archived. Host, protocol, and server remain implemented as the headless daemon API; the React client (including Agent, Hub classic, and Flow board) is archived under `archive/` and not served. |
| **Audience** | Terminal developers, tech lead, security reviewers, contributors |
| **Scope** | `meerai web` / `meerai daemon` (Agent + Hub APIs, single-instance `web.lock`); `meerai-engine`; `meerai-host`; `meerai-web-protocol`; `meerai-web` (API server + `assets/` icons only); archived `archive/web-app`, `archive/web-core`, `archive/web-bindgen` |
| **Related** | [Architecture](architecture.md) · [Design tokens](design-tokens.md) · [Harness spec](harness-spec.md) · [TUI design](tui-design.md) · [Threat model](threat-model.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

The browser companion lets a developer start, supervise, review, and resume a coding task from a browser on the same machine. It uses the same agent, session log, policy engine, approvals, and workspace as the TUI. The native process keeps credentials, tool execution, and the authoritative live state. The browser is a second client of the same live session registry.

The client is a React 19 + TypeScript + Tailwind CSS + shadcn/ui DOM application backed by `meerai-web-core` (`wasm-bindgen` for `comrak` Markdown AST rendering, syntax highlighting, and slash commands). Text, controls, dialogs, and diffs are real DOM nodes, so browser selection, find-in-page, zoom, screen readers, IME, and native form controls work. The client does not need WebGPU and runs in Chromium, Firefox, and Safari.

**Done condition for the first full release:** the browser covers the implemented TUI workflows in [TUI design](tui-design.md#2-implemented), including the [transcript invariants](tui-design.md#5-invariants). The browser authenticates with a launch secret. Reloading neither repeats a turn nor bypasses policy. The remaining gaps are listed in §3.

## 2. Implemented

The browser companion is behind the opt-in `web` Cargo feature on `meerai-cli` (included in all releases) and launches either via `meerai web` or `meerai daemon`, or without a terminal via the Flutter Desktop system tray app in [`meerai-desktop`](../meerai-desktop/pubspec.yaml) (specified in [desktop-and-remote-access.md](desktop-and-remote-access.md)). Hub mode is unconditionally included in `meerai web`; `meerai-tui` runs multi-instance with zero `meerai-hub` or `meerai-web` dependency.

### 2.1 Host seams and live registry

`meerai-host` owns `SessionOpener`, `OpenedSession`, `WorkspaceQuery`, and `SessionRegistry` ([`meerai-host/src/session.rs`](../meerai-host/src/session.rs), [`meerai-host/src/registry.rs`](../meerai-host/src/registry.rs)). `meerai-engine` wires shared `SessionHost`, `EngineAcpSpawner`, and isolated `RuntimeProfile::{Agent, Hub}` runtimes for both `meerai tui` and `meerai web`. Diff review, syntax highlighting, theme resolution, update status, and workspace search live in `meerai-host`, not in the TUI.

### 2.2 Session ownership

`SessionLock` uses an advisory `session.lock` with `try_lock`, mode `0600` on Unix, and a PID holder hint. It prevents two processes from writing one session. `Session::fork_stored` reads a stored log without the exclusive lock, so a live or stored session forks cleanly. The lock lives in [`meerai-session/src/session.rs`](../meerai-session/src/session.rs).

### 2.3 Server and authorization

`meerai-web` runs a `hyper` HTTP/1 server on `127.0.0.1` ([`meerai-web/src/server.rs`](../meerai-web/src/server.rs)). It refuses a non-loopback bind. It serves the embedded Wasm bundle, JSON intents, and SSE.

Authentication and request checks are in [`meerai-web/src/auth.rs`](../meerai-web/src/auth.rs):

- HTTP Basic with a constant-time secret compare (`subtle`).
- A secret must have at least 8 characters and no control characters.
- `Host` must be `127.0.0.1:<port>` or `localhost:<port>`.
- State-changing requests must use `POST`, `PUT`, or `DELETE`, send `Content-Type: application/json`, and carry an `Origin` equal to the served origin.
- A workspace move is host-owned. The registry publishes `WorkspaceChanged` only after the originating turn completes, and an aborted turn drops it. On `carry` the client posts to `/api/sessions/<id>/workspace`; on `new` it posts to `/api/sessions` with a `cwd`, so a second session opens at the new root while the source session keeps its own. The client never moves a workspace on its own. A `cwd` must resolve inside the launched workspace; with `ServeAuth::None`, a path outside it returns `401`. The registry appends a system entry so both clients show the move in the transcript.
- Rejected requests are logged by reason, never with the secret.
- Failed authentication backs off from 50 ms to 1 s.
- When auth is enabled, every route requires Basic, including the snapshot, the SSE stream, and the prompt route. When auth is disabled, the snapshot, SSE stream, session creation, and prompt stay open, and privileged routes return `401`. Both launch surfaces always construct `ServeAuth::Basic`; `--user` and `MEERAI_SERVE_USER` default to `meerai`.

The static handler rejects traversal and serves `.wasm` as `application/wasm`. The CSP is `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' blob: data:; font-src 'self'`.

### 2.4 Wire protocol

`meerai-web-protocol` is serde-only and builds for `wasm32-unknown-unknown` ([`meerai-web-protocol/src/lib.rs`](../meerai-web-protocol/src/lib.rs)). It defines the snapshot, view events, intents, and DTOs for sessions, turns, approvals, questions, workspace, providers, settings, and ACP. The server maps `AgentEvent` and host results into this vocabulary. The client never receives provider secrets, raw session files, or direct tool invocation.

The protocol crate exists because `AgentEvent` lives in `meerai-agents`, which depends on `genai`, `tokio`, and `tokio-util`. Its ID and request types come from `meerai-session`, and `FileDiff` comes from `meerai-core`. Those crates are not Wasm clients.

### 2.5 React + `meerai-web-core` client

The browser frontend lives in [`meerai-web/app`](../meerai-web/app/package.json) (React 19, TypeScript, Tailwind CSS v4, shadcn/ui, Zustand) and consumes Rust-compiled Wasm helpers from [`meerai-web-core`](../meerai-web-core/Cargo.toml). It does not depend on `meerai-agents`, `meerai-session`, `meerai-tools`, `meerai-providers`, or `meerai-syntax`.

| Module | Role |
| --- | --- |
| `meerai-web-core` | Rust `wasm-bindgen` `cdylib` (`markdown.rs`, `code.rs`, `commands.rs`) exporting `comrak` Markdown AST trees matching `meerai-tui/src/markdown.rs`, semantic syntax tokens with path commands, and `meerai-commands` completions. |
| `src/state/` | Pure TypeScript reducers (`transcript-reducer.ts`, `digest.ts`, `effects.ts`) and Zustand store (`agent-store.ts`) emitting explicit `UiEffect` values. |
| `src/transport/` | `http.ts` (`fetch` with same-origin `Content-Type: application/json`) and `sse.ts` (`AgentStreamManager` with `?after=` cursor resume, `rAF` delta coalescing, `ResyncRequired` reload, and exponential backoff reconnect). |
| `src/components/` | `markdown.tsx` (walks the `meerai-web-core` JSON AST into React elements with zero `dangerouslySetInnerHTML`), `code-block.tsx`, and `transcript-scroll.tsx`. |
| `src/lib/theme.ts` | Validates `ThemeTokensDto` (hex and CSS named colors), computes `color-scheme` and contrast foregrounds, and manages `--m-*` CSS variables. |
| `src/wasm/` | Loads `meerai_web_core` Wasm with plain-text fallback and non-fatal degradation notice when Wasm cannot initialize. |
| `src/index.css` | Base stylesheet defining `--m-*` palette tokens and mapping them to Tailwind/shadcn theme variables. |

Implemented feature parity covers the complete Agent and Hub surface set:

- Snapshot-first state, SSE cursor resume, resync, a manual Reconnect control, and dismissible notice/error banners.
- Draggable tabs with `+` session creation, status dots, `ACP` tags, unread markers, a workspace inspector sidebar (MCP servers, cost/metrics, a collapsible session diagnostics block, collapsible changed files, subagents), a mobile drawer, and a numbered turn rail with conditional near-bottom (`80px`) auto-follow and a floating `↓ Latest` pill when scrolled up to read earlier messages. The tab title truncates with an ellipsis and the close control keeps its fixed size. The inspector lists no built-in tool names: the harness toolset is not workspace state, so only MCP servers appear. Each MCP server row shows its transport, status badge, tool count, and the connection error beneath it when a server failed. A server reads `configured` until a client connects it, then `connected` or `failed`; the sidebar fills from the host snapshot at load, so servers appear before any `/mcp` command. A server that needs trust shows a `warn` badge and `run /mcp trust` beneath it, matching the TUI, so an unaccepted `.mcp.json` is never invisible. The statusline shows a `mcp <connected>/<total>` chip (with `· <n> failed` when any server failed) that opens the MCP servers modal; `/mcp` opens the same modal, and `/mcp trust|untrust|reload` runs the host action. In the modal, `↑↓` move, `r` reloads, and `t` trusts the project.
- Collapsed activity digests per contiguous activity run (with thoughts, tools, and subagents in chronological order, including reasoning preceding a visible reply), using the TUI category counts, gerund phrasing, and structured tool summaries.
- A clock time on each user message head, next to `You` and `#N`, and on the last assistant message head of each turn, next to `meerai`. The `<time>` element carries a full local date and time in its `title`. The format is `HH:MM` today and a full local timestamp on hover, matching the TUI clock rule.
- Markdown, highlighted code blocks, per-reply and tool-output copy buttons, and inline unified edit diffs.
- Streaming assistant text and reasoning, system lines, errors, subagent rows, and question results.
- Composer carries three rows at most: one editable line, one quiet control line, and one hint line. The control line holds the model pill (or `ACP:<preset>`), a single `plan`/`ask`/`auto` button that cycles on click, run chips only while work is running, and a right-aligned status that keeps `Stop` in the same place. Queued prompts keep `Edit` and `Remove` behind hover or keyboard focus. Top-bar `ACP:<preset>`, update status, and the pending request reopen bar stay outside the composer.
- Agent and Hub `Chat` render the same `Composer` component (`src/components/composer.tsx`). It owns the draft, file and directory attachments (`AttachPickerDialog` + `@` mentions + removable chips), the queue strip, the mention chips, the autocomplete popup, prompt history, and the circular send/queue/processing/stop actions. Both Agent and Hub `Chat` also open the same `Model & Sampling` picker dialog (`SharedModelPickerDialog`). Each mode passes only its own toolbar controls and dispatch callbacks, so a keyboard or layout fix lands in both modes at once. The autocomplete popup opens above the card, names its kind (`Commands` or `Mentions`), and shows each row as a single label plus description. A slash command is never drawn with a second slash glyph. `Tab` accepts the highlighted row, `Enter` accepts it unless the draft already equals that command, and `Esc` dismisses the popup until the draft changes. Dropped image files include their bytes in the prompt request. The browser reads the bytes when the drop happens, so a file that the operating system deletes afterwards (for example, a macOS screenshot thumbnail) still reaches the model. PNG, JPEG, GIF, and WebP images up to 1568 px on the long edge and 3.75 MB are sent unchanged; larger images, and other formats the browser can decode (for example, HEIC or AVIF), are scaled down to fit 1568 px and re-encoded as PNG or JPEG under 3.75 MB, which fits every supported provider. A dropped image that is not in the workspace is listed by its file name, not a workspace path. The host validates the payload, stores the image as a session blob, and records a reference in the user message, so the image goes to the model as a binary content part on every step of the turn, in later turns, after a reopen, and in forks. Images attached while a turn runs are not sent; the response lists a notice for each one. Other attachments send absolute paths: a dropped file or directory resolves to its workspace-relative path and then joins the workspace root, so the model can open it directly. `AttachPickerDialog` browses the host filesystem through `GET /api/fs/list`, shows `Home`, `Documents`, `Downloads`, and `Desktop` shortcuts when they exist, and accepts absolute, `~/`-prefixed, or workspace-relative paths in its path field. Paths work on macOS, Linux, and Windows: the host returns forward-slash paths, strips Windows verbatim prefixes, and lists drive roots as shortcuts, and the client accepts drive-letter and UNC input.
- FIFO composer queue, steering (queued items or the active draft), cancel, compact, reset, and resolved `@agent`/`@skill` definition chips in the composer and in directly submitted user messages. The built-in `goal` and `orchestrate` skills also accept `@goal` and `@orchestrate`. Submitting strips known mention tokens from the prompt sent to the model and keeps the chip in the user message; replay shows the stripped prompt.
- Approval decisions for once, turn, session, decline, decline with reason, and cancel.
- Question answers with single or multiple choice, a multiline free-text field, Back/Next, keyboard navigation, submit, and cancel.
- Session picker, history, fork, rewind, delete, workspace diff, debounced search with highlighted preview lines, and workspace inspector actions.
- User shell through `!command`, with a scrollable shell dialog, concurrent runs, and transcript result. Running shells and subagents appear as clickable `N agents` and `N shells` chips inside the composer toolbar; a chip opens a `Runs` list, and a row opens the agent conversation or the shell detail. Opening the agent conversation does not expand the transcript card. Rows and cards show an optional run name with its preset. The agent conversation is a full-height overlay that renders the child transcript with the same transcript components as the chat, and its text is selectable with native browser selection. `Esc` closes the agent overlay to the chat and returns from a shell detail to the list.
- Provider and model pickers (cross-provider or scoped by provider, recent and custom models, active/configured sorting, type-to-filter with prefix matches ranked first, `Tab` completion of the highlighted model, removal of recent or misspelled model ids via the `Forget` badge), API key and base URL entry (including independent Base URL edits for keyless or already-configured providers), clickable ChatGPT sign-in, removal of stored credentials, and Settings (`Providers & Models`, `Current session`, grouped `Context & Limits` with model spec suggestions and a reasoning-effort tier selector (`low` 0.00, `medium` 0.20, `high` 0.50), `Theme` with color swatches, `Retention`, `Sandbox` including outbound network mode and regex host allowlist, `Permissions`) with `config_writable` guards. The custom provider form is shared by Agent and Hub and carries name, base URL, adapter, API key, model, max context (tokens, blank = catalog default), effort, and temperature; Hub hides effort and temperature. Max context accepts a whole number of tokens or a `K`/`M` suffix (`256K` becomes `262144`) and shows the resolved token count; it is stored per model in `SavedProviderSettings.models`.
- Command palette, slash commands, `@` mentions, completion, Help, an auto-refreshing subagent overlay, and the running-work panels.

The interface is a flat studio workbench built around [design-tokens.md](design-tokens.md): a single-row `44px` top bar integrating the session tabs and utility actions, a `28px` bottom status bar, hairline-divided `History` (left) and `Inspector` (right, collapsed by default on initial mount) rails, pure neutral grayscale surfaces (`#FFFFFF` light / `#090909` dark) with Meerai logo teal accents (`#0D9488` / `#2DD4BF`), zero card drop shadows, sharp `4px`/`6px`/`8px`/`12px` radii, and a shared transcript and composer column capped at `1120px`. Every dialog uses a unified modal shell with backdrop click-to-close, a title band with a close control, an optional footer action row, `pick-row` lists for selectable rows, and `Esc` to close or return to the previous panel. Titles use sentence case; TUI slash-command hints are omitted because the same dialog opens from the palette, the sidebar, and a shortcut. Transcript bubbles, error/system banners, markdown blocks, and subagent cards wrap long content inside the conversation column; the transcript keeps one disclosure level, so an activity digest is the only container, each tool or thought row is a single line whose caret reveals its details in place, and subagent cards fold their Markdown `Report` and child `Messages` with the same row-and-caret pattern, the child `Messages` body uses the same transcript renderer as the chat, and optimistic in-flight prompts render at the bottom of the transcript until committed, while queued prompts render only in the composer queue strip as stacked rows with `Steer`, `Edit`, and `Remove` actions and one shared strip background. Hover and focus states are visible, dialogs trap `Tab` focus and restore focus to the opener on close, and the flat composer card pairs the prompt input with compact inline model/provider selectors, approval-mode switcher, active run chips, live working status, and send/queue/stop action, with concise keyboard hint text inside the placeholder rather than a stacked footer row. The empty state opens directly on the canvas with three starter prompt cards that fill the composer. Light, dark, or custom colors come from the browser color scheme selector (`Host theme`, `System`, `Light`, `Dark`) or the host theme tokens; the client validates host tokens, sets `color-scheme` and contrast foregrounds, and sets `data-theme-source="host"` only when host overrides differ from defaults so PackVision OKLCH tokens drive the UI cleanly. The top bar also carries a segmented `.mode-switcher` right of the brand (`Agent` | `Hub`, keyboard shortcuts `Alt+1` / `Alt+2`, URL sync `/` vs `/hub`, live unread Inbox+notification counter): `Agent` shows the interactive session workbench; `Hub` renders the Hub workspace inside the same SPA with `Board` display mode (`/hub/board`) plus six classic tabs — `Chat`, `Team`, `Work`, `Triggers`, `Ops` (with an unread count badge), and `Workspace` — over a compact workspace rail. Hub `Board` (`HubFlowBoard`, `FlowNodeCard`, `FlowInspector`, `WorkerThinkingStream`) renders flat node cards showing each worker's live state, active task, live thinking/tool preview, and blocked alerts, while the `440px` `FlowInspector` (`Live` / `Plan` / `Setup` tabs) streams live worker thinking (`streamingReasoning`) alongside `streamingText`, completed `reasoning` and `toolCall` entries, inline `AttentionItemCard` approvals/questions, and a direct multiline instruction composer (`Steer`, `Queue`, `Stop`, `Send`, `Resume`). Chat reuses the Agent composer controls (icon-only send, model chip, `effort` chip and `temp` chip that cycle independently per thread, approval-mode chip, Stop, Enter-to-send) and the shared `TranscriptScroll` container, so the log role, `aria-live`, conditional `80px` near-bottom auto-follow with a floating `↓ Latest` pill when scrolled up, and the `1120px` conversation column are identical in both modes, with a unified single-row workbench header and the same `px-3 sm:px-5` gutter on the header, the transcript, the composer, and every inline banner; the Chat tab suppresses the `14px` `.hub-body` padding (`.hub-body:has(> .hub-chat)`) so the transcript, the thread bar, and the composer all take their gutters from the same `--thread-gutter` / `--thread-max` pair, and the Hub rail uses the same `clamp(240px, 21vw, 280px)` width as the Agent Sessions rail, so switching modes does not shift the column; only the queue behavior and Hub dispatch differ, with `compact`, `cancel`, `mode`, `model`, `rewind`, `new`, and `help` as slash commands instead of header controls. Hub thread rows reuse the Agent transcript look: activity digests, one-line tool rows with an in-place caret, folded reasoning rows, and Markdown assistant replies render flat rather than as boxed cards. Pending approvals and questions for the open session render as in-thread cards built by the same `render_inbox_item` the Ops tab uses. The Hub right rail is one `HubInspector` (`src/features/hub/inspector/hub-inspector.tsx`) built from the same `InspectorRail` / `InspectorSection` primitives as the Agent `WorkspaceInspector`, so both modes share one rail rhythm. It carries three sections: `Needs attention` (the one derived list, with the kind filter and every approval, question, permission, env, failed-run, stale-session, and trust action), `MCP servers` (collapsed by default unless a server needs auth), and `Brain` (the workspace path and a link to the Brain section). Session `Diagnose` opens as a floating overlay from the bottom status bar `Diagnose` button in both Agent and Hub modes instead of occupying the right rail. The old separate attention drawer and the Chat requests sidebar are gone; one rail serves every Hub tab. The Hub bar carries a notification bell with an unacked count that opens a floating notification panel showing unacknowledged alerts sorted newest-first with a single `Dismiss` (`POST /api/hub/notifications/{id}/ack`) button and `Dismiss all` (`POST /api/hub/notifications/ack-all`) header action that hide alerts from the popover without removing them from `Ops` or `<workspace>/.meerai/notifications.jsonc`; `Ops` displays all notifications newest-first with `Acknowledge`, `Delete` (`DELETE /api/hub/notifications/{id}`), `Clear acknowledged`, and `Clear all` (`POST /api/hub/notifications/clear`), and the workspace rail shows `workspaces` / `running` / `failed` statistics plus a `Worker works` list of worker runs and assigned tasks for the selected workspace (clicking opens the worker's thread or the `Work` tab). Automated Hub turns (`chain` wakeups, scheduled crons, and webhooks) tag `PromptSourceKindDto` so Hub Chat displays `Auto · Chain wakeup` / `Auto · Schedule` / `Auto · Webhook` pills instead of `"You"`. Existing repositories with pre-existing untrusted `.meerai/config.jsonc` crons, `.mcp.json`, hooks, custom tools, connector manifests, or `hub.yml` open `HubTrustReviewModal` once per workspace alongside **Review trust** / **Trust crons** controls in `Workspace` settings and `Triggers`. Hub mode mirrors the Agent top bar instead of dropping it: the left rail toggle (also `Alt+S`), a labeled `Settings` button that opens the same settings dialog as Agent mode, and a right inspector toggle (also `Ctrl+B`) that opens the Hub inspector. The rail and inspector both collapse without leaving dead shortcuts, because `Alt+S` and `Ctrl+B` branch on the active mode. `Team` separates the **Orchestrator (Workspace Manager)** card (`Manager` pill, fixed `Approval: Auto (fixed)` badge, optional `Delegate only` badge, model summary, capability ceiling, `Run` / `Open chat` / `Configure`) from the **Workers (Delegated Specialists)** grid (`+ New worker`, `Configure`, per-worker approval/profile/isolation/notify badges). `HubAgentModal` adapts by role: orchestrator mode is locked to `Auto (fixed)` with an execution preset selector (`Full access` vs `Delegate only`, keeping `tool_profile: Full` so Worker ceilings stay intact) and no worker-only controls, both roles share one unified `Model` dropdown with an on-demand `Custom model ID...` field, capability grants (`+ Pick MCP`, `+ Pick Subagent`, `+ Pick Tool`, `+ Pick Env Var`, and worker `+ Pick External Dir`) open `HubCapabilityPickerModal`, which lists only items discovered in the current workspace catalog (including configured workspace env keys and registered external working directories for worker data and temporary scripts) rather than free-text inputs, and the `Network sandbox` control overrides or tightens outbound network access (`Inherit workspace` / `Disabled` / `Allowlist (regex)` / `Enabled`). When any of the starter workers are missing from a workspace, `Team` offers `Seed starter workers` (`POST /api/hub/workspaces/seed-workers`). `Ops` surfaces pending approvals, escalated worker permission requests (`GET /api/hub/permission-requests`, `POST /api/hub/permission-requests/{id}/decide`), pending workspace env requests (`GET /api/hub/env-requests`, `POST /api/hub/env-requests/{id}/{provide,decide}`), questions, and notifications with one shared unread badge. `Work` merges the task board with run history. Creation and configuration are separate: the rail's `+ Workspace` opens a three-step **New workspace** wizard in the shared modal shell, whose stepper is a `list-style: none` flex row of `.wizard-step` pills (numbered `.wizard-step-index` badge plus `.wizard-step-label`, dim ahead of the cursor, accent on `.reached` and filled on `.active`), so no browser list marker duplicates the step number. Step one sets the workspace name, the workspace directory (with an interactive `Browse…` folder picker backed by the operator-only `GET /api/hub/fs/dirs` endpoint, also available on external working directory and cross-workspace link inputs), and the workspace default provider and model. The config directory is always `<workspace>/.meerai` and is not a field: creating a workspace writes a starter `.meerai/instructions.md` there when the directory has none, so project settings, agents, skills, hooks, and instructions are discovered from a known place. Step two lists external working directories, each marked `read` or `edit`; external directories are reserved for worker work, task data, and reusable or removable temp scripts (never scanned for MCP, subagents, or tools). Step three takes a mission prompt, calls the selected provider and model to write the orchestrator instructions, and lets the operator pick separate `Orchestrator provider` / `Orchestrator model` overrides (defaulting to Step one). The wizard creates the workspace (auto-trusting workspace MCP on creation), its directory rows, and its `Auto`-mode orchestrator in one step; pre-existing `.mcp.json` files brought in via `register_workspace` remain `NeedsTrust` until explicitly approved in Workspace settings. The Settings **tab** is named `Workspace` (`HubSettingsView`, `HubWorkspaceModelsCard`, `HubWorkspaceBudgetCard`, `HubWorkspaceNetworkCard`, `HubWorkspaceEnvCard`, `HubWorkspaceMcpCard`, `HubWorkspaceSubagentsCard`, `HubWorkspaceToolsCard`, `HubWorkspaceExternalDirsCard`, `HubDirectoryView`) and configures only the selected workspace: discovery catalog (`GET /api/hub/workspaces/catalog`), workspace default provider, model, reasoning effort, and temperature selected from the Hub provider catalog plus per-agent model overrides (`POST /api/hub/workspaces/models` and `POST /api/hub/agents/{id}/update`), with an `Apply to all agents` switch that asks for confirmation before it clears per-agent overrides, rolling workspace spend budget (`POST /api/hub/workspaces/budget`, matching the per-agent `cost_window` selector in `HubAgentModal` and team cards, plus optional IANA `timezone` on schedule triggers), workspace outbound network sandbox policy (`POST /api/hub/workspaces/network`, defaulting to `Deny` when unset, supporting `Allowlist only` with an inline host/wildcard add/remove editor and `Allow all outbound`, plus a matching `Network Egress` override in `AgentFormDialog`'s `Capabilities` tab clamped by the workspace ceiling, and applying approved allowlists immediately to live sessions), workspace env variables & secrets (`GET /api/hub/workspaces/env`, `POST /api/hub/workspaces/env/{set,delete}`, stored encrypted in Hub SQLite `vault_secrets` `kind = 'env'`), MCP servers in `<workspace>/.meerai/mcp.json` (enable/disable, add/edit/delete, explicit **Trust workspace MCP** for untrusted pre-existing `.mcp.json` files which invalidates the live registry, and SQLite-vault-backed OAuth 2.1 / Bearer / Env authentication when an MCP server reports `NeedsAuth`), per-workspace channel connectors (`POST /api/hub/workspaces/connectors/{save,test,delete}` storing manifests in `.meerai/connectors/*.yml` and secrets encrypted in the Hub vault), subagents (`.meerai/agents/*.md` and built-in toggles), tools (built-in toggles and custom `.meerai/tools/*.yml` scripts executed sandboxed through `ExecutionWorld`, SHA-256 trusted for `support`/`content` capability grants and disabled in `plan`/`readonly`), external working directories (`POST /api/hub/workspaces/dirs`), MCP/hooks/tools/connector trust (`POST /api/hub/workspaces/trust`), blueprint trust & import (`POST /api/hub/workspaces/import-blueprint`), and workspace lifecycle (`Start`, `Stop`, `Reset`, `Delete`). In Hub `Chat`, the top bar renders `HubTabStrip` (using the same `.tabs`/`.tab`/`.tab-add` strip as Agent mode's `TabStrip` for switching sessions, opening a `+` new session tab, or closing/deleting via `HubConfirmModal`), while the workbench header shows the active agent, status badge, thread ID copy action, and diagnostics toggle; the composer displays `auto (fixed)` when chatting with the orchestrator and enables the model button whenever a workspace is selected. When an orchestrator is idle with a previous session (`done`, `interrupted`, `failed`, or `cancelled`), Hub opens `HubSessionRecoveryModal` so the operator can resume/continue it, inspect it, compact it, or start a new session; broken runs (`interrupted`, `failed`, `cancelled`) also surface in the header `Recovery needed` pill, the `Alerts` popover, and the top `Session recovery` card in `Ops` (instead of showing a recovery banner inside chat history). `HubWorkspaceModelsCard`, `HubAgentModal`, and team cards configure workspace default `default_effort` and `default_temperature` alongside per-agent inheritance, while `Work` runs and `Workspace` settings expose `Clean up idle sessions` and `Clear finished runs` (`POST /api/hub/workspaces/cleanup`) and route destructive actions through `HubConfirmModal`. All Hub mutations and reads flow through `/api/hub/*` behind the same `ServeAuth` gate (except `POST /api/hub/hooks/{id}`, which authenticates by the trigger's secret), while Agent and Hub keep isolated `RuntimeProfile` stores and vaults.

Both modes open the same settings dialog from the topbar `Settings` button, with the same shell, tab rail, and footer. They differ only in sections: Agent carries `Providers & Models`, `Current session`, `Context & Limits`, `Theme`, `Retention`, `Sandbox`, and `Permissions`; Hub carries `Connect providers` (the isolated Hub vault for API keys, ChatGPT plan sign-in, and Base URLs, with an explicit `Copy keys from Agent vault` button calling `POST /api/hub/providers/copy-from-agent` to import `ApiKey` and `OAuth` entries without overwriting existing Hub keys, and no model picker — provider and model defaults are configured per workspace in the `Workspace` tab) and `Appearance` (the browser color scheme, shared with Agent mode). Workspace-scoped configuration never enters the dialog. In Hub `Connect providers`, `Configured` and `Available` groups of `.settings-provider-row` entries show the display name with `active`, `custom`, and status badges, a metadata line (`id · adapter · base URL · default: model`), and a single `Connect` / `Base URL` / `Manage` credential action per row. Credential editing opens a separate dialog in the shared modal shell with the same fields in the same order — provider and status rows, the API key field with its vault-or-env hint, the optional `Base URL`, and the `Remove saved key` / `Cancel` / `Save` footer — so the only difference is which vault the credential lands in and the `Hub` wording in the hints.

The base stylesheet is [`meerai-web/app/src/index.css`](../meerai-web/app/src/index.css). Theme values become `--m-*` custom properties on the app shell. The layout uses CSS media queries instead of a manual breakpoint constant, and `env(safe-area-inset-*)` for insets.

The thread uses one type scale, and every step has one job. Body text is `0.875rem` (`text-sm`): the markdown reply, the user bubble, and the composer textarea all sit on it, so a reply and the field that answers it are the same size. Trace lines — tool calls, reasoning, the activity digest, and subagent rows — are `text-md` (`0.8125rem`), one step below body, because they are metadata about the turn rather than the turn itself. Markdown nested inside a trace body drops to `0.8125rem` to match. Headers, timestamps, badges, and row actions are `text-xs` (`0.75rem`). Section labels and hints are `text-2xs` (`0.6875rem`), and `text-3xs` is reserved for uppercase group labels. Markdown internals use `em`, not `rem`, so a heading or table scales with whatever container it lands in. Do not add a size outside this ladder; pick the nearest step.

The composer textarea is `text-base` below the `sm` breakpoint and `text-sm` above it. iOS Safari zooms the page when a focused field is under 16px, so the mobile size is a behavior fix, not a style choice.

In Agent mode, the thread header shows the active session and the workspace folder name. The Git branch appears once, in the status bar, so the header does not repeat it. The composer toolbar shows the native model, reasoning effort when set, provider, and approval mode. Before a session exists, the toolbar preselects the active provider and its last used model, then the provider default model, then the first catalog model for that provider; the choice is stored as a pending setting and applied when the first prompt creates the session. Model and provider controls open the existing picker and provider dialog. ACP sessions show the adapter preset instead of presenting it as a model. Starter prompts fill the draft and do not start a turn. The rails start closed when they would be drawers on smaller screens.

Both rails use the same header rhythm: a `text-2xs` uppercase section label with `tracking-wider`, a `py-3` band, and `rounded-md` rows with `px-2.5 py-2`. The inspector follows the same pattern. The composer card uses a flat `rounded-xl` border container with `shadow-none`, and its toolbar uses `px-2 pb-2.5` so the send button aligns with the textarea gutter.

The left History rail lists saved sessions and shows live titles and activity for sessions running on the host. Transient `/btw` sessions only appear in the tab strip. The rail shows progress for session actions and distinguishes running sessions from sessions that need an approval or answer. Closing a saved session’s tab hides the tab without stopping its worker. Click its History row to show the tab again; the browser calls `POST /api/sessions/{id}/open` only if the host does not already have the session open. Each row carries `Fork` and `Delete` with the same hover reveal as the tab strip. The footer shows the workspace path; clicking it calls `GET /api/workspace/reveal` to show the folder in the OS file manager, and the adjacent button opens the path editor. Middle-clicking a tab in the top bar also hides it.

The status bar shows the elapsed time of the running turn, or the duration of the last completed turn when idle, plus the last turn's output tokens per second. Both come from `SessionSummaryDto.turnStartedAtMs` and `TurnMetricsDto.lastTurnMs` / `tokensPerSec`. The workspace path truncates to one line; focus or hover on a path opens a tooltip with the full path, so a long path stays readable without widening the bar.

The top bar tab strip is centered on the transcript column. The header is a flex row: left controls, then a `flex-1 justify-center` middle that holds a `w-full max-w-[var(--thread-max)]` inner column, then right utilities. The middle column is therefore exactly as wide as the transcript and composer column, and the strip repeats that column's `px-3 sm:px-4` padding. The strip measures an inner `div`, not the padded `nav`, so the padding is not counted twice.

The middle wrapper must stay `grow`, never shrink to fit-content. `justify-self-center` on a grid child, or `items-center` on a shrink-wrapped flex parent, sizes the wrapper to the strip's content, which makes the strip measure near-zero and collapse to a single tab. Keep the middle column `flex-1` and let it fill.

The strip behaves like a browser tab strip, and it must not encode one screen's width. `planTabs` in `src/app/tab-overflow.ts` only decides *how many* tabs to show; the browser decides how wide they are. It walks down from the full tab count and returns the first count whose minimum budget fits the measured width, where each tab costs `TAB_MIN_WIDTH` (`88px`) plus `TAB_GAP` and the fixed new-tab and overflow buttons are reserved. The visible tabs then carry `flex: 1 1 0%` with `minWidth: TAB_MIN_WIDTH` and `maxWidth: 20rem`, so they divide the row evenly at any viewport and stop growing once they reach a readable width.

Never compute a tab's pixel width in JavaScript from a single measured column. A constant tuned to one screen collapses or leaves a gap at another. `tab-overflow.test.ts` asserts the plan across `320` to `2560` px, that the chosen count fits, that dropping one more would not fit, that `overflow` is exactly `visibleCount < count`, and that no fixed tab cap exists. `visibleTabWindow` then slides the window so the active tab stays visible, and the overflow button lists every hidden tab with its `Alt+N` hint. Middle-click closes a tab, the close control appears on hover and focus, and the new-tab button follows the tabs.

**Diagnose** is an icon button (`Session diagnostics`) in the workbench header (`Agent` and `Hub` Chat), and `/diagnose` runs the same action. Both open the inspector's `Diagnose` section cleanly without obscuring the transcript with a floating overlay button. It shows live and settled turn-latency diagnostics (`Phase`, `Wire / TTFT` showing first raw SSE frame timing vs first visible token and raw frame count, `LLM time` with request/retry counts, `Tool time` with call/step counts, a stream stall `(idle …)` marker after 5+ s without provider events, and `Last retry error` when a retry occurred), and separates last-request input, output, cache hit, and cache writes from estimated context, memory, and tool schema tokens, plus output speed, last-turn duration, the verbatim window and the loop phase when the session reports them. Output speed is the step's completion tokens divided by the time from its first token to the end of the stream. The estimated session cost appears when the provider catalog carries pricing for the model, and it bills cache reads and cache writes at their own catalog prices. A dash means that the value is unavailable. `Context details` opens the control panel.

The inspector has four sections in this order: `Session`, `Diagnose`, `File changes`, and `MCP servers`. `Session` shows the session id and the agent, skill, and hook counts from the workspace definitions, so definitions are not a separate section. `Diagnose` and `File changes` open state is stored in the workbench reducer; `Diagnose` starts expanded and `File changes` starts collapsed. `Session` starts expanded and `MCP servers` starts collapsed, both with local state.

Every inspector section uses one shape: a section icon, a `text-xs` label, an optional muted count, a right-aligned chevron, and no trailing action button. The body is plain label/value rows with no card, border, or background. Labels are `text-2xs` muted, values are `text-2xs` mono, and empty states are a single muted line. A `1px` bottom border separates sections. Panel navigation is a `text-2xs` link with an arrow at the end of the section body, so the header row stays a pure disclosure control.

Row actions in both rails are hover-revealed and overlaid, not inline. The action group is `absolute` on the right edge with `bg-inherit` and `pointer-events-none`, so it paints the row's own color, reserves no layout space, and lets every click outside the buttons fall through to the row. Only the buttons themselves become `pointer-events-auto` on row hover, row focus, or a touch device. A hidden action button must never shrink the title, leave a blank column, or swallow a click meant to activate the row.

The buttons must stay visible against the row they sit on. `--surface-hover` is a 70% mix, so `bg-inherit` over it bleeds the title through. Rows therefore use the opaque `--surface-row-hover`, and action buttons use `--surface-button` with `--surface-button-hover` on their own hover, which keeps about 40 levels of separation from the row in both themes. The row also takes `group-focus-within:bg-surface-row-hover` so keyboard focus reveals the actions against the same background.

### 2.6 Launch and build

`meerai web` acquires a single-instance `web.lock` (under the web/hub data directory, with stale-PID recovery and listening port metadata) and binds to `127.0.0.1:28860` unless `--port` is specified; starting a second `meerai web` instance fails fast rather than running a competing web server. When unspecified, Basic auth defaults to username `meerai` and password `12345678`, overridden by `--user`, `--password`, `MEERAI_SERVE_SECRET`, or `--auth` prompt.

`scripts/gen-favicon.py` generates the SVG brand logo and browser favicons (`logo.svg`, `favicon.svg`, `favicon.ico`, PNG icons, and `apple-touch-icon.png`) under `meerai-web/assets/`. `scripts/build-web.py` builds `meerai-web-core` for `wasm32-unknown-unknown`, runs the workspace `meerai-web-bindgen` helper (`wasm-bindgen-cli-support`) into `meerai-web/app/src/wasm/pkg/`, optionally runs `wasm-opt -Oz`, and runs Vite (`pnpm typecheck && vite build`) to bundle the React app, Wasm core, and `assets/` into `target/web/`. `meerai-web/build.rs` embeds every file under `target/web` (or `MEERAI_WEB_DIR`) into the binary.

`meerai-web/app/index.html` mounts React at `#root` and loads Vite's module entry. Default frontend development runs `pnpm --dir meerai-web/app dev` (`127.0.0.1:5173`, proxying `/api` with an Origin guard to `MEERAI_WEB_URL`).

### 2.7 Worker and item protocol

`spawn_worker` returns one `AgentCommand` sender and one `AgentEvent` receiver ([`meerai-agents/src/multi_turn_agent/worker.rs`](../meerai-agents/src/multi_turn_agent/worker.rs)). The registry is the only consumer and fans events out to clients.

Two constraints shape the browser API:

- An `Approve` for a request ID that is not pending is silently ignored by the worker. The registry rejects stale decisions before forwarding.
- A second `SubmitPrompt` while a turn runs is not supported. The registry rejects it as busy; the client queues the prompt locally and submits it when the turn ends, or steers it explicitly.

### 2.8 Replay and live state

The replay projection reconstructs transcript entries from logged events ([`meerai-session/src/replay.rs`](../meerai-session/src/replay.rs)). `Session::load_events` is the read-only history path. Neither includes in-flight deltas or pending requests: deltas are not logged. The registry folds live events and serves a snapshot plus a stream. The TUI folds the same events for its own view.

### 2.9 Implemented browser parity

| TUI workflow | Browser status |
| --- | --- |
| Layout, theme, transcript | Implemented: responsive shell, theme tokens, sidebar, turn rail, activity digests, Markdown, highlighted code. |
| Keyboard, navigation, copy | Implemented for the shortcuts in §4.3. Browser find, selection, zoom, and copy work on the DOM. |
| Composer and active turns | Implemented: multiline editing, IME, queue, steer, cancel, compact, reset. Clicking a queued row steers it; hover or focus reveals `Edit` and `Remove`; `Edit` opens the narrow queued-edit dialog and saves the new text in place. Hub `Chat` shows the same queue strip above its composer. Its rows are the open thread's `queued` runs, so the queue is server-side and survives a reload. Clicking a row calls `POST /api/hub/runs/{id}/steer-queued`, `Edit` swaps the row for an inline editor that calls `POST /api/hub/runs/{id}/queued-prompt`, and `Remove` calls `POST /api/hub/runs/{id}/stop`. The Hub composer effort and temperature buttons work with or without an open thread, apply while a turn runs (`POST /api/hub/sessions/{id}/sampling`), and show the open thread's saved values after a switch or reload. |
| Slash commands and palette | Implemented for the dispatcher's current command set plus `/settings` for in-browser configuration. The palette and composer completion group commands by the shared `CommandGroup` (`Session`, `Model`, `Context`, `Memory`, `Tools`, `View`, `App`), and completion sorts by match rank, then group, then label. `/effort` with no argument and `/sampling` open Settings → Context, where effort and temperature are edited together; the effort choices follow the active model's catalog levels and `/effort xhigh` or `/effort max` clamps to the nearest accepted tier. `/temp` with no argument cycles the temperature through `0.0`, `0.2`, `0.5`, `0.7`, `0.9`, `1.2`; `/temp <0.0..2.0>` sets it. `/vault` is an alias for `/vault-reset`. `/diagnose` toggles the inspector's Diagnose block. `/btw` opens a transient, read-only tab seeded from the active session; its summary has `transient: true`, so it stays out of the Sessions panel and never persists. Unknown commands stay errors, never prompts. |
| Mentions and definitions | Implemented: completion, apply, and resolved agent/skill chips with remove controls; the raw text stays in the textarea. The built-in `goal` and `orchestrate` skills accept `@goal` and `@orchestrate` as aliases for `@skill/goal` and `@skill/orchestrate`. |
| Approvals | Implemented: once, turn, session, decline, reason, cancel. A resolved request closes in every client. |
| Questions | Implemented: single and multiple choice, a multiline `Other` textarea, Back/Next, keyboard selection, submit, cancel. |
| Message actions, rewind, fork | Implemented: copy, rewind (`Both`, `Code`, or `Conversation`), fork before a message, and the draft restore on rewind. |
| Replay | Implemented through the shared replay projection. Historical items are not marked live. |
| Tabs and sessions | Implemented: open, resume, HTML5 drag or shortcut reorder, `+` create, detach, fork, confirmed delete. The left History rail lists stored sessions; each row carries a persistent overflow menu, so fork and delete are reachable by keyboard and touch without hovering. A session whose lock file is held by another process is listed as disabled with `held by another process` and a `Session held by pid=…` tooltip, so the click never produces an error; it stays clickable when it is the already-active tab. A failed row action reports its message inline instead of clearing silently, and relative ages re-render on a 30-second tick. `GET /api/sessions/history` reports `heldBy` from `meerai_session::session_lock_holder`, which probes the lock non-destructively. Tab state stays local. Provider, model, and approval mode are per session: a model or mode change applies to the active session and is stored in its row, and reopening the session restores those values. |
| Workspace review and search | Implemented: changed files with per-file Stage and Unstage actions, unified diff with a split toggle, debounced file/content search, highlighted preview. |
| User shell | Implemented through `SessionOpener::run_user_shell`; concurrent runs are tracked by id, the dialog and transcript receive the output, and the composer chips open the run list. |
| Status and usage | Implemented: workspace, branch, connection, mode, model, effective temperature with its tier (`temp 0.20 · medium`), live turn phase and elapsed timer (`llm: request …`, `llm: waiting …` with first-wire-frame and frame-count hints, `tool: …`, plus total turn duration), active tool, cost, throughput, update status badge, and clickable `N agents` / `N shells` counters for running work. The composer hint keeps cost and throughput only; token counters live in the Diagnose overlay. The bottom status bar `Diagnose` button (and `/diagnose` in Agent mode) opens a floating Diagnose overlay above the status bar rather than placing Diagnose in the right sidebar. It shows live turn phase, wire first-frame vs first-token (`Wire / TTFT`) timing and frame count, LLM vs tool time (with request, retry, and tool-call counts and any last retry error), last-request tokens, last-request cache hit ratio, last-request cache write tokens, estimated session cost, context use, memory tokens, and tool schema tokens. The Changed files block is also shown by default and has a Show/Hide control. It does not show a cumulative cache ratio: the percentage is always the last request, and a fork or a resumed stored session shows `n/a` until a new request reports usage. Browser notifications are not shown yet. |
| Hub attention | Implemented: one derived list in `src/state/hub-attention.ts` classifies approvals, questions, worker permission requests, env requests, failed runs (with both `Open session` and soft `Dismiss` via `POST /api/hub/runs/{id}/dismiss`, preserving `Continue` retry and Work History), stale or interrupted sessions, and pending trust. The Hub header carries one `Attention` entry point whose accessible name includes the count; it opens the `Needs attention` section of the Hub inspector, and the filter is URL-addressable at `/hub/attention` and `/hub/attention/{kind}`. The `Ops` tab and the Hub inspector render the same `AttentionItemCard` over the same list, so an approval has one shape and one action set wherever it appears. Live Hub `question-ask` requests render selectable choices and custom answers inline above the Hub Chat composer (with a `1 of N` queue badge when multiple are pending) and in `HubQuestionDialog` opened via `Answer question` from the Hub inspector or Ops (`POST /api/hub/inbox/{session_id}/questions/{request_id}`). Live approvals expose `Details` to open `HubApprovalDialog` with full unclipped preview/detail, `Accept once`, `Allow turn`, `Allow session` (hidden for `sandbox_escape` and `spend`), `Decline`, `Reason`, and `Cancel turn`. Environment `request_access` requests render `Grant access` (`POST /api/hub/env-requests/{id}/decide`), network egress `permission` requests (`kind = "network"`) render `Whitelist & resume` (`POST /api/hub/permission-requests/{id}/decide`, adding the normalized host pattern to the workspace allowlist immediately and waking the parked turn in place or coalescing offline fallback approvals into one queued notice), and `SessionRecoveryDialog` renders stale/interrupted question prompts and choices (`Answer & Recover` alongside `Clear & Recover`). `HubShell` shares one in-flight action map across the inspector and Ops, awaits inbox refresh before clearing busy state, and auto-closes live approval, question, and recovery modals when resolved concurrently elsewhere. |
| Reload | Implemented through `/reload`; it reloads config and reports warnings. |
| Context, loop, memory, routing, packs, subagents | Implemented as one tabbed Control panel: `/context`, `/loop`, `/memory`, `/routing`, `/packs`, `/definitions`, and `/subagent` open the matching tab. The Context tab shows the token breakdown, projection toggles, turn pin/unpin, summarize-from-here, the summary-focus input, and a blob viewer. The Loop tab shows the objective, done condition, constraints, phase, items with action and observation, and round and turn counts; `/loop resume` queues one continuation turn for a restored loop, and `@goal <instruction>` or `@orchestrate <instruction>` starts the goal or multi-area preset. The Memory tab lists project memories, searches them, pins/unpins and deletes entries, and supports confirmed memory compaction (`/compact-memory`). The Subagent tab exposes name (one word, optional), agent, task, model, mode, steps, tokens, cost, and tool subset. The Packs tab installs, pins, enables, trusts, and removes packs and lists definition diagnostics with a `model`/`manual` marker for skills. The panel fetches `GET /api/memories`, `/api/routes`, `/api/packs`, and `/api/definitions/diagnostics`; mutations and spawns call `POST /api/actions`, which runs the same `meerai-host` executor as the TUI. Context and loop state arrive through `ContextUpdated` and `LoopUpdated`; blobs use `GET /api/sessions/{id}/blobs/{key}`. `/vault-reset` opens a confirmation panel that calls the shared reset action. |
| Providers and sign-in | Implemented: provider status, model choice, API key, ChatGPT sign-in, paste, cancel, removal. |
| ACP | Implemented: `/acp` creates an ACP session; tabs and header show `ACP` badges with the external-engine warning banner. |
| Reconnect | Implemented: snapshot, cursor, resync, manual Reconnect action, and no automatic replay of unknown outcomes. |
| Scrollbars | Implemented globally in `src/index.css`: `scrollbar-width: thin` plus `::-webkit-scrollbar` at `8px`, transparent track, rounded thumb with a transparent border, and a muted thumb color from `--scrollbar`. Both the standard and WebKit paths are set so Firefox and Chromium match. The thumb brightens to `--scrollbar-hover` on hover. `--m-border` is now a 3:1 control edge, so it is too strong for a scrollbar; `--scrollbar` mixes it down toward `--m-faint` instead. `no-scrollbar` stays limited to the command palette. |

### 2.10 Accessibility contract

The browser client targets WCAG 2.2 AA. These rules are enforced by tests, not by convention.

| Area | Contract |
| --- | --- |
| Contrast | Text tokens clear 4.5:1 and `--m-border` clears 3:1 in both themes. `src/lib/theme.test.ts` computes the ratios and fails on regression. |
| Focus | Every interactive element has a visible `focus-visible` ring from `--m-focus`. Nothing that is visually hidden stays in the tab order. |
| Landmarks | A skip link targets `#main-content`. The Agent workbench and the Hub shell both expose it as a focusable `<main>`-equivalent region. |
| Tabs | The session tab strip is a `role="tablist"` with `aria-selected`, roving tabindex, and `Arrow`/`Home`/`End`/`Delete`. |
| Segmented controls | `SegmentedControl` is a `role="radiogroup"` with `aria-checked`, roving tabindex, and `Arrow`/`Home`/`End`. It backs the Agent/Hub switch, the Hub display mode, the Hub views, and the worker inspector sections. |
| Composer | The textarea carries `aria-expanded`, `aria-controls`, `aria-activedescendant`, and `aria-autocomplete` while suggestions are open, so the active option is announced. |
| Status | The connection indicator is a polite live region. Status-bar chips carry the action in their accessible name, and the full workspace path is exposed as text rather than a focus stop. |
| Dialogs | `ConfirmDialog` focuses Cancel on open and supports a typed `confirmPhrase` for destructive actions. |
| Drawers | Rail and inspector backdrops are `aria-hidden` and out of the tab order; the panel itself is the labelled landmark. The Hub inspector is a labelled `complementary` landmark with the same backdrop rule. |
| Hub header | The Hub sub-bar is three named `role="group"` clusters: `Hub display`, `Hub views`, and `Hub actions`. The attention entry point puts its count in the accessible name (`Needs attention: 3 pending`) and reports open state through `aria-expanded`. |
| Attention section | One derived list backs the Hub inspector section and the `Ops` tab. The section announces its count in a polite live region, filters by kind through a `SegmentedControl` radiogroup, and reports per-item pending and failure inline instead of silently. |
| Workflow board | The canvas is named (`Workflow board`). Each node card is a `role="group"` with the worker name and an `aria-description` of kind, status, task counts, and subagent count, so a node is not read as one run-on string. Lane toggles are `aria-pressed` buttons with the lane name, node count, and show/hide action in the name. The toolbar `Diagnose` toggle opens a labelled `role="region"` workspace rollup under the stat strip: spend, UTC-windowed or lifetime budget spend against the workspace cap, runs by state, open/blocked/done tasks (counting `open` and `in_progress` as open), top spender, priciest run, and the count of runs with no catalog pricing. A null cost is unpriced, never $0. The Flow inspector's `Done` tab also carries a per-run `Diagnose` section for the selected agent's active or latest run: state, origin, estimated cost, window spend against the agent cap, duration, last-event age, parent run, and error. |
| Hub Diagnose overlay | The Hub inspector orders its sections as `Needs attention`, `MCP servers`, and `Brain` (`MCP servers` stays collapsed by default unless a server needs auth). The bottom status bar `Diagnose` button opens a floating overlay rendering the shared `SessionDiagnoseStats` (omitting unreported empty fields and folding token/window details behind `More details`), plus active `Agent` and `Run` rows when available. The session-events response carries `usage`, `metrics`, and `context` from the live session detail, and the hub reducer keeps the last non-empty values across paginated refreshes. |
| Workflow outline | `role="tree"` with roving tabindex, `ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight`/`Home`/`End`, `aria-expanded` lane toggles, and `role="group"` wrappers. |
| Target size | Interactive controls are at least 24×24 px. The board node actions were raised from 20 px. |
| Motion | `prefers-reduced-motion` neutralises animation, transition, and shimmer globally. |

Shared primitives live in `src/components/`: `icon-button.tsx`, `pending.tsx`, `empty-state.tsx`, `field.tsx`, `attention-item.tsx`, and `stat-strip.tsx`. The shell primitives live in `src/components/shell/`: `rail.tsx` (`RailHeader`, `RailSectionLabel`, `RailBody`, `RailFooter`, `RailRow`) and `workbench-header.tsx` (`WorkbenchHeader`, `WorkbenchSubBar`, `PageHeader`). Both modes build their left rail, right rail, and content header from these, so the Agent workbench and the Hub shell keep one rhythm: an `h-11` rail header band, a `min-h-12` content header with a `size-7` icon tile, and a `bg-panel` surface with a `border-hairline` edge. The `--panel`, `--panel-raised`, `--hairline`, `--hairline-strong`, `--accent-soft`, and `--accent-line` tokens in `src/index.css` back those surfaces; `--shadow-1`, `--shadow-2`, and `--shadow-3` back the elevation. Prefer them over ad-hoc markup so a new screen inherits the contract.

Hub mutations go through `useHubActionMap` in `src/features/hub/use-hub-action.ts` (and shared attention card handlers in `src/features/hub/use-attention-actions.ts`). A mutation that can fail must expose `pending` and `error`, not fire and forget. `src/state/hub-attention.ts` is the single derivation of "what needs the operator", consumed by `countPendingRequests` and by every attention surface.

### 2.11 Hub routes

The Hub keeps its state in the URL so a reload or a shared link restores the same view. `src/app/router.tsx` parses the path into store state and writes the store back to the path.

| Path | Restores |
| --- | --- |
| `/hub` | The last classic tab, or `Chat` with its open thread. |
| `/hub/board` | Board display mode. |
| `/hub/chat/{sessionId}` | Classic Chat with that thread open. |
| `/hub/work/{active\|history}` | The Work tab and its sub-tab. |
| `/hub/workspace/{general\|brain\|integrations\|extensions\|access}` | The Workspace Brain memory view (`notice`, `decision`, `progress`, `fact`, `convention` — pinned invariants preload within a 2 KiB cap while unpinned items load lazily via `memory-search` and `memory-get`, and `Compact Brain` merges redundant entries via `POST /api/hub/workspaces/memories/compact`) or settings section; Hub also supports `RemoveSessionDialog` (`Summarize & remove` to save a session summary into Brain before deletion via `POST /api/hub/sessions/{id}/summarize-delete`). |
| `/hub/attention` | The Hub inspector with the attention section expanded, unfiltered. |
| `/hub/attention/{kind}` | The Hub inspector with the attention section expanded and filtered to one kind (`approval`, `question`, `permission`, `env`, `failed_run`, `stale_session`, `trust`). An unknown kind falls back to unfiltered. |

Closing the attention section leaves the attention path. The section is part of the inspector, not a seventh tab, so `HubTab` and the classic view switch are unchanged.

## 3. Planned

The remaining work is automation, bundle gating, and manual accessibility sign-off, not a renderer migration.

| Item | Description | Gate |
| --- | --- | --- |
| Browser notifications | Optional notifications for turn completion when the tab is hidden. | Permission and privacy review |
| Search request ids | Add explicit client sequence tokens on preview/search requests beyond query/mode matching. | Workspace search tests |
| Accessibility audit | Run VoiceOver and NVDA across nested dialogs and document screen-reader verification. | Audit record |
| Browser automation | Add a headless browser suite for mount, snapshot, prompt, approval, and settings flows. | CI browser runner |
| Bundle budget | `scripts/build-web.py` enforces release gzip budgets (`200 KiB` for `meerai_web_core_bg.wasm` and `750 KiB` total JS/CSS/Wasm) in CI. | Release check |
| CI bundle build | CI runs `python3 scripts/build-web.py` before `cargo test --workspace` so the embedded React + Wasm bundle is built and tested in `meerai-web`. | CI time budget |
| Transcript click-to-open | The TUI opens a clicked transcript path through `HostAction::OpenInEditor`. The browser has the action (`/open`, `POST /api/actions`) but no click handler on rendered paths. | Parity with `docs/tui-design.md` §2.3 |
| Accessibility & layout polish | Completed Hub revamp documented in [hub-ui-revamp-plan.md](hub-ui-revamp-plan.md) | Release gates in §3 above |

## 4. Reference

### 4.1 HTTP and SSE routes

| Method | Path | Purpose | Auth rule |
| --- | --- | --- | --- |
| GET | `/api/snapshot` | Registry and active-session snapshot with `event_id` | Basic when enabled; open only if auth is disabled |
| GET | `/api/events` | SSE stream; `?after=` or `Last-Event-ID` | Basic when enabled; open only if auth is disabled |
| POST | `/api/sessions` | Create a native or ACP session | Basic when enabled; open only if auth is disabled |
| POST | `/api/sessions/{id}/prompt` | Submit a prompt | Basic when enabled; open only if auth is disabled |
| GET | `/api/sessions/history` | Stored session list | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}` | Session detail | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}/events` | Session event history | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/open` | Open a stored session | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/activate` | Make a session active | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/close` | Close the worker | Basic; 401 if auth is disabled |
| DELETE | `/api/sessions/{id}` | Delete stored history | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/fork` | Fork a session | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/btw` | Open a transient, read-only side session seeded from this one. Body: `{ "text": "optional first question" }`. The summary has `transient: true`. | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/steer` | Steer the running turn | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/cancel` | Cancel the turn | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/compact` | Compact context, with an optional `focus` string | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/reset` | Start a fresh conversation: shadows prior turns, keeps the system prompt, deletes nothing | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/rewind` | Rewind code, conversation, or both | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/model` | Set the model | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/mode` | Set the approval mode | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/apply-agent` | Apply an agent definition | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/apply-skill` | Apply a skill definition | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/shell` | Run a user shell command. Body: `{ "command": "...", "runId": "optional" }`. The summary's `shellRuns` lists the runs that are still active. | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/approvals/{request}` | Decide an approval | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/questions/{request}` | Answer a question | Basic; 401 if auth is disabled |
| GET | `/api/workspace/files` | List workspace files and directories | Basic; 401 if auth is disabled |
| GET | `/api/fs/list` | List host directories and files for the attach picker; `?path=` accepts absolute, `~/`, drive-letter, UNC, or workspace-relative input | Basic; 401 if auth is disabled |
| GET | `/api/workspace/search` | Search names or content | Basic; 401 if auth is disabled |
| GET | `/api/workspace/preview` | Preview a file | Basic; 401 if auth is disabled |
| GET | `/api/workspace/changes` | List working-tree changes | Basic; 401 if auth is disabled |
| GET | `/api/workspace/diff` | Working-tree diff | Basic; 401 if auth is disabled |
| POST | `/api/workspace/stage` | Stage or unstage one path (`path`, `stage`) | Basic; 401 if auth is disabled |
| GET | `/api/providers` | Provider catalog and credential status | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/api-key` | Store an API key | Basic; 401 if auth is disabled |
| DELETE | `/api/providers/{id}/credential` | Remove a stored credential | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/base-url` | Set or clear a base URL | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/chatgpt/start` | Start a ChatGPT sign-in | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/chatgpt/{attempt}/paste` | Paste a redirect URL | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/chatgpt/{attempt}/cancel` | Cancel a sign-in attempt | Basic; 401 if auth is disabled |
| POST | `/api/actions` | Run a host action such as `/memory`, `/routing`, `/packs`, `/context`, `/pin-turn`, `/context-policy`, `/summarize`, `/subagent`, or `/open` | Basic; 401 if auth is disabled |
| GET | `/api/memories` | List or search project memories (`?query=`) | Basic; 401 if auth is disabled |
| GET | `/api/routes` | List task model routes | Basic; 401 if auth is disabled |
| GET | `/api/packs` | List installed packs | Basic; 401 if auth is disabled |
| GET | `/api/definitions/diagnostics` | Agent and skill diagnostics | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}/context` | Latest context breakdown | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}/blobs/{key}` | Read a spilled tool-output blob | Basic; 401 if auth is disabled |
| POST | `/api/settings` | Update settings | Basic; 401 if auth is disabled |
| POST | `/api/reload` | Reload configuration | Basic; 401 if auth is disabled |

The launch surfaces always configure Basic auth. The four open rows are a library-state caveat, not a supported launch mode.

### 4.2 Approval decisions

| Control | Key | Decision | Grant |
| --- | --- | --- | --- |
| Approve once | `y` / `Enter` | `Accept` | none |
| Allow turn | `t` | `Accept` with `Turn` | Turn grant, cleared at turn end |
| Allow session | `a` | `AcceptForSession` | Session grant |
| Decline | `n` | `Decline` | none |
| With reason | `r` | `DeclineWithReason` | none |
| Cancel request | `c` | `Cancel` | none |

`Esc` leaves reason editing back to the action row without a decision; closing the dialog with `Esc` leaves the request pending so it can be reopened from the pending pill (`c` cancels the request). This differs from the TUI on purpose: there `Esc` and `c` both cancel, because a terminal overlay has no other meaning for `Esc`. In the question dialog `Esc` cancels the question in both clients. Any attached client can resolve it; the first valid decision wins and later decisions are rejected as stale.

### 4.3 Browser shortcuts

| Action | Shortcut | Notes |
| --- | --- | --- |
| Command palette | `Alt+K` | Does not use `Ctrl+P` (print); `Ctrl+K` is reserved by some browsers. |
| Focus composer | `Alt+A` | Does not use `Ctrl+L` (address bar). |
| Next / previous tab | `Alt+]` / `Alt+[` | Does not use `Alt+Left` / `Alt+Right` (history). |
| Select tab 1–9 | `Alt+1` … `Alt+9` | Mirrors the TUI. |
| Move tab left / right | `Alt+Shift+[` / `Alt+Shift+]` | Drag also works. |
| Close tab view | `Alt+W` | Detaches the view; it does not close the worker. Guard against text focus. |
| Toggle sidebar / Hub inspector | `Ctrl+B` | Toggles the Agent inspector, or the Hub inspector in Hub mode. Safe because the app has no `contenteditable` region. |
| Cycle approval mode | `Alt+M` | `plan` → `ask` → `auto`. |
| Sessions sidebar / Hub rail | `Alt+S` | Reveals and focuses the left Sessions panel, the same surface as `/sessions`; in Hub mode it toggles the workspace rail. |
| Model picker | `Alt+L` | Opens the same modal as `/model`. |
| Workspace diff | `Alt+Shift+D` | Opens the same view as `/diff`. |
| Workspace search | `Alt+Shift+F` | Opens the same view as `/search`. |
| Steer queued prompt or draft | `Alt+G` | Steers the oldest queued prompt, or the active draft when the queue is empty; does not use `Ctrl+G`. In Hub `Chat`, it steers the oldest queued message of the open thread into the running turn. |
| Cancel turn | `Alt+X` | Also available as a visible button. |
| Copy latest answer | `Alt+C` | Requires a user gesture for the Clipboard API. |
| Help | `?` | Only when focus is not in a text field. |
| Approval decisions | `y` `t` `a` `n` `r` `c` | Only inside the approval dialog, and not while the reason editor has focus. |
| Close dialog | `Esc` | Except the approval dialog while reason editing is active. |

`Alt` means `Option` on macOS. Handlers do not run when focus is in a text field, except approval and question decisions. Every shortcut also exists as a visible control.

### 4.4 Theme tokens

`ThemeTokensDto` maps one-to-one to CSS custom properties:

| DTO field | CSS variable |
| --- | --- |
| `background` | `--m-bg` |
| `surface` | `--m-surface` |
| `surface_high` | `--m-surface-high` |
| `text` | `--m-text` |
| `muted` | `--m-muted` |
| `faint` | `--m-faint` |
| `accent` | `--m-accent` |
| `interactive` | `--m-interactive` |
| `border` | `--m-border` |
| `error` | `--m-error` |
| `warning` | `--m-warning` |
| `success` | `--m-success` |
| `info` | `--m-info` |
| `diff_added` | `--m-diff-added` |
| `diff_removed` | `--m-diff-removed` |
| `diff_context` | `--m-diff-context` |
| `code_function` | `--m-code-function` |

The host sends effective theme strings. The client accepts `#rgb`, `#rrggbb`, or a CSS color name and otherwise keeps the default. Theme values are written as custom properties, never as arbitrary CSS. When `Host theme` is selected, `UiTheme::resolve` also computes `--m-on-accent` and `--m-on-warning` contrast foregrounds from `accent` and `warning`. Selecting `Host theme`, `System`, `Light`, or `Dark` updates `meerai.browser-theme` in `localStorage` and persists `theme.color_scheme` in user `settings.yml` when writable so restarts keep the chosen mode.

The canonical Meerai palette is documented in [design-tokens.md](design-tokens.md). The dark workspace uses pure neutral `#090909` background, `#111111` card surfaces, `#1A1A1A` muted bands, `#F5F5F5` text, `#2DD4BF` primary teal accent (from [logo.svg](../crates/meerai-web/assets/logo.svg)), and crisp semantic status tones (`#4ADE80` success, `#51A2FF` info, `#FBBF24` warning, `#FF6467` destructive). The light workspace uses `#FFFFFF` background/card surfaces, `#FAFAFA` sidebar, `#0A0A0A` text, `#0D9488` primary teal accent, and matching high-contrast semantic tokens (`#16A34A` success, `#155DFC` info, `#D99000` warning, `#DC2626` destructive).

Contrast is a hard requirement, not a preference. Host-supplied overrides validate against AA contrast in `src/lib/theme.test.ts` so interactive text and borders never lose legibility, while `--m-focus` carries the focus ring (`--ring`).

`HostPalette` in `crates/meerai-host/src/theme.rs` and `ThemeTokensDto` in `meerai-web-protocol` carry the matching hex fallbacks, while `theme-apply.ts` only sets `data-theme-source="host"` when host tokens differ from defaults so OKLCH stylesheet tokens drive the default UI cleanly.

Motion respects `prefers-reduced-motion`: the stylesheet neutralises animation, transition, and shimmer globally, so new animated components inherit the guard without extra work. Live status pills use a compact `6px` pulsing dot alongside text status; heavy ambient glows and card drop shadows are omitted.

Keep surfaces neutral and sharp (`0` elevation on cards and toolbars), reserving teal `primary` and saturated status colors (`info`, `success`, `warning`, `destructive`) strictly for calls to action, telemetry, and state signals.

### 4.5 Build commands

```sh
cargo check -p meerai-web-core --target wasm32-unknown-unknown
cargo test -p meerai-web-core
python3 scripts/gen-web-types.py
python3 scripts/build-web.py --core-only
python3 scripts/build-web.py --dev
python3 scripts/build-web.py
pnpm --dir meerai-web/app dev
pnpm --dir meerai-web/app test
cargo run -p meerai-cli --features web -- web
make build-web-core
make build-web
make run-web
make dev
make install
```

`MEERAI_WEB_DIR` points the server at an unembedded bundle during development. The release build embeds `target/web`, and every release archive and `make install` binary ships with `--features web`.

### 4.6 Hot-restart development loop

`make dev` (or `python3 scripts/dev.py`) runs the build-and-restart loop under `watchexec`. It is the intended way to work on meerai in meerai.

```sh
make dev                                  # full loop, resume the latest session
python3 scripts/dev.py --no-web           # skip the Wasm build for Rust-only changes
python3 scripts/dev.py --no-resume        # always start a fresh session
python3 scripts/dev.py -- --port 3000     # forward flags to `meerai web`
```

The loop has two layers. `watchexec` watches `*.rs`, `*.toml`, `*.yml`, `*.css`, `*.html`, `*.js`, `*.svg`, and `*.py` outside `target/`, `dist/`, and `.git/`, and sends `SIGHUP` to the supervisor on a change. The supervisor rebuilds the Wasm bundle with `--dev` and then `cargo build -p meerai-cli --features web`. It restarts `meerai web` only when both steps succeed.

The observable guarantees:

- A failed build leaves the previous server running. The browser keeps its SSE connection, so an in-flight turn is not interrupted.
- A successful build stops the old server with `SIGINT`, waits for its graceful shutdown, and starts the new binary on the same port.
- The new server resumes the latest session with `--continue`, so the browser tab reconnects to the same session log. When no stored session exists yet, the loop falls back to a fresh session once and then keeps resuming.
- Each restart resets the registry sequence. A reconnecting client whose cursor is ahead of the new host sends `?after=<n>` with `n` greater than the new `current_seq`, and the registry answers `ResyncRequired`, so the client re-bootstraps from a snapshot instead of waiting on a silent stream.
- Server output goes to `target/dev-serve.log`. The supervisor prints the tail when a start fails.

## 5. Invariants

- The host is the source of truth for workers, turns, history, policy, grants, and pending requests. The browser never invokes a tool directly.
- State reducers carry no DOM types. UI actions become explicit `UiEffect` values.
- Untrusted content is text. No `dangerouslySetInnerHTML`, no `innerHTML`, no raw Markdown HTML, no remote image load.
- Transcript text stays in the DOM. Do not virtualize it or move it into a canvas.
- A disconnect, reload, modal close, or focus change never decides a request or cancels a shared turn.
- The first valid decision for a pending request wins. Later decisions are stale.
- A direct prompt submit while a turn runs is rejected by the host. Queueing is a client behavior.
- Dialogs trap focus and restore it to the opener.
- Browser storage holds no transcript, draft, queue, or secret.
- The server stays loopback-only with mandatory Basic auth on both launch surfaces.
- `plan` mode stays hard read-only through every browser and TUI surface.

## 6. Open questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Does per-frame delta coalescing materially improve long-turn typing latency? | Measure a 10k-token fixture turn. |
| 2 | Does `content-visibility: auto` preserve find-in-page and screen-reader order? | Test in Chromium, Firefox, and Safari. |
| 3 | Which browser and OS combinations are release blockers, and which are best effort? | A written matrix and smoke results. |
| 4 | Should the Settings panel expose raw theme values or only reviewed presets? | Security review of the CSS value grammar. |
| 5 | Can CI run a real browser without a long setup step? | A headless browser spike. |
| 6 | Should the current gzip bundle size become a hard CI gate? | Add the gate to CI. |