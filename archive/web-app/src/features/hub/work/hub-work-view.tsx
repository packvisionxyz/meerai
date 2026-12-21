import {
  Add01Icon,
  Delete02Icon,
  PlayIcon,
  SquareIcon,
  Wrench01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  HubAgentDto,
  HubCleanupScope,
  HubRunDto,
  HubRunState,
  HubTaskDto,
  HubTaskStatus,
} from "@/protocol/generated"
import type { HubWorkTab } from "@/state/hub-reducer.ts"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { Pending } from "@/components/pending.tsx"
import { SectionCard } from "@/components/section-card.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatStrip } from "@/components/stat-strip.tsx"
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
import { HubPage } from "@/features/hub/hub-page.tsx"
import { RemoveSessionDialog } from "@/features/hub/modals/remove-session-dialog.tsx"
import { useHubActionMap } from "@/features/hub/use-hub-action.ts"
import * as hubApi from "@/transport/hub-api.ts"

export interface HubWorkViewProps {
  workspace: string
  agents: ReadonlyArray<HubAgentDto>
  tasks: ReadonlyArray<HubTaskDto>
  runs: ReadonlyArray<HubRunDto>
  viewTab?: HubWorkTab
  onChangeViewTab?: (tab: HubWorkTab) => void
  onOpenSession: (sessionId: string) => void
  onRefresh?: () => void
  onError: (msg: string) => void
}

function runStateVariant(state: HubRunState) {
  if (state === "running" || state === "queued") return "info" as const
  if (state === "parked") return "warning" as const
  if (state === "failed" || state === "cancelled" || state === "interrupted")
    return "destructive" as const
  if (state === "done") return "success" as const
  return "secondary" as const
}

const TASK_STATUSES: ReadonlyArray<HubTaskStatus> = [
  "open",
  "in_progress",
  "blocked",
  "done",
  "cancelled",
]

export function HubWorkView({
  workspace,
  agents,
  tasks,
  runs,
  viewTab: controlledViewTab,
  onChangeViewTab,
  onOpenSession,
  onRefresh,
  onError,
}: HubWorkViewProps) {
  const [localViewTab, setLocalViewTab] = useState<HubWorkTab>("active")
  const viewTab = controlledViewTab ?? localViewTab
  const setViewTab = (next: HubWorkTab) => {
    setLocalViewTab(next)
    onChangeViewTab?.(next)
  }
  const [taskTitle, setTaskTitle] = useState("")
  const [taskGoal, setTaskGoal] = useState("")
  const [amendId, setAmendId] = useState<string | null>(null)
  const [amendPrompt, setAmendPrompt] = useState("")
  const [deleteTaskTarget, setDeleteTaskTarget] = useState<HubTaskDto | null>(
    null,
  )
  const [deleteRunTarget, setDeleteRunTarget] = useState<HubRunDto | null>(null)
  const [removeSessionId, setRemoveSessionId] = useState<string | null>(null)
  const [savedSummaryBanner, setSavedSummaryBanner] = useState<{
    summary: string
    usedFallback: boolean
  } | null>(null)
  const [confirmCleanup, setConfirmCleanup] = useState(false)
  const [cleanupScope, setCleanupScope] =
    useState<HubCleanupScope>("idle_sessions")
  const actions = useHubActionMap()

  const wsAgents = agents.filter((a) => a.workspace === workspace)
  const agentMap = new Map(wsAgents.map((a) => [a.id, a]))
  const wsAgentIds = new Set(wsAgents.map((a) => a.id))
  const wsTasks = tasks.filter((t) => t.workspace === workspace)
  const wsRuns = runs
    .filter((r) => wsAgentIds.has(r.agent_id))
    .sort((a, b) => b.started_at_ms - a.started_at_ms)

  const activeTasks = wsTasks.filter(
    (t) => t.status !== "done" && t.status !== "cancelled",
  )
  const historyTasks = wsTasks.filter(
    (t) => t.status === "done" || t.status === "cancelled",
  )
  const activeRuns = wsRuns.filter(
    (r) =>
      r.state === "queued" || r.state === "running" || r.state === "parked",
  )
  const historyRuns = wsRuns.filter(
    (r) =>
      r.state !== "queued" && r.state !== "running" && r.state !== "parked",
  )

  const handleAddTask = async () => {
    const orchestrator =
      wsAgents.find((a) => a.role === "orchestrator") ?? wsAgents[0]
    if (!orchestrator || !taskTitle.trim()) return
    try {
      await hubApi.upsertHubTask({
        id: null,
        workspace,
        title: taskTitle.trim(),
        goal: taskGoal.trim() || taskTitle.trim(),
        status: "open",
        assigned_agent_id: null,
        active_run_id: null,
        summary: null,
      })
      setTaskTitle("")
      setTaskGoal("")
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to save task")
    }
  }

  const renderTaskRow = (task: HubTaskDto) => {
    const statusKey = `task-status:${task.id}`
    const deleteKey = `task-delete:${task.id}`
    const busy = actions.statusOf(statusKey) === "pending"
    const error = actions.errorOf(statusKey) ?? actions.errorOf(deleteKey)
    return (
      <li
        key={task.id}
        aria-label={`Task ${task.title}, ${task.status}`}
        className="flex flex-wrap items-center gap-3 py-2.5"
      >
        <div className="min-w-0 flex-1">
          <div className="text-foreground font-medium">{task.title}</div>
          <p className="text-muted-foreground text-2xs truncate">{task.goal}</p>
          {error && <Pending status="error" label={error} className="mt-1" />}
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {busy && <Pending status="pending" />}
          <Select
            value={task.status}
            disabled={busy}
            onValueChange={(v) => {
              if (!v) return
              void actions.run(
                statusKey,
                () =>
                  hubApi.upsertHubTask({
                    id: task.id,
                    workspace: task.workspace,
                    title: task.title,
                    goal: task.goal,
                    status: v as HubTaskStatus,
                    assigned_agent_id: task.assigned_agent_id,
                    active_run_id: task.active_run_id,
                    summary: task.summary,
                  }),
                "Failed to update task status",
              )
            }}
          >
            <SelectTrigger
              aria-label={`Status for ${task.title}`}
              className="w-32"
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
          <Button
            type="button"
            size="icon-sm"
            variant="ghost"
            aria-label={`Delete task ${task.title}`}
            disabled={busy}
            onClick={() => setDeleteTaskTarget(task)}
          >
            <HugeiconsIcon
              icon={Delete02Icon}
              strokeWidth={2}
              className="text-destructive size-3.5"
              aria-hidden="true"
            />
          </Button>
        </div>
      </li>
    )
  }

  const renderRunRow = (run: HubRunDto) => {
    const agent = agentMap.get(run.agent_id)
    const isActive =
      run.state === "running" ||
      run.state === "queued" ||
      run.state === "parked"
    const canAmend = run.state === "running" || run.state === "parked"
    const stopKey = `run-stop:${run.id}`
    const continueKey = `run-continue:${run.id}`
    const deleteKey = `run-delete:${run.id}`
    const busy =
      actions.statusOf(stopKey) === "pending" ||
      actions.statusOf(continueKey) === "pending" ||
      actions.statusOf(deleteKey) === "pending"
    const error =
      actions.errorOf(stopKey) ??
      actions.errorOf(continueKey) ??
      actions.errorOf(deleteKey)
    return (
      <li key={run.id} className="space-y-2 py-3">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-foreground font-semibold">
            {agent?.name ?? run.agent_id}
          </span>
          <StatusBadge tone={runStateVariant(run.state)}>
            {run.state}
          </StatusBadge>
          <Badge variant="outline">{run.origin}</Badge>
          {run.est_cost_usd != null && (
            <span className="text-faint text-2xs font-mono tabular-nums">
              ${run.est_cost_usd.toFixed(4)}
            </span>
          )}
          {busy && <Pending status="pending" label="Working…" />}
          <div className="ml-auto flex flex-wrap items-center gap-1">
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={() => onOpenSession(run.session_id)}
            >
              Chat
            </Button>
            {canAmend && (
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={() => {
                  setAmendId(amendId === run.id ? null : run.id)
                  setAmendPrompt("")
                }}
              >
                Amend
              </Button>
            )}
            {!isActive && (
              <>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  disabled={busy}
                  onClick={() =>
                    void actions.run(
                      continueKey,
                      () =>
                        hubApi.continueHubRun(run.id, {
                          prompt: "Continue from where you left off.",
                          inspected: false,
                          inspection_note: null,
                        }),
                      "Failed to continue run",
                    )
                  }
                >
                  <HugeiconsIcon
                    icon={PlayIcon}
                    strokeWidth={2}
                    className="size-3"
                    aria-hidden="true"
                  />
                  <span>Continue</span>
                </Button>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  disabled={busy}
                  onClick={() => setRemoveSessionId(run.session_id)}
                >
                  Remove session
                </Button>
              </>
            )}
            {isActive ? (
              <Button
                type="button"
                size="xs"
                variant="destructive"
                disabled={busy}
                onClick={() =>
                  void actions.run(
                    stopKey,
                    () => hubApi.stopHubRun(run.id),
                    "Failed to stop run",
                  )
                }
              >
                <HugeiconsIcon
                  icon={SquareIcon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Stop</span>
              </Button>
            ) : (
              <Button
                type="button"
                size="icon-xs"
                variant="ghost"
                aria-label={`Delete run ${run.id}`}
                disabled={busy}
                onClick={() => setDeleteRunTarget(run)}
              >
                <HugeiconsIcon
                  icon={Delete02Icon}
                  strokeWidth={2}
                  className="text-destructive size-3.5"
                  aria-hidden="true"
                />
              </Button>
            )}
          </div>
        </div>

        <p className="text-muted-foreground line-clamp-2 leading-relaxed">
          {run.prompt}
        </p>
        {run.error && <p className="text-destructive">{run.error}</p>}
        {error && <Pending status="error" label={error} />}

        {amendId === run.id && (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              if (!amendPrompt.trim()) return
              void hubApi
                .amendHubRun(run.id, {
                  steer: amendPrompt.trim(),
                  approval_mode: null,
                  max_session_tokens: null,
                  max_cost_usd: null,
                })
                .then(() => setAmendId(null))
                .catch((err) =>
                  onError(err instanceof Error ? err.message : "Amend failed"),
                )
            }}
            className="flex items-center gap-2 pt-1"
          >
            <Input
              aria-label="Follow-up prompt amendment"
              value={amendPrompt}
              onChange={(e) => setAmendPrompt(e.target.value)}
              placeholder="Follow-up prompt amendment…"
              className="flex-1"
            />
            <Button type="submit" size="sm">
              Send
            </Button>
          </form>
        )}
      </li>
    )
  }

  return (
    <>
      <HubPage
        icon={
          <HugeiconsIcon
            icon={Wrench01Icon}
            strokeWidth={2}
            className="size-4"
            aria-hidden="true"
          />
        }
        title="Work"
        description="Queue workspace goals and track active or completed agent runs."
        actions={
          <SegmentedControl
            ariaLabel="Work view"
            size="sm"
            value={viewTab}
            onChange={setViewTab}
            options={[
              {
                value: "active",
                label: "Active",
                badge: (
                  <Badge
                    variant="secondary"
                    className="font-mono"
                    aria-hidden="true"
                  >
                    {activeTasks.length + activeRuns.length}
                  </Badge>
                ),
              },
              {
                value: "history",
                label: "History",
                badge: (
                  <Badge
                    variant="secondary"
                    className="font-mono"
                    aria-hidden="true"
                  >
                    {historyTasks.length + historyRuns.length}
                  </Badge>
                ),
              },
            ]}
          />
        }
      >
        <StatStrip
          variant="strip"
          ariaLabel="Work summary"
          items={[
            {
              id: "active-tasks",
              label: "Active tasks",
              value: activeTasks.length,
              tone: activeTasks.length > 0 ? "primary" as never : "neutral",
            },
            {
              id: "active-runs",
              label: "Active runs",
              value: activeRuns.length,
              tone: activeRuns.length > 0 ? "info" : "neutral",
            },
            {
              id: "done-tasks",
              label: "Completed",
              value: historyTasks.length,
              tone: historyTasks.length > 0 ? "success" : "neutral",
            },
            {
              id: "past-runs",
              label: "Past runs",
              value: historyRuns.length,
            },
          ]}
        />

        {savedSummaryBanner && (
          <div className="border-hairline bg-panel flex items-start justify-between gap-2 rounded-xl border px-3 py-2 text-xs">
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
        )}

        {viewTab === "active" ? (
          <>
            <SectionCard title="New task" contentClassName="p-4">
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  void handleAddTask()
                }}
                className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_1.5fr_auto]"
              >
                <Input
                  aria-label="Task title"
                  value={taskTitle}
                  onChange={(e) => setTaskTitle(e.target.value)}
                  placeholder="Task title…"
                />
                <Input
                  aria-label="Task goal or acceptance note"
                  value={taskGoal}
                  onChange={(e) => setTaskGoal(e.target.value)}
                  placeholder="Goal or acceptance note…"
                />
                <Button type="submit" size="sm" disabled={!taskTitle.trim()}>
                  <HugeiconsIcon
                    icon={Add01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Add task</span>
                </Button>
              </form>
            </SectionCard>

            <SectionCard
              title={`Tasks (${activeTasks.length})`}
              contentClassName={activeTasks.length === 0 ? "p-4" : "p-0"}
            >
              {activeTasks.length === 0 ? (
                <EmptyState variant="inline" title="No active tasks." />
              ) : (
                <ul
                  aria-label="Active tasks"
                  className="divide-border divide-y px-4"
                >
                  {activeTasks.map(renderTaskRow)}
                </ul>
              )}
            </SectionCard>

            <SectionCard
              title={`Active Runs (${activeRuns.length})`}
              contentClassName={activeRuns.length === 0 ? "p-4" : "p-0"}
            >
              {activeRuns.length === 0 ? (
                <EmptyState variant="inline" title="No active runs." />
              ) : (
                <ul
                  aria-label="Active runs"
                  className="divide-border divide-y px-4"
                >
                  {activeRuns.map(renderRunRow)}
                </ul>
              )}
            </SectionCard>
          </>
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-muted-foreground text-xs">
                Done tasks and finished runs
              </span>
              <div className="flex items-center gap-2">
                <Select
                  value={cleanupScope}
                  items={{
                    idle_sessions: "Clean idle sessions",
                    finished_runs: "Clean finished runs",
                  }}
                  onValueChange={(v) => {
                    if (v) setCleanupScope(v as HubCleanupScope)
                  }}
                >
                  <SelectTrigger aria-label="Cleanup scope" className="w-44">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value="idle_sessions">
                      Clean idle sessions
                    </SelectItem>
                    <SelectItem value="finished_runs">
                      Clean finished runs
                    </SelectItem>
                  </SelectContent>
                </Select>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={actions.statusOf("cleanup") === "pending"}
                  onClick={() => setConfirmCleanup(true)}
                >
                  <HugeiconsIcon
                    icon={Wrench01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>
                    {actions.statusOf("cleanup") === "pending"
                      ? "Cleaning…"
                      : "Cleanup"}
                  </span>
                </Button>
              </div>
            </div>

            {historyTasks.length === 0 && historyRuns.length === 0 ? (
              <EmptyState
                title="No history yet"
                description="Completed tasks and finished runs will appear here."
              />
            ) : (
              <>
                {historyTasks.length > 0 && (
                  <section className="space-y-2">
                    <h3 className="text-foreground text-xs font-semibold">
                      Completed Tasks ({historyTasks.length})
                    </h3>
                    <ul
                      aria-label="Completed tasks"
                      className="divide-hairline border-hairline divide-y border-y"
                    >
                      {historyTasks.map(renderTaskRow)}
                    </ul>
                  </section>
                )}

                {historyRuns.length > 0 && (
                  <section className="space-y-2">
                    <h3 className="text-foreground text-xs font-semibold">
                      Past Runs ({historyRuns.length})
                    </h3>
                    <ul
                      aria-label="Past runs"
                      className="divide-hairline border-hairline divide-y border-y"
                    >
                      {historyRuns.map(renderRunRow)}
                    </ul>
                  </section>
                )}
              </>
            )}
          </>
        )}
      </HubPage>

      <ConfirmDialog
        open={confirmCleanup}
        title="Clean up workspace history?"
        description="Delete finished runs and idle sessions in the selected cleanup scope."
        confirmLabel="Cleanup"
        destructive
        onCancel={() => setConfirmCleanup(false)}
        onConfirm={() => {
          setConfirmCleanup(false)
          void actions.run(
            "cleanup",
            () => hubApi.cleanupWorkspace({ workspace, scope: cleanupScope }),
            "Cleanup failed",
            onError,
          )
        }}
      />

      <ConfirmDialog
        open={deleteTaskTarget !== null}
        title="Delete Hub task?"
        description={`Remove task "${deleteTaskTarget?.title ?? ""}"?`}
        confirmLabel="Delete"
        destructive
        onCancel={() => setDeleteTaskTarget(null)}
        onConfirm={() => {
          if (!deleteTaskTarget) return
          const id = deleteTaskTarget.id
          setDeleteTaskTarget(null)
          void actions.run(
            `task-delete:${id}`,
            () => hubApi.deleteHubTask(id),
            "Failed to delete task",
            onError,
          )
        }}
      />

      <ConfirmDialog
        open={deleteRunTarget !== null}
        title="Delete Hub run?"
        description="Delete this recorded Hub run entry?"
        confirmLabel="Delete"
        destructive
        onCancel={() => setDeleteRunTarget(null)}
        onConfirm={() => {
          if (!deleteRunTarget) return
          const id = deleteRunTarget.id
          setDeleteRunTarget(null)
          void actions
            .run(
              `run-delete:${id}`,
              () => hubApi.deleteHubRun(id),
              "Failed to delete run",
              onError,
            )
            .then((ok) => {
              if (ok !== undefined) onRefresh?.()
            })
        }}
      />

      <RemoveSessionDialog
        open={removeSessionId !== null}
        sessionId={removeSessionId}
        onClose={() => setRemoveSessionId(null)}
        onError={onError}
        onRemoved={(result) => {
          if (result.summarized && result.summary) {
            setSavedSummaryBanner({
              summary: result.summary,
              usedFallback: result.usedFallback,
            })
          }
          onRefresh?.()
        }}
      />
    </>
  )
}
