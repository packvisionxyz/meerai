import { Key01Icon, ShieldAlertIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useMemo, useState } from "react"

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
import { useHubActionMap } from "@/features/hub/use-hub-action.ts"
import * as hubApi from "@/transport/hub-api.ts"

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
  onError,
  onTrust,
  onOpenSession,
}: HubOpsViewProps) {
  const actions = useHubActionMap()
  const [envDrafts, setEnvDrafts] = useState<Record<string, string>>({})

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

  const recoveryItems = useMemo(
    () =>
      items.filter(
        (item) => item.kind === "stale_session" && item.sessionId,
      ),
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

  const decide = (item: AttentionItem, approve: boolean) => {
    if (!item.requestId) return
    if (item.kind === "permission") {
      void actions
        .run(
          item.id,
          () =>
            hubApi.decidePermissionRequest(item.requestId as string, {
              approve,
              note: null,
              resume_worker: approve,
            }),
          approve ? "Permission approval failed" : "Permission denial failed",
        )
        .then((ok) => {
          if (ok) onRefresh()
        })
      return
    }
    if (item.kind === "env") {
      void actions
        .run(
          item.id,
          () =>
            hubApi.decideEnvRequest(item.requestId as string, { approve }),
          "Env decision failed",
        )
        .then((ok) => {
          if (ok) onRefresh()
        })
      return
    }
    if (!item.sessionId) return
    void actions
      .run(
        item.id,
        () =>
          hubApi.decideHubApproval(item.sessionId as string, item.requestId as string, {
            decision: approve ? { type: "accept" } : { type: "decline" },
            scope: approve ? "turn" : null,
            rerun: false,
            prompt: null,
          }),
        "Approval failed",
      )
      .then((ok) => {
        if (ok) onRefresh()
      })
  }

  const renderItem = (item: AttentionItem) => (
    <AttentionItemCard
      key={item.id}
      item={item}
      busy={actions.statusOf(item.id) === "pending"}
      error={actions.errorOf(item.id)}
      envDraft={envDrafts[item.id] ?? ""}
      onEnvDraftChange={(value) =>
        setEnvDrafts((prev) => ({ ...prev, [item.id]: value }))
      }
      onApprove={(target) => decide(target, true)}
      onDecline={(target) => decide(target, false)}
      onProvideEnv={(target, value) => {
        if (!target.requestId) return
        void actions
          .run(
            target.id,
            () =>
              hubApi.provideEnvRequest(target.requestId as string, {
                value,
                is_secret: true,
                grant_to_worker: true,
              }),
            "Failed to provide env",
          )
          .then((ok) => {
            if (!ok) return
            setEnvDrafts((prev) => {
              const next = { ...prev }
              delete next[target.id]
              return next
            })
            onRefresh()
          })
      }}
      onRecover={(target) => {
        const recovery = findRecovery(target)
        if (recovery) onOpenRecovery(recovery)
      }}
      onAnswer={(target) => {
        const recovery = findRecovery(target)
        if (recovery) onOpenRecovery(recovery)
      }}
      onTrust={(target) => {
        const ws = workspaces?.find((w) => w.workspace === target.workspace)
        if (ws && onTrust) onTrust(ws)
        else if (!onTrust) onError("Trust review is not available here.")
      }}
      onOpenSession={(target) => {
        if (target.sessionId && onOpenSession) onOpenSession(target.sessionId)
      }}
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
