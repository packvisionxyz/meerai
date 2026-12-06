import { useEffect, useState } from "react"

import type {
  HubAgentCapabilities,
  HubAgentDto,
  HubCostWindow,
  HubDirAccess,
  HubNotifyMode,
  HubPermissionLevel,
  HubToolProfile,
  HubWorkspaceIsolation,
  ProvidersResponse,
  WorkerTemplateDto,
  WorkspaceCatalogDto,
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
import { Textarea } from "@/components/ui/textarea.tsx"
import { createHubAgent, updateHubAgent } from "@/transport/hub-api.ts"

const EMPTY_VALUE = "__default__"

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
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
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

  if (!open) return null

  const availableModels = (providers?.models ?? []).filter(
    (m) => !provider || m.provider === provider,
  )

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

  const handleSubmit = async () => {
    if (submitting) return
    const parsedTemp = temperature.trim() ? Number(temperature.trim()) : null
    if (
      parsedTemp !== null &&
      (Number.isNaN(parsedTemp) || parsedTemp < 0 || parsedTemp > 2)
    ) {
      setError("Temperature must be between 0.0 and 2.0")
      return
    }
    const parsedCost = maxCostUsd.trim() ? Number(maxCostUsd.trim()) : null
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

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <DialogTitle>
            {isEditing
              ? `Configure ${editingAgent?.name}`
              : "Create Hub Worker"}
          </DialogTitle>
          <DialogDescription>
            {isOrchestrator
              ? "Workspace CEO runs Auto mode: plans goals, delegates to workers, resolves questions, and verifies delivery."
              : "Configure worker identity, model override, isolation, budget, and resource grants."}
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[65svh] space-y-3.5 overflow-y-auto pr-1 text-xs">
          {!isEditing && (
            <div className="space-y-1">
              <label
                htmlFor="agent-form-name"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Worker name
              </label>
              <Input
                id="agent-form-name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="implementer"
                autoFocus
              />
            </div>
          )}

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <div className="space-y-1">
              <label
                htmlFor="agent-form-provider"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Provider override
              </label>
              <Select
                value={provider || EMPTY_VALUE}
                onValueChange={(v) => {
                  setProvider(!v || v === EMPTY_VALUE ? "" : v)
                  setModel("")
                }}
              >
                <SelectTrigger id="agent-form-provider" className="w-full">
                  <SelectValue>
                    {(providers?.providers ?? []).find((p) => p.id === provider)
                      ?.displayName ?? "Workspace default"}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value={EMPTY_VALUE}>Workspace default</SelectItem>
                  {(providers?.providers ?? []).map((p) => (
                    <SelectItem key={p.id} value={p.id}>
                      {p.displayName}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <label
                htmlFor="agent-form-model"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Model override
              </label>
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
                    <SelectItem key={`${m.provider}/${m.id}`} value={m.id}>
                      {m.id}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <label
                htmlFor="agent-form-approval"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Approval mode
              </label>
              <Select
                value={approvalMode}
                disabled={isOrchestrator}
                onValueChange={(v) => {
                  if (v) setApprovalMode(v)
                }}
              >
                <SelectTrigger id="agent-form-approval" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value="ask">ask</SelectItem>
                  <SelectItem value="auto">auto</SelectItem>
                  <SelectItem value="plan">plan</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <label
                htmlFor="agent-form-tool-profile"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Tool profile
              </label>
              <Select
                value={toolProfile}
                onValueChange={(v) => {
                  if (v) setToolProfile(v as HubToolProfile)
                }}
              >
                <SelectTrigger id="agent-form-tool-profile" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value="full">full</SelectItem>
                  <SelectItem value="content">content</SelectItem>
                  <SelectItem value="support">support</SelectItem>
                  <SelectItem value="readonly">readonly</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <label
                htmlFor="agent-form-isolation"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Workspace isolation
              </label>
              <Select
                value={isolation}
                onValueChange={(v) => {
                  if (v) setIsolation(v as HubWorkspaceIsolation)
                }}
              >
                <SelectTrigger id="agent-form-isolation" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value="shared_lock">shared_lock</SelectItem>
                  <SelectItem value="git_worktree">git_worktree</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <label
                htmlFor="agent-form-notify"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Notify manager
              </label>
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
                  <SelectItem value="on_exception">on_exception</SelectItem>
                  <SelectItem value="never">never</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <span className="text-muted-foreground text-2xs block font-medium">
                Effort / Temp
              </span>
              <div className="flex gap-1.5">
                <Input
                  aria-label="Reasoning effort"
                  value={effort}
                  onChange={(e) => setEffort(e.target.value)}
                  placeholder="effort"
                />
                <Input
                  aria-label="Temperature"
                  inputMode="decimal"
                  value={temperature}
                  onChange={(e) => setTemperature(e.target.value)}
                  placeholder="temp"
                />
              </div>
            </div>
            <div className="space-y-1">
              <span className="text-muted-foreground text-2xs block font-medium">
                Max cost USD / window / deadline
              </span>
              <div className="flex gap-1.5">
                <Input
                  aria-label="Max cost USD"
                  inputMode="decimal"
                  value={maxCostUsd}
                  onChange={(e) => setMaxCostUsd(e.target.value)}
                  placeholder="$"
                />
                <Select
                  value={costWindow}
                  onValueChange={(v) => {
                    if (v) setCostWindow(v as HubCostWindow)
                  }}
                >
                  <SelectTrigger
                    aria-label="Cost window"
                    className="w-28 shrink-0"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent alignItemWithTrigger={false}>
                    <SelectItem value="daily">daily</SelectItem>
                    <SelectItem value="monthly">monthly</SelectItem>
                    <SelectItem value="lifetime">lifetime</SelectItem>
                  </SelectContent>
                </Select>
                <Input
                  aria-label="Run deadline seconds"
                  inputMode="numeric"
                  value={deadlineSecs}
                  onChange={(e) => setDeadlineSecs(e.target.value)}
                  placeholder="secs"
                />
              </div>
            </div>
          </div>

          <div className="space-y-1">
            <label
              htmlFor="agent-form-instructions"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Instructions
            </label>
            <Textarea
              id="agent-form-instructions"
              value={instructions}
              onChange={(e) => setInstructions(e.target.value)}
              rows={4}
              placeholder="Role prompt and constraints…"
            />
          </div>

          {catalog && (
            <div className="border-border bg-surface-subtle/60 space-y-2.5 rounded-2xl border p-3.5">
              <div className="text-muted-foreground font-medium">
                Capability Grants
              </div>

              {catalog.subagents.length > 0 && (
                <div className="space-y-1">
                  <div className="text-faint text-2xs">Subagents</div>
                  <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
                    {catalog.subagents.map((s) => {
                      const val =
                        caps.subagents?.find((g) => g.agent_type === s.id)
                          ?.permission ?? ""
                      return (
                        <div
                          key={s.id}
                          className="flex items-center justify-between gap-2 py-1"
                        >
                          <span className="text-2xs truncate font-mono">
                            {s.id}
                          </span>
                          <Select
                            value={val || EMPTY_VALUE}
                            onValueChange={(v) =>
                              setSubagentPerm(
                                s.id,
                                (!v || v === EMPTY_VALUE ? "" : v) as
                                  | HubPermissionLevel
                                  | "",
                              )
                            }
                          >
                            <SelectTrigger size="sm" className="w-24">
                              <SelectValue>{val || "inherit"}</SelectValue>
                            </SelectTrigger>
                            <SelectContent alignItemWithTrigger={false}>
                              <SelectItem value={EMPTY_VALUE}>
                                inherit
                              </SelectItem>
                              <SelectItem value="allow">allow</SelectItem>
                              <SelectItem value="ask">ask</SelectItem>
                              <SelectItem value="deny">deny</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      )
                    })}
                  </div>
                </div>
              )}

              {catalog.mcp_servers.length > 0 && (
                <div className="space-y-1">
                  <div className="text-faint text-2xs">MCP Servers</div>
                  <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
                    {catalog.mcp_servers.map((m) => {
                      const val =
                        caps.mcp_servers?.find((g) => g.server === m.name)
                          ?.permission ?? ""
                      return (
                        <div
                          key={m.name}
                          className="flex items-center justify-between gap-2 py-1"
                        >
                          <span className="text-2xs truncate font-mono">
                            {m.name}
                          </span>
                          <Select
                            value={val || EMPTY_VALUE}
                            onValueChange={(v) =>
                              setMcpPerm(
                                m.name,
                                (!v || v === EMPTY_VALUE ? "" : v) as
                                  | HubPermissionLevel
                                  | "",
                              )
                            }
                          >
                            <SelectTrigger size="sm" className="w-24">
                              <SelectValue>{val || "inherit"}</SelectValue>
                            </SelectTrigger>
                            <SelectContent alignItemWithTrigger={false}>
                              <SelectItem value={EMPTY_VALUE}>
                                inherit
                              </SelectItem>
                              <SelectItem value="allow">allow</SelectItem>
                              <SelectItem value="ask">ask</SelectItem>
                              <SelectItem value="deny">deny</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      )
                    })}
                  </div>
                </div>
              )}

              {catalog.tools.length > 0 && (
                <div className="space-y-1">
                  <div className="text-faint text-2xs">Workspace Tools</div>
                  <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
                    {catalog.tools.map((t) => {
                      const val =
                        caps.tools?.find((g) => g.tool === t.id)?.permission ??
                        ""
                      return (
                        <div
                          key={t.id}
                          className="flex items-center justify-between gap-2 py-1"
                        >
                          <span className="text-2xs truncate font-mono">
                            {t.id}
                          </span>
                          <Select
                            value={val || EMPTY_VALUE}
                            onValueChange={(v) =>
                              setToolPerm(
                                t.id,
                                (!v || v === EMPTY_VALUE ? "" : v) as
                                  | HubPermissionLevel
                                  | "",
                              )
                            }
                          >
                            <SelectTrigger size="sm" className="w-24">
                              <SelectValue>{val || "inherit"}</SelectValue>
                            </SelectTrigger>
                            <SelectContent alignItemWithTrigger={false}>
                              <SelectItem value={EMPTY_VALUE}>
                                inherit
                              </SelectItem>
                              <SelectItem value="allow">allow</SelectItem>
                              <SelectItem value="ask">ask</SelectItem>
                              <SelectItem value="deny">deny</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      )
                    })}
                  </div>
                </div>
              )}

              {catalog.external_dirs.length > 0 && (
                <div className="space-y-1">
                  <div className="text-faint text-2xs">
                    External Directories
                  </div>
                  {catalog.external_dirs.map((d) => {
                    const val =
                      caps.working_dirs?.find((g) => g.path === d.path)
                        ?.permission ?? ""
                    return (
                      <div
                        key={d.path}
                        className="flex items-center justify-between gap-2 py-1"
                      >
                        <span className="text-2xs truncate font-mono">
                          {d.path}
                        </span>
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
                          <SelectTrigger size="sm" className="w-28">
                            <SelectValue>{val || "none"}</SelectValue>
                          </SelectTrigger>
                          <SelectContent alignItemWithTrigger={false}>
                            <SelectItem value={EMPTY_VALUE}>none</SelectItem>
                            <SelectItem value="read">read</SelectItem>
                            <SelectItem value="read_write">
                              read_write
                            </SelectItem>
                          </SelectContent>
                        </Select>
                      </div>
                    )
                  })}
                </div>
              )}

              {catalog.env_vars.length > 0 && (
                <div className="space-y-1">
                  <div className="text-faint text-2xs">
                    Environment Variables
                  </div>
                  <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
                    {catalog.env_vars.map((env) => {
                      const val =
                        caps.env_vars?.find((g) => g.name === env.key)
                          ?.permission ?? ""
                      return (
                        <div
                          key={env.key}
                          className="flex items-center justify-between gap-2 py-1"
                        >
                          <span className="text-2xs truncate font-mono">
                            {env.key}
                          </span>
                          <Select
                            value={val || EMPTY_VALUE}
                            onValueChange={(v) =>
                              setEnvPerm(
                                env.key,
                                (!v || v === EMPTY_VALUE ? "" : v) as
                                  | HubPermissionLevel
                                  | "",
                              )
                            }
                          >
                            <SelectTrigger size="sm" className="w-24">
                              <SelectValue>{val || "inherit"}</SelectValue>
                            </SelectTrigger>
                            <SelectContent alignItemWithTrigger={false}>
                              <SelectItem value={EMPTY_VALUE}>
                                inherit
                              </SelectItem>
                              <SelectItem value="allow">allow</SelectItem>
                              <SelectItem value="ask">ask</SelectItem>
                              <SelectItem value="deny">deny</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      )
                    })}
                  </div>
                </div>
              )}
            </div>
          )}

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter>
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
