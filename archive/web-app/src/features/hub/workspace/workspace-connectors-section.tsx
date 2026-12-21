import {
  ArrowDown01Icon,
  Copy01Icon,
  Delete02Icon,
  LinkSquare02Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  ConnectorActionEndpointDto,
  ConnectorPanelRowDto,
  ConnectorPanelToneDto,
  ConnectorSelectOptionDto,
  WorkspaceCatalogDto,
  WorkspaceConnectorDto,
  WorkspaceConnectorPackDto,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import {
  type StatItem,
  StatStrip,
  type StatTone,
} from "@/components/stat-strip.tsx"
import { StatusBadge, type StatusTone } from "@/components/status-badge.tsx"
import { Button, buttonVariants } from "@/components/ui/button.tsx"
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Separator } from "@/components/ui/separator.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { cn } from "@/lib/utils.ts"
import * as hubApi from "@/transport/hub-api.ts"

const EMPTY_SELECT_SENTINEL = "__empty__"

const NOTICE_TONE_CLASS: Record<ConnectorPanelToneDto, string> = {
  neutral: "border-hairline bg-surface-subtle/60 text-foreground",
  info: "border-info/40 bg-status-info-bg text-info",
  success: "border-success/40 bg-status-success-bg text-success",
  warning: "border-warning/40 bg-status-warning-bg text-warning",
  error: "border-destructive/40 bg-status-error-bg text-destructive",
}

export interface WorkspaceConnectorsSectionProps {
  workspace: string
  connectors: ReadonlyArray<WorkspaceConnectorDto>
  connectorPacks?: ReadonlyArray<WorkspaceConnectorPackDto>
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onError: (msg: string) => void
}

function trustLabel(connector: WorkspaceConnectorDto): string {
  if (connector.trust_state === "trusted") return "Trusted"
  if (connector.trust_state === "needs_trust") return "Needs trust"
  return "Absent"
}

function statusTone(
  connector: WorkspaceConnectorDto,
): "success" | "warning" | "secondary" {
  if (connector.trust_state !== "trusted") return "warning"
  if (connector.connected) return "success"
  return "secondary"
}

function statusText(connector: WorkspaceConnectorDto): string {
  if (connector.trust_state !== "trusted") return "Needs trust"
  if (connector.connected) return "Connected"
  if (connector.last_error) return "Error"
  return "Idle"
}

function mapToneToStatusTone(
  tone: ConnectorPanelToneDto | null | undefined,
): StatusTone {
  switch (tone) {
    case "info":
      return "info"
    case "success":
      return "success"
    case "warning":
      return "warning"
    case "error":
      return "destructive"
    default:
      return "secondary"
  }
}

function mapToneToStatTone(
  tone: ConnectorPanelToneDto | null | undefined,
): StatTone {
  switch (tone) {
    case "info":
      return "info"
    case "success":
      return "success"
    case "warning":
      return "warning"
    case "error":
      return "error"
    default:
      return "neutral"
  }
}

function isSafeHttpUrl(raw: string): boolean {
  const trimmed = raw.trim()
  if (!trimmed) return false
  try {
    const parsed = new URL(trimmed)
    return parsed.protocol === "https:" || parsed.protocol === "http:"
  } catch {
    return false
  }
}

function resolveSourceText(
  connector: WorkspaceConnectorDto,
  source: string | null | undefined,
): string | null {
  if (!source) return null
  if (source === "runtime.server_state") {
    return connector.server_state ?? "n/a"
  }
  if (source === "runtime.last_poll_at") {
    return connector.last_poll_at_ms
      ? new Date(connector.last_poll_at_ms).toLocaleTimeString()
      : "never"
  }
  if (source === "runtime.last_error") {
    return connector.last_error ?? "none"
  }
  if (source === "runtime.connected") {
    return connector.connected ? "Yes" : "No"
  }
  if (source === "config.enabled") {
    return connector.enabled ? "true" : "false"
  }
  if (source.startsWith("config.")) {
    const key = source.slice("config.".length)
    return connector.config.find((entry) => entry.key === key)?.value ?? null
  }
  if (source.startsWith("ui.")) {
    const key = source.slice("ui.".length)
    return connector.dynamic_ui?.fields[key] ?? null
  }
  return null
}

function resolveSelectOptions(
  connector: WorkspaceConnectorDto,
  row: ConnectorPanelRowDto,
  currentValue: string,
): ConnectorSelectOptionDto[] {
  const merged = new Map<string, ConnectorSelectOptionDto>()
  for (const opt of row.options ?? []) {
    if (opt.value) merged.set(opt.value, opt)
  }
  if (row.options_source?.startsWith("ui.")) {
    const groupKey = row.options_source.slice("ui.".length)
    for (const opt of connector.dynamic_ui?.options[groupKey] ?? []) {
      if (opt.value && !merged.has(opt.value)) {
        merged.set(opt.value, opt)
      }
    }
  }
  if (currentValue && !merged.has(currentValue)) {
    merged.set(currentValue, { value: currentValue, label: currentValue })
  }
  return Array.from(merged.values())
}

export function WorkspaceConnectorsSection({
  workspace,
  connectors,
  connectorPacks = [],
  onCatalogUpdated,
  onError,
}: WorkspaceConnectorsSectionProps) {
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [secretDrafts, setSecretDrafts] = useState<Record<string, string>>({})
  const [configDrafts, setConfigDrafts] = useState<Record<string, string>>({})
  const [copiedKey, setCopiedKey] = useState<string | null>(null)
  const [actionFeedback, setActionFeedback] = useState<
    Record<string, { ok: boolean; message: string }>
  >({})
  const [confirmDelete, setConfirmDelete] =
    useState<WorkspaceConnectorDto | null>(null)
  const [confirmAction, setConfirmAction] = useState<{
    connector: WorkspaceConnectorDto
    row: ConnectorPanelRowDto
  } | null>(null)
  const [confirmUpdatePack, setConfirmUpdatePack] =
    useState<WorkspaceConnectorPackDto | null>(null)

  const draftKey = (connectorId: string, key: string) => `${connectorId}:${key}`

  const installPack = async (packId: string, overwrite: boolean) => {
    setBusyKey(`pack:${packId}`)
    try {
      const catalog = await hubApi.installWorkspaceConnectorPack({
        workspace,
        pack_id: packId,
        overwrite,
      })
      onCatalogUpdated(catalog)
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusyKey(null)
      setConfirmUpdatePack(null)
    }
  }

  const save = async (
    connector: WorkspaceConnectorDto,
    patch: {
      enabled?: boolean
      config?: Record<string, string>
      secrets?: Record<string, string>
    },
  ) => {
    setBusyKey(connector.id)
    try {
      const catalog = await hubApi.saveWorkspaceConnector({
        workspace,
        id: connector.id,
        enabled: patch.enabled,
        config: patch.config,
        secrets: patch.secrets,
      })
      onCatalogUpdated(catalog)
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusyKey(null)
    }
  }

  const trust = async (connector: WorkspaceConnectorDto) => {
    setBusyKey(connector.id)
    try {
      const catalog = await hubApi.trustWorkspaceConnector({
        workspace,
        id: connector.id,
      })
      onCatalogUpdated(catalog)
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusyKey(null)
    }
  }

  const runAction = async (
    connector: WorkspaceConnectorDto,
    endpoint: ConnectorActionEndpointDto,
    actionId?: string | null,
  ) => {
    setBusyKey(connector.id)
    try {
      const result = await hubApi.runWorkspaceConnectorAction({
        workspace,
        id: connector.id,
        endpoint,
        ...(actionId ? { action_id: actionId } : {}),
      })
      if (!result.ok) {
        const message = result.error ?? "Connector action failed"
        setActionFeedback((prev) => ({
          ...prev,
          [connector.id]: { ok: false, message },
        }))
        onError(message)
      } else {
        setActionFeedback((prev) => ({
          ...prev,
          [connector.id]: {
            ok: true,
            message: result.detail ?? "Action completed",
          },
        }))
        if (
          endpoint === "restart_server" ||
          endpoint === "test" ||
          endpoint === "custom"
        ) {
          const catalog = await hubApi.fetchWorkspaceCatalog(workspace)
          onCatalogUpdated(catalog)
        }
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      setActionFeedback((prev) => ({
        ...prev,
        [connector.id]: { ok: false, message },
      }))
      onError(message)
    } finally {
      setBusyKey(null)
      setConfirmAction(null)
    }
  }

  const remove = async (connector: WorkspaceConnectorDto) => {
    setBusyKey(connector.id)
    try {
      const catalog = await hubApi.deleteWorkspaceConnector({
        workspace,
        id: connector.id,
      })
      onCatalogUpdated(catalog)
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusyKey(null)
      setConfirmDelete(null)
    }
  }

  const copyValue = (key: string, value: string) => {
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      void navigator.clipboard.writeText(value)
    }
    setCopiedKey(key)
    window.setTimeout(() => {
      setCopiedKey((current) => (current === key ? null : current))
    }, 1500)
  }

  if (connectors.length === 0 && connectorPacks.length === 0) {
    return (
      <p className="text-muted-foreground text-xs">
        No connectors in this workspace. Ask the orchestrator to create one.
      </p>
    )
  }

  return (
    <div className="space-y-4">
      {connectorPacks.length > 0 ? (
        <div className="border-hairline bg-surface-subtle/40 space-y-2 rounded-lg border p-3.5">
          <div className="text-foreground text-xs font-semibold">
            Official connector packs
          </div>
          <div className="space-y-2">
            {connectorPacks.map((pack) => {
              const packBusy = busyKey === `pack:${pack.id}`
              const installed = pack.installed_version !== null && pack.installed_version !== undefined
              return (
                <div
                  key={pack.id}
                  className="border-hairline bg-background flex items-center justify-between gap-3 rounded-md border px-3 py-2.5"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-foreground text-xs font-semibold">
                        {pack.title}
                      </span>
                      <StatusBadge tone="secondary">v{pack.version}</StatusBadge>
                      <StatusBadge tone="secondary">{pack.runtime}</StatusBadge>
                      {installed && !pack.update_available ? (
                        <StatusBadge tone="success">Installed</StatusBadge>
                      ) : null}
                    </div>
                    <p className="text-muted-foreground text-2xs mt-0.5">
                      {pack.description}
                    </p>
                  </div>
                  {!installed ? (
                    <Button
                      size="sm"
                      disabled={packBusy || busyKey !== null}
                      onClick={() => void installPack(pack.id, false)}
                    >
                      Install
                    </Button>
                  ) : pack.update_available ? (
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={packBusy || busyKey !== null}
                      onClick={() => setConfirmUpdatePack(pack)}
                    >
                      {pack.installed_version === pack.version
                        ? "Update pack"
                        : `Update to v${pack.version}`}
                    </Button>
                  ) : null}
                </div>
              )
            })}
          </div>
        </div>
      ) : null}

      {connectors.map((connector) => {
        const busy = busyKey === connector.id
        const trusted = connector.trust_state === "trusted"
        const target =
          connector.server_command ?? connector.base_url ?? "unconfigured"
        const feedback = actionFeedback[connector.id]
        const matchingPack = connector.pack_id
          ? connectorPacks.find((pack) => pack.id === connector.pack_id)
          : undefined
        return (
          <div
            key={connector.id}
            className="border-hairline rounded-lg border p-4"
          >
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <h3 className="text-foreground text-xs font-semibold">
                    {connector.title}
                  </h3>
                  <StatusBadge tone={statusTone(connector)}>
                    {statusText(connector)}
                  </StatusBadge>
                  <StatusBadge tone="secondary">
                    {connector.protocol}
                  </StatusBadge>
                  <StatusBadge tone="secondary">
                    {connector.transport}
                  </StatusBadge>
                  {connector.pack_version ? (
                    <StatusBadge tone="secondary">
                      v{connector.pack_version}
                    </StatusBadge>
                  ) : null}
                  {connector.pack_update_available && matchingPack ? (
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={busy || busyKey !== null}
                      onClick={() => setConfirmUpdatePack(matchingPack)}
                    >
                      {connector.pack_update_available === connector.pack_version
                        ? "Update pack"
                        : `Update to v${connector.pack_update_available}`}
                    </Button>
                  ) : null}
                  <span className="text-muted-foreground text-2xs">
                    {trustLabel(connector)}
                  </span>
                </div>
                <p className="text-muted-foreground text-2xs mt-1">
                  {connector.description}
                </p>
                {connector.last_error ? (
                  <p className="text-destructive text-2xs mt-1">
                    {connector.last_error}
                  </p>
                ) : null}
              </div>
              <Button
                variant="ghost"
                size="icon"
                aria-label={`Delete ${connector.title}`}
                disabled={busy}
                onClick={() => setConfirmDelete(connector)}
              >
                <HugeiconsIcon icon={Delete02Icon} size={14} />
              </Button>
            </div>

            {!trusted ? (
              <div className="border-hairline bg-surface-subtle/60 mt-3 space-y-2 rounded-md border p-3">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-foreground text-2xs font-medium">
                    Review & Trust
                  </span>
                  <Button
                    size="sm"
                    disabled={busy}
                    onClick={() => void trust(connector)}
                  >
                    Trust connector
                  </Button>
                </div>
                <div className="text-muted-foreground text-2xs space-y-1">
                  <div>
                    Target:{" "}
                    <code className="text-foreground font-mono">{target}</code>
                  </div>
                  <div>
                    Inbound policy:{" "}
                    <code className="text-foreground font-mono">
                      {connector.sender_policy}
                    </code>
                  </div>
                  <div>
                    Secrets:{" "}
                    {connector.secrets.length > 0
                      ? connector.secrets.map((s) => s.key).join(", ")
                      : "none"}
                  </div>
                </div>
              </div>
            ) : null}

            {feedback ? (
              <div
                className={cn(
                  "mt-3 rounded-md border px-3 py-1.5 text-2xs",
                  feedback.ok
                    ? NOTICE_TONE_CLASS.success
                    : NOTICE_TONE_CLASS.error,
                )}
              >
                {feedback.message}
              </div>
            ) : null}

            <div className="mt-3 space-y-3">
              {connector.panel.map((row, index) => {
                const rowKey = row.key ?? `${row.kind}-${index}`
                const configEntry = connector.config.find(
                  (entry) => entry.key === row.key,
                )
                const configValue =
                  configDrafts[draftKey(connector.id, row.key ?? "")] ??
                  configEntry?.value ??
                  ""
                return (
                  <PanelRow
                    key={`${connector.id}-${index}`}
                    row={row}
                    rowId={`${connector.id}:${rowKey}`}
                    connector={connector}
                    trusted={trusted}
                    busy={busy}
                    copied={copiedKey === `${connector.id}:${rowKey}`}
                    secretDraft={
                      secretDrafts[draftKey(connector.id, row.key ?? "")] ?? ""
                    }
                    configDraft={configValue}
                    savedConfigValue={configEntry?.value ?? ""}
                    configDescription={configEntry?.description}
                    configPlaceholder={configEntry?.placeholder}
                    onSecretChange={(value) =>
                      setSecretDrafts((prev) => ({
                        ...prev,
                        [draftKey(connector.id, row.key ?? "")]: value,
                      }))
                    }
                    onConfigChange={(value) =>
                      setConfigDrafts((prev) => ({
                        ...prev,
                        [draftKey(connector.id, row.key ?? "")]: value,
                      }))
                    }
                    onSaveSecret={() => {
                      const key = row.key ?? ""
                      const value =
                        secretDrafts[draftKey(connector.id, key)] ?? ""
                      if (!value.trim()) return
                      void save(connector, { secrets: { [key]: value } }).then(
                        () =>
                          setSecretDrafts((prev) => ({
                            ...prev,
                            [draftKey(connector.id, key)]: "",
                          })),
                      )
                    }}
                    onSaveConfig={() => {
                      const key = row.key ?? ""
                      void save(connector, { config: { [key]: configValue } })
                    }}
                    onSelectChange={(nextValue) => {
                      const key = row.key ?? ""
                      if (!key) return
                      void save(connector, { config: { [key]: nextValue } })
                    }}
                    onToggle={(checked) => {
                      if (row.source === "config.enabled") {
                        void save(connector, { enabled: checked })
                        return
                      }
                      const key = row.key ?? ""
                      if (!key) return
                      void save(connector, {
                        config: { [key]: checked ? "true" : "false" },
                      })
                    }}
                    onAction={(panelRow) => {
                      const endpoint = panelRow.endpoint ?? "test"
                      if (panelRow.confirm) {
                        setConfirmAction({ connector, row: panelRow })
                        return
                      }
                      void runAction(connector, endpoint, panelRow.action_id)
                    }}
                    onCopy={(value) =>
                      copyValue(`${connector.id}:${rowKey}`, value)
                    }
                  />
                )
              })}
            </div>
          </div>
        )
      })}

      <ConfirmDialog
        open={confirmDelete !== null}
        title="Delete connector"
        description={
          confirmDelete
            ? `Delete the ${confirmDelete.title} connector and stop its task?`
            : ""
        }
        confirmLabel="Delete"
        onCancel={() => setConfirmDelete(null)}
        onConfirm={() => {
          if (confirmDelete) void remove(confirmDelete)
        }}
      />

      <ConfirmDialog
        open={confirmAction !== null}
        title={confirmAction?.row.label || "Confirm action"}
        description={confirmAction?.row.confirm ?? ""}
        confirmLabel={confirmAction?.row.label || "Run"}
        onCancel={() => setConfirmAction(null)}
        onConfirm={() => {
          if (!confirmAction) return
          const endpoint = confirmAction.row.endpoint ?? "test"
          void runAction(
            confirmAction.connector,
            endpoint,
            confirmAction.row.action_id,
          )
        }}
      />

      <ConfirmDialog
        open={confirmUpdatePack !== null}
        title={
          confirmUpdatePack
            ? confirmUpdatePack.installed_version === confirmUpdatePack.version
              ? `Update ${confirmUpdatePack.title}`
              : `Update ${confirmUpdatePack.title} to v${confirmUpdatePack.version}`
            : "Update connector pack"
        }
        description={
          confirmUpdatePack
            ? `Overwrite .meerai/connectors/${confirmUpdatePack.id} with v${confirmUpdatePack.version} and reset trust until you review and trust it again? Your saved secrets and config stay in the Hub store.`
            : ""
        }
        confirmLabel="Update"
        onCancel={() => setConfirmUpdatePack(null)}
        onConfirm={() => {
          if (confirmUpdatePack) void installPack(confirmUpdatePack.id, true)
        }}
      />
    </div>
  )
}

function PanelRow({
  row,
  rowId,
  connector,
  trusted,
  busy,
  copied,
  secretDraft,
  configDraft,
  savedConfigValue,
  configDescription,
  configPlaceholder,
  onSecretChange,
  onConfigChange,
  onSaveSecret,
  onSaveConfig,
  onSelectChange,
  onToggle,
  onAction,
  onCopy,
}: {
  row: ConnectorPanelRowDto
  rowId: string
  connector: WorkspaceConnectorDto
  trusted: boolean
  busy: boolean
  copied: boolean
  secretDraft: string
  configDraft: string
  savedConfigValue: string
  configDescription?: string
  configPlaceholder?: string
  onSecretChange: (value: string) => void
  onConfigChange: (value: string) => void
  onSaveSecret: () => void
  onSaveConfig: () => void
  onSelectChange: (value: string) => void
  onToggle: (checked: boolean) => void
  onAction: (row: ConnectorPanelRowDto) => void
  onCopy: (value: string) => void
}) {
  const description = row.description ?? (configDescription || null)
  const placeholder = row.placeholder ?? (configPlaceholder || "")

  switch (row.kind) {
    case "section": {
      return (
        <div className="pt-1">
          <Separator className="mb-2" />
          <div className="text-foreground text-2xs font-semibold">
            {row.label}
          </div>
          {description ? (
            <p className="text-muted-foreground text-2xs mt-0.5">
              {description}
            </p>
          ) : null}
        </div>
      )
    }
    case "status": {
      if (row.source?.startsWith("ui.")) {
        const key = row.source.slice("ui.".length)
        const dynamicStatus = connector.dynamic_ui?.statuses[key]
        return (
          <div className="flex items-center justify-between gap-3">
            <span className="text-muted-foreground text-2xs">{row.label}</span>
            <StatusBadge tone={mapToneToStatusTone(dynamicStatus?.tone)}>
              {dynamicStatus?.label ?? "Unknown"}
            </StatusBadge>
          </div>
        )
      }
      const connected = row.source === "runtime.connected" && connector.connected
      return (
        <div className="flex items-center justify-between gap-3">
          <span className="text-muted-foreground text-2xs">{row.label}</span>
          <StatusBadge tone={connected ? "success" : "secondary"}>
            {connected ? "Yes" : "No"}
          </StatusBadge>
        </div>
      )
    }
    case "info": {
      return (
        <div className="flex items-center justify-between gap-3">
          <span className="text-muted-foreground text-2xs">{row.label}</span>
          <span className="text-foreground font-mono text-2xs truncate">
            {resolveSourceText(connector, row.source) ?? "n/a"}
          </span>
        </div>
      )
    }
    case "stats": {
      const groupKey = row.source?.startsWith("ui.")
        ? row.source.slice("ui.".length)
        : "stats"
      const rawStats = connector.dynamic_ui?.stats[groupKey] ?? []
      if (rawStats.length === 0) return null
      const items: StatItem[] = rawStats.map((stat, idx) => ({
        id: `${rowId}-${idx}`,
        label: stat.label,
        value: stat.value,
        tone: mapToneToStatTone(stat.tone),
      }))
      return (
        <div className="space-y-1">
          {row.label ? (
            <span className="text-muted-foreground text-2xs block">
              {row.label}
            </span>
          ) : null}
          <StatStrip items={items} ariaLabel={row.label || "Connector stats"} />
        </div>
      )
    }
    case "notice": {
      const content =
        resolveSourceText(connector, row.source) ?? row.text ?? null
      if (!content) return null
      return (
        <div
          className={cn(
            "rounded-md border px-3 py-2 text-2xs",
            NOTICE_TONE_CLASS[row.tone ?? "info"],
          )}
        >
          {row.label ? (
            <div className="mb-0.5 font-semibold">{row.label}</div>
          ) : null}
          <div className="whitespace-pre-wrap">{content}</div>
        </div>
      )
    }
    case "link": {
      const resolvedUrl =
        resolveSourceText(connector, row.source) ?? row.url ?? ""
      const safe = resolvedUrl && isSafeHttpUrl(resolvedUrl)
      return (
        <div className="flex items-center justify-between gap-3">
          <span className="text-muted-foreground text-2xs">{row.label}</span>
          {safe ? (
            <a
              href={resolvedUrl}
              target="_blank"
              rel="noopener noreferrer"
              className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
            >
              {row.text ?? row.label}
              <HugeiconsIcon icon={LinkSquare02Icon} size={13} />
            </a>
          ) : (
            <span className="text-muted-foreground text-2xs">
              Not available
            </span>
          )}
        </div>
      )
    }
    case "copy": {
      const copyText =
        resolveSourceText(connector, row.source) ?? row.text ?? ""
      if (!copyText) return null
      return (
        <div className="space-y-1">
          <span className="text-muted-foreground text-2xs block">
            {row.label}
          </span>
          <div className="flex items-center gap-2">
            <code className="border-hairline bg-surface-subtle text-foreground flex-1 truncate rounded-md border px-2.5 py-1.5 font-mono text-2xs">
              {copyText}
            </code>
            <Button
              size="sm"
              variant="outline"
              aria-label={`Copy ${row.label}`}
              onClick={() => onCopy(copyText)}
            >
              <HugeiconsIcon
                icon={copied ? Tick02Icon : Copy01Icon}
                size={13}
              />
              {copied ? "Copied" : "Copy"}
            </Button>
          </div>
        </div>
      )
    }
    case "logs": {
      const logs = connector.recent_logs
      return (
        <Collapsible>
          <CollapsibleTrigger
            className="text-muted-foreground hover:text-foreground flex w-full items-center justify-between rounded-md py-1 text-2xs font-medium"
          >
            <span>
              {row.label || "Server logs"} ({logs.length})
            </span>
            <HugeiconsIcon icon={ArrowDown01Icon} size={13} />
          </CollapsibleTrigger>
          <CollapsibleContent>
            <pre className="border-hairline bg-muted text-foreground mt-1.5 max-h-40 overflow-auto rounded-md border p-2.5 font-mono text-2xs whitespace-pre-wrap">
              {logs.length > 0 ? logs.join("\n") : "No logs captured yet."}
            </pre>
          </CollapsibleContent>
        </Collapsible>
      )
    }
    case "toggle": {
      const enabled =
        row.source === "config.enabled"
          ? connector.enabled
          : savedConfigValue === "true"
      return (
        <div className="flex items-center justify-between gap-3">
          <div>
            <span className="text-muted-foreground text-2xs block">
              {row.label}
            </span>
            {description ? (
              <span className="text-muted-foreground text-3xs block">
                {description}
              </span>
            ) : null}
          </div>
          <Switch
            aria-label={row.label}
            checked={enabled}
            disabled={busy || !trusted}
            onCheckedChange={onToggle}
          />
        </div>
      )
    }
    case "secret": {
      const secret = connector.secrets.find((entry) => entry.key === row.key)
      return (
        <div className="space-y-1">
          <span className="text-muted-foreground text-2xs block">
            {row.label}
            {secret?.is_set ? " (set)" : " (not set)"}
          </span>
          <div className="flex gap-2">
            <Input
              type="password"
              value={secretDraft}
              placeholder={row.description ?? secret?.description ?? ""}
              disabled={busy || !trusted}
              onChange={(event) => onSecretChange(event.target.value)}
            />
            <Button
              size="sm"
              disabled={busy || !trusted || !secretDraft.trim()}
              onClick={onSaveSecret}
            >
              Save
            </Button>
          </div>
        </div>
      )
    }
    case "config": {
      return (
        <div className="space-y-1">
          <span className="text-muted-foreground text-2xs block">
            {row.label}
          </span>
          {description ? (
            <span className="text-muted-foreground text-3xs block">
              {description}
            </span>
          ) : null}
          <div className="flex gap-2">
            <Input
              value={configDraft}
              placeholder={placeholder}
              disabled={busy || !trusted}
              onChange={(event) => onConfigChange(event.target.value)}
            />
            <Button
              size="sm"
              disabled={busy || !trusted}
              onClick={onSaveConfig}
            >
              Save
            </Button>
          </div>
        </div>
      )
    }
    case "textarea": {
      return (
        <div className="space-y-1">
          <span className="text-muted-foreground text-2xs block">
            {row.label}
          </span>
          {description ? (
            <span className="text-muted-foreground text-3xs block">
              {description}
            </span>
          ) : null}
          <div className="space-y-2">
            <Textarea
              aria-label={row.label}
              value={configDraft}
              placeholder={placeholder}
              disabled={busy || !trusted}
              onChange={(event) => onConfigChange(event.target.value)}
            />
            <div className="flex justify-end">
              <Button
                size="sm"
                disabled={busy || !trusted}
                onClick={onSaveConfig}
              >
                Save
              </Button>
            </div>
          </div>
        </div>
      )
    }
    case "select": {
      const options = resolveSelectOptions(connector, row, savedConfigValue)
      const selectValue = savedConfigValue || EMPTY_SELECT_SENTINEL
      const selectedLabel =
        options.find((opt) => opt.value === savedConfigValue)?.label ??
        (savedConfigValue || placeholder || "Select...")
      return (
        <div className="space-y-1">
          <span className="text-muted-foreground text-2xs block">
            {row.label}
          </span>
          {description ? (
            <span className="text-muted-foreground text-3xs block">
              {description}
            </span>
          ) : null}
          <Select
            value={selectValue}
            disabled={busy || !trusted || options.length === 0}
            onValueChange={(value) => {
              if (!value || value === EMPTY_SELECT_SENTINEL) return
              onSelectChange(value)
            }}
          >
            <SelectTrigger aria-label={row.label} className="w-full">
              <SelectValue>{selectedLabel}</SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              {options.map((opt) => (
                <SelectItem key={opt.value} value={opt.value}>
                  {opt.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )
    }
    case "action": {
      return (
        <div className="flex items-center justify-between gap-3">
          <span className="text-muted-foreground text-2xs">{row.label}</span>
          <Button
            size="sm"
            variant="outline"
            disabled={busy || !trusted}
            onClick={() => onAction(row)}
          >
            {row.label}
          </Button>
        </div>
      )
    }
  }
}
