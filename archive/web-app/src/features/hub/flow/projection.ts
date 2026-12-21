import type {
  HubActivityKind,
  HubAgentActivityDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionLevel,
  HubPermissionRequestDto,
  HubRunDto,
  HubTaskDto,
  InboxItemDto,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

export type FlowLane = "manager" | "workers" | "subagents"

export type FlowNodeKind = "orchestrator" | "worker" | "subagent"

export type FlowEdgeKind = "manages" | "subagent"

export type FlowNodeStatus =
  | "idle"
  | "running"
  | "paused"
  | "blocked"
  | "error"
  | "disabled"

export type FlowBubbleKind =
  | "idle"
  | "working"
  | "thought"
  | "inform"
  | "question"
  | "error"

export type FlowEdgeDirection = "forward" | "reverse"

export interface FlowNodeItem {
  id: string
  kind: FlowNodeKind
  lane: FlowLane
  title: string
  subtitle: string
  badge: string | null
  status: FlowNodeStatus
  costUsd: number
  pendingCount: number
  ongoingTaskCount: number
  doneTaskCount: number
  runningRunCount: number
  subagentCount: number
  subagentsExpanded: boolean
  activeTool?: string | null
  liveActivityKind?: HubActivityKind | null
  liveSummary?: string | null
  currentTaskTitle?: string | null
  agentId?: string
  agentName?: string
  parentAgentId?: string
  parentAgentName?: string
  resourceKey?: string
  resourceCategory?: "subagent"
}

export interface FlowEdgeItem {
  id: string
  source: string
  target: string
  sourceHandle: string
  targetHandle: string
  kind: FlowEdgeKind
  fromLabel: string
  toLabel: string
  direction: FlowEdgeDirection
  bubbleKind: FlowBubbleKind
  bubbleText: string
  label: string
  permission?: HubPermissionLevel
  animated: boolean
  status: "normal" | "warning" | "error" | "disabled"
  deletable: boolean
  agentId?: string
  targetAgentId?: string
  resourceKey?: string
  resourceCategory?: "subagent"
}

export interface FlowGraph {
  workspace: string
  nodes: FlowNodeItem[]
  edges: FlowEdgeItem[]
  warnings: string[]
}

export interface ProjectHubGraphInput {
  workspace: string
  agents: HubAgentDto[]
  runs: HubRunDto[]
  tasks?: HubTaskDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  catalog: WorkspaceCatalogDto | null
  activitiesByAgent?: Record<string, HubAgentActivityDto>
  expandedSubagentOwners?: Set<string>
  showAllSubagents?: boolean
}

export type FlowConnectionPlan =
  | {
      valid: true
      action: "grant_subagent"
      agentId: string
      agentName: string
      agentType: string
    }
  | {
      valid: false
      reason: string
    }

export const agentNodeId = (name: string) => `agent:${name}`
export const subagentNodeId = (ownerName: string, agentType: string) =>
  `subagent:${ownerName}:${agentType}`

function isRunActive(state: HubRunDto["state"]): boolean {
  return state === "running" || state === "queued"
}

function summarizePendingByAgent(
  workspace: string,
  inbox: InboxItemDto[],
  permissionRequests: HubPermissionRequestDto[],
  envRequests: HubEnvRequestDto[],
): Map<string, { count: number; detail: string }> {
  const map = new Map<string, { count: number; detail: string }>()
  const add = (agentId: string, detail: string) => {
    const prev = map.get(agentId)
    map.set(agentId, {
      count: (prev?.count ?? 0) + 1,
      detail: prev?.detail || detail,
    })
  }
  for (const item of inbox) {
    if (item.workspace !== workspace) continue
    const q = item.questions?.[0]?.question
    const title = item.preview?.title
    add(agentIdOrFallback(item.agent_id), q || title || `Needs ${item.kind}`)
  }
  for (const req of permissionRequests) {
    if (
      req.workspace === workspace &&
      (req.status === "pending_orchestrator" || req.status === "escalated")
    ) {
      add(req.worker_id, `Needs ${req.kind}: ${req.target}`)
    }
  }
  for (const req of envRequests) {
    if (
      req.workspace === workspace &&
      (req.status === "pending_orchestrator" ||
        req.status === "pending_user" ||
        req.status === "escalated")
    ) {
      add(req.worker_id, `Needs env ${req.key}`)
    }
  }
  return map
}

function agentIdOrFallback(id: string): string {
  return id
}

function clipText(raw: string | null | undefined, max = 64): string {
  const text = (raw ?? "").replace(/\s+/g, " ").trim()
  if (!text) return ""
  return text.length <= max ? text : `${text.slice(0, max - 1)}…`
}

function runRecency(run: HubRunDto): number {
  return run.ended_at_ms ?? run.last_event_at_ms ?? run.started_at_ms
}

function activeFailedRun(runs: HubRunDto[]): HubRunDto | null {
  let latest: HubRunDto | null = null
  for (const run of runs) {
    if (run.state !== "failed" || run.dismissed_at_ms != null) continue
    if (!latest || runRecency(run) > runRecency(latest)) {
      latest = run
    }
  }
  if (!latest) return null
  const failedAt = runRecency(latest)
  if (runs.some((run) => run.state === "done" && runRecency(run) > failedAt)) {
    return null
  }
  return latest
}

function resolveAgentStatus(
  agent: HubAgentDto,
  runs: HubRunDto[],
  pendingCount: number,
  activity?: HubAgentActivityDto,
): FlowNodeStatus {
  if (
    runs.some((r) => r.agent_id === agent.id && isRunActive(r.state)) ||
    activity?.kind === "working" ||
    activity?.kind === "thinking"
  ) {
    return "running"
  }
  if (
    runs.some((r) => r.agent_id === agent.id && r.state === "parked") ||
    pendingCount > 0 ||
    activity?.kind === "waiting"
  ) {
    return "blocked"
  }
  if (agent.state === "paused") {
    return "paused"
  }
  if (activity?.kind === "error" || activeFailedRun(runs.filter((r) => r.agent_id === agent.id))) {
    return "error"
  }
  return "idle"
}

function sumAgentCost(agentId: string, runs: HubRunDto[]): number {
  let total = 0
  for (const run of runs) {
    if (run.agent_id === agentId && typeof run.est_cost_usd === "number") {
      total += run.est_cost_usd
    }
  }
  return total
}

function pushUniqueNode(map: Map<string, FlowNodeItem>, node: FlowNodeItem) {
  if (!map.has(node.id)) {
    map.set(node.id, node)
  }
}

export function projectHubGraph(input: ProjectHubGraphInput): FlowGraph {
  const { workspace, catalog } = input
  const wsAgents = input.agents.filter((a) => a.workspace === workspace)
  const agentById = new Map(wsAgents.map((a) => [a.id, a]))
  const wsRuns = input.runs.filter((r) => agentById.has(r.agent_id))
  const wsTasks = (input.tasks ?? []).filter((t) => t.workspace === workspace)
  const pendingByAgent = summarizePendingByAgent(
    workspace,
    input.inbox,
    input.permissionRequests,
    input.envRequests,
  )
  const activities = input.activitiesByAgent ?? {}
  const showAllSubagents = input.showAllSubagents ?? false
  const expandedOwners = input.expandedSubagentOwners ?? new Set<string>()
  const catalogSubagents = new Map(
    (catalog?.subagents ?? []).map((s) => [s.id, s]),
  )

  const nodeMap = new Map<string, FlowNodeItem>()
  const edges: FlowEdgeItem[] = []

  const orchestrators = wsAgents.filter((a) => a.role === "orchestrator")
  const workers = wsAgents.filter((a) => a.role === "worker")
  const primaryOrch = orchestrators[0] ?? null
  const allAgents = [...orchestrators, ...workers]

  for (const agent of allAgents) {
    const aNodeId = agentNodeId(agent.name)
    const pendingInfo = pendingByAgent.get(agent.id)
    const pendingCount = pendingInfo?.count ?? 0
    const activity = activities[agent.id]
    const agentRuns = wsRuns.filter((r) => r.agent_id === agent.id)
    const runningRunCount = agentRuns.filter((r) => isRunActive(r.state)).length
    const status = resolveAgentStatus(agent, agentRuns, pendingCount, activity)
    const costUsd = sumAgentCost(agent.id, wsRuns)
    const modelLabel = [agent.provider, agent.model].filter(Boolean).join("/")

    const agentTasks =
      agent.role === "orchestrator"
        ? wsTasks
        : wsTasks.filter((t) => t.assigned_agent_id === agent.id)
    const ongoingTasks = agentTasks.filter(
      (t) => t.status === "open" || t.status === "in_progress" || t.status === "blocked",
    )
    const doneTasks = agentTasks.filter((t) => t.status === "done")
    const currentTask =
      ongoingTasks.find((t) => t.status === "in_progress") ??
      ongoingTasks[0] ??
      null

    const grantedSubagents = (agent.capabilities?.subagents ?? []).filter(
      (g) => g.permission !== "deny",
    )
    const activeSub = activity?.active_subagent ?? null
    const subagentKeys = new Set(grantedSubagents.map((g) => g.agent_type))
    if (activeSub) subagentKeys.add(activeSub)

    const subagentsExpanded = showAllSubagents || expandedOwners.has(agent.id)
    const latestFailedRun = activeFailedRun(agentRuns)
    const errorSummary =
      activity?.kind === "error"
        ? activity.summary
        : latestFailedRun?.error || "Run failed"
    const liveSummary =
      status === "error"
        ? clipText(errorSummary, 72)
        : activity?.summary
          ? clipText(activity.summary, 72)
          : !subagentsExpanded && activeSub && !activity?.active_tool
            ? `Running ${activeSub}`
            : null

    pushUniqueNode(nodeMap, {
      id: aNodeId,
      kind: agent.role === "orchestrator" ? "orchestrator" : "worker",
      lane: agent.role === "orchestrator" ? "manager" : "workers",
      title: agent.name,
      subtitle: modelLabel,
      badge: agent.role === "orchestrator" ? "Manager" : null,
      status,
      costUsd,
      pendingCount,
      ongoingTaskCount: ongoingTasks.length,
      doneTaskCount: doneTasks.length,
      runningRunCount,
      subagentCount: subagentKeys.size,
      subagentsExpanded,
      activeTool: activity?.active_tool ?? null,
      liveActivityKind: activity?.kind ?? null,
      liveSummary,
      currentTaskTitle: currentTask?.title ?? null,
      agentId: agent.id,
      agentName: agent.name,
    })

    if (agent.role === "worker" && primaryOrch) {
      const activeRun = agentRuns.find((r) => isRunActive(r.state)) ?? null

      let direction: FlowEdgeDirection = "forward"
      let bubbleKind: FlowBubbleKind = "idle"
      let fromLabel = primaryOrch.name
      let toLabel = agent.name
      let bubbleText = currentTask?.title
        ? clipText(currentTask.title, 44)
        : ""

      if (pendingCount > 0 && pendingInfo) {
        direction = "reverse"
        bubbleKind = "question"
        fromLabel = agent.name
        toLabel = primaryOrch.name
        bubbleText = clipText(pendingInfo.detail, 56)
      } else if (status === "error") {
        direction = "reverse"
        bubbleKind = "error"
        fromLabel = agent.name
        toLabel = primaryOrch.name
        bubbleText = clipText(errorSummary, 56)
      } else if (activity && activity.kind !== "idle") {
        if (activity.kind === "thinking") {
          direction = "forward"
          bubbleKind = "thought"
          fromLabel = agent.name
          toLabel = agent.name
          bubbleText = clipText(activity.summary, 56) || "Thinking…"
        } else if (
          activity.kind === "inform" &&
          activity.direction === "to_manager"
        ) {
          direction = "reverse"
          bubbleKind = "inform"
          fromLabel = agent.name
          toLabel = primaryOrch.name
          bubbleText = clipText(activity.summary, 56) || "Reporting to manager"
        } else if (activity.kind === "working") {
          direction = "forward"
          bubbleKind = "working"
          fromLabel = primaryOrch.name
          toLabel = agent.name
          bubbleText =
            clipText(activity.summary, 56) ||
            clipText(currentTask?.title || activeRun?.prompt, 56) ||
            "Working…"
        } else {
          direction = "forward"
          bubbleKind = "inform"
          fromLabel = primaryOrch.name
          toLabel = agent.name
          bubbleText = clipText(activity.summary, 56) || "Updating"
        }
      } else if (activeRun) {
        direction = "forward"
        bubbleKind = "working"
        fromLabel = primaryOrch.name
        toLabel = agent.name
        bubbleText =
          clipText(currentTask?.title || activeRun.prompt, 56) || "Working…"
      }

      edges.push({
        id: `edge:${agentNodeId(primaryOrch.name)}->${aNodeId}`,
        source: agentNodeId(primaryOrch.name),
        target: aNodeId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "manages",
        fromLabel,
        toLabel,
        direction,
        bubbleKind,
        bubbleText,
        label: bubbleText,
        animated:
          bubbleKind === "working" ||
          bubbleKind === "thought" ||
          (bubbleKind === "inform" && direction === "reverse"),
        status:
          status === "paused"
            ? "disabled"
            : bubbleKind === "error"
              ? "error"
              : bubbleKind === "question"
                ? "warning"
                : "normal",
        deletable: false,
        agentId: primaryOrch.id,
        targetAgentId: agent.id,
      })
    }

    if (subagentsExpanded) {
      for (const agentType of subagentKeys) {
        const grant = (agent.capabilities?.subagents ?? []).find(
          (g) => g.agent_type === agentType,
        )
        const cat = catalogSubagents.get(agentType)
        const isLiveSub = activeSub === agentType
        const subId = subagentNodeId(agent.name, agentType)
        const perm: HubPermissionLevel = grant?.permission ?? "allow"
        const subStatus: FlowNodeStatus = isLiveSub
          ? "running"
          : cat && !cat.enabled
            ? "disabled"
            : "idle"

        pushUniqueNode(nodeMap, {
          id: subId,
          kind: "subagent",
          lane: "subagents",
          title: agentType,
          subtitle: "",
          badge: null,
          status: subStatus,
          costUsd: 0,
          pendingCount: 0,
          ongoingTaskCount: 0,
          doneTaskCount: 0,
          runningRunCount: isLiveSub ? 1 : 0,
          subagentCount: 0,
          subagentsExpanded: false,
          activeTool: isLiveSub ? activity?.active_tool : null,
          liveActivityKind: isLiveSub ? "working" : null,
          liveSummary: isLiveSub
            ? clipText(activity?.summary, 64)
            : null,
          parentAgentId: agent.id,
          parentAgentName: agent.name,
          resourceKey: agentType,
          resourceCategory: "subagent",
        })

        const subBubbleText = isLiveSub
          ? clipText(activity?.summary, 44) || `Running ${agentType}`
          : ""
        edges.push({
          id: `edge:${aNodeId}->${subId}`,
          source: aNodeId,
          target: subId,
          sourceHandle: "out",
          targetHandle: "in",
          kind: "subagent",
          fromLabel: agent.name,
          toLabel: agentType,
          direction: "forward",
          bubbleKind: isLiveSub ? "working" : "idle",
          bubbleText: subBubbleText,
          label: subBubbleText,
          permission: perm,
          animated: isLiveSub,
          status:
            perm === "deny"
              ? "disabled"
              : perm === "ask"
                ? "warning"
                : "normal",
          deletable: Boolean(grant),
          agentId: agent.id,
          resourceKey: agentType,
          resourceCategory: "subagent",
        })
      }
    }
  }

  return {
    workspace,
    nodes: [...nodeMap.values()],
    edges,
    warnings: catalog?.warnings ?? [],
  }
}

export function validateFlowConnection(
  graph: FlowGraph,
  sourceId: string,
  targetId: string,
): FlowConnectionPlan {
  if (sourceId === targetId) {
    return { valid: false, reason: "Cannot connect a node to itself." }
  }
  const source = graph.nodes.find((n) => n.id === sourceId)
  const target = graph.nodes.find((n) => n.id === targetId)
  if (!source || !target) {
    return { valid: false, reason: "Unknown source or target node." }
  }
  if (graph.edges.some((e) => e.source === sourceId && e.target === targetId)) {
    return {
      valid: false,
      reason: `${source.title} is already connected to ${target.title}.`,
    }
  }
  if (source.kind === "worker" && target.kind === "worker") {
    return {
      valid: false,
      reason:
        "Hub is a 2-level org: workers report to the manager and manage their own subagents.",
    }
  }
  if (
    (source.kind === "orchestrator" || source.kind === "worker") &&
    target.kind === "subagent" &&
    source.agentId &&
    target.resourceKey
  ) {
    return {
      valid: true,
      action: "grant_subagent",
      agentId: source.agentId,
      agentName: source.agentName ?? source.title,
      agentType: target.resourceKey,
    }
  }
  return {
    valid: false,
    reason: "Connect a worker to a subagent, or manage delegations from the Worker Inspector.",
  }
}
