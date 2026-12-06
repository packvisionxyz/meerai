import {
  ArrowRightIcon,
  Key01Icon,
  MessageSquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type { WorkspaceEnvEntryDto } from "@/protocol/generated"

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
  { lane: "manager", label: "CEO" },
  { lane: "workers", label: "Workers" },
  { lane: "subagents", label: "Managed Subagents" },
]

export interface FlowOutlineViewProps {
  graph: FlowGraph
  envVars: ReadonlyArray<WorkspaceEnvEntryDto>
  selectedNodeId: string | null
  selectedEdgeId: string | null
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
  onSelectNode,
  onSelectEdge,
  onOpenChat,
  onOpenWorkspaceSettings,
}: FlowOutlineViewProps) {
  return (
    <div
      role="tree"
      aria-label="Workflow outline"
      className="flex-1 overflow-y-auto px-4 py-5 sm:px-6 sm:py-6"
    >
      <div className="mx-auto grid max-w-5xl gap-4 md:grid-cols-2 lg:grid-cols-3">
        {OUTLINE_LANES.map(({ lane, label }) => {
          const items = graph.nodes.filter((n) => n.lane === lane)
          if (items.length === 0) return null
          return (
            <section
              key={lane}
              aria-label={label}
              className="border-border bg-card rounded-2xl border p-3"
            >
              <div className="mb-2 flex items-center justify-between">
                <h3 className="text-muted-foreground text-xs font-semibold tracking-wide uppercase">
                  {label}
                </h3>
                <Badge variant="secondary">{items.length}</Badge>
              </div>
              <div className="space-y-2">
                {items.map((node) => (
                  <div
                    key={node.id}
                    role="treeitem"
                    aria-selected={selectedNodeId === node.id}
                    className={cn(
                      "rounded-xl border p-2",
                      selectedNodeId === node.id
                        ? "border-ring bg-surface-selected"
                        : "border-border bg-background",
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
                ))}
              </div>
            </section>
          )
        })}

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
            <p className="text-muted-foreground text-2xs">
              No environment variables configured.
            </p>
          ) : (
            <div className="space-y-1.5">
              {envVars.map((env) => (
                <div
                  key={env.key}
                  className="border-border bg-background flex items-center justify-between gap-2 rounded-lg border px-2 py-1 text-xs"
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
