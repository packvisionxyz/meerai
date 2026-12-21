import {
  Alert02Icon,
  MessageSquareIcon,
  SparklesIcon,
  Wrench01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  BaseEdge,
  type Edge,
  EdgeLabelRenderer,
  type EdgeProps,
  getSmoothStepPath,
} from "@xyflow/react"
import { memo } from "react"

import { cn } from "@/lib/utils.ts"

import type { FlowBubbleKind, FlowEdgeDirection } from "./projection.ts"

export interface AnnotatedEdgeData extends Record<string, unknown> {
  fromLabel: string
  toLabel: string
  direction: FlowEdgeDirection
  bubbleKind: FlowBubbleKind
  bubbleText: string
  onSelectEdge?: (edgeId: string) => void
}

export type AnnotatedFlowEdge = Edge<AnnotatedEdgeData, "annotated">

const BUBBLE_TONE: Record<FlowBubbleKind, string> = {
  idle: "border-hairline bg-panel/95 text-muted-foreground",
  working: "border-success/50 bg-status-success-bg text-foreground",
  thought: "border-info/50 bg-status-info-bg text-foreground",
  inform: "border-primary/40 bg-panel text-foreground shadow-sm",
  question: "border-warning/60 bg-status-warning-bg text-warning",
  error: "border-destructive/60 bg-status-error-bg text-destructive",
}

const BUBBLE_TAG: Record<FlowBubbleKind, string> = {
  idle: "",
  working: "working",
  thought: "thought",
  inform: "inform",
  question: "waiting",
  error: "error",
}

function BubbleIcon({ kind }: { kind: FlowBubbleKind }) {
  switch (kind) {
    case "working":
      return (
        <HugeiconsIcon
          icon={Wrench01Icon}
          strokeWidth={2}
          className="size-2.5 shrink-0"
          aria-hidden="true"
        />
      )
    case "thought":
      return (
        <HugeiconsIcon
          icon={SparklesIcon}
          strokeWidth={2}
          className="size-2.5 shrink-0"
          aria-hidden="true"
        />
      )
    case "question":
    case "error":
      return (
        <HugeiconsIcon
          icon={Alert02Icon}
          strokeWidth={2}
          className="size-2.5 shrink-0"
          aria-hidden="true"
        />
      )
    case "inform":
    case "idle":
      return (
        <HugeiconsIcon
          icon={MessageSquareIcon}
          strokeWidth={2}
          className="size-2.5 shrink-0"
          aria-hidden="true"
        />
      )
  }
}

export const FlowAnnotatedEdge = memo(function FlowAnnotatedEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  style,
  markerStart,
  markerEnd,
  selected,
  data,
}: EdgeProps<AnnotatedFlowEdge>) {
  const [edgePath, labelX, labelY] = getSmoothStepPath({
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
    borderRadius: 14,
  })

  const kind = data?.bubbleKind ?? "idle"
  const fromLabel = data?.fromLabel ?? ""
  const toLabel = data?.toLabel ?? ""
  const text = data?.bubbleText ?? ""
  const isActive = kind !== "idle"
  const showBubble =
    (isActive || Boolean(selected)) &&
    Boolean(text || (selected && fromLabel && toLabel))
  const anchorX = sourceY < targetY ? targetX : labelX
  const anchorY = sourceY < targetY ? targetY - 30 : labelY

  return (
    <>
      <BaseEdge
        id={id}
        path={edgePath}
        style={style}
        markerStart={markerStart}
        markerEnd={markerEnd}
      />
      {showBubble && (
        <EdgeLabelRenderer>
          <div
            style={{
              position: "absolute",
              transform: `translate(-50%, -50%) translate(${anchorX}px,${anchorY}px)`,
              pointerEvents: "all",
              zIndex: selected ? 30 : 20,
            }}
            className="nodrag nopan"
          >
            <button
              type="button"
              data-testid={`edge-bubble-${id}`}
              aria-label={`${fromLabel || "source"} to ${toLabel || "target"}, ${kind}`}
              onClick={(e) => {
                e.stopPropagation()
                data?.onSelectEdge?.(id)
              }}
              className={cn(
                "text-3xs flex max-w-48 flex-col gap-0.5 rounded-xl border px-2 py-1 text-left shadow-xs backdrop-blur-xs transition-all",
                BUBBLE_TONE[kind],
                selected && "ring-ring ring-2",
              )}
            >
              {fromLabel && toLabel && (
                <div className="text-muted-foreground flex items-center justify-between gap-1.5 leading-none font-medium">
                  <span className="truncate">
                    {fromLabel === toLabel
                      ? fromLabel
                      : `${fromLabel} → ${toLabel}`}
                  </span>
                  {isActive && BUBBLE_TAG[kind] && (
                    <span className="uppercase opacity-80">
                      {BUBBLE_TAG[kind]}
                    </span>
                  )}
                </div>
              )}
              <div className="flex items-center gap-1 leading-snug font-medium">
                {isActive && <BubbleIcon kind={kind} />}
                <span className="truncate">{text || "idle"}</span>
              </div>
            </button>
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  )
})
