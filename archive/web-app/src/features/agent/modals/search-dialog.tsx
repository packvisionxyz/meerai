import { AtSignIcon, Search01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type {
  SearchModeDto,
  WorkspacePreviewResponse,
  WorkspaceSearchMatchDto,
} from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { Input } from "@/components/ui/input.tsx"
import { cn } from "@/lib/utils.ts"
import { previewWorkspace, searchWorkspace } from "@/transport/agent-api.ts"

export interface SearchDialogProps {
  open: boolean
  initialQuery?: string
  onInsertMention: (token: string) => void
  onClose: () => void
}

export function SearchDialog({
  open,
  initialQuery = "",
  onInsertMention,
  onClose,
}: SearchDialogProps) {
  const [mode, setMode] = useState<SearchModeDto>("files")
  const [query, setQuery] = useState(initialQuery)
  const [matches, setMatches] = useState<WorkspaceSearchMatchDto[]>([])
  const [selected, setSelected] = useState<WorkspaceSearchMatchDto | null>(null)
  const [preview, setPreview] = useState<WorkspacePreviewResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setQuery(initialQuery)
    setError(null)
  }, [open, initialQuery])

  useEffect(() => {
    if (!open) return
    const timer = window.setTimeout(() => {
      void searchWorkspace(mode, query)
        .then((res) => {
          setMatches(res.matches)
          if (res.matches.length > 0) setSelected(res.matches[0])
          else {
            setSelected(null)
            setPreview(null)
          }
        })
        .catch((err) =>
          setError(err instanceof Error ? err.message : "Search failed"),
        )
    }, 120)
    return () => window.clearTimeout(timer)
  }, [open, mode, query])

  useEffect(() => {
    if (!open || !selected) return
    void previewWorkspace(selected.path, selected.line ?? 1, 28)
      .then(setPreview)
      .catch(() => setPreview(null))
  }, [open, selected])

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-4xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={Search01Icon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Search Workspace</DialogTitle>
          </div>
          <DialogDescription>
            Find files or grep workspace contents and preview lines.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl
              ariaLabel="Search mode"
              value={mode}
              onChange={setMode}
              size="sm"
              options={[
                { value: "files", label: "Files" },
                { value: "content", label: "Content" },
              ]}
            />
            <Input
              aria-label="Search workspace"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={
                mode === "files"
                  ? "Filter file paths…"
                  : "Search text in files…"
              }
              className="min-w-50 flex-1"
              autoFocus
            />
          </div>
          {error && <p className="text-destructive">{error}</p>}

          <div className="border-hairline bg-surface-subtle/50 divide-border/60 grid min-h-75 grid-cols-1 divide-y overflow-hidden rounded-2xl border md:grid-cols-[280px_1fr] md:divide-x md:divide-y-0">
            <div className="max-h-[52svh] space-y-1 overflow-y-auto p-2">
              {matches.map((m, i) => (
                <button
                  key={`${m.path}:${m.line ?? i}`}
                  type="button"
                  onClick={() => setSelected(m)}
                  className={cn(
                    "flex w-full flex-col rounded-xl px-2.5 py-2 text-left transition-colors",
                    selected?.path === m.path && selected?.line === m.line
                      ? "bg-surface-active text-foreground shadow-2xs"
                      : "text-muted-foreground hover:bg-surface-hover",
                  )}
                >
                  <span className="text-foreground text-2xs truncate font-mono font-medium">
                    {m.path}
                    {m.line ? `:${m.line}` : ""}
                  </span>
                  {m.snippet && (
                    <span className="text-faint text-2xs truncate">
                      {m.snippet}
                    </span>
                  )}
                </button>
              ))}
              {matches.length === 0 && (
                <EmptyPanel title="No matches." className="py-6" />
              )}
            </div>

            <div className="bg-surface text-2xs max-h-[52svh] overflow-auto p-3 font-mono">
              {preview ? (
                <div>
                  <div className="border-hairline text-faint mb-2 border-b pb-1.5">
                    {preview.title}
                  </div>
                  {preview.lines.map((line) => (
                    <div
                      key={line.lineNo}
                      className={cn(
                        "flex gap-3 rounded px-2 py-0.5",
                        line.highlighted && "bg-status-info-bg text-foreground",
                      )}
                    >
                      <span className="text-faint w-8 shrink-0 text-right tabular-nums select-none">
                        {line.lineNo}
                      </span>
                      <span className="break-all whitespace-pre-wrap">
                        {line.text}
                      </span>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="text-muted-foreground p-3">
                  Select a match to preview.
                </p>
              )}
            </div>
          </div>
        </div>

        <DialogFooter className="justify-between">
          <div>
            {selected && (
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => {
                  onInsertMention(`@${selected.path}`)
                  onClose()
                }}
              >
                <HugeiconsIcon
                  icon={AtSignIcon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
                <span>Insert @{selected.path}</span>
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
