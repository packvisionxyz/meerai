import {
  ArrowUpIcon,
  File01Icon,
  Folder01Icon,
  Home01Icon,
  Search01Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useMemo, useState } from "react"

import type {
  FsEntryDto,
  FsListResponse,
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
import { expandHomePath, joinPath } from "@/lib/path.ts"
import { cn } from "@/lib/utils.ts"
import { listFsEntries } from "@/transport/agent-api.ts"

type FilterKind = "all" | "file" | "dir"

export interface AttachPickerDialogProps {
  open: boolean
  workspaceRoot?: string
  attachments: ReadonlyArray<PromptAttachmentDto>
  onToggleAttachment: (attachment: PromptAttachmentDto) => void
  onBrowseDirectory?: () => void
  onClose: () => void
}

const MAX_VISIBLE_ENTRIES = 200

function normalizePath(path: string, kind: PromptAttachmentKindDto): string {
  const trimmed = path.trim()
  if (kind === "dir" && trimmed.length > 1) {
    return trimmed.replace(/[\\/]+$/, "")
  }
  return trimmed
}

function resolveTypedPath(
  raw: string,
  workspaceRoot: string,
  homePath: string | null,
): string {
  const expanded = expandHomePath(raw, homePath)
  if (!expanded) return ""
  return joinPath(workspaceRoot, expanded)
}

function entryAttachment(entry: FsEntryDto): PromptAttachmentDto {
  return {
    path: normalizePath(entry.path, entry.kind),
    kind: entry.kind,
  }
}

export function AttachPickerDialog({
  open,
  workspaceRoot = "",
  attachments,
  onToggleAttachment,
  onBrowseDirectory,
  onClose,
}: AttachPickerDialogProps) {
  const [listing, setListing] = useState<FsListResponse | null>(null)
  const [pathInput, setPathInput] = useState("")
  const [query, setQuery] = useState("")
  const [kindFilter, setKindFilter] = useState<FilterKind>("all")
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const loadDir = (path?: string) => {
    setLoading(true)
    setError(null)
    void listFsEntries(path)
      .then((response) => {
        setListing(response)
        setPathInput(response.currentPath)
      })
      .catch((err) =>
        setError(
          err instanceof Error ? err.message : "Failed to list directories",
        ),
      )
      .finally(() => setLoading(false))
  }

  useEffect(() => {
    if (!open) return
    setQuery("")
    setKindFilter("all")
    loadDir(workspaceRoot || undefined)
  }, [open, workspaceRoot])

  const attachedPaths = useMemo(
    () =>
      attachments.map((item) => ({
        kind: item.kind,
        path: normalizePath(item.path, item.kind),
      })),
    [attachments],
  )

  const findAttached = (item: PromptAttachmentDto) => {
    const clean = normalizePath(item.path, item.kind)
    return attachments.find((att) => {
      if (att.kind !== item.kind) return false
      const attPath = normalizePath(att.path, att.kind)
      if (attPath === clean) return true
      return attPath.endsWith(`/${clean}`) || clean.endsWith(`/${attPath}`)
    })
  }

  const isSelected = (item: PromptAttachmentDto) =>
    attachedPaths.some(
      (att) =>
        att.kind === item.kind &&
        (att.path === normalizePath(item.path, item.kind) ||
          att.path.endsWith(`/${normalizePath(item.path, item.kind)}`)),
    ) || Boolean(findAttached(item))

  const entries = useMemo(() => {
    const q = query.trim().toLowerCase()
    const items = listing?.entries ?? []
    return items
      .filter((entry) => {
        if (kindFilter !== "all" && entry.kind !== kindFilter) return false
        if (!q) return true
        return (
          entry.name.toLowerCase().includes(q) ||
          entry.path.toLowerCase().includes(q)
        )
      })
      .slice(0, MAX_VISIBLE_ENTRIES)
  }, [listing, kindFilter, query])

  const typedPath = resolveTypedPath(
    pathInput,
    workspaceRoot,
    listing?.homePath ?? null,
  )
  const showTypedAttach =
    typedPath.length > 0 &&
    typedPath !== (listing?.currentPath ?? "") &&
    !entries.some((entry) => entry.path === typedPath)

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl!">
        <DialogHeader>
          <DialogTitle>Attach files & directories</DialogTitle>
          <DialogDescription>
            Browse the host filesystem, then attach files or directories to this
            prompt.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          {(listing?.shortcuts.length ?? 0) > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              {listing?.shortcuts.map((shortcut) => (
                <Button
                  key={shortcut.path}
                  type="button"
                  size="xs"
                  variant="outline"
                  title={shortcut.path}
                  onClick={() => loadDir(shortcut.path)}
                >
                  <HugeiconsIcon
                    icon={Folder01Icon}
                    strokeWidth={2}
                    className="size-3"
                    aria-hidden="true"
                  />
                  <span>{shortcut.label}</span>
                </Button>
              ))}
            </div>
          )}

          <div className="flex items-center gap-1.5">
            <Button
              type="button"
              size="icon-sm"
              variant="outline"
              disabled={!listing?.parentPath || loading}
              aria-label="Parent directory"
              title="Parent directory"
              onClick={() => listing?.parentPath && loadDir(listing.parentPath)}
            >
              <HugeiconsIcon
                icon={ArrowUpIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            </Button>
            <Button
              type="button"
              size="icon-sm"
              variant="outline"
              disabled={!listing?.homePath || loading}
              aria-label="Home directory"
              title="Home directory"
              onClick={() => listing?.homePath && loadDir(listing.homePath)}
            >
              <HugeiconsIcon
                icon={Home01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            </Button>
            <Input
              aria-label="Directory path"
              value={pathInput}
              onChange={(e) => setPathInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault()
                  loadDir(pathInput.trim() || undefined)
                }
              }}
              placeholder="Absolute, ~/home, or workspace-relative path"
              className="flex-1 font-mono"
            />
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={loading}
              onClick={() => loadDir(pathInput.trim() || undefined)}
            >
              Go
            </Button>
          </div>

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
                placeholder="Filter this directory…"
                className="pl-8.5"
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

          {error && <p className="text-destructive">{error}</p>}

          {showTypedAttach && (
            <div className="border-hairline bg-surface-subtle/70 flex flex-wrap items-center gap-2 rounded-xl border px-3 py-2">
              <span className="text-muted-foreground min-w-0 flex-1 truncate font-mono">
                {typedPath}
              </span>
              {kindFilter !== "dir" && (
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  onClick={() =>
                    onToggleAttachment({ path: typedPath, kind: "file" })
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
                      path: normalizePath(typedPath, "dir"),
                      kind: "dir",
                    })
                  }
                >
                  Attach dir
                </Button>
              )}
            </div>
          )}

          <div className="border-hairline bg-surface-subtle/40 max-h-72 space-y-0.5 overflow-y-auto rounded-2xl border p-1.5">
            {loading && !listing ? (
              <p className="text-muted-foreground p-3 text-center">Loading…</p>
            ) : (
              entries.map((entry) => {
                const item = entryAttachment(entry)
                const selected = isSelected(item)
                return (
                  <div
                    key={`${entry.kind}:${entry.path}`}
                    className={cn(
                      "flex w-full items-center gap-2.5 rounded-xl px-2.5 py-1.5 transition-colors",
                      selected
                        ? "bg-surface-active text-foreground"
                        : "text-muted-foreground hover:bg-surface-hover hover:text-foreground",
                    )}
                  >
                    <button
                      type="button"
                      onClick={() => onToggleAttachment(item)}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                    >
                      <HugeiconsIcon
                        icon={entry.kind === "dir" ? Folder01Icon : File01Icon}
                        strokeWidth={2}
                        className={cn(
                          "size-3.5 shrink-0",
                          entry.kind === "dir" ? "text-primary" : "text-faint",
                        )}
                        aria-hidden="true"
                      />
                      <span className="min-w-0 flex-1 truncate font-mono">
                        {entry.kind === "dir" ? `${entry.name}/` : entry.name}
                      </span>
                      <span className="text-faint text-3xs shrink-0 uppercase">
                        {entry.kind}
                      </span>
                    </button>
                    {entry.kind === "dir" && (
                      <button
                        type="button"
                        aria-label={`Open ${entry.path}`}
                        title={`Open ${entry.path}`}
                        onClick={() => loadDir(entry.path)}
                        className="hover:bg-surface-hover text-faint hover:text-foreground shrink-0 rounded-full p-0.5 transition-colors"
                      >
                        <HugeiconsIcon
                          icon={ArrowUpIcon}
                          strokeWidth={2}
                          className="size-3 rotate-90"
                          aria-hidden="true"
                        />
                      </button>
                    )}
                    {selected && (
                      <HugeiconsIcon
                        icon={Tick02Icon}
                        strokeWidth={2}
                        className="text-primary size-3.5 shrink-0"
                        aria-hidden="true"
                      />
                    )}
                  </div>
                )
              })
            )}
            {!loading && entries.length === 0 && (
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
