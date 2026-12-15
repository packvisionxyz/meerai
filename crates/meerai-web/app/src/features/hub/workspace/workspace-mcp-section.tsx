import { Add01Icon, Delete02Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type {
  StartWorkspaceMcpAuthResponse,
  WorkspaceCatalogDto,
  WorkspaceMcpItemDto,
} from "@/protocol/generated"

import { McpOAuthPrompt } from "@/components/mcp-oauth-prompt.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { WorkspaceMcpFormDialog } from "@/features/hub/modals/workspace-mcp-form-dialog.tsx"
import * as hubApi from "@/transport/hub-api.ts"

export interface WorkspaceMcpSectionProps {
  workspace: string
  servers: ReadonlyArray<WorkspaceMcpItemDto>
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onError: (msg: string) => void
}

export function WorkspaceMcpSection({
  workspace,
  servers,
  onCatalogUpdated,
  onError,
}: WorkspaceMcpSectionProps) {
  const [formState, setFormState] = useState<{
    open: boolean
    server: WorkspaceMcpItemDto | null
  }>({ open: false, server: null })
  const [busyKey, setBusyKey] = useState<string | null>(null)

  const [oauthAttempt, setOauthAttempt] =
    useState<StartWorkspaceMcpAuthResponse | null>(null)

  const [credTarget, setCredTarget] = useState<{
    name: string
    mode: "bearer" | "env"
    envKeys: string[]
  } | null>(null)
  const [bearerToken, setBearerToken] = useState("")
  const [envValues, setEnvValues] = useState<Record<string, string>>({})

  useEffect(() => {
    if (!oauthAttempt) return
    const current = servers.find((s) => s.name === oauthAttempt.name)
    if (current?.auth_status === "authenticated") {
      setOauthAttempt(null)
    }
  }, [servers, oauthAttempt])

  const startCreate = () => {
    setFormState({ open: true, server: null })
  }

  const startEdit = (m: WorkspaceMcpItemDto) => {
    setFormState({ open: true, server: m })
  }

  const handleStartOauth = (serverName: string) => {
    if (busyKey) return
    setBusyKey(`oauth:${serverName}`)
    setCredTarget(null)
    void hubApi
      .startWorkspaceMcpAuth({ workspace, name: serverName })
      .then((res) => {
        setOauthAttempt(res)
        if (typeof window !== "undefined") {
          window.open(res.authorize_url, "_blank", "noopener,noreferrer")
        }
      })
      .catch((err) =>
        onError(err instanceof Error ? err.message : "OAuth start failed"),
      )
      .finally(() => setBusyKey(null))
  }

  const handleCompleteOauth = (callbackInput: string) => {
    if (!oauthAttempt || !callbackInput.trim() || busyKey) return
    setBusyKey(`complete:${oauthAttempt.name}`)
    void hubApi
      .completeWorkspaceMcpAuth({
        workspace,
        name: oauthAttempt.name,
        callback_input: callbackInput.trim(),
      })
      .then((cat) => {
        onCatalogUpdated(cat)
        setOauthAttempt(null)
      })
      .catch((err) =>
        onError(err instanceof Error ? err.message : "OAuth completion failed"),
      )
      .finally(() => setBusyKey(null))
  }

  const handleSaveCredentials = () => {
    if (!credTarget || busyKey) return
    setBusyKey(`creds:${credTarget.name}`)
    const payload =
      credTarget.mode === "bearer"
        ? {
            workspace,
            name: credTarget.name,
            bearer_token: bearerToken.trim(),
            env_values: {},
          }
        : {
            workspace,
            name: credTarget.name,
            bearer_token: null,
            env_values: envValues,
          }
    void hubApi
      .saveWorkspaceMcpCredentials(payload)
      .then((cat) => {
        onCatalogUpdated(cat)
        setCredTarget(null)
        setBearerToken("")
        setEnvValues({})
      })
      .catch((err) =>
        onError(
          err instanceof Error ? err.message : "Failed to save credentials",
        ),
      )
      .finally(() => setBusyKey(null))
  }

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-muted-foreground text-2xs">
          {servers.length === 0
            ? "No MCP servers configured."
            : `${servers.length} MCP server${servers.length === 1 ? "" : "s"}`}
        </span>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={busyKey !== null}
          onClick={startCreate}
        >
          <HugeiconsIcon
            icon={Add01Icon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
          <span>Add MCP server</span>
        </Button>
      </div>

      {servers.length > 0 && (
        <div className="divide-border/60 border-hairline divide-y border-y">
          {servers.map((m) => {
            const isHttp = m.transport === "http"
            const showOauthButton =
              isHttp &&
              (m.auth_kind === "oauth" ||
                m.auth_status === "needs_auth" ||
                m.auth_kind === "none")
            const showTokenButton =
              isHttp &&
              (m.auth_kind === "bearer" ||
                m.auth_status === "needs_auth" ||
                m.auth_kind === "none")
            const showEnvButton = m.auth_kind === "env"
            const isAuthed = m.auth_status === "authenticated"
            const activeOauth =
              oauthAttempt?.name === m.name && !isAuthed ? oauthAttempt : null
            const activeCred = credTarget?.name === m.name ? credTarget : null
            const endpointSummary =
              m.url ??
              (m.command ? [m.command, ...m.args].join(" ") : undefined)

            return (
              <div key={m.name} className="space-y-2 py-2.5">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-foreground font-medium">{m.name}</span>
                  <Badge variant="outline">{m.transport}</Badge>
                  {m.auth_kind !== "none" && (
                    <Badge variant="secondary">{m.auth_kind}</Badge>
                  )}
                  <StatusBadge
                    tone={
                      m.auth_status === "failed"
                        ? "destructive"
                        : m.auth_status === "needs_auth"
                          ? "warning"
                          : "success"
                    }
                  >
                    {m.auth_status}
                  </StatusBadge>
                  {m.tools.length > 0 && (
                    <span className="text-faint text-2xs font-mono">
                      {m.tools.length} tools
                    </span>
                  )}

                  <div className="ml-auto flex flex-wrap items-center gap-1.5">
                    {showOauthButton && (
                      <Button
                        type="button"
                        size="xs"
                        variant={
                          m.auth_status === "needs_auth" ? "default" : "outline"
                        }
                        disabled={busyKey !== null}
                        onClick={() => handleStartOauth(m.name)}
                      >
                        {isAuthed ? "Re-auth" : "Authorize"}
                      </Button>
                    )}
                    {showTokenButton && (
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        disabled={busyKey !== null}
                        onClick={() => {
                          setOauthAttempt(null)
                          setBearerToken("")
                          setCredTarget({
                            name: m.name,
                            mode: "bearer",
                            envKeys: [],
                          })
                        }}
                      >
                        Token
                      </Button>
                    )}
                    {showEnvButton && (
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        disabled={busyKey !== null}
                        onClick={() => {
                          setOauthAttempt(null)
                          setEnvValues({})
                          setCredTarget({
                            name: m.name,
                            mode: "env",
                            envKeys: m.auth_env_keys,
                          })
                        }}
                      >
                        Credentials
                      </Button>
                    )}
                    {isAuthed && (
                      <Button
                        type="button"
                        size="xs"
                        variant="ghost"
                        disabled={busyKey !== null}
                        onClick={() => {
                          setBusyKey(`clear:${m.name}`)
                          void hubApi
                            .clearWorkspaceMcpAuth({
                              workspace,
                              name: m.name,
                            })
                            .then(onCatalogUpdated)
                            .catch((err) =>
                              onError(
                                err instanceof Error
                                  ? err.message
                                  : "Failed to clear MCP credentials",
                              ),
                            )
                            .finally(() => setBusyKey(null))
                        }}
                      >
                        Clear auth
                      </Button>
                    )}
                    <Button
                      type="button"
                      size="xs"
                      variant="ghost"
                      disabled={busyKey !== null}
                      onClick={() => startEdit(m)}
                    >
                      Edit
                    </Button>
                    <Switch
                      aria-label={`Toggle MCP server ${m.name}`}
                      checked={m.enabled}
                      onCheckedChange={(enabled) =>
                        void hubApi
                          .toggleWorkspaceMcp({
                            workspace,
                            name: m.name,
                            enabled,
                          })
                          .then(onCatalogUpdated)
                          .catch((err) =>
                            onError(
                              err instanceof Error
                                ? err.message
                                : "Failed to toggle MCP server",
                            ),
                          )
                      }
                    />
                    <Button
                      type="button"
                      size="icon-xs"
                      variant="ghost"
                      aria-label={`Delete MCP ${m.name}`}
                      onClick={() =>
                        void hubApi
                          .deleteWorkspaceMcp({
                            workspace,
                            name: m.name,
                          })
                          .then(onCatalogUpdated)
                          .catch((err) =>
                            onError(
                              err instanceof Error
                                ? err.message
                                : "Failed to delete MCP server",
                            ),
                          )
                      }
                    >
                      <HugeiconsIcon
                        icon={Delete02Icon}
                        strokeWidth={2}
                        className="text-destructive size-3.5"
                        aria-hidden="true"
                      />
                    </Button>
                  </div>
                </div>

                {endpointSummary && (
                  <p className="text-muted-foreground text-2xs truncate font-mono">
                    {endpointSummary}
                  </p>
                )}

                {m.auth_detail && m.auth_status !== "needs_auth" && (
                  <p className="text-destructive text-2xs font-mono">
                    {m.auth_detail}
                  </p>
                )}

                {activeOauth && (
                  <McpOAuthPrompt
                    server={m.name}
                    authorizeUrl={activeOauth.authorize_url}
                    busy={busyKey !== null}
                    onComplete={handleCompleteOauth}
                    onDismiss={() => setOauthAttempt(null)}
                  />
                )}

                {activeCred && (
                  <div className="border-hairline bg-surface-subtle space-y-2 rounded-xl border p-3">
                    {activeCred.mode === "bearer" ? (
                      <div className="flex flex-wrap gap-2">
                        <Input
                          type="password"
                          aria-label={`Bearer token for ${m.name}`}
                          value={bearerToken}
                          onChange={(e) => setBearerToken(e.target.value)}
                          placeholder="Bearer token…"
                          className="min-w-52 flex-1"
                        />
                        <Button
                          type="button"
                          size="sm"
                          disabled={busyKey !== null || !bearerToken.trim()}
                          onClick={handleSaveCredentials}
                        >
                          Save token
                        </Button>
                        <Button
                          type="button"
                          size="sm"
                          variant="ghost"
                          onClick={() => setCredTarget(null)}
                        >
                          Cancel
                        </Button>
                      </div>
                    ) : (
                      <div className="space-y-2">
                        {activeCred.envKeys.map((key) => (
                          <Input
                            key={key}
                            type="password"
                            aria-label={`${key} for ${m.name}`}
                            value={envValues[key] ?? ""}
                            onChange={(e) =>
                              setEnvValues((prev) => ({
                                ...prev,
                                [key]: e.target.value,
                              }))
                            }
                            placeholder={key}
                          />
                        ))}
                        <div className="flex gap-2">
                          <Button
                            type="button"
                            size="sm"
                            disabled={busyKey !== null}
                            onClick={handleSaveCredentials}
                          >
                            Save credentials
                          </Button>
                          <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            onClick={() => setCredTarget(null)}
                          >
                            Cancel
                          </Button>
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )
          })}
        </div>
      )}
      <WorkspaceMcpFormDialog
        open={formState.open}
        workspace={workspace}
        editingServer={formState.server}
        onSaved={onCatalogUpdated}
        onClose={() => setFormState({ open: false, server: null })}
      />
    </div>
  )
}
