import {
  ActivityIcon,
  Add01Icon,
  BotIcon,
  Cancel01Icon,
  ChevronDownIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  ShieldCheckIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useCallback, useEffect, useMemo, useState } from "react"

import type {
  ApprovalModeDto,
  EffortDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  HubThreadSummaryDto,
  InboxItemDto,
  PromptAttachmentDto,
  WorkspaceCatalogDto,
  WorkspaceMcpAuthStatus,
  WorkspaceOverviewDto,
} from "@/protocol/generated"
import type { HubSessionViewState } from "@/state/hub-reducer.ts"
import type { SessionTabState } from "@/state/transcript-reducer.ts"

import { AttentionItemCard } from "@/components/attention-item.tsx"
import { ComposerControls } from "@/components/composer-controls.tsx"
import { Composer } from "@/components/composer.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { McpOAuthPrompt } from "@/components/mcp-oauth-prompt.tsx"
import { SharedModelPickerDialog } from "@/components/model-picker-dialog.tsx"
import { SessionDiagnoseStats } from "@/components/session-diagnose-stats.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import {
  clearSessionScrollPosition,
  TranscriptScroll,
} from "@/components/transcript-scroll.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible.tsx"
import { Input } from "@/components/ui/input.tsx"
import { DirBrowserDialog } from "@/features/hub/modals/dir-browser-dialog.tsx"
import { RemoveSessionDialog } from "@/features/hub/modals/remove-session-dialog.tsx"
import { useAttentionActions } from "@/features/hub/use-attention-actions.ts"
import { collectPromptAttachments } from "@/lib/mentions.ts"
import { cn } from "@/lib/utils.ts"
import { buildAttention } from "@/state/hub-attention.ts"
import { useHubStore } from "@/state/hub-store.ts"
import * as hubApi from "@/transport/hub-api.ts"

import { type AgentChatStatus, buildAgentRoster } from "./agent-roster.ts"

const PILL_DOT: Record<AgentChatStatus, string> = {
  idle: "bg-muted-foreground/70",
  running: "bg-success animate-pulse",
  blocked: "bg-warning",
  paused: "bg-warning/70",
  error: "bg-destructive",
}

const MODE_ORDER: ReadonlyArray<ApprovalModeDto> = ["ask", "auto", "plan"]

function asApprovalMode(
  raw: string | null | undefined,
  fallback: ApprovalModeDto,
): ApprovalModeDto {
  if (raw === "ask" || raw === "auto" || raw === "plan") return raw
  return fallback
}

function asEffort(raw: string | null | undefined): EffortDto | null {
  if (
    raw === "low" ||
    raw === "medium" ||
    raw === "high" ||
    raw === "extrahigh" ||
    raw === "max"
  ) {
    return raw
  }
  return null
}

export interface HubChatViewProps {
  workspace: string
  workspaceOverview?: WorkspaceOverviewDto | null
  catalog?: WorkspaceCatalogDto | null
  agents: ReadonlyArray<HubAgentDto>
  runs: ReadonlyArray<HubRunDto>
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
  onOpenRecovery: (item: InboxItemDto) => void
  onRefreshInbox: () => void
  onRefreshHub?: () => void
  onOpenWorkspaceMcp?: () => void
  onOpenWorkspaceBrain?: () => void
}

function mcpAuthTone(status: WorkspaceMcpAuthStatus) {
  if (status === "authenticated" || status === "ready")
    return "success" as const
  if (status === "needs_auth") return "warning" as const
  if (status === "failed") return "destructive" as const
  return "secondary" as const
}

function mcpAuthLabel(status: WorkspaceMcpAuthStatus): string {
  if (status === "needs_auth") return "needs auth"
  if (status === "authenticated") return "authed"
  return status
}

function toTranscriptTab(
  view: HubSessionViewState | null,
): SessionTabState | null {
  if (!view) return null
  return {
    entries: view.entries,
    entriesVersion: view.entriesVersion,
    hydrated: true,
    streamingItemId:
      view.streamingText || view.streamingReasoning ? "hub-stream" : null,
    streamingText: view.streamingText,
    streamingReasoning: view.streamingReasoning,
    pendingApprovals: [],
    pendingQuestions: [],
    usage: view.usage,
    metrics: view.metrics,
    context: view.context,
    loopState: view.loopState,
    expandedDigests: view.expandedDigests,
    expandedTools: view.expandedTools,
    expandedReasoning: view.expandedReasoning,
    expandedErrors: view.expandedErrors,
    expandedSubagents: view.expandedSubagents,
    unread: false,
  }
}

export function HubChatView({
  workspace,
  workspaceOverview,
  catalog,
  agents,
  runs,
  inbox,
  permissionRequests,
  envRequests,
  onOpenRecovery,
  onRefreshInbox,
  onRefreshHub,
  onOpenWorkspaceMcp,
  onOpenWorkspaceBrain,
}: HubChatViewProps) {
  const hub = useHubStore((s) => s.hub)
  const dispatchHub = useHubStore((s) => s.dispatch)

  const [deleteThreadId, setDeleteThreadId] = useState<string | null>(null)
  const [savedSummaryBanner, setSavedSummaryBanner] = useState<{
    summary: string
    usedFallback: boolean
  } | null>(null)
  const [editingQueueRun, setEditingQueueRun] = useState<HubRunDto | null>(null)
  const [editingQueuePrompt, setEditingQueuePrompt] = useState("")
  const [mcpBusyServer, setMcpBusyServer] = useState<string | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const [creatingThread, setCreatingThread] = useState(false)
  const [modelPickerOpen, setModelPickerOpen] = useState(false)
  const [dirBrowserOpen, setDirBrowserOpen] = useState(false)
  const [diagnoseOpen, setDiagnoseOpen] = useState(true)
  const [submitScrollSeq, setSubmitScrollSeq] = useState(0)

  const roster = useMemo(
    () =>
      buildAgentRoster({
        workspace,
        agents,
        runs,
        activitiesByAgent: hub.activitiesByAgent,
        inbox,
        permissionRequests,
        envRequests,
      }),
    [
      workspace,
      agents,
      runs,
      hub.activitiesByAgent,
      inbox,
      permissionRequests,
      envRequests,
    ],
  )

  const selectedEntry =
    roster.find((entry) => entry.agent.id === hub.activeChatAgentId) ??
    roster[0] ??
    null
  const selectedAgent = selectedEntry?.agent ?? null
  const selectedAgentId = selectedAgent?.id ?? ""

  useEffect(() => {
    if (!selectedAgentId) return
    if (!hub.activeChatAgentId && hub.activeChatSessionId) return
    if (hub.activeChatAgentId !== selectedAgentId) {
      dispatchHub({ type: "selectChatAgent", agentId: selectedAgentId })
    }
  }, [
    selectedAgentId,
    hub.activeChatAgentId,
    hub.activeChatSessionId,
    dispatchHub,
  ])

  useEffect(() => {
    if (!selectedAgentId) return
    let cancelled = false
    void hubApi
      .fetchAgentThreads(selectedAgentId)
      .then((res) => {
        if (cancelled) return
        dispatchHub({
          type: "setAgentThreads",
          agentId: selectedAgentId,
          threads: res.threads,
        })
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [selectedAgentId, dispatchHub])

  const activeSessionId = hub.activeChatSessionId
  const activeView = activeSessionId
    ? (hub.sessionViews[activeSessionId] ?? null)
    : null
  const transcriptTab = useMemo(() => toTranscriptTab(activeView), [activeView])
  const activeThreads: ReadonlyArray<HubThreadSummaryDto> = selectedAgentId
    ? (hub.threadsByAgent[selectedAgentId] ?? [])
    : []
  const isOrchestrator = selectedAgent?.role === "orchestrator"

  const effectiveProvider =
    activeView?.provider ??
    selectedAgent?.provider ??
    workspaceOverview?.default_provider ??
    null
  const effectiveModel =
    activeView?.model ??
    selectedAgent?.model ??
    workspaceOverview?.default_model ??
    null
  const effectiveTemperature =
    activeView?.temperature ??
    selectedAgent?.temperature ??
    workspaceOverview?.default_temperature ??
    null
  const effectiveEffort =
    activeView?.effort ??
    asEffort(selectedAgent?.effort) ??
    asEffort(workspaceOverview?.default_effort)
  const effectiveMode: ApprovalModeDto = isOrchestrator
    ? "auto"
    : (activeView?.approvalMode ??
      asApprovalMode(selectedAgent?.approval_mode, "ask"))

  const ensureHubProviders = useCallback(async () => {
    if (hub.hubProviders) return hub.hubProviders
    const providers = await hubApi.fetchHubProviders()
    dispatchHub({ type: "setHubProviders", providers })
    return providers
  }, [hub.hubProviders, dispatchHub])

  const loadHubProviders = useCallback(async () => {
    const providers = await hubApi.fetchHubProviders()
    dispatchHub({ type: "setHubProviders", providers })
    return providers
  }, [dispatchHub])

  useEffect(() => {
    void ensureHubProviders().catch(() => {})
  }, [ensureHubProviders])

  useEffect(() => {
    if (!workspace) return
    void hubApi
      .fetchHubWorkspaceFiles(workspace)
      .then((res) =>
        dispatchHub({
          type: "setWorkspaceFiles",
          workspace,
          files: res.files,
          dirs: res.dirs ?? [],
        }),
      )
      .catch(() => {})
  }, [workspace, dispatchHub])

  const handleSelectModel = async (provider: string, model: string) => {
    if (!activeSessionId) return
    dispatchHub({
      type: "patchSessionConfig",
      sessionId: activeSessionId,
      patch: { provider, model },
    })
    try {
      await hubApi.setHubSessionModel(activeSessionId, { provider, model })
    } catch (err) {
      dispatchHub({
        type: "setError",
        message: err instanceof Error ? err.message : "Failed to switch model",
      })
    }
  }

  const handleChangeTemperature = async (temperature: number | null) => {
    if (!activeSessionId) return
    dispatchHub({
      type: "patchSessionConfig",
      sessionId: activeSessionId,
      patch: { temperature },
    })
    try {
      await hubApi.setHubSessionSampling(activeSessionId, { temperature })
    } catch (err) {
      dispatchHub({
        type: "setError",
        message:
          err instanceof Error ? err.message : "Failed to update temperature",
      })
    }
  }

  const handleChangeEffort = async (effort: EffortDto | null) => {
    if (!activeSessionId) return
    dispatchHub({
      type: "patchSessionConfig",
      sessionId: activeSessionId,
      patch: { effort },
    })
    try {
      await hubApi.setHubSessionSampling(activeSessionId, { effort })
    } catch (err) {
      dispatchHub({
        type: "setError",
        message: err instanceof Error ? err.message : "Failed to update effort",
      })
    }
  }

  const handleCycleMode = async () => {
    if (!activeSessionId || isOrchestrator) return
    const idx = MODE_ORDER.indexOf(effectiveMode)
    const nextMode = MODE_ORDER[(idx + 1) % MODE_ORDER.length]
    dispatchHub({
      type: "patchSessionConfig",
      sessionId: activeSessionId,
      patch: { approvalMode: nextMode },
    })
    try {
      await hubApi.setHubSessionMode(activeSessionId, { mode: nextMode })
    } catch (err) {
      dispatchHub({
        type: "setError",
        message:
          err instanceof Error ? err.message : "Failed to update approval mode",
      })
    }
  }

  useEffect(() => {
    if (!activeSessionId) return
    let cancelled = false
    void hubApi
      .fetchHubSessionEvents(activeSessionId, null, 100)
      .then((response) => {
        if (cancelled) return
        dispatchHub({ type: "applySessionEvents", response, mode: "replace" })
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [activeSessionId, dispatchHub])

  const queuedRuns = useMemo(
    () =>
      runs.filter(
        (r) =>
          r.state === "queued" &&
          r.origin === "manual" &&
          !r.parent_run_id &&
          !r.task_id &&
          (activeSessionId
            ? r.session_id === activeSessionId
            : r.agent_id === selectedAgentId),
      ),
    [runs, activeSessionId, selectedAgentId],
  )

  const attentionItems = useMemo(
    () =>
      buildAttention(
        {
          inbox,
          permissionRequests,
          envRequests,
          runs,
          agents,
          workspaces: [],
        },
        workspace,
      ),
    [agents, envRequests, inbox, permissionRequests, runs, workspace],
  )
  const requestCount = attentionItems.length

  const reportHubError = useCallback(
    (err: unknown, fallback: string) => {
      dispatchHub({
        type: "setError",
        message: err instanceof Error ? err.message : fallback,
      })
    },
    [dispatchHub],
  )

  const handleAttentionError = useCallback(
    (message: string) => dispatchHub({ type: "setError", message }),
    [dispatchHub],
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
    items: attentionItems,
    scopeKey: workspace,
    onRefresh: onRefreshInbox,
    onRefreshRuns: onRefreshHub,
    onError: handleAttentionError,
  })

  const draftKey =
    activeSessionId ?? (selectedAgentId ? `__agent__:${selectedAgentId}` : null)
  const draft = draftKey ? (hub.draftsBySession[draftKey] ?? "") : ""
  const attachments: ReadonlyArray<PromptAttachmentDto> = draftKey
    ? (hub.attachmentsBySession[draftKey] ?? [])
    : []
  const wsFiles = hub.workspaceFilesByWorkspace[workspace] ?? {
    files: [],
    dirs: [],
  }
  const wsDirs = useMemo(() => {
    const ext =
      hub.catalogByWorkspace[workspace]?.external_dirs.map((d) => d.path) ?? []
    if (ext.length === 0) return wsFiles.dirs
    return Array.from(new Set([...wsFiles.dirs, ...ext]))
  }, [hub.catalogByWorkspace, workspace, wsFiles.dirs])

  const isBusy = Boolean(
    activeView?.status === "running" ||
    activeView?.status === "waitingApproval" ||
    activeView?.status === "waitingQuestion" ||
    (activeSessionId &&
      runs.some(
        (r) => r.session_id === activeSessionId && r.state === "running",
      )),
  )

  const handleLoadEarlier = () => {
    if (
      !activeSessionId ||
      !activeView?.hasMore ||
      activeView.nextBefore == null
    )
      return
    void hubApi
      .fetchHubSessionEvents(activeSessionId, activeView.nextBefore, 50)
      .then((response) =>
        dispatchHub({ type: "applySessionEvents", response, mode: "prepend" }),
      )
      .catch((err) =>
        dispatchHub({
          type: "setError",
          message:
            err instanceof Error
              ? err.message
              : "Failed to load earlier events",
        }),
      )
  }

  const handleSubmit = async (text: string) => {
    const trimmed = text.trim()
    const mergedAttachments = collectPromptAttachments(
      trimmed,
      wsFiles.files,
      wsDirs,
      attachments,
    )
    if ((!trimmed && mergedAttachments.length === 0) || submitting) return
    setSubmitScrollSeq((n) => n + 1)
    setSubmitting(true)
    const prevDraft = draft
    const prevAttachments = [...attachments]
    if (draftKey) {
      dispatchHub({ type: "setDraft", sessionId: draftKey, text: "" })
      dispatchHub({ type: "clearAttachments", sessionId: draftKey })
    }
    try {
      if (activeSessionId) {
        await hubApi.submitHubSessionPrompt(
          activeSessionId,
          trimmed,
          mergedAttachments,
        )
        const resp = await hubApi.fetchHubSessionEvents(
          activeSessionId,
          null,
          100,
        )
        dispatchHub({
          type: "applySessionEvents",
          response: resp,
          mode: "replace",
        })
      } else if (selectedAgentId) {
        const started = await hubApi.runHubAgent(selectedAgentId, {
          prompt: trimmed,
          new_thread: true,
          ...(mergedAttachments.length > 0
            ? { attachments: mergedAttachments }
            : {}),
        })
        dispatchHub({
          type: "openChatSession",
          sessionId: started.session_id,
          agentId: selectedAgentId,
        })
        const threads = await hubApi.fetchAgentThreads(selectedAgentId)
        dispatchHub({
          type: "setAgentThreads",
          agentId: selectedAgentId,
          threads: threads.threads,
        })
      }
    } catch (err) {
      if (draftKey) {
        dispatchHub({ type: "setDraft", sessionId: draftKey, text: prevDraft })
        if (prevAttachments.length > 0) {
          dispatchHub({
            type: "setAttachments",
            sessionId: draftKey,
            attachments: prevAttachments,
          })
        }
      }
      dispatchHub({
        type: "setError",
        message:
          err instanceof Error ? err.message : "Failed to send Hub prompt",
      })
    } finally {
      setSubmitting(false)
    }
  }

  const handleStartNewThread = async () => {
    if (!selectedAgentId || creatingThread) return
    setCreatingThread(true)
    setSubmitScrollSeq((n) => n + 1)
    try {
      const started = await hubApi.runHubAgent(selectedAgentId, {
        prompt: "Start a fresh session thread and summarize readiness.",
        new_thread: true,
      })
      dispatchHub({
        type: "openChatSession",
        sessionId: started.session_id,
        agentId: selectedAgentId,
      })
      const threads = await hubApi.fetchAgentThreads(selectedAgentId)
      dispatchHub({
        type: "setAgentThreads",
        agentId: selectedAgentId,
        threads: threads.threads,
      })
    } catch (err) {
      reportHubError(err, "Failed to create thread")
    } finally {
      setCreatingThread(false)
    }
  }

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="border-border bg-background/95 border-b backdrop-blur-sm">
          {roster.length > 0 && (
            <div
              role="region"
              aria-label="Quick agent switch"
              className={cn(
                "border-border/60 flex items-center gap-1 overflow-x-auto border-b px-3 py-1.5 text-xs sm:px-5",
                hub.railOpen && "lg:hidden",
              )}
            >
              {roster.map(({ agent, status, pendingCount }) => {
                const selected = agent.id === selectedAgentId
                const isCeo = agent.role === "orchestrator"
                return (
                  <button
                    key={agent.id}
                    type="button"
                    aria-label={`Switch chat to ${agent.name}`}
                    aria-pressed={selected}
                    onClick={() =>
                      dispatchHub({
                        type: "selectChatAgent",
                        agentId: agent.id,
                      })
                    }
                    className={cn(
                      "inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 transition-colors",
                      selected
                        ? "border-primary/50 bg-surface-active text-foreground shadow-2xs"
                        : "border-border/60 bg-card/60 text-muted-foreground hover:bg-surface-hover hover:text-foreground",
                    )}
                  >
                    <HugeiconsIcon
                      icon={isCeo ? ShieldCheckIcon : BotIcon}
                      strokeWidth={2}
                      className={cn(
                        "size-3 shrink-0",
                        isCeo ? "text-primary" : "text-muted-foreground",
                      )}
                      aria-hidden="true"
                    />
                    <span className="max-w-28 truncate font-medium">
                      {agent.name}
                    </span>
                    {pendingCount > 0 && (
                      <Badge
                        variant="outline"
                        className="border-warning/40 bg-status-warning-bg text-warning text-3xs px-1 py-0 font-mono"
                      >
                        {pendingCount}
                      </Badge>
                    )}
                    <span
                      className={cn(
                        "inline-block size-1.5 rounded-full",
                        PILL_DOT[status],
                      )}
                    />
                  </button>
                )
              })}
            </div>
          )}

          {selectedAgent && (
            <div className="mx-auto flex w-full max-w-[var(--thread-max)] items-center justify-between gap-2 px-3 pt-2.5 pb-1.5 text-xs sm:px-5">
              <div className="flex min-w-0 items-center gap-2">
                <HugeiconsIcon
                  icon={isOrchestrator ? ShieldCheckIcon : BotIcon}
                  strokeWidth={2}
                  className={cn(
                    "size-4 shrink-0",
                    isOrchestrator ? "text-primary" : "text-muted-foreground",
                  )}
                  aria-hidden="true"
                />
                <span className="text-foreground truncate font-semibold">
                  {selectedAgent.name}
                </span>
                <Badge
                  variant={isOrchestrator ? "default" : "secondary"}
                  className="text-3xs shrink-0"
                >
                  {isOrchestrator ? "manager" : "worker"}
                </Badge>
                {selectedEntry &&
                  (selectedEntry.status !== "idle" ||
                    selectedAgent.state !== "active") && (
                    <StatusBadge
                      tone={
                        selectedEntry.status === "running"
                          ? "info"
                          : selectedEntry.status === "error"
                            ? "destructive"
                            : "warning"
                      }
                      className="capitalize"
                    >
                      {selectedAgent.state !== "active"
                        ? selectedAgent.state
                        : selectedEntry.status}
                    </StatusBadge>
                  )}
                {effectiveModel && (
                  <span className="text-faint text-2xs hidden truncate font-mono sm:inline">
                    {effectiveModel}
                  </span>
                )}
              </div>

              {activeSessionId && activeView && (
                <div className="flex shrink-0 items-center gap-1">
                  <Button
                    type="button"
                    size="xs"
                    variant="ghost"
                    className="text-muted-foreground hover:text-foreground shrink-0"
                    onClick={() =>
                      void hubApi
                        .compactHubSession(activeSessionId, { focus: null })
                        .catch((err) => reportHubError(err, "Compact failed"))
                    }
                  >
                    Compact
                  </Button>
                  <Button
                    type="button"
                    size="xs"
                    variant="ghost"
                    className="text-muted-foreground hover:text-destructive shrink-0"
                    onClick={() => setDeleteThreadId(activeSessionId)}
                  >
                    Summarize & remove
                  </Button>
                </div>
              )}
            </div>
          )}

          <div className="mx-auto flex w-full max-w-[var(--thread-max)] items-center gap-1.5 overflow-x-auto px-3 pb-2 text-xs sm:px-5">
            <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
              {activeThreads.length === 0 && (
                <span className="text-muted-foreground text-2xs pr-1">
                  No threads yet
                </span>
              )}
              {activeThreads.map((t) => {
                const active = t.session_id === activeSessionId
                return (
                  <div
                    key={t.session_id}
                    className={cn(
                      "group flex max-w-48 shrink-0 items-center gap-1 rounded-full border py-1 pr-1.5 pl-3 transition-colors",
                      active
                        ? "border-border bg-surface-active text-foreground shadow-2xs"
                        : "text-muted-foreground hover:bg-surface-hover border-transparent",
                    )}
                  >
                    <button
                      type="button"
                      onClick={() =>
                        dispatchHub({
                          type: "openChatSession",
                          sessionId: t.session_id,
                          agentId: selectedAgentId,
                        })
                      }
                      className="truncate text-left font-medium"
                    >
                      {t.title || t.session_id.slice(0, 8)}
                    </button>
                    <button
                      type="button"
                      aria-label={`Delete thread ${t.session_id}`}
                      onClick={() => setDeleteThreadId(t.session_id)}
                      className="text-faint hover:text-destructive rounded-full p-0.5 opacity-100 transition-opacity group-hover:opacity-100 [@media(hover:hover)]:opacity-0"
                    >
                      <HugeiconsIcon
                        icon={Cancel01Icon}
                        strokeWidth={2}
                        className="size-3"
                        aria-hidden="true"
                      />
                    </button>
                  </div>
                )
              })}
              <Button
                type="button"
                size="xs"
                variant="ghost"
                disabled={!selectedAgentId}
                onClick={() => void handleStartNewThread()}
              >
                <HugeiconsIcon
                  icon={Add01Icon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Thread</span>
              </Button>
            </div>
          </div>
        </div>

        {savedSummaryBanner && (
          <div className="mx-auto w-full max-w-[var(--thread-max)] px-3 pt-2 sm:px-5">
            <div className="border-border bg-card flex items-start justify-between gap-2 rounded-lg border px-3 py-2 text-xs">
              <div className="min-w-0 space-y-0.5">
                <p className="text-foreground font-medium">
                  {savedSummaryBanner.usedFallback
                    ? "Saved fallback session summary to Brain"
                    : "Saved session summary to Brain"}
                </p>
                <p className="text-muted-foreground line-clamp-2">
                  {savedSummaryBanner.summary}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                {onOpenWorkspaceBrain && (
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={onOpenWorkspaceBrain}
                  >
                    Open Brain
                  </Button>
                )}
                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  aria-label="Dismiss summary notice"
                  onClick={() => setSavedSummaryBanner(null)}
                >
                  Dismiss
                </Button>
              </div>
            </div>
          </div>
        )}

        {activeView?.hasMore && (
          <div className="flex justify-center pt-2">
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={handleLoadEarlier}
              className="bg-card shadow-2xs"
            >
              <HugeiconsIcon
                icon={ChevronUpIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Load earlier messages</span>
            </Button>
          </div>
        )}

        {!activeSessionId && selectedAgent ? (
          <div className="flex min-h-0 flex-1 items-center justify-center p-6">
            <EmptyState
              className="w-full max-w-md py-8"
              title={`Start a chat with ${selectedAgent.name}`}
              description={
                isOrchestrator
                  ? "Give your manager an order or review workspace progress below."
                  : `Send a direct message below or start a new thread with ${selectedAgent.name}.`
              }
            />
          </div>
        ) : (
          <TranscriptScroll
            sessionId={activeSessionId}
            tab={transcriptTab}
            connection={hub.connection}
            scrollToBottomSignal={submitScrollSeq}
            onToggleExpand={(sid, target, id) =>
              dispatchHub({
                type: "toggleSessionExpand",
                sessionId: sid,
                target,
                id,
              })
            }
            onCopy={(text) => {
              if (typeof navigator !== "undefined" && navigator.clipboard) {
                void navigator.clipboard.writeText(text).catch(() => {})
              }
            }}
          />
        )}

        {editingQueueRun && (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              if (!editingQueuePrompt.trim()) return
              void hubApi
                .editQueuedHubRun(editingQueueRun.id, {
                  prompt: editingQueuePrompt.trim(),
                })
                .then(() => setEditingQueueRun(null))
                .catch((err) => reportHubError(err, "Failed to update prompt"))
            }}
            className="mx-auto mb-1.5 flex w-full max-w-[var(--thread-max)] gap-2 px-3 text-xs sm:px-5"
          >
            <Input
              aria-label="Edit queued prompt"
              value={editingQueuePrompt}
              onChange={(e) => setEditingQueuePrompt(e.target.value)}
            />
            <Button type="submit" size="sm">
              Save
            </Button>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={() => setEditingQueueRun(null)}
            >
              Cancel
            </Button>
          </form>
        )}

        <Composer
          draft={draft}
          onDraftChange={(text) => {
            if (draftKey)
              dispatchHub({
                type: "setDraft",
                sessionId: draftKey,
                text,
              })
          }}
          attachments={attachments}
          onAddAttachment={(attachment) => {
            if (draftKey)
              dispatchHub({
                type: "addAttachment",
                sessionId: draftKey,
                attachment,
              })
          }}
          onRemoveAttachment={(attachment) => {
            if (draftKey)
              dispatchHub({
                type: "removeAttachment",
                sessionId: draftKey,
                attachment,
              })
          }}
          onBrowseDirectory={() => setDirBrowserOpen(true)}
          workspaceRoot={workspace}
          mentions={{
            agents: [],
            skills: [],
            files: wsFiles.files,
            dirs: wsDirs,
          }}
          onSubmit={(text) => void handleSubmit(text)}
          onStop={
            activeSessionId
              ? () =>
                  void hubApi
                    .cancelHubSession(activeSessionId)
                    .catch((err) => reportHubError(err, "Failed to cancel run"))
              : undefined
          }
          isBusy={isBusy}
          isSubmitting={submitting}
          canSubmit={
            Boolean(selectedAgentId) &&
            !submitting &&
            (draft.trim().length > 0 || attachments.length > 0)
          }
          disabled={!selectedAgentId}
          placeholder={
            activeSessionId
              ? selectedAgent
                ? `Message ${selectedAgent.name}…`
                : "Send prompt to selected Hub session thread…"
              : selectedAgent
                ? `Start a new thread with ${selectedAgent.name}…`
                : "Send prompt to start a thread with this Hub agent…"
          }
          queue={queuedRuns.map((r) => ({ id: r.id, label: r.prompt }))}
          onSteerQueued={(idx) => {
            const target = queuedRuns[idx]
            if (target) {
              void hubApi
                .steerQueuedHubRun(target.id)
                .catch((err) => reportHubError(err, "Failed to steer run"))
            }
          }}
          onEditQueued={(idx) => {
            const target = queuedRuns[idx]
            if (target) {
              setEditingQueueRun(target)
              setEditingQueuePrompt(target.prompt)
            }
          }}
          onRemoveQueued={(idx) => {
            const target = queuedRuns[idx]
            if (target) {
              void hubApi
                .stopHubRun(target.id)
                .catch((err) => reportHubError(err, "Failed to remove run"))
            }
          }}
          inputId="hub-composer-input"
          tools={
            selectedAgent ? (
              <ComposerControls
                model={effectiveModel}
                provider={effectiveProvider}
                temperature={effectiveTemperature}
                effort={effectiveEffort}
                approvalMode={effectiveMode}
                onOpenModelPicker={() => setModelPickerOpen(true)}
                modelDisabled={!activeSessionId}
                modelTitle={`Switch model: ${effectiveModel || "Not set"}`}
                onOpenProvider={() =>
                  dispatchHub({
                    type: "openModal",
                    modal: {
                      kind: "providers",
                      providerId: effectiveProvider ?? undefined,
                    },
                  })
                }
                onChangeTemperature={(temperature) =>
                  void handleChangeTemperature(temperature)
                }
                onChangeEffort={(effort) => void handleChangeEffort(effort)}
                samplingDisabled={!activeSessionId}
                onCycleMode={() => void handleCycleMode()}
                modeLocked={Boolean(isOrchestrator)}
                modeDisabled={!activeSessionId}
              />
            ) : null
          }
          hint={
            <span className="hidden sm:inline">
              Enter to send · Shift+Enter newline · @ mentions
            </span>
          }
        />
      </div>

      {hub.requestsPanelOpen && !hub.attentionOpen && (
        <aside
          aria-label="Inline Hub requests"
          className="border-border bg-sidebar hidden w-[var(--rail-w)] shrink-0 flex-col border-l text-xs lg:flex"
        >
          <div className="border-border/60 border-b">
            <div className="flex items-center justify-between px-3.5 py-2.5">
              <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
                MCP
              </span>
              {(() => {
                const servers = catalog?.mcp_servers ?? []
                const needsAuthCount = servers.filter(
                  (s) => s.enabled && s.auth_status === "needs_auth",
                ).length
                return (
                  <StatusBadge
                    tone={needsAuthCount > 0 ? "warning" : "secondary"}
                  >
                    {needsAuthCount > 0
                      ? `${needsAuthCount} auth`
                      : servers.length}
                  </StatusBadge>
                )
              })()}
            </div>
            <div className="max-h-60 space-y-1 overflow-y-auto px-2.5 pb-2.5">
              {(catalog?.mcp_servers ?? []).length === 0 ? (
                <EmptyState
                  variant="inline"
                  title="No MCP servers configured."
                />
              ) : (
                (catalog?.mcp_servers ?? []).map((srv) => {
                  const pendingKey = `${workspace}::${srv.name}`
                  const pending = hub.mcpOAuthPending[pendingKey]
                  const needsAuth =
                    srv.enabled && srv.auth_status === "needs_auth"
                  const busy = mcpBusyServer === srv.name
                  return (
                    <div
                      key={srv.name}
                      className="hover:bg-surface-hover space-y-1.5 rounded-xl px-2 py-1.5 transition-colors"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <button
                          type="button"
                          onClick={onOpenWorkspaceMcp}
                          className="text-foreground text-2xs min-w-0 flex-1 truncate text-left font-medium"
                        >
                          {srv.name}
                        </button>
                        {needsAuth && !pending ? (
                          <Button
                            type="button"
                            size="xs"
                            disabled={busy}
                            onClick={() => {
                              setMcpBusyServer(srv.name)
                              void hubApi
                                .startWorkspaceMcpAuth({
                                  workspace,
                                  name: srv.name,
                                })
                                .then((started) => {
                                  dispatchHub({
                                    type: "applyHubEvent",
                                    event: {
                                      type: "mcp_oauth_pending",
                                      data: {
                                        workspace: started.workspace,
                                        server: started.name,
                                        authorize_url: started.authorize_url,
                                        callback_url: started.callback_url,
                                        state: started.state,
                                      },
                                    },
                                  })
                                  if (typeof window !== "undefined") {
                                    window.open(
                                      started.authorize_url,
                                      "_blank",
                                      "noopener,noreferrer",
                                    )
                                  }
                                })
                                .catch((err) =>
                                  dispatchHub({
                                    type: "setError",
                                    message:
                                      err instanceof Error
                                        ? err.message
                                        : "OAuth start failed",
                                  }),
                                )
                                .finally(() => setMcpBusyServer(null))
                            }}
                          >
                            {busy ? "Starting…" : "Authorize"}
                          </Button>
                        ) : (
                          <StatusBadge tone={mcpAuthTone(srv.auth_status)}>
                            {mcpAuthLabel(srv.auth_status)}
                          </StatusBadge>
                        )}
                      </div>
                      {pending && (
                        <McpOAuthPrompt
                          compact
                          server={srv.name}
                          authorizeUrl={pending.authorize_url}
                          busy={busy}
                          onComplete={async (callbackInput) => {
                            setMcpBusyServer(srv.name)
                            try {
                              const cat = await hubApi.completeWorkspaceMcpAuth(
                                {
                                  workspace,
                                  name: srv.name,
                                  callback_input: callbackInput,
                                },
                              )
                              dispatchHub({
                                type: "setWorkspaceCatalog",
                                workspace,
                                catalog: cat,
                              })
                              dispatchHub({
                                type: "clearMcpOAuthPending",
                                workspace,
                                server: srv.name,
                              })
                            } catch (err) {
                              dispatchHub({
                                type: "setError",
                                message:
                                  err instanceof Error
                                    ? err.message
                                    : "OAuth completion failed",
                              })
                            } finally {
                              setMcpBusyServer(null)
                            }
                          }}
                          onDismiss={() =>
                            dispatchHub({
                              type: "clearMcpOAuthPending",
                              workspace,
                              server: srv.name,
                            })
                          }
                        />
                      )}
                    </div>
                  )
                })
              )}
            </div>
          </div>

          <Collapsible
            id="hub-chat-diagnostics"
            open={diagnoseOpen}
            onOpenChange={setDiagnoseOpen}
            className="border-border/60 border-b"
          >
            <CollapsibleTrigger className="text-foreground hover:text-primary flex min-h-6 w-full items-center gap-2 px-3.5 py-2.5 text-left text-xs font-medium transition-colors">
              <HugeiconsIcon
                icon={ActivityIcon}
                strokeWidth={2}
                className="text-muted-foreground size-3.5 shrink-0"
                aria-hidden="true"
              />
              <span className="text-muted-foreground text-2xs min-w-0 flex-1 truncate font-semibold tracking-wider uppercase">
                Diagnose
              </span>
              <HugeiconsIcon
                icon={diagnoseOpen ? ChevronDownIcon : ChevronRightIcon}
                strokeWidth={2}
                className="text-faint size-3.5 shrink-0"
                aria-hidden="true"
              />
            </CollapsibleTrigger>
            <CollapsibleContent className="space-y-1 px-3.5 pb-3">
              {activeSessionId ? (
                <SessionDiagnoseStats
                  usage={transcriptTab?.usage}
                  context={transcriptTab?.context}
                  loopState={transcriptTab?.loopState}
                  metrics={transcriptTab?.metrics}
                />
              ) : (
                <p className="text-faint text-2xs py-0.5">
                  Select or start a thread to inspect diagnostics.
                </p>
              )}
            </CollapsibleContent>
          </Collapsible>

          <div className="border-border/60 flex items-center justify-between border-b px-3.5 py-2.5">
            <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
              Requests
            </span>
            <StatusBadge tone={requestCount > 0 ? "warning" : "secondary"}>
              {requestCount}
            </StatusBadge>
          </div>
          <div className="min-h-0 flex-1 space-y-2.5 overflow-y-auto p-3">
            {requestCount === 0 && (
              <EmptyState
                variant="inline"
                title="No pending requests"
                description="Approvals, questions, and env requests appear here."
              />
            )}
            {attentionItems.map((item) => {
              const recovery = inbox.find(
                (candidate) =>
                  candidate.session_id === item.sessionId &&
                  candidate.request_id === item.requestId,
              )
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
                  onProvideEnv={onProvideEnv}
                  onRecover={() => {
                    if (recovery) onOpenRecovery(recovery)
                  }}
                  onAnswer={(target) => {
                    if (target.sessionId) {
                      dispatchHub({
                        type: "openChatSession",
                        sessionId: target.sessionId,
                      })
                      return
                    }
                    if (recovery) onOpenRecovery(recovery)
                  }}
                  onOpenSession={(target) => {
                    if (target.sessionId) {
                      dispatchHub({
                        type: "openChatSession",
                        sessionId: target.sessionId,
                      })
                    }
                  }}
                  onDismiss={onDismiss}
                />
              )
            })}
          </div>
        </aside>
      )}

      <SharedModelPickerDialog
        open={modelPickerOpen}
        target={
          activeSessionId
            ? {
                provider: effectiveProvider,
                model: effectiveModel,
                effort: effectiveEffort,
                temperature: effectiveTemperature,
              }
            : null
        }
        providersData={hub.hubProviders}
        onLoadProviders={loadHubProviders}
        onSelectModel={handleSelectModel}
        onChangeEffort={handleChangeEffort}
        onChangeTemperature={handleChangeTemperature}
        onOpenProviders={(providerId) =>
          dispatchHub({
            type: "openModal",
            modal: { kind: "providers", providerId },
          })
        }
        onClose={() => setModelPickerOpen(false)}
      />

      <DirBrowserDialog
        open={dirBrowserOpen}
        initialPath={workspace}
        title="Attach directory"
        onSelect={(path) => {
          if (draftKey) {
            dispatchHub({
              type: "addAttachment",
              sessionId: draftKey,
              attachment: { path, kind: "dir" },
            })
          }
        }}
        onClose={() => setDirBrowserOpen(false)}
      />

      <RemoveSessionDialog
        open={deleteThreadId !== null}
        sessionId={deleteThreadId}
        onClose={() => setDeleteThreadId(null)}
        onError={(message) => dispatchHub({ type: "setError", message })}
        onRemoved={(result) => {
          clearSessionScrollPosition(result.sessionId)
          dispatchHub({ type: "closeChatSession", sessionId: result.sessionId })
          if (result.summarized && result.summary) {
            setSavedSummaryBanner({
              summary: result.summary,
              usedFallback: result.usedFallback,
            })
          }
          if (selectedAgentId) {
            void hubApi
              .fetchAgentThreads(selectedAgentId)
              .then((res) =>
                dispatchHub({
                  type: "setAgentThreads",
                  agentId: selectedAgentId,
                  threads: res.threads,
                }),
              )
              .catch((err) => reportHubError(err, "Failed to refresh threads"))
          }
          onRefreshHub?.()
        }}
      />
    </div>
  )
}
