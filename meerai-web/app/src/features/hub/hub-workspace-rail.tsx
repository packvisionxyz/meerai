import {
  Add01Icon,
  FolderAddIcon,
  PlayIcon,
  ShieldAlertIcon,
  SquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type { WorkspaceOverviewDto } from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { basename } from "@/lib/path.ts"
import { cn } from "@/lib/utils.ts"
import { startWorkspace, stopWorkspace } from "@/transport/hub-api.ts"

export interface HubWorkspaceRailProps {
  open: boolean
  workspaces: ReadonlyArray<WorkspaceOverviewDto>
  selectedWorkspace: string | null
  onSelectWorkspace: (workspace: string) => void
  onCreateWorkspace: () => void
  onRegisterWorkspace: () => void
  onOpenTrust: (ws: WorkspaceOverviewDto) => void
  onRefresh: () => void
  onCloseRail: () => void
}

function hasPendingTrust(ws: WorkspaceOverviewDto): boolean {
  const d = ws.discovery
  return (
    d.mcp_trust === "needs_trust" ||
    d.hooks_trust === "needs_trust" ||
    d.tools_trust === "needs_trust" ||
    d.telegram_trust === "needs_trust" ||
    d.crons_trust === "needs_trust"
  )
}

export function HubWorkspaceRail({
  open,
  workspaces,
  selectedWorkspace,
  onSelectWorkspace,
  onCreateWorkspace,
  onRegisterWorkspace,
  onOpenTrust,
  onRefresh,
  onCloseRail,
}: HubWorkspaceRailProps) {
  if (!open) return null

  return (
    <>
      <button
        type="button"
        aria-label="Close workspaces sidebar"
        onClick={onCloseRail}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm lg:hidden"
      />
      <aside
        aria-label="Hub workspaces sidebar"
        className="border-border bg-sidebar text-sidebar-foreground fixed inset-y-0 left-0 z-40 flex w-[min(88vw,var(--rail-w))] shrink-0 flex-col border-r shadow-xl lg:static lg:z-auto lg:w-[var(--rail-w)] lg:shadow-none"
      >
        <div className="border-border/60 flex items-center justify-between gap-1 border-b px-3.5 py-3">
          <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
            Workspaces
          </span>
          <div className="flex items-center gap-1">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="Register existing directory"
              aria-label="Register existing workspace"
              onClick={onRegisterWorkspace}
            >
              <HugeiconsIcon
                icon={FolderAddIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="Create new Hub workspace"
              aria-label="Create new Hub workspace"
              onClick={onCreateWorkspace}
            >
              <HugeiconsIcon
                icon={Add01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            </Button>
          </div>
        </div>

        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-2.5 text-xs">
          {workspaces.length === 0 ? (
            <EmptyPanel
              className="p-4"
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
              const trustWarn = hasPendingTrust(ws)
              const orchPaused = ws.orchestrator?.state === "paused"
              return (
                <div
                  key={ws.workspace}
                  className={cn(
                    "rounded-2xl border p-3 transition-colors",
                    active
                      ? "border-primary/60 bg-surface-active text-foreground shadow-2xs"
                      : "bg-background/40 text-muted-foreground hover:border-border hover:bg-surface-row-hover border-transparent",
                  )}
                >
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => onSelectWorkspace(ws.workspace)}
                      className="flex min-w-0 flex-1 flex-col gap-0.5 text-left"
                    >
                      <span className="text-foreground truncate font-medium">
                        {basename(ws.workspace)}
                      </span>
                      <span className="text-faint text-3xs truncate font-mono">
                        {ws.workspace}
                      </span>
                    </button>
                    {trustWarn && (
                      <button
                        type="button"
                        title="Workspace needs trust review"
                        aria-label={`Review trust for ${basename(ws.workspace)}`}
                        onClick={() => onOpenTrust(ws)}
                        className="text-warning hover:bg-status-warning-bg rounded-full p-1 transition-colors"
                      >
                        <HugeiconsIcon
                          icon={ShieldAlertIcon}
                          strokeWidth={2}
                          className="size-3.5"
                          aria-hidden="true"
                        />
                      </button>
                    )}
                  </div>

                  <div className="mt-2.5 flex items-center gap-1.5">
                    <Badge variant="secondary" className="font-mono">
                      {ws.worker_count}w
                    </Badge>
                    {ws.running_runs > 0 && (
                      <StatusBadge tone="info">
                        {ws.running_runs} running
                      </StatusBadge>
                    )}
                    {ws.failed_runs > 0 && (
                      <Badge variant="destructive">
                        {ws.failed_runs} failed
                      </Badge>
                    )}
                    <div className="ml-auto flex items-center gap-1">
                      {orchPaused ? (
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          title="Start workspace orchestrator"
                          aria-label={`Start ${basename(ws.workspace)}`}
                          onClick={() =>
                            void startWorkspace(ws.workspace).then(onRefresh)
                          }
                        >
                          <HugeiconsIcon
                            icon={PlayIcon}
                            strokeWidth={2}
                            className="text-success size-3"
                            aria-hidden="true"
                          />
                        </Button>
                      ) : (
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          title="Pause workspace orchestrator"
                          aria-label={`Stop ${basename(ws.workspace)}`}
                          onClick={() =>
                            void stopWorkspace(ws.workspace).then(onRefresh)
                          }
                        >
                          <HugeiconsIcon
                            icon={SquareIcon}
                            strokeWidth={2}
                            className="text-warning size-3"
                            aria-hidden="true"
                          />
                        </Button>
                      )}
                    </div>
                  </div>
                </div>
              )
            })
          )}
        </div>
      </aside>
    </>
  )
}
