import {
  Add01Icon,
  ArrowUpRightIcon,
  Delete02Icon,
  FolderEditIcon,
  FolderOpenIcon,
  GitBranchIcon,
  Search01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useMemo, useState } from "react"

import type { StoredSessionDto } from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { cn } from "@/lib/utils.ts"

export interface SessionsRailProps {
  open: boolean
  activeSessionId: string | null
  history: ReadonlyArray<StoredSessionDto>
  workspaceRoot: string
  onNewSession: () => void
  onOpenStoredSession: (sessionId: string) => void
  onDeleteSession: (sessionId: string) => void
  onForkSession: (sessionId: string) => void
  onSwitchWorkspace: (sessionId: string, path: string) => void
  onRevealWorkspace: () => void
  onCloseRail: () => void
}

function formatAge(ms: number): string {
  if (!ms) return ""
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000))
  if (diffSec < 60) return `${diffSec}s`
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m`
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h`
  return `${Math.floor(diffSec / 86400)}d`
}

export function SessionsRail({
  open,
  activeSessionId,
  history,
  workspaceRoot,
  onNewSession,
  onOpenStoredSession,
  onDeleteSession,
  onForkSession,
  onSwitchWorkspace,
  onRevealWorkspace,
  onCloseRail,
}: SessionsRailProps) {
  const [filter, setFilter] = useState("")
  const [cwdDraft, setCwdDraft] = useState("")
  const [showCwdInput, setShowCwdInput] = useState(false)
  const [deleteTarget, setDeleteTarget] = useState<StoredSessionDto | null>(
    null,
  )

  const filteredHistory = useMemo(() => {
    const q = filter.trim().toLowerCase()
    const sorted = [...history].sort((a, b) => b.updatedAtMs - a.updatedAtMs)
    if (!q) return sorted
    return sorted.filter(
      (s) =>
        (s.title ?? "").toLowerCase().includes(q) ||
        s.id.toLowerCase().includes(q) ||
        (s.model ?? "").toLowerCase().includes(q),
    )
  }, [history, filter])

  if (!open) return null

  return (
    <>
      <button
        type="button"
        aria-label="Close sessions sidebar"
        onClick={onCloseRail}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm lg:hidden"
      />
      <aside
        aria-label="Sessions sidebar"
        className="border-border bg-sidebar text-sidebar-foreground fixed inset-y-0 left-0 z-40 flex w-[min(88vw,var(--rail-w))] shrink-0 flex-col border-r shadow-xl lg:static lg:z-auto lg:w-[var(--rail-w)] lg:shadow-none"
      >
        <div className="flex items-center justify-between gap-2 px-3.5 py-3">
          <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
            History
          </span>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            title="New session (/new)"
            aria-label="New session"
            onClick={onNewSession}
          >
            <HugeiconsIcon
              icon={Add01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </Button>
        </div>

        <div className="px-3 pb-2.5">
          <div className="relative">
            <HugeiconsIcon
              icon={Search01Icon}
              strokeWidth={2}
              className="text-faint pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2"
              aria-hidden="true"
            />
            <Input
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder="Filter sessions…"
              aria-label="Filter sessions"
              className="h-8 pl-8.5 text-xs"
            />
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
          {filteredHistory.length === 0 ? (
            <p className="text-faint text-2xs px-2.5 py-4 text-center">
              {history.length === 0
                ? "No saved sessions yet."
                : "No sessions match this filter."}
            </p>
          ) : (
            <div className="space-y-0.5">
              {filteredHistory.slice(0, 60).map((item) => {
                const label =
                  item.title && item.title.trim().length > 0
                    ? item.title
                    : item.id.slice(0, 8)
                const active = item.id === activeSessionId
                const held = item.heldBy ?? null
                const disabled = held !== null && !active
                const heldLabel = held
                  ? `Session ${held}. Close it there first.`
                  : undefined
                return (
                  <div
                    key={item.id}
                    title={heldLabel}
                    className={cn(
                      "group relative flex items-center rounded-xl text-xs transition-colors",
                      active
                        ? "bg-surface-active text-foreground"
                        : "text-muted-foreground group-focus-within:bg-surface-row-hover",
                      !active &&
                        (disabled
                          ? "cursor-not-allowed"
                          : "hover:bg-surface-row-hover hover:text-foreground"),
                    )}
                  >
                    <button
                      type="button"
                      disabled={disabled}
                      aria-disabled={disabled || undefined}
                      onClick={() => onOpenStoredSession(item.id)}
                      className={cn(
                        "flex min-w-0 flex-1 flex-col gap-0.5 px-2.5 py-2 text-left",
                        disabled && "opacity-45",
                      )}
                    >
                      <span className="flex items-center gap-2">
                        <span
                          className={cn(
                            "size-1.5 shrink-0 rounded-full",
                            active
                              ? "bg-primary"
                              : disabled
                                ? "ring-faint bg-transparent ring-1"
                                : "bg-faint/40",
                          )}
                          aria-hidden="true"
                        />
                        <span className="truncate font-medium">{label}</span>
                      </span>
                      <span className="text-faint text-2xs flex items-center gap-1.5 pl-3.5 tabular-nums">
                        <span>
                          {disabled
                            ? "held by another process"
                            : formatAge(item.updatedAtMs)}
                        </span>
                        {!disabled && item.model && (
                          <span className="truncate font-mono">
                            {item.model}
                          </span>
                        )}
                      </span>
                    </button>
                    <div className="pointer-events-none absolute inset-y-0 right-0 flex items-center gap-0.5 rounded-r-xl bg-inherit pr-1.5 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 [@media(hover:none)]:opacity-100">
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        title="Fork session"
                        aria-label={`Fork ${label}`}
                        className="bg-surface-button hover:bg-surface-button-hover group-focus-within:pointer-events-auto group-hover:pointer-events-auto [@media(hover:none)]:pointer-events-auto"
                        onClick={() => onForkSession(item.id)}
                      >
                        <HugeiconsIcon
                          icon={GitBranchIcon}
                          strokeWidth={2}
                          className="text-muted-foreground hover:text-foreground size-3 transition-colors"
                          aria-hidden="true"
                        />
                      </Button>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        title="Delete session"
                        aria-label={`Delete session ${label}`}
                        className="bg-surface-button hover:bg-destructive/15 group-focus-within:pointer-events-auto group-hover:pointer-events-auto [@media(hover:none)]:pointer-events-auto"
                        onClick={() => setDeleteTarget(item)}
                      >
                        <HugeiconsIcon
                          icon={Delete02Icon}
                          strokeWidth={2}
                          className="text-muted-foreground hover:text-destructive size-3 transition-colors"
                          aria-hidden="true"
                        />
                      </Button>
                    </div>
                  </div>
                )
              })}
            </div>
          )}
        </div>

        <div className="border-border border-t p-2.5">
          {showCwdInput && activeSessionId ? (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                if (cwdDraft.trim()) {
                  onSwitchWorkspace(activeSessionId, cwdDraft.trim())
                  setShowCwdInput(false)
                }
              }}
              className="space-y-1.5"
            >
              <Input
                value={cwdDraft}
                onChange={(e) => setCwdDraft(e.target.value)}
                placeholder="/path/to/workspace"
                aria-label="Workspace path"
                className="h-8 font-mono text-xs"
              />
              <div className="flex justify-end gap-1">
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={() => setShowCwdInput(false)}
                >
                  Cancel
                </Button>
                <Button type="submit" size="xs">
                  Switch
                </Button>
              </div>
            </form>
          ) : (
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={onRevealWorkspace}
                title={`Reveal ${workspaceRoot} in the file manager`}
                className="hover:bg-surface-hover group flex min-w-0 flex-1 items-center gap-1.5 rounded-xl px-2 py-1.5 text-left transition-colors"
              >
                <HugeiconsIcon
                  icon={FolderOpenIcon}
                  strokeWidth={2}
                  className="text-faint size-3.5 shrink-0"
                  aria-hidden="true"
                />
                <span className="text-muted-foreground text-2xs truncate font-mono">
                  {workspaceRoot || "No workspace"}
                </span>
                <HugeiconsIcon
                  icon={ArrowUpRightIcon}
                  strokeWidth={2}
                  className="text-faint size-3 shrink-0 opacity-0 transition-opacity group-hover:opacity-100"
                  aria-hidden="true"
                />
              </button>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                title="Switch workspace folder"
                aria-label="Switch workspace folder"
                disabled={!activeSessionId}
                onClick={() => {
                  setCwdDraft(workspaceRoot)
                  setShowCwdInput(true)
                }}
              >
                <HugeiconsIcon
                  icon={FolderEditIcon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
              </Button>
            </div>
          )}
        </div>

        <ConfirmDialog
          open={deleteTarget !== null}
          title="Delete session?"
          description={
            deleteTarget
              ? `Permanently delete "${deleteTarget.title || deleteTarget.id}" from session storage.`
              : ""
          }
          confirmLabel="Delete"
          destructive
          onCancel={() => setDeleteTarget(null)}
          onConfirm={() => {
            if (deleteTarget) {
              onDeleteSession(deleteTarget.id)
              setDeleteTarget(null)
            }
          }}
        />
      </aside>
    </>
  )
}
