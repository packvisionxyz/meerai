import {
  ActivityIcon,
  ArrowRight01Icon,
  ChevronDownIcon,
  ChevronRightIcon,
  FileDiffIcon,
  FolderGit2Icon,
  InformationCircleIcon,
  MinusSignIcon,
  MoreHorizontalIcon,
  Plug01Icon,
  RefreshIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type ReactNode, useEffect, useRef, useState } from "react"

import type {
  FileChangeDto,
  HostInfoDto,
  McpServerInfoDto,
} from "@/protocol/generated"
import type { SessionTabState } from "@/state/transcript-reducer.ts"

import { McpOAuthPrompt } from "@/components/mcp-oauth-prompt.tsx"
import { Pending } from "@/components/pending.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { MEERAI_ATTACHMENT_MIME } from "@/lib/drop-attachments.ts"
import { cn } from "@/lib/utils.ts"
import { fetchMcpAuthStatus } from "@/transport/agent-api.ts"

export interface WorkspaceInspectorProps {
  open: boolean
  changesOpen: boolean
  diagnoseOpen: boolean
  hostInfo: HostInfoDto | null
  activeTab: SessionTabState | null
  sessionId: string | null
  fileChanges: ReadonlyArray<FileChangeDto>
  pendingMcpAuth?: Record<
    string,
    { server: string; authorizeUrl: string; callbackUrl: string }
  >
  onToggleSection: (section: "changes" | "diagnose") => void
  onRefreshChanges: () => void
  onToggleStage: (path: string, stage: boolean) => void
  onOpenDiff: (path: string, status: string) => void
  onOpenMcp: () => void
  onAuthorizeMcp?: (server: string) => Promise<void>
  onCompleteMcpAuth?: (server: string, callbackInput: string) => Promise<void>
  onDismissMcpAuth?: (server: string) => void
  onMcpServersUpdated?: (servers: McpServerInfoDto[]) => void
  onOpenControlPanel: (tab: "context" | "packs") => void
  onCloseInspector: () => void
}

function isMcpUnauthorized(status: string): boolean {
  const s = status.toLowerCase()
  return s === "needsauth" || s === "needs auth" || s === "expired"
}

function mcpStatusLabel(status: string): string {
  if (status === "needsTrust") return "needs trust"
  if (status === "needsAuth") return "needs auth"
  return status
}

function statusVariant(status: string) {
  const s = status.toLowerCase()
  if (s === "connected" || s === "ready") return "success" as const
  if (
    s === "needstrust" ||
    s === "needs trust" ||
    s === "untrusted" ||
    s === "needsauth" ||
    s === "needs auth" ||
    s === "expired"
  )
    return "warning" as const
  if (s === "failed" || s === "error") return "destructive" as const
  return "secondary" as const
}

function gitStatusColor(status: string): string {
  const s = status.trim().toUpperCase()
  if (s.includes("D")) return "text-destructive"
  if (s.includes("A") || s.includes("?")) return "text-success"
  if (s.includes("M") || s.includes("R")) return "text-warning"
  return "text-faint"
}

function Section({
  id,
  icon,
  label,
  count,
  open,
  onOpenChange,
  children,
}: {
  id?: string
  icon: typeof ActivityIcon
  label: string
  count?: number
  open: boolean
  onOpenChange: (open: boolean) => void
  children: ReactNode
}) {
  return (
    <Collapsible
      id={id}
      open={open}
      onOpenChange={onOpenChange}
      className="border-border/60 border-b last:border-b-0"
    >
      <CollapsibleTrigger className="text-foreground hover:text-primary flex w-full items-center gap-2 py-3 text-left text-xs font-medium transition-colors">
        <HugeiconsIcon
          icon={icon}
          strokeWidth={2}
          className="text-muted-foreground size-3.5 shrink-0"
          aria-hidden="true"
        />
        <span className="min-w-0 flex-1 truncate">{label}</span>
        {count !== undefined && (
          <span className="text-faint text-2xs shrink-0 font-mono tabular-nums">
            {count}
          </span>
        )}
        <HugeiconsIcon
          icon={open ? ChevronDownIcon : ChevronRightIcon}
          strokeWidth={2}
          className="text-faint size-3.5 shrink-0"
          aria-hidden="true"
        />
      </CollapsibleTrigger>
      <CollapsibleContent className="space-y-1 pb-3.5">
        {children}
      </CollapsibleContent>
    </Collapsible>
  )
}

function SectionLink({
  children,
  onClick,
}: {
  children: ReactNode
  onClick: () => void
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="text-muted-foreground hover:text-primary text-2xs inline-flex items-center gap-1 pt-1.5 transition-colors"
    >
      {children}
      <HugeiconsIcon
        icon={ArrowRight01Icon}
        strokeWidth={2}
        className="size-3"
        aria-hidden="true"
      />
    </button>
  )
}

function StatRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-0.5">
      <span className="text-muted-foreground text-2xs">{label}</span>
      <span className="text-foreground text-2xs font-mono tabular-nums">
        {value}
      </span>
    </div>
  )
}

function Empty({ children }: { children: ReactNode }) {
  return <p className="text-faint text-2xs py-0.5">{children}</p>
}

export function WorkspaceInspector({
  open,
  changesOpen,
  diagnoseOpen,
  hostInfo,
  activeTab,
  sessionId,
  fileChanges,
  pendingMcpAuth = {},
  onToggleSection,
  onRefreshChanges,
  onToggleStage,
  onOpenDiff,
  onOpenMcp,
  onAuthorizeMcp,
  onCompleteMcpAuth,
  onDismissMcpAuth,
  onMcpServersUpdated,
  onOpenControlPanel,
  onCloseInspector,
}: WorkspaceInspectorProps) {
  const [sessionOpen, setSessionOpen] = useState(true)
  const [mcpOpen, setMcpOpen] = useState(true)
  const [busyServer, setBusyServer] = useState<string | null>(null)
  const [mcpError, setMcpError] = useState<string | null>(null)
  const [stagingPath, setStagingPath] = useState<string | null>(null)
  const [stageError, setStageError] = useState<string | null>(null)
  const probedKeyRef = useRef<string>("")

  const mcpServers = hostInfo?.mcpServers ?? []
  const probeKey = mcpServers
    .filter((s) => s.enabled && s.kind === "http" && s.status === "configured")
    .map((s) => s.name)
    .join(",")

  useEffect(() => {
    if (!open || !probeKey || !onMcpServersUpdated) return
    if (probedKeyRef.current === probeKey) return
    probedKeyRef.current = probeKey
    let cancelled = false
    void fetchMcpAuthStatus(undefined, true)
      .then((res) => {
        if (!cancelled && res.mcpServers?.length) {
          onMcpServersUpdated(res.mcpServers)
        }
      })
      .catch((err: unknown) => {
        if (cancelled) return
        setMcpError(
          err instanceof Error && err.message
            ? `MCP status unavailable: ${err.message}`
            : "MCP status unavailable",
        )
      })
    return () => {
      cancelled = true
    }
  }, [open, probeKey, onMcpServersUpdated])

  const stageFile = (path: string, stage: boolean) => {
    setStagingPath(path)
    setStageError(null)
    try {
      onToggleStage(path, stage)
    } catch (err) {
      setStageError(
        err instanceof Error && err.message
          ? err.message
          : `Could not ${stage ? "stage" : "unstage"} ${path}`,
      )
    } finally {
      setStagingPath(null)
    }
  }

  if (!open) return null

  const ctx = activeTab?.context
  const usage = activeTab?.usage
  const promptTokens = usage?.promptTokens
  const cachedTokens = usage?.cachedTokens
  const cacheHit =
    promptTokens != null && promptTokens > 0 && cachedTokens != null
      ? `${Math.round((cachedTokens / promptTokens) * 100)}%`
      : "—"
  const formatTokens = (value: number | null | undefined) =>
    value?.toLocaleString() ?? "—"
  const loopState = activeTab?.loopState

  return (
    <>
      <div
        aria-hidden="true"
        onClick={onCloseInspector}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm xl:hidden"
      />
      <aside
        aria-label="Workspace inspector"
        className="border-border bg-sidebar text-sidebar-foreground fixed inset-y-0 right-0 z-40 flex w-[min(88vw,var(--rail-w))] shrink-0 flex-col border-l shadow-xl xl:static xl:z-auto xl:w-[var(--rail-w)] xl:shadow-none"
      >
        <div className="border-border/60 flex items-center justify-between gap-2 border-b px-3.5 py-3">
          <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
            Inspector
          </span>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            title="Refresh workspace changes"
            aria-label="Refresh workspace changes"
            onClick={onRefreshChanges}
          >
            <HugeiconsIcon
              icon={RefreshIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </Button>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-3.5">
          <Section
            icon={InformationCircleIcon}
            label="Session"
            open={sessionOpen}
            onOpenChange={setSessionOpen}
          >
            <StatRow label="Session id" value={sessionId?.slice(0, 8) ?? "—"} />
            {sessionId && (
              <p
                className="text-faint text-3xs truncate font-mono"
                title={sessionId}
              >
                {sessionId}
              </p>
            )}
            {hostInfo ? (
              <>
                <StatRow
                  label="Agents"
                  value={String(hostInfo.agents.length)}
                />
                <StatRow
                  label="Skills"
                  value={String(hostInfo.skills.length)}
                />
                <StatRow label="Hooks" value={String(hostInfo.hooksCount)} />
              </>
            ) : (
              <Empty>No workspace definitions loaded.</Empty>
            )}
            <SectionLink onClick={() => onOpenControlPanel("packs")}>
              Definitions & packs
            </SectionLink>
          </Section>

          <Section
            id="workspace-diagnostics"
            icon={ActivityIcon}
            label="Diagnose"
            open={diagnoseOpen}
            onOpenChange={() => onToggleSection("diagnose")}
          >
            <StatRow
              label="Last request input"
              value={formatTokens(promptTokens)}
            />
            <StatRow
              label="Last request output"
              value={formatTokens(usage?.completionTokens)}
            />
            <StatRow label="Last request cache hit" value={cacheHit} />
            <StatRow
              label="Last request cache writes"
              value={formatTokens(usage?.cacheCreationTokens)}
            />
            <StatRow
              label="Estimated context"
              value={
                ctx && ctx.contextWindowTokens > 0
                  ? `${formatTokens(ctx.estimatedTotalTokens)} / ${formatTokens(ctx.contextWindowTokens)}`
                  : "—"
              }
            />
            <StatRow
              label="Memory tokens"
              value={formatTokens(ctx?.memoryTokens)}
            />
            <StatRow
              label="Tool schema tokens"
              value={formatTokens(ctx?.toolSchemasTokens)}
            />
            {ctx && ctx.verbatimWindowTurns > 0 && (
              <StatRow
                label="Verbatim window"
                value={`${ctx.turnsInVerbatimWindow}/${ctx.verbatimWindowTurns} turns`}
              />
            )}
            {loopState && (
              <StatRow label="Loop phase" value={loopState.phase} />
            )}
            <Empty>— means no data reported.</Empty>
            <SectionLink onClick={() => onOpenControlPanel("context")}>
              Context details
            </SectionLink>
          </Section>

          <Section
            icon={FolderGit2Icon}
            label="File changes"
            count={fileChanges.length}
            open={changesOpen}
            onOpenChange={() => onToggleSection("changes")}
          >
            {stageError && (
              <p role="alert" className="text-destructive text-2xs px-1">
                {stageError}
              </p>
            )}
            {fileChanges.length === 0 ? (
              <Empty>Working tree clean.</Empty>
            ) : (
              fileChanges.map((change) => {
                const busy = stagingPath === change.path
                return (
                  <div
                    key={`${change.status}:${change.path}`}
                    draggable
                    onDragStart={(e) => {
                      e.dataTransfer.setData(
                        MEERAI_ATTACHMENT_MIME,
                        JSON.stringify({ path: change.path, kind: "file" }),
                      )
                      e.dataTransfer.setData("text/plain", change.path)
                      e.dataTransfer.effectAllowed = "copy"
                    }}
                    className="hover:bg-surface-row-hover flex items-center gap-2 rounded-lg py-1 pr-1 pl-1.5 transition-colors"
                  >
                    <span
                      className={cn(
                        "text-3xs w-4 shrink-0 font-mono font-semibold uppercase",
                        gitStatusColor(change.status),
                      )}
                    >
                      {change.status}
                    </span>
                    <button
                      type="button"
                      onClick={() => onOpenDiff(change.path, change.status)}
                      title={`View diff for ${change.path}`}
                      className="text-foreground text-2xs focus-visible:ring-ring/40 min-w-0 flex-1 truncate rounded text-left font-mono outline-none focus-visible:ring-2"
                    >
                      {change.path}
                    </button>
                    {busy ? (
                      <Pending status="pending" announce={false} />
                    ) : (
                      <DropdownMenu>
                        <DropdownMenuTrigger
                          render={
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon-xs"
                              aria-label={`Actions for ${change.path}`}
                              className="text-faint hover:text-foreground shrink-0 rounded-full"
                            >
                              <HugeiconsIcon
                                icon={MoreHorizontalIcon}
                                strokeWidth={2}
                                className="size-3"
                                aria-hidden="true"
                              />
                            </Button>
                          }
                        />
                        <DropdownMenuContent align="end" className="w-48">
                          <DropdownMenuItem
                            className="text-xs"
                            onClick={() =>
                              onOpenDiff(change.path, change.status)
                            }
                          >
                            <HugeiconsIcon
                              icon={FileDiffIcon}
                              strokeWidth={2}
                              className="size-3.5"
                              aria-hidden="true"
                            />
                            <span>Open diff</span>
                          </DropdownMenuItem>
                          {change.unstaged && (
                            <DropdownMenuItem
                              className="text-xs"
                              onClick={() => stageFile(change.path, true)}
                            >
                              <HugeiconsIcon
                                icon={Tick02Icon}
                                strokeWidth={2}
                                className="size-3.5"
                                aria-hidden="true"
                              />
                              <span>Stage file</span>
                            </DropdownMenuItem>
                          )}
                          {change.staged && (
                            <DropdownMenuItem
                              className="text-xs"
                              onClick={() => stageFile(change.path, false)}
                            >
                              <HugeiconsIcon
                                icon={MinusSignIcon}
                                strokeWidth={2}
                                className="size-3.5"
                                aria-hidden="true"
                              />
                              <span>Unstage file</span>
                            </DropdownMenuItem>
                          )}
                        </DropdownMenuContent>
                      </DropdownMenu>
                    )}
                  </div>
                )
              })
            )}
          </Section>

          <Section
            icon={Plug01Icon}
            label="MCP servers"
            count={mcpServers.length}
            open={mcpOpen}
            onOpenChange={setMcpOpen}
          >
            {mcpError && (
              <p className="text-destructive text-2xs px-1">{mcpError}</p>
            )}
            {mcpServers.length === 0 ? (
              <Empty>No MCP servers configured.</Empty>
            ) : (
              mcpServers.map((srv) => {
                const unauthorized =
                  srv.enabled && isMcpUnauthorized(srv.status)
                const pending = pendingMcpAuth[srv.name]
                const busy = busyServer === srv.name
                return (
                  <div
                    key={srv.name}
                    className="hover:bg-surface-hover space-y-1.5 rounded-xl px-2 py-1.5 transition-colors"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <button
                        type="button"
                        onClick={onOpenMcp}
                        className="text-foreground text-2xs min-w-0 flex-1 truncate text-left font-medium"
                      >
                        {srv.name}
                      </button>
                      {unauthorized && onAuthorizeMcp && !pending ? (
                        <Button
                          type="button"
                          size="xs"
                          disabled={busy}
                          onClick={() => {
                            setBusyServer(srv.name)
                            setMcpError(null)
                            void onAuthorizeMcp(srv.name)
                              .catch((err) =>
                                setMcpError(
                                  err instanceof Error
                                    ? err.message
                                    : "Authorization failed",
                                ),
                              )
                              .finally(() => setBusyServer(null))
                          }}
                        >
                          {busy ? "Starting…" : "Authorize"}
                        </Button>
                      ) : (
                        <StatusBadge tone={statusVariant(srv.status)}>
                          {mcpStatusLabel(srv.status)}
                        </StatusBadge>
                      )}
                    </div>
                    {pending && onCompleteMcpAuth && (
                      <McpOAuthPrompt
                        compact
                        server={srv.name}
                        authorizeUrl={pending.authorizeUrl}
                        busy={busy}
                        onComplete={async (cb) => {
                          setBusyServer(srv.name)
                          setMcpError(null)
                          try {
                            await onCompleteMcpAuth(srv.name, cb)
                          } catch (err) {
                            setMcpError(
                              err instanceof Error
                                ? err.message
                                : "Authorization failed",
                            )
                          } finally {
                            setBusyServer(null)
                          }
                        }}
                        onDismiss={
                          onDismissMcpAuth
                            ? () => onDismissMcpAuth(srv.name)
                            : undefined
                        }
                      />
                    )}
                  </div>
                )
              })
            )}
            <SectionLink onClick={onOpenMcp}>Manage MCP servers</SectionLink>
          </Section>
        </div>
      </aside>
    </>
  )
}
