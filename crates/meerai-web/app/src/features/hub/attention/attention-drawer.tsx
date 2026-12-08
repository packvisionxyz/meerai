import { Cancel01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useMemo, useState } from "react"

import type { InboxItemDto } from "@/protocol/generated"
import {
  ATTENTION_KINDS,
  ATTENTION_LABELS,
  type AttentionItem,
  type AttentionKind,
  filterAttention,
} from "@/state/hub-attention.ts"

import {
  type AttentionItemActions,
  AttentionItemCard,
} from "@/components/attention-item.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"

export interface AttentionDrawerProps extends AttentionItemActions {
  open: boolean
  items: ReadonlyArray<AttentionItem>
  filter: AttentionKind | null
  workspace: string | null
  onFilterChange: (filter: AttentionKind | null) => void
  onClose: () => void
  onOpenRecovery: (item: InboxItemDto) => void
  recoveryItems: ReadonlyArray<InboxItemDto>
  busyKeys: ReadonlySet<string>
  errorByKey: Readonly<Record<string, string>>
  envDraftByKey: Readonly<Record<string, string>>
  onEnvDraftChange: (key: string, value: string) => void
}

export function AttentionDrawer({
  open,
  items,
  filter,
  workspace,
  onFilterChange,
  onClose,
  onOpenRecovery,
  recoveryItems,
  busyKeys,
  errorByKey,
  envDraftByKey,
  onEnvDraftChange,
  ...actions
}: AttentionDrawerProps) {
  const [showAllScope, setShowAllScope] = useState<string | null>(null)
  const currentScope = `${workspace ?? ""}:${filter ?? "all"}:${open ? "1" : "0"}`
  const showAll = showAllScope === currentScope

  useEffect(() => {
    if (!open) return
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) {
        e.preventDefault()
        onClose()
      }
    }
    window.addEventListener("keydown", handleKeyDown)
    return () => window.removeEventListener("keydown", handleKeyDown)
  }, [onClose, open])

  const counts = useMemo(() => {
    const map = new Map<AttentionKind, number>()
    for (const item of items) {
      map.set(item.kind, (map.get(item.kind) ?? 0) + 1)
    }
    return map
  }, [items])

  const visible = useMemo(() => filterAttention(items, filter), [items, filter])
  const shown = showAll ? visible : visible.slice(0, 40)

  const options = useMemo(
    () => [
      { value: "all", label: `All (${items.length})` },
      ...ATTENTION_KINDS.filter(
        (kind) => (counts.get(kind) ?? 0) > 0 || kind === filter,
      ).map((kind) => ({
        value: kind,
        label: `${ATTENTION_LABELS[kind]} (${counts.get(kind) ?? 0})`,
      })),
    ],
    [counts, filter, items.length],
  )

  if (!open) return null

  const resolveRecovery = (item: AttentionItem): InboxItemDto | null => {
    const match = recoveryItems.find(
      (candidate) =>
        candidate.session_id === item.sessionId &&
        candidate.request_id === item.requestId,
    )
    return match ?? null
  }

  return (
    <>
      <div
        aria-hidden="true"
        onClick={onClose}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm xl:hidden"
      />
      <aside
        role="region"
        aria-label="Needs attention"
        className="border-border bg-sidebar fixed inset-y-0 right-0 z-40 flex w-[min(92vw,26rem)] shrink-0 flex-col border-l text-xs shadow-xl xl:static xl:z-auto xl:h-full xl:w-[22rem] xl:shadow-none"
      >
        <div className="border-border/60 flex items-center justify-between gap-2 border-b px-3.5 py-2.5">
          <div className="flex min-w-0 items-center gap-2">
            <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
              Needs attention
            </span>
            <StatusBadge tone={items.length > 0 ? "warning" : "secondary"}>
              {items.length}
            </StatusBadge>
          </div>
          <IconButton
            label="Close attention panel"
            onClick={onClose}
            icon={
              <HugeiconsIcon
                icon={Cancel01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            }
          />
        </div>

        <div
          role="status"
          aria-live="polite"
          className="text-faint text-3xs border-border/60 border-b px-3.5 py-1.5"
        >
          {items.length === 0
            ? "Nothing needs you right now."
            : `${items.length} item${items.length === 1 ? "" : "s"} for ${workspace ?? "this workspace"}.`}
        </div>

        {items.length > 0 && (
          <div className="border-border/60 overflow-x-auto border-b px-2.5 py-2">
            <SegmentedControl
              ariaLabel="Filter attention by kind"
              value={filter ?? "all"}
              onChange={(next) =>
                onFilterChange(next === "all" ? null : (next as AttentionKind))
              }
              options={options}
            />
          </div>
        )}

        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto p-2.5">
          {items.length === 0 ? (
            <EmptyState
              variant="inline"
              title="All clear"
              description="Approvals, questions, permission requests, env requests, failed runs, and trust reviews appear here."
            />
          ) : visible.length === 0 ? (
            <EmptyState
              variant="inline"
              title="No items of this kind"
              description="Clear the filter to see the other items."
              actions={
                filter ? (
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={() => onFilterChange(null)}
                  >
                    Clear filter
                  </Button>
                ) : undefined
              }
            />
          ) : (
            shown.map((item) => {
              const busy = busyKeys.has(item.id)
              const error = errorByKey[item.id] ?? null
              return (
                <AttentionItemCard
                  key={item.id}
                  item={item}
                  busy={busy}
                  error={error}
                  envDraft={envDraftByKey[item.id] ?? ""}
                  onEnvDraftChange={(value) => onEnvDraftChange(item.id, value)}
                  onRecover={(target) => {
                    const recovery = resolveRecovery(target)
                    if (recovery) onOpenRecovery(recovery)
                  }}
                  onApprove={actions.onApprove}
                  onAllowSession={actions.onAllowSession}
                  onDecline={actions.onDecline}
                  onAnswer={
                    actions.onAnswer ??
                    ((target) => {
                      const recovery = resolveRecovery(target)
                      if (recovery) onOpenRecovery(recovery)
                    })
                  }
                  onProvideEnv={actions.onProvideEnv}
                  onTrust={actions.onTrust}
                  onOpenSession={actions.onOpenSession}
                  onDismiss={actions.onDismiss}
                />
              )
            })
          )}

          {!showAll && visible.length > shown.length && (
            <button
              type="button"
              onClick={() => setShowAllScope(currentScope)}
              className="text-muted-foreground hover:text-foreground focus-visible:ring-ring/40 w-full rounded-lg py-2 text-2xs font-medium transition-colors outline-none focus-visible:ring-2"
            >
              Show {visible.length - shown.length} more
            </button>
          )}
        </div>

        <div className="border-border/60 text-faint text-3xs border-t px-3.5 py-2">
          Failed runs first, then warnings, then requests.
        </div>
      </aside>
    </>
  )
}
