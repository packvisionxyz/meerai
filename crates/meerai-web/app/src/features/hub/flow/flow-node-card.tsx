import {
  BotIcon,
  ChevronDownIcon,
  ChevronUpIcon,
  CpuIcon,
  Settings02Icon,
  ShieldCheckIcon,
  SparklesIcon,
  Wrench01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { Handle, type Node, type NodeProps, Position } from "@xyflow/react"
import { memo } from "react"

import { Badge } from "@/components/ui/badge.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { cn } from "@/lib/utils.ts"

import type { FlowNodeItem, FlowNodeStatus } from "./projection.ts"

export interface FlowCardNodeData extends Record<string, unknown> {
  item: FlowNodeItem
  costTint: boolean
  onToggleSubagents?: (agentId: string) => void
  onOpenSetup?: (agentId: string) => void
}

export type FlowCardNode = Node<FlowCardNodeData, "flowCard">

const STATUS_DOT: Record<FlowNodeStatus, string> = {
  idle: "bg-muted-foreground",
  running: "bg-success animate-pulse",
  paused: "bg-warning",
  blocked: "bg-warning",
  error: "bg-destructive",
  disabled: "bg-faint",
}

const STATUS_BORDER: Record<FlowNodeStatus, string> = {
  idle: "border-border",
  running: "border-success/60 shadow-sm",
  paused: "border-warning/40 opacity-85",
  blocked: "border-warning/60",
  error: "border-destructive/60",
  disabled: "border-border opacity-70",
}

function activityLabel(item: FlowNodeItem): string | null {
  if (item.activeTool) {
    return `Tool: ${item.activeTool}`
  }
  if (item.liveSummary) {
    if (item.liveActivityKind === "thinking") {
      return `Thinking: ${item.liveSummary}`
    }
    return item.liveSummary
  }
  if (item.currentTaskTitle && item.kind !== "subagent") {
    return item.currentTaskTitle
  }
  return null
}

function nodeDescription(item: FlowNodeItem): string {
  const parts: string[] = [item.kind, item.status]
  if (item.ongoingTaskCount > 0) {
    parts.push(
      `${item.ongoingTaskCount} open task${item.ongoingTaskCount === 1 ? "" : "s"}`,
    )
  }
  if (item.doneTaskCount > 0) {
    parts.push(`${item.doneTaskCount} done`)
  }
  if (item.subagentCount > 0) {
    parts.push(
      `${item.subagentCount} subagent${item.subagentCount === 1 ? "" : "s"}`,
    )
  }
  if (item.pendingCount > 0) {
    parts.push(`${item.pendingCount} waiting`)
  }
  return parts.join(", ")
}

export const FlowNodeCard = memo(function FlowNodeCard({
  data,
  selected,
}: NodeProps<FlowCardNode>) {
  const { item, costTint, onToggleSubagents, onOpenSetup } = data
  const isCeo = item.kind === "orchestrator"
  const isSubagent = item.kind === "subagent"
  const acceptsInput = item.kind === "worker" || item.kind === "subagent"
  const emitsOutput = item.kind === "orchestrator" || item.kind === "worker"
  const liveLine = activityLabel(item)

  if (isSubagent) {
    return (
      <div
        data-testid={`flow-node-${item.id}`}
        role="group"
        aria-label={item.title}
        aria-description={nodeDescription(item)}
        className={cn(
          "bg-card text-card-foreground w-36 rounded-xl border px-2.5 py-1.5 shadow-xs transition-all",
          STATUS_BORDER[item.status],
          selected && "ring-ring ring-2",
        )}
      >
        <Handle
          id="in"
          type="target"
          position={Position.Top}
          aria-label={`Connect to ${item.title}`}
          className="!border-card !bg-primary !size-2 !border-2"
        />
        <div className="flex items-center justify-between gap-1.5">
          <div className="flex min-w-0 items-center gap-1.5">
            <span className="border-info/30 bg-status-info-bg text-info flex size-5 shrink-0 items-center justify-center rounded-md border">
              <HugeiconsIcon
                icon={CpuIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
            </span>
            <span className="text-foreground truncate text-xs font-medium">
              {item.title}
            </span>
          </div>
          <span
            aria-label={`Status ${item.status}`}
            title={item.status}
            className={cn(
              "inline-block size-2 shrink-0 rounded-full",
              STATUS_DOT[item.status],
            )}
          />
        </div>
        {liveLine && (
          <div className="border-success/30 bg-status-success-bg text-foreground text-3xs mt-1.5 flex items-center gap-1 rounded-md border px-1.5 py-0.5">
            <HugeiconsIcon
              icon={item.activeTool ? Wrench01Icon : SparklesIcon}
              strokeWidth={2}
              className="size-2.5 shrink-0"
              aria-hidden="true"
            />
            <span className="truncate">{liveLine}</span>
          </div>
        )}
      </div>
    )
  }

  return (
    <div
      data-testid={`flow-node-${item.id}`}
      role="group"
      aria-label={item.title}
      aria-description={nodeDescription(item)}
      className={cn(
        "bg-card text-card-foreground w-56 rounded-2xl border px-3 py-2.5 shadow-sm transition-all",
        isCeo && "border-primary/60 bg-surface-subtle",
        STATUS_BORDER[item.status],
        selected && "ring-ring ring-2",
      )}
    >
      {acceptsInput && (
        <Handle
          id="in"
          type="target"
          position={Position.Top}
          aria-label={`Connect to ${item.title}`}
          className="!border-card !bg-primary !size-2.5 !border-2"
        />
      )}

      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span
            className={cn(
              "flex size-6 shrink-0 items-center justify-center rounded-lg border",
              isCeo
                ? "border-primary/40 bg-primary/10 text-primary"
                : "border-border bg-muted text-foreground",
            )}
          >
            <HugeiconsIcon
              icon={isCeo ? ShieldCheckIcon : BotIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </span>
          <div className="min-w-0">
            <div className="text-foreground truncate text-xs font-semibold">
              {item.title}
            </div>
            {item.subtitle && (
              <div className="text-muted-foreground text-3xs truncate">
                {item.subtitle}
              </div>
            )}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {item.pendingCount > 0 && (
            <Badge
              variant="outline"
              className="border-warning/40 bg-status-warning-bg text-warning text-3xs"
            >
              {item.pendingCount}
            </Badge>
          )}
          <span
            aria-label={`Status ${item.status}`}
            title={item.status}
            className={cn(
              "inline-block size-2 rounded-full",
              STATUS_DOT[item.status],
            )}
          />
        </div>
      </div>

      {liveLine && (
        <div
          className={cn(
            "text-3xs mt-2 flex items-center gap-1.5 rounded-lg border px-2 py-1",
            item.status === "error"
              ? "border-destructive/30 bg-status-error-bg text-destructive"
              : item.status === "blocked"
                ? "border-warning/30 bg-status-warning-bg text-warning"
                : item.status === "running"
                  ? "border-success/30 bg-status-success-bg text-foreground"
                  : "border-border/70 bg-background/70 text-muted-foreground",
          )}
        >
          <HugeiconsIcon
            icon={item.activeTool ? Wrench01Icon : SparklesIcon}
            strokeWidth={2}
            className="size-2.5 shrink-0"
            aria-hidden="true"
          />
          <span className="truncate">{liveLine}</span>
        </div>
      )}

      <div className="mt-2 flex items-center justify-between gap-1.5">
        <div className="flex min-w-0 flex-wrap items-center gap-1">
          {isCeo && item.badge && (
            <Badge variant="default" className="text-3xs">
              {item.badge}
            </Badge>
          )}
          {(item.ongoingTaskCount > 0 || item.doneTaskCount > 0) && (
            <Badge variant="outline" className="text-3xs tabular-nums">
              {item.ongoingTaskCount} open · {item.doneTaskCount} done
            </Badge>
          )}
          {costTint && item.costUsd > 0 && (
            <Badge
              variant="outline"
              className={cn(
                "text-3xs tabular-nums",
                item.costUsd >= 1
                  ? "border-warning/40 bg-status-warning-bg text-warning"
                  : "border-info/40 bg-status-info-bg text-info",
              )}
            >
              ${item.costUsd.toFixed(2)}
            </Badge>
          )}
        </div>

        {item.agentId && (
          <div className="nodrag nopan flex shrink-0 items-center gap-1">
            {item.subagentCount > 0 && (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation()
                  if (item.agentId) onToggleSubagents?.(item.agentId)
                }}
                aria-label={
                  item.subagentsExpanded
                    ? `Hide subagents for ${item.title}`
                    : `Show subagents for ${item.title}`
                }
                aria-expanded={item.subagentsExpanded}
                title={
                  item.subagentsExpanded
                    ? "Hide managed subagents"
                    : "Show managed subagents"
                }
                className={cn(
                  "text-3xs inline-flex h-6 items-center gap-0.5 rounded-full border px-1.5 transition-colors",
                  item.subagentsExpanded
                    ? "border-primary/50 bg-primary/10 text-foreground"
                    : "border-border bg-background hover:bg-surface-hover text-muted-foreground",
                )}
              >
                <HugeiconsIcon
                  icon={CpuIcon}
                  strokeWidth={2}
                  className="size-2.5"
                  aria-hidden="true"
                />
                <span>{item.subagentCount}</span>
                <HugeiconsIcon
                  icon={
                    item.subagentsExpanded ? ChevronUpIcon : ChevronDownIcon
                  }
                  strokeWidth={2}
                  className="size-2.5"
                  aria-hidden="true"
                />
              </button>
            )}
            <IconButton
              label={`Permissions and skills for ${item.title}`}
              tooltip={false}
              onClick={(e) => {
                e.stopPropagation()
                if (item.agentId) onOpenSetup?.(item.agentId)
              }}
              className="border-border bg-background hover:bg-surface-hover text-muted-foreground hover:text-foreground rounded-full border"
              icon={
                <HugeiconsIcon
                  icon={Settings02Icon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
              }
            />
          </div>
        )}
      </div>

      {emitsOutput && (
        <Handle
          id="out"
          type="source"
          position={Position.Bottom}
          aria-label={`Connect from ${item.title}`}
          className="!border-card !bg-primary !size-2.5 !border-2"
        />
      )}
    </div>
  )
})
