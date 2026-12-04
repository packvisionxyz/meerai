# Browser UI React pilot and migration plan

This plan tests whether React makes the local browser companion easier to develop without losing behavior that developers rely on to supervise agent work.

| | |
| --- | --- |
| **Status** | Planned; baseline reviewed against the tree on 2026-12-04. No implementation or migration approved. |
| **Audience** | Browser UI contributors, maintainers, release reviewers |
| **Scope** | Read-only Agent transcript pilot; conditional migration of `meerai-web-client` |
| **Related** | [Browser UI](browser-ui.md) · [TUI design](tui-design.md) · [Repository rules](../AGENTS.md) · [shadcn AI Elements](https://ui.shadcn.com/docs/ai-elements) |

## 1. Overview

Start with one read-only Agent transcript. Use React, TypeScript, Vite, and selected shadcn patterns. Compare it with the same view in Leptos before choosing a production framework. The evaluation is complete when the verification matrix and comparison results support a recorded go, revise, or stop decision.

## 2. Implemented

- **Browser client:** Leptos CSR runs in Wasm. Agent and Hub share transcript rendering; Hub also loads older history and renders pending requests in the thread. See [`meerai-web-client/Cargo.toml`](../meerai-web-client/Cargo.toml) and [`views/hub/chat.rs`](../meerai-web-client/src/views/hub/chat.rs#L289).
- **Transport:** The Agent client loads `/api/snapshot`, opens `/api/events` after the snapshot cursor, and batches streaming deltas before applying later events. Rust defines the wire types. See [`transport/wasm.rs`](../meerai-web-client/src/transport/wasm.rs#L1244) and [`meerai-web-protocol`](../meerai-web-protocol/src/lib.rs).
- **Delivery:** The embed step checks for `index.html`, `app.js`, and `app_bg.wasm`. The release workflow builds the browser bundle before building the web-enabled binary. See [`meerai-web/build.rs`](../meerai-web/build.rs#L52) and [`release.yml`](../.github/workflows/release.yml#L182).

## 3. Planned

### 3.1 Decisions and scope

| Decision | Proposed choice | Why not the alternative? |
| --- | --- | --- |
| Q1 — What to build | An opt-in, local development preview of one Agent session: stored messages, live assistant Markdown, one expandable tool-output row, and scroll follow. | Rewriting the whole workbench would mix the framework decision with a large parity effort. |
| Q2 — What stack to try | React + TypeScript + Vite. Copy only the shadcn message, scroller, and tool patterns needed for the trial. Map their styles to the existing `--m-*` theme tokens. | Next.js and the AI SDK would add server or transport abstractions the pilot does not need. A CSS-only Leptos refresh remains the fallback if the benefit is mostly visual. |
| Q3 — Where to draw the boundary | Keep Rust as the source of truth for the wire contract and runtime. Use a small TypeScript adapter with fixtures serialized from Rust DTOs. Use synthetic data by default and validate once against an authenticated loopback `meerai web` instance with a disposable session. | A second backend or separate event format would test a different system and hide integration costs. |
| Q4 — What stays out | No production route or default change in the pilot. No composer, approval actions, Hub rewrite, external services, or new API endpoints. | A read-only trial can be removed without affecting the shipped UI or user data. |

### 3.2 Phases and exit gates

| Phase | Work | Exit gate |
| --- | --- | --- |
| 0 — Baseline | Capture synthetic snapshot and SSE fixtures. Agree on the tasks, timings, and budget below before implementation. Record how Leptos handles the same fixtures, including scroll and reconnect. | A maintainer can repeat the baseline and the test inputs are checked in without real session data. |
| 1 — Pilot | Build the read-only preview. Keep transport and transcript projection separate from React views. Test the replay path with fixtures and the live path on loopback without disabling auth or changing the server API. | All required pilot checks pass; Agent and Hub continue to use the existing production UI. |
| 2 — Decision | Compare both implementations. Document the results, remaining feature gaps, and estimated cost of porting the composer, controls, and Hub. | A maintainer records go, revise, or stop using §4. A go approves the next slice, not a cutover. |
| 3 — Conditional migration | Port Agent workflows first, then shared shell and Hub. Keep the Leptos build available. Update the explicit Leptos rule in `AGENTS.md` before any Hub view moves. Update the implementation docs when behavior or build rules change. | The release gates in §4.3 pass before replacing either production view. Keep a tested way back to the Leptos bundle through the first React release. |

## 4. Verification and decision

### 4.1 Required pilot checks

Run deterministic fixtures in automated tests. Run the browser checks on Chromium, Firefox, and Safari (real Safari for the final compatibility check). Use a disposable, authenticated loopback instance for the live smoke test. Start any demonstration turn from Leptos or the TUI, not the preview.

| Check | Pass condition |
| --- | --- |
| Snapshot and live handoff | Stored turns appear once and in order. Deltas received after the snapshot attach to the correct session and item. The completed entry replaces the live row without duplicate text. An event for another session does not appear in the selected transcript. |
| Reconnect and resync | Disconnect during a streamed reply. A valid cursor resumes without lost or duplicated text. A stale cursor triggers a new snapshot and replaces stale state. Only one stream remains open after reconnect; leaving the preview closes it. |
| Failure states | An empty session shows an empty state. A failed snapshot or offline stream shows a disconnected or retry state, not a false empty history. A malformed event does not crash the preview or erase prior messages. |
| Markdown and tool output | Check headings, lists, tables, links, code fences, and long or partial output. Raw HTML stays inert, unsafe link schemes are not followed, and remote Markdown images do not auto-load. The tool row expands by click or keyboard and retains its state during streaming. Record Markdown features not in the pilot; they are not waived for release. |
| Scroll and accessibility | Follow the stream when near the bottom, as in Leptos. Do not jump while the user reads older content. The Latest control returns to follow mode. Verify keyboard focus, a screen-reader smoke test, text selection, browser find, and narrow-width layout. |
| Read-only and local | The preview sends no mutation requests and cannot submit or approve work. An unauthenticated request still fails. The preview loads no external scripts, fonts, or telemetry, and logs no transcript contents or credentials. |
| Streaming cost | Replay the same long session and burst of deltas in both clients, on the same browser and machine. Record time to first visible message and time to render a batch of deltas. Verify there is no visible freeze or scroll jump. Set acceptable timing limits from the baseline before building. |

### 4.2 Go, revise, or stop

Time two equivalent changes in both implementations: add a transcript row type, and change the behavior of an existing tool row. Measure elapsed time to working code and passing tests, and save the diffs. Also record warm edit-to-preview time, new dependencies, and preview setup steps. Use the same inputs and reviewer criteria; record who ran the comparison and any prior familiarity with either stack.

- **Go:** All required checks pass. The React time across the two tasks is at least 20% lower, the agreed performance limits hold, and the maintainer accepts the cost of owning a frontend toolchain and keeping Rust/TypeScript contracts aligned. The 20% threshold is proposed; confirm it before the pilot.
- **Revise:** The signal is promising but a metric or required check is inconclusive. Name the unresolved issue and repeat the smallest check that can settle it.
- **Stop:** The gain is mostly visual or too small, or the pilot cannot meet the required behavior without unacceptable complexity. Keep Leptos and reuse the visual patterns in CSS if useful.

### 4.3 Release gates if the pilot succeeds

- **Agent parity:** Verify composer IME and shortcuts, mentions and slash commands, queue/steer/stop, scoped approvals and questions, session resume/fork/rewind, workspace review, settings, and Markdown parity. Use the [browser parity checklist](browser-ui.md#29-implemented-browser-parity) as the source of scope.
- **Hub parity:** Before replacing `/hub`, verify history pagination, thread switching, persisted queue behavior, in-thread and workspace requests, worker and workspace controls, settings, and Agent/Hub profile isolation. Confirm that switching modes does not interrupt active runs.
- **Contracts and security:** Run Rust protocol/server tests, frontend type checks and fixture tests, and browser end-to-end tests against an embedded build. Keep loopback binding, auth, same-origin mutation checks, and CSP intact. Do not add client-side authority for policy decisions. While Leptos remains supported, check it for `wasm32-unknown-unknown`; a native check does not compile its views.
- **Packaging and rollback:** Pin Node and lock dependencies for CI builds. Verify that the Rust binary embeds and serves the production assets for `/` and `/hub`, including direct navigation, reload, and asset content types. Smoke-test release artifacts without Node or a frontend dev server. Restore the Leptos bundle in a rollback drill using the same disposable data; no database conversion should be needed.

## 5. Impact and open questions

The pilot would change only local browser development. It would add no role, entitlement, billable object, locale, telemetry, or data migration. It would preserve local-first operation and leave CLI, TUI, workers, and providers unchanged. The preview would show a connection failure when the host is unavailable. Evidence would come from local fixtures, test artifacts, and timings, not user data or production logs.

| Open question | Owner and resolution |
| --- | --- |
| What performance limits and development time budget should apply? | The pilot maintainer records the Leptos baseline and agrees on limits with the reviewer before implementation. |
| Can the preview run against the existing host without weakening auth or origin checks? | The web maintainer validates the local preview setup before the live smoke test. If it needs a weaker boundary, do not use it. |
| Should a later React client generate TypeScript DTOs from Rust or keep a narrow hand-written adapter? | The protocol maintainer compares drift risk and generator cost after the pilot. Rust-serialized fixtures remain required either way. |
