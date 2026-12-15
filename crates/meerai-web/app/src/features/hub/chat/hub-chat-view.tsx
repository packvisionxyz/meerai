import {
  Add01Icon,
  ArrowDown01Icon,
  BotIcon,
  Cancel01Icon,
  ChevronUpIcon,
  HelpCircleIcon,
  PanelRightIcon,
  ShieldCheckIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  type KeyboardEvent as ReactKeyboardEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react"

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
  WorkspaceOverviewDto,
} from "@/protocol/generated"
import type { HubSessionViewState } from "@/state/hub-reducer.ts"
import type { SessionTabState } from "@/state/transcript-reducer.ts"

import { planTabs, TAB_MIN_WIDTH, visibleTabWindow } from "@/app/tab-overflow.ts"
import { ComposerControls } from "@/components/composer-controls.tsx"
import { Composer } from "@/components/composer.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { SharedModelPickerDialog } from "@/components/model-picker-dialog.tsx"
import { QuestionForm } from "@/components/question-form.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import {
  clearSessionScrollPosition,
  TranscriptScroll,
} from "@/components/transcript-scroll.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { Input } from "@/components/ui/input.tsx"
import { DirBrowserDialog } from "@/features/hub/modals/dir-browser-dialog.tsx"
import { resolveHubQuestionPrompts } from "@/features/hub/modals/hub-question-dialog.tsx"
import { RemoveSessionDialog } from "@/features/hub/modals/remove-session-dialog.tsx"
import { collectPromptAttachments } from "@/lib/mentions.ts"
import { cn } from "@/lib/utils.ts"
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
  agents: ReadonlyArray<HubAgentDto>
  runs: ReadonlyArray<HubRunDto>
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
  onRefreshInbox: () => void | Promise<void>
  onRefreshHub?: () => void | Promise<void>
  onOpenWorkspaceBrain?: () => void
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
    turnActivity: null,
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
  agents,
  runs,
  inbox,
  permissionRequests,
  envRequests,
  onRefreshInbox,
  onRefreshHub,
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
  const [submitting, setSubmitting] = useState(false)
  const [modelPickerOpen, setModelPickerOpen] = useState(false)
  const [dirBrowserOpen, setDirBrowserOpen] = useState(false)
  const [submitScrollSeq, setSubmitScrollSeq] = useState(0)
  const [threadStripWidth, setThreadStripWidth] = useState(0)
  const threadListRef = useRef<HTMLDivElement | null>(null)
  const threadTabRefs = useRef(new Map<string, HTMLButtonElement>())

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

  const handleChangeContextWindow = async (
    provider: string,
    model: string,
    contextWindowTokens: number | null,
  ) => {
    const providers = await hubApi.setHubModelContextWindow(
      provider,
      model,
      contextWindowTokens,
    )
    dispatchHub({ type: "setHubProviders", providers })
    if (activeSessionId) {
      await hubApi.setHubSessionModel(activeSessionId, { provider, model })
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

  const reportHubError = useCallback(
    (err: unknown, fallback: string) => {
      dispatchHub({
        type: "setError",
        message: err instanceof Error ? err.message : fallback,
      })
    },
    [dispatchHub],
  )

  const refreshActiveSessionEvents = useCallback(
    async (sessionId: string | null | undefined) => {
      if (!sessionId) return
      try {
        const response = await hubApi.fetchHubSessionEvents(sessionId, null, 100)
        if (!response || !Array.isArray(response.entries)) return
        dispatchHub({ type: "applySessionEvents", response, mode: "replace" })
      } catch (err) {
        reportHubError(err, "Failed to load session events")
      }
    },
    [dispatchHub, reportHubError],
  )

  useEffect(() => {
    const node = threadListRef.current
    if (!node) return
    setThreadStripWidth(node.clientWidth)
    if (typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(() => setThreadStripWidth(node.clientWidth))
    observer.observe(node)
    return () => observer.disconnect()
  }, [selectedAgentId])

  useEffect(() => {
    if (!activeSessionId) return
    let cancelled = false
    void hubApi
      .fetchHubSessionEvents(activeSessionId, null, 100)
      .then((response) => {
        if (cancelled || !response || !Array.isArray(response.entries)) return
        dispatchHub({ type: "applySessionEvents", response, mode: "replace" })
      })
      .catch((err) => {
        if (!cancelled) {
          reportHubError(err, "Failed to load session events")
        }
      })
    return () => {
      cancelled = true
    }
  }, [activeSessionId, dispatchHub, reportHubError])

  const activeSessionQuestions = useMemo(
    () =>
      activeSessionId
        ? inbox.filter(
            (item) =>
              item.kind === "question" &&
              !item.stale &&
              !item.interrupted &&
              item.session_id === activeSessionId,
          )
        : [],
    [activeSessionId, inbox],
  )
  const activeSessionQuestion = activeSessionQuestions[0] ?? null
  const isQuestionModalOpenForActive = Boolean(
    activeSessionQuestion &&
    hub.activeModal?.kind === "question" &&
    hub.activeModal.item.session_id === activeSessionQuestion.session_id &&
    hub.activeModal.item.request_id === activeSessionQuestion.request_id,
  )

  const queuedRuns = useMemo(
    () =>
      activeSessionId
        ? runs.filter(
            (r) =>
              r.state === "queued" &&
              r.origin === "manual" &&
              !r.parent_run_id &&
              !r.task_id &&
              r.session_id === activeSessionId,
          )
        : [],
    [runs, activeSessionId],
  )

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

  const activeSteerableRun = useMemo(
    () =>
      activeSessionId
        ? (runs.find(
            (r) =>
              (r.state === "running" || r.state === "parked") &&
              r.session_id === activeSessionId,
          ) ?? null)
        : null,
    [runs, activeSessionId],
  )

  const isBusy = Boolean(
    activeView?.status === "running" ||
    activeView?.status === "waitingApproval" ||
    activeView?.status === "waitingQuestion" ||
    (activeSessionId &&
      runs.some(
        (r) => r.session_id === activeSessionId && r.state === "running",
      )),
  )

  const queuedNotice = useMemo(() => {
    if (queuedRuns.length === 0 || isBusy) return null
    let message = "Queued — waiting for an available execution slot."
    let actionLabel: string | null = null
    let onAction: (() => void) | null = null

    if (selectedAgent?.state === "paused") {
      message = `${selectedAgent.name} is paused — queued prompts will run once resumed.`
    } else if (hub.catalogByWorkspace[workspace]?.dispatch_held) {
      message =
        "Workspace dispatch is held — queued prompts will run once resumed."
    } else {
      const otherAgentActiveRun = runs.find(
        (r) =>
          r.agent_id === selectedAgentId &&
          r.session_id !== activeSessionId &&
          (r.state === "running" || r.state === "parked"),
      )
      if (otherAgentActiveRun) {
        const verb =
          otherAgentActiveRun.state === "parked"
            ? "waiting for input"
            : "running"
        message = `${selectedAgent?.name ?? "Agent"} is ${verb} on another thread — queued prompts will start once it finishes.`
        actionLabel =
          otherAgentActiveRun.state === "parked"
            ? "Open waiting thread"
            : "Open active thread"
        onAction = () =>
          dispatchHub({
            type: "openChatSession",
            sessionId: otherAgentActiveRun.session_id,
            agentId: selectedAgentId,
          })
      } else {
        const wsAgentById = new Map(
          agents
            .filter((a) => a.workspace === workspace)
            .map((a) => [a.id, a]),
        )
        const otherWsRunningRun = runs.find(
          (r) =>
            r.state === "running" &&
            r.agent_id !== selectedAgentId &&
            wsAgentById.has(r.agent_id),
        )
        const otherAgent = otherWsRunningRun
          ? wsAgentById.get(otherWsRunningRun.agent_id)
          : undefined
        if (otherWsRunningRun && otherAgent) {
          message = `Waiting for ${otherAgent.name} to finish its workspace run.`
          actionLabel = `Open ${otherAgent.name}`
          onAction = () =>
            dispatchHub({
              type: "openChatSession",
              sessionId: otherWsRunningRun.session_id,
              agentId: otherWsRunningRun.agent_id,
            })
        }
      }
    }

    return (
      <div
        role="status"
        className="border-border bg-muted/40 text-muted-foreground mb-2 flex items-center justify-between gap-2 rounded-lg border px-3 py-1.5 text-xs"
      >
        <span className="min-w-0">{message}</span>
        {actionLabel && onAction && (
          <Button
            type="button"
            size="xs"
            variant="outline"
            className="shrink-0"
            onClick={onAction}
          >
            {actionLabel}
          </Button>
        )}
      </div>
    )
  }, [
    queuedRuns.length,
    isBusy,
    selectedAgent?.state,
    selectedAgent?.name,
    hub.catalogByWorkspace,
    workspace,
    runs,
    selectedAgentId,
    activeSessionId,
    agents,
    dispatchHub,
  ])

  const threadIds = useMemo(
    () => activeThreads.map((t) => t.session_id),
    [activeThreads],
  )
  const threadById = useMemo(
    () => new Map(activeThreads.map((t) => [t.session_id, t])),
    [activeThreads],
  )
  const threadPlan = planTabs(threadStripWidth, threadIds.length)
  const { shown: shownThreadIds, hidden: hiddenThreadIds } = visibleTabWindow(
    threadIds,
    activeSessionId,
    threadPlan.visibleCount,
  )

  const getThreadStatus = useCallback(
    (sessionId: string): { dot: string; label: string | null } => {
      if (runs.some((r) => r.session_id === sessionId && r.state === "running")) {
        return { dot: "bg-info animate-pulse", label: "running" }
      }
      if (
        runs.some((r) => r.session_id === sessionId && r.state === "parked") ||
        inbox.some(
          (item) =>
            item.session_id === sessionId && !item.stale && !item.interrupted,
        )
      ) {
        return { dot: "bg-warning", label: "waiting" }
      }
      if (runs.some((r) => r.session_id === sessionId && r.state === "queued")) {
        return { dot: "bg-primary", label: "queued" }
      }
      return { dot: "bg-faint/40", label: null }
    },
    [runs, inbox],
  )

  const focusThreadTab = (sessionId: string) => {
    if (!selectedAgentId) return
    dispatchHub({
      type: "openChatSession",
      sessionId,
      agentId: selectedAgentId,
    })
    const existing = threadTabRefs.current.get(sessionId)
    if (existing) {
      existing.focus()
    } else if (typeof requestAnimationFrame === "function") {
      requestAnimationFrame(() => {
        threadTabRefs.current.get(sessionId)?.focus()
      })
    }
  }

  const handleThreadKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (threadIds.length === 0) return
    const current = activeSessionId ? threadIds.indexOf(activeSessionId) : -1
    const base = current === -1 ? 0 : current
    switch (e.key) {
      case "ArrowRight":
        e.preventDefault()
        focusThreadTab(threadIds[(base + 1) % threadIds.length]!)
        break
      case "ArrowLeft":
        e.preventDefault()
        focusThreadTab(
          threadIds[(base - 1 + threadIds.length) % threadIds.length]!,
        )
        break
      case "Home":
        e.preventDefault()
        focusThreadTab(threadIds[0]!)
        break
      case "End":
        e.preventDefault()
        focusThreadTab(threadIds[threadIds.length - 1]!)
        break
    }
  }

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
        const started = await hubApi.submitHubSessionPrompt(
          activeSessionId,
          trimmed,
          mergedAttachments,
        )
        if (started?.run) {
          dispatchHub({
            type: "applyHubEvent",
            event: { type: "run_updated", data: { run: started.run } },
          })
        }
        const resp = await hubApi.fetchHubSessionEvents(
          activeSessionId,
          null,
          100,
        )
        if (resp && Array.isArray(resp.entries)) {
          dispatchHub({
            type: "applySessionEvents",
            response: resp,
            mode: "replace",
          })
        }
        const activeThread = activeThreads.find(
          (t) => t.session_id === activeSessionId,
        )
        if (selectedAgentId && !activeThread?.title) {
          const threads = await hubApi.fetchAgentThreads(selectedAgentId)
          dispatchHub({
            type: "setAgentThreads",
            agentId: selectedAgentId,
            threads: threads.threads,
          })
        }
      } else if (selectedAgentId) {
        const started = await hubApi.runHubAgent(selectedAgentId, {
          prompt: trimmed,
          new_thread: true,
          ...(mergedAttachments.length > 0
            ? { attachments: mergedAttachments }
            : {}),
        })
        if (started?.run) {
          dispatchHub({
            type: "applyHubEvent",
            event: { type: "run_updated", data: { run: started.run } },
          })
        }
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

  const handleStartNewThread = () => {
    if (!selectedAgentId) return
    dispatchHub({ type: "startNewChatThread", agentId: selectedAgentId })
    if (typeof document !== "undefined") {
      const input = document.getElementById("hub-composer-input")
      if (input instanceof HTMLElement) input.focus()
    }
  }

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="border-border bg-background relative z-10 shrink-0 border-b">
          {isBusy && (
            <span
              aria-hidden="true"
              className="bg-accent-soft absolute inset-x-0 bottom-0 h-px overflow-hidden"
            >
              <span className="bg-primary/70 sheen block h-full w-full" />
            </span>
          )}
          {roster.length > 0 && (
            <div
              role="region"
              aria-label="Quick agent switch"
              className={cn(
                "border-border/70 mx-auto flex w-full max-w-[var(--thread-max)] items-center gap-1 overflow-x-auto border-b px-3 py-1 text-xs sm:px-5",
                hub.railOpen && "lg:hidden",
              )}
            >
              {roster.map(
                ({
                  agent,
                  status,
                  pendingCount,
                  failedCount,
                  attentionCount,
                }) => {
                  const selected = agent.id === selectedAgentId
                  const isCeo = agent.role === "orchestrator"
                  const attentionLabel =
                    attentionCount > 99 ? "99+" : String(attentionCount)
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
                        "inline-flex shrink-0 items-center gap-1.5 rounded-md border px-2 py-0.5 transition-colors",
                        selected
                          ? "border-primary/30 bg-accent text-foreground"
                          : "border-border bg-card text-muted-foreground hover:bg-muted/40 hover:text-foreground",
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
                      {attentionCount > 0 && (
                        <Badge
                          variant="outline"
                          aria-label={`${attentionCount} needing attention`}
                          title={`${attentionCount} needing attention`}
                          className={cn(
                            "text-3xs h-4.5 min-w-4.5 shrink-0 px-1.5 py-0 font-mono font-semibold leading-none tabular-nums",
                            pendingCount > 0 || failedCount === 0
                              ? "border-warning/40 bg-status-warning-bg text-warning"
                              : "border-destructive/40 bg-destructive/10 text-destructive",
                          )}
                        >
                          {attentionLabel}
                        </Badge>
                      )}
                      <span
                        className={cn(
                          "inline-block size-1.5 shrink-0 rounded-full",
                          PILL_DOT[status],
                        )}
                      />
                    </button>
                  )
                },
              )}
            </div>
          )}

          {selectedAgent && (
            <>
              <div className="mx-auto flex min-h-10 w-full max-w-[var(--thread-max)] flex-wrap items-center justify-between gap-2 px-3 py-1 text-xs sm:px-5">
                <div className="flex min-w-0 items-center gap-2">
                  <span className="border-border bg-muted/40 text-foreground flex size-6 shrink-0 items-center justify-center rounded-md border">
                    <HugeiconsIcon
                      icon={isOrchestrator ? ShieldCheckIcon : BotIcon}
                      strokeWidth={2}
                      className={cn(
                        "size-3.5",
                        isOrchestrator
                          ? "text-primary"
                          : "text-muted-foreground",
                      )}
                      aria-hidden="true"
                    />
                  </span>
                  <span className="text-foreground truncate text-xs font-semibold tracking-tight">
                    {selectedAgent.name}
                  </span>
                  <Badge variant="secondary" className="text-3xs shrink-0">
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
                        pulse={selectedEntry.status === "running"}
                        dot={selectedEntry.status !== "running"}
                        className="shrink-0 capitalize"
                      >
                        {selectedAgent.state !== "active"
                          ? selectedAgent.state
                          : selectedEntry.status}
                      </StatusBadge>
                    )}
                </div>

                <div className="flex shrink-0 items-center gap-1">
                  {activeSessionId && activeView && (
                    <>
                      <Button
                        type="button"
                        size="xs"
                        variant="ghost"
                        className="text-muted-foreground hover:text-foreground shrink-0 rounded-md"
                        onClick={() =>
                          void hubApi
                            .compactHubSession(activeSessionId, { focus: null })
                            .catch((err) =>
                              reportHubError(err, "Compact failed"),
                            )
                        }
                      >
                        Compact
                      </Button>
                      <Button
                        type="button"
                        size="xs"
                        variant="ghost"
                        className="text-muted-foreground hover:text-destructive shrink-0 rounded-md"
                        onClick={() => setDeleteThreadId(activeSessionId)}
                      >
                        Summarize & remove
                      </Button>
                    </>
                  )}
                  {!hub.inspectorOpen && (
                    <Button
                      type="button"
                      size="icon-xs"
                      variant="ghost"
                      aria-label="Show inspector"
                      title="Show inspector"
                      className="hidden lg:inline-flex"
                      onClick={() =>
                        dispatchHub({ type: "toggleInspector", open: true })
                      }
                    >
                      <HugeiconsIcon
                        icon={PanelRightIcon}
                        strokeWidth={2}
                        className="size-3.5"
                        aria-hidden="true"
                      />
                    </Button>
                  )}
                </div>
              </div>

              <div className="border-border/70 mx-auto flex w-full max-w-[var(--thread-max)] items-center gap-1.5 border-t px-3 py-1.5 text-xs sm:px-5">
                <div
                  role="tablist"
                  aria-label="Agent threads"
                  onKeyDown={handleThreadKeyDown}
                  className="flex min-w-0 flex-1 items-center gap-1"
                >
                  <div
                    ref={threadListRef}
                    className="flex min-w-0 flex-1 items-center gap-1 overflow-hidden"
                  >
                    {activeThreads.length === 0 ? (
                      <span className="text-muted-foreground text-2xs pr-1">
                        No threads yet
                      </span>
                    ) : (
                      shownThreadIds.map((sessionId) => {
                        const t = threadById.get(sessionId)
                        if (!t) return null
                        const active = t.session_id === activeSessionId
                        const title = t.title || t.session_id.slice(0, 8)
                        const status = getThreadStatus(t.session_id)
                        return (
                          <div
                            key={t.session_id}
                            style={{
                              flex: "1 1 0%",
                              minWidth: TAB_MIN_WIDTH,
                              maxWidth: "14rem",
                            }}
                            className={cn(
                              "group flex basis-0 items-center gap-1 rounded-md border py-0.5 pr-1 pl-2 transition-colors",
                              active
                                ? "border-primary/30 bg-accent text-foreground"
                                : "text-muted-foreground hover:bg-muted/40 border-transparent",
                            )}
                          >
                            <button
                              ref={(node) => {
                                if (node)
                                  threadTabRefs.current.set(t.session_id, node)
                                else threadTabRefs.current.delete(t.session_id)
                              }}
                              type="button"
                              role="tab"
                              aria-selected={active}
                              tabIndex={active ? 0 : -1}
                              title={title}
                              onClick={() =>
                                dispatchHub({
                                  type: "openChatSession",
                                  sessionId: t.session_id,
                                  agentId: selectedAgentId,
                                })
                              }
                              className="focus-visible:ring-ring/40 flex min-w-0 flex-1 items-center gap-1.5 rounded text-left font-medium outline-none focus-visible:ring-2"
                            >
                              <span
                                className={cn(
                                  "size-1.5 shrink-0 rounded-full",
                                  status.dot,
                                )}
                                aria-hidden="true"
                              />
                              <span className="truncate">{title}</span>
                              {status.label && (
                                <span className="sr-only">
                                  , {status.label}
                                </span>
                              )}
                            </button>
                            <button
                              type="button"
                              aria-label={`Delete thread ${t.session_id}`}
                              tabIndex={active ? 0 : -1}
                              onClick={() => setDeleteThreadId(t.session_id)}
                              className="text-faint hover:text-destructive shrink-0 rounded p-0.5 opacity-100 transition-opacity group-hover:opacity-100 [@media(hover:hover)]:opacity-0"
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
                      })
                    )}
                  </div>
                </div>

                {hiddenThreadIds.length > 0 && (
                  <DropdownMenu>
                    <DropdownMenuTrigger
                      render={
                        <Button
                          type="button"
                          variant="ghost"
                          size="xs"
                          aria-label={`Show ${hiddenThreadIds.length} hidden threads`}
                          className="shrink-0 gap-1 rounded-md px-1.5 font-mono"
                        >
                          <span>+{hiddenThreadIds.length}</span>
                          <HugeiconsIcon
                            icon={ArrowDown01Icon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                        </Button>
                      }
                    />
                    <DropdownMenuContent align="end" className="w-64">
                      {hiddenThreadIds.map((sessionId) => {
                        const t = threadById.get(sessionId)
                        if (!t) return null
                        const title = t.title || t.session_id.slice(0, 8)
                        const status = getThreadStatus(t.session_id)
                        return (
                          <DropdownMenuItem
                            key={t.session_id}
                            onClick={() =>
                              dispatchHub({
                                type: "openChatSession",
                                sessionId: t.session_id,
                                agentId: selectedAgentId,
                              })
                            }
                            className="text-xs"
                          >
                            <span
                              className={cn(
                                "size-1.5 shrink-0 rounded-full",
                                status.dot,
                              )}
                              aria-hidden="true"
                            />
                            <span className="min-w-0 flex-1 truncate">
                              {title}
                            </span>
                          </DropdownMenuItem>
                        )
                      })}
                    </DropdownMenuContent>
                  </DropdownMenu>
                )}

                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  disabled={!selectedAgentId}
                  onClick={handleStartNewThread}
                  className="shrink-0 rounded-md"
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
            </>
          )}
        </header>

        {savedSummaryBanner && (
          <div className="mx-auto w-full max-w-[var(--thread-max)] px-3 pt-2 sm:px-5">
            <div className="border-hairline bg-panel flex items-start justify-between gap-2 rounded-lg border px-3 py-2 text-xs">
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
          <div className="mx-auto flex w-full max-w-[var(--thread-max)] justify-center px-3 pt-2 sm:px-5">
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={handleLoadEarlier}
              className="bg-panel shadow-2xs"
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
          <div className="bg-background flex min-h-0 flex-1 items-center justify-center px-3 sm:px-5">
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
          <div className="bg-background relative flex min-h-0 flex-1 flex-col">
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
          </div>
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
            className="mx-auto flex w-full max-w-[var(--thread-max)] gap-2 px-3 pb-1 text-xs sm:px-5"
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

        {activeSessionQuestion && !isQuestionModalOpenForActive && (
          <section
            aria-label={`Question from ${activeSessionQuestion.agent_name}`}
            className="mx-auto w-full max-w-[var(--thread-max)] px-3 pb-1 sm:px-5"
          >
            <div className="border-info/40 bg-panel rounded-2xl border p-3.5 shadow-sm">
              <div className="mb-2.5 flex items-center gap-2">
                <span className="bg-status-info-bg text-info flex size-6 shrink-0 items-center justify-center rounded-full">
                  <HugeiconsIcon
                    icon={HelpCircleIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </span>
                <div className="min-w-0 flex-1">
                  <p className="text-foreground text-xs font-semibold">
                    Question from {activeSessionQuestion.agent_name}
                  </p>
                  <p className="text-muted-foreground text-2xs">
                    Select an option or enter a custom answer below.
                  </p>
                </div>
                {activeSessionQuestions.length > 1 && (
                  <StatusBadge tone="warning">
                    1 of {activeSessionQuestions.length}
                  </StatusBadge>
                )}
              </div>
              <QuestionForm
                requestKey={`${activeSessionQuestion.session_id}:${activeSessionQuestion.request_id}`}
                questions={resolveHubQuestionPrompts(activeSessionQuestion)}
                cancelLabel="Cancel question"
                submitLabel="Submit answers"
                bodyClassName="max-h-[38svh] space-y-3 overflow-y-auto pr-1 text-xs"
                onSubmitAnswers={async (answers) => {
                  await hubApi.answerHubQuestion(
                    activeSessionQuestion.session_id,
                    activeSessionQuestion.request_id,
                    {
                      answers,
                      rerun: false,
                      prompt: null,
                    },
                  )
                  await onRefreshInbox()
                }}
                onCancelQuestion={async () => {
                  await hubApi.answerHubQuestion(
                    activeSessionQuestion.session_id,
                    activeSessionQuestion.request_id,
                    {
                      answers: null,
                      rerun: false,
                      prompt: null,
                    },
                  )
                  await onRefreshInbox()
                }}
              />
            </div>
          </section>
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
          onSteerDraft={
            activeSteerableRun
              ? (text) => {
                  const trimmed = text.trim()
                  if (!trimmed) return
                  void hubApi
                    .amendHubRun(activeSteerableRun.id, {
                      steer: trimmed,
                      approval_mode: null,
                      max_session_tokens: null,
                      max_cost_usd: null,
                    })
                    .then(async (updated) => {
                      if (draftKey) {
                        dispatchHub({
                          type: "setDraft",
                          sessionId: draftKey,
                          text: "",
                        })
                      }
                      setSubmitScrollSeq((n) => n + 1)
                      await refreshActiveSessionEvents(
                        updated?.session_id ??
                          activeSteerableRun.session_id ??
                          activeSessionId,
                      )
                    })
                    .catch((err) => reportHubError(err, "Failed to steer run"))
                }
              : undefined
          }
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
          notice={queuedNotice}
          onSteerQueued={
            activeSteerableRun
              ? (idx) => {
                  const target = queuedRuns[idx]
                  if (!target) return
                  void hubApi
                    .steerQueuedHubRun(target.id)
                    .then(async (updated) => {
                      if (updated && typeof updated.id === "string") {
                        dispatchHub({
                          type: "applyHubEvent",
                          event: { type: "run_updated", data: { run: updated } },
                        })
                      }
                      setSubmitScrollSeq((n) => n + 1)
                      await refreshActiveSessionEvents(
                        updated?.session_id ??
                          activeSteerableRun.session_id ??
                          activeSessionId,
                      )
                    })
                    .catch((err) => reportHubError(err, "Failed to steer run"))
                }
              : undefined
          }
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
        />
      </div>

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
        onChangeContextWindow={handleChangeContextWindow}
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
