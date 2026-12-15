import {
  Delete02Icon,
  PaletteIcon,
  StickyNote01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type Node, type NodeProps, NodeResizer } from "@xyflow/react"
import { memo } from "react"

import type { BoardColor, BoardGroup, BoardNote } from "@/protocol/generated"

import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { cn } from "@/lib/utils.ts"

const COLOR_CYCLE: BoardColor[] = [
  "neutral",
  "accent",
  "info",
  "success",
  "warning",
  "error",
]

const NOTE_TONE: Record<BoardColor, string> = {
  neutral: "border-hairline bg-panel",
  accent: "border-primary/60 bg-surface-selected",
  info: "border-info/40 bg-status-info-bg",
  success: "border-success/40 bg-status-success-bg",
  warning: "border-warning/40 bg-status-warning-bg",
  error: "border-destructive/40 bg-status-error-bg",
}

export interface StickyNoteNodeData extends Record<string, unknown> {
  note: BoardNote
  onChangeText: (id: string, text: string) => void
  onCycleColor: (id: string) => void
  onResize: (id: string, w: number, h: number) => void
  onDelete: (id: string) => void
}

export interface GroupFrameNodeData extends Record<string, unknown> {
  group: BoardGroup
  onRename: (id: string, title: string) => void
  onCycleColor: (id: string) => void
  onResize: (id: string, w: number, h: number) => void
  onDelete: (id: string) => void
}

export type StickyNoteFlowNode = Node<StickyNoteNodeData, "stickyNote">
export type GroupFrameFlowNode = Node<GroupFrameNodeData, "boardGroup">

export function nextBoardColor(current: BoardColor): BoardColor {
  const idx = COLOR_CYCLE.indexOf(current)
  return COLOR_CYCLE[(idx + 1) % COLOR_CYCLE.length] ?? "neutral"
}

export const FlowStickyNote = memo(function FlowStickyNote({
  data,
  selected,
}: NodeProps<StickyNoteFlowNode>) {
  const { note, onChangeText, onCycleColor, onResize, onDelete } = data

  return (
    <div
      data-testid={`board-note-${note.id}`}
      style={{
        width: Math.max(180, note.w),
        minHeight: Math.max(100, note.h),
      }}
      className={cn(
        "flex h-full flex-col rounded-xl border p-2 shadow-sm",
        NOTE_TONE[note.color],
        selected && "ring-ring ring-2",
      )}
    >
      <NodeResizer
        minWidth={180}
        minHeight={100}
        isVisible={Boolean(selected)}
        onResizeEnd={(_e, params) =>
          onResize(note.id, params.width, params.height)
        }
      />
      <div className="text-muted-foreground text-2xs mb-1 flex items-center justify-between gap-1">
        <span className="flex items-center gap-1 font-medium">
          <HugeiconsIcon
            icon={StickyNote01Icon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          Note
        </span>
        <div className="nodrag flex items-center gap-0.5">
          <Button
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label="Cycle note color"
            onClick={() => onCycleColor(note.id)}
          >
            <HugeiconsIcon
              icon={PaletteIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
          </Button>
          <Button
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label="Delete note"
            onClick={() => onDelete(note.id)}
          >
            <HugeiconsIcon
              icon={Delete02Icon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
          </Button>
        </div>
      </div>
      <Textarea
        value={note.text}
        onChange={(e) => onChangeText(note.id, e.target.value)}
        aria-label="Workflow note"
        placeholder="Write workflow note..."
        className="nodrag min-h-17 flex-1 resize-none border-none bg-transparent px-1 py-0.5 text-xs focus-visible:ring-0"
      />
    </div>
  )
})

export const FlowGroupFrame = memo(function FlowGroupFrame({
  data,
  selected,
}: NodeProps<GroupFrameFlowNode>) {
  const { group, onRename, onCycleColor, onResize, onDelete } = data

  return (
    <div
      data-testid={`board-group-${group.id}`}
      style={{
        width: Math.max(240, group.w),
        height: Math.max(160, group.h),
      }}
      className={cn(
        "flex flex-col rounded-2xl border border-dashed p-2",
        NOTE_TONE[group.color],
        selected && "ring-ring ring-2",
      )}
    >
      <NodeResizer
        minWidth={240}
        minHeight={160}
        isVisible={Boolean(selected)}
        onResizeEnd={(_e, params) =>
          onResize(group.id, params.width, params.height)
        }
      />
      <div className="nodrag flex items-center justify-between gap-2">
        <Input
          value={group.title}
          onChange={(e) => onRename(group.id, e.target.value)}
          aria-label="Group title"
          className="text-foreground h-6 border-none bg-transparent px-1 text-xs font-semibold focus-visible:ring-1"
        />
        <div className="flex items-center gap-0.5">
          <Button
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label="Cycle group color"
            onClick={() => onCycleColor(group.id)}
          >
            <HugeiconsIcon
              icon={PaletteIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
          </Button>
          <Button
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label="Delete group"
            onClick={() => onDelete(group.id)}
          >
            <HugeiconsIcon
              icon={Delete02Icon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
          </Button>
        </div>
      </div>
    </div>
  )
})
