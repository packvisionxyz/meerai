import { Delete02Icon, Search01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type ReactNode, useEffect, useMemo, useState } from "react"

import type {
  EffortDto,
  HubAgentCapabilities,
  HubAgentDto,
  HubCostWindow,
  HubDirAccess,
  HubNotifyMode,
  HubPermissionLevel,
  HubToolProfile,
  HubWorkspaceIsolation,
  NetworkAccessMode,
  ProvidersResponse,
  WorkerTemplateDto,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@/components/ui/tabs.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import {
  formatAllowlistEntry,
  normalizeHostAllowlistEntry,
} from "@/lib/network-allowlist.ts"
import { cn } from "@/lib/utils.ts"
import { createHubAgent, updateHubAgent } from "@/transport/hub-api.ts"

const EMPTY_VALUE = "__default__"
const EFFORT_OPTIONS: ReadonlyArray<EffortDto> = [
  "low",
  "medium",
  "high",
  "extrahigh",
  "max",
]

type ConfigTab = "general" | "execution" | "capabilities"

export interface AgentFormDialogProps {
  open: boolean
  workspace: string
  editingAgent?: HubAgentDto
  template?: WorkerTemplateDto
  catalog: WorkspaceCatalogDto | null
  providers: ProvidersResponse | null
  onSaved: (agent: HubAgentDto) => void
  onClose: () => void
}

function defaultCaps(agent?: HubAgentDto): HubAgentCapabilities {
  return (
    agent?.capabilities ?? {
      mcp_servers: [],
      working_dirs: [],
      subagents: [],
      tools: [],
      env_vars: [],
      network: null,
    }
  )
}

function FormField({
  label,
  htmlFor,
  hint,
  children,
}: {
  label: string
  htmlFor?: string
  hint?: string
  children: ReactNode
}) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between gap-2">
        <label
          htmlFor={htmlFor}
          className="text-muted-foreground text-2xs block font-medium"
        >
          {label}
        </label>
        {hint && <span className="text-faint text-3xs">{hint}</span>}
      </div>
      {children}
    </div>
  )
}

function ConfigSection({
  title,
  description,
  children,
}: {
  title: string
  description?: string
  children: ReactNode
}) {
  return (
    <section className="border-hairline bg-surface-subtle/60 space-y-3 rounded-2xl border p-3.5">
      <div>
        <h3 className="text-foreground text-xs font-semibold">{title}</h3>
        {description && (
          <p className="text-muted-foreground text-2xs mt-0.5">{description}</p>
        )}
      </div>
      {children}
    </section>
  )
}

function GrantRow({
  label,
  title,
  badge,
  active,
  children,
}: {
  label: string
  title?: string
  badge?: string
  active: boolean
  children: ReactNode
}) {
  return (
    <div
      className={cn(
        "flex items-center justify-between gap-2 rounded-xl border px-2.5 py-1.5 transition-colors",
        active
          ? "border-primary/40 bg-surface-active/40"
          : "border-hairline bg-panel/60",
      )}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <span className="text-2xs truncate font-mono" title={title ?? label}>
          {label}
        </span>
        {badge && (
          <Badge variant="outline" className="text-3xs shrink-0 px-1 py-0">
            {badge}
          </Badge>
        )}
      </div>
      {children}
    </div>
  )
}

function PermissionSelect({
  label,
  value,
  onChange,
}: {
  label: string
  value: HubPermissionLevel | ""
  onChange: (next: HubPermissionLevel | "") => void
}) {
  return (
    <Select
      value={value || EMPTY_VALUE}
      onValueChange={(v) =>
        onChange((!v || v === EMPTY_VALUE ? "" : v) as HubPermissionLevel | "")
      }
    >
      <SelectTrigger size="sm" aria-label={label} className="w-24 shrink-0">
        <SelectValue>{value || "inherit"}</SelectValue>
      </SelectTrigger>
      <SelectContent alignItemWithTrigger={false}>
        <SelectItem value={EMPTY_VALUE}>inherit</SelectItem>
        <SelectItem value="allow">allow</SelectItem>
        <SelectItem value="ask">ask</SelectItem>
        <SelectItem value="deny">deny</SelectItem>
      </SelectContent>
    </Select>
  )
}

export function AgentFormDialog({
  open,
  workspace,
  editingAgent,
  template,
  catalog,
  providers,
  onSaved,
  onClose,
}: AgentFormDialogProps) {
  const isEditing = Boolean(editingAgent)
  const isOrchestrator = editingAgent?.role === "orchestrator"

  const [tab, setTab] = useState<ConfigTab>("general")
  const [capQuery, setCapQuery] = useState("")
  const [name, setName] = useState("")
  const [provider, setProvider] = useState("")
  const [model, setModel] = useState("")
  const [effort, setEffort] = useState("")
  const [temperature, setTemperature] = useState("")
  const [approvalMode, setApprovalMode] = useState("ask")
  const [toolProfile, setToolProfile] = useState<HubToolProfile>("content")
  const [isolation, setIsolation] =
    useState<HubWorkspaceIsolation>("shared_lock")
  const [notifyManager, setNotifyManager] =
    useState<HubNotifyMode>("on_exception")
  const [deadlineSecs, setDeadlineSecs] = useState("600")
  const [maxCostUsd, setMaxCostUsd] = useState("")
  const [costWindow, setCostWindow] = useState<HubCostWindow>("daily")
  const [instructions, setInstructions] = useState("")
  const [caps, setCaps] = useState<HubAgentCapabilities>(defaultCaps())
  const [netHostInput, setNetHostInput] = useState("")
  const [netHostError, setNetHostError] = useState<string | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setTab("general")
    setCapQuery("")
    setNetHostInput("")
    setNetHostError(null)
    setError(null)
    if (editingAgent) {
      setName(editingAgent.name)
      setProvider(editingAgent.provider ?? "")
      setModel(editingAgent.model ?? "")
      setEffort(editingAgent.effort ?? "")
      setTemperature(
        editingAgent.temperature != null
          ? String(editingAgent.temperature)
          : "",
      )
      setApprovalMode(editingAgent.approval_mode)
      setToolProfile(editingAgent.tool_profile)
      setIsolation(editingAgent.workspace_isolation)
      setNotifyManager(editingAgent.notify_manager)
      setDeadlineSecs(String(editingAgent.run_deadline_secs))
      setMaxCostUsd(
        editingAgent.max_cost_usd != null
          ? String(editingAgent.max_cost_usd)
          : "",
      )
      setCostWindow(editingAgent.cost_window)
      setInstructions(editingAgent.instructions ?? "")
      setCaps(defaultCaps(editingAgent))
      return
    }
    setName(template?.id ?? "")
    setProvider("")
    setModel("")
    setEffort("")
    setTemperature("")
    setApprovalMode(template?.approval_mode ?? "ask")
    setToolProfile(template?.tool_profile ?? "content")
    setIsolation(template?.workspace_isolation ?? "shared_lock")
    setNotifyManager(template?.notify_manager ?? "on_exception")
    setDeadlineSecs("600")
    setMaxCostUsd("")
    setCostWindow("daily")
    setInstructions(template?.instructions ?? "")
    setCaps(defaultCaps())
  }, [open, editingAgent, template])

  const availableModels = useMemo(
    () =>
      (providers?.models ?? []).filter(
        (m) => !provider || m.provider === provider,
      ),
    [providers?.models, provider],
  )

  const effortChoices = useMemo(() => {
    if (!effort || EFFORT_OPTIONS.includes(effort as EffortDto)) {
      return EFFORT_OPTIONS
    }
    return [effort, ...EFFORT_OPTIONS]
  }, [effort])

  const overrideCount =
    (caps.subagents?.length ?? 0) +
    (caps.mcp_servers?.length ?? 0) +
    (caps.tools?.length ?? 0) +
    (caps.working_dirs?.length ?? 0) +
    (caps.env_vars?.length ?? 0) +
    (caps.network != null ? 1 : 0)

  const query = capQuery.trim().toLowerCase()
  const filteredSubagents = useMemo(
    () =>
      (catalog?.subagents ?? []).filter(
        (s) =>
          !query ||
          s.id.toLowerCase().includes(query) ||
          (s.description ?? "").toLowerCase().includes(query),
      ),
    [catalog?.subagents, query],
  )
  const filteredMcpServers = useMemo(
    () =>
      (catalog?.mcp_servers ?? []).filter(
        (m) => !query || m.name.toLowerCase().includes(query),
      ),
    [catalog?.mcp_servers, query],
  )
  const filteredEnvVars = useMemo(
    () =>
      (catalog?.env_vars ?? []).filter(
        (e) =>
          !query ||
          e.key.toLowerCase().includes(query) ||
          e.description.toLowerCase().includes(query),
      ),
    [catalog?.env_vars, query],
  )
  const filteredExternalDirs = useMemo(
    () =>
      (catalog?.external_dirs ?? []).filter(
        (d) => !query || d.path.toLowerCase().includes(query),
      ),
    [catalog?.external_dirs, query],
  )
  const filteredTools = useMemo(
    () =>
      [...(catalog?.tools ?? [])]
        .filter(
          (t) =>
            !query ||
            t.id.toLowerCase().includes(query) ||
            t.description.toLowerCase().includes(query),
        )
        .sort((a, b) => a.id.localeCompare(b.id)),
    [catalog?.tools, query],
  )

  if (!open) return null

  const setMcpPerm = (server: string, perm: HubPermissionLevel | "") => {
    setCaps((prev) => {
      const rest = (prev.mcp_servers ?? []).filter((g) => g.server !== server)
      return {
        ...prev,
        mcp_servers: perm ? [...rest, { server, permission: perm }] : rest,
      }
    })
  }

  const setSubagentPerm = (
    agentType: string,
    perm: HubPermissionLevel | "",
  ) => {
    setCaps((prev) => {
      const rest = (prev.subagents ?? []).filter(
        (g) => g.agent_type !== agentType,
      )
      return {
        ...prev,
        subagents: perm
          ? [...rest, { agent_type: agentType, permission: perm }]
          : rest,
      }
    })
  }

  const setToolPerm = (tool: string, perm: HubPermissionLevel | "") => {
    setCaps((prev) => {
      const rest = (prev.tools ?? []).filter((g) => g.tool !== tool)
      return {
        ...prev,
        tools: perm ? [...rest, { tool, permission: perm }] : rest,
      }
    })
  }

  const setDirPerm = (path: string, perm: HubDirAccess | "") => {
    setCaps((prev) => {
      const rest = (prev.working_dirs ?? []).filter((g) => g.path !== path)
      return {
        ...prev,
        working_dirs: perm ? [...rest, { path, permission: perm }] : rest,
      }
    })
  }

  const setEnvPerm = (envName: string, perm: HubPermissionLevel | "") => {
    setCaps((prev) => {
      const rest = (prev.env_vars ?? []).filter((g) => g.name !== envName)
      return {
        ...prev,
        env_vars: perm ? [...rest, { name: envName, permission: perm }] : rest,
      }
    })
  }

  const resetGrants = () => {
    setNetHostError(null)
    setCaps({
      mcp_servers: [],
      working_dirs: [],
      subagents: [],
      tools: [],
      env_vars: [],
      network: null,
    })
  }

  const handleAddNetworkHost = () => {
    const res = normalizeHostAllowlistEntry(netHostInput)
    if ("error" in res) {
      setNetHostError(res.error)
      return
    }
    setNetHostError(null)
    setCaps((prev) => {
      const existing = prev.network?.allowlist ?? []
      if (existing.includes(res.pattern)) return prev
      return {
        ...prev,
        network: {
          mode: "allowlist",
          allowlist: [...existing, res.pattern],
        },
      }
    })
    setNetHostInput("")
  }

  const handleSubmit = async () => {
    if (submitting) return
    const parsedTemp = temperature.trim() ? Number(temperature.trim()) : null
    if (
      parsedTemp !== null &&
      (Number.isNaN(parsedTemp) || parsedTemp < 0 || parsedTemp > 2)
    ) {
      setTab("general")
      setError("Temperature must be between 0.0 and 2.0")
      return
    }
    const parsedCost = maxCostUsd.trim() ? Number(maxCostUsd.trim()) : null
    if (parsedCost !== null && (Number.isNaN(parsedCost) || parsedCost < 0)) {
      setTab("execution")
      setError("Max cost must be a non-negative number")
      return
    }
    const parsedDeadline = Number(deadlineSecs.trim()) || 600

    setSubmitting(true)
    setError(null)
    try {
      if (editingAgent) {
        const updated = await updateHubAgent(editingAgent.id, {
          instructions: instructions.trim() || null,
          provider: provider || null,
          model: model || null,
          effort: effort || null,
          temperature: parsedTemp,
          approval_mode: approvalMode,
          tool_profile: toolProfile,
          workspace_isolation: isolation,
          notify_manager: notifyManager,
          run_deadline_secs: parsedDeadline,
          max_cost_usd: parsedCost,
          cost_window: costWindow,
          capabilities: caps,
        })
        onSaved(updated)
      } else {
        if (!name.trim()) {
          setTab("general")
          setError("Worker name is required")
          setSubmitting(false)
          return
        }
        const created = await createHubAgent({
          name: name.trim(),
          workspace,
          role: "worker",
          agent_definition: null,
          instructions: instructions.trim() || null,
          provider: provider || null,
          model: model || null,
          approval_mode: approvalMode,
          tool_profile: toolProfile,
          allowed_tools: null,
          permissions_yaml: null,
          capabilities: caps,
          workspace_isolation: isolation,
          notify_manager: notifyManager,
          run_deadline_secs: parsedDeadline,
          max_cost_usd: parsedCost,
          cost_window: costWindow,
          max_concurrency: null,
          effort: effort || null,
          temperature: parsedTemp,
        })
        onSaved(created)
      }
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save agent")
    } finally {
      setSubmitting(false)
    }
  }

  const matchesNetworkSection =
    !query ||
    ["network", "egress", "outbound", "allowlist", "host", "domain"].some(
      (kw) => kw.includes(query) || query.includes(kw),
    ) ||
    (caps.network?.allowlist ?? []).some((pattern) =>
      formatAllowlistEntry(pattern).toLowerCase().includes(query),
    )

  const hasVisibleCapabilities =
    matchesNetworkSection ||
    filteredSubagents.length > 0 ||
    filteredMcpServers.length > 0 ||
    filteredEnvVars.length > 0 ||
    filteredExternalDirs.length > 0 ||
    filteredTools.length > 0

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="flex max-h-[88svh] flex-col overflow-hidden sm:max-w-3xl!">
        <DialogHeader className="shrink-0">
          <DialogTitle>
            {isEditing
              ? `Configure ${editingAgent?.name}`
              : "Create Hub Worker"}
          </DialogTitle>
          <DialogDescription>
            {isOrchestrator
              ? "Workspace manager runs Auto mode: plans goals, delegates to workers, resolves questions, and verifies delivery."
              : "Configure worker identity, model override, isolation, budget, and resource grants."}
          </DialogDescription>
        </DialogHeader>

        <Tabs
          value={tab}
          onValueChange={(v) => setTab(v as ConfigTab)}
          className="flex min-h-0 flex-1 flex-col overflow-hidden"
        >
          <TabsList className="shrink-0">
            <TabsTrigger value="general">General</TabsTrigger>
            <TabsTrigger value="execution">Execution & Limits</TabsTrigger>
            <TabsTrigger value="capabilities">
              <span>Capabilities</span>
              {overrideCount > 0 && (
                <Badge
                  variant="secondary"
                  className="text-3xs ml-1 px-1.5 py-0 font-mono"
                >
                  {overrideCount}
                </Badge>
              )}
            </TabsTrigger>
          </TabsList>

          <div className="min-h-0 flex-1 overflow-y-auto pt-2 pr-1 text-xs">
            <TabsContent value="general" className="space-y-3.5 pb-1">
              {!isEditing && (
                <ConfigSection title="Identity">
                  <FormField label="Worker name" htmlFor="agent-form-name">
                    <Input
                      id="agent-form-name"
                      value={name}
                      onChange={(e) => setName(e.target.value)}
                      placeholder="implementer"
                      autoFocus
                    />
                  </FormField>
                </ConfigSection>
              )}

              <ConfigSection
                title="Model & Sampling"
                description="Leave unset to inherit workspace defaults."
              >
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FormField
                    label="Provider override"
                    htmlFor="agent-form-provider"
                  >
                    <Select
                      value={provider || EMPTY_VALUE}
                      onValueChange={(v) => {
                        setProvider(!v || v === EMPTY_VALUE ? "" : v)
                        setModel("")
                      }}
                    >
                      <SelectTrigger
                        id="agent-form-provider"
                        className="w-full"
                      >
                        <SelectValue>
                          {(providers?.providers ?? []).find(
                            (p) => p.id === provider,
                          )?.displayName ?? "Workspace default"}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value={EMPTY_VALUE}>
                          Workspace default
                        </SelectItem>
                        {(providers?.providers ?? []).map((p) => (
                          <SelectItem key={p.id} value={p.id}>
                            {p.displayName}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField label="Model override" htmlFor="agent-form-model">
                    <Select
                      value={model || EMPTY_VALUE}
                      onValueChange={(v) =>
                        setModel(!v || v === EMPTY_VALUE ? "" : v)
                      }
                    >
                      <SelectTrigger id="agent-form-model" className="w-full">
                        <SelectValue>
                          {model || "Workspace / provider default"}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value={EMPTY_VALUE}>
                          Workspace / provider default
                        </SelectItem>
                        {availableModels.map((m) => (
                          <SelectItem
                            key={`${m.provider}/${m.id}`}
                            value={m.id}
                          >
                            {m.id}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField
                    label="Reasoning effort"
                    htmlFor="agent-form-effort"
                  >
                    <Select
                      value={effort || EMPTY_VALUE}
                      onValueChange={(v) =>
                        setEffort(!v || v === EMPTY_VALUE ? "" : v)
                      }
                    >
                      <SelectTrigger id="agent-form-effort" className="w-full">
                        <SelectValue>
                          {effort || "Workspace default"}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value={EMPTY_VALUE}>
                          Workspace default
                        </SelectItem>
                        {effortChoices.map((eff) => (
                          <SelectItem key={eff} value={eff}>
                            {eff}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField
                    label="Temperature"
                    htmlFor="agent-form-temperature"
                    hint="0.0 – 2.0"
                  >
                    <Input
                      id="agent-form-temperature"
                      aria-label="Temperature"
                      inputMode="decimal"
                      value={temperature}
                      onChange={(e) => setTemperature(e.target.value)}
                      placeholder="Workspace default"
                    />
                  </FormField>
                </div>
              </ConfigSection>

              <ConfigSection
                title="Role Prompt"
                description="Appended to this agent's system instructions."
              >
                <FormField
                  label="Instructions"
                  htmlFor="agent-form-instructions"
                >
                  <Textarea
                    id="agent-form-instructions"
                    value={instructions}
                    onChange={(e) => setInstructions(e.target.value)}
                    rows={5}
                    placeholder="Role prompt and constraints…"
                  />
                </FormField>
              </ConfigSection>
            </TabsContent>

            <TabsContent value="execution" className="space-y-3.5 pb-1">
              <ConfigSection
                title="Execution & Coordination"
                description="Controls tool access, workspace locking, and manager notifications."
              >
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FormField
                    label="Approval mode"
                    htmlFor="agent-form-approval"
                    hint={isOrchestrator ? "Fixed for manager" : undefined}
                  >
                    <Select
                      value={approvalMode}
                      disabled={isOrchestrator}
                      onValueChange={(v) => {
                        if (v) setApprovalMode(v)
                      }}
                    >
                      <SelectTrigger
                        id="agent-form-approval"
                        className="w-full"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="ask">ask</SelectItem>
                        <SelectItem value="auto">auto</SelectItem>
                        <SelectItem value="plan">plan</SelectItem>
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField
                    label="Tool profile"
                    htmlFor="agent-form-tool-profile"
                  >
                    <Select
                      value={toolProfile}
                      onValueChange={(v) => {
                        if (v) setToolProfile(v as HubToolProfile)
                      }}
                    >
                      <SelectTrigger
                        id="agent-form-tool-profile"
                        className="w-full"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="full">full</SelectItem>
                        <SelectItem value="content">content</SelectItem>
                        <SelectItem value="support">support</SelectItem>
                        <SelectItem value="readonly">readonly</SelectItem>
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField
                    label="Workspace isolation"
                    htmlFor="agent-form-isolation"
                  >
                    <Select
                      value={isolation}
                      onValueChange={(v) => {
                        if (v) setIsolation(v as HubWorkspaceIsolation)
                      }}
                    >
                      <SelectTrigger
                        id="agent-form-isolation"
                        className="w-full"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="shared_lock">shared_lock</SelectItem>
                        <SelectItem value="git_worktree">
                          git_worktree
                        </SelectItem>
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField label="Notify manager" htmlFor="agent-form-notify">
                    <Select
                      value={notifyManager}
                      onValueChange={(v) => {
                        if (v) setNotifyManager(v as HubNotifyMode)
                      }}
                    >
                      <SelectTrigger id="agent-form-notify" className="w-full">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="always">always</SelectItem>
                        <SelectItem value="on_exception">
                          on_exception
                        </SelectItem>
                        <SelectItem value="never">never</SelectItem>
                      </SelectContent>
                    </Select>
                  </FormField>
                </div>
              </ConfigSection>

              <ConfigSection
                title="Budget & Timeouts"
                description="Spend limits and maximum single-run duration."
              >
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                  <FormField
                    label="Max cost (USD)"
                    htmlFor="agent-form-max-cost"
                  >
                    <Input
                      id="agent-form-max-cost"
                      aria-label="Max cost USD"
                      inputMode="decimal"
                      value={maxCostUsd}
                      onChange={(e) => setMaxCostUsd(e.target.value)}
                      placeholder="Unlimited"
                    />
                  </FormField>

                  <FormField
                    label="Cost window"
                    htmlFor="agent-form-cost-window"
                  >
                    <Select
                      value={costWindow}
                      onValueChange={(v) => {
                        if (v) setCostWindow(v as HubCostWindow)
                      }}
                    >
                      <SelectTrigger
                        id="agent-form-cost-window"
                        aria-label="Cost window"
                        className="w-full"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="daily">daily</SelectItem>
                        <SelectItem value="monthly">monthly</SelectItem>
                        <SelectItem value="lifetime">lifetime</SelectItem>
                      </SelectContent>
                    </Select>
                  </FormField>

                  <FormField
                    label="Run deadline (secs)"
                    htmlFor="agent-form-deadline"
                  >
                    <Input
                      id="agent-form-deadline"
                      aria-label="Run deadline seconds"
                      inputMode="numeric"
                      value={deadlineSecs}
                      onChange={(e) => setDeadlineSecs(e.target.value)}
                      placeholder="600"
                    />
                  </FormField>
                </div>
              </ConfigSection>
            </TabsContent>

            <TabsContent value="capabilities" className="space-y-3.5 pb-1">
              {!catalog ? (
                <div className="border-hairline bg-surface-subtle/60 text-muted-foreground rounded-2xl border p-4 text-center">
                  Workspace capability catalog is not loaded yet.
                </div>
              ) : (
                <>
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="relative min-w-48 flex-1">
                      <HugeiconsIcon
                        icon={Search01Icon}
                        strokeWidth={2}
                        className="text-faint pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2"
                        aria-hidden="true"
                      />
                      <Input
                        aria-label="Filter capability grants"
                        value={capQuery}
                        onChange={(e) => setCapQuery(e.target.value)}
                        placeholder="Filter subagents, MCP servers, tools, dirs, env…"
                        className="pl-8"
                      />
                    </div>
                    {overrideCount > 0 && (
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        onClick={resetGrants}
                      >
                        Reset {overrideCount}{" "}
                        {overrideCount === 1 ? "override" : "overrides"}
                      </Button>
                    )}
                  </div>

                  {!hasVisibleCapabilities && (
                    <div className="border-hairline bg-surface-subtle/60 text-muted-foreground rounded-2xl border p-4 text-center">
                      No capabilities match "{capQuery.trim()}".
                    </div>
                  )}

                  {matchesNetworkSection && (
                    <ConfigSection
                      title="Network Egress"
                      description="Optional override clamped by the workspace network policy ceiling."
                    >
                      <GrantRow
                        label="Outbound network access"
                        active={caps.network != null}
                      >
                        <Select
                          value={caps.network?.mode ?? EMPTY_VALUE}
                          onValueChange={(v) => {
                            setNetHostError(null)
                            if (!v || v === EMPTY_VALUE) {
                              setCaps((prev) => ({ ...prev, network: null }))
                              return
                            }
                            const mode = v as NetworkAccessMode
                            setCaps((prev) => ({
                              ...prev,
                              network: {
                                mode,
                                allowlist: prev.network?.allowlist ?? [],
                              },
                            }))
                          }}
                        >
                          <SelectTrigger
                            size="sm"
                            aria-label="Agent network policy"
                            className="w-40 shrink-0"
                          >
                            <SelectValue>
                              {caps.network?.mode ?? "inherit workspace"}
                            </SelectValue>
                          </SelectTrigger>
                          <SelectContent alignItemWithTrigger={false}>
                            <SelectItem value={EMPTY_VALUE}>
                              inherit workspace
                            </SelectItem>
                            <SelectItem value="deny">deny</SelectItem>
                            <SelectItem value="allowlist">allowlist</SelectItem>
                            <SelectItem value="allow_all">allow_all</SelectItem>
                          </SelectContent>
                        </Select>
                      </GrantRow>

                      {caps.network?.mode === "allowlist" && (
                        <div className="space-y-2 pt-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <Input
                              value={netHostInput}
                              onChange={(e) => {
                                setNetHostInput(e.target.value)
                                if (netHostError) setNetHostError(null)
                              }}
                              onKeyDown={(e) => {
                                if (e.key === "Enter") {
                                  e.preventDefault()
                                  handleAddNetworkHost()
                                }
                              }}
                              placeholder="graph.facebook.com or *.facebook.com"
                              aria-label="Agent allowlist host"
                              className="h-7 min-w-44 flex-1 font-mono text-xs"
                            />
                            <Button
                              type="button"
                              size="xs"
                              variant="outline"
                              disabled={!netHostInput.trim()}
                              onClick={handleAddNetworkHost}
                            >
                              Add host
                            </Button>
                          </div>
                          {netHostError && (
                            <p className="text-destructive text-2xs">
                              {netHostError}
                            </p>
                          )}
                          {(caps.network.allowlist?.length ?? 0) > 0 && (
                            <div className="flex flex-wrap gap-1.5">
                              {(caps.network.allowlist ?? []).map((pattern) => {
                                const display = formatAllowlistEntry(pattern)
                                return (
                                  <div
                                    key={pattern}
                                    className="bg-background inline-flex items-center gap-1 rounded-md border px-2 py-0.5 font-mono text-xs"
                                    title={
                                      display === pattern ? undefined : pattern
                                    }
                                  >
                                    <span>{display}</span>
                                    <button
                                      type="button"
                                      aria-label={`Remove ${display}`}
                                      className="text-muted-foreground hover:text-destructive inline-flex items-center p-0.5"
                                      onClick={() =>
                                        setCaps((prev) => ({
                                          ...prev,
                                          network: prev.network
                                            ? {
                                                ...prev.network,
                                                allowlist: (
                                                  prev.network.allowlist ?? []
                                                ).filter((e) => e !== pattern),
                                              }
                                            : null,
                                        }))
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
                          )}
                        </div>
                      )}
                    </ConfigSection>
                  )}

                  {filteredSubagents.length > 0 && (
                    <ConfigSection title="Subagents">
                      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                        {filteredSubagents.map((s) => {
                          const val =
                            caps.subagents?.find((g) => g.agent_type === s.id)
                              ?.permission ?? ""
                          return (
                            <GrantRow
                              key={s.id}
                              label={s.id}
                              title={s.description ?? s.id}
                              active={Boolean(val)}
                            >
                              <PermissionSelect
                                label={`Subagent ${s.id} permission`}
                                value={val}
                                onChange={(next) => setSubagentPerm(s.id, next)}
                              />
                            </GrantRow>
                          )
                        })}
                      </div>
                    </ConfigSection>
                  )}

                  {filteredMcpServers.length > 0 && (
                    <ConfigSection title="MCP Servers">
                      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                        {filteredMcpServers.map((m) => {
                          const val =
                            caps.mcp_servers?.find((g) => g.server === m.name)
                              ?.permission ?? ""
                          return (
                            <GrantRow
                              key={m.name}
                              label={m.name}
                              active={Boolean(val)}
                            >
                              <PermissionSelect
                                label={`MCP server ${m.name} permission`}
                                value={val}
                                onChange={(next) => setMcpPerm(m.name, next)}
                              />
                            </GrantRow>
                          )
                        })}
                      </div>
                    </ConfigSection>
                  )}

                  {filteredEnvVars.length > 0 && (
                    <ConfigSection title="Environment Variables">
                      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                        {filteredEnvVars.map((env) => {
                          const val =
                            caps.env_vars?.find((g) => g.name === env.key)
                              ?.permission ?? ""
                          return (
                            <GrantRow
                              key={env.key}
                              label={env.key}
                              title={env.description || env.key}
                              active={Boolean(val)}
                            >
                              <PermissionSelect
                                label={`Env ${env.key} permission`}
                                value={val}
                                onChange={(next) => setEnvPerm(env.key, next)}
                              />
                            </GrantRow>
                          )
                        })}
                      </div>
                    </ConfigSection>
                  )}

                  {filteredExternalDirs.length > 0 && (
                    <ConfigSection title="External Directories">
                      <div className="space-y-1.5">
                        {filteredExternalDirs.map((d) => {
                          const val =
                            caps.working_dirs?.find((g) => g.path === d.path)
                              ?.permission ?? ""
                          return (
                            <GrantRow
                              key={d.path}
                              label={d.path}
                              active={Boolean(val)}
                            >
                              <Select
                                value={val || EMPTY_VALUE}
                                onValueChange={(v) =>
                                  setDirPerm(
                                    d.path,
                                    (!v || v === EMPTY_VALUE ? "" : v) as
                                      | HubDirAccess
                                      | "",
                                  )
                                }
                              >
                                <SelectTrigger
                                  size="sm"
                                  aria-label={`Directory ${d.path} access`}
                                  className="w-28 shrink-0"
                                >
                                  <SelectValue>{val || "none"}</SelectValue>
                                </SelectTrigger>
                                <SelectContent alignItemWithTrigger={false}>
                                  <SelectItem value={EMPTY_VALUE}>
                                    none
                                  </SelectItem>
                                  <SelectItem value="read">read</SelectItem>
                                  <SelectItem value="read_write">
                                    read_write
                                  </SelectItem>
                                </SelectContent>
                              </Select>
                            </GrantRow>
                          )
                        })}
                      </div>
                    </ConfigSection>
                  )}

                  {filteredTools.length > 0 && (
                    <ConfigSection title="Workspace Tools">
                      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                        {filteredTools.map((t) => {
                          const val =
                            caps.tools?.find((g) => g.tool === t.id)
                              ?.permission ?? ""
                          return (
                            <GrantRow
                              key={t.id}
                              label={t.id}
                              title={t.description || t.id}
                              badge={
                                t.category === "custom" ? "custom" : undefined
                              }
                              active={Boolean(val)}
                            >
                              <PermissionSelect
                                label={`Tool ${t.id} permission`}
                                value={val}
                                onChange={(next) => setToolPerm(t.id, next)}
                              />
                            </GrantRow>
                          )
                        })}
                      </div>
                    </ConfigSection>
                  )}
                </>
              )}
            </TabsContent>
          </div>
        </Tabs>

        {error && <p className="text-destructive shrink-0 text-xs">{error}</p>}

        <DialogFooter className="border-hairline shrink-0 border-t pt-3">
          <Button type="button" size="sm" variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={submitting}
            onClick={() => void handleSubmit()}
          >
            {submitting
              ? "Saving…"
              : isEditing
                ? "Save changes"
                : "Create worker"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
