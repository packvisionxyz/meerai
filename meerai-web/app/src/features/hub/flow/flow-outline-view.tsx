import { ArrowRightIcon, MessageSquareIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { cn } from "@/lib/utils.ts"

import type {
  FlowEdgeItem,
  FlowGraph,
  FlowLane,
  FlowNodeItem,
} from "./projection.ts"

import { LANE_LABELS } from "./layout.ts"

const OUTLINE_LANES: FlowLane[] = [
  "links",
  "inputs",
  "manager",
  "workers",
  "subagents",
  "resources",
]

export interface FlowOutlineViewProps {
  graph: FlowGraph
  selectedNodeId: string | null
  selectedEdgeId: string | null
  tracedNodeIds: Set<string> | null
  onSelectNode: (nodeId: string) => void
  onSelectEdge: (edgeId: string) => void
  onOpenChat: (agentId: string) => void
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
              : "border-border bg-surface-subtle text-muted-foreground hover:bg-surface-hover",
          )}
        >
          <HugeiconsIcon
            icon={ArrowRightIcon}
            strokeWidth={2}
            className="size-2.5"
            aria-hidden="true"
          />
          <span>
            {edge.target.replace(
              /^(agent|subagent|mcp|tool|dir|env|link|trigger):/,
              "",
            )}
          </span>
          <span className="text-faint">({edge.label})</span>
        </button>
      ))}
    </div>
  )
}

export function FlowOutlineView({
  graph,
  selectedNodeId,
  selectedEdgeId,
  tracedNodeIds,
  onSelectNode,
  onSelectEdge,
  onOpenChat,
}: FlowOutlineViewProps) {
  return (
    <div
      role="tree"
      aria-label="Workflow outline"
      className="flex-1 overflow-y-auto px-4 py-5 sm:px-6 sm:py-6"
    >
      <div className="mx-auto grid max-w-5xl gap-4 md:grid-cols-2 lg:grid-cols-3">
        {OUTLINE_LANES.map((lane) => {
          const items = graph.nodes.filter((n) => n.lane === lane)
          if (items.length === 0) return null
          return (
            <section
              key={lane}
              aria-label={LANE_LABELS[lane]}
              className="border-border bg-card rounded-2xl border p-3"
            >
              <div className="mb-2 flex items-center justify-between">
                <h3 className="text-muted-foreground text-xs font-semibold tracking-wide uppercase">
                  {LANE_LABELS[lane]}
                </h3>
                <Badge variant="secondary">{items.length}</Badge>
              </div>
              <div className="space-y-2">
                {items.map((node) => {
                  const dimmed =
                    tracedNodeIds !== null && !tracedNodeIds.has(node.id)
                  return (
                    <div
                      key={node.id}
                      role="treeitem"
                      aria-selected={selectedNodeId === node.id}
                      className={cn(
                        "rounded-xl border p-2 transition-opacity",
                        selectedNodeId === node.id
                          ? "border-ring bg-surface-selected"
                          : "border-border bg-background",
                        dimmed && "opacity-35",
                      )}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <button
                          type="button"
                          onClick={() => onSelectNode(node.id)}
                          className="min-w-0 flex-1 text-left"
                        >
                          <div className="text-foreground truncate text-xs font-semibold">
                            {node.title}
                          </div>
                          <div className="text-muted-foreground text-2xs truncate">
                            {node.subtitle}
                          </div>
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
                              <Button
                                type="button"
                                size="icon-xs"
                                variant="ghost"
                                aria-label={`Open chat for ${node.title}`}
                                onClick={() =>
                                  node.agentId && onOpenChat(node.agentId)
                                }
                              >
                                <HugeiconsIcon
                                  icon={MessageSquareIcon}
                                  strokeWidth={2}
                                  className="size-3"
                                  aria-hidden="true"
                                />
                              </Button>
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
                  )
                })}
              </div>
            </section>
          )
        })}
      </div>
    </div>
  )
}
