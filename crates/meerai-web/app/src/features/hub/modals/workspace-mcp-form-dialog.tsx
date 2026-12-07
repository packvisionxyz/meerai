import { useEffect, useState } from "react"

import type {
  WorkspaceCatalogDto,
  WorkspaceMcpAuthKind,
  WorkspaceMcpItemDto,
} from "@/protocol/generated"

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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import * as hubApi from "@/transport/hub-api.ts"

export interface WorkspaceMcpFormDialogProps {
  open: boolean
  workspace: string
  editingServer: WorkspaceMcpItemDto | null
  onSaved: (catalog: WorkspaceCatalogDto) => void
  onClose: () => void
}

function splitList(raw: string): string[] {
  return raw
    .split(/[\s,]+/)
    .map((s) => s.trim())
    .filter(Boolean)
}

export function WorkspaceMcpFormDialog({
  open,
  workspace,
  editingServer,
  onSaved,
  onClose,
}: WorkspaceMcpFormDialogProps) {
  const [mcpName, setMcpName] = useState("")
  const [mcpCmdOrUrl, setMcpCmdOrUrl] = useState("")
  const [authKind, setAuthKind] = useState<WorkspaceMcpAuthKind>("none")
  const [authHeader, setAuthHeader] = useState("")
  const [authEnvKeys, setAuthEnvKeys] = useState("")
  const [oauthClientId, setOauthClientId] = useState("")
  const [oauthRedirectUri, setOauthRedirectUri] = useState("")
  const [oauthScopes, setOauthScopes] = useState("")
  const [oauthAuthUrl, setOauthAuthUrl] = useState("")
  const [oauthTokenUrl, setOauthTokenUrl] = useState("")
  const [readOnly, setReadOnly] = useState(false)
  const [timeoutMs, setTimeoutMs] = useState("30000")
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setError(null)
    if (editingServer) {
      setMcpName(editingServer.name)
      setMcpCmdOrUrl(
        editingServer.transport === "http"
          ? (editingServer.url ?? "")
          : [editingServer.command ?? "", ...editingServer.args]
              .filter(Boolean)
              .join(" "),
      )
      setAuthKind(editingServer.auth_kind)
      setAuthHeader(editingServer.auth_header ?? "")
      setAuthEnvKeys(editingServer.auth_env_keys.join(", "))
      setOauthClientId(editingServer.oauth_client_id ?? "")
      setOauthRedirectUri(editingServer.oauth_redirect_uri ?? "")
      setOauthScopes(editingServer.oauth_scopes.join(" "))
      setOauthAuthUrl(editingServer.oauth_authorization_url ?? "")
      setOauthTokenUrl(editingServer.oauth_token_url ?? "")
      setReadOnly(editingServer.read_only)
      setTimeoutMs(String(editingServer.timeout_ms))
    } else {
      setMcpName("")
      setMcpCmdOrUrl("")
      setAuthKind("none")
      setAuthHeader("")
      setAuthEnvKeys("")
      setOauthClientId("")
      setOauthRedirectUri("")
      setOauthScopes("")
      setOauthAuthUrl("")
      setOauthTokenUrl("")
      setReadOnly(false)
      setTimeoutMs("30000")
    }
  }, [open, editingServer])

  if (!open) return null

  const handleSubmit = async () => {
    const raw = mcpCmdOrUrl.trim()
    const name = mcpName.trim()
    if (!name || !raw || submitting) return
    const isUrl = /^https?:\/\//i.test(raw)
    const parts = raw.split(/\s+/)
    const parsedTimeout = Number(timeoutMs.trim())
    const effectiveTimeout =
      Number.isFinite(parsedTimeout) && parsedTimeout > 0
        ? Math.round(parsedTimeout)
        : (editingServer?.timeout_ms ?? 30000)

    setSubmitting(true)
    setError(null)
    try {
      const cat = await hubApi.upsertWorkspaceMcp({
        workspace,
        name,
        transport: isUrl ? "http" : "stdio",
        command: isUrl ? null : parts[0],
        args: isUrl ? [] : parts.slice(1),
        env: {},
        cwd: null,
        url: isUrl ? raw : null,
        headers: {},
        enabled: editingServer?.enabled ?? true,
        read_only: readOnly,
        timeout_ms: effectiveTimeout,
        auth_kind: authKind,
        auth_header: authKind === "bearer" ? authHeader.trim() || null : null,
        auth_env_keys: authKind === "env" ? splitList(authEnvKeys) : [],
        oauth_client_id:
          authKind === "oauth" ? oauthClientId.trim() || null : null,
        oauth_redirect_uri:
          authKind === "oauth" ? oauthRedirectUri.trim() || null : null,
        oauth_scopes: authKind === "oauth" ? splitList(oauthScopes) : [],
        oauth_authorization_url:
          authKind === "oauth" ? oauthAuthUrl.trim() || null : null,
        oauth_token_url:
          authKind === "oauth" ? oauthTokenUrl.trim() || null : null,
      })
      onSaved(cat)
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save MCP server")
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <DialogTitle>
            {editingServer ? `Edit "${editingServer.name}"` : "Add MCP Server"}
          </DialogTitle>
          <DialogDescription>
            Configure a stdio command or remote HTTP MCP endpoint and its
            authentication settings.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <div className="space-y-1">
              <label
                htmlFor="mcp-form-id"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Server ID
              </label>
              <Input
                id="mcp-form-id"
                aria-label="MCP server ID"
                value={mcpName}
                disabled={Boolean(editingServer)}
                onChange={(e) => setMcpName(e.target.value)}
                placeholder="server-id"
                className="font-mono"
              />
            </div>

            <div className="space-y-1">
              <label
                htmlFor="mcp-form-auth-kind"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Authentication
              </label>
              <Select
                value={authKind}
                onValueChange={(v) => {
                  if (v) setAuthKind(v as WorkspaceMcpAuthKind)
                }}
              >
                <SelectTrigger
                  id="mcp-form-auth-kind"
                  aria-label="MCP auth kind"
                  className="w-full"
                >
                  <SelectValue>
                    {authKind === "none"
                      ? "No auth"
                      : authKind === "oauth"
                        ? "OAuth 2.1"
                        : authKind === "bearer"
                          ? "Bearer"
                          : "Env vars"}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value="none">No auth</SelectItem>
                  <SelectItem value="oauth">OAuth 2.1</SelectItem>
                  <SelectItem value="bearer">Bearer</SelectItem>
                  <SelectItem value="env">Env vars</SelectItem>
                </SelectContent>
              </Select>
            </div>
          </div>

          <div className="space-y-1">
            <label
              htmlFor="mcp-form-target"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Command or URL
            </label>
            <Input
              id="mcp-form-target"
              aria-label="MCP command or URL"
              value={mcpCmdOrUrl}
              onChange={(e) => setMcpCmdOrUrl(e.target.value)}
              placeholder="Command or https://..."
              className="font-mono"
            />
          </div>

          {authKind === "oauth" && (
            <div className="border-border/60 bg-surface-subtle/50 space-y-2.5 rounded-xl border p-3">
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                <div className="space-y-1">
                  <label
                    htmlFor="mcp-form-oauth-client-id"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Client ID
                  </label>
                  <Input
                    id="mcp-form-oauth-client-id"
                    aria-label="OAuth client ID"
                    value={oauthClientId}
                    onChange={(e) => setOauthClientId(e.target.value)}
                    placeholder="Optional (auto via DCR)"
                    className="font-mono"
                  />
                </div>
                <div className="space-y-1">
                  <label
                    htmlFor="mcp-form-oauth-scopes"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Scopes
                  </label>
                  <Input
                    id="mcp-form-oauth-scopes"
                    aria-label="OAuth scopes"
                    value={oauthScopes}
                    onChange={(e) => setOauthScopes(e.target.value)}
                    placeholder="Optional (auto from server)"
                  />
                </div>
                <div className="space-y-1">
                  <label
                    htmlFor="mcp-form-oauth-auth-url"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Authorization URL
                  </label>
                  <Input
                    id="mcp-form-oauth-auth-url"
                    aria-label="OAuth authorization URL"
                    value={oauthAuthUrl}
                    onChange={(e) => setOauthAuthUrl(e.target.value)}
                    placeholder="Optional override"
                  />
                </div>
                <div className="space-y-1">
                  <label
                    htmlFor="mcp-form-oauth-token-url"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Token URL
                  </label>
                  <Input
                    id="mcp-form-oauth-token-url"
                    aria-label="OAuth token URL"
                    value={oauthTokenUrl}
                    onChange={(e) => setOauthTokenUrl(e.target.value)}
                    placeholder="Optional override"
                  />
                </div>
              </div>
              <div className="space-y-1">
                <label
                  htmlFor="mcp-form-oauth-redirect-uri"
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Redirect URI
                </label>
                <Input
                  id="mcp-form-oauth-redirect-uri"
                  aria-label="OAuth redirect URI"
                  value={oauthRedirectUri}
                  onChange={(e) => setOauthRedirectUri(e.target.value)}
                  placeholder="Optional (e.g. http://localhost:8765/oauth/callback)"
                  className="font-mono"
                />
              </div>
            </div>
          )}

          {authKind === "bearer" && (
            <div className="space-y-1">
              <label
                htmlFor="mcp-form-bearer-header"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Bearer header name
              </label>
              <Input
                id="mcp-form-bearer-header"
                aria-label="Bearer header name"
                value={authHeader}
                onChange={(e) => setAuthHeader(e.target.value)}
                placeholder="Header name (default Authorization)"
              />
            </div>
          )}

          {authKind === "env" && (
            <div className="space-y-1">
              <label
                htmlFor="mcp-form-env-keys"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Environment variable keys
              </label>
              <Input
                id="mcp-form-env-keys"
                aria-label="Auth env variable keys"
                value={authEnvKeys}
                onChange={(e) => setAuthEnvKeys(e.target.value)}
                placeholder="Comma separated, e.g. API_KEY"
                className="font-mono"
              />
            </div>
          )}

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 sm:items-end">
            <div className="space-y-1">
              <label
                htmlFor="mcp-form-timeout"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Timeout (ms)
              </label>
              <Input
                id="mcp-form-timeout"
                aria-label="MCP timeout ms"
                value={timeoutMs}
                onChange={(e) => setTimeoutMs(e.target.value)}
                placeholder="30000"
                className="font-mono"
              />
            </div>
            <label
              htmlFor="mcp-form-read-only"
              className="border-border/60 flex h-8 cursor-pointer items-center justify-between gap-3 rounded-xl border px-3"
            >
              <span>Read-only tools only</span>
              <Switch
                id="mcp-form-read-only"
                checked={readOnly}
                onCheckedChange={setReadOnly}
              />
            </label>
          </div>

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={onClose}
            disabled={submitting}
          >
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={submitting || !mcpName.trim() || !mcpCmdOrUrl.trim()}
            onClick={() => void handleSubmit()}
          >
            {submitting ? "Saving…" : editingServer ? "Save" : "Add"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
