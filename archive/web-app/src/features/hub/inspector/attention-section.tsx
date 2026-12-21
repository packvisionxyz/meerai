import { useMemo, useState } from "react"

import type { InboxItemDto } from "@/protocol/generated"

import {
  type AttentionItemActions,
  AttentionItemCard,
} from "@/components/attention-item.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  ATTENTION_KINDS,
  ATTENTION_LABELS,
  type AttentionItem,
  type AttentionKind,
  filterAttention,
} from "@/state/hub-attention.ts"

export interface AttentionSectionProps extends AttentionItemActions {
  items: ReadonlyArray<AttentionItem>
  filter: AttentionKind | null
  workspace: string | null
  onFilterChange: (filter: AttentionKind | null) => void
  onOpenRecovery: (item: InboxItemDto) => void
  recoveryItems: ReadonlyArray<InboxItemDto>
  busyKeys: ReadonlySet<string>
  errorByKey: Readonly<Record<string, string>>
  envDraftByKey: Readonly<Record<string, string>>
  onEnvDraftChange: (key: string, value: string) => void
}

export function AttentionSection({
  items,
  filter,
  workspace,
  onFilterChange,
  onOpenRecovery,
  recoveryItems,
  busyKeys,
  errorByKey,
  envDraftByKey,
  onEnvDraftChange,
  ...actions
}: AttentionSectionProps) {
  const [showAllScope, setShowAllScope] = useState<string | null>(null)
  const currentScope = `${workspace ?? ""}:${filter ?? "all"}`
  const showAll = showAllScope === currentScope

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

  const resolveRecovery = (item: AttentionItem): InboxItemDto | null => {
    const match = recoveryItems.find(
      (candidate) =>
        candidate.session_id === item.sessionId &&
        candidate.request_id === item.requestId,
    )
    return match ?? null
  }

  return (
    <section role="region" aria-label="Needs attention" className="space-y-2">
      <div role="status" aria-live="polite" className="text-faint text-3xs">
        {items.length === 0
          ? "Nothing needs you right now."
          : `${items.length} item${items.length === 1 ? "" : "s"} for ${workspace ?? "this workspace"}.`}
      </div>

      {items.length > 0 && (
        <div className="overflow-x-auto">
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
        <div className="space-y-2">
          {shown.map((item) => {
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
                onInspectApproval={actions.onInspectApproval}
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
          })}
        </div>
      )}

      {!showAll && visible.length > shown.length && (
        <button
          type="button"
          onClick={() => setShowAllScope(currentScope)}
          className="text-muted-foreground hover:text-foreground focus-visible:ring-ring/40 text-2xs w-full rounded-lg py-2 font-medium transition-colors outline-none focus-visible:ring-2"
        >
          Show {visible.length - shown.length} more
        </button>
      )}
    </section>
  )
}
