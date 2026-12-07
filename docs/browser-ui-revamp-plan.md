# Browser UI revamp — plan

Scope: `crates/meerai-web/app` only. No Rust changes. No wire-contract changes.
Baseline measured before planning: `tsc --noEmit` clean, `oxlint` 0 errors / 34 warnings,
`vitest run --pool=threads` 42 files / 168 tests pass.

## Goals

1. Intuitive — one visual language for one job. Fewer competing idioms.
2. Accessible — WCAG 2.2 AA for text and non-text contrast, real widget semantics, keyboard parity.
3. Consistent — shared primitives instead of per-screen variants.
4. Reactive — every async action shows pending, success, and failure.

## Findings

### A. Contrast fails AA today

Measured with the WCAG relative-luminance formula against `src/index.css` tokens.

| token | dark on `--m-bg` | light on `--m-bg` | verdict |
| --- | --- | --- | --- |
| `--m-faint` | 3.95 | 4.17 | **fail** 4.5:1 |
| `--m-faint` on `--m-surface-high` | 3.40 | 3.74 | **fail** |
| `--m-border` vs `--m-bg` | 1.31 | 1.26 | **fail** 3:1 non-text |

`--m-faint` appears 86 times, including real content: timestamps, file paths, placeholders,
empty states, the status bar, and `text-faint` on `--m-surface-high` in dropdowns.
`--m-border` at 1.3:1 means control borders and focus rings are effectively invisible.

### B. Accessibility gaps

| Where | Problem |
| --- | --- |
| `src/components/segmented-control.tsx:29` | `role="group"` + `aria-pressed`. No arrow-key roving. Drives the Agent/Hub switch and Hub display mode. |
| `src/app/status-bar.tsx:142` | `StatusChip` is a `<button>` whose only name is `title`. No `aria-label`. |
| `src/app/status-bar.tsx:289` | Approval-mode button: name is the badge text only, no action hint. |
| `src/app/status-bar.tsx:375` | MCP button: name is `MCP` + counts, no accessible action. |
| `src/app/status-bar.tsx:99` | `StatusPath` puts `tabIndex={0}` on a `<span>` that does nothing. Focus noise. |
| `src/app/status-bar.tsx:220` | Connection state changes are not announced. No `aria-live`. |
| `src/app/session-tab-strip.tsx:92` | Tab strip is `<nav>` + buttons. No `role="tablist"`, no `aria-selected`, no roving tabindex. |
| `src/app/session-tab-strip.tsx:149` | Close button is `opacity-0` under `hover:hover` but stays tabbable — invisible focus target. |
| `src/features/agent/sessions-rail.tsx:314` | Row actions are `pointer-events-none opacity-0` until hover/focus-within, still tabbable. |
| `src/features/agent/workspace-inspector.tsx:410` | Same invisible-but-focusable action pattern. |
| `src/features/agent/sessions-rail.tsx:179` | Full-viewport backdrop `<button aria-label="Close …">` is in the tab order before the panel. |
| `src/features/agent/workspace-inspector.tsx:252` | Same backdrop pattern. |
| `src/components/composer.tsx:522` | `role="listbox"`/`role="option"` with no `aria-activedescendant` on the textarea. The active option is never announced. |
| `src/app/app-shell.tsx:104` | Global keydown returns early when an approval or question is pending, which also kills `Escape`-to-close-modal. |
| `index.html` | No skip link, no `<meta name="description">`, no landmark around the app shell. |
| repo-wide | 51 `focus-visible` uses across ~200 interactive elements. Many raw `<button>`s have no visible focus ring. |

### C. Consistency debt

- Three pill idioms for the same role: `SegmentedControl`, Hub classic tabs
  (`src/features/hub/hub-shell.tsx:235`), and `ComposerControls` chips.
- `src/components/status-badge.tsx:6` unions semantic tones with Badge variants and
  discriminates with `tone in toneClasses`. Stringly typed, silently falls through.
- Four font sizes inside a 3px band: `text-3xs` 10px (64 uses), `text-2xs` 11px (192 uses),
  `text-xs` 12px, `text-md` 13px. 10px is below comfortable reading.
- Four empty-state treatments: `ConversationEmptyState`, `EmptyPanel`, the inspector `Empty`,
  and an inline `<p>` in the sessions rail.
- No shared loading primitive: `RailStatus` spinner, `StatusBadge` "Sending",
  `animate-pulse` dots, `Loading03Icon` spin.
- `src/index.css:547` overrides primitive sizes with long `:not([class~=…])` chains.
  Adding a size utility anywhere silently changes global button height.
- Duplicated derivation: `hubRequestCount` in `src/app/app-shell.tsx:251` and `opsCount`
  in `src/features/hub/hub-shell.tsx:94` compute the same number twice.

### D. Reactivity gaps

- `src/features/agent/sessions-rail.tsx:37` `formatAge` reads `Date.now()` during render with
  no timer. Relative ages go stale until an unrelated re-render.
- `src/features/agent/sessions-rail.tsx:117` `runAction` has no error surface. A rejected
  action clears its label and shows nothing.
- `src/features/agent/workspace-inspector.tsx:219` MCP auth probe swallows failures
  (`.catch(() => {})`).
- `src/features/agent/workspace-inspector.tsx:399` stage/unstage has no pending or disabled
  state; the row is clickable again before the round-trip lands.
- `src/index.css:247` `content-visibility: auto` with `contain-intrinsic-size: auto 96px`
  on `.transcript-block` will jump for tall blocks (tool output, tables, diffs).

### E. Motion

Two `motion-safe`/`motion-reduce` guards in the whole app against 77 `transition` uses plus
`animate-pulse`, `animate-spin`, and shimmer. `prefers-reduced-motion` is handled only for
react-flow edges (`src/index.css:541`).

### F. File size as a review signal

- `src/components/transcript-scroll.tsx` 1068 lines — scroll physics, block rendering, layout.
- `src/features/agent/use-agent-actions.ts` 765 lines — all transport orchestration.
- `src/features/hub/chat/hub-chat-view.tsx` 1398, `src/features/hub/flow/flow-inspector.tsx` 1407.

Per `AGENTS.md`, large files are a review prompt, not a mandate to split. The plan below
extracts only what the revamp actually needs.

## Phases

Each phase is independently shippable and testable. Order is by leverage per unit of risk.

### Phase 1 — Tokens and contrast (no component changes)

Files: `src/index.css`, `src/lib/theme.ts`.

1. Raise `--m-faint` so it clears 4.5:1 on `--m-surface-high` in both themes.
   Dark target ≈ `#8f8f8f`, light target ≈ `#6b6b6b`. Re-measure, do not guess.
2. Add a dedicated `--m-faint-strong` for text that must stay quiet but readable, and keep
   `--m-faint` for decorative glyphs only. Audit all 86 uses and reclassify.
3. Raise `--m-border` to clear 3:1 against `--m-bg` for control and focus borders. Introduce
   `--m-border-subtle` for the current 1.3:1 value where it is purely decorative (dividers).
4. Add `--m-focus` and use it for every `focus-visible` ring.
5. Add a `prefers-reduced-motion` block that neutralises `animate-pulse`, `animate-spin`,
   and shimmer globally.
6. Mirror the same values in `DEFAULT_THEME_TOKENS` (`src/lib/theme.ts:21`) so the host-theme
   path and the static path agree.

Verify: a contrast script over both themes, plus `src/lib/theme.test.ts`.

### Phase 2 — Shared primitives

New files under `src/components/`:

- `icon-button.tsx` — one icon-only button. Requires `label`, renders `aria-label` plus a
  tooltip, guarantees a focus ring. Replaces the ad-hoc `size="icon-xs"` + `aria-label` +
  `Tooltip` triples.
- `pending.tsx` — one pending affordance: `idle | pending | ok | error` with a spinner,
  a check, and an error glyph. Replaces `RailStatus`, the "Sending" badge, and the pulse dots.
- `empty-state.tsx` — one empty state with `icon`, `title`, `description`, `actions`,
  and a `tone` for the offline/error case. Replaces `EmptyPanel`, `ConversationEmptyState`,
  the inspector `Empty`, and the rail `<p>`.
- `field.tsx` — label + control + hint + error, wired with `useId` and `aria-describedby`.
  Replaces the repeated `htmlFor`/`id`/`space-y-1` blocks in the settings and Hub dialogs.

Rework in place:

- `src/components/segmented-control.tsx` — real `role="radiogroup"` semantics with roving
  tabindex and arrow/Home/End keys. Keep the `SegmentedOption` API so call sites do not change.
- `src/components/status-badge.tsx` — split into `tone: "info" | "success" | "warning" |
  "error" | "neutral"` and a separate `variant` passthrough. Remove the `in`-operator dispatch.
- `src/components/confirm-dialog.tsx` — focus the cancel button on open, trap focus,
  restore focus on close, and require typed confirmation for destructive actions.

Verify: `src/components/primitives.test.tsx` extended; new `segmented-control.test.tsx`
covering arrow keys and `aria-checked`.

### Phase 3 — Chrome: top bar, tab strip, status bar

- `src/app/session-tab-strip.tsx` — `role="tablist"` with `aria-selected`, roving tabindex,
  `Home`/`End`, and `Delete` to close. Move the close affordance out of the tab order when it
  is visually hidden (`tabIndex={-1}` until the tab is active or hovered).
- `src/app/status-bar.tsx` — give every chip a real accessible name that includes the action
  (`aria-label="Model: … . Change model"`). Make `StatusPath` non-focusable and move the full
  path into the chip's `aria-label`. Add `role="status" aria-live="polite"` around the
  connection indicator. Group the left cluster into labelled regions.
- `src/app/top-bar.tsx` — collapse the Agent/Hub switch, theme menu, settings, and panel
  toggles onto the new `IconButton`. Keep every existing `aria-label` string so
  `top-bar.test.tsx` keeps passing.
- `src/app/app-shell.tsx` — move the `hasApprovalOrQuestion` early return so it only suppresses
  session and run shortcuts, not `closeModal`. Add a skip link and a `<main>` landmark.

Verify: `session-tab-strip.test.tsx`, `status-bar.test.tsx`, `top-bar.test.tsx`,
`route-sync.test.tsx`, `keymap.test.ts` updated.

### Phase 4 — Agent workbench

- `src/features/agent/sessions-rail.tsx` — replace hover-only actions with a persistent
  overflow menu (`⋯`) that is always in the tab order. Add a per-row error surface. Add a
  ticking clock so `formatAge` stays live. Make the backdrop `aria-hidden` and `tabIndex={-1}`.
- `src/features/agent/workspace-inspector.tsx` — same overflow-menu treatment for file rows.
  Add pending and disabled state to stage/unstage. Surface MCP probe failures instead of
  swallowing them. Same backdrop fix.
- `src/components/composer.tsx` — add `aria-activedescendant`, `aria-expanded`, and
  `aria-controls` to the textarea; give the listbox an `id`; announce the active option.
  Add `aria-live="polite"` for the drag-over indicator.
- `src/components/ai-elements/prompt-input.tsx` — make the submit button's state legible:
  distinct `aria-label` per state, `aria-busy` while submitting.
- `src/components/transcript-scroll.tsx` — replace `contain-intrinsic-size: auto 96px` with a
  measured estimate, or drop `content-visibility` for blocks above a height threshold.
  Extract block rendering into `src/components/transcript-blocks.tsx` so the scroll physics
  stay reviewable. Keep every exported name and the `NEAR_BOTTOM_THRESHOLD_PX` re-export.

Verify: `agent-flow.test.tsx`, `sessions-rail.test.tsx`, `workspace-inspector.test.tsx`,
`composer.test.tsx`, `transcript-scroll.test.tsx`, `responsive-drawers.test.tsx`,
`lazy-session.test.tsx`.

### Phase 5 — Hub

- `src/features/hub/hub-shell.tsx` — replace the classic tab row with the reworked
  `SegmentedControl` (or a `Tabs` primitive) so Hub and Agent share one idiom. Extract the
  duplicated `opsCount`/`hubRequestCount` into one selector in `src/state/hub-reducer.ts`.
- `src/features/hub/hub-workspace-rail.tsx` — same overflow-menu and backdrop fixes.
- Dialogs (`agent-form-dialog.tsx`, `workspace-mcp-form-dialog.tsx`,
  `create-workspace-wizard.tsx`, `trigger-form-dialog.tsx`) — adopt `Field` so every input has
  a programmatic label, hint, and error. Keep every existing `aria-label` string that tests
  assert on.
- `src/features/hub/flow/*` — leave the board interaction model alone. Only apply the Phase 1
  tokens and the reduced-motion guard.

Verify: `hub-flow.test.tsx`, `hub-flow-board.test.tsx`, `agent-form-dialog.test.tsx`,
`workspace-mcp-section.test.tsx`, `hub-work-view.test.tsx`, `hub-reducer.test.ts`.

### Phase 6 — Type scale and spacing sweep

Only after Phases 1–5 land, because it touches every file.

- Collapse `text-3xs` into `text-2xs` for content, keep `text-3xs` for numeric badges only.
- Raise the base body size from 13px to 14px in the transcript and dialogs.
- Replace the `src/index.css:547` `:not()` chains with explicit size variants on the
  primitives, so a new utility cannot silently resize every button.

Verify: full `vitest run`, `tsc --noEmit`, `oxlint`, and a visual pass on both themes.

## Out of scope

- Rust, the wire protocol, and `src/protocol/generated`.
- The Hub flow board's interaction model.
- New features. This is a revamp, not an addition.
- Splitting `use-agent-actions.ts` or `hub-chat-view.tsx` beyond what a phase needs.

## Risks

- Every test asserts on user-visible strings. Changing copy breaks tests. Mitigation: keep
  existing `aria-label` and visible strings unless the copy is the defect, and update the test
  in the same commit.
- `src/index.css` overrides reach into shadcn primitives. A token change can move layout.
  Mitigation: land Phase 1 alone and diff the rendered app.
- `content-visibility` removal may regress long-transcript scroll performance.
  Mitigation: measure with the 214-line fixture in `fixtures/transcript.json` before and after.

## Verification per phase

```
cd crates/meerai-web/app
npx tsc --noEmit
npx oxlint
npx vitest run --pool=threads
```

Note: the default `pnpm test` pool crashes with `kill EPERM` in this environment.
`--pool=threads` is the working invocation.
