import {
  Alert02Icon,
  BellIcon,
  Copy01Icon,
  Key01Icon,
  Layers01Icon,
  ListIcon,
  RefreshIcon,
  ShieldCheckIcon,
  SparklesIcon,
  WorkflowSquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useCallback, useEffect, useMemo, useRef } from "react"

import type { InboxItemDto } from "@/protocol/generated"
import type { HubSessionEventsResponse } from "@/protocol/generated/HubSessionEventsResponse.ts"
import type { HubThreadSummaryDto } from "@/protocol/generated/HubThreadSummaryDto.ts"

import { EmptyState } from "@/components/empty-state.tsx"
import { ErrorBanner } from "@/components/error-banner.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { basename } from "@/lib/path.ts"
import { cn } from "@/lib/utils.ts"
import {
  type AttentionItem,
  buildAttention,
  workspaceNeedsTrust,
} from "@/state/hub-attention.ts"
import { countPendingRequests, type HubTab } from "@/state/hub-reducer.ts"
import { useHubStore } from "@/state/hub-store.ts"
import * as hubApi from "@/transport/hub-api.ts"
import { HubStreamManager } from "@/transport/hub-sse.ts"

import { HubChatView } from "./chat/hub-chat-view.tsx"
import { HubFlowBoard } from "./flow/hub-flow-board.tsx"
import { HubWorkspaceRail } from "./hub-workspace-rail.tsx"
import { HubInspector } from "./inspector/hub-inspector.tsx"
import { AgentFormDialog } from "./modals/agent-form-dialog.tsx"
import {
  CreateWorkspaceWizard,
  RegisterWorkspaceDialog,
} from "./modals/create-workspace-wizard.tsx"
import { HubApprovalDialog } from "./modals/hub-approval-dialog.tsx"
import { HubNotificationsDialog } from "./modals/hub-notifications-dialog.tsx"
import { HubProvidersDialog } from "./modals/hub-providers-dialog.tsx"
import { HubQuestionDialog } from "./modals/hub-question-dialog.tsx"
import { SessionRecoveryDialog } from "./modals/session-recovery-dialog.tsx"
import { TriggerFormDialog } from "./modals/trigger-form-dialog.tsx"
import { TrustReviewDialog } from "./modals/trust-review-dialog.tsx"
import { HubOpsView } from "./ops/hub-ops-view.tsx"
import { HubTeamView } from "./team/hub-team-view.tsx"
import { HubTriggersView } from "./triggers/hub-triggers-view.tsx"
import { useAttentionActions } from "./use-attention-actions.ts"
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

  const refreshInbox = useCallback(
    () => streamRef.current?.refreshInbox() ?? Promise.resolve(),
    [],
  )

  const handleRefresh = useCallback(
    () => streamRef.current?.bootstrap() ?? Promise.resolve(),
    [],
  )

  const handleBoardError = useCallback(
    (message: string) => dispatchHub({ type: "setError", message }),
    [dispatchHub],
  )

  const attentionActions = useAttentionActions({
    items: attention,
    scopeKey: wsPath,
    onRefresh: refreshInbox,
    onRefreshRuns: handleRefresh,
    onError: handleBoardError,
  })
  const {
    busyKeys,
    errorByKey,
    envDraftByKey,
    onEnvDraftChange,
    onApprove: handleAttentionApprove,
    onAllowSession: handleAttentionAllowSession,
    onDecline: handleAttentionDecline,
    onProvideEnv: handleAttentionProvideEnv,
    onDismiss: handleAttentionDismiss,
  } = attentionActions

  const handleAttentionTrust = useCallback(
    (item: AttentionItem) => {
      const target = hub.workspaces.find(
        (ws) => ws.workspace === item.workspace,
      )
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
      dispatchHub({ type: "toggleAttention", open: false })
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

  const handleOpenQuestion = useCallback(
    (item: InboxItemDto) =>
      dispatchHub({
        type: "openModal",
        modal: { kind: "question", item },
      }),
    [dispatchHub],
  )

  const handleOpenApproval = useCallback(
    (item: InboxItemDto) =>
      dispatchHub({
        type: "openModal",
        modal: { kind: "approval", item },
      }),
    [dispatchHub],
  )

  const handleAttentionInspectApproval = useCallback(
    (item: AttentionItem) => {
      const match = hub.inbox.find(
        (candidate) =>
          candidate.session_id === item.sessionId &&
          candidate.request_id === item.requestId &&
          candidate.kind === "approval" &&
          !candidate.stale &&
          !candidate.interrupted,
      )
      if (match) handleOpenApproval(match)
    },
    [handleOpenApproval, hub.inbox],
  )

  const handleAttentionAnswer = useCallback(
    (item: AttentionItem) => {
      const match = hub.inbox.find(
        (candidate) =>
          candidate.session_id === item.sessionId &&
          candidate.request_id === item.requestId,
      )
      if (item.sessionId) {
        handleAttentionOpenSession(item)
      }
      if (match) {
        if (match.stale || match.interrupted) {
          handleAttentionRecovery(match)
        } else {
          handleOpenQuestion(match)
        }
      }
    },
    [
      handleAttentionOpenSession,
      handleAttentionRecovery,
      handleOpenQuestion,
      hub.inbox,
    ],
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

  const trustModalTarget =
    hub.activeModal?.kind === "trustReview" ? hub.activeModal.workspace : null
  const trustReviewWorkspace = trustModalTarget
    ? (hub.workspaces.find((w) => w.workspace === trustModalTarget.workspace) ??
      trustModalTarget)
    : null

  const activeApprovalItem = useMemo(() => {
    if (hub.activeModal?.kind !== "approval") return null
    const target = hub.activeModal.item
    return (
      hub.inbox.find(
        (candidate) =>
          candidate.session_id === target.session_id &&
          candidate.request_id === target.request_id &&
          candidate.kind === "approval" &&
          !candidate.stale &&
          !candidate.interrupted,
      ) ?? null
    )
  }, [hub.activeModal, hub.inbox])

  const activeQuestionItem = useMemo(() => {
    if (hub.activeModal?.kind !== "question") return null
    const target = hub.activeModal.item
    return (
      hub.inbox.find(
        (candidate) =>
          candidate.session_id === target.session_id &&
          candidate.request_id === target.request_id &&
          candidate.kind === "question" &&
          !candidate.stale &&
          !candidate.interrupted,
      ) ?? null
    )
  }, [hub.activeModal, hub.inbox])

  const activeRecoveryItem = useMemo(() => {
    if (hub.activeModal?.kind !== "sessionRecovery") return null
    const target = hub.activeModal.item
    return (
      hub.inbox.find(
        (candidate) =>
          candidate.session_id === target.session_id &&
          candidate.request_id === target.request_id &&
          (candidate.stale || candidate.interrupted),
      ) ?? null
    )
  }, [hub.activeModal, hub.inbox])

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
        <header className="border-border bg-card relative z-10 shrink-0 border-b">
          {hub.runs.some((r) => r.state === "running") && (
            <span
              aria-hidden="true"
              className="bg-accent-soft absolute inset-x-0 bottom-0 h-px overflow-hidden"
            >
              <span className="bg-primary/70 sheen block h-full w-full" />
            </span>
          )}
          <div className="flex min-h-11 flex-wrap items-center gap-2 px-3 py-1.5 text-xs">
            <div className="flex min-w-0 items-center gap-2">
              <span className="border-primary/20 bg-primary/10 text-primary flex size-6 shrink-0 items-center justify-center rounded-md border">
                <HugeiconsIcon
                  icon={Layers01Icon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
              </span>
              <span
                className="text-foreground max-w-36 truncate text-xs font-semibold tracking-tight"
                title={selectedWs?.workspace}
              >
                {selectedWs ? basename(selectedWs.workspace) : "Hub"}
              </span>
            </div>

            <div
              role="group"
              aria-label="Hub display"
              className="flex items-center"
            >
              <SegmentedControl
                ariaLabel="Hub display mode"
                value={hub.displayMode}
                onChange={(mode) =>
                  dispatchHub({ type: "setDisplayMode", mode })
                }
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
              className="ml-auto flex shrink-0 items-center gap-1"
            >
              <Button
                type="button"
                size="xs"
                variant={attention.length > 0 ? "default" : "ghost"}
                aria-label={
                  attention.length > 0
                    ? `Needs attention: ${attention.length} pending`
                    : "Needs attention: none pending"
                }
                aria-expanded={hub.inspectorOpen && hub.attentionExpanded}
                onClick={() =>
                  dispatchHub({
                    type: "toggleAttention",
                    open: !(hub.inspectorOpen && hub.attentionExpanded),
                  })
                }
                className="rounded-md"
              >
                <HugeiconsIcon
                  icon={Alert02Icon}
                  strokeWidth={2}
                  className={cn(
                    "size-3",
                    attention.length > 0 ? undefined : "text-muted-foreground",
                  )}
                  aria-hidden="true"
                />
                <span className="hidden xl:inline">Attention</span>
                {attention.length > 0 && (
                  <span className="font-mono font-semibold tabular-nums">
                    {attention.length > 99 ? "99+" : attention.length}
                  </span>
                )}
              </Button>
              {selectedWs &&
                (() => {
                  const trustWarn = workspaceNeedsTrust(selectedWs)
                  return (
                    <Button
                      type="button"
                      size="xs"
                      variant={trustWarn ? "outline" : "ghost"}
                      aria-label="Trust"
                      className={cn(
                        "rounded-md",
                        trustWarn && "border-warning/40 text-warning",
                      )}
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
                        className={cn(
                          "size-3",
                          trustWarn ? "text-warning" : "text-muted-foreground",
                        )}
                        aria-hidden="true"
                      />
                      <span className="hidden xl:inline">Trust</span>
                    </Button>
                  )
                })()}
              {selectedWs && (
                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  aria-label="Workspace brain"
                  className="rounded-md"
                  onClick={() => {
                    dispatchHub({ type: "setDisplayMode", mode: "classic" })
                    dispatchHub({ type: "setActiveTab", tab: "workspace" })
                    dispatchHub({
                      type: "setWorkspaceSection",
                      section: "brain",
                    })
                  }}
                >
                  <HugeiconsIcon
                    icon={SparklesIcon}
                    strokeWidth={2}
                    className="text-muted-foreground size-3"
                    aria-hidden="true"
                  />
                  <span className="hidden xl:inline">Brain</span>
                </Button>
              )}
              <Button
                type="button"
                size="xs"
                variant="ghost"
                aria-label="Hub Vault"
                className="rounded-md"
                onClick={() =>
                  dispatchHub({
                    type: "openModal",
                    modal: { kind: "providers" },
                  })
                }
              >
                <HugeiconsIcon
                  icon={Key01Icon}
                  strokeWidth={2}
                  className="text-muted-foreground size-3"
                  aria-hidden="true"
                />
                <span className="hidden xl:inline">Hub Vault</span>
              </Button>
              {wsPath &&
                (unreadNotifCount > 0 ? (
                  <Button
                    type="button"
                    size="xs"
                    variant="ghost"
                    aria-label="Notifications"
                    title={`${unreadNotifCount} unread notifications`}
                    className="border-warning/30 bg-status-warning-bg text-warning text-2xs rounded-md border px-1.5 font-mono font-semibold tabular-nums hover:brightness-110"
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
        </header>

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
            <code className="border-hairline bg-background text-2xs rounded-md border px-2 py-0.5 font-mono">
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
            attention={attentionActions}
            onInspectApproval={handleAttentionInspectApproval}
            onAnswerQuestion={handleAttentionAnswer}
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
            agents={hub.agents}
            runs={hub.runs}
            inbox={hub.inbox}
            permissionRequests={hub.permissionRequests}
            envRequests={hub.envRequests}
            onRefreshInbox={refreshInbox}
            onRefreshHub={handleRefresh}
            onOpenWorkspaceBrain={() => {
              dispatchHub({ type: "setDisplayMode", mode: "classic" })
              dispatchHub({ type: "setActiveTab", tab: "workspace" })
              dispatchHub({
                type: "setWorkspaceSection",
                section: "brain",
              })
            }}
          />
        ) : hub.activeTab === "team" ? (
          <HubTeamView
            workspace={wsPath}
            agents={hub.agents}
            templates={hub.workerTemplates}
            activitiesByAgent={hub.activitiesByAgent}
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
            onRefresh={handleRefresh}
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
            sharedActions={attentionActions}
            onInspectApproval={handleOpenApproval}
            onAnswerQuestion={handleOpenQuestion}
            onRefresh={refreshInbox}
            onRefreshRuns={handleRefresh}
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
            providers={hub.hubProviders}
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
            onProvidersLoaded={(providers) =>
              dispatchHub({ type: "setHubProviders", providers })
            }
            onOpenProviders={() =>
              dispatchHub({ type: "openModal", modal: { kind: "providers" } })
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

      {wsPath && (
        <HubInspector
          open={hub.inspectorOpen}
          workspace={wsPath}
          catalog={catalog}
          attentionItems={attention}
          attentionFilter={hub.attentionFilter}
          attentionExpanded={hub.attentionExpanded}
          onAttentionExpandedChange={(open) =>
            dispatchHub({ type: "toggleAttentionExpanded", open })
          }
          onAttentionFilterChange={(filter) =>
            dispatchHub({ type: "setAttentionFilter", filter })
          }
          recoveryItems={recoveryItems}
          busyKeys={busyKeys}
          errorByKey={errorByKey}
          envDraftByKey={envDraftByKey}
          onEnvDraftChange={onEnvDraftChange}
          onOpenRecovery={handleAttentionRecovery}
          onApprove={handleAttentionApprove}
          onAllowSession={handleAttentionAllowSession}
          onDecline={handleAttentionDecline}
          onInspectApproval={handleAttentionInspectApproval}
          onProvideEnv={handleAttentionProvideEnv}
          onAnswer={handleAttentionAnswer}
          onTrust={handleAttentionTrust}
          onOpenSession={handleAttentionOpenSession}
          onDismiss={handleAttentionDismiss}
          mcpOAuthPending={hub.mcpOAuthPending}
          onMcpOAuthPending={(entry) =>
            dispatchHub({
              type: "applyHubEvent",
              event: {
                type: "mcp_oauth_pending",
                data: {
                  workspace: entry.workspace,
                  server: entry.server,
                  authorize_url: entry.authorize_url,
                  callback_url: entry.callback_url,
                  state: entry.state,
                },
              },
            })
          }
          onMcpOAuthCleared={(workspace, server) =>
            dispatchHub({ type: "clearMcpOAuthPending", workspace, server })
          }
          onCatalogUpdated={(nextCat) =>
            dispatchHub({
              type: "setWorkspaceCatalog",
              workspace: wsPath,
              catalog: nextCat,
            })
          }
          onOpenWorkspaceMcp={() => {
            dispatchHub({ type: "setDisplayMode", mode: "classic" })
            dispatchHub({ type: "setActiveTab", tab: "workspace" })
            dispatchHub({
              type: "setWorkspaceSection",
              section: "integrations",
            })
          }}
          onOpenWorkspaceBrain={() => {
            dispatchHub({ type: "setDisplayMode", mode: "classic" })
            dispatchHub({ type: "setActiveTab", tab: "workspace" })
            dispatchHub({
              type: "setWorkspaceSection",
              section: "brain",
            })
          }}
          onRefresh={() => void streamRef.current?.bootstrap()}
          onClose={() => dispatchHub({ type: "toggleInspector", open: false })}
        />
      )}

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
        open={trustReviewWorkspace !== null}
        workspace={trustReviewWorkspace}
        onTrusted={(updated) => {
          dispatchHub({ type: "upsertWorkspace", workspace: updated })
          void streamRef.current?.bootstrap()
        }}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      <HubApprovalDialog
        open={activeApprovalItem !== null}
        item={activeApprovalItem}
        onResolved={refreshInbox}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      <HubQuestionDialog
        open={activeQuestionItem !== null}
        item={activeQuestionItem}
        onResolved={refreshInbox}
        onClose={() => dispatchHub({ type: "closeModal" })}
      />

      <SessionRecoveryDialog
        open={activeRecoveryItem !== null}
        item={activeRecoveryItem}
        onResolved={refreshInbox}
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
