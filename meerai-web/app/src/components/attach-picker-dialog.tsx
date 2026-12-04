import {
  File01Icon,
  Folder01Icon,
  Search01Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useMemo, useState } from "react"

import type {
  PromptAttachmentDto,
  PromptAttachmentKindDto,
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

type FilterKind = "all" | "file" | "dir"

export interface AttachPickerDialogProps {
  open: boolean
  files: ReadonlyArray<string>
  dirs: ReadonlyArray<string>
  attachments: ReadonlyArray<PromptAttachmentDto>
  onToggleAttachment: (attachment: PromptAttachmentDto) => void
  onBrowseDirectory?: () => void
  onClose: () => void
}

const MAX_VISIBLE_ENTRIES = 150

function normalizePath(path: string, kind: PromptAttachmentKindDto): string {
  const trimmed = path.trim()
  if (kind === "dir" && trimmed.length > 1) {
    return trimmed.replace(/\/+$/, "")
  }
  return trimmed
}

export function AttachPickerDialog({
  open,
  files,
  dirs,
  attachments,
  onToggleAttachment,
  onBrowseDirectory,
  onClose,
}: AttachPickerDialogProps) {
  const [query, setQuery] = useState("")
  const [kindFilter, setKindFilter] = useState<FilterKind>("all")

  const attachedKeys = useMemo(
    () =>
      new Set(
        attachments.map(
          (item) => `${item.kind}:${normalizePath(item.path, item.kind)}`,
        ),
      ),
    [attachments],
  )

  const candidates = useMemo(() => {
    const q = query.trim().toLowerCase()
    const items: PromptAttachmentDto[] = []

    if (kindFilter === "all" || kindFilter === "dir") {
      for (const rawDir of dirs) {
        const clean = normalizePath(rawDir, "dir")
        if (!clean) continue
        if (!q || clean.toLowerCase().includes(q)) {
          items.push({ path: clean, kind: "dir" })
        }
      }
    }

    if (kindFilter === "all" || kindFilter === "file") {
      for (const file of files) {
        if (!file) continue
        if (!q || file.toLowerCase().includes(q)) {
          items.push({ path: file, kind: "file" })
        }
      }
    }

    return items.slice(0, MAX_VISIBLE_ENTRIES)
  }, [dirs, files, kindFilter, query])

  const customPath = query.trim()
  const showCustom =
    customPath.length > 0 &&
    !candidates.some(
      (item) => item.path.toLowerCase() === customPath.toLowerCase(),
    )

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl!">
        <DialogHeader>
          <DialogTitle>Attach files & directories</DialogTitle>
          <DialogDescription>
            Select workspace files or directories to include with this prompt.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl
              ariaLabel="Attachment type filter"
              value={kindFilter}
              onChange={setKindFilter}
              size="sm"
              options={[
                { value: "all", label: "All" },
                { value: "file", label: "Files" },
                { value: "dir", label: "Directories" },
              ]}
            />
            <div className="relative min-w-48 flex-1">
              <HugeiconsIcon
                icon={Search01Icon}
                strokeWidth={2}
                className="text-faint pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2"
                aria-hidden="true"
              />
              <Input
                aria-label="Filter files or directories"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Filter files or directories…"
                className="pl-8.5"
                autoFocus
              />
            </div>
            {onBrowseDirectory && (
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => {
                  onClose()
                  onBrowseDirectory()
                }}
              >
                <HugeiconsIcon
                  icon={Folder01Icon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
                <span>Browse…</span>
              </Button>
            )}
          </div>

          {showCustom && (
            <div className="border-border bg-surface-subtle/70 flex flex-wrap items-center gap-2 rounded-xl border px-3 py-2">
              <span className="text-muted-foreground min-w-0 flex-1 truncate font-mono">
                {customPath}
              </span>
              {kindFilter !== "dir" && (
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  onClick={() =>
                    onToggleAttachment({ path: customPath, kind: "file" })
                  }
                >
                  Attach file
                </Button>
              )}
              {kindFilter !== "file" && (
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  onClick={() =>
                    onToggleAttachment({
                      path: normalizePath(customPath, "dir"),
                      kind: "dir",
                    })
                  }
                >
                  Attach dir
                </Button>
              )}
            </div>
          )}

          <div className="border-border bg-surface-subtle/40 max-h-72 space-y-0.5 overflow-y-auto rounded-2xl border p-1.5">
            {candidates.map((item) => {
              const key = `${item.kind}:${item.path}`
              const selected = attachedKeys.has(key)
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => onToggleAttachment(item)}
                  className={cn(
                    "flex w-full items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left transition-colors",
                    selected
                      ? "bg-surface-active text-foreground"
                      : "text-muted-foreground hover:bg-surface-hover hover:text-foreground",
                  )}
                >
                  <HugeiconsIcon
                    icon={item.kind === "dir" ? Folder01Icon : File01Icon}
                    strokeWidth={2}
                    className={cn(
                      "size-3.5 shrink-0",
                      item.kind === "dir" ? "text-primary" : "text-faint",
                    )}
                    aria-hidden="true"
                  />
                  <span className="min-w-0 flex-1 truncate font-mono">
                    {item.kind === "dir" ? `${item.path}/` : item.path}
                  </span>
                  <span className="text-faint text-3xs shrink-0 uppercase">
                    {item.kind}
                  </span>
                  {selected && (
                    <HugeiconsIcon
                      icon={Tick02Icon}
                      strokeWidth={2}
                      className="text-primary size-3.5 shrink-0"
                      aria-hidden="true"
                    />
                  )}
                </button>
              )
            })}
            {candidates.length === 0 && (
              <EmptyPanel
                title="No matching files or directories."
                className="py-6"
              />
            )}
          </div>
        </div>

        <DialogFooter className="flex-row items-center justify-between sm:justify-between">
          <span className="text-muted-foreground text-xs">
            {attachments.length} attached
          </span>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
