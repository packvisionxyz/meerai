import {
  Add01Icon,
  Delete02Icon,
  FileCodeIcon,
  FolderOpenIcon,
  LockIcon,
  PlayIcon,
  SentIcon,
  ShieldCheckIcon,
  SquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type ReactNode, useEffect, useState } from "react"

import type {
  HubCostWindow,
  HubDirPermissionDto,
  HubWorkspaceLinkDto,
  NetworkAccessMode,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { BlueprintExportDialog } from "@/features/hub/flow/blueprint-export-dialog.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import { DirBrowserDialog } from "@/features/hub/modals/dir-browser-dialog.tsx"
import * as hubApi from "@/transport/hub-api.ts"

const EMPTY_VALUE = "__default__"

type WorkspaceSection = "general" | "integrations" | "extensions" | "access"

export interface HubWorkspaceViewProps {
  workspace: WorkspaceOverviewDto
  allWorkspaces: ReadonlyArray<WorkspaceOverviewDto>
  catalog: WorkspaceCatalogDto | null
  links: ReadonlyArray<HubWorkspaceLinkDto>
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onOpenTrust: () => void
  onRefresh: () => void
  onError: (msg: string) => void
}

function SettingsRow({
  title,
  description,
  children,
}: {
  title: string
  description: string
  children: ReactNode
}) {
  return (
    <div className="grid grid-cols-1 gap-4 py-5 md:grid-cols-[220px_1fr]">
      <div>
        <h3 className="text-foreground text-xs font-semibold">{title}</h3>
        <p className="text-muted-foreground text-2xs mt-0.5 leading-relaxed">
          {description}
        </p>
      </div>
      <div className="min-w-0 space-y-3">{children}</div>
    </div>
  )
}

function FieldLabel({
  label,
  children,
  className,
}: {
  label: string
  children: ReactNode
  className?: string
}) {
  return (
    <label
      className={className ? `block space-y-1 ${className}` : "block space-y-1"}
    >
      <span className="text-muted-foreground text-2xs block font-medium">
        {label}
      </span>
      {children}
    </label>
  )
}

export function HubWorkspaceView({
  workspace,
  allWorkspaces,
  catalog,
  links,
  onCatalogUpdated,
  onOpenTrust,
  onRefresh,
  onError,
}: HubWorkspaceViewProps) {
  const wsPath = workspace.workspace
  const [section, setSection] = useState<WorkspaceSection>("general")
  const [provider, setProvider] = useState(catalog?.default_provider ?? "")
  const [model, setModel] = useState(catalog?.default_model ?? "")
  const [maxCost, setMaxCost] = useState(
    catalog?.max_cost_usd != null ? String(catalog.max_cost_usd) : "",
  )
  const [costWindow, setCostWindow] = useState<HubCostWindow>(
    catalog?.cost_window ?? "daily",
  )
  const [networkMode, setNetworkMode] = useState<NetworkAccessMode>(
    catalog?.network_policy?.mode ?? "allowlist",
  )
  const [mcpName, setMcpName] = useState("")
  const [mcpCmdOrUrl, setMcpCmdOrUrl] = useState("")
  const [envKey, setEnvKey] = useState("")
  const [envValue, setEnvValue] = useState("")
  const [envSecret, setEnvSecret] = useState(true)
  const [tgEnabled, setTgEnabled] = useState(catalog?.telegram.enabled ?? false)
  const [tgChatId, setTgChatId] = useState(
    catalog?.telegram.chat_id ? String(catalog.telegram.chat_id) : "0",
  )
  const [tgBotToken, setTgBotToken] = useState("")
  const [subName, setSubName] = useState("")
  const [subPrompt, setSubPrompt] = useState("")
  const [toolId, setToolId] = useState("")
  const [toolCmd, setToolCmd] = useState("")
  const [dirInput, setDirInput] = useState("")
  const [dirPerm, setDirPerm] = useState<HubDirPermissionDto>("read")
  const [browseDir, setBrowseDir] = useState(false)
  const [exportOpen, setExportOpen] = useState(false)
  const [linkTarget, setLinkTarget] = useState("")
  const [confirmAction, setConfirmAction] = useState<"reset" | "delete" | null>(
    null,
  )
  const [statusNote, setStatusNote] = useState<string | null>(null)

  useEffect(() => {
    if (!catalog) {
      void hubApi
        .fetchWorkspaceCatalog(wsPath)
        .then(onCatalogUpdated)
        .catch(() => {})
      return
    }
    setProvider(catalog.default_provider ?? "")
    setModel(catalog.default_model ?? "")
    setMaxCost(catalog.max_cost_usd != null ? String(catalog.max_cost_usd) : "")
    setCostWindow(catalog.cost_window)
    setNetworkMode(catalog.network_policy?.mode ?? "allowlist")
    setTgEnabled(catalog.telegram.enabled)
    setTgChatId(String(catalog.telegram.chat_id || 0))
  }, [wsPath, catalog, onCatalogUpdated])

  const wsLinks = links.filter(
    (l) => l.from_workspace === wsPath || l.to_workspace === wsPath,
  )
  const otherWorkspaces = allWorkspaces.filter((w) => w.workspace !== wsPath)

  return (
    <>
      <HubPage
        title="Workspace Settings"
        description={<span className="text-faint font-mono">{wsPath}</span>}
        actions={
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={onOpenTrust}
          >
            <HugeiconsIcon
              icon={ShieldCheckIcon}
              strokeWidth={2}
              className="text-primary size-3.5"
              aria-hidden="true"
            />
            <span>Trust review</span>
          </Button>
        }
      >
        <SegmentedControl
          ariaLabel="Workspace settings sections"
          size="sm"
          value={section}
          onChange={setSection}
          options={[
            { value: "general", label: "General" },
            { value: "integrations", label: "Integrations" },
            { value: "extensions", label: "Extensions" },
            { value: "access", label: "Access" },
          ]}
        />

        {statusNote && (
          <div className="border-border bg-surface-subtle text-foreground rounded-xl border px-3.5 py-2.5">
            {statusNote}
          </div>
        )}

        {section === "general" && (
          <div className="divide-border/60 divide-y">
            <SettingsRow
              title="Model defaults & blueprint"
              description="Default provider and model inherited by Hub agents, plus YAML blueprint sync."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <FieldLabel label="Provider">
                  <Input
                    value={provider}
                    onChange={(e) => setProvider(e.target.value)}
                    placeholder="anthropic"
                  />
                </FieldLabel>
                <FieldLabel label="Model">
                  <Input
                    value={model}
                    onChange={(e) => setModel(e.target.value)}
                    placeholder="claude-sonnet-4"
                  />
                </FieldLabel>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button
                  type="button"
                  size="sm"
                  onClick={() =>
                    void hubApi
                      .updateWorkspaceModels({
                        workspace: wsPath,
                        default_provider: provider.trim() || null,
                        default_model: model.trim() || null,
                        default_effort: catalog?.default_effort ?? null,
                        default_temperature:
                          catalog?.default_temperature ?? null,
                        apply_to_agents: false,
                      })
                      .then(onCatalogUpdated)
                      .catch((e) =>
                        onError(
                          e instanceof Error
                            ? e.message
                            : "Model update failed",
                        ),
                      )
                  }
                >
                  Save defaults
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() =>
                    void hubApi
                      .importBlueprint({ workspace: wsPath })
                      .then((r) => {
                        setStatusNote(
                          `Blueprint imported (${r.workers_created} created, ${r.workers_updated} updated).`,
                        )
                        onRefresh()
                      })
                      .catch((e) =>
                        onError(
                          e instanceof Error
                            ? e.message
                            : "Blueprint import failed",
                        ),
                      )
                  }
                >
                  <HugeiconsIcon
                    icon={FileCodeIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Import blueprint</span>
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() => setExportOpen(true)}
                >
                  <HugeiconsIcon
                    icon={FileCodeIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Export blueprint</span>
                </Button>
              </div>
            </SettingsRow>

            <SettingsRow
              title="Budget & network policy"
              description="Workspace cost ceiling and outbound network mode."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_140px_auto] sm:items-end">
                <FieldLabel label="Max USD budget">
                  <Input
                    value={maxCost}
                    onChange={(e) => setMaxCost(e.target.value)}
                    placeholder="Unlimited"
                  />
                </FieldLabel>
                <FieldLabel label="Window">
                  <Select
                    value={costWindow}
                    onValueChange={(v) => {
                      if (v) setCostWindow(v as HubCostWindow)
                    }}
                  >
                    <SelectTrigger aria-label="Cost window" className="w-full">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent alignItemWithTrigger={false}>
                      <SelectItem value="daily">daily</SelectItem>
                      <SelectItem value="monthly">monthly</SelectItem>
                      <SelectItem value="lifetime">lifetime</SelectItem>
                    </SelectContent>
                  </Select>
                </FieldLabel>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() =>
                    void hubApi
                      .updateWorkspaceBudget({
                        workspace: wsPath,
                        max_cost_usd: maxCost.trim()
                          ? Number(maxCost.trim())
                          : null,
                        cost_window: costWindow,
                      })
                      .then(onCatalogUpdated)
                  }
                >
                  Save budget
                </Button>
              </div>

              <FieldLabel label="Network access">
                <Select
                  value={networkMode}
                  items={{
                    deny: "network: deny",
                    allowlist: "network: allowlist",
                    allow_all: "network: allow_all",
                  }}
                  onValueChange={(v) => {
                    if (!v) return
                    const mode = v as NetworkAccessMode
                    setNetworkMode(mode)
                    void hubApi
                      .updateWorkspaceNetwork({
                        workspace: wsPath,
                        network_policy: {
                          mode,
                          allowlist: catalog?.network_policy?.allowlist ?? [],
                        },
                      })
                      .then(onCatalogUpdated)
                  }}
                >
                  <SelectTrigger
                    aria-label="Network policy"
                    className="w-full sm:w-64"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value="deny">network: deny</SelectItem>
                    <SelectItem value="allowlist">
                      network: allowlist
                    </SelectItem>
                    <SelectItem value="allow_all">
                      network: allow_all
                    </SelectItem>
                  </SelectContent>
                </Select>
              </FieldLabel>
            </SettingsRow>

            <SettingsRow
              title="Lifecycle & danger zone"
              description="Start, stop, unregister, or reset Hub records for this workspace."
            >
              <div className="flex flex-wrap gap-2">
                <Button
                  type="button"
                  size="sm"
                  onClick={() =>
                    void hubApi.startWorkspace(wsPath).then(onRefresh)
                  }
                >
                  <HugeiconsIcon
                    icon={PlayIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Start</span>
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() =>
                    void hubApi.stopWorkspace(wsPath).then(onRefresh)
                  }
                >
                  <HugeiconsIcon
                    icon={SquareIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Stop</span>
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() =>
                    void hubApi.removeWorkspace(wsPath).then(onRefresh)
                  }
                >
                  Unregister
                </Button>
              </div>

              <div className="border-destructive/40 bg-status-error-bg/40 flex flex-wrap items-center justify-between gap-3 rounded-xl border p-3.5">
                <div className="space-y-0.5">
                  <div className="text-destructive font-semibold">
                    Destructive actions
                  </div>
                  <p className="text-muted-foreground text-2xs">
                    Repository files on disk are preserved.
                  </p>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button
                    type="button"
                    size="sm"
                    variant="destructive"
                    onClick={() => setConfirmAction("reset")}
                  >
                    Reset state
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="destructive"
                    onClick={() => setConfirmAction("delete")}
                  >
                    Delete from Hub
                  </Button>
                </div>
              </div>
            </SettingsRow>
          </div>
        )}

        {section === "integrations" && (
          <div className="divide-border/60 divide-y">
            <SettingsRow
              title="MCP servers"
              description="Manage stdio or HTTP MCP servers attached to this workspace."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[160px_1fr_auto]">
                <Input
                  aria-label="MCP server ID"
                  value={mcpName}
                  onChange={(e) => setMcpName(e.target.value)}
                  placeholder="server-id"
                />
                <Input
                  aria-label="MCP command or URL"
                  value={mcpCmdOrUrl}
                  onChange={(e) => setMcpCmdOrUrl(e.target.value)}
                  placeholder="Command or https://..."
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={!mcpName.trim() || !mcpCmdOrUrl.trim()}
                  onClick={() => {
                    const raw = mcpCmdOrUrl.trim()
                    const isUrl = /^https?:\/\//i.test(raw)
                    const parts = raw.split(/\s+/)
                    void hubApi
                      .upsertWorkspaceMcp({
                        workspace: wsPath,
                        name: mcpName.trim(),
                        transport: isUrl ? "http" : "stdio",
                        command: isUrl ? null : parts[0],
                        args: isUrl ? [] : parts.slice(1),
                        env: {},
                        cwd: null,
                        url: isUrl ? raw : null,
                        headers: {},
                        enabled: true,
                        read_only: false,
                        timeout_ms: 30000,
                        auth_kind: "none",
                        auth_header: null,
                        auth_env_keys: [],
                        oauth_client_id: null,
                        oauth_scopes: [],
                        oauth_authorization_url: null,
                        oauth_token_url: null,
                      })
                      .then((cat) => {
                        onCatalogUpdated(cat)
                        setMcpName("")
                        setMcpCmdOrUrl("")
                      })
                  }}
                >
                  Add
                </Button>
              </div>

              {(catalog?.mcp_servers ?? []).length > 0 && (
                <div className="divide-border/60 border-border/60 divide-y border-y">
                  {(catalog?.mcp_servers ?? []).map((m) => (
                    <div key={m.name} className="space-y-1 py-2.5">
                      <div className="flex items-center gap-2">
                        <span className="text-foreground font-medium">
                          {m.name}
                        </span>
                        <Badge variant="outline">{m.transport}</Badge>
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
                        <div className="ml-auto flex items-center gap-2">
                          <Switch
                            aria-label={`Toggle MCP server ${m.name}`}
                            checked={m.enabled}
                            onCheckedChange={(enabled) =>
                              void hubApi
                                .toggleWorkspaceMcp({
                                  workspace: wsPath,
                                  name: m.name,
                                  enabled,
                                })
                                .then(onCatalogUpdated)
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
                                  workspace: wsPath,
                                  name: m.name,
                                })
                                .then(onCatalogUpdated)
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
                      {m.auth_detail && (
                        <p className="text-destructive text-2xs font-mono">
                          {m.auth_detail}
                        </p>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </SettingsRow>

            <SettingsRow
              title="Telegram bridge"
              description="Route approvals, alerts, and remote chat through a Telegram bot."
            >
              <div className="flex items-center justify-between gap-2">
                <label
                  htmlFor="ws-telegram-enabled"
                  className="flex cursor-pointer items-center gap-2"
                >
                  <Switch
                    id="ws-telegram-enabled"
                    checked={tgEnabled}
                    onCheckedChange={setTgEnabled}
                  />
                  <span className="text-foreground font-medium">
                    Enable bridge polling
                  </span>
                </label>
                {catalog?.telegram.token_stored && (
                  <StatusBadge tone="success">token set</StatusBadge>
                )}
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <FieldLabel label="Chat ID">
                  <Input
                    value={tgChatId}
                    onChange={(e) => setTgChatId(e.target.value)}
                    placeholder="0"
                  />
                </FieldLabel>
                <FieldLabel label="Bot token">
                  <Input
                    type="password"
                    value={tgBotToken}
                    onChange={(e) => setTgBotToken(e.target.value)}
                    placeholder="Leave blank to keep"
                  />
                </FieldLabel>
              </div>

              <div className="flex flex-wrap gap-2">
                <Button
                  type="button"
                  size="sm"
                  onClick={() =>
                    void hubApi
                      .saveWorkspaceTelegram({
                        workspace: wsPath,
                        enabled: tgEnabled,
                        chat_id: Number(tgChatId) || 0,
                        allowed_user_ids:
                          catalog?.telegram.allowed_user_ids ?? [],
                        bot_token: tgBotToken.trim() || null,
                        token_env: catalog?.telegram.token_env ?? null,
                        api_base_url: catalog?.telegram.api_base_url ?? null,
                        notify_approvals: true,
                        notify_permissions: true,
                        notify_questions: true,
                        notify_failures: true,
                        notify_completions: true,
                        allow_chat: true,
                        poll_timeout_secs: 25,
                      })
                      .then((cat) => {
                        setTgBotToken("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  Save Telegram
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() =>
                    void hubApi
                      .testWorkspaceTelegram({ workspace: wsPath })
                      .then((res) =>
                        setStatusNote(
                          res.ok
                            ? `Telegram OK (@${res.bot_username ?? "bot"})`
                            : `Telegram test failed: ${res.error ?? "unknown"}`,
                        ),
                      )
                  }
                >
                  <HugeiconsIcon
                    icon={SentIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Test</span>
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  onClick={() =>
                    void hubApi
                      .clearWorkspaceTelegramToken({ workspace: wsPath })
                      .then(onCatalogUpdated)
                  }
                >
                  Clear token
                </Button>
              </div>
            </SettingsRow>
          </div>
        )}

        {section === "extensions" && (
          <div className="divide-border/60 divide-y">
            <SettingsRow
              title="Subagents"
              description="Define reusable workspace subagent definitions for Hub workers."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[160px_1fr_auto]">
                <Input
                  aria-label="Subagent ID"
                  value={subName}
                  onChange={(e) => setSubName(e.target.value)}
                  placeholder="subagent-id"
                />
                <Input
                  aria-label="Subagent instructions"
                  value={subPrompt}
                  onChange={(e) => setSubPrompt(e.target.value)}
                  placeholder="Subagent instructions"
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={!subName.trim() || !subPrompt.trim()}
                  onClick={() =>
                    void hubApi
                      .upsertWorkspaceSubagent({
                        workspace: wsPath,
                        id: subName.trim(),
                        description: "Workspace subagent",
                        prompt: subPrompt.trim(),
                        model: null,
                        enabled: true,
                      })
                      .then((cat) => {
                        setSubName("")
                        setSubPrompt("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  Add subagent
                </Button>
              </div>
              {(catalog?.subagents ?? []).length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {(catalog?.subagents ?? []).map((s) => (
                    <StatusBadge
                      key={s.id}
                      tone={s.enabled ? "info" : "secondary"}
                    >
                      {s.id}
                    </StatusBadge>
                  ))}
                </div>
              )}
            </SettingsRow>

            <SettingsRow
              title="Custom tools"
              description="Register custom shell-backed tools exposed in this workspace."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[160px_1fr_auto]">
                <Input
                  aria-label="Custom tool ID"
                  value={toolId}
                  onChange={(e) => setToolId(e.target.value)}
                  placeholder="tool-id"
                />
                <Input
                  aria-label="Custom tool command"
                  value={toolCmd}
                  onChange={(e) => setToolCmd(e.target.value)}
                  placeholder="Command"
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={!toolId.trim() || !toolCmd.trim()}
                  onClick={() =>
                    void hubApi
                      .upsertWorkspaceTool({
                        workspace: wsPath,
                        id: toolId.trim(),
                        description: toolCmd.trim(),
                        effect: "read",
                        command: toolCmd.trim(),
                        args: [],
                        enabled: true,
                        timeout_ms: 15000,
                      })
                      .then((cat) => {
                        setToolId("")
                        setToolCmd("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  Add tool
                </Button>
              </div>
              {(catalog?.tools ?? []).length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {(catalog?.tools ?? []).map((t) => (
                    <StatusBadge
                      key={t.id}
                      tone={t.enabled ? "success" : "secondary"}
                    >
                      {t.id}
                    </StatusBadge>
                  ))}
                </div>
              )}
            </SettingsRow>
          </div>
        )}

        {section === "access" && (
          <div className="divide-border/60 divide-y">
            <SettingsRow
              title="Environment & secrets"
              description="Store encrypted secrets or plain variables injected into worker runs."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[160px_1fr_auto_auto] sm:items-center">
                <Input
                  aria-label="Environment variable key"
                  value={envKey}
                  onChange={(e) => setEnvKey(e.target.value)}
                  placeholder="ENV_KEY"
                  className="font-mono"
                />
                <Input
                  aria-label="Environment variable value"
                  type={envSecret ? "password" : "text"}
                  value={envValue}
                  onChange={(e) => setEnvValue(e.target.value)}
                  placeholder="Value"
                />
                <label className="text-2xs flex h-8 items-center gap-1.5 px-1">
                  <Switch checked={envSecret} onCheckedChange={setEnvSecret} />
                  <span>Secret</span>
                </label>
                <Button
                  type="button"
                  size="sm"
                  disabled={!envKey.trim() || !envValue.trim()}
                  onClick={() =>
                    void hubApi
                      .setWorkspaceEnv({
                        workspace: wsPath,
                        key: envKey.trim(),
                        value: envValue.trim(),
                        description: "",
                        is_secret: envSecret,
                      })
                      .then(() => hubApi.fetchWorkspaceCatalog(wsPath))
                      .then((cat) => {
                        setEnvKey("")
                        setEnvValue("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  Set
                </Button>
              </div>
              {(catalog?.env_vars ?? []).length > 0 && (
                <div className="divide-border/60 border-border/60 divide-y border-y">
                  {(catalog?.env_vars ?? []).map((entry) => (
                    <div
                      key={entry.key}
                      className="flex items-center justify-between py-2"
                    >
                      <div className="flex items-center gap-1.5">
                        {entry.is_secret && (
                          <HugeiconsIcon
                            icon={LockIcon}
                            strokeWidth={2}
                            className="text-warning size-3"
                            aria-hidden="true"
                          />
                        )}
                        <span className="font-mono font-medium">
                          {entry.key}
                        </span>
                        <StatusBadge
                          tone={entry.is_set ? "success" : "secondary"}
                        >
                          {entry.is_set ? "is_set" : "unset"}
                        </StatusBadge>
                      </div>
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label={`Delete env ${entry.key}`}
                        onClick={() =>
                          void hubApi
                            .deleteWorkspaceEnv({
                              workspace: wsPath,
                              key: entry.key,
                            })
                            .then(() => hubApi.fetchWorkspaceCatalog(wsPath))
                            .then(onCatalogUpdated)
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
                  ))}
                </div>
              )}
            </SettingsRow>

            <SettingsRow
              title="External directories"
              description="Grant read or edit access to paths outside the workspace root."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_auto_100px_auto]">
                <Input
                  aria-label="External directory path"
                  value={dirInput}
                  onChange={(e) => setDirInput(e.target.value)}
                  placeholder="/path/to/external"
                  className="font-mono"
                />
                <Button
                  type="button"
                  size="icon-sm"
                  variant="outline"
                  aria-label="Browse external directory"
                  onClick={() => setBrowseDir(true)}
                >
                  <HugeiconsIcon
                    icon={FolderOpenIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </Button>
                <Select
                  value={dirPerm}
                  onValueChange={(v) => {
                    if (v) setDirPerm(v as HubDirPermissionDto)
                  }}
                >
                  <SelectTrigger
                    aria-label="Directory permission"
                    className="w-full"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value="read">read</SelectItem>
                    <SelectItem value="edit">edit</SelectItem>
                  </SelectContent>
                </Select>
                <Button
                  type="button"
                  size="sm"
                  disabled={!dirInput.trim()}
                  onClick={() => {
                    const next = [
                      ...(catalog?.external_dirs ?? []),
                      { path: dirInput.trim(), permission: dirPerm },
                    ]
                    void hubApi
                      .updateWorkspaceDirs({ workspace: wsPath, dirs: next })
                      .then((cat) => {
                        setDirInput("")
                        onCatalogUpdated(cat)
                      })
                  }}
                >
                  <HugeiconsIcon
                    icon={Add01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Add</span>
                </Button>
              </div>
              {(catalog?.external_dirs ?? []).length > 0 && (
                <div className="divide-border/60 border-border/60 divide-y border-y">
                  {(catalog?.external_dirs ?? []).map((d) => (
                    <div
                      key={d.path}
                      className="text-2xs flex items-center justify-between py-2 font-mono"
                    >
                      <span className="truncate">
                        {d.permission}: {d.path}
                      </span>
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label={`Remove directory ${d.path}`}
                        onClick={() =>
                          void hubApi
                            .updateWorkspaceDirs({
                              workspace: wsPath,
                              dirs: (catalog?.external_dirs ?? []).filter(
                                (x) => x.path !== d.path,
                              ),
                            })
                            .then(onCatalogUpdated)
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
                  ))}
                </div>
              )}
            </SettingsRow>

            <SettingsRow
              title="Workspace links"
              description="Link peer Hub workspaces so agents can coordinate across repositories."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_auto]">
                <Select
                  value={linkTarget || EMPTY_VALUE}
                  onValueChange={(v) =>
                    setLinkTarget(!v || v === EMPTY_VALUE ? "" : v)
                  }
                >
                  <SelectTrigger
                    aria-label="Target workspace"
                    className="w-full"
                  >
                    <SelectValue>
                      {linkTarget || "Select target workspace…"}
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value={EMPTY_VALUE}>
                      Select target workspace…
                    </SelectItem>
                    {otherWorkspaces.map((w) => (
                      <SelectItem key={w.workspace} value={w.workspace}>
                        {w.workspace}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  type="button"
                  size="sm"
                  disabled={!linkTarget}
                  onClick={() =>
                    void hubApi
                      .setWorkspaceLink({
                        from_workspace: wsPath,
                        to_workspace: linkTarget,
                        enabled: true,
                      })
                      .then(() => {
                        setLinkTarget("")
                        onRefresh()
                      })
                  }
                >
                  Link
                </Button>
              </div>
              {wsLinks.length > 0 && (
                <div className="divide-border/60 border-border/60 divide-y border-y">
                  {wsLinks.map((l) => (
                    <div
                      key={`${l.from_workspace}->${l.to_workspace}`}
                      className="text-2xs flex items-center justify-between py-2 font-mono"
                    >
                      <span className="truncate">
                        {l.from_workspace} → {l.to_workspace}
                      </span>
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label={`Delete link ${l.from_workspace} to ${l.to_workspace}`}
                        onClick={() =>
                          void hubApi
                            .deleteWorkspaceLink({
                              from_workspace: l.from_workspace,
                              to_workspace: l.to_workspace,
                            })
                            .then(onRefresh)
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
                  ))}
                </div>
              )}
            </SettingsRow>
          </div>
        )}
      </HubPage>

      <DirBrowserDialog
        open={browseDir}
        initialPath={dirInput || wsPath}
        onSelect={setDirInput}
        onClose={() => setBrowseDir(false)}
      />

      <BlueprintExportDialog
        open={exportOpen}
        workspace={wsPath}
        onExported={() => {
          setStatusNote("Exported .meerai/hub.yml")
          onRefresh()
        }}
        onClose={() => setExportOpen(false)}
      />

      <ConfirmDialog
        open={confirmAction !== null}
        title={
          confirmAction === "delete"
            ? "Delete workspace from Hub?"
            : "Reset workspace state?"
        }
        description={
          confirmAction === "delete"
            ? "Remove workspace registration and Hub records. Repository files on disk are not deleted."
            : "Clear Hub runs, tasks, and sessions for this workspace."
        }
        confirmLabel={
          confirmAction === "delete" ? "Delete workspace" : "Reset state"
        }
        destructive
        onCancel={() => setConfirmAction(null)}
        onConfirm={() => {
          const act = confirmAction
          setConfirmAction(null)
          if (act === "delete")
            void hubApi.deleteWorkspace(wsPath).then(onRefresh)
          if (act === "reset")
            void hubApi.resetWorkspace(wsPath).then(onRefresh)
        }}
      />
    </>
  )
}
