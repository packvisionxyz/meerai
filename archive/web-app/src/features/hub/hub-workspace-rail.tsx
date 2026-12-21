import {
  Add01Icon,
  BotIcon,
  FolderAddIcon,
  MoreHorizontalIcon,
  PlayIcon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  SquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useMemo, useState } from "react"

import type {
  HubAgentActivityDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  InboxItemDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { EmptyState } from "@/components/empty-state.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { Pending } from "@/components/pending.tsx"
import { ResizeHandle } from "@/components/resize-handle.tsx"
import { RailHeader, RailSectionLabel } from "@/components/shell/rail.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { Input } from "@/components/ui/input.tsx"
import { basename } from "@/lib/path.ts"
import { useResizablePanel } from "@/lib/use-resizable-panel.ts"
import { cn } from "@/lib/utils.ts"
import { workspaceNeedsTrust } from "@/state/hub-attention.ts"
import { startWorkspace, stopWorkspace } from "@/transport/hub-api.ts"

import { type AgentChatStatus, buildAgentRoster } from "./chat/agent-roster.ts"
import { useHubActionMap } from "./use-hub-action.ts"

export interface HubWorkspaceRailProps {
  open: boolean
  workspaces: ReadonlyArray<WorkspaceOverviewDto>
  selectedWorkspace: string | null
  agents: ReadonlyArray<HubAgentDto>
  runs: ReadonlyArray<HubRunDto>
  activitiesByAgent: Record<string, HubAgentActivityDto>
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
  activeChatAgentId: string | null
  isChatActive: boolean
  onSelectWorkspace: (workspace: string) => void
  onSelectAgent: (agentId: string) => void
  onCreateWorkspace: () => void
  onRegisterWorkspace: () => void
  onOpenTrust: (ws: WorkspaceOverviewDto) => void
  onRefresh: () => void
  onCloseRail: () => void
}

const STATUS_DOT: Record<AgentChatStatus, string> = {
  idle: "bg-muted-foreground/70",
  running: "bg-success animate-pulse",
  blocked: "bg-warning",
  paused: "bg-warning/70",
  error: "bg-destructive",
}

export function HubWorkspaceRail({
  open,
  workspaces,
  selectedWorkspace,
  agents,
  runs,
  activitiesByAgent,
  inbox,
  permissionRequests,
  envRequests,
  activeChatAgentId,
  isChatActive,
  onSelectWorkspace,
  onSelectAgent,
  onCreateWorkspace,
  onRegisterWorkspace,
  onOpenTrust,
  onRefresh,
  onCloseRail,
}: HubWorkspaceRailProps) {
  const [filterState, setFilterState] = useState<{
    workspace: string | null
    query: string
  }>({ workspace: selectedWorkspace, query: "" })
  const teamFilter =
    filterState.workspace === selectedWorkspace ? filterState.query : ""
  const actions = useHubActionMap()

  const roster = useMemo(
    () =>
      buildAgentRoster({
        workspace: selectedWorkspace,
        agents,
        runs,
        activitiesByAgent,
        inbox,
        permissionRequests,
        envRequests,
      }),
    [
      selectedWorkspace,
      agents,
      runs,
      activitiesByAgent,
      inbox,
      permissionRequests,
      envRequests,
    ],
  )

  const filteredRoster = useMemo(() => {
    const query = teamFilter.trim().toLowerCase()
    if (!query) return roster
    return roster.filter(
      (entry) =>
        entry.agent.name.toLowerCase().includes(query) ||
        entry.agent.role.toLowerCase().includes(query),
    )
  }, [roster, teamFilter])

  const { size: railWidth, handleProps: railHandleProps } = useResizablePanel({
    storageKey: "hub-workspaces-rail",
    defaultSize: 264,
    minSize: 210,
    maxSize: 460,
    edge: "right",
    label: "Resize workspaces sidebar",
  })
  const { size: workspacesHeight, handleProps: splitHandleProps } =
    useResizablePanel({
      storageKey: "hub-rail-workspaces-height",
      defaultSize: 216,
      minSize: 96,
      maxSize: 460,
      edge: "bottom",
      label: "Resize workspaces list",
      viewportFractionCap: 0.6,
    })

  const showTeamSection = Boolean(selectedWorkspace && roster.length > 0)

  if (!open) return null

  return (
    <>
      <div
        aria-hidden="true"
        onClick={onCloseRail}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm lg:hidden"
      />
      <aside
        aria-label="Hub workspaces sidebar"
        style={{ ["--rail-w" as string]: `${railWidth}px` }}
        className="border-sidebar-border bg-sidebar text-sidebar-foreground fixed inset-y-0 left-0 z-40 flex w-[min(88vw,var(--rail-w))] shrink-0 flex-col border-r shadow-xl lg:static lg:z-auto lg:w-[var(--rail-w)] lg:shadow-none"
      >
        <RailHeader
          label="Workspaces"
          count={workspaces.length > 0 ? workspaces.length : undefined}
          actions={
            <>
              <IconButton
                label="Register existing workspace"
                tooltip
                onClick={onRegisterWorkspace}
                icon={
                  <HugeiconsIcon
                    icon={FolderAddIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                }
              />
              <IconButton
                label="Create new Hub workspace"
                onClick={onCreateWorkspace}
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

        <div
          style={
            showTeamSection ? { maxHeight: `${workspacesHeight}px` } : undefined
          }
          className={cn(
            "min-h-0 space-y-1.5 overflow-y-auto px-2 pb-2 text-xs",
            showTeamSection ? "shrink-0" : "flex-1",
          )}
        >
          {workspaces.length === 0 ? (
            <EmptyState
              className="px-3 py-6"
              title="No Hub workspaces yet."
              actions={
                <Button type="button" size="xs" onClick={onCreateWorkspace}>
                  Create workspace
                </Button>
              }
            />
          ) : (
            workspaces.map((ws) => {
              const active = ws.workspace === selectedWorkspace
              const trustWarn = workspaceNeedsTrust(ws)
              const orchPaused = ws.orchestrator?.state === "paused"
              const name = basename(ws.workspace)
              const lifecycleKey = `lifecycle:${ws.workspace}`
              const lifecycleBusy = actions.statusOf(lifecycleKey) === "pending"
              const lifecycleError = actions.errorOf(lifecycleKey)
              return (
                <div
                  key={ws.workspace}
                  className={cn(
                    "group relative rounded-xl border p-2.5 transition-colors",
                    active
                      ? "border-accent-line bg-surface-active text-foreground shadow-2xs"
                      : "text-muted-foreground hover:border-hairline hover:bg-surface-row-hover border-transparent",
                  )}
                >
                  {active && (
                    <span
                      aria-hidden="true"
                      className="bg-primary absolute top-1/2 -left-2 h-6 w-0.5 -translate-y-1/2 rounded-full"
                    />
                  )}
                  <div className="flex items-start gap-1">
                    <button
                      type="button"
                      title={ws.workspace}
                      onClick={() => onSelectWorkspace(ws.workspace)}
                      aria-current={active ? "true" : undefined}
                      className="focus-visible:ring-ring/40 flex min-w-0 flex-1 flex-col gap-0.5 rounded-lg text-left outline-none focus-visible:ring-2"
                    >
                      <span className="text-foreground truncate font-medium">
                        {name}
                      </span>
                    </button>
                    <DropdownMenu>
                      <DropdownMenuTrigger
                        render={
                          <IconButton
                            label={`Actions for ${name}`}
                            tooltip={false}
                            className="data-popup-open:bg-surface-active opacity-100"
                            icon={
                              <HugeiconsIcon
                                icon={MoreHorizontalIcon}
                                strokeWidth={2}
                                className="size-3.5"
                                aria-hidden="true"
                              />
                            }
                          />
                        }
                      />
                      <DropdownMenuContent align="end" className="w-48">
                        <DropdownMenuItem
                          onClick={() => onOpenTrust(ws)}
                          disabled={!trustWarn}
                        >
                          <HugeiconsIcon
                            icon={trustWarn ? ShieldAlertIcon : ShieldCheckIcon}
                            strokeWidth={2}
                            className={cn(
                              "size-3.5",
                              trustWarn && "text-warning",
                            )}
                            aria-hidden="true"
                          />
                          <span>{trustWarn ? "Review trust" : "Trusted"}</span>
                        </DropdownMenuItem>
                        <DropdownMenuItem
                          disabled={lifecycleBusy}
                          onClick={() => {
                            void actions
                              .run(
                                lifecycleKey,
                                () =>
                                  orchPaused
                                    ? startWorkspace(ws.workspace)
                                    : stopWorkspace(ws.workspace),
                                "Workspace lifecycle change failed",
                              )
                              .then((ok) => {
                                if (ok !== undefined) onRefresh()
                              })
                          }}
                        >
                          <HugeiconsIcon
                            icon={orchPaused ? PlayIcon : SquareIcon}
                            strokeWidth={2}
                            className={cn(
                              "size-3.5",
                              orchPaused ? "text-success" : "text-warning",
                            )}
                            aria-hidden="true"
                          />
                          <span>
                            {orchPaused
                              ? "Start orchestrator"
                              : "Pause orchestrator"}
                          </span>
                        </DropdownMenuItem>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  </div>

                  <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                    <Badge variant="secondary" className="shrink-0 font-mono">
                      {ws.worker_count}w
                    </Badge>
                    {ws.running_runs > 0 && (
                      <StatusBadge tone="info" className="shrink-0 gap-1">
                        <span
                          className="bg-info text-info live-dot size-1 shrink-0"
                          aria-hidden="true"
                        />
                        {ws.running_runs} running
                      </StatusBadge>
                    )}
                    {ws.failed_runs > 0 && (
                      <Badge variant="destructive" className="shrink-0">
                        {ws.failed_runs} failed
                      </Badge>
                    )}
                    {trustWarn && (
                      <StatusBadge tone="warning" className="shrink-0 gap-1">
                        <HugeiconsIcon
                          icon={ShieldAlertIcon}
                          strokeWidth={2}
                          className="size-3 shrink-0"
                          aria-hidden="true"
                        />
                        <span>trust</span>
                      </StatusBadge>
                    )}
                    <div className="ml-auto flex items-center gap-1">
                      {lifecycleBusy ? (
                        <Pending status="pending" label="…" />
                      ) : (
                        <IconButton
                          label={
                            orchPaused
                              ? `Start ${name} orchestrator`
                              : `Pause ${name} orchestrator`
                          }
                          disabled={lifecycleBusy}
                          onClick={() => {
                            void actions
                              .run(
                                lifecycleKey,
                                () =>
                                  orchPaused
                                    ? startWorkspace(ws.workspace)
                                    : stopWorkspace(ws.workspace),
                                "Workspace lifecycle change failed",
                              )
                              .then((ok) => {
                                if (ok !== undefined) onRefresh()
                              })
                          }}
                          icon={
                            <HugeiconsIcon
                              icon={orchPaused ? PlayIcon : SquareIcon}
                              strokeWidth={2}
                              className={cn(
                                "size-3",
                                orchPaused ? "text-success" : "text-warning",
                              )}
                              aria-hidden="true"
                            />
                          }
                        />
                      )}
                    </div>
                  </div>

                  {lifecycleError && (
                    <Pending
                      status="error"
                      label={lifecycleError}
                      className="mt-1.5"
                    />
                  )}
                </div>
              )
            })
          )}
        </div>

        {showTeamSection && (
          <>
            <ResizeHandle
              orientation="horizontal"
              handleProps={splitHandleProps}
              className="flex"
            />
            <div className="border-hairline flex min-h-0 flex-1 flex-col border-t">
              <RailSectionLabel label="Team" count={roster.length} />
              {(roster.length > 6 || teamFilter.length > 0) && (
                <div className="px-2.5 pb-1.5">
                  <Input
                    aria-label="Filter team agents"
                    value={teamFilter}
                    onChange={(e) =>
                      setFilterState({
                        workspace: selectedWorkspace,
                        query: e.target.value,
                      })
                    }
                    placeholder="Filter team…"
                    className="border-hairline bg-background/60 h-7 text-xs"
                  />
                </div>
              )}
              <nav
                aria-label="Workspace team chats"
                className="min-h-0 flex-1 space-y-0.5 overflow-y-auto px-2 pb-2.5 text-xs"
              >
                {filteredRoster.map(
                  ({
                    agent,
                    status,
                    pendingCount,
                    failedCount,
                    attentionCount,
                    activityLine,
                  }) => {
                    const selected =
                      isChatActive && activeChatAgentId === agent.id
                    const isCeo = agent.role === "orchestrator"
                    const statusId = `hub-agent-status-${agent.id}`
                    const attentionLabel =
                      attentionCount > 99 ? "99+" : String(attentionCount)
                    return (
                      <button
                        key={agent.id}
                        type="button"
                        aria-label={`Chat with ${agent.name}`}
                        aria-describedby={statusId}
                        aria-current={selected ? "true" : undefined}
                        onClick={() => onSelectAgent(agent.id)}
                        className={cn(
                          "flex w-full items-center gap-2 rounded-xl border px-2.5 py-1.5 text-left transition-colors",
                          selected
                            ? "border-accent-line bg-surface-active text-foreground shadow-2xs"
                            : "text-muted-foreground hover:bg-surface-row-hover hover:text-foreground border-transparent",
                        )}
                      >
                        <HugeiconsIcon
                          icon={isCeo ? ShieldCheckIcon : BotIcon}
                          strokeWidth={2}
                          className={cn(
                            "size-3.5 shrink-0",
                            isCeo ? "text-primary" : "text-muted-foreground",
                          )}
                          aria-hidden="true"
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span className="text-foreground truncate font-medium">
                              {agent.name}
                            </span>
                            {isCeo && (
                              <Badge
                                variant="secondary"
                                className="text-3xs shrink-0 px-1 py-0"
                              >
                                Manager
                              </Badge>
                            )}
                          </div>
                          {activityLine && (
                            <div className="text-faint text-3xs truncate">
                              {activityLine}
                            </div>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5">
                          {attentionCount > 0 && (
                            <Badge
                              variant="outline"
                              aria-label={`${attentionCount} needing attention`}
                              title={`${attentionCount} needing attention`}
                              className={cn(
                                "text-3xs h-4.5 min-w-4.5 shrink-0 px-1.5 py-0 font-mono font-semibold leading-none tabular-nums",
                                pendingCount > 0 || failedCount === 0
                                  ? "border-warning/40 bg-status-warning-bg text-warning"
                                  : "border-destructive/40 bg-destructive/10 text-destructive",
                              )}
                            >
                              {attentionLabel}
                            </Badge>
                          )}
                          <span
                            id={statusId}
                            role="img"
                            aria-label={`Status ${status}`}
                            title={status}
                            className={cn(
                              "inline-block size-2 shrink-0 rounded-full",
                              STATUS_DOT[status],
                            )}
                          />
                        </div>
                      </button>
                    )
                  },
                )}
              </nav>
            </div>
          </>
        )}
      </aside>
      <ResizeHandle
        orientation="vertical"
        handleProps={railHandleProps}
        className="hidden lg:flex"
      />
    </>
  )
}
