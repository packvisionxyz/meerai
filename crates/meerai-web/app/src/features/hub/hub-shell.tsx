import {
  Alert02Icon,
  BellIcon,
  Copy01Icon,
  Key01Icon,
  ListIcon,
  RefreshIcon,
  ShieldCheckIcon,
  WorkflowSquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useCallback, useEffect, useMemo, useRef, useState } from "react"

import type { HubSessionEventsResponse } from "@/protocol/generated/HubSessionEventsResponse.ts"
import type { HubThreadSummaryDto } from "@/protocol/generated/HubThreadSummaryDto.ts"
import type { InboxItemDto } from "@/protocol/generated"
import {
  type AttentionItem,
  buildAttention,
} from "@/state/hub-attention.ts"
import { countPendingRequests, type HubTab } from "@/state/hub-reducer.ts"

import { EmptyState } from "@/components/empty-state.tsx"
import { ErrorBanner } from "@/components/error-banner.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { cn } from "@/lib/utils.ts"
import { useHubStore } from "@/state/hub-store.ts"
import * as hubApi from "@/transport/hub-api.ts"
import { HubStreamManager } from "@/transport/hub-sse.ts"

import { AttentionDrawer } from "./attention/attention-drawer.tsx"
import { HubChatView } from "./chat/hub-chat-view.tsx"
import { HubFlowBoard } from "./flow/hub-flow-board.tsx"
import { HubWorkspaceRail } from "./hub-workspace-rail.tsx"
import { AgentFormDialog } from "./modals/agent-form-dialog.tsx"
import {
  CreateWorkspaceWizard,
  RegisterWorkspaceDialog,
} from "./modals/create-workspace-wizard.tsx"
import { HubNotificationsDialog } from "./modals/hub-notifications-dialog.tsx"
import { HubProvidersDialog } from "./modals/hub-providers-dialog.tsx"
import { SessionRecoveryDialog } from "./modals/session-recovery-dialog.tsx"
import { TriggerFormDialog } from "./modals/trigger-form-dialog.tsx"
import { TrustReviewDialog } from "./modals/trust-review-dialog.tsx"
import { HubOpsView } from "./ops/hub-ops-view.tsx"
import { HubTeamView } from "./team/hub-team-view.tsx"
import { HubTriggersView } from "./triggers/hub-triggers-view.tsx"
import { useHubActionMap } from "./use-hub-action.ts"
import { HubWorkView } from "./work/hub-work-view.tsx"
import { HubWorkspaceView } from "./workspace/hub-workspace-view.tsx"

const CLASSIC_TABS: ReadonlyArray<{ id: HubTab; label: string }> = [
  { id: "chat", label: "Chat" },
  { id: "team", label: "Team" },
  { id: "work", label: "Work" },
  { id: "triggers", label: "Triggers" },
  { id: "ops", label: "Ops" },
  { id: "workspace", label: "Workspace" },
]

export function HubShell() {
  const hub = useHubStore((s) => s.hub)
  const dispatchHub = useHubStore((s) => s.dispatch)
  const streamRef = useRef<HubStreamManager | null>(null)
  const actions = useHubActionMap()
  const [envDraftByKey, setEnvDraftByKey] = useState<Record<string, string>>(
    {},
  )

  useEffect(() => {
    const stream = new HubStreamManager({
      dispatch: dispatchHub,
      getSelectedWorkspace: () => useHubStore.getState().hub.selectedWorkspace,
      getActiveChatSessionId: () =>
        useHubStore.getState().hub.activeChatSessionId,
      getInspectedSessionId: () =>
        useHubStore.getState().hub.inspectedSessionId,
    })
    streamRef.current = stream
    void stream.start()
    return () => {
      stream.stop()
      streamRef.current = null
    }
  }, [dispatchHub])

  useEffect(() => {
    if (
      hub.selectedWorkspace &&
      !hub.catalogByWorkspace[hub.selectedWorkspace]
    ) {
      void streamRef.current?.refreshWorkspaceCatalog(hub.selectedWorkspace)
    }
  }, [hub.selectedWorkspace, hub.catalogByWorkspace])

  const selectedWs =
    hub.workspaces.find((w) => w.workspace === hub.selectedWorkspace) ??
    hub.workspaces[0] ??
    null
  const wsPath = selectedWs?.workspace ?? null
  const catalog = wsPath ? (hub.catalogByWorkspace[wsPath] ?? null) : null

  const opsCount = countPendingRequests(hub, wsPath)

  const attention = useMemo(
    () =>
      buildAttention(
        {
          inbox: hub.inbox,
          permissionRequests: hub.permissionRequests,
          envRequests: hub.envRequests,
          runs: hub.runs,
          agents: hub.agents,
          workspaces: hub.workspaces,
        },
        wsPath,
      ),
    [
      hub.agents,
      hub.envRequests,
      hub.inbox,
      hub.permissionRequests,
      hub.runs,
      hub.workspaces,
      wsPath,
    ],
  )

  const recoveryItems = useMemo(
    () => hub.inbox.filter((item) => item.stale || item.interrupted),
    [hub.inbox],
  )

  const busyKeys = useMemo(() => {
    const set = new Set<string>()
    for (const item of attention) {
      if (actions.statusOf(item.id) === "pending") set.add(item.id)
    }
    return set
  }, [actions, attention])

  const errorByKey = useMemo(() => {
    const map: Record<string, string> = {}
    for (const item of attention) {
      const error = actions.errorOf(item.id)
      if (error) map[item.id] = error
    }
    return map
  }, [actions, attention])

  const handleAttentionApprove = useCallback(
    (item: AttentionItem) => {
      if (!item.sessionId || !item.requestId) return
      void actions
        .run(
          item.id,
          () =>
            hubApi.decideHubApproval(item.sessionId as string, item.requestId as string, {
              decision:
                item.kind === "permission"
                  ? { type: "accept" }
                  : { type: "accept" },
              scope: item.kind === "permission" ? "session" : "turn",
              rerun: false,
              prompt: null,
            }),
          "Approval failed",
        )
        .then((ok) => {
          if (ok) void streamRef.current?.refreshInbox()
        })
    },
    [actions],
  )

  const handleAttentionAllowSession = useCallback(
    (item: AttentionItem) => {
      if (!item.sessionId || !item.requestId) return
      void actions
        .run(
          item.id,
          () =>
            hubApi.decideHubApproval(item.sessionId as string, item.requestId as string, {
              decision: { type: "accept_for_session" },
              scope: "session",
              rerun: false,
              prompt: null,
            }),
          "Approval failed",
        )
        .then((ok) => {
          if (ok) void streamRef.current?.refreshInbox()
        })
    },
    [actions],
  )

  const handleAttentionDecline = useCallback(
    (item: AttentionItem) => {
      if (!item.requestId) return
      if (item.kind === "permission") {
        void actions
          .run(
            item.id,
            () =>
              hubApi.decidePermissionRequest(item.requestId as string, {
                approve: false,
                note: null,
                resume_worker: false,
              }),
            "Permission decision failed",
          )
          .then((ok) => {
            if (ok) void streamRef.current?.refreshInbox()
          })
        return
      }
      if (item.kind === "env") {
        void actions
          .run(
            item.id,
            () =>
              hubApi.decideEnvRequest(item.requestId as string, {
                approve: false,
              }),
            "Env decision failed",
          )
          .then((ok) => {
            if (ok) void streamRef.current?.refreshInbox()
          })
        return
      }
      if (!item.sessionId || !item.requestId) return
      void actions
        .run(
          item.id,
          () =>
            hubApi.decideHubApproval(item.sessionId as string, item.requestId as string, {
              decision: { type: "decline" },
              scope: null,
              rerun: false,
              prompt: null,
            }),
          "Decline failed",
        )
        .then((ok) => {
          if (ok) void streamRef.current?.refreshInbox()
        })
    },
    [actions],
  )

  const handleAttentionProvideEnv = useCallback(
    (item: AttentionItem, value: string) => {
      if (!item.requestId || !value) return
      void actions
        .run(
          item.id,
          () =>
            hubApi.provideEnvRequest(item.requestId as string, {
              value,
              is_secret: true,
              grant_to_worker: true,
            }),
          "Failed to provide env",
        )
        .then((ok) => {
          if (!ok) return
          setEnvDraftByKey((prev) => {
            const next = { ...prev }
            delete next[item.id]
            return next
          })
          void streamRef.current?.refreshInbox()
        })
    },
    [actions],
  )

  const handleAttentionTrust = useCallback(
    (item: AttentionItem) => {
      const target = hub.workspaces.find((ws) => ws.workspace === item.workspace)
      if (!target) return
      dispatchHub({
        type: "openModal",
        modal: { kind: "trustReview", workspace: target },
      })
    },
    [dispatchHub, hub.workspaces],
  )

  const handleAttentionOpenSession = useCallback(
    (item: AttentionItem) => {
      if (!item.sessionId) return
      dispatchHub({ type: "openChatSession", sessionId: item.sessionId })
      dispatchHub({ type: "setDisplayMode", mode: "classic" })
      dispatchHub({ type: "setActiveTab", tab: "chat" })
    },
    [dispatchHub],
  )

  const handleAttentionRecovery = useCallback(
    (item: InboxItemDto) =>
      dispatchHub({
        type: "openModal",
        modal: { kind: "sessionRecovery", item },
      }),
    [dispatchHub],
  )

  const unreadNotifCount = wsPath
    ? hub.notifications.filter((n) => n.workspace === wsPath && !n.acknowledged)
        .length
    : 0

  const handleInspectSession = useCallback(
    (sessionId: string | null) =>
      dispatchHub({ type: "setInspectedSessionId", sessionId }),
    [dispatchHub],
  )
  const handleSessionEventsLoaded = useCallback(
    (response: HubSessionEventsResponse) =>
      dispatchHub({
        type: "applySessionEvents",
        response,
        mode: "replace",
      }),
    [dispatchHub],
  )
  const handleThreadsLoaded = useCallback(
    (agentId: string, threads: HubThreadSummaryDto[]) =>
      dispatchHub({ type: "setAgentThreads", agentId, threads }),
    [dispatchHub],
  )
  const handleRefresh = useCallback(
    () => void streamRef.current?.bootstrap(),
    [],
  )
  const handleBoardError = useCallback(
    (message: string) => dispatchHub({ type: "setError", message }),
    [dispatchHub],
  )

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <HubWorkspaceRail
        open={hub.railOpen}
        workspaces={hub.workspaces}
        selectedWorkspace={wsPath}
        agents={hub.agents}
        runs={hub.runs}
        activitiesByAgent={hub.activitiesByAgent}
        inbox={hub.inbox}
        permissionRequests={hub.permissionRequests}
        envRequests={hub.envRequests}
        activeChatAgentId={hub.activeChatAgentId}
        isChatActive={hub.displayMode === "classic" && hub.activeTab === "chat"}
        onSelectWorkspace={(ws) =>
          dispatchHub({ type: "selectWorkspace", workspace: ws })
        }
        onSelectAgent={(agentId) => {
          dispatchHub({ type: "selectChatAgent", agentId })
          dispatchHub({ type: "setDisplayMode", mode: "classic" })
          dispatchHub({ type: "setActiveTab", tab: "chat" })
        }}
        onCreateWorkspace={() =>
          dispatchHub({ type: "openModal", modal: { kind: "createWorkspace" } })
        }
        onRegisterWorkspace={() =>
          dispatchHub({
            type: "openModal",
            modal: { kind: "registerWorkspace" },
          })
        }
        onOpenTrust={(ws) =>
          dispatchHub({
            type: "openModal",
            modal: { kind: "trustReview", workspace: ws },
          })
        }
        onRefresh={() => void streamRef.current?.bootstrap()}
        onCloseRail={() => dispatchHub({ type: "toggleRail", open: false })}
      />

      <div
        id="main-content"
        tabIndex={-1}
        className="bg-background flex min-w-0 flex-1 flex-col outline-none"
      >
        <div className="border-border bg-card/90 flex min-h-11 flex-wrap items-center gap-2 border-b px-3 py-1.5 text-xs backdrop-blur-sm">
          <div role="group" aria-label="Hub display" className="flex items-center">
            <SegmentedControl
              ariaLabel="Hub display mode"
              value={hub.displayMode}
              onChange={(mode) => dispatchHub({ type: "setDisplayMode", mode })}
              options={[
                {
                  value: "classic",
                  label: "Classic",
                  icon: (
                    <HugeiconsIcon
                      icon={ListIcon}
                      strokeWidth={2}
                      className="size-3"
                      aria-hidden="true"
                    />
                  ),
                },
                {
                  value: "board",
                  label: "Board",
                  icon: (
                    <HugeiconsIcon
                      icon={WorkflowSquareIcon}
                      strokeWidth={2}
                      className="size-3"
                      aria-hidden="true"
                    />
                  ),
                },
              ]}
            />
          </div>

          {hub.displayMode === "classic" && (
            <div
              role="group"
              aria-label="Hub views"
              className="flex min-w-0 items-center overflow-x-auto"
            >
              <SegmentedControl
                ariaLabel="Hub views"
                value={hub.activeTab}
                onChange={(tab) => dispatchHub({ type: "setActiveTab", tab })}
                options={CLASSIC_TABS.map((t) => ({
                  value: t.id,
                  label: t.label,
                  badge:
                    t.id === "ops" && opsCount > 0 ? (
                      <StatusBadge tone="warning">{opsCount}</StatusBadge>
                    ) : undefined,
                }))}
              />
            </div>
          )}

          <div
            role="group"
            aria-label="Hub actions"
            className="ml-auto flex items-center gap-1.5"
          >
            <Button
              type="button"
              size="xs"
              variant={attention.length > 0 ? "default" : "outline"}
              aria-label={
                attention.length > 0
                  ? `Needs attention: ${attention.length} pending`
                  : "Needs attention: none pending"
              }
              aria-expanded={hub.attentionOpen}
              onClick={() => dispatchHub({ type: "toggleAttention" })}
            >
              <HugeiconsIcon
                icon={Alert02Icon}
                strokeWidth={2}
                className={cn(
                  "size-3",
                  attention.length > 0 ? undefined : "text-primary",
                )}
                aria-hidden="true"
              />
              <span className="hidden sm:inline">Attention</span>
              {attention.length > 0 && (
                <span className="font-mono font-semibold tabular-nums">
                  {attention.length > 99 ? "99+" : attention.length}
                </span>
              )}
            </Button>
            {selectedWs && (
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={() =>
                  dispatchHub({
                    type: "openModal",
                    modal: { kind: "trustReview", workspace: selectedWs },
                  })
                }
              >
                <HugeiconsIcon
                  icon={ShieldCheckIcon}
                  strokeWidth={2}
                  className="text-primary size-3"
                  aria-hidden="true"
                />
                <span className="hidden sm:inline">Trust</span>
              </Button>
            )}
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={() =>
                dispatchHub({ type: "openModal", modal: { kind: "providers" } })
              }
            >
              <HugeiconsIcon
                icon={Key01Icon}
                strokeWidth={2}
                className="text-primary size-3"
                aria-hidden="true"
              />
              <span className="hidden sm:inline">Hub Vault</span>
            </Button>
            {wsPath &&
              (unreadNotifCount > 0 ? (
                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  aria-label="Notifications"
                  title={`${unreadNotifCount} unread notifications`}
                  className="border-warning/40 bg-status-warning-bg text-warning text-2xs rounded-full border px-1.5 font-mono font-semibold tabular-nums hover:brightness-110"
                  onClick={() =>
                    dispatchHub({
                      type: "openModal",
                      modal: { kind: "notifications" },
                    })
                  }
                >
                  {unreadNotifCount > 99 ? "99+" : unreadNotifCount}
                </Button>
              ) : (
                <IconButton
                  label="Notifications"
                  onClick={() =>
                    dispatchHub({
                      type: "openModal",
                      modal: { kind: "notifications" },
                    })
                  }
                  icon={
                    <HugeiconsIcon
                      icon={BellIcon}
                      strokeWidth={2}
                      className="size-3.5"
                      aria-hidden="true"
                    />
                  }
                />
              ))}
            <IconButton
              label="Refresh Hub"
              onClick={() => void streamRef.current?.bootstrap()}
              icon={
                <HugeiconsIcon
                  icon={RefreshIcon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
              }
            />
          </div>
        </div>

        {hub.errorBanner && (
          <ErrorBanner
            message={hub.errorBanner}
            dismissLabel="Dismiss Hub error"
            onDismiss={() => dispatchHub({ type: "setError", message: null })}
          />
        )}

        {hub.revealedSecret && (
          <div className="border-warning/40 bg-status-warning-bg text-foreground flex flex-wrap items-center gap-2 border-b px-4 py-2 text-xs">
            <HugeiconsIcon
              icon={BellIcon}
              strokeWidth={2}
              className="text-warning size-3.5"
              aria-hidden="true"
            />
            <span className="font-semibold">{hub.revealedSecret.title}</span>
            <code className="border-border bg-background text-2xs rounded-md border px-2 py-0.5 font-mono">
              {hub.revealedSecret.token}
            </code>
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={() => {
                if (
                  typeof navigator !== "undefined" &&
                  navigator.clipboard &&
                  hub.revealedSecret
                ) {
                  void navigator.clipboard
                    .writeText(hub.revealedSecret.token)
                    .catch(() => {})
                }
              }}
            >
              <HugeiconsIcon
                icon={Copy01Icon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Copy token</span>
            </Button>
            <Button
              type="button"
              size="xs"
              variant="ghost"
              className="ml-auto"
              onClick={() =>
                dispatchHub({ type: "setRevealedSecret", secret: null })
              }
            >
              Dismiss
            </Button>
          </div>
        )}

        {!wsPath || !selectedWs ? (
          <main className="flex flex-1 items-center justify-center p-6">
            <EmptyState
              className="w-full max-w-lg py-10"
              title="Select or create a Hub workspace"
              description="Hub isolates autonomous workspace teams, triggers, and vaults cleanly from standalone Agent sessions."
              actions={
                <>
                  <Button
                    type="button"
                    size="sm"
                    onClick={() =>
                      dispatchHub({
                        type: "openModal",
                        modal: { kind: "createWorkspace" },
                      })
                    }
                  >
                    Create workspace
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() =>
                      dispatchHub({
                        type: "openModal",
                        modal: { kind: "registerWorkspace" },
                      })
                    }
                  >
                    Register existing
                  </Button>
                </>
              }
            />
          </main>
        ) : hub.displayMode === "board" ? (
          <HubFlowBoard
            workspace={selectedWs}
            agents={hub.agents}
            runs={hub.runs}
            tasks={hub.tasks}
            triggers={hub.triggers}
            inbox={hub.inbox}
            permissionRequests={hub.permissionRequests}
            envRequests={hub.envRequests}
            catalog={catalog}
            templates={hub.workerTemplates}
            activitiesByAgent={hub.activitiesByAgent}
            sessionViews={hub.sessionViews}
            threadsByAgent={hub.threadsByAgent}
            onOpenChat={(agentId) => {
              dispatchHub({ type: "selectChatAgent", agentId })
              dispatchHub({ type: "setDisplayMode", mode: "classic" })
              dispatchHub({ type: "setActiveTab", tab: "chat" })
            }}
            onOpenSession={(sessionId) => {
              dispatchHub({ type: "openChatSession", sessionId })
              dispatchHub({ type: "setDisplayMode", mode: "classic" })
              dispatchHub({ type: "setActiveTab", tab: "chat" })
            }}
            onOpenAgentForm={(agent, template) =>
              dispatchHub({
                type: "openModal",
                modal: {
                  kind: "agentForm",
                  workspace: wsPath,
                  agent,
                  template,
                },
              })
            }
            onOpenOps={() => {
              dispatchHub({ type: "setDisplayMode", mode: "classic" })
              dispatchHub({ type: "setActiveTab", tab: "ops" })
            }}
            onOpenWorkspaceSettings={() => {
              dispatchHub({ type: "setDisplayMode", mode: "classic" })
              dispatchHub({ type: "setActiveTab", tab: "workspace" })
            }}
            onInspectSession={handleInspectSession}
            onSessionEventsLoaded={handleSessionEventsLoaded}
            onThreadsLoaded={handleThreadsLoaded}
            onCatalogUpdated={(nextCat) =>
              dispatchHub({
                type: "setWorkspaceCatalog",
                workspace: wsPath,
                catalog: nextCat,
              })
            }
            onRefresh={handleRefresh}
            onError={handleBoardError}
          />
        ) : hub.activeTab === "chat" ? (
          <HubChatView
            workspace={wsPath}
            workspaceOverview={selectedWs}
            catalog={catalog}
            agents={hub.agents}
            runs={hub.runs}
            inbox={hub.inbox}
            permissionRequests={hub.permissionRequests}
            envRequests={hub.envRequests}
            onOpenRecovery={(item) =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "sessionRecovery", item },
              })
            }
            onRefreshInbox={() => void streamRef.current?.refreshInbox()}
            onOpenWorkspaceMcp={() => {
              dispatchHub({ type: "setActiveTab", tab: "workspace" })
              dispatchHub({
                type: "setWorkspaceSection",
                section: "extensions",
              })
            }}
          />
        ) : hub.activeTab === "team" ? (
          <HubTeamView
            workspace={wsPath}
            agents={hub.agents}
            templates={hub.workerTemplates}
            onOpenChat={(agent) => {
              dispatchHub({ type: "selectChatAgent", agentId: agent.id })
              dispatchHub({ type: "setActiveTab", tab: "chat" })
            }}
            onConfigureAgent={(agent) =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "agentForm", workspace: wsPath, agent },
              })
            }
            onNewWorker={(template) =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "agentForm", workspace: wsPath, template },
              })
            }
            onError={(message) => dispatchHub({ type: "setError", message })}
          />
        ) : hub.activeTab === "work" ? (
          <HubWorkView
            workspace={wsPath}
            agents={hub.agents}
            tasks={hub.tasks}
            runs={hub.runs}
            viewTab={hub.workTab}
            onChangeViewTab={(tab) => dispatchHub({ type: "setWorkTab", tab })}
            onOpenSession={(sessionId) => {
              dispatchHub({ type: "openChatSession", sessionId })
              dispatchHub({ type: "setActiveTab", tab: "chat" })
            }}
            onError={(message) => dispatchHub({ type: "setError", message })}
          />
        ) : hub.activeTab === "triggers" ? (
          <HubTriggersView
            workspace={wsPath}
            agents={hub.agents}
            triggers={hub.triggers}
            onNewTrigger={() =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "triggerForm", workspace: wsPath },
              })
            }
            onTokenRotated={(res) =>
              dispatchHub({
                type: "setRevealedSecret",
                secret: {
                  title: "Webhook bearer / HMAC token (copy now — shown once)",
                  url: res.webhook_url,
                  token: res.webhook_token,
                },
              })
            }
            onError={(message) => dispatchHub({ type: "setError", message })}
          />
        ) : hub.activeTab === "ops" ? (
          <HubOpsView
            workspace={wsPath}
            inbox={hub.inbox}
            permissionRequests={hub.permissionRequests}
            envRequests={hub.envRequests}
            agents={hub.agents}
            runs={hub.runs}
            workspaces={hub.workspaces}
            onOpenRecovery={(item) =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "sessionRecovery", item },
              })
            }
            onRefresh={() => void streamRef.current?.refreshInbox()}
            onError={(message) => dispatchHub({ type: "setError", message })}
            onTrust={(ws) =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "trustReview", workspace: ws },
              })
            }
            onOpenSession={(sessionId) => {
              dispatchHub({ type: "openChatSession", sessionId })
              dispatchHub({ type: "setDisplayMode", mode: "classic" })
              dispatchHub({ type: "setActiveTab", tab: "chat" })
            }}
          />
        ) : (
          <HubWorkspaceView
            workspace={selectedWs}
            allWorkspaces={hub.workspaces}
            catalog={catalog}
            links={hub.workspaceLinks}
            section={hub.workspaceSection}
            onChangeSection={(section) =>
              dispatchHub({ type: "setWorkspaceSection", section })
            }
            onCatalogUpdated={(nextCat) =>
              dispatchHub({
                type: "setWorkspaceCatalog",
                workspace: wsPath,
                catalog: nextCat,
              })
            }
            onOpenTrust={() =>
              dispatchHub({
                type: "openModal",
                modal: { kind: "trustReview", workspace: selectedWs },
              })
            }
            onRefresh={() => void streamRef.current?.bootstrap()}
            onError={(message) => dispatchHub({ type: "setError", message })}
          />
        )}
      </div>

      <AttentionDrawer
        open={hub.attentionOpen}
        items={attention}
        filter={hub.attentionFilter}
        workspace={wsPath}
        onFilterChange={(filter) =>
          dispatchHub({ type: "setAttentionFilter", filter })
        }
        onClose={() => dispatchHub({ type: "toggleAttention", open: false })}
        onOpenRecovery={handleAttentionRecovery}
        recoveryItems={recoveryItems}
        busyKeys={busyKeys}
        errorByKey={errorByKey}
        envDraftByKey={envDraftByKey}
        onEnvDraftChange={(key, value) =>
          setEnvDraftByKey((prev) => ({ ...prev, [key]: value }))
        }
        onApprove={handleAttentionApprove}
        onAllowSession={handleAttentionAllowSession}
        onDecline={handleAttentionDecline}
        onProvideEnv={handleAttentionProvideEnv}
        onTrust={handleAttentionTrust}
        onOpenSession={handleAttentionOpenSession}
      />

      <CreateWorkspaceWizard
        open={hub.activeModal?.kind === "createWorkspace"}
        providers={hub.hubProviders}
        onCreated={(ws) => {
          dispatchHub({ type: "selectWorkspace", workspace: ws.workspace })
          void streamRef.current?.bootstrap()
        }}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      <RegisterWorkspaceDialog
        open={hub.activeModal?.kind === "registerWorkspace"}
        onRegistered={(ws) => {
          dispatchHub({ type: "selectWorkspace", workspace: ws.workspace })
          void streamRef.current?.bootstrap()
        }}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      <HubProvidersDialog
        open={hub.activeModal?.kind === "providers"}
        initialProviderId={
          hub.activeModal?.kind === "providers"
            ? hub.activeModal.providerId
            : undefined
        }
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      {wsPath && (
        <>
          <AgentFormDialog
            open={hub.activeModal?.kind === "agentForm"}
            workspace={wsPath}
            editingAgent={
              hub.activeModal?.kind === "agentForm"
                ? hub.activeModal.agent
                : undefined
            }
            template={
              hub.activeModal?.kind === "agentForm"
                ? hub.activeModal.template
                : undefined
            }
            catalog={catalog}
            providers={hub.hubProviders}
            onSaved={() => void streamRef.current?.bootstrap()}
            onClose={() => dispatchHub({ type: "closeModal" })}
          />

          <TriggerFormDialog
            open={hub.activeModal?.kind === "triggerForm"}
            agents={hub.agents.filter((a) => a.workspace === wsPath)}
            defaultAgentId={
              hub.activeModal?.kind === "triggerForm"
                ? hub.activeModal.defaultAgentId
                : undefined
            }
            onCreated={(created) => {
              if (created.webhook_token) {
                dispatchHub({
                  type: "setRevealedSecret",
                  secret: {
                    title: "New webhook secret (copy now — shown once)",
                    url: created.webhook_url ?? undefined,
                    token: created.webhook_token,
                  },
                })
              }
              void streamRef.current?.bootstrap()
            }}
            onClose={() => dispatchHub({ type: "closeModal" })}
          />
        </>
      )}

      <TrustReviewDialog
        open={hub.activeModal?.kind === "trustReview"}
        workspace={
          hub.activeModal?.kind === "trustReview"
            ? hub.activeModal.workspace
            : null
        }
        onTrusted={() => void streamRef.current?.bootstrap()}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      <SessionRecoveryDialog
        open={hub.activeModal?.kind === "sessionRecovery"}
        item={
          hub.activeModal?.kind === "sessionRecovery"
            ? hub.activeModal.item
            : null
        }
        onResolved={() => void streamRef.current?.refreshInbox()}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      {wsPath && (
        <HubNotificationsDialog
          open={hub.activeModal?.kind === "notifications"}
          workspace={wsPath}
          notifications={hub.notifications}
          onClose={() => dispatchHub({ type: "closeModal" })}
        />
      )}
    </div>
  )
}
