import {
  Add01Icon,
  ArrowDown01Icon,
  Cancel01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useRef, useState } from "react"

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

  return (
    <nav
      aria-label="Open sessions"
      className="hidden min-w-0 flex-1 overflow-hidden px-3 py-1 sm:px-5 md:block"
    >
      <div
        ref={navRef}
        className="flex min-w-0 items-center gap-1 overflow-hidden"
      >
        {shown.map((id) => {
          const summary = sessionById.get(id)
          if (!summary) return null
          const tab = sessionTabs[id]
          const active = id === activeSessionId
          const title = tabTitle(summary, id)
          const index = known.indexOf(id)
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
                "group relative flex h-7 basis-0 items-center gap-1 rounded-full border pr-1 pl-2.5 transition-all",
                active
                  ? "border-border bg-surface-active text-foreground shadow-2xs"
                  : "text-muted-foreground hover:bg-surface-hover hover:text-foreground border-transparent",
              )}
            >
              <button
                type="button"
                onClick={() => onSelectSession(id)}
                className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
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
              </button>
              {summary.transient && (
                <span className="bg-surface-high text-faint text-3xs mr-0.5 shrink-0 rounded-full px-1.5 py-0.25">
                  btw
                </span>
              )}
              <button
                type="button"
                aria-label={`Close ${title}`}
                onClick={() => onCloseTab(id)}
                className="text-faint hover:bg-surface-high hover:text-foreground shrink-0 rounded-full p-0.5 opacity-100 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 [@media(hover:hover)]:opacity-0"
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
