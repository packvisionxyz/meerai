import {
  Add01Icon,
  CommandIcon,
  Layers01Icon,
  PanelLeftIcon,
  PanelRightIcon,
  Settings01Icon,
  SunMoonIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type { SessionSummaryDto } from "@/protocol/generated"
import type { SessionTabState } from "@/state/transcript-reducer.ts"

import { IconButton } from "@/components/icon-button.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { Separator } from "@/components/ui/separator.tsx"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip.tsx"
import { BROWSER_THEME_OPTIONS, type BrowserTheme } from "@/lib/theme.ts"
import { cn } from "@/lib/utils.ts"

import type { AppMode } from "./app-mode.ts"

import { SessionTabStrip } from "./session-tab-strip.tsx"

export interface TopBarProps {
  mode: AppMode
  onSwitchMode: (mode: AppMode) => void
  sessions: ReadonlyArray<SessionSummaryDto>
  visibleTabIds: ReadonlyArray<string>
  activeSessionId: string | null
  sessionTabs: Readonly<Record<string, SessionTabState>>
  sessionsRailOpen: boolean
  inspectorOpen: boolean
  hubRailOpen?: boolean
  hubRequestsPanelOpen?: boolean
  hubRequestCount?: number
  browserTheme: BrowserTheme
  workspaceName: string
  onToggleSessionsRail: () => void
  onToggleInspector: () => void
  onToggleHubRail?: () => void
  onToggleHubRequestsPanel?: () => void
  onSelectSession: (sessionId: string) => void
  onCloseTab: (sessionId: string) => void
  onNewSession: () => void
  onOpenCommandPalette: () => void
  onOpenSettings: () => void
  onSelectTheme: (theme: BrowserTheme) => void
}

export function TopBar({
  mode,
  onSwitchMode,
  sessions,
  visibleTabIds,
  activeSessionId,
  sessionTabs,
  sessionsRailOpen,
  inspectorOpen,
  hubRailOpen = false,
  hubRequestsPanelOpen = false,
  hubRequestCount = 0,
  browserTheme,
  workspaceName,
  onToggleSessionsRail,
  onToggleInspector,
  onToggleHubRail,
  onToggleHubRequestsPanel,
  onSelectSession,
  onCloseTab,
  onNewSession,
  onOpenCommandPalette,
  onOpenSettings,
  onSelectTheme,
}: TopBarProps) {
  const sessionById = new Map(sessions.map((s) => [s.id, s]))
  const leftOpen = mode === "hub" ? hubRailOpen : sessionsRailOpen

  return (
    <header className="border-border bg-card/95 flex h-[var(--topbar-h)] shrink-0 items-center gap-2 border-b px-3 text-xs backdrop-blur-sm">
      <div className="flex shrink-0 items-center gap-2">
        <IconButton
          label={
            mode === "hub"
              ? "Toggle workspaces sidebar"
              : "Toggle sessions sidebar"
          }
          shortcut="Ctrl+B"
          pressed={leftOpen}
          onClick={mode === "hub" ? onToggleHubRail : onToggleSessionsRail}
          icon={
            <HugeiconsIcon
              icon={PanelLeftIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          }
        />

        <SegmentedControl
          ariaLabel="Application mode"
          value={mode}
          onChange={onSwitchMode}
          options={[
            { value: "agent", label: "Agent" },
            {
              value: "hub",
              label: "Hub",
              icon: (
                <HugeiconsIcon
                  icon={Layers01Icon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
              ),
            },
          ]}
        />

        {mode === "agent" && workspaceName && (
          <>
            <Separator
              orientation="vertical"
              className="hidden h-3.5 lg:block"
            />
            <span className="text-muted-foreground bg-surface-subtle text-2xs hidden max-w-40 truncate rounded-full px-2 py-0.5 font-mono lg:inline">
              {workspaceName}
            </span>
          </>
        )}
      </div>

      <div className="flex min-w-0 flex-1 items-center justify-center">
        <div className="flex w-full max-w-[var(--thread-max)] min-w-0 items-center">
          {mode === "agent" ? (
            <>
              <SessionTabStrip
                sessions={sessions}
                visibleTabIds={visibleTabIds}
                activeSessionId={activeSessionId}
                sessionTabs={sessionTabs}
                onSelectSession={onSelectSession}
                onCloseTab={onCloseTab}
                onNewSession={onNewSession}
              />
              <div className="flex min-w-0 flex-1 items-center gap-1.5 md:hidden">
                <Button
                  type="button"
                  variant="outline"
                  size="xs"
                  onClick={onToggleSessionsRail}
                  className="min-w-0 flex-1 justify-start gap-1.5"
                >
                  <HugeiconsIcon
                    icon={PanelLeftIcon}
                    strokeWidth={2}
                    className="size-3 shrink-0"
                    aria-hidden="true"
                  />
                  <span className="truncate">
                    {activeSessionId
                      ? sessionById.get(activeSessionId)?.title?.trim() ||
                        activeSessionId.slice(0, 8)
                      : "No session"}
                  </span>
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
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
            </>
          ) : null}
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {mode === "agent" && (
          <Button
            type="button"
            variant="outline"
            size="xs"
            onClick={onOpenCommandPalette}
            className="border-border bg-surface-subtle/60 text-muted-foreground hover:text-foreground h-7 gap-1.5 rounded-full px-2.5"
          >
            <HugeiconsIcon
              icon={CommandIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span className="hidden sm:inline">Commands</span>
            <kbd className="bg-muted text-faint text-3xs hidden rounded px-1 py-0.25 font-mono md:inline">
              Alt+K
            </kbd>
          </Button>
        )}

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
                      aria-label="Theme"
                    >
                      <HugeiconsIcon
                        icon={SunMoonIcon}
                        strokeWidth={2}
                        className="size-3.5"
                        aria-hidden="true"
                      />
                    </Button>
                  }
                />
              }
            />
            <TooltipContent>Browser theme</TooltipContent>
          </Tooltip>
          <DropdownMenuContent align="end" className="w-44">
            {BROWSER_THEME_OPTIONS.map(([key, label]) => (
              <DropdownMenuItem
                key={key}
                onClick={() => onSelectTheme(key)}
                className={cn(
                  browserTheme === key && "bg-surface-active text-foreground",
                )}
              >
                <span>{label}</span>
                {browserTheme === key && (
                  <HugeiconsIcon
                    icon={Tick02Icon}
                    strokeWidth={2}
                    className="text-primary ml-auto size-3.5"
                    aria-hidden="true"
                  />
                )}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>

        <IconButton
          label="Settings"
          shortcut="Alt+X"
          onClick={onOpenSettings}
          icon={
            <HugeiconsIcon
              icon={Settings01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          }
        />

        {mode === "agent" ? (
          <IconButton
            label="Toggle inspector"
            shortcut="Alt+G"
            pressed={inspectorOpen}
            onClick={onToggleInspector}
            icon={
              <HugeiconsIcon
                icon={PanelRightIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            }
          />
        ) : (
          <IconButton
            label="Toggle requests sidebar"
            shortcut="Alt+G"
            pressed={hubRequestsPanelOpen}
            onClick={onToggleHubRequestsPanel}
            className={cn(hubRequestCount > 0 && "w-auto gap-1.5 px-1.5")}
            icon={
              <>
                <HugeiconsIcon
                  icon={PanelRightIcon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
                {hubRequestCount > 0 && (
                  <span
                    aria-hidden="true"
                    className="bg-status-warning-bg text-warning text-3xs rounded-full px-1.5 py-0.25 font-mono font-semibold tabular-nums"
                  >
                    {hubRequestCount}
                  </span>
                )}
              </>
            }
          />
        )}
      </div>
    </header>
  )
}
