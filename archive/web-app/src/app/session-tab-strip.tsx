import {
  Add01Icon,
  ArrowDown01Icon,
  Cancel01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type KeyboardEvent, useEffect, useRef, useState } from "react"

import type { SessionSummaryDto } from "@/protocol/generated"
import type { SessionTabState } from "@/state/transcript-reducer.ts"

import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip.tsx"
import { cn } from "@/lib/utils.ts"

import { planTabs, TAB_MIN_WIDTH, visibleTabWindow } from "./tab-overflow.ts"

export interface SessionTabStripProps {
  sessions: ReadonlyArray<SessionSummaryDto>
  visibleTabIds: ReadonlyArray<string>
  activeSessionId: string | null
  sessionTabs: Readonly<Record<string, SessionTabState>>
  onSelectSession: (sessionId: string) => void
  onCloseTab: (sessionId: string) => void
  onNewSession: () => void
}

function tabTitle(summary: SessionSummaryDto, id: string): string {
  return summary.title && summary.title.trim().length > 0
    ? summary.title
    : id.slice(0, 8)
}

function tabDot(
  summary: SessionSummaryDto,
  tab: SessionTabState | undefined,
): string {
  if (
    summary.status === "waitingApproval" ||
    summary.status === "waitingQuestion" ||
    (tab?.pendingApprovals.length ?? 0) > 0 ||
    (tab?.pendingQuestions.length ?? 0) > 0
  ) {
    return "bg-warning"
  }
  if (summary.status === "running") return "bg-info animate-pulse"
  if (tab?.unread) return "bg-primary"
  return "bg-faint/40"
}

function tabStatusLabel(
  summary: SessionSummaryDto,
  tab: SessionTabState | undefined,
): string | null {
  if (
    summary.status === "waitingApproval" ||
    (tab?.pendingApprovals.length ?? 0) > 0
  ) {
    return "needs approval"
  }
  if (
    summary.status === "waitingQuestion" ||
    (tab?.pendingQuestions.length ?? 0) > 0
  ) {
    return "needs an answer"
  }
  if (summary.status === "running") return "running"
  if (tab?.unread) return "unread"
  return null
}

export function SessionTabStrip({
  sessions,
  visibleTabIds,
  activeSessionId,
  sessionTabs,
  onSelectSession,
  onCloseTab,
  onNewSession,
}: SessionTabStripProps) {
  const [available, setAvailable] = useState(0)
  const navRef = useRef<HTMLDivElement | null>(null)
  const tabRefs = useRef(new Map<string, HTMLButtonElement>())
  const sessionById = new Map(sessions.map((s) => [s.id, s]))
  const known = visibleTabIds.filter((id) => sessionById.has(id))
  const plan = planTabs(available, known.length)
  const { shown, hidden } = visibleTabWindow(
    known,
    activeSessionId,
    plan.visibleCount,
  )
  const activeIndex = activeSessionId ? known.indexOf(activeSessionId) : -1

  useEffect(() => {
    const node = navRef.current
    if (!node) return
    setAvailable(node.clientWidth)
    const observer = new ResizeObserver(() => setAvailable(node.clientWidth))
    observer.observe(node)
    return () => observer.disconnect()
  }, [])

  const focusTab = (id: string) => {
    onSelectSession(id)
    tabRefs.current.get(id)?.focus()
  }

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (known.length === 0) return
    const current = activeSessionId ? known.indexOf(activeSessionId) : -1
    const base = current === -1 ? 0 : current
    switch (e.key) {
      case "ArrowRight":
        e.preventDefault()
        focusTab(known[(base + 1) % known.length]!)
        break
      case "ArrowLeft":
        e.preventDefault()
        focusTab(known[(base - 1 + known.length) % known.length]!)
        break
      case "Home":
        e.preventDefault()
        focusTab(known[0]!)
        break
      case "End":
        e.preventDefault()
        focusTab(known[known.length - 1]!)
        break
      case "Delete":
        if (activeSessionId) {
          e.preventDefault()
          onCloseTab(activeSessionId)
        }
        break
    }
  }

  return (
    <nav
      aria-label="Open sessions"
      className="hidden min-w-0 flex-1 overflow-hidden px-3 py-1 sm:px-5 md:block"
    >
      <div
        role="tablist"
        aria-label="Open sessions"
        onKeyDown={handleKeyDown}
        className="border-border bg-muted/50 flex min-w-0 items-center gap-0.5 overflow-hidden rounded-md border p-0.5"
      >
        <div ref={navRef} className="flex min-w-0 flex-1 items-center gap-0.5">
          {shown.map((id) => {
            const summary = sessionById.get(id)
            if (!summary) return null
            const tab = sessionTabs[id]
            const active = id === activeSessionId
            const title = tabTitle(summary, id)
            const index = known.indexOf(id)
            const status = tabStatusLabel(summary, tab)
            return (
              <div
                key={id}
                onAuxClick={(e) => {
                  if (e.button === 1) {
                    e.preventDefault()
                    onCloseTab(id)
                  }
                }}
                style={{
                  flex: "1 1 0%",
                  minWidth: TAB_MIN_WIDTH,
                  maxWidth: "20rem",
                }}
                className={cn(
                  "group relative flex h-6 basis-0 items-center gap-1 rounded-full pr-1 pl-2.5 transition-all",
                  active
                    ? "border-accent-line bg-surface-active text-foreground border shadow-2xs"
                    : "text-muted-foreground hover:bg-surface-hover hover:text-foreground border border-transparent",
                )}
              >
                <button
                  ref={(node) => {
                    if (node) tabRefs.current.set(id, node)
                    else tabRefs.current.delete(id)
                  }}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  tabIndex={active ? 0 : -1}
                  onClick={() => onSelectSession(id)}
                  className="focus-visible:ring-ring/40 flex min-w-0 flex-1 items-center gap-1.5 rounded-full text-left outline-none focus-visible:ring-2"
                  title={`${title} (Alt+${index + 1})`}
                >
                  <span
                    className={cn(
                      "size-1.5 shrink-0 rounded-full",
                      tabDot(summary, tab),
                    )}
                    aria-hidden="true"
                  />
                  <span className="truncate font-medium">{title}</span>
                  {status && <span className="sr-only">, {status}</span>}
                </button>
                {summary.transient && (
                  <span className="bg-surface-high text-faint text-3xs mr-0.5 shrink-0 rounded-full px-1.5 py-0.25">
                    btw
                  </span>
                )}
                <button
                  type="button"
                  aria-label={`Close ${title}`}
                  tabIndex={active ? 0 : -1}
                  onClick={() => onCloseTab(id)}
                  className="text-faint hover:bg-surface-high hover:text-foreground focus-visible:ring-ring/40 shrink-0 rounded-full p-0.5 opacity-100 transition-opacity outline-none group-focus-within:opacity-100 group-hover:opacity-100 focus-visible:ring-2 [@media(hover:hover)]:opacity-0"
                >
                  <HugeiconsIcon
                    icon={Cancel01Icon}
                    strokeWidth={2}
                    className="size-3"
                    aria-hidden="true"
                  />
                </button>
              </div>
            )
          })}
        </div>

        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                aria-label="New session"
                className="shrink-0 rounded-full"
                onClick={onNewSession}
              >
                <HugeiconsIcon
                  icon={Add01Icon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
              </Button>
            }
          />
          <TooltipContent>New session (/new)</TooltipContent>
        </Tooltip>

        {hidden.length > 0 && (
          <DropdownMenu>
            <Tooltip>
              <TooltipTrigger
                render={
                  <DropdownMenuTrigger
                    render={
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        aria-label={`Show ${hidden.length} hidden sessions`}
                        className="shrink-0 rounded-full"
                      >
                        <HugeiconsIcon
                          icon={ArrowDown01Icon}
                          strokeWidth={2}
                          className="size-3.5"
                          aria-hidden="true"
                        />
                      </Button>
                    }
                  />
                }
              />
              <TooltipContent>{hidden.length} hidden</TooltipContent>
            </Tooltip>
            <DropdownMenuContent align="start" className="w-64">
              {hidden.map((id) => {
                const summary = sessionById.get(id)
                if (!summary) return null
                const title = tabTitle(summary, id)
                const index = known.indexOf(id)
                return (
                  <DropdownMenuItem
                    key={id}
                    onClick={() => onSelectSession(id)}
                    className="text-xs"
                    title={`${title} (Alt+${index + 1})`}
                  >
                    <span
                      className={cn(
                        "size-1.5 shrink-0 rounded-full",
                        tabDot(summary, sessionTabs[id]),
                      )}
                      aria-hidden="true"
                    />
                    <span className="min-w-0 flex-1 truncate">{title}</span>
                    <span className="text-faint text-3xs shrink-0 font-mono">
                      Alt+{index + 1}
                    </span>
                  </DropdownMenuItem>
                )
              })}
              <DropdownMenuSeparator />
              <DropdownMenuItem
                onClick={() =>
                  activeIndex >= 0 && onCloseTab(known[activeIndex])
                }
                className="text-xs"
              >
                Close active tab
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        )}
      </div>
    </nav>
  )
}
