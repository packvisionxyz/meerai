import {
  ArrowRightIcon,
  Key01Icon,
  MessageSquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type KeyboardEvent, useMemo, useRef, useState } from "react"

import type { WorkspaceEnvEntryDto } from "@/protocol/generated"

import { EmptyState } from "@/components/empty-state.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { cn } from "@/lib/utils.ts"

import type {
  FlowEdgeItem,
  FlowGraph,
  FlowLane,
  FlowNodeItem,
} from "./projection.ts"

const OUTLINE_LANES: ReadonlyArray<{ lane: FlowLane; label: string }> = [
  { lane: "manager", label: "Manager" },
  { lane: "workers", label: "Workers" },
  { lane: "subagents", label: "Managed Subagents" },
]

export interface FlowOutlineViewProps {
  graph: FlowGraph
  envVars: ReadonlyArray<WorkspaceEnvEntryDto>
  selectedNodeId: string | null
  selectedEdgeId: string | null
  collapsedLanes?: ReadonlySet<FlowLane>
  onToggleLane?: (lane: FlowLane) => void
  onSelectNode: (nodeId: string) => void
  onSelectEdge: (edgeId: string) => void
  onOpenChat: (agentId: string) => void
  onOpenWorkspaceSettings: () => void
}

function NodeConnections({
  node,
  edges,
  selectedEdgeId,
  onSelectEdge,
}: {
  node: FlowNodeItem
  edges: FlowEdgeItem[]
  selectedEdgeId: string | null
  onSelectEdge: (edgeId: string) => void
}) {
  const outgoing = edges.filter((e) => e.source === node.id)
  if (outgoing.length === 0) return null
  return (
    <div className="mt-1.5 flex flex-wrap gap-1">
      {outgoing.map((edge) => (
        <button
          key={edge.id}
          type="button"
          onClick={() => onSelectEdge(edge.id)}
          className={cn(
            "text-2xs inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 transition-colors",
            selectedEdgeId === edge.id
              ? "border-ring bg-surface-selected text-foreground"
              : "border-hairline bg-surface-subtle text-muted-foreground hover:bg-surface-hover",
          )}
        >
          <HugeiconsIcon
            icon={ArrowRightIcon}
            strokeWidth={2}
            className="size-2.5"
            aria-hidden="true"
          />
          <span>
            {edge.fromLabel} → {edge.toLabel}
          </span>
          {edge.bubbleText && (
            <span className="text-faint">({edge.bubbleText})</span>
          )}
        </button>
      ))}
    </div>
  )
}

export function FlowOutlineView({
  graph,
  envVars,
  selectedNodeId,
  selectedEdgeId,
  collapsedLanes: controlledCollapsedLanes,
  onToggleLane,
  onSelectNode,
  onSelectEdge,
  onOpenChat,
  onOpenWorkspaceSettings,
}: FlowOutlineViewProps) {
  const [localCollapsed, setLocalCollapsed] = useState<Set<FlowLane>>(
    () => new Set(),
  )
  const collapsedLanes = controlledCollapsedLanes ?? localCollapsed
  const itemRefs = useRef(new Map<string, HTMLButtonElement>())
  const laneRefs = useRef(new Map<FlowLane, HTMLButtonElement>())

  const toggleLane = (lane: FlowLane) => {
    if (onToggleLane) {
      onToggleLane(lane)
      return
    }
    setLocalCollapsed((prev) => {
      const next = new Set(prev)
      if (next.has(lane)) next.delete(lane)
      else next.add(lane)
      return next
    })
  }

  const lanes = useMemo(
    () =>
      OUTLINE_LANES.map((entry) => ({
        ...entry,
        nodes: graph.nodes.filter((node) => node.lane === entry.lane),
      })).filter((entry) => entry.nodes.length > 0),
    [graph.nodes],
  )

  const flat = useMemo(
    () =>
      lanes.flatMap((entry) =>
        collapsedLanes.has(entry.lane) ? [] : entry.nodes.map((n) => n.id),
      ),
    [collapsedLanes, lanes],
  )

  const tabbableId =
    selectedNodeId && flat.includes(selectedNodeId)
      ? selectedNodeId
      : (flat[0] ?? null)

  const move = (delta: number | "first" | "last") => {
    if (flat.length === 0) return
    const currentIdx = selectedNodeId ? flat.indexOf(selectedNodeId) : -1
    let nextIdx: number
    if (delta === "first") nextIdx = 0
    else if (delta === "last") nextIdx = flat.length - 1
    else if (currentIdx === -1) nextIdx = delta > 0 ? 0 : flat.length - 1
    else nextIdx = (currentIdx + delta + flat.length) % flat.length
    const target = flat[nextIdx]
    if (!target) return
    onSelectNode(target)
    itemRefs.current.get(target)?.focus()
  }

  const laneForEvent = (targetEl: HTMLElement): FlowLane | null => {
    const toggleLaneAttr = targetEl
      .closest("[data-outline-lane]")
      ?.getAttribute("data-outline-lane") as FlowLane | null
    if (toggleLaneAttr) return toggleLaneAttr
    const nodeAttr = targetEl
      .closest("[data-outline-node-id]")
      ?.getAttribute("data-outline-node-id")
    const lookupId = nodeAttr ?? selectedNodeId
    if (!lookupId) return null
    return (
      lanes.find((entry) => entry.nodes.some((node) => node.id === lookupId))
        ?.lane ?? null
    )
  }

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const targetEl = e.target as HTMLElement | null
    const inTreeControl =
      targetEl === e.currentTarget ||
      Boolean(targetEl?.closest("[data-outline-primary], [data-outline-lane]"))
    if (!inTreeControl) return

    switch (e.key) {
      case "ArrowDown":
        e.preventDefault()
        move(1)
        break
      case "ArrowUp":
        e.preventDefault()
        move(-1)
        break
      case "Home":
        e.preventDefault()
        move("first")
        break
      case "End":
        e.preventDefault()
        move("last")
        break
      case "ArrowRight": {
        if (!targetEl) break
        const lane = laneForEvent(targetEl)
        if (lane && collapsedLanes.has(lane)) {
          e.preventDefault()
          toggleLane(lane)
        }
        break
      }
      case "ArrowLeft": {
        if (!targetEl) break
        const lane = laneForEvent(targetEl)
        if (lane && !collapsedLanes.has(lane)) {
          e.preventDefault()
          toggleLane(lane)
          laneRefs.current.get(lane)?.focus()
        }
        break
      }
    }
  }

  return (
    <div className="flex-1 overflow-y-auto px-4 py-5 sm:px-6 sm:py-6">
      <div className="mx-auto max-w-5xl space-y-4">
        {lanes.length === 0 ? (
          <EmptyState
            title="No agents in this workflow"
            description="Add workers or an orchestrator to inspect the workflow outline."
          />
        ) : (
          <div
            role="tree"
            aria-label="Workflow outline"
            onKeyDown={handleKeyDown}
            className="grid gap-4 md:grid-cols-2 lg:grid-cols-3"
          >
            {lanes.map(({ lane, label, nodes }) => {
              const collapsed = collapsedLanes.has(lane)
              const groupId = `outline-lane-${lane}`
              return (
                <section
                  key={lane}
                  aria-label={label}
                  className="border-hairline bg-panel rounded-2xl border p-3"
                >
                  <div className="mb-2 flex items-center justify-between">
                    <button
                      ref={(el) => {
                        if (el) laneRefs.current.set(lane, el)
                        else laneRefs.current.delete(lane)
                      }}
                      type="button"
                      data-outline-lane={lane}
                      aria-expanded={!collapsed}
                      aria-controls={groupId}
                      onClick={() => toggleLane(lane)}
                      className="text-muted-foreground hover:text-foreground focus-visible:ring-ring/40 flex min-w-0 items-center gap-1 rounded-md text-xs font-semibold tracking-wide uppercase outline-none focus-visible:ring-2"
                    >
                      <HugeiconsIcon
                        icon={ArrowRightIcon}
                        strokeWidth={2}
                        className={cn(
                          "size-3 transition-transform",
                          !collapsed && "rotate-90",
                        )}
                        aria-hidden="true"
                      />
                      <span>{label}</span>
                    </button>
                    <Badge variant="secondary">{nodes.length}</Badge>
                  </div>
                  <div
                    id={groupId}
                    role="group"
                    aria-label={label}
                    hidden={collapsed}
                    className="space-y-2"
                  >
                    {nodes.map((node) => (
                      <div
                        key={node.id}
                        role="treeitem"
                        data-outline-node-id={node.id}
                        aria-selected={selectedNodeId === node.id}
                        className={cn(
                          "rounded-xl border p-2",
                          selectedNodeId === node.id
                            ? "border-ring bg-surface-selected"
                            : "border-hairline bg-background",
                        )}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <button
                            ref={(el) => {
                              if (el) itemRefs.current.set(node.id, el)
                              else itemRefs.current.delete(node.id)
                            }}
                            type="button"
                            data-outline-primary="true"
                            tabIndex={node.id === tabbableId ? 0 : -1}
                            onClick={() => onSelectNode(node.id)}
                            className="focus-visible:ring-ring/40 min-w-0 flex-1 rounded-md text-left outline-none focus-visible:ring-2"
                          >
                            <div className="text-foreground truncate text-xs font-semibold">
                              {node.title}
                            </div>
                            {node.subtitle && (
                              <div className="text-muted-foreground text-2xs truncate">
                                {node.subtitle}
                              </div>
                            )}
                          </button>
                          <div className="flex shrink-0 items-center gap-1">
                            {node.badge && (
                              <Badge variant="outline" className="text-3xs">
                                {node.badge}
                              </Badge>
                            )}
                            {(node.kind === "orchestrator" ||
                              node.kind === "worker") &&
                              node.agentId && (
                                <IconButton
                                  label={`Open chat for ${node.title}`}
                                  onClick={() =>
                                    node.agentId && onOpenChat(node.agentId)
                                  }
                                  icon={
                                    <HugeiconsIcon
                                      icon={MessageSquareIcon}
                                      strokeWidth={2}
                                      className="size-3"
                                      aria-hidden="true"
                                    />
                                  }
                                />
                              )}
                          </div>
                        </div>
                        <NodeConnections
                          node={node}
                          edges={graph.edges}
                          selectedEdgeId={selectedEdgeId}
                          onSelectEdge={onSelectEdge}
                        />
                      </div>
                    ))}
                  </div>
                </section>
              )
            })}
          </div>
        )}

        <section
          aria-label="Workspace Env"
          className="border-warning/40 bg-status-warning-bg rounded-2xl border p-3"
        >
          <div className="mb-2 flex items-center justify-between">
            <h3 className="text-foreground flex items-center gap-1.5 text-xs font-semibold tracking-wide uppercase">
              <HugeiconsIcon
                icon={Key01Icon}
                strokeWidth={2}
                className="text-warning size-3.5"
                aria-hidden="true"
              />
              <span>Workspace Env</span>
            </h3>
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={onOpenWorkspaceSettings}
            >
              Manage
            </Button>
          </div>
          {envVars.length === 0 ? (
            <EmptyState
              variant="inline"
              title="No environment variables configured."
            />
          ) : (
            <div className="space-y-1.5">
              {envVars.map((env) => (
                <div
                  key={env.key}
                  className="border-hairline bg-background flex items-center justify-between gap-2 rounded-lg border px-2 py-1 text-xs"
                >
                  <span className="truncate font-mono">{env.key}</span>
                  <Badge variant="outline" className="text-3xs">
                    {env.is_set ? (env.is_secret ? "secret" : "set") : "unset"}
                  </Badge>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>
    </div>
  )
}
