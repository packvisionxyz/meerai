import {
  BotIcon,
  ClockIcon,
  CpuIcon,
  FolderOpenIcon,
  Key01Icon,
  Link02Icon,
  MessageSquareIcon,
  Plug01Icon,
  SentIcon,
  ShieldAlertIcon,
  WebhookIcon,
  Wrench01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { Handle, type Node, type NodeProps, Position } from "@xyflow/react"
import { memo } from "react"

import { Badge } from "@/components/ui/badge.tsx"
import { cn } from "@/lib/utils.ts"

import type {
  FlowNodeItem,
  FlowNodeKind,
  FlowNodeStatus,
} from "./projection.ts"

export interface FlowCardNodeData extends Record<string, unknown> {
  item: FlowNodeItem
  costTint: boolean
  dimmed: boolean
}

export type FlowCardNode = Node<FlowCardNodeData, "flowCard">

const STATUS_DOT: Record<FlowNodeStatus, string> = {
  idle: "bg-muted-foreground",
  running: "bg-success",
  paused: "bg-warning",
  blocked: "bg-warning",
  error: "bg-destructive",
  disabled: "bg-faint",
  untrusted: "bg-warning",
}

const STATUS_BORDER: Record<FlowNodeStatus, string> = {
  idle: "border-border",
  running: "border-success/40",
  paused: "border-warning/40",
  blocked: "border-warning/40",
  error: "border-destructive/40",
  disabled: "border-border opacity-70",
  untrusted: "border-warning/40",
}

function NodeIcon({ kind }: { kind: FlowNodeKind }) {
  switch (kind) {
    case "chat":
      return (
        <HugeiconsIcon
          icon={MessageSquareIcon}
          strokeWidth={2}
          className="text-primary size-4"
          aria-hidden="true"
        />
      )
    case "telegram":
      return (
        <HugeiconsIcon
          icon={SentIcon}
          strokeWidth={2}
          className="text-info size-4"
          aria-hidden="true"
        />
      )
    case "trigger":
      return (
        <HugeiconsIcon
          icon={ClockIcon}
          strokeWidth={2}
          className="text-info size-4"
          aria-hidden="true"
        />
      )
    case "orchestrator":
      return (
        <HugeiconsIcon
          icon={ShieldAlertIcon}
          strokeWidth={2}
          className="text-primary size-4"
          aria-hidden="true"
        />
      )
    case "worker":
      return (
        <HugeiconsIcon
          icon={BotIcon}
          strokeWidth={2}
          className="text-foreground size-4"
          aria-hidden="true"
        />
      )
    case "subagent":
      return (
        <HugeiconsIcon
          icon={CpuIcon}
          strokeWidth={2}
          className="text-info size-4"
          aria-hidden="true"
        />
      )
    case "mcp":
      return (
        <HugeiconsIcon
          icon={Plug01Icon}
          strokeWidth={2}
          className="text-primary size-4"
          aria-hidden="true"
        />
      )
    case "tool":
      return (
        <HugeiconsIcon
          icon={Wrench01Icon}
          strokeWidth={2}
          className="text-foreground size-4"
          aria-hidden="true"
        />
      )
    case "dir":
      return (
        <HugeiconsIcon
          icon={FolderOpenIcon}
          strokeWidth={2}
          className="text-warning size-4"
          aria-hidden="true"
        />
      )
    case "env":
      return (
        <HugeiconsIcon
          icon={Key01Icon}
          strokeWidth={2}
          className="text-warning size-4"
          aria-hidden="true"
        />
      )
    case "link":
      return (
        <HugeiconsIcon
          icon={Link02Icon}
          strokeWidth={2}
          className="text-info size-4"
          aria-hidden="true"
        />
      )
  }
}

function TriggerOrKindIcon({ item }: { item: FlowNodeItem }) {
  if (item.kind === "trigger" && item.subtitle === "webhook") {
    return (
      <HugeiconsIcon
        icon={WebhookIcon}
        strokeWidth={2}
        className="text-info size-4"
        aria-hidden="true"
      />
    )
  }
  return <NodeIcon kind={item.kind} />
}

export const FlowNodeCard = memo(function FlowNodeCard({
  data,
  selected,
}: NodeProps<FlowCardNode>) {
  const { item, costTint, dimmed } = data
  const acceptsInput =
    item.kind === "orchestrator" ||
    item.kind === "worker" ||
    item.kind === "subagent" ||
    item.kind === "mcp" ||
    item.kind === "tool" ||
    item.kind === "dir" ||
    item.kind === "env" ||
    item.kind === "link"
  const emitsOutput =
    item.kind === "chat" ||
    item.kind === "telegram" ||
    item.kind === "trigger" ||
    item.kind === "orchestrator" ||
    item.kind === "worker"

  return (
    <div
      data-testid={`flow-node-${item.id}`}
      className={cn(
        "bg-card text-card-foreground max-w-62 min-w-54 rounded-2xl border px-3.5 py-2.5 shadow-sm transition-opacity",
        STATUS_BORDER[item.status],
        selected && "ring-ring ring-2",
        dimmed && "opacity-30",
      )}
    >
      {acceptsInput && (
        <Handle
          id="in"
          type="target"
          position={Position.Left}
          aria-label={`Connect to ${item.title}`}
          className="!border-card !bg-primary !size-2.5 !border-2"
        />
      )}

      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <TriggerOrKindIcon item={item} />
          <span className="text-foreground truncate text-xs font-semibold">
            {item.title}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {item.pendingCount > 0 && (
            <Badge
              variant="outline"
              className="border-warning/40 bg-status-warning-bg text-warning"
            >
              {item.pendingCount}
            </Badge>
          )}
          <span
            aria-label={`Status ${item.status}`}
            className={cn(
              "inline-block size-2 rounded-full",
              STATUS_DOT[item.status],
            )}
          />
        </div>
      </div>

      <p className="text-muted-foreground text-2xs mt-1 truncate">
        {item.subtitle}
      </p>

      <div className="mt-2 flex flex-wrap items-center justify-between gap-1">
        {item.badge && (
          <Badge variant="secondary" className="text-3xs">
            {item.badge}
          </Badge>
        )}
        {costTint && item.costUsd > 0 && (
          <Badge
            variant="outline"
            className={cn(
              "text-3xs",
              item.costUsd >= 1
                ? "border-warning/40 bg-status-warning-bg text-warning"
                : "border-info/40 bg-status-info-bg text-info",
            )}
          >
            ${item.costUsd.toFixed(2)}
          </Badge>
        )}
      </div>

      {emitsOutput && (
        <Handle
          id="out"
          type="source"
          position={Position.Right}
          aria-label={`Connect from ${item.title}`}
          className="!border-card !bg-primary !size-2.5 !border-2"
        />
      )}
    </div>
  )
})
