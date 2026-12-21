import {
  Add01Icon,
  BotIcon,
  Delete02Icon,
  MessageSquareIcon,
  PauseIcon,
  PlayIcon,
  Settings02Icon,
  SparklesIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  HubAgentActivityDto,
  HubAgentDto,
  WorkerTemplateDto,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { Pending } from "@/components/pending.tsx"
import { SectionCard } from "@/components/section-card.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import { useHubActionMap } from "@/features/hub/use-hub-action.ts"
import { cn } from "@/lib/utils.ts"
import * as hubApi from "@/transport/hub-api.ts"

export interface HubTeamViewProps {
  workspace: string
  agents: ReadonlyArray<HubAgentDto>
  templates: ReadonlyArray<WorkerTemplateDto>
  activitiesByAgent?: Record<string, HubAgentActivityDto>
  onOpenChat: (agent: HubAgentDto) => void
  onConfigureAgent: (agent: HubAgentDto) => void
  onNewWorker: (template?: WorkerTemplateDto) => void
  onError: (msg: string) => void
}

export function HubTeamView({
  workspace,
  agents,
  templates,
  activitiesByAgent,
  onOpenChat,
  onConfigureAgent,
  onNewWorker,
  onError,
}: HubTeamViewProps) {
  const [runPromptById, setRunPromptById] = useState<Record<string, string>>({})
  const [quickRunAgentId, setQuickRunAgentId] = useState<string | null>(null)
  const [deleteTarget, setDeleteTarget] = useState<HubAgentDto | null>(null)
  const actions = useHubActionMap()
  const seeding = actions.statusOf("seed") === "pending"
  const seedError = actions.errorOf("seed")

  const wsAgents = agents.filter((a) => a.workspace === workspace)
  const orchestrator = wsAgents.find((a) => a.role === "orchestrator") ?? null
  const workers = wsAgents.filter((a) => a.role === "worker")

  const handleQuickRun = async (agent: HubAgentDto) => {
    const prompt = (runPromptById[agent.id] ?? "").trim()
    if (!prompt) return
    const ok = await actions.run(
      `run:${agent.id}`,
      () => hubApi.runHubAgent(agent.id, { prompt, new_thread: false }),
      "Failed to run agent",
    )
    if (ok !== undefined) {
      setRunPromptById((prev) => ({ ...prev, [agent.id]: "" }))
    }
  }

  const renderCard = (agent: HubAgentDto) => {
    const isPaused = agent.state === "paused"
    const isOrch = agent.role === "orchestrator"
    const pauseKey = `pause:${agent.id}`
    const runKey = `run:${agent.id}`
    const busy = actions.statusOf(pauseKey) === "pending"
    const running = actions.statusOf(runKey) === "pending"
    const error = actions.errorOf(pauseKey) ?? actions.errorOf(runKey)
    const activity = activitiesByAgent?.[agent.id]
    const isLive = activity && activity.kind !== "idle"
    return (
      <article
        key={agent.id}
        aria-label={`${isOrch ? "Orchestrator" : "Worker"} ${agent.name}`}
      >
        <SectionCard
          className={cn(isOrch && "border-primary/40")}
          icon={
            <HugeiconsIcon
              icon={BotIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          }
          iconTone={isOrch ? "primary" : "neutral"}
          title={
            <span className="flex flex-wrap items-center gap-1.5">
              <span>{agent.name}</span>
              <StatusBadge tone={isOrch ? "info" : "secondary"}>
                {agent.role}
              </StatusBadge>
              <StatusBadge
                tone={isPaused ? "warning" : "success"}
                pulse={Boolean(isLive && !isPaused)}
                dot={!isLive || isPaused}
              >
                {agent.state}
              </StatusBadge>
            </span>
          }
          description={
            <span className="font-mono">
              {agent.model
                ? `${agent.provider ? `${agent.provider}/` : ""}${agent.model}`
                : "Workspace default"}{" "}
              · {agent.approval_mode}
              {agent.workspace_isolation !== "shared_lock"
                ? ` · ${agent.workspace_isolation}`
                : ""}
            </span>
          }
          actions={
            <div className="flex flex-wrap items-center gap-1">
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={() => onOpenChat(agent)}
              >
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
                variant={quickRunAgentId === agent.id ? "secondary" : "outline"}
                onClick={() =>
                  setQuickRunAgentId((prev) =>
                    prev === agent.id ? null : agent.id,
                  )
                }
              >
                <HugeiconsIcon
                  icon={PlayIcon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Quick run</span>
              </Button>
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={() => onConfigureAgent(agent)}
              >
                <HugeiconsIcon
                  icon={Settings02Icon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Configure</span>
              </Button>
              <Button
                type="button"
                size="icon-xs"
                variant="outline"
                title={isPaused ? "Resume agent" : "Pause agent"}
                aria-label={
                  isPaused ? `Resume ${agent.name}` : `Pause ${agent.name}`
                }
                disabled={busy}
                onClick={() =>
                  void actions.run(
                    pauseKey,
                    () =>
                      isPaused
                        ? hubApi.resumeHubAgent(agent.id)
                        : hubApi.pauseHubAgent(agent.id),
                    "State update failed",
                  )
                }
              >
                {isPaused ? (
                  <HugeiconsIcon
                    icon={PlayIcon}
                    strokeWidth={2}
                    className="text-success size-3"
                    aria-hidden="true"
                  />
                ) : (
                  <HugeiconsIcon
                    icon={PauseIcon}
                    strokeWidth={2}
                    className="text-warning size-3"
                    aria-hidden="true"
                  />
                )}
              </Button>
              {agent.role === "worker" && (
                <Button
                  type="button"
                  size="icon-xs"
                  variant="ghost"
                  aria-label={`Delete ${agent.name}`}
                  onClick={() => setDeleteTarget(agent)}
                >
                  <HugeiconsIcon
                    icon={Delete02Icon}
                    strokeWidth={2}
                    className="text-destructive size-3"
                    aria-hidden="true"
                  />
                </Button>
              )}
            </div>
          }
        >
          {isLive && (
            <div className="border-info/30 bg-status-info-bg text-foreground flex items-center gap-2 rounded-lg border px-2.5 py-1.5 text-xs">
              <span
                aria-hidden="true"
                className="bg-info size-1.5 shrink-0 animate-pulse rounded-full"
              />
              <span className="text-info text-3xs shrink-0 font-semibold uppercase">
                {activity.kind}
              </span>
              <span className="min-w-0 truncate">
                {activity.summary || "Working…"}
              </span>
            </div>
          )}

          {agent.instructions && (
            <p className="text-muted-foreground text-2xs line-clamp-2 leading-relaxed">
              {agent.instructions}
            </p>
          )}

          {(quickRunAgentId === agent.id || running) && (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                void handleQuickRun(agent)
              }}
              className="flex items-center gap-2 pt-0.5"
            >
              <Input
                aria-label={`Prompt for ${agent.name}`}
                value={runPromptById[agent.id] ?? ""}
                onChange={(e) =>
                  setRunPromptById((prev) => ({
                    ...prev,
                    [agent.id]: e.target.value,
                  }))
                }
                placeholder={`Run ${agent.name} with prompt…`}
              />
              <Button
                type="submit"
                size="sm"
                disabled={
                  isPaused || running || !(runPromptById[agent.id] ?? "").trim()
                }
              >
                {running ? "Running…" : "Run"}
              </Button>
              {running && <Pending status="pending" />}
            </form>
          )}
          {error && <Pending status="error" label={error} />}
        </SectionCard>
      </article>
    )
  }

  return (
    <>
      <HubPage
        icon={
          <HugeiconsIcon
            icon={BotIcon}
            strokeWidth={2}
            className="size-4"
            aria-hidden="true"
          />
        }
        title="Workspace Team"
        description="One orchestrator coordinates specialized workers and delegated subagents."
        actions={
          <>
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={seeding}
              onClick={() => {
                void actions.run(
                  "seed",
                  () => hubApi.seedStarterWorkers({ workspace }),
                  "Seed workers failed",
                  onError,
                )
              }}
            >
              <HugeiconsIcon
                icon={SparklesIcon}
                strokeWidth={2}
                className="text-primary size-3.5"
                aria-hidden="true"
              />
              <span>{seeding ? "Seeding…" : "Seed starter workers"}</span>
            </Button>
            <Button type="button" size="sm" onClick={() => onNewWorker()}>
              <HugeiconsIcon
                icon={Add01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>New worker</span>
            </Button>
          </>
        }
      >
        {seedError && <Pending status="error" label={seedError} />}

        {orchestrator && (
          <section className="space-y-2.5">
            <h3 className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
              Orchestrator
            </h3>
            {renderCard(orchestrator)}
          </section>
        )}

        <section className="space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
              Workers ({workers.length})
            </h3>
            {templates.length > 0 && (
              <div className="flex flex-wrap gap-1">
                {templates.map((tpl) => (
                  <Button
                    key={tpl.id}
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={() => onNewWorker(tpl)}
                  >
                    + {tpl.title}
                  </Button>
                ))}
              </div>
            )}
          </div>
          {workers.length === 0 ? (
            <EmptyState
              title="No workers yet"
              description="Create a specialized worker or seed starter workers above."
            />
          ) : (
            <div className="grid grid-cols-1 gap-3.5 xl:grid-cols-2">
              {workers.map(renderCard)}
            </div>
          )}
        </section>
      </HubPage>

      <ConfirmDialog
        open={deleteTarget !== null}
        title="Delete Hub worker?"
        description={`Delete worker "${deleteTarget?.name ?? ""}" and stop scheduling runs on it?`}
        confirmLabel="Delete worker"
        destructive
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (!deleteTarget) return
          const target = deleteTarget
          setDeleteTarget(null)
          void actions.run(
            `delete:${target.id}`,
            () => hubApi.deleteHubAgent(target.id),
            "Delete failed",
            onError,
          )
        }}
      />
    </>
  )
}
