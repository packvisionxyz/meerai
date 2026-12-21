import {
  ArrowUpIcon,
  Folder01Icon,
  Home01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type { BrowseDirectoriesResponse } from "@/protocol/generated"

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
import { browseHubDirs } from "@/transport/hub-api.ts"

export interface DirBrowserDialogProps {
  open: boolean
  initialPath?: string
  title?: string
  onSelect: (path: string) => void
  onClose: () => void
}

export function DirBrowserDialog({
  open,
  initialPath,
  title = "Browse Directories",
  onSelect,
  onClose,
}: DirBrowserDialogProps) {
  const [listing, setListing] = useState<BrowseDirectoriesResponse | null>(null)
  const [manualPath, setManualPath] = useState(initialPath ?? "")
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const loadDir = (path?: string) => {
    setLoading(true)
    setError(null)
    void browseHubDirs(path)
      .then((res) => {
        setListing(res)
        setManualPath(res.current_path)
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
    loadDir(initialPath || undefined)
  }, [open, initialPath])

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>
            Choose a directory on the host filesystem.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <div className="flex items-center gap-1.5">
            <Button
              type="button"
              size="icon-sm"
              variant="outline"
              disabled={!listing?.parent_path || loading}
              aria-label="Parent directory"
              onClick={() =>
                listing?.parent_path && loadDir(listing.parent_path)
              }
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
              disabled={!listing?.home_path || loading}
              aria-label="Home directory"
              onClick={() => listing?.home_path && loadDir(listing.home_path)}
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
              value={manualPath}
              onChange={(e) => setManualPath(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault()
                  loadDir(manualPath.trim())
                }
              }}
              className="flex-1 font-mono"
            />
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => loadDir(manualPath.trim())}
            >
              Go
            </Button>
          </div>

          {error && <p className="text-destructive">{error}</p>}

          <div className="border-hairline bg-surface max-h-64 space-y-1 overflow-y-auto rounded-2xl border p-2">
            {loading && !listing ? (
              <p className="text-muted-foreground p-3 text-center">Loading…</p>
            ) : (listing?.entries.length ?? 0) === 0 ? (
              <p className="text-muted-foreground p-3 text-center">
                No subdirectories.
              </p>
            ) : (
              listing?.entries.map((entry) => (
                <button
                  key={entry.path}
                  type="button"
                  onClick={() => loadDir(entry.path)}
                  className="hover:bg-surface-hover flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors"
                >
                  <HugeiconsIcon
                    icon={Folder01Icon}
                    strokeWidth={2}
                    className="text-primary size-3.5 shrink-0"
                    aria-hidden="true"
                  />
                  <span className="truncate font-mono">{entry.name}</span>
                </button>
              ))
            )}
          </div>
        </div>

        <DialogFooter>
          <Button type="button" size="sm" variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={!manualPath.trim()}
            onClick={() => {
              onSelect(listing?.current_path || manualPath.trim())
              onClose()
            }}
          >
            Select directory
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
