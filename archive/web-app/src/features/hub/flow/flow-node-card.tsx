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

import { IconBadge } from "@/components/icon-badge.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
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
  running: "border-success/50",
  paused: "border-warning/40 opacity-90",
  blocked: "border-warning/60",
  error: "border-destructive/60",
  disabled: "border-border opacity-70",
}

function activityLabel(item: FlowNodeItem): string | null {
  if (item.activeTool) {
    return `Running ${item.activeTool}`
  }
  if (item.liveSummary) {
    if (item.liveActivityKind === "thinking") {
      return item.liveSummary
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
  const isThinking =
    !item.activeTool &&
    item.liveActivityKind === "thinking" &&
    Boolean(item.liveSummary)

  if (isSubagent) {
    return (
      <div
        data-testid={`flow-node-${item.id}`}
        role="group"
        aria-label={item.title}
        aria-description={nodeDescription(item)}
        className={cn(
          "bg-card text-card-foreground w-40 overflow-hidden rounded-xl border shadow-none transition-colors",
          STATUS_BORDER[item.status],
          selected && "ring-primary ring-2",
        )}
      >
        <Handle
          id="in"
          type="target"
          position={Position.Top}
          aria-label={`Connect to ${item.title}`}
          className="!border-card !bg-primary !size-2 !border-2"
        />
        <div className="flex items-center justify-between gap-1.5 px-2.5 py-2">
          <div className="flex min-w-0 items-center gap-1.5">
            <IconBadge tone="info" size="sm" className="size-5 rounded-md">
              <HugeiconsIcon
                icon={CpuIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
            </IconBadge>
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
          <div className="border-border bg-muted/20 text-muted-foreground text-3xs flex items-center gap-1.5 border-t px-2.5 py-1.5">
            <HugeiconsIcon
              icon={item.activeTool ? Wrench01Icon : SparklesIcon}
              strokeWidth={2}
              className="text-info size-2.5 shrink-0"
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
        "bg-card text-card-foreground w-60 overflow-hidden rounded-xl border shadow-none transition-colors",
        isCeo && "border-primary/40",
        STATUS_BORDER[item.status],
        selected && "ring-primary ring-2",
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

      <div className="flex items-start justify-between gap-2 px-3 py-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <IconBadge tone={isCeo ? "primary" : "neutral"} size="sm">
            <HugeiconsIcon
              icon={isCeo ? ShieldCheckIcon : BotIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </IconBadge>
          <div className="min-w-0">
            <div className="text-foreground truncate text-xs font-semibold">
              {item.title}
            </div>
            {item.subtitle && (
              <div className="text-muted-foreground text-3xs truncate font-mono">
                {item.subtitle}
              </div>
            )}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {item.pendingCount > 0 && (
            <StatusBadge tone="warning" dot className="text-3xs px-1.5 py-0">
              {item.pendingCount}
            </StatusBadge>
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

      {(liveLine || item.pendingCount > 0) && (
        <div
          className={cn(
            "border-border border-t px-3 py-2 text-xs",
            item.status === "error"
              ? "bg-status-error-bg text-destructive"
              : item.status === "blocked" || item.pendingCount > 0
                ? "bg-status-warning-bg text-warning"
                : isThinking
                  ? "bg-status-info-bg/70 text-foreground"
                  : "bg-muted/20 text-muted-foreground",
          )}
        >
          {isThinking && (
            <div className="text-info text-3xs mb-0.5 flex items-center gap-1 font-semibold uppercase">
              <span
                aria-hidden="true"
                className="bg-info size-1.5 animate-pulse rounded-full"
              />
              <span>Thinking</span>
            </div>
          )}
          {item.activeTool ? (
            <div className="text-primary text-3xs flex items-center gap-1 font-medium">
              <HugeiconsIcon
                icon={Wrench01Icon}
                strokeWidth={2}
                className="size-2.5 shrink-0"
                aria-hidden="true"
              />
              <span className="truncate">{liveLine}</span>
            </div>
          ) : liveLine ? (
            <p className="text-3xs line-clamp-2 leading-snug">{liveLine}</p>
          ) : (
            <p className="text-3xs font-medium">
              {item.pendingCount} waiting for approval
            </p>
          )}
        </div>
      )}

      <div className="border-border bg-muted/15 flex items-center justify-between gap-1.5 border-t px-3 py-1.5">
        <div className="flex min-w-0 flex-wrap items-center gap-1">
          {isCeo && item.badge && (
            <StatusBadge tone="primary" className="text-3xs px-1.5 py-0">
              {item.badge}
            </StatusBadge>
          )}
          {(item.ongoingTaskCount > 0 || item.doneTaskCount > 0) && (
            <Badge
              variant="outline"
              className="border-border bg-card text-3xs tabular-nums"
            >
              {item.ongoingTaskCount} open · {item.doneTaskCount} done
            </Badge>
          )}
          {costTint && item.costUsd > 0 && (
            <StatusBadge
              tone={item.costUsd >= 1 ? "warning" : "info"}
              className="text-3xs px-1.5 py-0 tabular-nums"
            >
              ${item.costUsd.toFixed(2)}
            </StatusBadge>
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
                  "text-3xs inline-flex h-6 items-center gap-0.5 rounded-md border px-1.5 transition-colors",
                  item.subagentsExpanded
                    ? "border-primary/30 bg-accent text-foreground"
                    : "border-border bg-card hover:bg-muted/40 text-muted-foreground",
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
              className="border-border bg-card hover:bg-muted/40 text-muted-foreground hover:text-foreground rounded-md border"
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
