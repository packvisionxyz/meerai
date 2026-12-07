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

import type { HubAgentDto, WorkerTemplateDto } from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyPanel } from "@/components/empty-panel.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import { cn } from "@/lib/utils.ts"
import * as hubApi from "@/transport/hub-api.ts"

export interface HubTeamViewProps {
  workspace: string
  agents: ReadonlyArray<HubAgentDto>
  templates: ReadonlyArray<WorkerTemplateDto>
  onOpenChat: (agent: HubAgentDto) => void
  onConfigureAgent: (agent: HubAgentDto) => void
  onNewWorker: (template?: WorkerTemplateDto) => void
  onError: (msg: string) => void
}

export function HubTeamView({
  workspace,
  agents,
  templates,
  onOpenChat,
  onConfigureAgent,
  onNewWorker,
  onError,
}: HubTeamViewProps) {
  const [runPromptById, setRunPromptById] = useState<Record<string, string>>({})
  const [deleteTarget, setDeleteTarget] = useState<HubAgentDto | null>(null)
  const [seeding, setSeeding] = useState(false)

  const wsAgents = agents.filter((a) => a.workspace === workspace)
  const orchestrator = wsAgents.find((a) => a.role === "orchestrator") ?? null
  const workers = wsAgents.filter((a) => a.role === "worker")

  const handleQuickRun = async (agent: HubAgentDto) => {
    const prompt = (runPromptById[agent.id] ?? "").trim()
    if (!prompt) return
    try {
      await hubApi.runHubAgent(agent.id, { prompt, new_thread: false })
      setRunPromptById((prev) => ({ ...prev, [agent.id]: "" }))
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to run agent")
    }
  }

  const renderCard = (agent: HubAgentDto) => {
    const isPaused = agent.state === "paused"
    const isOrch = agent.role === "orchestrator"
    return (
      <div
        key={agent.id}
        className={cn(
          "bg-card flex flex-col gap-3 rounded-xl border p-3.5 text-xs",
          isOrch ? "border-primary/60" : "border-border",
        )}
      >
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="bg-muted text-primary flex size-6 shrink-0 items-center justify-center rounded-full">
                <HugeiconsIcon
                  icon={BotIcon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
              </span>
              <span className="text-foreground text-md font-semibold">
                {agent.name}
              </span>
              <StatusBadge tone={isOrch ? "info" : "secondary"}>
                {agent.role}
              </StatusBadge>
              <StatusBadge tone={isPaused ? "warning" : "success"}>
                {agent.state}
              </StatusBadge>
            </div>
            <div className="text-faint text-2xs mt-1.5 flex flex-wrap gap-1.5 font-mono">
              <span>
                {agent.provider || "ws-default"}/{agent.model || "default"}
              </span>
              <span>· profile:{agent.tool_profile}</span>
              <span>· mode:{agent.approval_mode}</span>
              <span>· {agent.workspace_isolation}</span>
              <span>· notify:{agent.notify_manager}</span>
            </div>
          </div>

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
              onClick={() =>
                void (
                  isPaused
                    ? hubApi.resumeHubAgent(agent.id)
                    : hubApi.pauseHubAgent(agent.id)
                ).catch((e) =>
                  onError(
                    e instanceof Error ? e.message : "State update failed",
                  ),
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
        </div>

        {agent.instructions && (
          <p className="text-muted-foreground text-2xs line-clamp-2 leading-relaxed">
            {agent.instructions}
          </p>
        )}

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
            disabled={isPaused || !(runPromptById[agent.id] ?? "").trim()}
          >
            Run
          </Button>
        </form>
      </div>
    )
  }

  return (
    <>
      <HubPage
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
                setSeeding(true)
                void hubApi
                  .seedStarterWorkers({ workspace })
                  .catch((e) =>
                    onError(
                      e instanceof Error ? e.message : "Seed workers failed",
                    ),
                  )
                  .finally(() => setSeeding(false))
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
            <EmptyPanel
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
          void hubApi
            .deleteHubAgent(target.id)
            .catch((e) =>
              onError(e instanceof Error ? e.message : "Delete failed"),
            )
        }}
      />
    </>
  )
}
