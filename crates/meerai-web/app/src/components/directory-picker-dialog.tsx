import {
  ArrowUpIcon,
  Folder01Icon,
  Home01Icon,
  Search01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useMemo, useState } from "react"

import type { FsListResponse } from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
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

export interface DirectoryPickerDialogProps {
  open: boolean
  title: string
  description: string
  confirmLabel: string
  initialPath?: string
  onSelect: (path: string) => void | Promise<void>
  onClose: () => void
}

const MAX_VISIBLE_ENTRIES = 200

function resolveTypedPath(
  raw: string,
  basePath: string,
  homePath: string | null,
): string {
  const expanded = expandHomePath(raw, homePath)
  if (!expanded) return ""
  return joinPath(basePath, expanded)
}

export function DirectoryPickerDialog({
  open,
  title,
  description,
  confirmLabel,
  initialPath,
  onSelect,
  onClose,
}: DirectoryPickerDialogProps) {
  const [listing, setListing] = useState<FsListResponse | null>(null)
  const [pathInput, setPathInput] = useState("")
  const [query, setQuery] = useState("")
  const [loading, setLoading] = useState(false)
  const [busy, setBusy] = useState(false)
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
    loadDir(initialPath || undefined)
  }, [open, initialPath])

  const entries = useMemo(() => {
    const q = query.trim().toLowerCase()
    return (listing?.entries ?? [])
      .filter((entry) => entry.kind === "dir")
      .filter((entry) => {
        if (!q) return true
        return (
          entry.name.toLowerCase().includes(q) ||
          entry.path.toLowerCase().includes(q)
        )
      })
      .slice(0, MAX_VISIBLE_ENTRIES)
  }, [listing, query])

  const currentPath = listing?.currentPath ?? ""
  const typedPath = resolveTypedPath(
    pathInput,
    currentPath,
    listing?.homePath ?? null,
  )
  const selectedPath = currentPath || typedPath

  const confirm = () => {
    if (!selectedPath || busy) return
    setBusy(true)
    setError(null)
    void Promise.resolve(onSelect(selectedPath))
      .then(() => onClose())
      .catch((err) =>
        setError(
          err instanceof Error ? err.message : "Failed to select directory",
        ),
      )
      .finally(() => setBusy(false))
  }

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl!">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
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
              placeholder="Absolute, ~/home, or relative path"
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

          <div className="relative">
            <HugeiconsIcon
              icon={Search01Icon}
              strokeWidth={2}
              className="text-faint pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2"
              aria-hidden="true"
            />
            <Input
              aria-label="Filter directories"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter this directory…"
              className="pl-8.5"
            />
          </div>

          {error && <p className="text-destructive">{error}</p>}

          <div className="border-hairline bg-surface-subtle/40 max-h-72 space-y-0.5 overflow-y-auto rounded-2xl border p-1.5">
            {loading && !listing ? (
              <p className="text-muted-foreground p-3 text-center">Loading…</p>
            ) : (
              entries.map((entry) => (
                <button
                  key={entry.path}
                  type="button"
                  onClick={() => loadDir(entry.path)}
                  className={cn(
                    "text-muted-foreground hover:bg-surface-hover hover:text-foreground flex w-full items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left transition-colors",
                  )}
                >
                  <HugeiconsIcon
                    icon={Folder01Icon}
                    strokeWidth={2}
                    className="text-primary size-3.5 shrink-0"
                    aria-hidden="true"
                  />
                  <span className="min-w-0 flex-1 truncate font-mono">
                    {entry.name}/
                  </span>
                </button>
              ))
            )}
            {!loading && entries.length === 0 && (
              <EmptyPanel title="No matching directories." className="py-6" />
            )}
          </div>
        </div>

        <DialogFooter className="flex-row items-center justify-between sm:justify-between">
          <span
            className="text-muted-foreground min-w-0 flex-1 truncate font-mono text-xs"
            title={selectedPath}
          >
            {selectedPath || "No directory selected"}
          </span>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={onClose}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={!selectedPath || busy}
              onClick={confirm}
            >
              {confirmLabel}
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
