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
import { SectionCard } from "@/components/section-card.tsx"
import { StatStrip } from "@/components/stat-strip.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import {
  type AttentionActionsController,
  useAttentionActions,
} from "@/features/hub/use-attention-actions.ts"

export interface HubOpsViewProps {
  workspace: string
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
  agents?: ReadonlyArray<HubAgentDto>
  runs?: ReadonlyArray<HubRunDto>
  workspaces?: ReadonlyArray<WorkspaceOverviewDto>
  onOpenRecovery: (item: InboxItemDto) => void
  sharedActions?: AttentionActionsController
  onInspectApproval?: (item: InboxItemDto) => void
  onAnswerQuestion?: (item: InboxItemDto) => void
  onRefresh: () => void | Promise<void>
  onRefreshRuns?: () => void | Promise<void>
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
  sharedActions,
  onInspectApproval,
  onAnswerQuestion,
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

  const localActions = useAttentionActions({
    items,
    scopeKey: workspace,
    onRefresh,
    onRefreshRuns,
    onError,
  })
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
  } = sharedActions ?? localActions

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

  const renderItem = (item: AttentionItem) => {
    const recovery = findRecovery(item)
    return (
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
        onInspectApproval={
          recovery && onInspectApproval
            ? () => onInspectApproval(recovery)
            : undefined
        }
        onProvideEnv={onProvideEnv}
        onRecover={() => {
          if (recovery) onOpenRecovery(recovery)
        }}
        onAnswer={(target) => {
          const match = findRecovery(target)
          if (match) {
            if (match.stale || match.interrupted) {
              onOpenRecovery(match)
              return
            }
            if (onAnswerQuestion) {
              onAnswerQuestion(match)
              return
            }
          }
          if (target.sessionId && onOpenSession) {
            onOpenSession(target.sessionId)
          }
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
  }

  return (
    <HubPage
      icon={
        <HugeiconsIcon
          icon={ShieldAlertIcon}
          strokeWidth={2}
          className="size-4"
          aria-hidden="true"
        />
      }
      title="Operations"
      description="Live approvals, worker permission escalations, and environment secret requests."
    >
      <StatStrip
        variant="strip"
        ariaLabel="Operations summary"
        items={[
          {
            id: "live",
            label: "Approvals & Env",
            value: liveItems.length,
            tone: liveItems.length > 0 ? "warning" : "neutral",
          },
          {
            id: "recovery",
            label: "Recovery",
            value: recoveryItems.length,
            tone: recoveryItems.length > 0 ? "warning" : "neutral",
          },
          {
            id: "failures",
            label: "Failed runs",
            value: failureItems.length,
            tone: failureItems.length > 0 ? "error" : "neutral",
          },
          {
            id: "trust",
            label: "Trust",
            value: trustItems.length,
            tone: trustItems.length > 0 ? "info" : "neutral",
          },
        ]}
      />

      {items.length === 0 && (
        <EmptyState
          title="All clear"
          description="No approvals, permission requests, or environment requests are pending."
        />
      )}

      {recoveryItems.length > 0 && (
        <SectionCard
          title={`Session Recovery (${recoveryItems.length})`}
          iconTone="warning"
          icon={
            <HugeiconsIcon
              icon={ShieldAlertIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          }
        >
          <div className="space-y-2">{recoveryItems.map(renderItem)}</div>
        </SectionCard>
      )}

      {liveItems.length > 0 && (
        <SectionCard
          title={`Live Approvals & Questions (${liveItems.length})`}
        >
          <div className="space-y-2">{liveItems.map(renderItem)}</div>
        </SectionCard>
      )}

      {failureItems.length > 0 && (
        <SectionCard
          title={`Failed runs (${failureItems.length})`}
          tone="danger"
        >
          <div className="space-y-2">{failureItems.map(renderItem)}</div>
        </SectionCard>
      )}

      {trustItems.length > 0 && (
        <SectionCard
          title={`Trust review (${trustItems.length})`}
          iconTone="warning"
          icon={
            <HugeiconsIcon
              icon={Key01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          }
        >
          <div className="space-y-2">{trustItems.map(renderItem)}</div>
        </SectionCard>
      )}
    </HubPage>
  )
}
