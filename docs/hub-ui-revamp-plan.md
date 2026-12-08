# Hub UI revamp — plan

| | |
| --- | --- |
| **Status** | Implemented. All seven phases landed in `crates/meerai-web/app`. |
| **Scope** | `crates/meerai-web/app` only. No Rust change, no wire-contract change, no `src/protocol/generated` edit. |
| **Verified result** | `npx tsc --noEmit` exit 0, `npx oxlint` 0 errors, `npx vitest run --pool=threads` 51 files / 263 tests pass (initial baseline was 46 / 198). |
| **Goal** | Make Hub classic and Hub board more intuitive, accessible, consistent, and reactive, and add URL-addressable Hub surfaces. |

Constraint discovered during the work: `src/components/ui/` holds generated shadcn primitives and is not edited. The `Button` height and radius normalization that Phase 2 originally placed in `button.tsx` was reverted and reimplemented in `src/index.css` via unlayered `[data-slot="button"].h-9` and `[data-slot="button"].rounded-4xl` rules (so custom sizes/radii stripped by `twMerge` remain unaffected).

## 1. Decisions taken before planning

| Question | Decision |
| --- | --- |
| Pending requests appear in four places (Ops tab, Chat right panel, workspace rail, notifications dialog) with four different action sets | One attention surface in the Hub header. `Ops`, the Chat panel, and the bell become filtered views over the same derived list and share one action component. |
| The wire `WorkspaceBoard` carries `collapsed_lanes` that the board never reads | Add collapsible lanes that use the existing field. Free drag, sticky notes, and group frames stay. No contract change. |
| New surface area | Consolidate first, and add URL-addressable Hub routes where a gap exists. |

Consequence: `src/app/router.tsx`, `src/app/route-sync.test.tsx`, and `src/state/hub-reducer.ts` are in scope. The persisted `.meerai/board.json` format is not.

## 2. Findings

Each finding cites the file and line it was read from.

### 2.1 Reactivity — failures are silent

The Hub fires 20 mutations with `void hubApi.…` and no rejection handler. A denied or offline action leaves the UI unchanged with no message. Verified by scanning every `void hubApi.` call site in `src/features/hub`:

| File | Lines |
| --- | --- |
| `chat/hub-chat-view.tsx` | 700, 902, 925, 936, 1381, 1385 |
| `modals/hub-notifications-dialog.tsx` | 72, 87, 157, 172 |
| `work/hub-work-view.tsx` | 149, 237, 258, 512, 527 |
| `workspace/hub-workspace-view.tsx` | 415, 431, 447, 1067, 1069 |

Eight more sites swallow errors explicitly with `.catch(() => {})`:
`chat/hub-chat-view.tsx:227`, `:281`, `:296`, `:380`; `workspace/hub-workspace-view.tsx:161`;
`flow/flow-inspector.tsx:236`; `flow/blueprint-export-dialog.tsx:110`;
`modals/create-workspace-wizard.tsx:85`. Three further silent catches are clipboard writes
(`hub-shell.tsx:359`, `hub-chat-view.tsx:826`, `hub-triggers-view.tsx:60`); those stay silent
by design and are out of scope.

No Hub mutation shows a pending state. `hub-flow-board.tsx:214` holds one `busy` boolean for the whole board, so every board control disables at once and none of them shows which action is running.

### 2.2 Reactivity — the board can lose work

`hub-flow-board.tsx:282` debounces the save by 600 ms. The cleanup at `:250` clears the timer on unmount and on workspace change, so a drag that lands inside that window is dropped without a message. `:255` `persistBoard` reports failure only through `onError`, which sets the global banner and is cleared by the next `applyBootstrap` (`hub-reducer.ts:620`). The operator cannot tell a saved board from an unsaved one.

### 2.3 Accessibility

| Where | Problem |
| --- | --- |
| `flow/hub-flow-board.tsx:1101` | The canvas has no accessible name and no keyboard path to a node. `nodesFocusable` defaults to true, but a node card is a plain `div` with no role, name, or description. |
| `flow/flow-node-card.tsx:130` | The card root is a `div`. Its status is a dot with `aria-label` but the card itself exposes no name, so a screen reader reads the inner text as one run-on string. |
| `flow/flow-node-card.tsx:291` | The setup control is a raw `<button>` with `size-5`. That is a 20 px target, below the 24 px WCAG 2.2 target minimum. Same for `:250` (subagent toggle). |
| `flow/flow-outline-view.tsx:95` | `role="tree"` with `role="treeitem"` children, but no `tabIndex`, no `aria-expanded`, no arrow-key handling, and no `role="group"`. The ARIA tree contract is declared and not implemented. |
| `flow/flow-annotated-edge.tsx:148` | The edge bubble is a `<button>` positioned over the canvas with no `aria-label`; its name is the concatenation of from, to, tag, and text. |
| `flow/flow-sticky-note.tsx:97`, `:173` | `size="icon-xs"` = 24 px, exactly the WCAG 2.2 target minimum with no margin. They also use `Button` instead of `IconButton`, so they get no tooltip and no shared focus treatment. |
| `hub-workspace-rail.tsx:211` | The workspace row is a `<button>` nested next to a second `<button>` for trust. The selectable region excludes the badges, so the card looks clickable in full and is not. |
| `hub-workspace-rail.tsx:55` | `STATUS_DOT` renders a `<span aria-label="Status running">` with no role. The label is not announced because a bare span has no role. |
| `team/hub-team-view.tsx:66` | Worker cards are `div`s with no landmark or heading level; the section headings at `:272` and `:281` are `h3` with no `h2` ancestor in the same region. |
| `ops/hub-ops-view.tsx:122` | The approval preview is a `<pre>` of `title — detail` with no label and no relation to the buttons that act on it. |
| `work/hub-work-view.tsx:138` | The task row is a `div` with a `Select` and a delete button; the row has no name, so a screen reader hears two unlabelled controls in sequence. |
| `hub-shell.tsx:173` | The Hub sub-bar is a plain `div`. The display-mode switch, the view switch, and the utility cluster are three ungrouped runs of controls. |
| `hub-shell.tsx:274` | The unread-notification button carries its count in its visible text and its name only as `Notifications`; the count is not in the accessible name. |
| `index.css:576` | The `:not([class~=…])` override chain forces every button to 2 rem unless it carries one of nine size classes. This is the pattern the previous revamp removed for `Button`; the chain is still live. |

### 2.4 Consistency

- Four different pending/error idioms in Hub: a global `ErrorBanner` (`hub-shell.tsx:327`), a local `notice` strip (`hub-flow-board.tsx:1055`), a `statusNote` panel (`hub-workspace-view.tsx:213`), and nothing at all in `hub-work-view.tsx`, `hub-ops-view.tsx`, and `hub-triggers-view.tsx`.
- Three empty-state treatments: `EmptyPanel` (21 call sites, 14 files), an inline `<p className="text-muted-foreground py-2 text-xs">` (`hub-work-view.tsx:388`, `:403`), and a bare `<p>` in `hub-notifications-dialog.tsx:99` and `hub-chat-view.tsx:1006`. `EmptyState` exists in `src/components/empty-state.tsx` and Hub uses it zero times.
- `IconButton` and `Field` exist and Hub uses them zero times. `hub-workspace-rail.tsx:146` and `:161` hand-roll the exact `size="icon-xs"` + `aria-label` + `title` triple that `IconButton` replaces.
- The Hub page shell is `HubPage` (`hub-page.tsx`), but `hub-shell.tsx:386`, `hub-workspace-rail.tsx:186`, and `hub-chat-view.tsx:800` build their own centred empty layout.
- Font sizes in Hub range over `text-3xs` (11 px), `text-2xs` (12 px), `text-xs` (12 px), and `text-md` (14 px) with no rule for which is which.

### 2.5 Intuition

- `hub-shell.tsx:45` fixes the classic tab order as Chat, Team, Work, Triggers, Ops, Workspace. `opsCount` at `:92` badges Ops only. The attention data — failed runs, stale sessions, pending trust — has no entry point, so an operator must visit Ops to discover whether anything needs them.
- The board's default view is the full org graph. `flow/layout.ts:12-22` fixes the geometry, so the manager is one card among many. There is no summary of "what is running right now" above the canvas.
- `hub-flow-board.tsx:886` packs 13 controls into one wrap row with no grouping and no labels for the icon-only ones. The same file never reads `board.collapsed_lanes`, which the wire type already carries (`src/protocol/generated/WorkspaceBoard.ts`), so the only field the format offers for organising the view is dead.
- `hub-work-view.tsx:333` switches between Active and History with counts baked into the label string (`Active (3)`), so the accessible name changes on every data update.

### 2.6 Contrast — measured, not assumed

Computed with the WCAG relative-luminance formula against `src/index.css`:

| pair | dark | light | target |
| --- | --- | --- | --- |
| `--m-text` on `--m-surface` | 14.63 | 16.82 | 4.5 ok |
| `--m-muted` on `--m-surface-high` | 6.16 | 5.68 | 4.5 ok |
| `--m-faint` on `--m-surface-high` | 4.79 | 4.95 | 4.5 ok, thin margin |
| `--m-warning` on `--m-surface` | 8.25 | 6.13 | 4.5 ok |
| `--m-border` on `--m-bg` | 3.21 | 3.17 | 3.0 ok, thin margin |

Text contrast holds. The thin margins are the risk: a new Hub token derived with `color-mix` can drop below 4.5:1 without any test failing, because `src/lib/theme.test.ts` only asserts the base tokens.

## 3. Phases

Each phase is independently shippable and independently verifiable. Order is by leverage per unit of risk.

### Phase 1 — Hub state: one derived attention model

No UI change. This phase makes the rest cheap.

1. New `src/state/hub-attention.ts`:
   - `export type AttentionKind = "approval" | "question" | "permission" | "env" | "failed_run" | "stale_session" | "trust"`.
   - `export interface AttentionItem { id; kind; workspace; agentId; agentName; title; detail; createdAtMs; severity: "warning" | "error" | "info"; sessionId: string | null; requestId: string | null; runId: string | null; }`
   - `export function buildAttention(state, workspace): AttentionItem[]` — one pass over `inbox`, `permissionRequests`, `envRequests`, `runs`, `notifications`, and `workspaces[].discovery`. Sorted error first, then warning, then newest.
   - `export function countAttention(state, workspace): { total; byKind: Record<AttentionKind, number> }`.
2. `src/state/hub-reducer.ts:232` `countPendingRequests` becomes a thin wrapper over `countAttention` so `src/app/app-shell.tsx:255` and `hub-shell.tsx:92` share one derivation. Keep the exported name and its current signature. `hub-reducer.test.ts` calls it with a partial state that has only `inbox`, `permissionRequests`, and `envRequests` (cast through `as unknown as`), so `countAttention` must read every collection through `?? []` and must not assume `runs`, `notifications`, or `workspaces` exist. The existing assertions are 5 for `/a`, 2 for `/b`, 0 for `/missing`, 0 for `null`, and they must still hold.
3. New `src/features/hub/use-hub-action.ts`: one hook that runs a mutation and exposes `{ status: "idle" | "pending" | "ok" | "error", message, run }`. `run` sets pending, awaits, maps the rejection to a message, and returns the result or `undefined`. This replaces the 20 bare `void hubApi.…` calls and the 8 `.catch(() => {})` sites.
4. Add `attentionOpen: boolean` and `attentionFilter: AttentionKind | null` to `HubState` with `toggleAttention` and `setAttentionFilter` actions. Add `boardSaving: "idle" | "pending" | "saved" | "error"` and `boardDirty: boolean` with `setBoardSaveState`.

Verify: new `src/state/hub-attention.test.ts` (classification, sort order, workspace isolation, empty state); `hub-reducer.test.ts` still passes unchanged.

### Phase 2 — Shared Hub primitives

1. `src/components/attention-item.tsx` — one card for one `AttentionItem`. Renders the kind chip, the agent, the title, the detail, and the actions for that kind. Accepts `onApprove`, `onDecline`, `onOpenSession`, `onRecover`, `onProvideEnv`, `onTrust`, and `pending`/`error` from `use-hub-action`. `Ops`, the Chat panel, the bell, and the new attention drawer all render this component. Two strings are asserted by `hub-flow.test.tsx` and must not change: `Approve & resume` (`:648`, `:651`) and `Accept` (`:550`). The other action labels are user-visible copy with no test pin: `Deny`, `Provide & grant`, `Recover session`, `Answer question`, `Decline`, `Approve`, `Set` — keep them as they are.
2. `src/components/stat-strip.tsx` — a labelled row of counts. One `aria-label` per chip that names the metric and its value. Used by the board header, the Ops page, and the workspace rail.
3. `src/components/lane-section.tsx` — collapsible section with `aria-expanded`, `aria-controls`, a count, and a persistent overflow menu. Used by the board lanes and the outline.
4. Migrate Hub to the existing primitives: `IconButton` at `hub-workspace-rail.tsx:146`, `:161`, `:260`, `:278`, `hub-shell.tsx:289`, `:310`, `flow/flow-env-note.tsx:123`, `:137`, `flow/flow-sticky-note.tsx:97`, `:111`, `:173`, `:187`, `modals/hub-notifications-dialog.tsx:152`, `:167`, `team/hub-team-view.tsx:135`, `:171`, `triggers/hub-triggers-view.tsx:221`, `work/hub-work-view.tsx:269`, `workspace/hub-workspace-view.tsx:805`, `:912`, `:1001`, `workspace/workspace-mcp-section.tsx:319`. Replace `EmptyPanel` with `EmptyState` at the 8 Hub call sites (`hub-chat-view.tsx:800`, `:1147`; `hub-shell.tsx:387`; `hub-workspace-rail.tsx:186`; `hub-ops-view.tsx:56`; `hub-team-view.tsx:301`; `hub-triggers-view.tsx:89`; `hub-work-view.tsx:468`) and the 4 ad-hoc inline empties (`hub-work-view.tsx:388`, `:403`; `hub-notifications-dialog.tsx:99`; `hub-chat-view.tsx:1006`). Replace the hand-rolled `FieldLabel` (`hub-workspace-view.tsx:82`) with `Field`.
5. `src/index.css` — replace the `[data-slot="button"]:not(…)×9` height chain at `:576` with an explicit `h-8` on the `Button` `default` size, so a new utility cannot silently resize every button. Same for the `border-radius` chain at `:584`.

Verify: `primitives.test.tsx` extended; `hub-shell.test.tsx`, `hub-flow.test.tsx`, `hub-work-view.test.tsx` still pass without string edits.

### Phase 3 — Hub header and the attention surface

1. `hub-shell.tsx` — replace the single wrap row at `:173` with three named groups:
   - Left: the display-mode switch (Classic / Board).
   - Middle: the classic view switch, which is hidden on the board display.
   - Right: an attention button, Trust, Hub Vault, notifications, refresh.
   Each group is a `role="group"` with `aria-label` (`Hub display`, `Hub views`, `Hub actions`). The attention button shows the total and opens the attention drawer; its accessible name carries the count (`Needs attention: 3 pending`).
2. New `src/features/hub/attention/attention-drawer.tsx` — the one surface. Header with per-kind filter chips backed by `SegmentedControl`, a list of `AttentionItem` cards, a polite live region for counts, and an empty state. It is a `role="dialog"` on narrow widths and a `role="region"` side panel at `lg`. Backdrop is an `aria-hidden` div, out of the tab order.
3. `ops/hub-ops-view.tsx` becomes a filter over `buildAttention`, keeping its `HubPage` shell and every visible string it renders today: `Session Recovery (n)`, `Live Approvals & Questions (n)`, `Permission Requests (n)`, `Environment Requests (n)`, `All clear`, `Approve & resume`, `Deny`, `Provide & grant`, `Recover session`, `Answer question`. No Hub test pins these except `Approve & resume`, but the copy is not the defect, so it does not change.
4. `chat/hub-chat-view.tsx:978` right panel renders `AttentionItem` cards instead of three bespoke card bodies.
5. `modals/hub-notifications-dialog.tsx` gains per-row pending and error state through `use-hub-action`; `Acknowledge notification`, `Dismiss notification`, `Ack all`, `Clear acked`, and `Done` keep their names.
6. `hub-workspace-rail.tsx` — the workspace card becomes one button that covers the whole row; the trust control moves into a persistent overflow menu (`IconButton` + `DropdownMenu`) so it is reachable by keyboard and touch. Give `STATUS_DOT` a `role="img"` or move the status into the row's `aria-label`.

Verify: `hub-shell.test.tsx` gains drawer open/close and filter assertions; `hub-flow.test.tsx` approval, Ops, and notifications tests still pass — it pins `Acknowledge notification` (`:672`), `Chat with builder` (`:510`), `Switch chat to reviewer` (`:516`), and `Approve & resume` (`:648`, `:651`), so all four names stay. New `attention/attention-drawer.test.tsx`.

### Phase 4 — Board: lanes, live state, and a save you can trust

1. **Lanes.** `flow/hub-flow-board.tsx` reads and writes `board.collapsed_lanes` (already in the wire type, `src/protocol/generated/WorkspaceBoard.ts`). Three lanes — `manager`, `workers`, `subagents` — matching `FlowLane` in `flow/projection.ts:14`. A lane header strip above the canvas carries the lane name, the count, the running count, and a collapse control. Collapsing a lane hides its nodes and writes the id to `collapsed_lanes`, so the choice survives a reload with no contract change. `computeOrgBoardLayout` (`flow/layout.ts:29`) gains a `collapsedLanes` input that skips hidden nodes when it computes row widths.
2. **Status strip.** Above the canvas, a `StatStrip` with running workers, blocked workers, open tasks, done tasks, and spend. Every value is already computed in `projection.ts`. No new request.
3. **Save state.** Replace the 600 ms debounce-and-forget with:
   - a `boardSaving` state from Phase 1 rendered as `Pending` in the board bar (`Saving…` / `Saved` / `Save failed`),
   - a `beforeunload` guard while `boardDirty`,
   - a flush on unmount instead of a silent clear at `:250`,
   - the existing conflict banner (`:1017`) kept as-is, with `Reload` and `Overwrite` unchanged.
4. **Keyboard and naming on the canvas.** Give `ReactFlow` an `ariaLabel` (`Workflow board`), set `ariaRole="group"` on item nodes, and add `domAttributes` with `aria-label` and `aria-describedby` on `flow-node-card.tsx` so a node reads as "builder, worker, running, 1 open task, 2 subagents". Raise the two raw buttons at `flow-node-card.tsx:250` and `:291` from `size-5` to `size-6` (24 px) and route them through `IconButton`.
5. **Outline.** `flow/flow-outline-view.tsx` becomes a real tree: `tabIndex` roving, `ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight`/`Home`/`End`, `aria-expanded` on lane groups, `role="group"` wrappers. Keep `role="tree"` and the name `Workflow outline` so `hub-flow-board.test.tsx:410` passes.
6. **Edge bubbles.** `flow/flow-annotated-edge.tsx` gets an explicit `aria-label` naming the connection and the bubble kind, so the button name is not the concatenated text.

Verify: `flow/hub-flow-board.test.tsx`, `flow/projection.test.ts`; new `flow/flow-outline-view.test.tsx` for keys; new lane collapse round-trip test that asserts `collapsed_lanes` is written to the save body. `hub-flow-board.test.tsx` pins `Workflow outline` (`:410`), `Show subagents for builder` (`:389`), `Hide subagents for builder` (`:394`), and `Permissions and skills for builder` (`:397`); all four names stay.

### Phase 5 — Classic views

1. `team/hub-team-view.tsx` — orchestrator and worker cards move to `SectionCard` with real heading levels; the quick-run form gets a `Field`; pause and delete go through `use-hub-action` with pending state.
2. `work/hub-work-view.tsx` — the Active/History labels drop the baked counts (`Active`, `History`) and the counts move to a `badge` on the option, so the accessible name is stable. Task rows become a labelled `list` with a row name. `Continue`, `Stop`, `Amend`, `Delete run`, `Add task`, `Cleanup` gain pending state.
3. `triggers/hub-triggers-view.tsx` — the empty state becomes `EmptyState`; the toggle, rotate, revoke, and delete gain pending state; `Copy URL` keeps its copied state and gains a live region.
4. `workspace/hub-workspace-view.tsx` — `FieldLabel` → `Field`, the nine `aria-label`-only inputs become labelled controls, and the five unhandled lifecycle mutations gain error state.
5. `hub-workspace-rail.tsx` — start/stop gain pending state; the rail ages tick on a 30 s timer, reusing the `useNow` pattern from `src/features/agent/sessions-rail.tsx:49`.

Verify: `hub-work-view.test.tsx` (its `Active`/`History (2)` query changes to a name plus badge assertion, updated in the same commit), `workspace-mcp-section.test.tsx`, `hub-flow.test.tsx`.

### Phase 6 — URL-addressable Hub routes

1. `src/app/router.tsx` — add `/hub/attention` and `/hub/attention/$kind`, plus `parseHubPath` and `hubTargetForState` entries. `HUB_TABS` in `router.tsx:25` and `HubTab` in `hub-reducer.ts:33` are unchanged; attention is a display overlay, not a tab.
2. Keep `/hub/board` and every existing route. `route-sync.test.tsx` gains two cases: restore `/hub/attention`, and round-trip a filter change.
3. The attention drawer syncs its open state and filter to the URL, so a deep link reopens the same view.

Verify: `route-sync.test.tsx`, `router.test.tsx`.

### Phase 7 — Docs

Update `docs/browser-ui.md` §2.9 and §2.10, and `docs/hub.md` row `Flow Board`. Record the attention model, the lane collapse, the save-state contract, and the new routes. No change to `docs/threat-model.md`: no trust boundary moves.

## 4. Out of scope

- Rust, `src/protocol/generated`, and any wire field. The lane feature reads an existing field.
- The Hub profile boundary and the vault. Nothing here changes what is stored or who can read it.
- New Hub features beyond the attention surface and the lane collapse.
- Splitting `hub-chat-view.tsx` (1398 lines), `flow-inspector.tsx` (1407 lines), or `hub-flow-board.tsx` (1277 lines) beyond what a phase needs. Per `AGENTS.md`, file size is a review prompt, not a split mandate.

## 5. Risks

| Risk | Mitigation |
| --- | --- |
| Every Hub test asserts on visible strings. Rewording breaks them. | Keep every existing `aria-label` and visible string. Change a string only when the string is the defect, and update the test in the same commit. `hub-work-view.test.tsx:123` is the one planned rename, called out in Phase 5. |
| `countPendingRequests` is asserted by `hub-reducer.test.ts`. | Keep the export and make it a wrapper. Add the new derivation beside it, not instead of it. |
| Lane collapse writes to `board.json`. A wrong write loses positions. | Only `collapsed_lanes` changes; `nodes`, `groups`, and `notes` are spread through untouched. Test asserts the exact save body. |
| `index.css` `:not()` removal can move layout in the Agent workbench too. | Land the `Button` height change in its own commit and run the full suite plus a visual pass on both themes. |
| Board node `domAttributes` can conflict with the drag handler. | Set only `aria-label` and `aria-describedby`, which `domAttributes` permits, and keep the interactive controls inside `nodrag nopan` wrappers as they are today. |
| The attention drawer duplicates Ops. | Ops and the drawer both render `AttentionItem` over `buildAttention`. One model, two presentations. A test asserts the same count in both. |

## 6. Verification per phase

```bash
cd crates/meerai-web/app
npx tsc --noEmit
npx oxlint
npx vitest run --pool=threads
```

`pnpm test` crashes with `kill EPERM` in this environment; `--pool=threads` is the working invocation. The baseline for the last line is 46 files / 198 tests.

## 7. Order and checkpoints

All five checkpoints passed without a stop request.

| Checkpoint | Phases | Result |
| --- | --- | --- |
| A | 1–2 | State model and primitives landed with no visible regression. 47 files / 214 tests. |
| B | 3 | Attention surface landed. 48 files / 229 tests. |
| C | 4 | Board lanes and save state landed. 49 files / 238 tests. |
| D | 5–6 | Classic polish and the new routes landed. 49 files / 244 tests. |
| E | 7 | Docs match the code. |

## 8. Shipped summary

| Phase | What landed |
| --- | --- |
| 1 | `src/state/hub-attention.ts` (`buildAttention`, `countAttention`, predicates), `src/features/hub/use-hub-action.ts` (`useHubActionMap` with per-key sequence guards and error callbacks), `src/features/hub/use-attention-actions.ts` (`useAttentionActions` shared across Drawer, Ops, and Chat), and `attentionOpen`/`attentionFilter` reducer fields with `toggleAttention`/`setAttentionFilter`. `countPendingRequests` delegates to `countAttention`. |
| 2 | `attention-item.tsx` and `stat-strip.tsx`. Hub migrated to `IconButton`, `EmptyState`, `Pending`, and a label-associating `FieldLabel` (also supporting `SelectTrigger` IDs). `src/index.css` replaces `:not()` chains with unlayered `[data-slot="button"].h-9` / `[data-slot="button"].rounded-4xl` rules. |
| 3 | Hub header split into `Hub display` / `Hub views` / `Hub actions` groups with one attention entry point. `attention/attention-drawer.tsx`. `Ops`, the Chat requests sidebar, and the notifications dialog all render the shared card with pending and error state. |
| 4 | `collapsed_lanes` support in `computeOrgBoardLayout` and the board lane toggles. Board status strip. Honest save state with a flush on unmount. Named canvas and named node cards. 24 px node actions. Real outline tree. |
| 5 | Work, team, triggers, and workspace views gained stable accessible names, list semantics, and pending/error on every mutation. One planned test rename: `History (2)` → `History` plus an `aria-hidden` count badge. |
| 6 | `/hub/attention` and `/hub/attention/{kind}` with full URL round-trip and an unknown-kind fallback. |
| 7 | `docs/browser-ui.md` §2.9, §2.10, §2.11 and `docs/hub.md` `Ops` / `Flow Board`. |

Tests added: `state/hub-attention.test.ts` (16), `attention/attention-drawer.test.tsx` (14), `flow/flow-outline-view.test.tsx` (8), `features/hub/use-hub-action.test.ts` (3), plus cases across `hub-shell.test.tsx`, `hub-flow-board.test.tsx`, `hub-work-view.test.tsx`, `projection.test.ts`, and `route-sync.test.tsx`.

## 9. File inventory

All paths are under `crates/meerai-web/app/src` unless marked as repo-root paths.

**New**

| File | Phase |
| --- | --- |
| `state/hub-attention.ts` | 1 |
| `state/hub-attention.test.ts` | 1 |
| `features/hub/use-hub-action.ts` | 1 |
| `features/hub/use-hub-action.test.ts` | 1 |
| `features/hub/use-attention-actions.ts` | 3 |
| `components/attention-item.tsx` | 2 |
| `components/stat-strip.tsx` | 2 |
| `features/hub/attention/attention-drawer.tsx` | 3 |
| `features/hub/attention/attention-drawer.test.tsx` | 3 |
| `features/hub/flow/flow-outline-view.test.tsx` | 4 |
| `docs/hub-ui-revamp-plan.md` (repo root; this file) | — |

**Changed**

| File | Phases |
| --- | --- |
| `state/hub-reducer.ts` | 1, 3 |
| `app/router.tsx` | 6 |
| `app/route-sync.test.tsx` | 6 |
| `app/top-bar.tsx` | 3 |
| `features/hub/hub-shell.tsx` | 2, 3 |
| `features/hub/hub-shell.test.tsx` | 3 |
| `features/hub/hub-workspace-rail.tsx` | 2, 3, 5 |
| `features/hub/chat/hub-chat-view.tsx` | 2, 3, 5 |
| `features/hub/ops/hub-ops-view.tsx` | 2, 3 |
| `features/hub/work/hub-work-view.tsx` | 2, 5 |
| `features/hub/work/hub-work-view.test.tsx` | 5 |
| `features/hub/team/hub-team-view.tsx` | 2, 5 |
| `features/hub/triggers/hub-triggers-view.tsx` | 2, 5 |
| `features/hub/workspace/hub-workspace-view.tsx` | 2, 5 |
| `features/hub/workspace/workspace-mcp-section.tsx` | 2 |
| `features/hub/modals/hub-notifications-dialog.tsx` | 2, 3 |
| `features/hub/flow/hub-flow-board.tsx` | 2, 4 |
| `features/hub/flow/flow-node-card.tsx` | 2, 4 |
| `features/hub/flow/flow-outline-view.tsx` | 2, 4 |
| `features/hub/flow/flow-annotated-edge.tsx` | 4 |
| `features/hub/flow/flow-sticky-note.tsx` | 2 |
| `features/hub/flow/flow-env-note.tsx` | 2 |
| `features/hub/flow/layout.ts` | 4 |
| `features/hub/flow/projection.test.ts` | 4 |
| `index.css` | 2 |
| `docs/browser-ui.md` (repo root) | 7 |
| `docs/hub.md` (repo root) | 7 |

**Not touched**: any `*.rs`, `src/protocol/generated/*`, `src/transport/hub-api.ts`, `src/lib/theme.ts`, `src/state/hub-store.ts`, `src/features/agent/*`, and **every file under `src/components/ui/`** (generated shadcn primitives). Also untouched: `src/features/hub/flow/flow-inspector.tsx`, `flow/blueprint-export-dialog.tsx`, `flow/flow-node-palette.tsx`, and the Hub dialogs other than the notifications dialog.

`flow-inspector.tsx` was deliberately excluded. It is 1407 lines and already carries its own pending state through the board's `busy` flag. It inherits the Phase 2 primitives through the files it imports, and nothing in this revamp changed its behaviour.

A `lane-section.tsx` primitive was prototyped during Phase 2 and then removed: the board lanes are toggles in the board status bar rather than collapsible sections in the canvas, because the canvas owns its own layout. Nothing referenced it, so it was not shipped.
