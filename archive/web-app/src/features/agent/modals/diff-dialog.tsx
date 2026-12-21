import {
  ChevronLeftIcon,
  ChevronRightIcon,
  Copy01Icon,
  FileDiffIcon,
  MinusSignIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type { FileChangeDto, FileDiffResponse } from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
import { ResizeHandle } from "@/components/resize-handle.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { useResizablePanel } from "@/lib/use-resizable-panel.ts"
import { cn } from "@/lib/utils.ts"
import { useAgentStore } from "@/state/agent-store.ts"
import {
  fetchWorkspaceDiff,
  stageWorkspaceFile,
} from "@/transport/agent-api.ts"

export interface DiffDialogProps {
  open: boolean
  initialPath?: string
  initialStatus?: string
  fileChanges: ReadonlyArray<FileChangeDto>
  onCopy: (text: string) => void
  onClose: () => void
}

export function DiffDialog({
  open,
  initialPath,
  initialStatus,
  fileChanges,
  onCopy,
  onClose,
}: DiffDialogProps) {
  const dispatchAgent = useAgentStore((s) => s.dispatch)
  const [selectedPath, setSelectedPath] = useState(initialPath ?? "")
  const [selectedStatus, setSelectedStatus] = useState(initialStatus ?? "M")
  const [diff, setDiff] = useState<FileDiffResponse | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const { size: fileListWidth, handleProps: fileListHandleProps } =
    useResizablePanel({
      storageKey: "diff-dialog-files",
      defaultSize: 240,
      minSize: 160,
      maxSize: 420,
      edge: "right",
      label: "Resize changed files list",
    })

  useEffect(() => {
    if (!open) {
      setSelectedPath("")
      setSelectedStatus("M")
      setDiff(null)
      setError(null)
      return
    }
    if (initialPath) {
      setSelectedPath(initialPath)
      setSelectedStatus(initialStatus ?? "M")
    } else if (fileChanges.length > 0) {
      setSelectedPath(fileChanges[0].path)
      setSelectedStatus(fileChanges[0].status)
    }
  }, [open, initialPath, initialStatus])

  useEffect(() => {
    if (!open || selectedPath || fileChanges.length === 0) return
    setSelectedPath(fileChanges[0].path)
    setSelectedStatus(fileChanges[0].status)
  }, [open, fileChanges, selectedPath])

  useEffect(() => {
    if (!open || !selectedPath) return
    let cancelled = false
    setLoading(true)
    setError(null)
    void fetchWorkspaceDiff(selectedPath, selectedStatus)
      .then((next) => {
        if (!cancelled) setDiff(next)
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load diff")
          setDiff(null)
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [open, selectedPath, selectedStatus])

  if (!open) return null

  const activeIndex = fileChanges.findIndex(
    (c) => c.path === selectedPath && c.status === selectedStatus,
  )
  const resolvedIndex =
    activeIndex >= 0
      ? activeIndex
      : fileChanges.findIndex((c) => c.path === selectedPath)
  const activeChange =
    resolvedIndex >= 0 ? fileChanges[resolvedIndex] : undefined

  const selectIndex = (index: number) => {
    const target = fileChanges[index]
    if (!target) return
    setSelectedPath(target.path)
    setSelectedStatus(target.status)
  }

  const toggleStage = async (stage: boolean) => {
    if (!selectedPath) return
    try {
      const changes = await stageWorkspaceFile(selectedPath, stage)
      dispatchAgent({ type: "updateFileChanges", changes })
    } catch (err) {
      setError(err instanceof Error ? err.message : "Stage operation failed")
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-5xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5 pr-8">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={FileDiffIcon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle className="truncate font-mono text-xs">
              {selectedPath || "Workspace Diff"}
            </DialogTitle>
            {diff && (
              <div className="ml-auto flex shrink-0 items-center gap-1.5">
                <StatusBadge tone="success">+{diff.additions}</StatusBadge>
                <Badge variant="destructive">-{diff.deletions}</Badge>
              </div>
            )}
          </div>
          <DialogDescription>
            Inspect side-by-side workspace file modifications.
          </DialogDescription>
        </DialogHeader>

        <div className="border-hairline bg-surface-subtle/50 divide-border/60 flex min-h-85 flex-col divide-y overflow-hidden rounded-2xl border text-xs md:flex-row md:divide-y-0">
          <div
            style={{ ["--pane-w" as string]: `${fileListWidth}px` }}
            className="md:border-hairline max-h-48 w-full space-y-1 overflow-y-auto p-2 md:max-h-[60svh] md:w-[var(--pane-w)] md:shrink-0 md:border-r"
          >
            {fileChanges.length === 0 ? (
              <EmptyPanel title="No modified files." className="py-6" />
            ) : (
              fileChanges.map((change, idx) => (
                <button
                  key={`${change.status}:${change.path}`}
                  type="button"
                  onClick={() => {
                    setSelectedPath(change.path)
                    setSelectedStatus(change.status)
                  }}
                  className={cn(
                    "text-2xs flex w-full items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-left font-mono transition-colors",
                    idx === resolvedIndex
                      ? "bg-surface-active text-foreground shadow-2xs"
                      : "text-muted-foreground hover:bg-surface-hover",
                  )}
                >
                  <Badge variant="outline" className="text-3xs shrink-0">
                    {change.status}
                  </Badge>
                  <span className="truncate">{change.path}</span>
                </button>
              ))
            )}
          </div>

          <ResizeHandle
            orientation="vertical"
            handleProps={fileListHandleProps}
            className="hidden md:flex"
          />

          <div className="bg-surface text-2xs max-h-[60svh] min-w-0 flex-1 overflow-auto font-mono">
            {loading ? (
              <p className="text-muted-foreground p-4">Loading diff…</p>
            ) : error ? (
              <p className="text-destructive p-4">{error}</p>
            ) : !diff ? (
              <p className="text-muted-foreground p-4">
                Select a file to inspect its diff.
              </p>
            ) : (
              <table className="w-full border-collapse">
                <tbody>
                  {diff.rows.map((row, idx) => {
                    if (row.kind.type === "hunkHeader") {
                      return (
                        <tr key={idx} className="bg-surface-subtle text-info">
                          <td colSpan={4} className="px-3 py-1">
                            {row.kind.data.text}
                          </td>
                        </tr>
                      )
                    }
                    const isAdded = row.kind.type === "added"
                    const isRemoved = row.kind.type === "removed"
                    const isModified = row.kind.type === "modified"
                    return (
                      <tr key={idx} className="border-hairline/30 border-b">
                        <td className="text-faint w-10 px-2 py-0.5 text-right tabular-nums select-none">
                          {row.left?.lineNo ?? ""}
                        </td>
                        <td
                          className={cn(
                            "w-1/2 px-2 py-0.5 break-all whitespace-pre-wrap",
                            (isRemoved || isModified) &&
                              "bg-diff-removed-bg text-diff-removed",
                            !isRemoved && !isModified && "text-diff-context",
                          )}
                        >
                          {row.left?.text ?? ""}
                        </td>
                        <td className="border-hairline/50 text-faint w-10 border-l px-2 py-0.5 text-right tabular-nums select-none">
                          {row.right?.lineNo ?? ""}
                        </td>
                        <td
                          className={cn(
                            "w-1/2 px-2 py-0.5 break-all whitespace-pre-wrap",
                            (isAdded || isModified) &&
                              "bg-diff-added-bg text-diff-added",
                            !isAdded && !isModified && "text-diff-context",
                          )}
                        >
                          {row.right?.text ?? ""}
                        </td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            )}
          </div>
        </div>

        <DialogFooter className="justify-between">
          <div className="flex items-center gap-2">
            {fileChanges.length > 1 && (
              <div className="flex items-center gap-1">
                <Button
                  type="button"
                  size="icon-sm"
                  variant="outline"
                  aria-label="Previous file"
                  title="Previous file"
                  disabled={resolvedIndex <= 0}
                  onClick={() => selectIndex(resolvedIndex - 1)}
                >
                  <HugeiconsIcon
                    icon={ChevronLeftIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </Button>
                <span className="text-muted-foreground text-2xs px-1 font-mono tabular-nums">
                  {resolvedIndex >= 0 ? resolvedIndex + 1 : 0}/
                  {fileChanges.length}
                </span>
                <Button
                  type="button"
                  size="icon-sm"
                  variant="outline"
                  aria-label="Next file"
                  title="Next file"
                  disabled={
                    resolvedIndex < 0 || resolvedIndex >= fileChanges.length - 1
                  }
                  onClick={() => selectIndex(resolvedIndex + 1)}
                >
                  <HugeiconsIcon
                    icon={ChevronRightIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </Button>
              </div>
            )}
            {selectedPath && (
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => onCopy(selectedPath)}
              >
                <HugeiconsIcon
                  icon={Copy01Icon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
                <span>Copy path</span>
              </Button>
            )}
            {activeChange?.unstaged && (
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => void toggleStage(true)}
              >
                <HugeiconsIcon
                  icon={Tick02Icon}
                  strokeWidth={2}
                  className="text-success size-3.5"
                  aria-hidden="true"
                />
                <span>Stage</span>
              </Button>
            )}
            {activeChange?.staged && (
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => void toggleStage(false)}
              >
                <HugeiconsIcon
                  icon={MinusSignIcon}
                  strokeWidth={2}
                  className="text-warning size-3.5"
                  aria-hidden="true"
                />
                <span>Unstage</span>
              </Button>
            )}
          </div>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
