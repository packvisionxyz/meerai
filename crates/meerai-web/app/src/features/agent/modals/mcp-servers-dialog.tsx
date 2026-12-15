import {
  Delete02Icon,
  Key01Icon,
  Plug01Icon,
  RefreshIcon,
  ShieldCheckIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type { McpAuthStatusDto, McpServerInfoDto } from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
import { McpOAuthPrompt } from "@/components/mcp-oauth-prompt.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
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
import { executeHostCommand } from "@/features/agent/use-agent-actions.ts"
import { useAgentStore } from "@/state/agent-store.ts"
import {
  clearMcpAuth,
  completeMcpOAuth,
  fetchMcpAuthStatus,
  startMcpOAuth,
  storeMcpCredentials,
} from "@/transport/agent-api.ts"

export interface McpServersDialogProps {
  open: boolean
  servers: ReadonlyArray<McpServerInfoDto>
  onClose: () => void
}

function serverStatusInfo(
  srv: McpServerInfoDto,
  auth?: McpAuthStatusDto,
): {
  label: string
  variant: "success" | "warning" | "destructive" | "secondary"
  needsTrust: boolean
  isFailed: boolean
  needsAuth: boolean
} {
  const s = (auth?.status ?? srv.status).toLowerCase()
  if (!srv.enabled || s === "disabled") {
    return {
      label: "disabled",
      variant: "secondary",
      needsTrust: false,
      isFailed: false,
      needsAuth: false,
    }
  }
  if (s === "needstrust" || s === "needs trust" || s === "untrusted") {
    return {
      label: "needs trust",
      variant: "warning",
      needsTrust: true,
      isFailed: false,
      needsAuth: false,
    }
  }
  if (s === "needsauth" || s === "needs auth" || s === "needs_auth") {
    return {
      label: "needs auth",
      variant: "warning",
      needsTrust: false,
      isFailed: false,
      needsAuth: true,
    }
  }
  if (s === "failed" || s === "error") {
    return {
      label: "failed",
      variant: "destructive",
      needsTrust: false,
      isFailed: true,
      needsAuth: false,
    }
  }
  return {
    label: auth?.status || srv.status || "connected",
    variant: "success",
    needsTrust: false,
    isFailed: false,
    needsAuth: false,
  }
}

export function McpServersDialog({
  open,
  servers,
  onClose,
}: McpServersDialogProps) {
  const dispatchAgent = useAgentStore((s) => s.dispatch)
  const [busyServer, setBusyServer] = useState<string | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [authByServer, setAuthByServer] = useState<
    Record<string, McpAuthStatusDto>
  >({})
  const [oauthFlow, setOauthFlow] = useState<{
    server: string
    authorizeUrl: string
    callbackUrl: string
  } | null>(null)
  const [tokenTarget, setTokenTarget] = useState<string | null>(null)
  const [bearerInput, setBearerInput] = useState("")

  useEffect(() => {
    if (!open) return
    let cancelled = false
    void fetchMcpAuthStatus(undefined, true)
      .then((res) => {
        if (cancelled) return
        const map: Record<string, McpAuthStatusDto> = {}
        for (const item of res.servers) {
          map[item.server] = item
        }
        setAuthByServer(map)
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [open])

  if (!open) return null

  const refreshAuthMap = async () => {
    const res = await fetchMcpAuthStatus(undefined, false).catch(() => null)
    if (!res) return
    const map: Record<string, McpAuthStatusDto> = {}
    for (const item of res.servers) {
      map[item.server] = item
    }
    setAuthByServer(map)
  }

  const runMcpAction = async (command: string, target: string) => {
    setBusyServer(target)
    try {
      const text = await executeHostCommand(command)
      if (text) setMessage(text)
      await refreshAuthMap()
    } finally {
      setBusyServer(null)
    }
  }

  const handleStartOauth = async (server: string) => {
    setBusyServer(server)
    setMessage(null)
    setTokenTarget(null)
    try {
      const started = await startMcpOAuth(server)
      setOauthFlow({
        server: started.server,
        authorizeUrl: started.authorizeUrl,
        callbackUrl: started.callbackUrl,
      })
      if (typeof window !== "undefined") {
        window.open(started.authorizeUrl, "_blank", "noopener,noreferrer")
      }
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "OAuth start failed")
    } finally {
      setBusyServer(null)
    }
  }

  const handleCompleteOauth = async (server: string, callbackInput: string) => {
    setBusyServer(server)
    setMessage(null)
    try {
      const res = await completeMcpOAuth({ server, callbackInput })
      dispatchAgent({ type: "updateMcpServers", servers: res.mcpServers })
      setAuthByServer((prev) => ({ ...prev, [server]: res.server }))
      setOauthFlow(null)
      setMessage(`Authenticated "${server}".`)
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "OAuth completion failed")
    } finally {
      setBusyServer(null)
    }
  }

  const handleSaveToken = async (server: string) => {
    const trimmed = bearerInput.trim()
    if (!trimmed) return
    setBusyServer(server)
    setMessage(null)
    try {
      const res = await storeMcpCredentials({
        server,
        bearerToken: trimmed,
        env: {},
      })
      dispatchAgent({ type: "updateMcpServers", servers: res.mcpServers })
      setAuthByServer((prev) => ({ ...prev, [server]: res.server }))
      setTokenTarget(null)
      setBearerInput("")
      setMessage(`Stored credential for "${server}".`)
    } catch (err) {
      setMessage(
        err instanceof Error ? err.message : "Failed to save token credential",
      )
    } finally {
      setBusyServer(null)
    }
  }

  const handleClearAuth = async (server: string) => {
    setBusyServer(server)
    setMessage(null)
    try {
      const res = await clearMcpAuth({ server })
      dispatchAgent({ type: "updateMcpServers", servers: res.mcpServers })
      setAuthByServer((prev) => ({ ...prev, [server]: res.server }))
      if (oauthFlow?.server === server) setOauthFlow(null)
      setMessage(`Cleared credentials for "${server}".`)
    } catch (err) {
      setMessage(
        err instanceof Error ? err.message : "Failed to clear credentials",
      )
    } finally {
      setBusyServer(null)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={Plug01Icon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>MCP Servers</DialogTitle>
          </div>
          <DialogDescription>
            Project .mcp.json servers require explicit SHA-256 trust and valid
            credentials before connecting.
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[60svh] space-y-2.5 overflow-y-auto pr-1 text-xs">
          {servers.length === 0 ? (
            <EmptyPanel
              title="No MCP servers discovered."
              description="Add servers in .mcp.json at the project root or user config."
              className="py-6"
            />
          ) : (
            servers.map((srv) => {
              const auth = authByServer[srv.name]
              const info = serverStatusInfo(srv, auth)
              const busy = busyServer === srv.name
              const tools = auth?.tools?.length ? auth.tools : srv.tools
              const detail = auth?.detail ?? srv.detail
              const isHttp = srv.kind.toLowerCase() === "http"
              return (
                <div
                  key={srv.name}
                  className="border-hairline bg-surface-subtle/60 space-y-2.5 rounded-2xl border p-3.5"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-foreground font-semibold">
                      {srv.name}
                    </span>
                    <Badge variant="outline">{srv.kind}</Badge>
                    <StatusBadge tone={info.variant}>{info.label}</StatusBadge>
                    {auth?.hasToken && (
                      <Badge variant="secondary">
                        token ({auth.storedAuth})
                      </Badge>
                    )}
                    <div className="ml-auto flex flex-wrap items-center gap-1.5">
                      {info.needsTrust && (
                        <Button
                          type="button"
                          size="xs"
                          disabled={busy}
                          onClick={() =>
                            void runMcpAction("/mcp trust", srv.name)
                          }
                        >
                          <HugeiconsIcon
                            icon={ShieldCheckIcon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>Trust</span>
                        </Button>
                      )}
                      {isHttp && srv.enabled && !info.needsTrust && (
                        <Button
                          type="button"
                          size="xs"
                          variant={info.needsAuth ? "default" : "outline"}
                          disabled={busy}
                          onClick={() => void handleStartOauth(srv.name)}
                        >
                          <HugeiconsIcon
                            icon={Key01Icon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>
                            {auth?.hasToken ? "Re-auth" : "Authorize"}
                          </span>
                        </Button>
                      )}
                      {srv.enabled && !info.needsTrust && (
                        <Button
                          type="button"
                          size="xs"
                          variant="outline"
                          disabled={busy}
                          onClick={() => {
                            setOauthFlow(null)
                            setTokenTarget(
                              tokenTarget === srv.name ? null : srv.name,
                            )
                            setBearerInput("")
                          }}
                        >
                          <span>Token</span>
                        </Button>
                      )}
                      {auth?.hasToken && (
                        <Button
                          type="button"
                          size="xs"
                          variant="ghost"
                          disabled={busy}
                          onClick={() => void handleClearAuth(srv.name)}
                        >
                          <HugeiconsIcon
                            icon={Delete02Icon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>Clear auth</span>
                        </Button>
                      )}
                    </div>
                  </div>

                  {detail && !info.needsAuth && (
                    <div
                      className={
                        info.isFailed
                          ? "border-destructive/40 bg-status-error-bg text-destructive text-2xs rounded-xl border px-3 py-2 font-mono"
                          : "text-muted-foreground text-2xs"
                      }
                    >
                      {detail}
                    </div>
                  )}

                  {oauthFlow?.server === srv.name && (
                    <McpOAuthPrompt
                      server={srv.name}
                      authorizeUrl={oauthFlow.authorizeUrl}
                      busy={busy}
                      onComplete={(cb) => handleCompleteOauth(srv.name, cb)}
                      onDismiss={() => setOauthFlow(null)}
                    />
                  )}

                  {tokenTarget === srv.name && (
                    <div className="border-hairline bg-background flex flex-wrap gap-2 rounded-xl border p-2.5">
                      <Input
                        type="password"
                        aria-label={`Bearer token for ${srv.name}`}
                        value={bearerInput}
                        onChange={(e) => setBearerInput(e.target.value)}
                        placeholder="Paste bearer token…"
                        className="min-w-52 flex-1"
                      />
                      <Button
                        type="button"
                        size="sm"
                        disabled={busy || !bearerInput.trim()}
                        onClick={() => void handleSaveToken(srv.name)}
                      >
                        Save
                      </Button>
                      <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        onClick={() => {
                          setTokenTarget(null)
                          setBearerInput("")
                        }}
                      >
                        Cancel
                      </Button>
                    </div>
                  )}

                  {tools.length > 0 && (
                    <div className="flex flex-wrap gap-1">
                      {tools.map((tool) => (
                        <Badge
                          key={tool}
                          variant="secondary"
                          className="text-3xs font-mono"
                        >
                          {tool}
                        </Badge>
                      ))}
                    </div>
                  )}
                </div>
              )
            })
          )}
          {message && (
            <pre className="border-hairline bg-surface text-muted-foreground text-2xs max-h-28 overflow-auto rounded-xl border p-2.5 font-mono">
              {message}
            </pre>
          )}
        </div>

        <DialogFooter className="justify-between">
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={busyServer !== null}
              onClick={() => void runMcpAction("/mcp trust", "__all__")}
            >
              Trust project .mcp.json
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={busyServer !== null}
              onClick={() => void runMcpAction("/mcp reload", "__reload__")}
            >
              <HugeiconsIcon
                icon={RefreshIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Reload</span>
            </Button>
          </div>
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
