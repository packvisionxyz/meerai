import { Key01Icon, ShieldAlertIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useMemo } from "react"

import type {
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  InboxItemDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"
import {
  type AttentionItem,
  buildAttention,
} from "@/state/hub-attention.ts"

import { AttentionItemCard } from "@/components/attention-item.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import { useAttentionActions } from "@/features/hub/use-attention-actions.ts"

export interface HubOpsViewProps {
  workspace: string
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
  agents?: ReadonlyArray<HubAgentDto>
  runs?: ReadonlyArray<HubRunDto>
  workspaces?: ReadonlyArray<WorkspaceOverviewDto>
  onOpenRecovery: (item: InboxItemDto) => void
  onRefresh: () => void
  onRefreshRuns?: () => void
  onError: (msg: string) => void
  onTrust?: (workspace: WorkspaceOverviewDto) => void
  onOpenSession?: (sessionId: string) => void
}

export function HubOpsView({
  workspace,
  inbox,
  permissionRequests,
  envRequests,
  agents,
  runs,
  workspaces,
  onOpenRecovery,
  onRefresh,
  onRefreshRuns,
  onError,
  onTrust,
  onOpenSession,
}: HubOpsViewProps) {
  const items = useMemo(
    () =>
      buildAttention(
        {
          inbox,
          permissionRequests,
          envRequests,
          runs,
          agents,
          workspaces,
        },
        workspace,
      ),
    [
      agents,
      envRequests,
      inbox,
      permissionRequests,
      runs,
      workspace,
      workspaces,
    ],
  )

  const {
    busyKeys,
    errorByKey,
    envDraftByKey,
    onEnvDraftChange,
    onApprove,
    onAllowSession,
    onDecline,
    onProvideEnv,
    onDismiss,
  } = useAttentionActions({
    items,
    scopeKey: workspace,
    onRefresh,
    onRefreshRuns,
    onError,
  })

  const recoveryItems = useMemo(
    () => items.filter((item) => item.kind === "stale_session"),
    [items],
  )
  const liveItems = useMemo(
    () =>
      items.filter(
        (item) =>
          item.kind === "approval" ||
          item.kind === "question" ||
          item.kind === "permission" ||
          item.kind === "env",
      ),
    [items],
  )
  const failureItems = useMemo(
    () => items.filter((item) => item.kind === "failed_run"),
    [items],
  )
  const trustItems = useMemo(
    () => items.filter((item) => item.kind === "trust"),
    [items],
  )

  const findRecovery = (item: AttentionItem): InboxItemDto | null =>
    inbox.find(
      (candidate) =>
        candidate.session_id === item.sessionId &&
        candidate.request_id === item.requestId,
    ) ?? null

  const renderItem = (item: AttentionItem) => (
    <AttentionItemCard
      key={item.id}
      item={item}
      busy={busyKeys.has(item.id)}
      error={errorByKey[item.id] ?? null}
      envDraft={envDraftByKey[item.id] ?? ""}
      onEnvDraftChange={(value) => onEnvDraftChange(item.id, value)}
      onApprove={onApprove}
      onAllowSession={onAllowSession}
      onDecline={onDecline}
      onProvideEnv={onProvideEnv}
      onRecover={(target) => {
        const recovery = findRecovery(target)
        if (recovery) onOpenRecovery(recovery)
      }}
      onAnswer={(target) => {
        if (target.sessionId && onOpenSession) {
          onOpenSession(target.sessionId)
          return
        }
        const recovery = findRecovery(target)
        if (recovery) onOpenRecovery(recovery)
      }}
      onTrust={(target) => {
        const ws = workspaces?.find((w) => w.workspace === target.workspace)
        if (ws && onTrust) onTrust(ws)
        else if (!onTrust) onError("Trust review is not available here.")
      }}
      onOpenSession={
        onOpenSession
          ? (target) => {
              if (target.sessionId) onOpenSession(target.sessionId)
            }
          : undefined
      }
      onDismiss={onDismiss}
    />
  )

  return (
    <HubPage
      title="Operations"
      description="Live approvals, worker permission escalations, and environment secret requests."
    >
      {items.length === 0 && (
        <EmptyState
          title="All clear"
          description="No approvals, permission requests, or environment requests are pending."
        />
      )}

      {recoveryItems.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-warning flex items-center gap-1.5 text-xs font-semibold">
            <HugeiconsIcon
              icon={ShieldAlertIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
            <span>Session Recovery ({recoveryItems.length})</span>
          </h3>
          <div className="space-y-2">{recoveryItems.map(renderItem)}</div>
        </section>
      )}

      {liveItems.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-foreground text-xs font-semibold">
            Live Approvals &amp; Questions ({liveItems.length})
          </h3>
          <div className="space-y-2">{liveItems.map(renderItem)}</div>
        </section>
      )}

      {failureItems.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-destructive text-xs font-semibold">
            Failed runs ({failureItems.length})
          </h3>
          <div className="space-y-2">{failureItems.map(renderItem)}</div>
        </section>
      )}

      {trustItems.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-warning flex items-center gap-1.5 text-xs font-semibold">
            <HugeiconsIcon
              icon={Key01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
            <span>Trust review ({trustItems.length})</span>
          </h3>
          <div className="space-y-2">{trustItems.map(renderItem)}</div>
        </section>
      )}
    </HubPage>
  )
}
