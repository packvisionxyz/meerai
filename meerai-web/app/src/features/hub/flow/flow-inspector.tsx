import {
  Cancel01Icon,
  Delete02Icon,
  MessageSquareIcon,
  PauseIcon,
  PencilIcon,
  PlayIcon,
  ShieldCheckIcon,
  Unlink01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type {
  HubAgentDto,
  HubTriggerDto,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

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

const EMPTY_VALUE = "__default__"

import type {
  FlowEdgeItem,
  FlowEdgePermission,
  FlowGraph,
  FlowNodeItem,
  FlowResourceCategory,
} from "./projection.ts"

export interface FlowInspectorProps {
  graph: FlowGraph
  selectedNode: FlowNodeItem | null
  selectedEdge: FlowEdgeItem | null
  agents: HubAgentDto[]
  triggers: HubTriggerDto[]
  catalog: WorkspaceCatalogDto | null
  busy: boolean
  onClose: () => void
  onOpenChat: (agentId: string) => void
  onRunAgent: (agentId: string) => void
  onEditAgent: (agent: HubAgentDto) => void
  onTogglePauseAgent: (agent: HubAgentDto) => void
  onRewireTrigger: (triggerId: string, targetAgentId: string) => void
  onSaveTriggerDetails: (
    triggerId: string,
    patch: { prompt?: string; spec?: string; timezone?: string | null },
  ) => void
  onToggleTrigger: (trigger: HubTriggerDto) => void
  onDeleteTrigger: (trigger: HubTriggerDto) => void
  onGrantCapability: (
    agentId: string,
    category: FlowResourceCategory,
    resourceKey: string,
    permission: FlowEdgePermission,
  ) => void
  onRemoveCapability: (
    agentId: string,
    category: FlowResourceCategory,
    resourceKey: string,
  ) => void
  onOpenTrust: () => void
  onOpenWorkspaceSettings: () => void
}

function AgentInspector({
  node,
  agent,
  graph,
  busy,
  onOpenChat,
  onRunAgent,
  onEditAgent,
  onTogglePauseAgent,
  onGrantCapability,
}: {
  node: FlowNodeItem
  agent: HubAgentDto
  graph: FlowGraph
  busy: boolean
  onOpenChat: (agentId: string) => void
  onRunAgent: (agentId: string) => void
  onEditAgent: (agent: HubAgentDto) => void
  onTogglePauseAgent: (agent: HubAgentDto) => void
  onGrantCapability: FlowInspectorProps["onGrantCapability"]
}) {
  const [selectedGrantKey, setSelectedGrantKey] = useState("")
  const existingKeys = new Set(
    graph.edges
      .filter(
        (e) => e.source === node.id && e.resourceCategory && e.resourceKey,
      )
      .map((e) => `${e.resourceCategory}:${e.resourceKey}`),
  )
  const availableResources = graph.nodes.filter(
    (n) =>
      n.resourceCategory &&
      n.resourceKey &&
      !existingKeys.has(`${n.resourceCategory}:${n.resourceKey}`),
  )

  return (
    <div className="space-y-3">
      <div className="space-y-1">
        <div className="flex items-center justify-between gap-2">
          <span className="text-foreground text-md font-semibold">
            {agent.name}
          </span>
          <Badge variant="outline">{agent.role}</Badge>
        </div>
        <p className="text-muted-foreground text-xs">
          {[agent.provider, agent.model].filter(Boolean).join("/") ||
            "workspace default"}{" "}
          · {agent.approval_mode}
        </p>
        {node.costUsd > 0 && (
          <p className="text-muted-foreground text-2xs">
            Recorded spend: ${node.costUsd.toFixed(4)}
          </p>
        )}
      </div>

      <div className="flex flex-wrap gap-1.5">
        <Button type="button" size="xs" onClick={() => onOpenChat(agent.id)}>
          <HugeiconsIcon
            icon={MessageSquareIcon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>Open chat</span>
        </Button>
        <Button
          type="button"
          size="xs"
          variant="outline"
          disabled={busy || agent.state === "paused"}
          onClick={() => onRunAgent(agent.id)}
        >
          <HugeiconsIcon
            icon={PlayIcon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>Run now</span>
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
          {agent.state === "paused" ? (
            <>
              <HugeiconsIcon
                icon={PlayIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Resume</span>
            </>
          ) : (
            <>
              <HugeiconsIcon
                icon={PauseIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Pause</span>
            </>
          )}
        </Button>
      </div>

      {availableResources.length > 0 && (
        <div className="border-border space-y-1.5 border-t pt-3">
          <label
            htmlFor="inspector-grant-resource"
            className="text-muted-foreground text-2xs block font-medium"
          >
            Grant subagent or resource
          </label>
          <div className="flex gap-1.5">
            <Select
              value={selectedGrantKey || EMPTY_VALUE}
              onValueChange={(v) =>
                setSelectedGrantKey(!v || v === EMPTY_VALUE ? "" : v)
              }
            >
              <SelectTrigger
                id="inspector-grant-resource"
                className="min-w-0 flex-1"
              >
                <SelectValue>
                  {(() => {
                    const matched = availableResources.find(
                      (res) =>
                        `${res.resourceCategory}|${res.resourceKey}` ===
                        selectedGrantKey,
                    )
                    return matched
                      ? `[${matched.resourceCategory}] ${matched.title}`
                      : "Select target…"
                  })()}
                </SelectValue>
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
                <SelectItem value={EMPTY_VALUE}>Select target…</SelectItem>
                {availableResources.map((res) => (
                  <SelectItem
                    key={res.id}
                    value={`${res.resourceCategory}|${res.resourceKey}`}
                  >
                    [{res.resourceCategory}] {res.title}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Button
              type="button"
              size="sm"
              disabled={busy || !selectedGrantKey}
              onClick={() => {
                const sep = selectedGrantKey.indexOf("|")
                if (sep <= 0) return
                const category = selectedGrantKey.slice(
                  0,
                  sep,
                ) as FlowResourceCategory
                const key = selectedGrantKey.slice(sep + 1)
                onGrantCapability(
                  agent.id,
                  category,
                  key,
                  category === "dir" ? "read" : "ask",
                )
                setSelectedGrantKey("")
              }}
            >
              Connect
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}

function TriggerInspector({
  trigger,
  agents,
  busy,
  onRewireTrigger,
  onSaveTriggerDetails,
  onToggleTrigger,
  onDeleteTrigger,
}: {
  trigger: HubTriggerDto
  agents: HubAgentDto[]
  busy: boolean
  onRewireTrigger: FlowInspectorProps["onRewireTrigger"]
  onSaveTriggerDetails: FlowInspectorProps["onSaveTriggerDetails"]
  onToggleTrigger: FlowInspectorProps["onToggleTrigger"]
  onDeleteTrigger: FlowInspectorProps["onDeleteTrigger"]
}) {
  const [prompt, setPrompt] = useState(trigger.prompt)
  const [spec, setSpec] = useState(trigger.spec)
  const [timezone, setTimezone] = useState(trigger.timezone ?? "")

  useEffect(() => {
    setPrompt(trigger.prompt)
    setSpec(trigger.spec)
    setTimezone(trigger.timezone ?? "")
  }, [trigger])

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-foreground text-md font-semibold">
          {trigger.kind === "webhook" ? "Webhook trigger" : "Schedule trigger"}
        </span>
        <Badge variant="outline">
          {trigger.enabled ? "enabled" : "disabled"}
        </Badge>
      </div>

      <div className="space-y-1">
        <label
          htmlFor="inspector-trigger-agent"
          className="text-muted-foreground text-2xs block font-medium"
        >
          Target agent
        </label>
        <Select
          value={trigger.agent_id}
          disabled={busy}
          onValueChange={(v) => {
            if (v) onRewireTrigger(trigger.id, v)
          }}
        >
          <SelectTrigger id="inspector-trigger-agent" className="w-full">
            <SelectValue>
              {(() => {
                const matched = agents.find((a) => a.id === trigger.agent_id)
                return matched
                  ? `${matched.name} (${matched.role})`
                  : trigger.agent_id
              })()}
            </SelectValue>
          </SelectTrigger>
          <SelectContent alignItemWithTrigger={false}>
            {agents.map((a) => (
              <SelectItem key={a.id} value={a.id}>
                {a.name} ({a.role})
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      {trigger.kind === "schedule" && (
        <div className="grid grid-cols-2 gap-2">
          <div className="space-y-1">
            <label
              htmlFor="inspector-trigger-spec"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Cron / interval
            </label>
            <Input
              id="inspector-trigger-spec"
              value={spec}
              onChange={(e) => setSpec(e.target.value)}
            />
          </div>
          <div className="space-y-1">
            <label
              htmlFor="inspector-trigger-tz"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Timezone
            </label>
            <Input
              id="inspector-trigger-tz"
              value={timezone}
              placeholder="UTC"
              onChange={(e) => setTimezone(e.target.value)}
            />
          </div>
        </div>
      )}

      <div className="space-y-1">
        <label
          htmlFor="inspector-trigger-prompt"
          className="text-muted-foreground text-2xs block font-medium"
        >
          Prompt template
        </label>
        <Textarea
          id="inspector-trigger-prompt"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          rows={3}
          className="text-xs"
        />
      </div>

      <div className="flex flex-wrap gap-1.5">
        <Button
          type="button"
          size="xs"
          disabled={busy}
          onClick={() =>
            onSaveTriggerDetails(trigger.id, {
              prompt,
              ...(trigger.kind === "schedule"
                ? { spec, timezone: timezone.trim() || null }
                : {}),
            })
          }
        >
          Save trigger
        </Button>
        <Button
          type="button"
          size="xs"
          variant="outline"
          disabled={busy}
          onClick={() => onToggleTrigger(trigger)}
        >
          {trigger.enabled ? "Disable" : "Enable"}
        </Button>
        <Button
          type="button"
          size="xs"
          variant="destructive"
          disabled={busy}
          onClick={() => onDeleteTrigger(trigger)}
        >
          <HugeiconsIcon
            icon={Delete02Icon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>Delete</span>
        </Button>
      </div>
    </div>
  )
}

export function FlowInspector(props: FlowInspectorProps) {
  const {
    selectedNode,
    selectedEdge,
    agents,
    triggers,
    catalog,
    graph,
    busy,
    onClose,
  } = props
  const [targetAgentId, setTargetAgentId] = useState("")

  if (!selectedNode && !selectedEdge) {
    return null
  }

  const matchedAgent =
    (selectedNode?.kind === "orchestrator" ||
      selectedNode?.kind === "worker") &&
    selectedNode.agentId !== undefined
      ? agents.find((a) => a.id === selectedNode.agentId)
      : undefined
  const matchedTrigger =
    selectedNode?.kind === "trigger" && selectedNode.triggerId !== undefined
      ? triggers.find((t) => t.id === selectedNode.triggerId)
      : undefined

  return (
    <aside
      aria-label="Workflow inspector"
      className="border-border bg-card flex w-80 shrink-0 flex-col border-l"
    >
      <div className="border-border flex items-center justify-between border-b px-3 py-2">
        <span className="text-foreground text-xs font-semibold">
          {selectedEdge ? "Connection" : "Inspector"}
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

      <div className="flex-1 overflow-y-auto p-3">
        {selectedEdge ? (
          <div className="space-y-3">
            <div>
              <div className="text-foreground text-xs font-semibold">
                {selectedEdge.kind}
              </div>
              <div className="text-muted-foreground text-2xs mt-0.5">
                {selectedEdge.source} → {selectedEdge.target}
              </div>
            </div>

            {selectedEdge.deletable &&
            selectedEdge.agentId &&
            selectedEdge.resourceCategory &&
            selectedEdge.resourceKey ? (
              <>
                <div className="space-y-1">
                  <label
                    htmlFor="edge-permission-select"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Permission policy
                  </label>
                  <Select
                    value={selectedEdge.permission ?? "ask"}
                    disabled={busy}
                    onValueChange={(v) => {
                      if (
                        !v ||
                        !selectedEdge.agentId ||
                        !selectedEdge.resourceCategory ||
                        !selectedEdge.resourceKey
                      ) {
                        return
                      }
                      props.onGrantCapability(
                        selectedEdge.agentId,
                        selectedEdge.resourceCategory,
                        selectedEdge.resourceKey,
                        v as FlowEdgePermission,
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
                      {selectedEdge.resourceCategory === "dir" ? (
                        <>
                          <SelectItem value="none">none</SelectItem>
                          <SelectItem value="read">read</SelectItem>
                          <SelectItem value="read_write">read_write</SelectItem>
                        </>
                      ) : (
                        <>
                          <SelectItem value="allow">allow</SelectItem>
                          <SelectItem value="ask">ask</SelectItem>
                          <SelectItem value="deny">deny</SelectItem>
                        </>
                      )}
                    </SelectContent>
                  </Select>
                </div>

                <Button
                  type="button"
                  size="xs"
                  variant="destructive"
                  disabled={busy}
                  onClick={() => {
                    if (
                      selectedEdge.agentId &&
                      selectedEdge.resourceCategory &&
                      selectedEdge.resourceKey
                    ) {
                      props.onRemoveCapability(
                        selectedEdge.agentId,
                        selectedEdge.resourceCategory,
                        selectedEdge.resourceKey,
                      )
                    }
                  }}
                >
                  <HugeiconsIcon
                    icon={Unlink01Icon}
                    strokeWidth={2}
                    className="size-3"
                    aria-hidden="true"
                  />
                  <span>Disconnect grant</span>
                </Button>
              </>
            ) : (
              <p className="text-muted-foreground text-xs">
                {selectedEdge.kind === "manages"
                  ? "Orchestrators automatically delegate to active workers in this workspace."
                  : selectedEdge.kind === "trigger"
                    ? "Drag the trigger handle to another agent or edit the trigger to rewire."
                    : "Core workspace channel managed by workspace settings."}
              </p>
            )}
          </div>
        ) : matchedAgent && selectedNode ? (
          <AgentInspector
            node={selectedNode}
            agent={matchedAgent}
            graph={graph}
            busy={busy}
            onOpenChat={props.onOpenChat}
            onRunAgent={props.onRunAgent}
            onEditAgent={props.onEditAgent}
            onTogglePauseAgent={props.onTogglePauseAgent}
            onGrantCapability={props.onGrantCapability}
          />
        ) : matchedTrigger ? (
          <TriggerInspector
            trigger={matchedTrigger}
            agents={agents}
            busy={busy}
            onRewireTrigger={props.onRewireTrigger}
            onSaveTriggerDetails={props.onSaveTriggerDetails}
            onToggleTrigger={props.onToggleTrigger}
            onDeleteTrigger={props.onDeleteTrigger}
          />
        ) : selectedNode ? (
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-2">
              <span className="text-foreground text-md truncate font-semibold">
                {selectedNode.title}
              </span>
              {selectedNode.badge && (
                <Badge variant="outline">{selectedNode.badge}</Badge>
              )}
            </div>
            <p className="text-muted-foreground text-xs">
              {selectedNode.subtitle}
            </p>

            {selectedNode.kind === "telegram" &&
              catalog?.telegram.trust_state !== "trusted" && (
                <Button type="button" size="xs" onClick={props.onOpenTrust}>
                  <HugeiconsIcon
                    icon={ShieldCheckIcon}
                    strokeWidth={2}
                    className="size-3"
                    aria-hidden="true"
                  />
                  <span>Review Telegram trust</span>
                </Button>
              )}

            {selectedNode.resourceCategory &&
              selectedNode.resourceKey &&
              agents.length > 0 && (
                <div className="border-border space-y-1.5 border-t pt-3">
                  <label
                    htmlFor="inspector-grant-agent"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Grant to agent
                  </label>
                  <div className="flex gap-1.5">
                    <Select
                      value={targetAgentId || EMPTY_VALUE}
                      onValueChange={(v) =>
                        setTargetAgentId(!v || v === EMPTY_VALUE ? "" : v)
                      }
                    >
                      <SelectTrigger
                        id="inspector-grant-agent"
                        className="min-w-0 flex-1"
                      >
                        <SelectValue>
                          {(() => {
                            const matched = agents.find(
                              (a) => a.id === targetAgentId,
                            )
                            return matched
                              ? `${matched.name} (${matched.role})`
                              : "Choose agent…"
                          })()}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value={EMPTY_VALUE}>
                          Choose agent…
                        </SelectItem>
                        {agents.map((a) => (
                          <SelectItem key={a.id} value={a.id}>
                            {a.name} ({a.role})
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    <Button
                      type="button"
                      size="xs"
                      disabled={busy || !targetAgentId}
                      onClick={() => {
                        if (
                          !selectedNode.resourceCategory ||
                          !selectedNode.resourceKey
                        )
                          return
                        props.onGrantCapability(
                          targetAgentId,
                          selectedNode.resourceCategory,
                          selectedNode.resourceKey,
                          selectedNode.resourceCategory === "dir"
                            ? "read"
                            : "ask",
                        )
                        setTargetAgentId("")
                      }}
                    >
                      Grant
                    </Button>
                  </div>
                </div>
              )}

            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={props.onOpenWorkspaceSettings}
            >
              Open workspace settings
            </Button>
          </div>
        ) : null}
      </div>
    </aside>
  )
}
