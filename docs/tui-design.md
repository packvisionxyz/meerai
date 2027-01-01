# TUI Design: Selection-First Modal Agent Harness

Specifies the interactive terminal UI (`meerai-tui`): implemented behavior, modes, keybindings, overlays, rendering invariants, and planned work.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-11-19 |
| **Audience** | TUI users and `meerai-tui` contributors |
| **Scope** | `meerai-tui` (layout, modes, keybindings, overlays, rendering); host seams in `meerai-cli` |
| **Related** | [desktop-and-remote-access.md](desktop-and-remote-access.md) · [harness-spec.md](harness-spec.md) · [architecture.md](architecture.md) · [harness-internals.md](harness-internals.md) · [acp.md](acp.md) |

## 1. Overview

`meerai-tui` is a modal, selection-first terminal interface: the composer uses Insert mode (`INS`) and the transcript uses Normal mode (`NOR`) so typing never collides with scrolling or expanding output. Actions are discoverable through slash commands, a command palette, and completion popups. File listing and content search go through `WorkspaceQuery`.

The TUI maintains two-way workflow parity with the host protocol (`meerai-host` / `meerai-web-protocol`). Client-specific conveniences (for example `settings.yml` editing in the TUI) stay in each client's spec.

## 2. Implemented

### 2.1 Screen layout

Four surfaces: transcript, optional sidebar, composer, and one-row statusline.

```text
┌─────────────────────────────────────────────────┬──────────────────────────┐
│ Conversation & tool stream                      │ Sidebar (ctrl+b)         │
│                                                 │  session / provider /    │
│   14:32                                         │  model / auth / dir      │
│ ▌ Refactor the agent loop                       │  MCP / agents / tools    │
│   ▸ 1 command · 2 reads · 1 edit                │  ─────────────────────── │
│   14:33                                         │  DIAGNOSE [hide]         │
│   Done. The loop now retries once.              │  ─────────────────────── │
│                                                 │  File changes [hide]     │
│                                                 │  src/loop.rs  +18 -9     │
├─────────────────────────────────────────────────┴──────────────────────────┤
│ Composer (INS) — @ mentions, / commands                                    │
│ INS · ASK · model · provider · temp 0.70                                   │
├────────────────────────────────────────────────────────────────────────────┤
│ ~/code/repo  main  42 tok/s  ⠋ Ran code-shell                              │
└────────────────────────────────────────────────────────────────────────────┘
```

- **Sidebar (`ctrl+b`):** hides below `MIN_SIDEBAR_WIDTH` and restores on resize. Three independently sized panels on `surface`:
  - **Session overview** (11-content-row floor when space allows): `session`, `provider`, `model`, `auth`, `dir` (`~`-shortened), `MCP`, `AGENTS` (`main` + up to 4 subagents, running first, display-only; extra collapse into `… N more`), and `TOOLS` (transcript calls only; built-in tools are never enumerated, and live `subagent-run`/`acp-run` tool items merge into their `SubagentRun` row).
  - **`DIAGNOSE`** (shown by default; 11 rows idle, 14–16 with `TurnActivity`, capped on short terminals; `/diagnose` or header click collapses to 3 rows). Leading `TurnActivity` rows show phase (`llm: request|waiting|streaming|tool args|retry`, `tool: <name>`, or `idle · step N`, plus `(idle …)`/`stall …` after 5+ s silent), wire timing (`0f (connecting)`, `1st <ms>`, `tok <ms>`, frame count), cumulative LLM time + request/retry counts, cumulative tool time + call/step counts, and optional `last err`. Remaining rows: last-request tokens (`↑prompt ↓completion`), last-request cache hit ratio (provider-reported, never cumulative; `n/a` after fork/resume until new usage), cache write tokens, estimated cost (`n/a` if unpriced), output speed (completion tokens / first-token-to-end-of-stream) and last-turn duration (restored on resume), context use, memory tokens, and tool schema tokens.
  - **File Changes** (shown by default; collapses to 3 rows retaining count; gives up height first on short terminals). Pages via clickable `… and N more` and mouse wheel; clicking a file opens the diff modal.
- **Anchor rail:** sits between transcript and sidebar (right edge if sidebar hidden) when transcript scrolls and has ≥2 user turns. Each turn has a 1-based row; nearest to top is accented; `⋮` marks hidden turns. Click jumps, drag scrolls, hover paints the turn band.
- **Transcript header & timestamps:** one-line header (`meerai provider/model [auth]`, or `agy (acp)` + external-engine warning on ACP tabs). Clock lines sit on their own faint row above each user message and the last agent reply of each turn (`HH:MM` today, `Mon D HH:MM` otherwise), sourced from `LoggedEvent::ts_ms`.
- **Theme:** opencode dark palette defaults, overridable via `theme` in user/project settings (`meerai-tui/src/theme.rs`). Accepts `#rgb`, `#rrggbb`, or terminal color names; invalid values warn and keep defaults.

### 2.2 Global shortcuts

Active in any mode unless a modal is open.

| Key | Action |
| --- | --- |
| `ctrl+p` / `ctrl+shift+p` | Command palette |
| `shift+tab` | Cycle approval mode: `plan` → `ask` → `auto` |
| `ctrl+n` | New session tab (reuses open empty tab) |
| `ctrl+s` | Session picker |
| `ctrl+w` | Close tab |
| `alt+shift+left` / `alt+shift+right` | Move active tab |
| `alt+1..9`, `alt+left/right`, `ctrl+PageUp/Down` | Switch tabs |
| `ctrl+o` | Model picker |
| `ctrl+a` | Provider connect |
| `ctrl+f` / `ctrl+shift+f` | Search files / file contents |
| `ctrl+e` | Review changed files |
| `ctrl+b` | Toggle sidebar |
| `ctrl+k` | Compact context |
| `ctrl+shift+r` | Reset conversation |
| `ctrl+q` | Quit |
| `f1` | Help |
| `ctrl+c` | Cancel running turn; twice within 2 s exits |

Mouse tab reorder: press switches immediately, dragging >2 columns arms reorder, release drops. Order persists in SQLite `user_config` (`ui_tabs`).

### 2.3 Normal mode (`NOR`)

| Key | Action |
| --- | --- |
| `i` / `a` | Focus composer, enter `INS` |
| `j` / `k` / `Down` / `Up` | Scroll transcript |
| `ctrl+d` / `ctrl+u` | Half-page down / up |
| `gg` / `G` | Top / bottom |
| `y` | Yank latest assistant (or error/system) text |
| `/` or `ctrl+f` | Workspace file/content search |
| `Esc` | Cancel running turn |
| `q` | Quit |

Clipboard writes use OSC 52 plus native helpers (`pbcopy`, `clip`, `wl-copy`, `xclip`, `xsel`). Mouse drag selects text and copies on release (no keyboard Select mode).

Clicking a workspace file path in the transcript queues `HostAction::OpenInEditor` (`app/input.rs`, `meerai_syntax::detect_path_reference`) at the referenced line; `/open` guards apply (absolute paths and `..` rejected; `plan` mode refuses). Editor order: `MEERAI_EDITOR`, `VISUAL`, `EDITOR` (no shell). Drag selection wins over clicks.

### 2.4 Insert mode (`INS`) and composer

- Multi-line soft-wrapped buffer (`wrap_composer`, `ui/composer.rs`), grows up to 8 rows then scrolls. `Up`/`Down` move across wrapped rows preserving goal column (`composer_vertical_move`).
- `Enter` submits. `shift+enter`, `alt+enter`, `ctrl+enter`, `ctrl+j`, or trailing `\` insert a newline. Requests kitty keyboard protocol (with alternate keys) on startup and resize; terminals without it should use `ctrl+j`.
- While a turn runs, `Enter` queues (`Queued N message(s) · ctrl+g sends now`); `ctrl+g` steers oldest queued message (or current draft) at the next step boundary. Queue state is display-only (never logged).
- `@` opens Mentions (§2.6); `/` on empty line opens slash completion; `/model ` opens model completion. `Tab` accepts; `Esc` dismisses completion, then returns to `NOR` keeping draft.
- All modal text fields share `meerai_input::TextInput` (multiline, cursor motion, word/line delete, selection, paste; `shift`/`alt`/`ctrl+enter` inserts newline, plain `Enter` submits).
- Composer clicks/drags select and copy on release (clamped to box); double-click within 400 ms selects the word.
- **Queued band** (`queued_band_rows`, `render_queued_band`): sits above composer, max 2 rows per message, 6 rows total + `… N more queued`. Each item has `edit` (wrapped multi-line dialog, `alt+enter` newline, `Enter` saves) and `✕` (drops).
- **Footer:** mode badge (`INS`/`NOR`), approval mode, model, provider (or `agy (acp)`), and independent `effort <tier>` / `temp <v>` badges (tab override falls back to `context.effort`/`context.temperature`).
- Leading `!` runs a user shell command (§2.14).

### 2.5 Slash commands

Shared table in `meerai-commands` (with `group`, `clients`, `takes_arg`, `requires_arg`), dispatched in `meerai-tui/src/app/commands.rs` (unit test verifies every listed command has a dispatch arm). Aliases stay dispatch-only: `/tv`, `/find`, `/q`, `/ctx`, `/routes`, `/subagents`, `/vault`.

| Command | Action |
| --- | --- |
| `/help` | Commands and shortcuts |
| `/auth` | Credential sources and default provider (read-only; `/connect` configures) |
| `/connect [custom]`, `/provider [custom]` | Configure/switch provider or open custom form |
| `/model [name]` | Pick or set model |
| `/effort [low\|medium\|high\|xhigh\|max]` | Set session reasoning tier or open sampling panel (never rewrites explicit temp) |
| `/temp [0.0..2.0]` | Set temperature or cycle `0.0/0.2/0.5/0.7/0.9/1.2` (never rewrites effort) |
| `/sampling`, `/temperature` | Sampling panel (Left/Right cycle accepted model tiers; `l`/`m`/`h`/`x` pick tier; `Tab` switches fields; type `default` to clear temp) |
| `/tier [standard\|flex]` | Show or set inference service tier |
| `/agent <id>`, `/skill <id>` | Apply markdown definition at next step boundary |
| `/agents`, `/skills` | Mentions popup (agents) / Definitions panel (skills) |
| `/mode [plan\|ask\|auto]` | Show or set approval mode |
| `/compact [focus]` | Compact context with optional focus |
| `/context` | Context panel (buckets, watermark, projection toggles, pin/unpin, summarize-from-here, blob viewer) |
| `/loop [resume]` | Read-only loop panel (`j`/`k`/PageUp/PageDown, `Esc`). Use `@goal` or `@orchestrate` to start presets |
| `/memory [query]` | Memory panel (list, search, `p` pin, `d` delete, `c` compact) |
| `/remember <note>`, `/forget <id>`, `/pin <id> [off]` | Save, delete, or pin project memory |
| `/compact-memory [all]` | Deduplicate/compact memories (`all` includes pinned) |
| `/routing [set <task> <provider::model> ...]` | Routing panel or route change |
| `/packs`, `/pack <verb> <id> [rev]` | Packs panel or pack change |
| `/definitions` | Definitions tab (agents, skills, token estimates, warnings, `model`/`manual` marker) |
| `/subagent` / `<agent> <task>` / `cancel <item>` | Spawn form, direct spawn, or cancel |
| `/vault-reset` | Confirmation dialog (type `reset` to wipe credentials and reinit vault) |
| `/mcp [list\|trust\|untrust\|reload]` | MCP servers panel or project `.mcp.json` trust/reload |
| `/open <path>[:line]` | Open workspace file in `$EDITOR` (no abs paths or `..`) |
| `/search [query]` (`/tv`, `/find`), `/grep [query]` | File / content search |
| `/diff [path]` | Diff review |
| `/sidebar`, `/diagnose` | Toggle sidebar / sidebar diagnose block |
| `/sessions [id]`, `/new`, `/close` | Session picker/switch, open tab, close tab |
| `/rewind [turn]` | Rewind menu for latest or specified closed turn (§2.9) |
| `/fork` | Fork latest closed turn into new tab (refused during a turn) |
| `/btw [question]` | Transient read-only tab seeded from current session (never persisted) |
| `/acp [preset]` | Open ACP tab (`agy`, `claude`, `codex`; default `agy`) |
| `/reload` | Reload settings, theme, definitions, policy, hooks, prompt (§2.18) |
| `/update` | Print update status and install hint |
| `/clear` | Clear transcript view only (log untouched) |
| `/reset` | Start fresh conversation (prior turns stay in log, unsent; keeps system prompt) |
| `/cancel` | Cancel running turn |
| `/quit`, `/q` | Exit |

### 2.6 Mentions popup and chips

- `@` opens one popup (12 rows, scrolling): agents and skills interleaved, then files. Query groups agents before skills. Fixed-width kind column (`agent` teal, `skill` amber, `file` normal) with bare id, source, and description.
- Up/Down or `ctrl+p`/`ctrl+n` move; `Tab` accepts; `Enter` accepts without submitting; `Esc` dismisses.
- Inserts `@agent/<id> `, `@skill/<id> `, or `@path ` (built-ins also accept `@goal ` and `@orchestrate `). Exact agent/skill ids keep popup open; exact file paths dismiss it.
- Known mentions render as bold chips (teal agent, blue skill) over raw buffer text; unknown/partial tokens render as typed.
- On submit: skills apply before agent, repeats apply once, known mentions are stripped from model prompt and log (kept as chips in the directly submitted user message; replay shows stripped text). Mention-only prompts apply definitions without starting a turn.

### 2.7 Approval overlay

| Key | Decision |
| --- | --- |
| `y` / `Enter` | Approve once (no grant) |
| `t` | Approve for this turn (cleared at turn end) |
| `a` | Approve for the session |
| `n` | Deny (structured refusal) |
| `r` | Deny with reason (inline prompt; `Enter` sends) |
| `c` / `Esc` | Cancel request and turn |

Both `c` and `Esc` cancel here (unlike the browser where `Esc` dismisses). External-agent (ACP) permissions reuse this overlay with an advisory label ([acp.md](acp.md)).

### 2.8 Question overlay

- `question-ask` overlay shows header, wrapped question, mode (`Select one` radio or `Select all that apply` checkbox), and trailing multiline `Other (type your own)` row.
- Up/Down move focus (leaving `Other` at first/last line); Space toggles/selects; typing on `Other` adds free text (clears option selection in single-select); `Tab`/`backtab` move between questions; `Enter` advances/submits (or enters `Other` when empty); `Esc` leaves text edit, then cancels.
- Questions queue per tab (no grants/mode change). Transcript keeps one `? header` block (`✓ selected`, `(waiting for answer)`, or `(cancelled)`); `question-ask` tool row is hidden. Headless runs auto-cancel.

### 2.9 Rewind and user-message menu

- `/rewind [turn]` (refused while running or with no closed turn): **Rewind code + conversation** (default; restores turn snapshots, shadows log, puts message back in composer in `INS`) or **Rewind code only**.
- Clicking a user message opens `UserMessageActions`: **Rewind** (`w`), **Copy** (`c`), **Fork** (`f`, puts message in new tab composer unsent).
- Limits: shell-only edits, external edits, gitignored files, symlinks, and files >2 MiB are not restored. No `Summarize from here`. See [harness-spec.md](harness-spec.md) §2.7.

### 2.10 Session replay

`--continue`, `--resume <ID>`, and `--fork <ID>` (without `--prompt`) replay via `meerai_session::replay::replay_from_events`: user/steering messages, assistant text/reasoning, tool calls/results, questions/answers, and compaction markers. Unmatched tool calls show as cancelled; system/runtime events are skipped; usage seeds from last `UsageUpdated`. Startup pruning spares the replayed session.

### 2.11 Tabs and session picker

- Tabs show `×` close and `[ + ]` new button. Color encodes state (red approval, amber running, text unread/finished, muted idle, accent active). Closing a tab stops its worker; session stays on disk.
- `meerai-tui/src/tabs.rs` persists session ids and reusable empty session per workspace in SQLite `ui_tabs` (disabled in tests). Plain start opens one empty tab active and restores saved tabs in background; `/new` and `[ + ]` reuse an open empty tab.
- Session picker (`/sessions`, `ctrl+s`): double `ctrl+d` deletes a session (open tab closes; last tab spawns a replacement first).

### 2.12 Diff review and search

- **Diff modal** (`ctrl+e`, `/diff`, sidebar click): side-by-side `git2` diff with `meerai-syntax`. `←`/`→` (`[`/`]`) cycle files; `f` toggles file list; `s` stages, `u` unstages (refreshes keeping path).
- **Search** (`ctrl+f` files, `ctrl+shift+f` content): `WorkspaceQuery` (gitignore-aware walker + in-process grep) with preview pane. No transcript search.
- **Inline edit diffs:** unified 3-context-line diff with `+N -N` counts and line-split tree-sitter highlighting.

### 2.13 Command palette

`ctrl+p`/`ctrl+shift+p` groups rows by `CommandGroup` with right-aligned `ctrl+<key>` shortcuts (`ctrl+t` unbound). Filters as you type; `Enter` runs via the slash-command handler (plus dedicated actions for tabs, copy, mode-cycle, File Changes toggle, and "Check for updates").

### 2.14 User shell (`!`)

`!<cmd>` queues `PendingSessionAction::RunUserShell` through `CodeTools::invoke("code-shell", ...)` (workspace guards, `ExecutionWorld`, env scrub, `strict_env`, `require_for_shell` apply; `plan` mode refuses). Concurrent runs each get a Terminal dialog (`j`/`k` scroll, `Esc` backgrounds to statusline counter, `q` closes). Default timeout 120 s. TUI never spawns shell/tool processes directly.

### 2.15 Statusline, runs, MCP, model picker, and `/hf`

- **Statusline:** one row with workspace path, git branch, optional sandbox warning, `ACP:<preset>` badge, clickable `N agents` / `N shells` counters (non-zero only), `mcp <connected>/<total>` (`<n> failed` or `<n> needs trust`), throughput, and braille spinner with live phase / elapsed / total turn time.
- **Runs & Agent detail:** clicking `N agents` or `N shells` opens `Runs`. Agent detail is a full-pane overlay over the transcript rendering child history (live refresh, `Esc` returns to chat; clicking a transcript subagent row opens it too). Shell detail follows `Esc` detail → list → closed. Optional `name` displays as `<name> (<preset>)`.
- **MCP modal (`McpServers`):** sorts failed → untrusted → connected → pending. `↑↓` moves, `t` runs `/mcp trust`, `r` runs `/mcp reload`, `Esc` closes. Actions target the active session's project. Sidebar shows compact `MCP (n)` (≤2 rows + `+N more`). Filled from host snapshot at launch.
- **Model picker (`/model`, `ctrl+o`):** case-insensitive substring filter (prefix first). `↑`/`↓` move, `Tab` completes, `Enter` applies (typed unknown id allowed), `ctrl+d` forgets model (`forget_provider_model`). Stored per session.
  - For `llama-cpp` and custom OpenAI-compatible providers: background probes `/v1/models` and `/props`, shows badges (context, `vision`, `tools`, `effort`, `loaded`/`loading`/`unloaded`), preserves probed `n_ctx` when `Max context` is blank; `ctrl+r` re-probes. No `recent_models` tracking.
  - On `llama-cpp`: reads `<config_dir>/llama-cpp/models.ini` presets (`[*]` defaults); `ctrl+s` starts/stops managed `llama-server` (confirms stop), `ctrl+l` opens logs + cache dir (`o` open, `c` set/clear `LLAMA_CACHE`, `x` confirm cache cleanup preserving `local-models/`), `ctrl+a` upserts preset, `ctrl+d` removes preset (confirmed).
- **`/hf` (`ctrl+f` from `/connect` or `/model`):** standalone Hugging Face modal (`Library` and `Download` tabs) with background auto-polling downloads and statusline progress. Local HF models can feed `llama-cpp` presets, Ollama (`[hf]` tag), and custom providers.

### 2.16 Notifications, exit summary, update check, and `/reload`

- **Notifications:** OSC 2 title (`M | <title> [· working | · approval needed] ●`), OSC 6 iTerm2 tab color (green/amber/red), bell + OSC 9 on approval. `MEERAI_NO_NOTIFY=1` disables.
- **Exit summary:** prints gradient M logo (`meerai_tui::logo`), `Session <title>`, and `Continue meerai --resume <id>`. Silent in headless runs.
- **Update check** (`meerai-tui/src/update.rs`, default `update` feature): GitHub latest tag check on startup (3 s timeout; `MEERAI_NO_UPDATE_CHECK=1` disables). Never auto-installs.
- **`/reload`:** re-reads settings, theme, definitions, policy, context budgets, hooks, and prompt; preserves sessions/tabs and sends `Reload` + `SetHooks`. Does not reload provider catalog, API keys, approval mode, or update check.

### 2.17 ChatGPT plan sign-in, ACP, and custom provider form

- **ChatGPT sign-in (`/connect` → OpenAI):** **Auth method** dialog (`Continue with ChatGPT` / `Use an API key`) when unconfigured; **Connection** dialog (`Continue to model select`, `Update credential`, `Remove saved credential`) when configured. 66-col wait dialog shows authorize URL + paste field for remote hosts (`Enter` submits pasted URL or retries on failure, `ctrl+y` copies URL, `Esc` cancels and closes loopback listener).
- **ACP (`/acp [preset]`):** opens `agy`, `claude`, or `codex` tab (default `agy`) with `ACP:<preset>` badge and `external agent · policy not applied` header warning ([acp.md](acp.md)).
- **Custom provider form (`/connect custom`, `/provider custom`):** 8 ordered fields: provider name, base URL, adapter, API key, model, max context (whole tokens or `K`/`M` suffix; blank = default; `0` rejected; saved in `SavedProviderSettings.models`), effort, and temperature. `←`/`→` cycles adapter/effort.

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| Select mode (`v` / `x`) | Keyboard range/block selection, `y` yank, `q` quote to composer | Input-mode design |
| Space leader | Key-hint popup (`f`, `/`, `b`, `m`, `p`, `d`, `g`, `c`, `n`) | Discoverability review |
| `:` command mode | `:model`, `:provider`, `:mode`, `:compact`, `:session`, `:export`, `:theme`, `:q` | Overlaps slash commands |
| Transcript search | In-conversation search with `n`/`N` | Search seam |
| `Summarize from here` | Rewind-menu option compacting from a turn | Compaction UX |
| Inline viewport | Render inside terminal scrollback instead of alt screen | Rendering architecture |
| Statusline step counters | Per-turn step index alongside usage | Statusline design |

## 4. Reference: architecture and dialog widths

Dependencies: `ratatui`, `crossterm`, `tokio`, `meerai-agents`, `meerai-session`, `meerai-policy`, `meerai-common`, `meerai-syntax`, `grep-*`, `ignore`, `git2`, `comrak`, `similar`, `anyhow`, `serde_json`, `futures`, `regex`, optional `reqwest` (`update` feature). No `meerai-tools` or `meerai-providers` dependency.

- Modules: `src/ui/` (`transcript`, `sidebar`, `composer`, `modals`, `statusline`, `selection`), `src/app/`, `TerminalGuard` (restores raw mode/alt screen on drop + panic hook), custom `completion.rs`, plain `String` buffer, `WorkspaceQuery` (`LocalWorkspace`: depth 16, 10k files).

```text
  crossterm EventStream (keys, paste, resize, mouse) ──┐
                                                       ├──▶ tokio::select! ──▶ AppState ──▶ ratatui::draw()
  mpsc::Receiver<AgentEvent> (items, deltas, usage) ───┘         │
                                                                 ▼
                                                       mpsc::Sender<AgentCommand>
```

Dialog width caps (`meerai-tui/src/ui/modals.rs`):

| Dialog | Width | Dialog | Width |
| --- | --- | --- | --- |
| Approval / Question | ≤ 76 | Model / Serve / Queued edit | 64 |
| Provider / Sampling / Runs | ≤ 68 | Command palette | ≤ 62 |
| Auth method / ChatGPT / API key | 66 | Rewind menu | ≤ 60 |
| Session list / Vault reset | ≤ 72 | Message menu | 44 |
| Context | ≤ 78 | Run detail (shell) | 84% |
| Routing | ≤ 80 | Search | 90% |
| Packs | ≤ 84 | Diff | 92% |
| Memory | ≤ 86 | Terminal (`!`) | 80% |
| Subagent spawn | ≤ 70 | Agent conversation | Chat transcript area |

Dismissible dialogs share one frame (title band, close control, key-hint footer). Approval and Question are non-dismissible. Titles use sentence case and append `(/command)` when slash-opened.

## 5. Invariants

- **Crate boundaries:** no `meerai-tools` or `meerai-providers` deps; use `WorkspaceQuery`, `meerai-common`, and `meerai-syntax`.
- **Transcript cache:** `TranscriptRenderCache`/`TranscriptRenderKey` (`app/mod.rs`) rebuilds only on fingerprint change; bump `SessionTab::transcript_version` on every mutation. Hover paints as an overlay. Markdown, diffs, and syntax tokens are memoized per entry.
- **Turn digests:** `build_transcript_lines` emits one collapsed-by-default digest per contiguous activity run (thoughts, tools, subagents) before the next visible message or at transcript end. Categories: commands (`code-shell`, `sac-run_script`), reads (`code-read_file`), edits (`code-write_file`, `code-edit_file`), agents (`subagent-run`, `acp-run`), other tools, and thoughts. Active uses gerunds; finished uses noun counts. Mouse-click toggles `+`/`-`. Keep tool mapping in `ui/transcript.rs`.
- **Tool rows:** verbs from `activity_verbs`. Expandable while running (collapsed non-edit shows last 8 lines; expanded caps at 200). Finished rows fade; failures keep `error` badge. Thought blocks are click-only.
- **Subagent view:** rows with `child_session_id` open the full-pane overlay (refreshes ~1 s while running; reads via `SessionOpener::read_session_events`; never expands inline).
- **Markdown:** shared `comrak` extensions (tables, task lists, footnotes, description lists, GitHub alerts, math, front matter, multiline blockquotes, super/subscript). Single newline renders as line break; tables fit width by display width; selection maps display columns to chars; fenced code uses `surface_high`, inline uses warning color.
- **Mouse discipline:** open modals block mouse input except scroll; toggles fire on mouse-up only (`pending_toggle` cleared on drag); composer clicks cannot start transcript selection.
- **Process discipline:** TUI never spawns shell/tool processes; `!` uses `SessionOpener::run_user_shell` (only clipboard helpers spawn natively).
- **Queue discipline:** never send a second `SubmitPrompt` while a turn runs; `flush_queued` runs on `TurnCompleted`/`Error`.
