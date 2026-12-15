import {
  Add01Icon,
  ArrowUpRightIcon,
  Delete02Icon,
  FolderEditIcon,
  FolderOpenIcon,
  GitBranchIcon,
  MoreHorizontalIcon,
  Search01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useMemo, useState } from "react"

import type { SessionSummaryDto, StoredSessionDto } from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { Pending } from "@/components/pending.tsx"
import { ResizeHandle } from "@/components/resize-handle.tsx"
import {
  RailBody,
  RailFooter,
  RailHeader,
  RailRow,
} from "@/components/shell/rail.tsx"
import { StatusBadge, type StatusTone } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { Input } from "@/components/ui/input.tsx"
import { useResizablePanel } from "@/lib/use-resizable-panel.ts"
import { cn } from "@/lib/utils.ts"

export interface SessionsRailProps {
  open: boolean
  activeSessionId: string | null
  history: ReadonlyArray<StoredSessionDto>
  liveSessions?: ReadonlyArray<SessionSummaryDto>
  pendingSubmit?: Readonly<Record<string, string | null>>
  workspaceRoot: string
  onNewSession: () => void | Promise<void>
  onOpenStoredSession: (sessionId: string) => void | Promise<void>
  onDeleteSession: (sessionId: string) => void | Promise<void>
  onForkSession: (sessionId: string) => void | Promise<void>
  onSwitchWorkspace: (sessionId: string, path: string) => void | Promise<void>
  onRevealWorkspace: () => void | Promise<void>
  onCloseRail: () => void
}

const AGE_TICK_MS = 30_000

function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!active) return
    const timer = window.setInterval(() => setNow(Date.now()), AGE_TICK_MS)
    return () => window.clearInterval(timer)
  }, [active])
  return now
}

function formatAge(ms: number, now: number): string {
  if (!ms) return ""
  const diffSec = Math.max(0, Math.floor((now - ms) / 1000))
  if (diffSec < 60) return `${diffSec}s`
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m`
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h`
  return `${Math.floor(diffSec / 86400)}d`
}

function activityOf(
  session: SessionSummaryDto | undefined,
  submitting: boolean,
): { label: string; tone: StatusTone; live: boolean } | null {
  if (session?.status === "waitingApproval")
    return { label: "Needs approval", tone: "warning", live: true }
  if (session?.status === "waitingQuestion")
    return { label: "Needs an answer", tone: "warning", live: true }
  if (session?.status === "running")
    return { label: "Running", tone: "info", live: true }
  if (session?.userShellRunning)
    return { label: "Shell running", tone: "info", live: true }
  if (submitting)
    return { label: "Sending prompt…", tone: "secondary", live: true }
  return null
}

function errorMessage(err: unknown, fallback: string): string {
  if (err instanceof Error && err.message) return err.message
  return fallback
}

export function SessionsRail({
  open,
  activeSessionId,
  history,
  liveSessions,
  pendingSubmit,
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
  const [deleteTarget, setDeleteTarget] = useState<{
    id: string
    label: string
  } | null>(null)
  const [actions, setActions] = useState<Record<string, string>>({})
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [creating, setCreating] = useState(false)
  const [footerBusy, setFooterBusy] = useState<string | null>(null)
  const [footerError, setFooterError] = useState<string | null>(null)

  const rows = useMemo(() => {
    const saved = new Map(
      history
        .filter((session) => !session.isChild)
        .map((session) => [session.id, session]),
    )
    const live = new Map(
      liveSessions
        ?.filter((session) => !session.transient)
        .map((session) => [session.id, session]),
    )
    return [...new Set([...live.keys(), ...saved.keys()])]
      .map((id) => {
        const stored = saved.get(id)
        const session = live.get(id)
        return {
          id,
          title: session?.title?.trim() || stored?.title?.trim() || "",
          model: session?.model || stored?.model,
          updatedAtMs: Math.max(
            session?.turnStartedAtMs ?? 0,
            stored?.updatedAtMs ?? 0,
          ),
          heldBy: session ? null : stored?.heldBy,
          activity: activityOf(session, Boolean(pendingSubmit?.[id])),
          newToHistory: !stored,
        }
      })
      .sort(
        (a, b) =>
          Number(b.newToHistory) - Number(a.newToHistory) ||
          b.updatedAtMs - a.updatedAtMs,
      )
  }, [history, liveSessions, pendingSubmit])

  const now = useNow(open && rows.length > 0)

  const query = filter.trim().toLowerCase()
  const visibleRows = rows
    .filter((row) =>
      [row.title, row.id, row.model].some((value) =>
        value?.toLowerCase().includes(query),
      ),
    )
    .filter(
      (row, index) =>
        index < 60 || row.activity || actions[`session:${row.id}`],
    )

  async function runRowAction(
    key: string,
    label: string,
    action: () => void | Promise<void>,
  ) {
    const result = action()
    if (!result) return
    setActions((current) => ({ ...current, [key]: label }))
    setErrors((current) => {
      if (!(key in current)) return current
      const next = { ...current }
      delete next[key]
      return next
    })
    try {
      await result
    } catch (err) {
      setErrors((current) => ({
        ...current,
        [key]: errorMessage(err, "Action failed"),
      }))
    } finally {
      setActions((current) => {
        const next = { ...current }
        delete next[key]
        return next
      })
    }
  }

  async function runFooterAction(
    key: string,
    label: string,
    action: () => void | Promise<void>,
  ) {
    const result = action()
    if (!result) return
    setFooterBusy(label)
    setFooterError(null)
    try {
      await result
    } catch (err) {
      setFooterError(errorMessage(err, "Action failed"))
    } finally {
      setFooterBusy(null)
    }
  }

  const { size: railWidth, handleProps: railHandleProps } = useResizablePanel({
    storageKey: "agent-sessions-rail",
    defaultSize: 256,
    minSize: 200,
    maxSize: 440,
    edge: "right",
    label: "Resize sessions sidebar",
  })

  if (!open) return null

  return (
    <>
      <div
        aria-hidden="true"
        onClick={onCloseRail}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm lg:hidden"
      />
      <aside
        aria-label="Sessions sidebar"
        style={{ ["--rail-w" as string]: `${railWidth}px` }}
        className="border-sidebar-border bg-sidebar text-sidebar-foreground fixed inset-y-0 left-0 z-40 flex w-[min(88vw,var(--rail-w))] shrink-0 flex-col border-r shadow-xl lg:static lg:z-auto lg:w-[var(--rail-w)] lg:shadow-none"
      >
        <RailHeader
          label="History"
          count={rows.length > 0 ? rows.length : undefined}
          actions={
            <>
              <Pending
                status={creating ? "pending" : "idle"}
                label={creating ? "Creating session…" : undefined}
              />
              <IconButton
                label="New session"
                shortcut="/new"
                disabled={creating}
                onClick={() => {
                  setCreating(true)
                  void runFooterAction(
                    "create",
                    "Creating session…",
                    onNewSession,
                  ).finally(() => setCreating(false))
                }}
                icon={
                  <HugeiconsIcon
                    icon={Add01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                }
              />
            </>
          }
        />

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
              className="border-hairline bg-background/60 h-8 pl-8.5 text-xs"
            />
          </div>
        </div>

        <RailBody>
          {visibleRows.length === 0 ? (
            <EmptyState
              variant="inline"
              title={
                rows.length === 0
                  ? "No saved sessions yet."
                  : "No sessions match this filter."
              }
            />
          ) : (
            <div className="space-y-0.5">
              {visibleRows.map((item) => {
                const label = item.title || item.id.slice(0, 8)
                const active = item.id === activeSessionId
                const held = item.heldBy ?? null
                const heldElsewhere = held !== null && !active
                const actionKey = `session:${item.id}`
                const rowAction = actions[actionKey]
                const rowError = errors[actionKey]
                const disabled = heldElsewhere || Boolean(rowAction)
                const heldLabel = held
                  ? `Session ${held}. Close it there first.`
                  : undefined
                return (
                  <RailRow
                    key={item.id}
                    active={active}
                    disabled={disabled}
                    className="flex-col items-stretch"
                  >
                    <div title={heldLabel} className="flex items-center">
                      <button
                        type="button"
                        disabled={disabled}
                        aria-disabled={disabled || undefined}
                        onClick={() =>
                          void runRowAction(actionKey, "Opening…", () =>
                            onOpenStoredSession(item.id),
                          )
                        }
                        className={cn(
                          "focus-visible:ring-ring/40 flex min-w-0 flex-1 flex-col gap-0.5 rounded-xl px-2.5 py-2 text-left outline-none focus-visible:ring-2",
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
                          {rowAction ? (
                            <Pending status="pending" label={rowAction} />
                          ) : item.activity ? (
                            <StatusBadge
                              tone={item.activity.tone}
                              className="text-3xs gap-1 px-1.5 py-0"
                            >
                              {item.activity.live && (
                                <span
                                  className={cn(
                                    "size-1 shrink-0 rounded-full",
                                    item.activity.tone === "warning"
                                      ? "bg-warning"
                                      : item.activity.tone === "info"
                                        ? "bg-info animate-pulse"
                                        : "bg-faint",
                                  )}
                                  aria-hidden="true"
                                />
                              )}
                              {item.activity.label}
                            </StatusBadge>
                          ) : (
                            <span>
                              {heldElsewhere
                                ? "held by another process"
                                : formatAge(item.updatedAtMs, now)}
                            </span>
                          )}
                          {!heldElsewhere && item.model && (
                            <span className="ml-auto truncate">
                              {item.model}
                            </span>
                          )}
                        </span>
                      </button>

                      <DropdownMenu>
                        <DropdownMenuTrigger
                          render={
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon-xs"
                              aria-label={`Actions for ${label}`}
                              disabled={Boolean(rowAction)}
                              className="text-faint hover:text-foreground mr-1 shrink-0 rounded-full"
                            >
                              <HugeiconsIcon
                                icon={MoreHorizontalIcon}
                                strokeWidth={2}
                                className="size-3.5"
                                aria-hidden="true"
                              />
                            </Button>
                          }
                        />
                        <DropdownMenuContent align="end" className="w-44">
                          <DropdownMenuItem
                            className="text-xs"
                            onClick={() =>
                              void runRowAction(actionKey, "Forking…", () =>
                                onForkSession(item.id),
                              )
                            }
                          >
                            <HugeiconsIcon
                              icon={GitBranchIcon}
                              strokeWidth={2}
                              className="size-3.5"
                              aria-hidden="true"
                            />
                            <span>Fork session</span>
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            className="text-xs"
                            onClick={() =>
                              setDeleteTarget({ id: item.id, label })
                            }
                          >
                            <HugeiconsIcon
                              icon={Delete02Icon}
                              strokeWidth={2}
                              className="text-destructive size-3.5"
                              aria-hidden="true"
                            />
                            <span className="text-destructive">
                              Delete session
                            </span>
                          </DropdownMenuItem>
                        </DropdownMenuContent>
                      </DropdownMenu>
                    </div>
                    {rowError && (
                      <span
                        role="alert"
                        className="text-destructive text-2xs px-2.5 pb-2 pl-6"
                      >
                        {rowError}
                      </span>
                    )}
                  </RailRow>
                )
              })}
            </div>
          )}
        </RailBody>

        <RailFooter>
          {footerError && (
            <p role="alert" className="text-destructive text-2xs mb-1.5 px-1">
              {footerError}
            </p>
          )}
          {showCwdInput && activeSessionId ? (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                if (cwdDraft.trim()) {
                  void runFooterAction("switch", "Switching workspace…", () =>
                    onSwitchWorkspace(activeSessionId, cwdDraft.trim()),
                  )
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
                onClick={() =>
                  void runFooterAction(
                    "reveal",
                    "Opening folder…",
                    onRevealWorkspace,
                  )
                }
                disabled={Boolean(footerBusy)}
                title={`Reveal ${workspaceRoot} in the file manager`}
                className="hover:bg-surface-hover focus-visible:ring-ring/40 group flex min-w-0 flex-1 items-center gap-1.5 rounded-xl px-2 py-1.5 text-left transition-colors outline-none focus-visible:ring-2"
              >
                <HugeiconsIcon
                  icon={FolderOpenIcon}
                  strokeWidth={2}
                  className="text-faint size-3.5 shrink-0"
                  aria-hidden="true"
                />
                <span className="text-muted-foreground text-2xs truncate font-mono">
                  {footerBusy ?? (workspaceRoot || "No workspace")}
                </span>
                <HugeiconsIcon
                  icon={ArrowUpRightIcon}
                  strokeWidth={2}
                  className="text-faint size-3 shrink-0 opacity-0 transition-opacity group-hover:opacity-100"
                  aria-hidden="true"
                />
              </button>
              <IconButton
                label="Switch workspace folder"
                disabled={!activeSessionId}
                onClick={() => {
                  setCwdDraft(workspaceRoot)
                  setShowCwdInput(true)
                }}
                icon={
                  <HugeiconsIcon
                    icon={FolderEditIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                }
              />
            </div>
          )}
        </RailFooter>

        <ConfirmDialog
          open={deleteTarget !== null}
          title="Delete session?"
          description={
            deleteTarget
              ? `Permanently delete "${deleteTarget.label}" from session storage. This cannot be undone.`
              : ""
          }
          confirmLabel="Delete"
          destructive
          onCancel={() => setDeleteTarget(null)}
          onConfirm={() => {
            if (deleteTarget) {
              const { id, label } = deleteTarget
              void runRowAction(`session:${id}`, "Deleting…", () =>
                onDeleteSession(id),
              )
              setDeleteTarget(null)
              void label
            }
          }}
        />
      </aside>
      <ResizeHandle
        orientation="vertical"
        handleProps={railHandleProps}
        className="hidden lg:flex"
      />
    </>
  )
}
