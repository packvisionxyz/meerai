import {
  Add01Icon,
  Delete02Icon,
  FileCodeIcon,
  FolderOpenIcon,
  LockIcon,
  PlayIcon,
  ShieldCheckIcon,
  SquareIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  cloneElement,
  isValidElement,
  type ReactElement,
  type ReactNode,
  useEffect,
  useId,
  useState,
} from "react"

import type {
  HubCostWindow,
  HubDirPermissionDto,
  HubWorkspaceLinkDto,
  NetworkAccessMode,
  ProvidersResponse,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"
import type { HubWorkspaceSection } from "@/state/hub-reducer.ts"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { Pending } from "@/components/pending.tsx"
import { SectionCard } from "@/components/section-card.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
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
import {
  type HubActionStatus,
  useHubActionMap,
} from "@/features/hub/use-hub-action.ts"
import { WorkspaceBrainSection } from "@/features/hub/workspace/workspace-brain-section.tsx"
import { WorkspaceMcpSection } from "@/features/hub/workspace/workspace-mcp-section.tsx"
import { WorkspaceConnectorsSection } from "@/features/hub/workspace/workspace-connectors-section.tsx"
import { WorkspaceModelsSection } from "@/features/hub/workspace/workspace-models-section.tsx"
import {
  formatAllowlistEntry,
  normalizeHostAllowlistEntry,
} from "@/lib/network-allowlist.ts"
import { cn } from "@/lib/utils.ts"
import * as hubApi from "@/transport/hub-api.ts"

const EMPTY_VALUE = "__default__"

const COST_WINDOW_LABELS: Record<HubCostWindow, string> = {
  daily: "Daily",
  monthly: "Monthly",
  lifetime: "Lifetime",
}

const NETWORK_MODE_LABELS: Record<NetworkAccessMode, string> = {
  deny: "Disabled (no outbound)",
  allowlist: "Allowlist only",
  allow_all: "Allow all outbound",
}

const DIR_PERMISSION_LABELS: Record<HubDirPermissionDto, string> = {
  read: "Read",
  edit: "Edit",
}

function ActionFeedback({
  status,
  error,
  pendingLabel = "Saving…",
  okLabel = "Saved",
}: {
  status: HubActionStatus
  error: string | null
  pendingLabel?: string
  okLabel?: string
}) {
  if (status === "idle") return null
  if (status === "pending") {
    return <Pending status="pending" label={pendingLabel} className="text-xs" />
  }
  if (status === "error") {
    return (
      <Pending
        status="error"
        label={error ?? "Action failed"}
        className="text-xs"
      />
    )
  }
  return <Pending status="ok" label={okLabel} className="text-xs" />
}

export interface HubWorkspaceViewProps {
  workspace: WorkspaceOverviewDto
  allWorkspaces: ReadonlyArray<WorkspaceOverviewDto>
  catalog: WorkspaceCatalogDto | null
  providers: ProvidersResponse | null
  links: ReadonlyArray<HubWorkspaceLinkDto>
  section?: HubWorkspaceSection
  onChangeSection?: (section: HubWorkspaceSection) => void
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onProvidersLoaded: (providers: ProvidersResponse) => void
  onOpenProviders: () => void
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
    <div className="grid grid-cols-1 gap-4 py-5 md:grid-cols-[minmax(180px,240px)_1fr]">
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
  htmlFor,
  children,
  className,
}: {
  label: string
  htmlFor?: string
  children: ReactNode
  className?: string
}) {
  const generatedId = useId()
  const id = htmlFor ?? generatedId
  const child =
    !htmlFor && isValidElement(children)
      ? cloneElement(
          children as ReactElement<{ id?: string; "aria-label"?: string }>,
          { id, "aria-label": label },
        )
      : children
  return (
    <div className={cn("space-y-1", className)}>
      <label
        htmlFor={id}
        className="text-muted-foreground text-2xs block font-medium"
      >
        {label}
      </label>
      {child}
    </div>
  )
}

export function HubWorkspaceView({
  workspace,
  allWorkspaces,
  catalog,
  providers,
  links,
  section: controlledSection,
  onChangeSection,
  onCatalogUpdated,
  onProvidersLoaded,
  onOpenProviders,
  onOpenTrust,
  onRefresh,
  onError,
}: HubWorkspaceViewProps) {
  const wsPath = workspace.workspace
  const [localSection, setLocalSection] =
    useState<HubWorkspaceSection>("general")
  const section = controlledSection ?? localSection
  const setSection = (next: HubWorkspaceSection) => {
    setLocalSection(next)
    onChangeSection?.(next)
  }
  const [maxCost, setMaxCost] = useState(
    catalog?.max_cost_usd != null ? String(catalog.max_cost_usd) : "",
  )
  const [costWindow, setCostWindow] = useState<HubCostWindow>(
    catalog?.cost_window ?? "daily",
  )
  const [networkMode, setNetworkMode] = useState<NetworkAccessMode>(
    catalog?.network_policy?.mode ?? "deny",
  )
  const [hostInput, setHostInput] = useState("")
  const [hostError, setHostError] = useState<string | null>(null)
  const [envKey, setEnvKey] = useState("")
  const [envValue, setEnvValue] = useState("")
  const [envSecret, setEnvSecret] = useState(true)
  const [subName, setSubName] = useState("")
  const [subPrompt, setSubPrompt] = useState("")
  const [toolId, setToolId] = useState("")
  const [toolCmd, setToolCmd] = useState("")
  const [dirInput, setDirInput] = useState("")
  const [dirPerm, setDirPerm] = useState<HubDirPermissionDto>("read")
  const [browseDir, setBrowseDir] = useState(false)
  const [exportOpen, setExportOpen] = useState(false)
  const [linkTarget, setLinkTarget] = useState("")
  const [confirmAction, setConfirmAction] = useState<
    "reset" | "delete" | "unregister" | "hold" | null
  >(null)
  const [statusNote, setStatusNote] = useState<string | null>(null)
  const actions = useHubActionMap()
  const costWindowSelectId = useId()
  const networkSelectId = useId()

  useEffect(() => {
    if (!catalog) {
      void hubApi
        .fetchWorkspaceCatalog(wsPath)
        .then(onCatalogUpdated)
        .catch(() => {})
      return
    }
    setMaxCost(catalog.max_cost_usd != null ? String(catalog.max_cost_usd) : "")
    setCostWindow(catalog.cost_window)
    setNetworkMode(catalog.network_policy?.mode ?? "deny")
    setHostError(null)
  }, [wsPath, catalog, onCatalogUpdated])

  const wsLinks = links.filter(
    (l) => l.from_workspace === wsPath || l.to_workspace === wsPath,
  )
  const otherWorkspaces = allWorkspaces.filter((w) => w.workspace !== wsPath)
  const baselineMaxCost =
    catalog?.max_cost_usd != null ? String(catalog.max_cost_usd) : ""
  const baselineCostWindow = catalog?.cost_window ?? "daily"
  const budgetDirty =
    catalog !== null &&
    (maxCost.trim() !== baselineMaxCost || costWindow !== baselineCostWindow)

  const currentAllowlist = catalog?.network_policy?.allowlist ?? []

  const saveNetworkPolicy = (
    mode: NetworkAccessMode,
    allowlist: string[],
    prevMode = networkMode,
  ) => {
    setNetworkMode(mode)
    return void actions
      .run(
        "settings:network",
        () =>
          hubApi.updateWorkspaceNetwork({
            workspace: wsPath,
            network_policy: { mode, allowlist },
          }),
        "Failed to update network policy",
        onError,
      )
      .then((next) => {
        if (next !== undefined) onCatalogUpdated(next)
        else setNetworkMode(prevMode)
      })
  }

  const handleAddAllowlistHost = () => {
    const res = normalizeHostAllowlistEntry(hostInput)
    if ("error" in res) {
      setHostError(res.error)
      return
    }
    setHostError(null)
    if (!currentAllowlist.includes(res.pattern)) {
      saveNetworkPolicy("allowlist", [...currentAllowlist, res.pattern])
    }
    setHostInput("")
  }

  return (
    <>
      <HubPage
        icon={
          <HugeiconsIcon
            icon={ShieldCheckIcon}
            strokeWidth={2}
            className="size-4"
            aria-hidden="true"
          />
        }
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
            { value: "brain", label: "Brain" },
            { value: "integrations", label: "Integrations" },
            { value: "extensions", label: "Extensions" },
            { value: "access", label: "Access" },
          ]}
        />

        {statusNote && (
          <div className="border-hairline bg-surface-subtle text-foreground rounded-xl border px-3.5 py-2.5">
            {statusNote}
          </div>
        )}

        {section === "brain" && (
          <WorkspaceBrainSection workspace={wsPath} onError={onError} />
        )}

        {section === "general" && (
          <div className="divide-border/60 divide-y">
            <SettingsRow
              title="Model defaults"
              description="Default provider, model, effort, and temperature inherited by Hub agents."
            >
              <WorkspaceModelsSection
                workspace={wsPath}
                catalog={catalog}
                providers={providers}
                onProvidersLoaded={onProvidersLoaded}
                onCatalogUpdated={onCatalogUpdated}
                onOpenProviders={onOpenProviders}
                onError={onError}
              />
            </SettingsRow>

            <SettingsRow
              title="Blueprint"
              description="Import or export workspace agents, settings, and schedules via .meerai/hub.yml."
            >
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={actions.statusOf("blueprint:import") === "pending"}
                  onClick={() =>
                    void actions
                      .run(
                        "blueprint:import",
                        () => hubApi.importBlueprint({ workspace: wsPath }),
                        "Blueprint import failed",
                        onError,
                      )
                      .then((r) => {
                        if (r === undefined) return
                        setStatusNote(
                          `Blueprint imported (${r.workers_created} created, ${r.workers_updated} updated).`,
                        )
                        onRefresh()
                      })
                  }
                >
                  <HugeiconsIcon
                    icon={FileCodeIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>
                    {actions.statusOf("blueprint:import") === "pending"
                      ? "Importing…"
                      : "Import blueprint"}
                  </span>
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
                <ActionFeedback
                  status={actions.statusOf("blueprint:import")}
                  error={actions.errorOf("blueprint:import")}
                  pendingLabel="Importing…"
                  okLabel="Imported"
                />
              </div>
            </SettingsRow>

            <SettingsRow
              title="Budget & network policy"
              description="Workspace cost ceiling and outbound network mode."
            >
              <div className="space-y-1.5">
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_140px_auto] sm:items-end">
                  <FieldLabel label="Max USD budget">
                    <Input
                      value={maxCost}
                      onChange={(e) => {
                        actions.clear("settings:budget")
                        setMaxCost(e.target.value)
                      }}
                      placeholder="Unlimited"
                    />
                  </FieldLabel>
                  <FieldLabel label="Window" htmlFor={costWindowSelectId}>
                    <Select
                      value={costWindow}
                      items={COST_WINDOW_LABELS}
                      onValueChange={(v) => {
                        if (!v) return
                        actions.clear("settings:budget")
                        setCostWindow(v as HubCostWindow)
                      }}
                    >
                      <SelectTrigger
                        id={costWindowSelectId}
                        aria-label="Cost window"
                        className="w-full"
                      >
                        <SelectValue>{COST_WINDOW_LABELS[costWindow]}</SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="daily">Daily</SelectItem>
                        <SelectItem value="monthly">Monthly</SelectItem>
                        <SelectItem value="lifetime">Lifetime</SelectItem>
                      </SelectContent>
                    </Select>
                  </FieldLabel>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={
                      !budgetDirty ||
                      actions.statusOf("settings:budget") === "pending"
                    }
                    onClick={() => {
                      const raw = maxCost.trim()
                      const parsed = raw ? Number(raw) : null
                      if (
                        parsed !== null &&
                        (!Number.isFinite(parsed) || parsed < 0)
                      ) {
                        onError("Max USD budget must be a non-negative number")
                        return
                      }
                      void actions
                        .run(
                          "settings:budget",
                          () =>
                            hubApi.updateWorkspaceBudget({
                              workspace: wsPath,
                              max_cost_usd: parsed,
                              cost_window: costWindow,
                            }),
                          "Failed to save budget",
                          onError,
                        )
                        .then((next) => {
                          if (next !== undefined) onCatalogUpdated(next)
                        })
                    }}
                  >
                    {actions.statusOf("settings:budget") === "pending"
                      ? "Saving…"
                      : "Save budget"}
                  </Button>
                </div>
                <ActionFeedback
                  status={actions.statusOf("settings:budget")}
                  error={actions.errorOf("settings:budget")}
                  okLabel="Budget saved"
                />
              </div>

              <div className="space-y-2.5">
                <FieldLabel label="Network access" htmlFor={networkSelectId}>
                  <Select
                    value={networkMode}
                    items={NETWORK_MODE_LABELS}
                    onValueChange={(v) => {
                      if (!v) return
                      const prev = networkMode
                      const mode = v as NetworkAccessMode
                      setHostError(null)
                      saveNetworkPolicy(mode, currentAllowlist, prev)
                    }}
                  >
                    <SelectTrigger
                      id={networkSelectId}
                      aria-label="Network policy"
                      className="w-full sm:w-64"
                    >
                      <SelectValue>
                        {NETWORK_MODE_LABELS[networkMode]}
                      </SelectValue>
                    </SelectTrigger>
                    <SelectContent alignItemWithTrigger={false}>
                      <SelectItem value="deny">
                        {NETWORK_MODE_LABELS.deny}
                      </SelectItem>
                      <SelectItem value="allowlist">
                        {NETWORK_MODE_LABELS.allowlist}
                      </SelectItem>
                      <SelectItem value="allow_all">
                        {NETWORK_MODE_LABELS.allow_all}
                      </SelectItem>
                    </SelectContent>
                  </Select>
                </FieldLabel>

                {networkMode === "allowlist" && (
                  <div className="bg-muted/20 space-y-2 rounded-xl border p-3">
                    <div className="flex flex-wrap items-center gap-2">
                      <Input
                        value={hostInput}
                        onChange={(e) => {
                          setHostInput(e.target.value)
                          if (hostError) setHostError(null)
                        }}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault()
                            handleAddAllowlistHost()
                          }
                        }}
                        placeholder="graph.facebook.com or *.facebook.com"
                        aria-label="Allowlist host"
                        className="h-8 min-w-48 flex-1 font-mono text-xs"
                      />
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={!hostInput.trim()}
                        onClick={handleAddAllowlistHost}
                      >
                        <HugeiconsIcon icon={Add01Icon} strokeWidth={2} />
                        Add host
                      </Button>
                    </div>
                    {hostError && (
                      <p className="text-destructive text-xs">{hostError}</p>
                    )}
                    {currentAllowlist.length > 0 ? (
                      <div className="flex flex-wrap gap-1.5">
                        {currentAllowlist.map((pattern) => {
                          const display = formatAllowlistEntry(pattern)
                          return (
                            <div
                              key={pattern}
                              className="bg-background inline-flex items-center gap-1 rounded-md border px-2 py-0.5 font-mono text-xs"
                              title={display === pattern ? undefined : pattern}
                            >
                              <span>{display}</span>
                              <button
                                type="button"
                                aria-label={`Remove ${display}`}
                                className="text-muted-foreground hover:text-destructive inline-flex items-center p-0.5"
                                onClick={() =>
                                  saveNetworkPolicy(
                                    "allowlist",
                                    currentAllowlist.filter(
                                      (entry) => entry !== pattern,
                                    ),
                                  )
                                }
                              >
                                <HugeiconsIcon
                                  icon={Delete02Icon}
                                  className="size-3"
                                />
                              </button>
                            </div>
                          )
                        })}
                      </div>
                    ) : (
                      <p className="text-muted-foreground text-xs">
                        No hosts whitelisted yet.
                      </p>
                    )}
                    <p className="text-muted-foreground text-xs">
                      Operator approvals from Attention add hosts here and take
                      effect immediately on live sessions.
                    </p>
                  </div>
                )}

                <ActionFeedback
                  status={actions.statusOf("settings:network")}
                  error={actions.errorOf("settings:network")}
                  okLabel="Network policy saved"
                />
              </div>

              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-3.5">
                <div className="space-y-0.5">
                  <div className="flex items-center gap-2">
                    <span className="text-sm font-medium">Dispatch hold</span>
                    <StatusBadge
                      tone={catalog?.dispatch_held ? "warning" : "success"}
                    >
                      {catalog?.dispatch_held ? "Held" : "Active"}
                    </StatusBadge>
                  </div>
                  <div className="text-muted-foreground text-xs">
                    {catalog?.dispatch_held
                      ? "Held. Queued, scheduled, and webhook work waits until you release the hold."
                      : "Active. New work dispatches normally."}
                  </div>
                </div>
                <Button
                  type="button"
                  size="sm"
                  variant={catalog?.dispatch_held ? "default" : "outline"}
                  disabled={actions.statusOf("lifecycle:hold") === "pending"}
                  onClick={() => {
                    if (catalog?.dispatch_held) {
                      void actions
                        .run(
                          "lifecycle:hold",
                          () =>
                            hubApi.updateWorkspaceHold({
                              workspace: wsPath,
                              held: false,
                            }),
                          "Failed to release the dispatch hold",
                        )
                        .then((ok) => {
                          if (ok !== undefined) onCatalogUpdated(ok)
                        })
                      return
                    }
                    setConfirmAction("hold")
                  }}
                >
                  {catalog?.dispatch_held ? "Release hold" : "Hold dispatch"}
                </Button>
              </div>
            </SettingsRow>

            <SettingsRow
              title="Lifecycle & danger zone"
              description="Start, stop, unregister, or reset Hub records for this workspace."
            >
              <div className="flex flex-wrap items-center gap-2">
                {(
                  [
                    "lifecycle:start",
                    "lifecycle:stop",
                    "lifecycle:remove",
                    "lifecycle:delete",
                    "lifecycle:reset",
                  ] as const
                ).map((key) =>
                  actions.statusOf(key) === "pending" ? (
                    <Pending key={key} status="pending" label="Working…" />
                  ) : null,
                )}
                {(
                  [
                    "lifecycle:start",
                    "lifecycle:stop",
                    "lifecycle:remove",
                    "lifecycle:delete",
                    "lifecycle:reset",
                  ] as const
                ).map((key) => {
                  const err = actions.errorOf(key)
                  return err ? <Pending key={key} status="error" label={err} /> : null
                })}
              </div>
              <div className="flex flex-wrap gap-2">
                <Button
                  type="button"
                  size="sm"
                  disabled={actions.statusOf("lifecycle:start") === "pending"}
                  onClick={() =>
                    void actions
                      .run(
                        "lifecycle:start",
                        () => hubApi.startWorkspace(wsPath),
                        "Failed to start workspace",
                      )
                      .then((ok) => {
                        if (ok !== undefined) onRefresh()
                      })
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
                  disabled={actions.statusOf("lifecycle:stop") === "pending"}
                  onClick={() =>
                    void actions
                      .run(
                        "lifecycle:stop",
                        () => hubApi.stopWorkspace(wsPath),
                        "Failed to stop workspace",
                      )
                      .then((ok) => {
                        if (ok !== undefined) onRefresh()
                      })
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
                  disabled={actions.statusOf("lifecycle:remove") === "pending"}
                  onClick={() => setConfirmAction("unregister")}
                >
                  Unregister
                </Button>
              </div>

              <SectionCard
                tone="danger"
                title="Destructive actions"
                description="Repository files on disk are preserved."
                actions={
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
                }
              >
                <p className="text-muted-foreground text-2xs">
                  Resetting clears Hub runs, inbox requests, and session bindings while keeping repository files intact.
                </p>
              </SectionCard>
            </SettingsRow>
          </div>
        )}

        {section === "integrations" && (
          <div className="divide-border/60 divide-y">
            <SettingsRow
              title="MCP servers"
              description="Manage stdio or HTTP MCP servers and OAuth or token authentication."
            >
              <WorkspaceMcpSection
                workspace={wsPath}
                servers={catalog?.mcp_servers ?? []}
                onCatalogUpdated={onCatalogUpdated}
                onError={onError}
              />
            </SettingsRow>

            <SettingsRow
              title="Connectors"
              description="Install official connector packs or manage custom channels created by the orchestrator. Trust a connector before it can run."
            >
              <WorkspaceConnectorsSection
                workspace={wsPath}
                connectors={catalog?.connectors ?? []}
                connectorPacks={catalog?.connector_packs ?? []}
                onCatalogUpdated={onCatalogUpdated}
                onError={onError}
              />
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
                  onChange={(e) => {
                    actions.clear("ext:subagent")
                    setSubName(e.target.value)
                  }}
                  placeholder="subagent-id"
                />
                <Input
                  aria-label="Subagent instructions"
                  value={subPrompt}
                  onChange={(e) => {
                    actions.clear("ext:subagent")
                    setSubPrompt(e.target.value)
                  }}
                  placeholder="Subagent instructions"
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={
                    !subName.trim() ||
                    !subPrompt.trim() ||
                    actions.statusOf("ext:subagent") === "pending"
                  }
                  onClick={() =>
                    void actions
                      .run(
                        "ext:subagent",
                        () =>
                          hubApi.upsertWorkspaceSubagent({
                            workspace: wsPath,
                            id: subName.trim(),
                            description: "Workspace subagent",
                            prompt: subPrompt.trim(),
                            model: null,
                            enabled: true,
                          }),
                        "Failed to add subagent",
                        onError,
                      )
                      .then((cat) => {
                        if (cat === undefined) return
                        setSubName("")
                        setSubPrompt("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  {actions.statusOf("ext:subagent") === "pending"
                    ? "Adding…"
                    : "Add subagent"}
                </Button>
              </div>
              <ActionFeedback
                status={actions.statusOf("ext:subagent")}
                error={actions.errorOf("ext:subagent")}
                pendingLabel="Adding…"
                okLabel="Subagent added"
              />
              {(catalog?.subagents ?? []).length > 0 ? (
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
              ) : (
                <p className="text-muted-foreground text-xs">
                  No subagents defined yet.
                </p>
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
                  onChange={(e) => {
                    actions.clear("ext:tool")
                    setToolId(e.target.value)
                  }}
                  placeholder="tool-id"
                />
                <Input
                  aria-label="Custom tool command"
                  value={toolCmd}
                  onChange={(e) => {
                    actions.clear("ext:tool")
                    setToolCmd(e.target.value)
                  }}
                  placeholder="Command"
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={
                    !toolId.trim() ||
                    !toolCmd.trim() ||
                    actions.statusOf("ext:tool") === "pending"
                  }
                  onClick={() =>
                    void actions
                      .run(
                        "ext:tool",
                        () =>
                          hubApi.upsertWorkspaceTool({
                            workspace: wsPath,
                            id: toolId.trim(),
                            description: toolCmd.trim(),
                            effect: "read",
                            command: toolCmd.trim(),
                            args: [],
                            enabled: true,
                            timeout_ms: 15000,
                          }),
                        "Failed to add custom tool",
                        onError,
                      )
                      .then((cat) => {
                        if (cat === undefined) return
                        setToolId("")
                        setToolCmd("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  {actions.statusOf("ext:tool") === "pending"
                    ? "Adding…"
                    : "Add tool"}
                </Button>
              </div>
              <ActionFeedback
                status={actions.statusOf("ext:tool")}
                error={actions.errorOf("ext:tool")}
                pendingLabel="Adding…"
                okLabel="Tool added"
              />
              {(catalog?.tools ?? []).length > 0 ? (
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
              ) : (
                <p className="text-muted-foreground text-xs">
                  No custom tools defined yet.
                </p>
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
                  onChange={(e) => {
                    actions.clear("access:env-save")
                    setEnvKey(e.target.value)
                  }}
                  placeholder="ENV_KEY"
                  className="font-mono"
                />
                <Input
                  aria-label="Environment variable value"
                  type={envSecret ? "password" : "text"}
                  value={envValue}
                  onChange={(e) => {
                    actions.clear("access:env-save")
                    setEnvValue(e.target.value)
                  }}
                  placeholder="Value"
                />
                <label className="text-2xs flex h-8 items-center gap-1.5 px-1">
                  <Switch checked={envSecret} onCheckedChange={setEnvSecret} />
                  <span>Secret</span>
                </label>
                <Button
                  type="button"
                  size="sm"
                  disabled={
                    !envKey.trim() ||
                    !envValue.trim() ||
                    actions.statusOf("access:env-save") === "pending"
                  }
                  onClick={() =>
                    void actions
                      .run(
                        "access:env-save",
                        async () => {
                          await hubApi.setWorkspaceEnv({
                            workspace: wsPath,
                            key: envKey.trim(),
                            value: envValue.trim(),
                            description: "",
                            is_secret: envSecret,
                          })
                          return hubApi.fetchWorkspaceCatalog(wsPath)
                        },
                        "Failed to save environment variable",
                        onError,
                      )
                      .then((cat) => {
                        if (cat === undefined) return
                        setEnvKey("")
                        setEnvValue("")
                        onCatalogUpdated(cat)
                      })
                  }
                >
                  {actions.statusOf("access:env-save") === "pending"
                    ? "Saving…"
                    : "Save"}
                </Button>
              </div>
              <ActionFeedback
                status={actions.statusOf("access:env-save")}
                error={actions.errorOf("access:env-save")}
                okLabel="Saved"
              />
              {(catalog?.env_vars ?? []).length > 0 ? (
                <div className="divide-border/60 border-hairline divide-y border-y">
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
                          {entry.is_set ? "Set" : "Unset"}
                        </StatusBadge>
                      </div>
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        disabled={
                          actions.statusOf(`access:env-del:${entry.key}`) ===
                          "pending"
                        }
                        aria-label={`Delete env ${entry.key}`}
                        onClick={() =>
                          void actions
                            .run(
                              `access:env-del:${entry.key}`,
                              async () => {
                                await hubApi.deleteWorkspaceEnv({
                                  workspace: wsPath,
                                  key: entry.key,
                                })
                                return hubApi.fetchWorkspaceCatalog(wsPath)
                              },
                              "Failed to delete environment variable",
                              onError,
                            )
                            .then((cat) => {
                              if (cat !== undefined) onCatalogUpdated(cat)
                            })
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
              ) : (
                <p className="text-muted-foreground text-xs">
                  No environment variables or secrets configured.
                </p>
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
                  onChange={(e) => {
                    actions.clear("access:dir")
                    setDirInput(e.target.value)
                  }}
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
                  items={DIR_PERMISSION_LABELS}
                  onValueChange={(v) => {
                    if (v) setDirPerm(v as HubDirPermissionDto)
                  }}
                >
                  <SelectTrigger
                    aria-label="Directory permission"
                    className="w-full"
                  >
                    <SelectValue>{DIR_PERMISSION_LABELS[dirPerm]}</SelectValue>
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value="read">Read</SelectItem>
                    <SelectItem value="edit">Edit</SelectItem>
                  </SelectContent>
                </Select>
                <Button
                  type="button"
                  size="sm"
                  disabled={
                    !dirInput.trim() ||
                    actions.statusOf("access:dir") === "pending"
                  }
                  onClick={() => {
                    const trimmed = dirInput.trim()
                    const existing = catalog?.external_dirs ?? []
                    const next = existing.some((d) => d.path === trimmed)
                      ? existing.map((d) =>
                          d.path === trimmed
                            ? { path: trimmed, permission: dirPerm }
                            : d,
                        )
                      : [...existing, { path: trimmed, permission: dirPerm }]
                    void actions
                      .run(
                        "access:dir",
                        () =>
                          hubApi.updateWorkspaceDirs({
                            workspace: wsPath,
                            dirs: next,
                          }),
                        "Failed to update external directories",
                        onError,
                      )
                      .then((cat) => {
                        if (cat === undefined) return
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
                  <span>
                    {actions.statusOf("access:dir") === "pending"
                      ? "Adding…"
                      : "Add"}
                  </span>
                </Button>
              </div>
              <ActionFeedback
                status={actions.statusOf("access:dir")}
                error={actions.errorOf("access:dir")}
                okLabel="Directories updated"
              />
              {(catalog?.external_dirs ?? []).length > 0 ? (
                <div className="divide-border/60 border-hairline divide-y border-y">
                  {(catalog?.external_dirs ?? []).map((d) => (
                    <div
                      key={d.path}
                      className="text-2xs flex items-center justify-between gap-2 py-2"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <StatusBadge
                          tone={
                            d.permission === "edit" ? "warning" : "secondary"
                          }
                        >
                          {DIR_PERMISSION_LABELS[d.permission]}
                        </StatusBadge>
                        <span className="truncate font-mono">{d.path}</span>
                      </div>
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        disabled={actions.statusOf("access:dir") === "pending"}
                        aria-label={`Remove directory ${d.path}`}
                        onClick={() =>
                          void actions
                            .run(
                              "access:dir",
                              () =>
                                hubApi.updateWorkspaceDirs({
                                  workspace: wsPath,
                                  dirs: (catalog?.external_dirs ?? []).filter(
                                    (x) => x.path !== d.path,
                                  ),
                                }),
                              "Failed to update external directories",
                              onError,
                            )
                            .then((cat) => {
                              if (cat !== undefined) onCatalogUpdated(cat)
                            })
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
              ) : (
                <p className="text-muted-foreground text-xs">
                  No external directories granted.
                </p>
              )}
            </SettingsRow>

            <SettingsRow
              title="Workspace links"
              description="Link peer Hub workspaces so agents can coordinate across repositories."
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_auto]">
                <Select
                  value={linkTarget || EMPTY_VALUE}
                  onValueChange={(v) => {
                    actions.clear("access:link")
                    setLinkTarget(!v || v === EMPTY_VALUE ? "" : v)
                  }}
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
                  disabled={
                    !linkTarget || actions.statusOf("access:link") === "pending"
                  }
                  onClick={() =>
                    void actions
                      .run(
                        "access:link",
                        () =>
                          hubApi.setWorkspaceLink({
                            from_workspace: wsPath,
                            to_workspace: linkTarget,
                            enabled: true,
                          }),
                        "Failed to link workspace",
                        onError,
                      )
                      .then((ok) => {
                        if (ok === undefined) return
                        setLinkTarget("")
                        onRefresh()
                      })
                  }
                >
                  {actions.statusOf("access:link") === "pending"
                    ? "Linking…"
                    : "Link"}
                </Button>
              </div>
              <ActionFeedback
                status={actions.statusOf("access:link")}
                error={actions.errorOf("access:link")}
                okLabel="Links updated"
              />
              {wsLinks.length > 0 ? (
                <div className="divide-border/60 border-hairline divide-y border-y">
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
                        disabled={actions.statusOf("access:link") === "pending"}
                        aria-label={`Delete link ${l.from_workspace} to ${l.to_workspace}`}
                        onClick={() =>
                          void actions
                            .run(
                              "access:link",
                              () =>
                                hubApi.deleteWorkspaceLink({
                                  from_workspace: l.from_workspace,
                                  to_workspace: l.to_workspace,
                                }),
                              "Failed to remove workspace link",
                              onError,
                            )
                            .then((ok) => {
                              if (ok !== undefined) onRefresh()
                            })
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
              ) : otherWorkspaces.length === 0 ? (
                <p className="text-muted-foreground text-xs">
                  Register another workspace to create a link.
                </p>
              ) : null}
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
            : confirmAction === "unregister"
              ? "Unregister workspace?"
              : confirmAction === "hold"
                ? "Hold dispatch for this workspace?"
                : "Reset workspace state?"
        }
        description={
          confirmAction === "delete"
            ? "Remove workspace registration and Hub records. Repository files on disk are not deleted."
            : confirmAction === "unregister"
              ? "Unregister this workspace from Hub without deleting repository files on disk."
              : confirmAction === "hold"
                ? "Queued, scheduled, and webhook work stops dispatching until you release the hold. Active runs continue."
                : "Clear Hub runs, tasks, and sessions for this workspace."
        }
        confirmLabel={
          confirmAction === "delete"
            ? "Delete workspace"
            : confirmAction === "unregister"
              ? "Unregister"
              : confirmAction === "hold"
                ? "Hold dispatch"
                : "Reset state"
        }
        destructive
        onCancel={() => setConfirmAction(null)}
        onConfirm={() => {
          const act = confirmAction
          setConfirmAction(null)
          if (act === "unregister")
            void actions
              .run(
                "lifecycle:remove",
                () => hubApi.removeWorkspace(wsPath),
                "Failed to remove workspace",
              )
              .then((ok) => {
                if (ok !== undefined) onRefresh()
              })
          if (act === "delete")
            void actions
              .run(
                "lifecycle:delete",
                () => hubApi.deleteWorkspace(wsPath),
                "Failed to delete workspace",
              )
              .then((ok) => {
                if (ok !== undefined) onRefresh()
              })
          if (act === "hold")
            void actions
              .run(
                "lifecycle:hold",
                () =>
                  hubApi.updateWorkspaceHold({
                    workspace: wsPath,
                    held: true,
                  }),
                "Failed to hold dispatch",
              )
              .then((ok) => {
                if (ok !== undefined) onCatalogUpdated(ok)
              })
          if (act === "reset")
            void actions
              .run(
                "lifecycle:reset",
                () => hubApi.resetWorkspace(wsPath),
                "Failed to reset workspace",
              )
              .then((ok) => {
                if (ok !== undefined) onRefresh()
              })
        }}
      />
    </>
  )
}
