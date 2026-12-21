import {
  Add01Icon,
  Alert02Icon,
  Cancel01Icon,
  MessageSquareIcon,
  PauseIcon,
  PencilIcon,
  PlayIcon,
  SentIcon,
  SquareIcon,
  Tick02Icon,
  Unlink01Icon,
  ZapIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type KeyboardEvent, useEffect, useMemo, useState } from "react"

import type { AttentionActionsController } from "@/features/hub/use-attention-actions.ts"
import type {
  HubAgentActivityDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionLevel,
  HubPermissionRequestDto,
  HubRunDto,
  HubSessionEventsResponse,
  HubTaskDto,
  HubTaskStatus,
  HubThreadSummaryDto,
  HubTriggerDto,
  InboxItemDto,
  UpsertTaskRequest,
  WorkspaceCatalogDto,
} from "@/protocol/generated"
import type { HubSessionViewState } from "@/state/hub-reducer.ts"

import { AttentionItemCard } from "@/components/attention-item.tsx"
import { ResizeHandle } from "@/components/resize-handle.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { useResizablePanel } from "@/lib/use-resizable-panel.ts"
import { cn } from "@/lib/utils.ts"
import { type AttentionItem, buildAttention } from "@/state/hub-attention.ts"
import * as hubApi from "@/transport/hub-api.ts"

import type { FlowEdgeItem, FlowGraph, FlowNodeItem } from "./projection.ts"

import { diagnoseRun, formatCostUsd, formatDurationMs } from "./diagnose.ts"
import { WorkerThinkingStream } from "./worker-thinking-stream.tsx"

export type InspectorTab = "live" | "plan" | "setup"
const OFF_VALUE = "__off__"
const TASK_STATUSES: ReadonlyArray<HubTaskStatus> = [
  "open",
  "in_progress",
  "blocked",
  "done",
  "cancelled",
]

export interface FlowInspectorProps {
  workspace: string
  workspaceSkills?: ReadonlyArray<string>
  tabRequest?: { tab: InspectorTab; seq: number }
  graph: FlowGraph
  selectedNode: FlowNodeItem | null
  selectedEdge: FlowEdgeItem | null
  agents: HubAgentDto[]
  runs: HubRunDto[]
  tasks: HubTaskDto[]
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  catalog: WorkspaceCatalogDto | null
  activitiesByAgent: Record<string, HubAgentActivityDto>
  sessionViews: Record<string, HubSessionViewState>
  threadsByAgent: Record<string, HubThreadSummaryDto[]>
  busy: boolean
  attention?: AttentionActionsController
  onInspectApproval?: (item: AttentionItem) => void
  onAnswerQuestion?: (item: AttentionItem) => void
  onClose: () => void
  onOpenChat: (agentId: string) => void
  onOpenSession: (sessionId: string) => void
  onEditAgent: (agent: HubAgentDto) => void
  onTogglePauseAgent: (agent: HubAgentDto) => void
  onRunPrompt: (
    agentId: string,
    prompt: string,
    newThread?: boolean,
  ) => Promise<void>
  onSendSessionPrompt?: (sessionId: string, prompt: string) => Promise<void>
  onSteerRun: (runId: string, steer: string) => Promise<void>
  onStopRun: (runId: string) => Promise<void>
  onContinueRun: (runId: string) => Promise<void>
  onUpsertTask: (req: UpsertTaskRequest) => Promise<void>
  onSetSubagentPermission: (
    agentId: string,
    agentType: string,
    permission: HubPermissionLevel | null,
  ) => Promise<void>
  onInspectSession: (sessionId: string | null) => void
  onSessionEventsLoaded: (resp: HubSessionEventsResponse) => void
  onThreadsLoaded: (agentId: string, threads: HubThreadSummaryDto[]) => void
  onOpenOps: () => void
  onOpenWorkspaceSettings: () => void
}

function statusTone(status: FlowNodeItem["status"]) {
  switch (status) {
    case "running":
      return "success" as const
    case "blocked":
    case "paused":
      return "warning" as const
    case "error":
      return "destructive" as const
    default:
      return "secondary" as const
  }
}

function AgentInspector({
  workspace,
  workspaceSkills,
  tabRequest,
  node,
  agent,
  runs,
  tasks,
  triggers,
  inbox,
  permissionRequests,
  envRequests,
  catalog,
  activity,
  sessionViews,
  threadsByAgent,
  busy,
  attention,
  onInspectApproval,
  onAnswerQuestion,
  onOpenChat,
  onOpenSession,
  onEditAgent,
  onTogglePauseAgent,
  onRunPrompt,
  onSendSessionPrompt,
  onSteerRun,
  onStopRun,
  onContinueRun,
  onUpsertTask,
  onSetSubagentPermission,
  onInspectSession,
  onSessionEventsLoaded,
  onThreadsLoaded,
  onOpenOps,
  onOpenWorkspaceSettings,
}: {
  workspace: string
  workspaceSkills?: ReadonlyArray<string>
  tabRequest?: { tab: InspectorTab; seq: number }
  node: FlowNodeItem
  agent: HubAgentDto
  runs: HubRunDto[]
  tasks: HubTaskDto[]
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  catalog: WorkspaceCatalogDto | null
  activity?: HubAgentActivityDto
  sessionViews: Record<string, HubSessionViewState>
  threadsByAgent: Record<string, HubThreadSummaryDto[]>
  busy: boolean
  attention?: AttentionActionsController
  onInspectApproval?: (item: AttentionItem) => void
  onAnswerQuestion?: (item: AttentionItem) => void
  onOpenChat: (agentId: string) => void
  onOpenSession: (sessionId: string) => void
  onEditAgent: (agent: HubAgentDto) => void
  onTogglePauseAgent: (agent: HubAgentDto) => void
  onRunPrompt: (
    agentId: string,
    prompt: string,
    newThread?: boolean,
  ) => Promise<void>
  onSendSessionPrompt?: (sessionId: string, prompt: string) => Promise<void>
  onSteerRun: (runId: string, steer: string) => Promise<void>
  onStopRun: (runId: string) => Promise<void>
  onContinueRun: (runId: string) => Promise<void>
  onUpsertTask: (req: UpsertTaskRequest) => Promise<void>
  onSetSubagentPermission: (
    agentId: string,
    agentType: string,
    permission: HubPermissionLevel | null,
  ) => Promise<void>
  onInspectSession: (sessionId: string | null) => void
  onSessionEventsLoaded: (resp: HubSessionEventsResponse) => void
  onThreadsLoaded: (agentId: string, threads: HubThreadSummaryDto[]) => void
  onOpenOps: () => void
  onOpenWorkspaceSettings: () => void
}) {
  const [tab, setTab] = useState<InspectorTab>(tabRequest?.tab ?? "live")
  const [prevTabSeq, setPrevTabSeq] = useState(tabRequest?.seq ?? 0)
  const [selectedThreadId, setSelectedThreadId] = useState<string | null>(null)
  const [newThreadMode, setNewThreadMode] = useState(false)
  const [promptInput, setPromptInput] = useState("")
  const [newTaskTitle, setNewTaskTitle] = useState("")
  const [sending, setSending] = useState(false)
  const [diagnoseOpen, setDiagnoseOpen] = useState(true)
  const [diagnoseNow, setDiagnoseNow] = useState(() => Date.now())

  useEffect(() => {
    setSelectedThreadId(null)
    setNewThreadMode(false)
  }, [agent.id])

  useEffect(() => {
    if (tab !== "plan" || !diagnoseOpen) return
    const timer = window.setInterval(() => setDiagnoseNow(Date.now()), 15_000)
    return () => window.clearInterval(timer)
  }, [tab, diagnoseOpen])

  if (tabRequest && tabRequest.seq !== prevTabSeq) {
    setPrevTabSeq(tabRequest.seq)
    setTab(tabRequest.tab)
  }

  const agentRuns = useMemo(
    () =>
      runs
        .filter((r) => r.agent_id === agent.id)
        .sort((a, b) => b.started_at_ms - a.started_at_ms),
    [agent.id, runs],
  )
  const latestRunSessionId = agentRuns[0]?.session_id ?? null
  const threads = threadsByAgent[agent.id] ?? []
  const activeSessionId =
    selectedThreadId ??
    activity?.session_id ??
    threads[0]?.session_id ??
    latestRunSessionId ??
    null
  const sessionView = activeSessionId
    ? (sessionViews[activeSessionId] ?? null)
    : null

  useEffect(() => {
    let cancelled = false
    void hubApi
      .fetchAgentThreads(agent.id)
      .then((res) => {
        if (cancelled) return
        onThreadsLoaded(agent.id, res.threads)
        const sid =
          selectedThreadId ??
          activity?.session_id ??
          res.threads[0]?.session_id ??
          latestRunSessionId
        if (sid) {
          onInspectSession(sid)
          return hubApi.fetchHubSessionEvents(sid, null, 80).then((ev) => {
            if (!cancelled) onSessionEventsLoaded(ev)
          })
        }
        onInspectSession(null)
        return undefined
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [agent.id, latestRunSessionId, selectedThreadId])

  useEffect(() => {
    if (!activeSessionId) return
    onInspectSession(activeSessionId)
  }, [activeSessionId, onInspectSession])

  const agentTasks = useMemo(() => {
    const wsTasks = tasks.filter((t) => t.workspace === workspace)
    if (agent.role === "orchestrator") return wsTasks
    return wsTasks.filter((t) => t.assigned_agent_id === agent.id)
  }, [agent.id, agent.role, tasks, workspace])

  const activeRuns = agentRuns.filter(
    (r) =>
      r.state === "running" || r.state === "queued" || r.state === "parked",
  )
  const primaryActiveRun =
    activeRuns.find((r) => r.state === "running") ?? activeRuns[0] ?? null
  const finishedRuns = agentRuns.filter(
    (r) =>
      r.state !== "running" && r.state !== "queued" && r.state !== "parked",
  )
  const latestRun = primaryActiveRun ?? agentRuns[0] ?? null
  const runDiagnose = latestRun
    ? diagnoseRun(latestRun, agent, diagnoseNow, agentRuns)
    : null

  const ongoingTasks = agentTasks.filter(
    (t) =>
      t.status === "open" ||
      t.status === "in_progress" ||
      t.status === "blocked",
  )
  const doneTasks = agentTasks.filter((t) => t.status === "done")

  const pendingInbox = inbox.filter((i) => i.agent_id === agent.id)
  const pendingPerms = permissionRequests.filter(
    (p) =>
      p.worker_id === agent.id &&
      (p.status === "pending_orchestrator" || p.status === "escalated"),
  )
  const pendingEnvs = envRequests.filter(
    (e) =>
      e.worker_id === agent.id &&
      (e.status === "pending_orchestrator" ||
        e.status === "pending_user" ||
        e.status === "escalated"),
  )

  const agentAttentionItems = useMemo(
    () =>
      buildAttention(
        {
          inbox,
          permissionRequests,
          envRequests,
          runs,
          agents: [agent],
        },
        workspace,
      ).filter(
        (item) =>
          item.agentId === agent.id &&
          item.kind !== "failed_run" &&
          item.kind !== "trust",
      ),
    [agent, envRequests, inbox, permissionRequests, runs, workspace],
  )

  const entries = sessionView?.entries ?? []
  const loopState = sessionView?.loopState ?? null
  const loopDoneCount =
    loopState?.items.filter((it) => it.status === "done").length ?? 0
  const loopTotal = loopState?.items.length ?? 0

  const grantedSubagentMap = new Map(
    (agent.capabilities?.subagents ?? []).map((s) => [
      s.agent_type,
      s.permission,
    ]),
  )
  const subagentOptions = useMemo(() => {
    const ids = new Set<string>()
    for (const s of catalog?.subagents ?? []) ids.add(s.id)
    for (const g of agent.capabilities?.subagents ?? []) ids.add(g.agent_type)
    return [...ids].sort()
  }, [agent.capabilities?.subagents, catalog?.subagents])

  const agentTriggers = triggers.filter((t) => t.agent_id === agent.id)

  const canSteer =
    primaryActiveRun?.state === "running" || primaryActiveRun?.state === "parked"

  const submitInstruction = async (mode: "auto" | "steer" | "queue") => {
    const text = promptInput.trim()
    if (!text || sending || agent.state === "paused") return
    setSending(true)
    try {
      if (mode === "steer" && primaryActiveRun && canSteer) {
        await onSteerRun(primaryActiveRun.id, text)
      } else if (
        mode === "auto" &&
        !newThreadMode &&
        activeSessionId &&
        onSendSessionPrompt &&
        !primaryActiveRun
      ) {
        await onSendSessionPrompt(activeSessionId, text)
      } else {
        await onRunPrompt(agent.id, text, newThreadMode)
      }
      setPromptInput("")
      setNewThreadMode(false)
    } finally {
      setSending(false)
    }
  }

  const handlePromptKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault()
      void submitInstruction(canSteer ? "steer" : "auto")
    }
  }

  const handleAddTask = async (e: React.FormEvent) => {
    e.preventDefault()
    const title = newTaskTitle.trim()
    if (!title || sending) return
    setSending(true)
    try {
      await onUpsertTask({
        id: null,
        workspace,
        title,
        goal: title,
        status: "open",
        assigned_agent_id: agent.role === "worker" ? agent.id : null,
        active_run_id: null,
        summary: null,
      })
      setNewTaskTitle("")
    } finally {
      setSending(false)
    }
  }

  const handleCopy = (text: string) => {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(text).catch(() => {})
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="shrink-0 space-y-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-foreground text-sm truncate font-semibold">
            {agent.name}
          </span>
          <div className="flex shrink-0 items-center gap-1">
            <StatusBadge
              tone={agent.role === "orchestrator" ? "primary" : "secondary"}
            >
              {agent.role === "orchestrator" ? "Manager" : "worker"}
            </StatusBadge>
            <StatusBadge
              tone={statusTone(node.status)}
              pulse={node.status === "running"}
              dot={node.status !== "running"}
            >
              {node.status}
            </StatusBadge>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <p className="text-muted-foreground text-2xs truncate font-mono">
            {[agent.provider, agent.model].filter(Boolean).join("/") ||
              "workspace default"}
            {node.costUsd > 0 ? ` · $${node.costUsd.toFixed(4)}` : ""}
          </p>
          <div className="flex shrink-0 items-center gap-1">
            <Button type="button" size="xs" onClick={() => onOpenChat(agent.id)}>
              <HugeiconsIcon
                icon={MessageSquareIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Chat</span>
            </Button>
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={() => onEditAgent(agent)}
            >
              <HugeiconsIcon
                icon={PencilIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Configure</span>
            </Button>
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={busy}
              onClick={() => onTogglePauseAgent(agent)}
            >
              <HugeiconsIcon
                icon={agent.state === "paused" ? PlayIcon : PauseIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>{agent.state === "paused" ? "Resume" : "Pause"}</span>
            </Button>
          </div>
        </div>

        <SegmentedControl
          ariaLabel="Worker inspector section"
          value={tab}
          onChange={setTab}
          options={[
            {
              value: "live",
              label: "Live",
              badge:
                activeRuns.length > 0 ? (
                  <StatusBadge
                    tone="info"
                    aria-hidden="true"
                    className="px-1.5 py-0"
                  >
                    {activeRuns.length}
                  </StatusBadge>
                ) : undefined,
            },
            {
              value: "plan",
              label: "Plan",
              badge:
                ongoingTasks.length > 0 ? (
                  <Badge
                    variant="secondary"
                    aria-hidden="true"
                    className="text-3xs px-1.5 py-0"
                  >
                    {ongoingTasks.length}
                  </Badge>
                ) : undefined,
            },
            { value: "setup", label: "Setup" },
          ]}
        />
      </div>

      {tab === "live" && (
        <div className="flex min-h-0 flex-1 flex-col gap-2.5">
          {threads.length > 0 && (
            <div className="flex shrink-0 items-center gap-1.5">
              <Select
                value={activeSessionId ?? ""}
                onValueChange={(sid) => {
                  if (!sid) return
                  setSelectedThreadId(sid)
                  onInspectSession(sid)
                }}
              >
                <SelectTrigger
                  aria-label={`Select thread for ${agent.name}`}
                  className="h-7 flex-1 text-xs"
                >
                  <SelectValue placeholder="Active thread" />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  {threads.map((t) => (
                    <SelectItem key={t.session_id} value={t.session_id}>
                      {t.title || t.session_id.slice(0, 8)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              {primaryActiveRun && (
                <Button
                  type="button"
                  size="xs"
                  variant="destructive"
                  disabled={busy}
                  onClick={() => void onStopRun(primaryActiveRun.id)}
                >
                  <HugeiconsIcon
                    icon={SquareIcon}
                    strokeWidth={2}
                    className="size-2.5"
                    aria-hidden="true"
                  />
                  <span>Stop</span>
                </Button>
              )}
            </div>
          )}

          {threads.length === 0 && primaryActiveRun && (
            <div className="flex shrink-0 items-center justify-between gap-2 rounded-lg border border-border bg-card px-2.5 py-1.5 text-xs">
              <span className="text-foreground font-medium">
                Active run ({primaryActiveRun.state})
              </span>
              <Button
                type="button"
                size="xs"
                variant="destructive"
                disabled={busy}
                onClick={() => void onStopRun(primaryActiveRun.id)}
              >
                <HugeiconsIcon
                  icon={SquareIcon}
                  strokeWidth={2}
                  className="size-2.5"
                  aria-hidden="true"
                />
                <span>Stop</span>
              </Button>
            </div>
          )}

          {agentAttentionItems.length > 0 &&
            (attention ? (
              <div className="max-h-48 shrink-0 space-y-2 overflow-y-auto pr-0.5">
                {agentAttentionItems.map((item) => (
                  <AttentionItemCard
                    key={item.id}
                    item={item}
                    showAgent={false}
                    busy={attention.busyKeys.has(item.id)}
                    error={attention.errorByKey[item.id] ?? null}
                    envDraft={attention.envDraftByKey[item.id] ?? ""}
                    onEnvDraftChange={(val) =>
                      attention.onEnvDraftChange(item.id, val)
                    }
                    onApprove={attention.onApprove}
                    onAllowSession={attention.onAllowSession}
                    onDecline={attention.onDecline}
                    onProvideEnv={attention.onProvideEnv}
                    onInspectApproval={onInspectApproval}
                    onAnswer={onAnswerQuestion}
                  />
                ))}
              </div>
            ) : (
              <div className="border-warning/30 bg-status-warning-bg shrink-0 space-y-1.5 rounded-lg border p-2.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-warning flex items-center gap-1 text-xs font-semibold">
                    <HugeiconsIcon
                      icon={Alert02Icon}
                      strokeWidth={2}
                      className="size-3.5"
                      aria-hidden="true"
                    />
                    <span>
                      Waiting (
                      {pendingInbox.length +
                        pendingPerms.length +
                        pendingEnvs.length}
                      )
                    </span>
                  </span>
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={onOpenOps}
                  >
                    Open Ops
                  </Button>
                </div>
                {pendingInbox.map((item) => (
                  <div
                    key={`${item.session_id}:${item.request_id}`}
                    className="text-2xs text-foreground truncate"
                  >
                    {item.questions?.[0]?.question ||
                      item.preview?.title ||
                      item.kind}
                  </div>
                ))}
                {pendingPerms.map((p) => (
                  <div key={p.id} className="text-2xs text-foreground truncate">
                    Permission {p.kind}: {p.target} ({p.requested_level})
                  </div>
                ))}
                {pendingEnvs.map((ev) => (
                  <div key={ev.id} className="text-2xs text-foreground truncate">
                    Env {ev.key}: {ev.reason || ev.status}
                  </div>
                ))}
              </div>
            ))}

          <WorkerThinkingStream
            sessionView={sessionView}
            activity={activity}
            isRunning={node.status === "running"}
            onCopy={handleCopy}
          />

          <div className="border-border bg-card shrink-0 space-y-2 rounded-xl border p-2.5">
            {agent.state === "paused" ? (
              <div className="flex items-center justify-between gap-2 text-xs">
                <span className="text-warning font-medium">
                  Worker is paused.
                </span>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  disabled={busy}
                  onClick={() => onTogglePauseAgent(agent)}
                >
                  Resume worker
                </Button>
              </div>
            ) : (
              <>
                <Textarea
                  aria-label={
                    agent.role === "orchestrator"
                      ? "Order or message manager"
                      : `Instruct ${agent.name}`
                  }
                  value={promptInput}
                  onChange={(e) => setPromptInput(e.target.value)}
                  onKeyDown={handlePromptKeyDown}
                  rows={2}
                  placeholder={
                    canSteer
                      ? `Steer or queue instruction for ${agent.name}…`
                      : agent.role === "orchestrator"
                        ? "Give order or ask manager…"
                        : `Instruct ${agent.name}… (Enter to send)`
                  }
                  className="max-h-32 min-h-14 resize-none border-0 bg-transparent p-1 text-xs focus-visible:ring-0"
                />
                <div className="border-border/60 flex items-center justify-between gap-2 border-t pt-2">
                  <label className="text-muted-foreground text-2xs flex cursor-pointer items-center gap-1.5 select-none">
                    <input
                      type="checkbox"
                      checked={newThreadMode}
                      onChange={(e) => setNewThreadMode(e.target.checked)}
                      className="accent-primary size-3.5 rounded"
                    />
                    <span>New thread</span>
                  </label>
                  <div className="flex items-center gap-1.5">
                    {canSteer ? (
                      <>
                        <Button
                          type="button"
                          size="xs"
                          variant="outline"
                          disabled={busy || sending || !promptInput.trim()}
                          onClick={() => void submitInstruction("queue")}
                        >
                          Queue
                        </Button>
                        <Button
                          type="button"
                          size="xs"
                          disabled={busy || sending || !promptInput.trim()}
                          onClick={() => void submitInstruction("steer")}
                        >
                          <HugeiconsIcon
                            icon={ZapIcon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>Steer</span>
                        </Button>
                      </>
                    ) : (
                      <Button
                        type="button"
                        size="xs"
                        disabled={busy || sending || !promptInput.trim()}
                        onClick={() => void submitInstruction("auto")}
                      >
                        <HugeiconsIcon
                          icon={SentIcon}
                          strokeWidth={2}
                          className="size-3"
                          aria-hidden="true"
                        />
                        <span>Send</span>
                      </Button>
                    )}
                  </div>
                </div>
              </>
            )}
          </div>
        </div>
      )}

      {tab === "plan" && (
        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
          <div className="space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-muted-foreground text-2xs font-semibold uppercase">
                Active Loop Plan
              </span>
              {loopState && (
                <Badge variant="outline" className="text-3xs">
                  phase: {loopState.phase} · {loopDoneCount}/{loopTotal}
                </Badge>
              )}
            </div>
            {!loopState ? (
              <p className="text-muted-foreground text-2xs">
                No loop plan recorded on this thread yet.
              </p>
            ) : (
              <div className="border-border bg-card space-y-2 rounded-xl border p-2.5 text-xs">
                {loopState.objective && (
                  <div className="text-foreground font-semibold">
                    {loopState.objective}
                  </div>
                )}
                {loopState.doneWhen.length > 0 && (
                  <div className="text-muted-foreground text-2xs space-y-0.5">
                    <div className="font-medium">Done when:</div>
                    {loopState.doneWhen.map((d, i) => (
                      <div key={i} className="truncate">
                        • {d}
                      </div>
                    ))}
                  </div>
                )}
                <div className="space-y-1">
                  {loopState.items.map((item) => (
                    <div
                      key={item.id}
                      className="border-border bg-background flex items-start gap-2 rounded-lg border px-2 py-1.5"
                    >
                      <span
                        className={cn(
                          "text-3xs mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full border",
                          item.status === "done"
                            ? "border-success/50 bg-status-success-bg text-success"
                            : item.status === "failed"
                              ? "border-destructive/50 bg-status-error-bg text-destructive"
                              : "border-border text-muted-foreground",
                        )}
                      >
                        {item.status === "done" ? (
                          <HugeiconsIcon
                            icon={Tick02Icon}
                            strokeWidth={2.5}
                            className="size-2.5"
                            aria-hidden="true"
                          />
                        ) : (
                          item.id
                        )}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div
                          className={cn(
                            "text-2xs leading-snug",
                            item.status === "done"
                              ? "text-muted-foreground"
                              : item.status === "failed"
                                ? "text-destructive"
                                : "text-foreground",
                          )}
                        >
                          {item.text}
                        </div>
                        {item.observation && (
                          <div className="text-faint text-3xs mt-0.5 line-clamp-2">
                            {item.observation}
                          </div>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>

          <div className="border-border space-y-2 border-t pt-3">
            <div className="text-muted-foreground text-2xs font-semibold uppercase">
              {agent.role === "orchestrator"
                ? `Workspace tasks (${agentTasks.length})`
                : `Assigned tasks (${agentTasks.length})`}
            </div>
            <form
              onSubmit={(e) => void handleAddTask(e)}
              className="flex gap-1.5"
            >
              <Input
                aria-label="New task title"
                value={newTaskTitle}
                onChange={(e) => setNewTaskTitle(e.target.value)}
                placeholder="Add task to plan…"
                className="h-7 text-xs"
              />
              <Button
                type="submit"
                size="xs"
                variant="outline"
                disabled={busy || sending || !newTaskTitle.trim()}
              >
                <HugeiconsIcon
                  icon={Add01Icon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Add</span>
              </Button>
            </form>
            {ongoingTasks.map((task) => (
              <div
                key={task.id}
                className="border-border bg-card flex items-center justify-between gap-2 rounded-lg border p-2 text-xs"
              >
                <div className="min-w-0 flex-1">
                  <div className="text-foreground truncate font-medium">
                    {task.title}
                  </div>
                  {task.goal && task.goal !== task.title && (
                    <div className="text-muted-foreground text-2xs truncate">
                      {task.goal}
                    </div>
                  )}
                </div>
                <Select
                  value={task.status}
                  onValueChange={(next) => {
                    if (!next) return
                    void onUpsertTask({
                      id: task.id,
                      workspace: task.workspace,
                      title: task.title,
                      goal: task.goal,
                      status: next as HubTaskStatus,
                      assigned_agent_id: task.assigned_agent_id,
                      active_run_id: task.active_run_id,
                      summary: task.summary,
                    })
                  }}
                >
                  <SelectTrigger
                    aria-label={`Status for ${task.title}`}
                    className="h-6 w-26 text-xs"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    {TASK_STATUSES.map((st) => (
                      <SelectItem key={st} value={st}>
                        {st}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            ))}
            {doneTasks.map((task) => (
              <div
                key={task.id}
                className="border-border bg-muted/20 flex items-center justify-between gap-2 rounded-lg border p-2 text-xs"
              >
                <span className="text-muted-foreground min-w-0 flex-1 truncate">
                  {task.title}
                </span>
                <StatusBadge tone="success">done</StatusBadge>
              </div>
            ))}
          </div>

          <div className="border-border space-y-1.5 border-t pt-3">
            <button
              type="button"
              aria-expanded={diagnoseOpen}
              onClick={() => {
                setDiagnoseNow(Date.now())
                setDiagnoseOpen((v) => !v)
              }}
              className="text-muted-foreground hover:text-foreground text-2xs inline-flex min-h-6 items-center gap-1 font-semibold uppercase"
            >
              Diagnose {diagnoseOpen ? "▾" : "▸"}
            </button>
            {diagnoseOpen &&
              (runDiagnose ? (
                <div className="border-border bg-card space-y-1 rounded-lg border p-2.5 text-xs">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="text-muted-foreground">State</span>
                    <span className="font-mono tabular-nums">
                      {runDiagnose.run.state}
                      {runDiagnose.run.parked_reason
                        ? ` (${runDiagnose.run.parked_reason})`
                        : ""}
                    </span>
                  </div>
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="text-muted-foreground">Origin</span>
                    <span className="font-mono tabular-nums">
                      {runDiagnose.run.origin}
                    </span>
                  </div>
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="text-muted-foreground">
                      Estimated cost
                    </span>
                    <span className="font-mono tabular-nums">
                      {formatCostUsd(runDiagnose.costUsd)}
                    </span>
                  </div>
                  {runDiagnose.capUsd != null && (
                    <div className="flex items-baseline justify-between gap-2">
                      <span className="text-muted-foreground">Cost cap</span>
                      <span className="font-mono tabular-nums">
                        {formatCostUsd(runDiagnose.agentWindowSpendUsd)} /{" "}
                        {formatCostUsd(runDiagnose.capUsd)} (
                        {runDiagnose.costWindow})
                      </span>
                    </div>
                  )}
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="text-muted-foreground">Duration</span>
                    <span className="font-mono tabular-nums">
                      {formatDurationMs(runDiagnose.durationMs)}
                    </span>
                  </div>
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="text-muted-foreground">Last event</span>
                    <span className="font-mono tabular-nums">
                      {runDiagnose.lastEventAgeMs != null
                        ? `${formatDurationMs(runDiagnose.lastEventAgeMs)} ago`
                        : "—"}
                    </span>
                  </div>
                  {runDiagnose.run.error && (
                    <p className="text-destructive text-2xs line-clamp-2">
                      {runDiagnose.run.error}
                    </p>
                  )}
                </div>
              ) : (
                <p className="text-muted-foreground text-2xs">No runs yet.</p>
              ))}
          </div>

          {finishedRuns.length > 0 && (
            <div className="border-border space-y-1.5 border-t pt-3">
              <div className="text-muted-foreground text-2xs font-semibold uppercase">
                Run history ({finishedRuns.length})
              </div>
              {finishedRuns.slice(0, 6).map((run) => (
                <div
                  key={run.id}
                  className="border-border bg-card space-y-1 rounded-lg border p-2 text-xs"
                >
                  <div className="flex items-center justify-between gap-1.5">
                    <StatusBadge
                      tone={run.state === "done" ? "success" : "destructive"}
                    >
                      {run.state}
                    </StatusBadge>
                    <div className="flex items-center gap-1">
                      {run.est_cost_usd != null && (
                        <span className="text-muted-foreground text-3xs font-mono tabular-nums">
                          ${run.est_cost_usd.toFixed(4)}
                        </span>
                      )}
                      <Button
                        type="button"
                        size="xs"
                        variant="ghost"
                        onClick={() => void onContinueRun(run.id)}
                      >
                        Continue
                      </Button>
                      <Button
                        type="button"
                        size="xs"
                        variant="ghost"
                        onClick={() => onOpenSession(run.session_id)}
                      >
                        Thread
                      </Button>
                    </div>
                  </div>
                  <p className="text-muted-foreground text-2xs line-clamp-2">
                    {run.error || run.prompt}
                  </p>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {tab === "setup" && (
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto pr-1">
          <div className="border-border bg-card space-y-1.5 rounded-xl border p-2.5">
            <div className="text-muted-foreground text-2xs font-semibold uppercase">
              Permissions & execution
            </div>
            <div className="flex flex-wrap gap-1">
              <Badge variant="secondary" className="text-3xs">
                profile: {agent.tool_profile}
              </Badge>
              <Badge variant="outline" className="text-3xs">
                approval: {agent.approval_mode}
              </Badge>
              <Badge variant="outline" className="text-3xs">
                isolation: {agent.workspace_isolation}
              </Badge>
              <Badge variant="outline" className="text-3xs">
                notify: {agent.notify_manager}
              </Badge>
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="text-muted-foreground text-2xs font-semibold uppercase">
              Managed subagents
            </div>
            {subagentOptions.length === 0 ? (
              <p className="text-muted-foreground text-2xs">
                No subagents discovered in workspace.
              </p>
            ) : (
              <div className="space-y-1.5">
                {subagentOptions.map((subId) => {
                  const perm = grantedSubagentMap.get(subId) ?? OFF_VALUE
                  const cat = catalog?.subagents.find((s) => s.id === subId)
                  return (
                    <div
                      key={subId}
                      className="border-border bg-card flex items-center justify-between gap-2 rounded-lg border px-2 py-1.5 text-xs"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="text-foreground truncate font-medium">
                          {subId}
                        </div>
                        {cat?.description && (
                          <div className="text-muted-foreground text-3xs truncate">
                            {cat.description}
                          </div>
                        )}
                      </div>
                      <Select
                        value={perm}
                        disabled={busy}
                        onValueChange={(next) => {
                          if (!next) return
                          void onSetSubagentPermission(
                            agent.id,
                            subId,
                            next === OFF_VALUE
                              ? null
                              : (next as HubPermissionLevel),
                          )
                        }}
                      >
                        <SelectTrigger
                          aria-label={`Subagent ${subId} permission`}
                          className="h-6 w-22 text-xs"
                        >
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent alignItemWithTrigger={false}>
                          <SelectItem value={OFF_VALUE}>off</SelectItem>
                          <SelectItem value="allow">allow</SelectItem>
                          <SelectItem value="ask">ask</SelectItem>
                          <SelectItem value="deny">deny</SelectItem>
                        </SelectContent>
                      </Select>
                    </div>
                  )
                })}
              </div>
            )}
          </div>

          <div className="border-border space-y-2 border-t pt-3">
            <div className="text-muted-foreground text-2xs font-semibold uppercase">
              Skills & capabilities
            </div>
            {(workspaceSkills ?? []).length > 0 && (
              <div className="space-y-1">
                <div className="text-muted-foreground text-3xs font-medium">
                  Workspace skills
                </div>
                <div className="flex flex-wrap gap-1">
                  {(workspaceSkills ?? []).map((skill) => (
                    <Badge key={skill} variant="secondary" className="text-3xs">
                      {skill}
                    </Badge>
                  ))}
                </div>
              </div>
            )}
            <div className="flex flex-wrap gap-1">
              {(agent.capabilities?.mcp_servers ?? []).map((m) => (
                <Badge key={m.server} variant="outline" className="text-3xs">
                  mcp:{m.server} ({m.permission})
                </Badge>
              ))}
              {(agent.capabilities?.tools ?? []).map((t) => (
                <Badge key={t.tool} variant="outline" className="text-3xs">
                  tool:{t.tool} ({t.permission})
                </Badge>
              ))}
              {(agent.capabilities?.working_dirs ?? []).map((d) => (
                <Badge key={d.path} variant="outline" className="text-3xs">
                  dir:{d.path.split("/").pop() || d.path} ({d.permission})
                </Badge>
              ))}
              {(agent.capabilities?.env_vars ?? []).map((ev) => (
                <Badge key={ev.name} variant="outline" className="text-3xs">
                  env:{ev.name} ({ev.permission})
                </Badge>
              ))}
              {agentTriggers.map((tr) => (
                <Badge key={tr.id} variant="secondary" className="text-3xs">
                  {tr.kind}:{tr.spec}
                </Badge>
              ))}
            </div>
            <div className="flex flex-wrap gap-1.5">
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={() => onEditAgent(agent)}
              >
                Edit full agent settings
              </Button>
              <Button
                type="button"
                size="xs"
                variant="ghost"
                onClick={onOpenWorkspaceSettings}
              >
                Workspace settings
              </Button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

export function FlowInspector(props: FlowInspectorProps) {
  const {
    workspace,
    selectedNode,
    selectedEdge,
    agents,
    runs,
    tasks,
    triggers,
    inbox,
    permissionRequests,
    envRequests,
    catalog,
    activitiesByAgent,
    sessionViews,
    threadsByAgent,
    busy,
    onClose,
  } = props

  const [delegatePrompt, setDelegatePrompt] = useState("")
  const [sending, setSending] = useState(false)
  const { size: inspectorWidth, handleProps: inspectorHandleProps } =
    useResizablePanel({
      storageKey: "hub-flow-inspector",
      defaultSize: 440,
      minSize: 360,
      maxSize: 680,
      edge: "left",
      label: "Resize workflow inspector",
    })

  if (!selectedNode && !selectedEdge) {
    return null
  }

  const matchedAgent =
    (selectedNode?.kind === "orchestrator" ||
      selectedNode?.kind === "worker") &&
    selectedNode.agentId !== undefined
      ? agents.find((a) => a.id === selectedNode.agentId)
      : undefined

  const subagentOwner =
    selectedNode?.kind === "subagent" && selectedNode.parentAgentId
      ? agents.find((a) => a.id === selectedNode.parentAgentId)
      : undefined
  const subagentCat =
    selectedNode?.kind === "subagent" && selectedNode.resourceKey
      ? catalog?.subagents.find((s) => s.id === selectedNode.resourceKey)
      : undefined
  const subagentPerm: string =
    subagentOwner && selectedNode?.resourceKey
      ? (subagentOwner.capabilities?.subagents?.find(
          (s) => s.agent_type === selectedNode.resourceKey,
        )?.permission ?? "allow")
      : "allow"

  return (
    <>
      <ResizeHandle
        orientation="vertical"
        handleProps={inspectorHandleProps}
        className="hidden md:flex"
      />
      <aside
        aria-label="Workflow inspector"
        style={{ ["--flow-inspector-w" as string]: `${inspectorWidth}px` }}
        className="border-sidebar-border bg-sidebar flex w-[min(92vw,var(--flow-inspector-w))] shrink-0 flex-col border-l md:w-[var(--flow-inspector-w)]"
      >
        <div className="border-sidebar-border flex h-11 shrink-0 items-center justify-between gap-2 border-b px-3.5">
          <span className="text-foreground min-w-0 truncate text-xs font-semibold">
            {selectedEdge
              ? `${selectedEdge.fromLabel} → ${selectedEdge.toLabel}`
              : selectedNode?.kind === "subagent"
                ? `Subagent · ${selectedNode.title}`
                : matchedAgent
                  ? `${matchedAgent.role === "orchestrator" ? "Manager" : "Worker"} · ${matchedAgent.name}`
                  : "Inspector"}
          </span>
          <Button
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label="Close inspector"
            onClick={onClose}
          >
            <HugeiconsIcon
              icon={Cancel01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </Button>
        </div>

        <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-3">
          {selectedEdge ? (
            <div className="space-y-3 overflow-y-auto">
              <div className="flex items-center justify-between gap-2">
                <Badge variant="outline">{selectedEdge.kind}</Badge>
                <Badge variant="secondary">{selectedEdge.bubbleKind}</Badge>
              </div>
              <div className="border-border bg-card rounded-xl border p-2.5 text-xs">
                <div className="text-muted-foreground text-2xs mb-1 font-medium">
                  {selectedEdge.fromLabel} → {selectedEdge.toLabel}
                </div>
                <p className="text-foreground whitespace-pre-wrap">
                  {selectedEdge.bubbleText || "No active message"}
                </p>
              </div>

              {selectedEdge.kind === "manages" &&
                selectedEdge.targetAgentId && (
                  <form
                    onSubmit={(e) => {
                      e.preventDefault()
                      const text = delegatePrompt.trim()
                      if (!text || !selectedEdge.targetAgentId || sending)
                        return
                      setSending(true)
                      void props
                        .onRunPrompt(selectedEdge.targetAgentId, text)
                        .then(() => setDelegatePrompt(""))
                        .finally(() => setSending(false))
                    }}
                    className="space-y-2"
                  >
                    <label
                      htmlFor="edge-delegate-input"
                      className="text-muted-foreground text-2xs block font-medium"
                    >
                      Delegate task to {selectedEdge.toLabel}
                    </label>
                    <div className="flex gap-1.5">
                      <Input
                        id="edge-delegate-input"
                        value={delegatePrompt}
                        onChange={(e) => setDelegatePrompt(e.target.value)}
                        placeholder="Send delegation prompt…"
                      />
                      <Button
                        type="submit"
                        size="xs"
                        disabled={busy || sending || !delegatePrompt.trim()}
                      >
                        Send
                      </Button>
                    </div>
                  </form>
                )}

              {selectedEdge.deletable &&
                selectedEdge.agentId &&
                selectedEdge.resourceKey && (
                  <div className="space-y-2.5">
                    <div className="space-y-1">
                      <label
                        htmlFor="edge-permission-select"
                        className="text-muted-foreground text-2xs block font-medium"
                      >
                        Subagent permission
                      </label>
                      <Select
                        value={selectedEdge.permission ?? "ask"}
                        disabled={busy}
                        onValueChange={(v) => {
                          if (
                            !v ||
                            !selectedEdge.agentId ||
                            !selectedEdge.resourceKey
                          )
                            return
                          void props.onSetSubagentPermission(
                            selectedEdge.agentId,
                            selectedEdge.resourceKey,
                            v as HubPermissionLevel,
                          )
                        }}
                      >
                        <SelectTrigger
                          id="edge-permission-select"
                          className="w-full"
                        >
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent alignItemWithTrigger={false}>
                          <SelectItem value="allow">allow</SelectItem>
                          <SelectItem value="ask">ask</SelectItem>
                          <SelectItem value="deny">deny</SelectItem>
                        </SelectContent>
                      </Select>
                    </div>

                    <Button
                      type="button"
                      size="xs"
                      variant="destructive"
                      disabled={busy}
                      onClick={() => {
                        if (!selectedEdge.agentId || !selectedEdge.resourceKey)
                          return
                        void props.onSetSubagentPermission(
                          selectedEdge.agentId,
                          selectedEdge.resourceKey,
                          null,
                        )
                      }}
                    >
                      <HugeiconsIcon
                        icon={Unlink01Icon}
                        strokeWidth={2}
                        className="size-3"
                        aria-hidden="true"
                      />
                      <span>Remove subagent</span>
                    </Button>
                  </div>
                )}
            </div>
          ) : matchedAgent && selectedNode ? (
            <AgentInspector
              workspace={workspace}
              workspaceSkills={props.workspaceSkills}
              tabRequest={props.tabRequest}
              node={selectedNode}
              agent={matchedAgent}
              runs={runs}
              tasks={tasks}
              triggers={triggers}
              inbox={inbox}
              permissionRequests={permissionRequests}
              envRequests={envRequests}
              catalog={catalog}
              activity={activitiesByAgent[matchedAgent.id]}
              sessionViews={sessionViews}
              threadsByAgent={threadsByAgent}
              busy={busy}
              attention={props.attention}
              onInspectApproval={props.onInspectApproval}
              onAnswerQuestion={props.onAnswerQuestion}
              onOpenChat={props.onOpenChat}
              onOpenSession={props.onOpenSession}
              onEditAgent={props.onEditAgent}
              onTogglePauseAgent={props.onTogglePauseAgent}
              onRunPrompt={props.onRunPrompt}
              onSendSessionPrompt={props.onSendSessionPrompt}
              onSteerRun={props.onSteerRun}
              onStopRun={props.onStopRun}
              onContinueRun={props.onContinueRun}
              onUpsertTask={props.onUpsertTask}
              onSetSubagentPermission={props.onSetSubagentPermission}
              onInspectSession={props.onInspectSession}
              onSessionEventsLoaded={props.onSessionEventsLoaded}
              onThreadsLoaded={props.onThreadsLoaded}
              onOpenOps={props.onOpenOps}
              onOpenWorkspaceSettings={props.onOpenWorkspaceSettings}
            />
          ) : selectedNode?.kind === "subagent" &&
            subagentOwner &&
            selectedNode.resourceKey ? (
            <div className="space-y-3 overflow-y-auto">
              <div className="flex items-center justify-between gap-2">
                <span className="text-foreground text-md truncate font-semibold">
                  {selectedNode.title}
                </span>
                <Badge variant="secondary">
                  {subagentCat?.read_only ? "read-only" : "subagent"}
                </Badge>
              </div>
              <p className="text-muted-foreground text-xs">
                {subagentCat?.description ?? selectedNode.subtitle}
              </p>
              <div className="text-2xs text-muted-foreground">
                Managed by{" "}
                <span className="text-foreground font-semibold">
                  {subagentOwner.name}
                </span>
              </div>
              <div className="space-y-1">
                <label
                  htmlFor="subagent-node-permission"
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Permission
                </label>
                <Select
                  value={subagentPerm}
                  disabled={busy}
                  onValueChange={(v) => {
                    if (!v || !selectedNode.resourceKey) return
                    void props.onSetSubagentPermission(
                      subagentOwner.id,
                      selectedNode.resourceKey,
                      v === OFF_VALUE ? null : (v as HubPermissionLevel),
                    )
                  }}
                >
                  <SelectTrigger
                    id="subagent-node-permission"
                    className="w-full"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value={OFF_VALUE}>off</SelectItem>
                    <SelectItem value="allow">allow</SelectItem>
                    <SelectItem value="ask">ask</SelectItem>
                    <SelectItem value="deny">deny</SelectItem>
                  </SelectContent>
                </Select>
              </div>
            </div>
          ) : null}
        </div>
      </aside>
    </>
  )
}
