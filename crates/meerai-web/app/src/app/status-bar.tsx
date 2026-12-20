import {
  ActivityIcon,
  Folder01Icon,
  GitBranchIcon,
  HelpCircleIcon,
  ListOrderedIcon,
  Plug01Icon,
  ShieldAlertIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type ReactNode, useEffect, useState } from "react"

import type {
  ApprovalModeDto,
  McpServerInfoDto,
  SessionSummaryDto,
} from "@/protocol/generated"
import type {
  ConnectionState,
  SessionTabState,
} from "@/state/transcript-reducer.ts"

import { StatusBadge } from "@/components/status-badge.tsx"
import { Separator } from "@/components/ui/separator.tsx"
import {
  computeLiveTurnTiming,
  formatCompactDuration,
  formatStatusWireHint,
  formatTurnPhaseLabel,
} from "@/lib/turn-activity.ts"
import { cn } from "@/lib/utils.ts"

export interface StatusBarProps {
  connection: ConnectionState
  activeSession: SessionSummaryDto | null
  activeTab: SessionTabState | null
  mcpServers: ReadonlyArray<McpServerInfoDto>
  queuedCount: number
  gitBranch: string | null | undefined
  workspacePath?: string | null
  showMcp?: boolean
  diagnoseOpen?: boolean
  statusNotice: string | null
  onOpenModelPicker: () => void
  onCycleMode: () => void
  onOpenControlPanel: () => void
  onOpenMcpServers: () => void
  onOpenQueue: () => void
  onToggleDiagnose?: () => void
  onOpenHelp: () => void
  onSwitchWorkspace?: () => void
}

function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`
  return String(n)
}

function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const minutes = Math.floor((totalSec % 3600) / 60)
  const seconds = totalSec % 60
  if (hours > 0) return `${hours}h ${minutes}m`
  if (minutes > 0) return `${minutes}m ${seconds}s`
  return `${seconds}s`
}

function mcpSummary(servers: ReadonlyArray<McpServerInfoDto>): {
  connected: number
  needsTrust: number
  failed: number
  disabled: number
  firstError: string | null
} {
  let connected = 0
  let needsTrust = 0
  let failed = 0
  let disabled = 0
  let firstError: string | null = null

  for (const s of servers) {
    const st = s.status.toLowerCase()
    if (!s.enabled || st === "disabled") {
      disabled += 1
    } else if (
      st === "needstrust" ||
      st === "needs trust" ||
      st === "untrusted"
    ) {
      needsTrust += 1
    } else if (st === "failed" || st === "error") {
      failed += 1
      if (!firstError && s.detail) firstError = `${s.name}: ${s.detail}`
    } else if (st === "connected" || st === "ready") {
      connected += 1
    }
  }
  return { connected, needsTrust, failed, disabled, firstError }
}

function StatusPath({
  path,
  label,
  className,
  onClick,
}: {
  path: string
  label: string
  className: string
  onClick?: () => void
}) {
  const content = (
    <>
      <HugeiconsIcon
        icon={Folder01Icon}
        strokeWidth={2}
        className="size-3 shrink-0"
        aria-hidden="true"
      />
      <span className="whitespace-nowrap">{path}</span>
      <span className="sr-only">
        {label}: {path}
      </span>
    </>
  )
  if (onClick) {
    return (
      <button
        type="button"
        onClick={onClick}
        aria-label={`${label}: ${path}. Change working directory`}
        title={`${label}: ${path} — click to change working directory`}
        className={cn(
          "hover:bg-surface-hover focus-visible:ring-ring/40 inline-flex h-6 min-w-0 shrink-0 items-center gap-1 rounded px-1 font-mono leading-none transition-colors outline-none focus-visible:ring-2",
          className,
        )}
      >
        {content}
      </button>
    )
  }
  return (
    <span
      className={cn(
        "inline-flex h-6 min-w-0 shrink-0 items-center gap-1 rounded font-mono leading-none",
        className,
      )}
      title={`${label}: ${path}`}
    >
      {content}
    </span>
  )
}

function StatusChip({
  onClick,
  label,
  title,
  className,
  children,
}: {
  onClick: () => void
  label: string
  title: string
  className?: string
  children: ReactNode
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={title}
      className={cn(
        "hover:bg-surface-hover focus-visible:ring-ring/40 inline-flex h-6 shrink-0 items-center gap-1 rounded-full px-2 leading-none transition-colors outline-none focus-visible:ring-2",
        className,
      )}
    >
      {children}
    </button>
  )
}

function modeBadgeVariant(mode: ApprovalModeDto) {
  if (mode === "plan") return "info" as const
  if (mode === "auto") return "warning" as const
  return "secondary" as const
}

export function StatusBar({
  connection,
  activeSession,
  activeTab,
  mcpServers,
  queuedCount,
  gitBranch,
  workspacePath,
  showMcp = true,
  diagnoseOpen = false,
  statusNotice,
  onOpenModelPicker,
  onCycleMode,
  onOpenControlPanel,
  onOpenMcpServers,
  onOpenQueue,
  onToggleDiagnose,
  onOpenHelp,
  onSwitchWorkspace,
}: StatusBarProps) {
  const mcp = mcpSummary(mcpServers)
  const ctx = activeTab?.context
  const pct =
    ctx && ctx.contextWindowTokens > 0
      ? Math.min(
          100,
          Math.round(
            (ctx.estimatedTotalTokens / ctx.contextWindowTokens) * 100,
          ),
        )
      : null
  const totalTokens = activeTab?.metrics.sessionTotalTokens ?? 0
  const tokensPerSec = activeTab?.metrics.tokensPerSec ?? null
  const lastTurnMs = activeTab?.metrics.lastTurnMs ?? null
  const turnStartedAtMs = activeSession?.turnStartedAtMs ?? null
  const turnActivity = activeTab?.turnActivity ?? null
  const isRunning = activeSession?.status === "running"
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    if (!isRunning || (!turnStartedAtMs && !turnActivity)) return
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [isRunning, turnStartedAtMs, turnActivity])

  const elapsedMs =
    isRunning && turnStartedAtMs ? Math.max(0, now - turnStartedAtMs) : null
  const phaseLabel =
    isRunning && turnActivity ? formatTurnPhaseLabel(turnActivity) : null
  const phaseElapsedStr =
    isRunning && turnActivity
      ? formatCompactDuration(Math.max(0, now - turnActivity.phaseStartedAtMs))
      : null
  const wireHint =
    isRunning && turnActivity
      ? formatStatusWireHint(
          turnActivity,
          computeLiveTurnTiming(turnActivity, true, now).providerIdleMs,
        )
      : null
  const phaseDisplay =
    phaseLabel && phaseElapsedStr
      ? `${phaseLabel} ${phaseElapsedStr}${wireHint ? ` (${wireHint})` : ""}`
      : null

  return (
    <footer className="border-sidebar-border bg-sidebar text-muted-foreground text-2xs flex h-[var(--statusbar-h)] shrink-0 items-center justify-between gap-2 border-t px-3 tabular-nums">
      <div className="flex min-w-0 items-center gap-2 overflow-x-auto">
        <span
          role="status"
          aria-live="polite"
          className="inline-flex h-6 shrink-0 items-center gap-1.5 leading-none"
        >
          <span
            className={cn(
              "size-1.5 rounded-full",
              connection === "connected"
                ? "bg-success"
                : connection === "disconnected"
                  ? "bg-destructive"
                  : "bg-warning animate-pulse",
            )}
            aria-hidden="true"
          />
          <span className="capitalize">{connection}</span>
          <span className="sr-only">connection</span>
        </span>

        {gitBranch && (
          <>
            <Separator orientation="vertical" className="hidden h-3 sm:block" />
            <span className="text-faint hidden h-6 shrink-0 items-center gap-1 font-mono leading-none sm:inline-flex">
              <HugeiconsIcon
                icon={GitBranchIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>{gitBranch}</span>
            </span>
          </>
        )}

        {workspacePath ? (
          <>
            <Separator orientation="vertical" className="hidden h-3 sm:block" />
            <StatusPath
              path={workspacePath}
              label="Workspace"
              className="text-muted-foreground"
              onClick={onSwitchWorkspace}
            />
          </>
        ) : null}

        {activeSession && (
          <>
            <Separator orientation="vertical" className="h-3" />
            <StatusChip
              onClick={onOpenModelPicker}
              label={`Model: ${activeSession.provider}/${activeSession.model}. Change model`}
              title="Switch model (Alt+M)"
              className="text-foreground font-mono"
            >
              {activeSession.provider}/{activeSession.model}
            </StatusChip>

            <button
              type="button"
              onClick={onCycleMode}
              aria-label={`Approval mode: ${activeSession.approvalMode}. Cycle approval mode`}
              title="Cycle approval mode (Alt+S)"
              className="focus-visible:ring-ring/40 inline-flex h-6 shrink-0 items-center rounded-full leading-none outline-none focus-visible:ring-2"
            >
              <StatusBadge
                tone={modeBadgeVariant(activeSession.approvalMode)}
                className="h-6"
              >
                {activeSession.approvalMode}
              </StatusBadge>
            </button>
          </>
        )}

        {(totalTokens > 0 || pct !== null) && (
          <>
            <Separator orientation="vertical" className="h-3" />
            <StatusChip
              onClick={onOpenControlPanel}
              label={`Context usage${pct !== null ? ` ${pct} percent` : ""}${totalTokens > 0 ? `, ${totalTokens} tokens` : ""}. Open context panel`}
              title="Context & loop panel (Alt+L)"
              className="font-mono"
            >
              {pct !== null ? `ctx ${pct}%` : "ctx"}
              {totalTokens > 0 ? ` · ${formatTokens(totalTokens)} tok` : ""}
            </StatusChip>
          </>
        )}

        {(phaseDisplay !== null || elapsedMs !== null) && (
          <span
            className="text-info inline-flex h-6 shrink-0 items-center gap-1 font-mono leading-none"
            title={
              phaseDisplay
                ? `Current phase: ${phaseDisplay}${elapsedMs !== null ? `; total turn: ${formatDuration(elapsedMs)}` : ""}`
                : "Elapsed time for the running turn"
            }
          >
            <span className="bg-info size-1.5 animate-pulse rounded-full" />
            {phaseDisplay
              ? elapsedMs !== null
                ? `${phaseDisplay} · ${formatDuration(elapsedMs)}`
                : phaseDisplay
              : formatDuration(elapsedMs!)}
          </span>
        )}

        {elapsedMs === null && lastTurnMs !== null && lastTurnMs > 0 && (
          <span
            className="text-faint hidden h-6 shrink-0 items-center font-mono leading-none sm:inline-flex"
            title="Duration of the last completed turn"
          >
            {formatDuration(lastTurnMs)}
          </span>
        )}

        {tokensPerSec !== null && tokensPerSec >= 0 && (
          <span
            className="text-faint hidden h-6 shrink-0 items-center font-mono leading-none sm:inline-flex"
            title="Output tokens per second on the last turn"
          >
            {tokensPerSec.toFixed(1)} tok/s
          </span>
        )}

        {statusNotice && (
          <span
            className="text-faint hidden h-6 items-center truncate leading-none md:inline-flex"
            title={statusNotice}
          >
            {statusNotice}
          </span>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        {queuedCount > 0 && (
          <button
            type="button"
            onClick={onOpenQueue}
            className="bg-status-info-bg text-info inline-flex h-6 items-center gap-1 rounded-full px-2 leading-none hover:brightness-110"
          >
            <HugeiconsIcon
              icon={ListOrderedIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span>{queuedCount} queued</span>
          </button>
        )}

        {showMcp && (
          <button
            type="button"
            onClick={onOpenMcpServers}
            aria-label={`MCP servers: ${mcp.connected} connected, ${mcp.needsTrust} need trust, ${mcp.failed} failed, ${mcp.disabled} disabled. Manage MCP servers`}
            title={mcp.firstError ?? "Manage MCP servers (/mcp)"}
            className="hover:bg-surface-hover focus-visible:ring-ring/40 inline-flex h-6 items-center gap-1.5 rounded-full px-2 leading-none transition-colors outline-none focus-visible:ring-2"
          >
            {mcp.failed > 0 || mcp.needsTrust > 0 ? (
              <HugeiconsIcon
                icon={ShieldAlertIcon}
                strokeWidth={2}
                className="text-warning size-3"
                aria-hidden="true"
              />
            ) : (
              <HugeiconsIcon
                icon={Plug01Icon}
                strokeWidth={2}
                className="text-muted-foreground size-3"
                aria-hidden="true"
              />
            )}
            <span>MCP</span>
            {mcpServers.length === 0 ? (
              <span className="text-faint font-mono">0</span>
            ) : (
              <span className="flex items-center gap-1 font-mono">
                {mcp.connected > 0 && (
                  <span className="text-success">{mcp.connected} ok</span>
                )}
                {mcp.needsTrust > 0 && (
                  <span className="text-warning">
                    {mcp.needsTrust} needs trust
                  </span>
                )}
                {mcp.failed > 0 && (
                  <span className="text-destructive">{mcp.failed} failed</span>
                )}
                {mcp.connected === 0 &&
                  mcp.needsTrust === 0 &&
                  mcp.failed === 0 && (
                    <span className="text-faint">{mcp.disabled} off</span>
                  )}
              </span>
            )}
          </button>
        )}

        {onToggleDiagnose && (
          <button
            type="button"
            onClick={onToggleDiagnose}
            aria-label="Session diagnostics"
            aria-expanded={Boolean(diagnoseOpen)}
            aria-controls={
              diagnoseOpen ? "session-diagnose-overlay" : undefined
            }
            title="Session diagnostics (/diagnose)"
            className={cn(
              "hover:bg-surface-hover focus-visible:ring-ring/40 inline-flex h-6 shrink-0 items-center gap-1 rounded-full px-2 leading-none transition-colors outline-none focus-visible:ring-2",
              diagnoseOpen && "bg-accent text-foreground",
            )}
          >
            <HugeiconsIcon
              icon={ActivityIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span>Diagnose</span>
          </button>
        )}

        <button
          type="button"
          onClick={onOpenHelp}
          aria-label="Keyboard shortcuts"
          className="text-muted-foreground hover:bg-surface-hover hover:text-foreground inline-flex size-6 items-center justify-center rounded-full transition-colors"
        >
          <HugeiconsIcon
            icon={HelpCircleIcon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
        </button>
      </div>
    </footer>
  )
}
