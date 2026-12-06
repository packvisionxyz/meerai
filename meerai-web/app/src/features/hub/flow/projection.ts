import type {
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  HubTriggerDto,
  HubWorkspaceLinkDto,
  InboxItemDto,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

export type FlowLane =
  | "inputs"
  | "manager"
  | "workers"
  | "subagents"
  | "resources"
  | "links"

export type FlowNodeKind =
  | "chat"
  | "telegram"
  | "trigger"
  | "orchestrator"
  | "worker"
  | "subagent"
  | "mcp"
  | "tool"
  | "dir"
  | "env"
  | "link"

export type FlowEdgeKind =
  | "channel"
  | "trigger"
  | "manages"
  | "subagent"
  | "mcp"
  | "tool"
  | "dir"
  | "env"
  | "link"

export type FlowNodeStatus =
  | "idle"
  | "running"
  | "paused"
  | "blocked"
  | "error"
  | "disabled"
  | "untrusted"

export type FlowResourceCategory = "subagent" | "mcp" | "tool" | "dir" | "env"

export type FlowEdgePermission =
  | "allow"
  | "ask"
  | "deny"
  | "none"
  | "read"
  | "read_write"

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
  agentId?: string
  agentName?: string
  triggerId?: string
  resourceKey?: string
  resourceCategory?: FlowResourceCategory
  workspace?: string
}

export interface FlowEdgeItem {
  id: string
  source: string
  target: string
  sourceHandle: string
  targetHandle: string
  kind: FlowEdgeKind
  label: string
  permission?: FlowEdgePermission
  animated: boolean
  status: "normal" | "warning" | "error" | "disabled"
  deletable: boolean
  agentId?: string
  triggerId?: string
  resourceKey?: string
  resourceCategory?: FlowResourceCategory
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
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  catalog: WorkspaceCatalogDto | null
  links: HubWorkspaceLinkDto[]
}

export type FlowConnectionPlan =
  | {
      valid: true
      action: "rewire_trigger"
      triggerId: string
      targetAgentId: string
      targetAgentName: string
    }
  | {
      valid: true
      action: "grant_capability"
      agentId: string
      agentName: string
      resourceCategory: FlowResourceCategory
      resourceKey: string
    }
  | {
      valid: false
      reason: string
    }

export interface RunTraceHighlight {
  nodeIds: Set<string>
  edgeIds: Set<string>
}

export const triggerNodeId = (id: string) => `trigger:${id}`
export const agentNodeId = (name: string) => `agent:${name}`
export const subagentNodeId = (id: string) => `subagent:${id}`
export const mcpNodeId = (server: string) => `mcp:${server}`
export const toolNodeId = (id: string) => `tool:${id}`
export const dirNodeId = (path: string) => `dir:${path}`
export const envNodeId = (key: string) => `env:${key}`
export const linkNodeId = (workspace: string) => `link:${workspace}`

function isRunActive(state: HubRunDto["state"]): boolean {
  return state === "running" || state === "queued"
}

function summarizePendingByAgent(
  workspace: string,
  inbox: InboxItemDto[],
  permissionRequests: HubPermissionRequestDto[],
  envRequests: HubEnvRequestDto[],
): Map<string, number> {
  const counts = new Map<string, number>()
  const bump = (agentId: string) =>
    counts.set(agentId, (counts.get(agentId) ?? 0) + 1)
  for (const item of inbox) {
    if (item.workspace === workspace) bump(item.agent_id)
  }
  for (const req of permissionRequests) {
    if (
      req.workspace === workspace &&
      (req.status === "pending_orchestrator" || req.status === "escalated")
    ) {
      bump(req.worker_id)
    }
  }
  for (const req of envRequests) {
    if (
      req.workspace === workspace &&
      (req.status === "pending_orchestrator" ||
        req.status === "pending_user" ||
        req.status === "escalated")
    ) {
      bump(req.worker_id)
    }
  }
  return counts
}

function resolveAgentStatus(
  agent: HubAgentDto,
  runs: HubRunDto[],
  pendingCount: number,
): FlowNodeStatus {
  if (runs.some((r) => r.agent_id === agent.id && isRunActive(r.state))) {
    return "running"
  }
  if (
    runs.some((r) => r.agent_id === agent.id && r.state === "parked") ||
    pendingCount > 0
  ) {
    return "blocked"
  }
  if (agent.state === "paused") {
    return "paused"
  }
  if (runs.some((r) => r.agent_id === agent.id && r.state === "failed")) {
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
  const wsTriggers = input.triggers.filter((t) => agentById.has(t.agent_id))
  const pendingByAgent = summarizePendingByAgent(
    workspace,
    input.inbox,
    input.permissionRequests,
    input.envRequests,
  )

  const nodeMap = new Map<string, FlowNodeItem>()
  const edges: FlowEdgeItem[] = []

  const orchestrators = wsAgents.filter((a) => a.role === "orchestrator")
  const workers = wsAgents.filter((a) => a.role === "worker")
  const primaryOrch = orchestrators[0] ?? null

  pushUniqueNode(nodeMap, {
    id: "chat",
    kind: "chat",
    lane: "inputs",
    title: "Web Chat",
    subtitle: primaryOrch
      ? `Direct -> ${primaryOrch.name}`
      : "No orchestrator assigned",
    badge: "live",
    status: "idle",
    costUsd: 0,
    pendingCount: 0,
  })

  if (catalog?.telegram?.configured) {
    const tg = catalog.telegram
    const status: FlowNodeStatus =
      tg.trust_state !== "trusted"
        ? "untrusted"
        : tg.last_error
          ? "error"
          : tg.enabled
            ? "idle"
            : "disabled"
    pushUniqueNode(nodeMap, {
      id: "telegram",
      kind: "telegram",
      lane: "inputs",
      title: tg.bot_username ? `@${tg.bot_username}` : "Telegram Bridge",
      subtitle:
        tg.trust_state !== "trusted"
          ? "Needs SHA-256 trust"
          : tg.connected
            ? "Polling connected"
            : tg.enabled
              ? "Enabled"
              : "Disabled",
      badge:
        tg.trust_state === "trusted"
          ? tg.connected
            ? "connected"
            : "bridge"
          : "untrusted",
      status,
      costUsd: 0,
      pendingCount: 0,
    })
  }

  for (const trig of wsTriggers) {
    const tNodeId = triggerNodeId(trig.id)
    const targetAgent = agentById.get(trig.agent_id)
    const activeRun = wsRuns.some(
      (r) => r.trigger_id === trig.id && isRunActive(r.state),
    )
    pushUniqueNode(nodeMap, {
      id: tNodeId,
      kind: "trigger",
      lane: "inputs",
      title: trig.kind === "webhook" ? "Webhook" : `Cron ${trig.spec}`,
      subtitle: trig.timezone
        ? `${trig.spec} (${trig.timezone})`
        : trig.prompt.slice(0, 48) || trig.spec,
      badge:
        trig.kind === "webhook"
          ? trig.auth_mode
          : trig.enabled
            ? "cron"
            : "paused",
      status: !trig.enabled ? "disabled" : activeRun ? "running" : "idle",
      costUsd: 0,
      pendingCount: 0,
      triggerId: trig.id,
      agentId: trig.agent_id,
    })
    if (targetAgent) {
      edges.push({
        id: `edge:${tNodeId}->${agentNodeId(targetAgent.name)}`,
        source: tNodeId,
        target: agentNodeId(targetAgent.name),
        sourceHandle: "out",
        targetHandle: "in",
        kind: "trigger",
        label: trig.kind === "webhook" ? "webhook" : "cron",
        animated: trig.enabled && activeRun,
        status: trig.enabled ? "normal" : "disabled",
        deletable: false,
        triggerId: trig.id,
        agentId: targetAgent.id,
      })
    }
  }

  if (catalog) {
    for (const sub of catalog.subagents) {
      pushUniqueNode(nodeMap, {
        id: subagentNodeId(sub.id),
        kind: "subagent",
        lane: "subagents",
        title: sub.id,
        subtitle: sub.description ?? (sub.model || sub.source),
        badge: sub.read_only ? "read-only" : sub.builtin ? "builtin" : "custom",
        status: sub.enabled ? "idle" : "disabled",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: sub.id,
        resourceCategory: "subagent",
      })
    }
    for (const mcp of catalog.mcp_servers) {
      const mcpStatus: FlowNodeStatus = !mcp.enabled
        ? "disabled"
        : mcp.auth_status === "failed"
          ? "error"
          : mcp.auth_status === "needs_auth"
            ? "untrusted"
            : "idle"
      pushUniqueNode(nodeMap, {
        id: mcpNodeId(mcp.name),
        kind: "mcp",
        lane: "resources",
        title: mcp.name,
        subtitle: `${mcp.transport} · ${mcp.tools.length} tool${mcp.tools.length === 1 ? "" : "s"}`,
        badge: mcp.read_only ? "MCP ro" : "MCP",
        status: mcpStatus,
        costUsd: 0,
        pendingCount: 0,
        resourceKey: mcp.name,
        resourceCategory: "mcp",
      })
    }
    for (const tool of catalog.tools) {
      pushUniqueNode(nodeMap, {
        id: toolNodeId(tool.id),
        kind: "tool",
        lane: "resources",
        title: tool.name || tool.id,
        subtitle: `${tool.category} · ${tool.effect}`,
        badge: "tool",
        status: tool.enabled ? "idle" : "disabled",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: tool.id,
        resourceCategory: "tool",
      })
    }
    for (const dir of catalog.external_dirs) {
      pushUniqueNode(nodeMap, {
        id: dirNodeId(dir.path),
        kind: "dir",
        lane: "resources",
        title: dir.path.split("/").filter(Boolean).pop() || dir.path,
        subtitle: dir.path,
        badge: `dir:${dir.permission}`,
        status: "idle",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: dir.path,
        resourceCategory: "dir",
      })
    }
    for (const env of catalog.env_vars) {
      pushUniqueNode(nodeMap, {
        id: envNodeId(env.key),
        kind: "env",
        lane: "resources",
        title: env.key,
        subtitle:
          env.description ||
          (env.is_secret ? "Secret in vault" : "Workspace variable"),
        badge: env.is_set ? (env.is_secret ? "secret" : "env") : "unset",
        status: env.is_set ? "idle" : "blocked",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: env.key,
        resourceCategory: "env",
      })
    }
  }

  for (const link of input.links) {
    if (link.from_workspace !== workspace && link.to_workspace !== workspace)
      continue
    const peer =
      link.from_workspace === workspace
        ? link.to_workspace
        : link.from_workspace
    const lNodeId = linkNodeId(peer)
    pushUniqueNode(nodeMap, {
      id: lNodeId,
      kind: "link",
      lane: "links",
      title: peer.split("/").filter(Boolean).pop() || peer,
      subtitle: peer,
      badge: link.enabled ? "linked" : "disabled",
      status: link.enabled ? "idle" : "disabled",
      costUsd: 0,
      pendingCount: 0,
      workspace: peer,
    })
    if (primaryOrch) {
      edges.push({
        id: `edge:${agentNodeId(primaryOrch.name)}->${lNodeId}`,
        source: agentNodeId(primaryOrch.name),
        target: lNodeId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "link",
        label: link.from_workspace === workspace ? "outbound" : "inbound",
        animated: false,
        status: link.enabled ? "normal" : "disabled",
        deletable: false,
        agentId: primaryOrch.id,
        resourceKey: peer,
      })
    }
  }

  const allAgents = [...orchestrators, ...workers]
  for (const agent of allAgents) {
    const aNodeId = agentNodeId(agent.name)
    const pendingCount = pendingByAgent.get(agent.id) ?? 0
    const status = resolveAgentStatus(agent, wsRuns, pendingCount)
    const costUsd = sumAgentCost(agent.id, wsRuns)
    const modelLabel =
      [agent.provider, agent.model].filter(Boolean).join("/") ||
      "workspace default"
    pushUniqueNode(nodeMap, {
      id: aNodeId,
      kind: agent.role === "orchestrator" ? "orchestrator" : "worker",
      lane: agent.role === "orchestrator" ? "manager" : "workers",
      title: agent.name,
      subtitle: modelLabel,
      badge:
        agent.role === "orchestrator"
          ? "orchestrator"
          : `${agent.tool_profile} · ${agent.approval_mode}`,
      status,
      costUsd,
      pendingCount,
      agentId: agent.id,
      agentName: agent.name,
    })

    if (agent.role === "orchestrator") {
      edges.push({
        id: `edge:chat->${aNodeId}`,
        source: "chat",
        target: aNodeId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "channel",
        label: "chat",
        animated: status === "running",
        status: "normal",
        deletable: false,
        agentId: agent.id,
      })
      if (nodeMap.has("telegram")) {
        const tg = catalog?.telegram
        edges.push({
          id: `edge:telegram->${aNodeId}`,
          source: "telegram",
          target: aNodeId,
          sourceHandle: "out",
          targetHandle: "in",
          kind: "channel",
          label: "telegram",
          animated: Boolean(
            tg?.enabled && tg.connected && status === "running",
          ),
          status:
            tg?.trust_state !== "trusted"
              ? "warning"
              : tg?.last_error
                ? "error"
                : tg?.enabled
                  ? "normal"
                  : "disabled",
          deletable: false,
          agentId: agent.id,
        })
      }
    } else if (primaryOrch) {
      edges.push({
        id: `edge:${agentNodeId(primaryOrch.name)}->${aNodeId}`,
        source: agentNodeId(primaryOrch.name),
        target: aNodeId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "manages",
        label: "delegates",
        animated: status === "running",
        status:
          status === "paused"
            ? "disabled"
            : status === "error"
              ? "error"
              : "normal",
        deletable: false,
        agentId: agent.id,
      })
    }

    const caps = agent.capabilities
    if (!caps) continue

    for (const grant of caps.subagents ?? []) {
      const targetId = subagentNodeId(grant.agent_type)
      pushUniqueNode(nodeMap, {
        id: targetId,
        kind: "subagent",
        lane: "subagents",
        title: grant.agent_type,
        subtitle: "Agent subagent",
        badge: "subagent",
        status: "idle",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: grant.agent_type,
        resourceCategory: "subagent",
      })
      edges.push({
        id: `edge:${aNodeId}->${targetId}`,
        source: aNodeId,
        target: targetId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "subagent",
        label: grant.permission,
        permission: grant.permission,
        animated: status === "running" && grant.permission === "allow",
        status:
          grant.permission === "deny"
            ? "disabled"
            : grant.permission === "ask"
              ? "warning"
              : "normal",
        deletable: true,
        agentId: agent.id,
        resourceKey: grant.agent_type,
        resourceCategory: "subagent",
      })
    }

    for (const grant of caps.mcp_servers ?? []) {
      const targetId = mcpNodeId(grant.server)
      pushUniqueNode(nodeMap, {
        id: targetId,
        kind: "mcp",
        lane: "resources",
        title: grant.server,
        subtitle: "MCP server",
        badge: "MCP",
        status: "idle",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: grant.server,
        resourceCategory: "mcp",
      })
      edges.push({
        id: `edge:${aNodeId}->${targetId}`,
        source: aNodeId,
        target: targetId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "mcp",
        label: grant.permission,
        permission: grant.permission,
        animated: false,
        status:
          grant.permission === "deny"
            ? "disabled"
            : grant.permission === "ask"
              ? "warning"
              : "normal",
        deletable: true,
        agentId: agent.id,
        resourceKey: grant.server,
        resourceCategory: "mcp",
      })
    }

    for (const grant of caps.tools ?? []) {
      const targetId = toolNodeId(grant.tool)
      pushUniqueNode(nodeMap, {
        id: targetId,
        kind: "tool",
        lane: "resources",
        title: grant.tool,
        subtitle: "Workspace tool",
        badge: "tool",
        status: "idle",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: grant.tool,
        resourceCategory: "tool",
      })
      edges.push({
        id: `edge:${aNodeId}->${targetId}`,
        source: aNodeId,
        target: targetId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "tool",
        label: grant.permission,
        permission: grant.permission,
        animated: false,
        status:
          grant.permission === "deny"
            ? "disabled"
            : grant.permission === "ask"
              ? "warning"
              : "normal",
        deletable: true,
        agentId: agent.id,
        resourceKey: grant.tool,
        resourceCategory: "tool",
      })
    }

    for (const grant of caps.working_dirs ?? []) {
      const targetId = dirNodeId(grant.path)
      pushUniqueNode(nodeMap, {
        id: targetId,
        kind: "dir",
        lane: "resources",
        title: grant.path.split("/").filter(Boolean).pop() || grant.path,
        subtitle: grant.path,
        badge: `dir:${grant.permission}`,
        status: "idle",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: grant.path,
        resourceCategory: "dir",
      })
      edges.push({
        id: `edge:${aNodeId}->${targetId}`,
        source: aNodeId,
        target: targetId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "dir",
        label: grant.permission,
        permission: grant.permission,
        animated: false,
        status: "normal",
        deletable: true,
        agentId: agent.id,
        resourceKey: grant.path,
        resourceCategory: "dir",
      })
    }

    for (const grant of caps.env_vars ?? []) {
      const targetId = envNodeId(grant.name)
      pushUniqueNode(nodeMap, {
        id: targetId,
        kind: "env",
        lane: "resources",
        title: grant.name,
        subtitle: "Workspace variable",
        badge: "env",
        status: "idle",
        costUsd: 0,
        pendingCount: 0,
        resourceKey: grant.name,
        resourceCategory: "env",
      })
      edges.push({
        id: `edge:${aNodeId}->${targetId}`,
        source: aNodeId,
        target: targetId,
        sourceHandle: "out",
        targetHandle: "in",
        kind: "env",
        label: grant.permission,
        permission: grant.permission,
        animated: false,
        status:
          grant.permission === "deny"
            ? "disabled"
            : grant.permission === "ask"
              ? "warning"
              : "normal",
        deletable: true,
        agentId: agent.id,
        resourceKey: grant.name,
        resourceCategory: "env",
      })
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
        "Hub is a 2-level hierarchy: workers cannot delegate to sibling workers. Grant a subagent or route through the orchestrator.",
    }
  }

  if (source.kind === "trigger") {
    if (
      (target.kind === "orchestrator" || target.kind === "worker") &&
      source.triggerId &&
      target.agentId
    ) {
      return {
        valid: true,
        action: "rewire_trigger",
        triggerId: source.triggerId,
        targetAgentId: target.agentId,
        targetAgentName: target.agentName ?? target.title,
      }
    }
    return {
      valid: false,
      reason:
        "Triggers can only connect to the orchestrator or a worker agent.",
    }
  }

  if (source.kind === "orchestrator" || source.kind === "worker") {
    if (
      (target.kind === "subagent" ||
        target.kind === "mcp" ||
        target.kind === "tool" ||
        target.kind === "dir" ||
        target.kind === "env") &&
      source.agentId &&
      target.resourceCategory &&
      target.resourceKey
    ) {
      return {
        valid: true,
        action: "grant_capability",
        agentId: source.agentId,
        agentName: source.agentName ?? source.title,
        resourceCategory: target.resourceCategory,
        resourceKey: target.resourceKey,
      }
    }
    if (target.kind === "link") {
      return {
        valid: false,
        reason: "Workspace links are managed in Workspace Settings.",
      }
    }
    return {
      valid: false,
      reason: `Cannot connect ${source.title} directly to ${target.title}.`,
    }
  }

  if (source.kind === "subagent") {
    return {
      valid: false,
      reason:
        "Subagents run inside an owning agent turn and cannot own outgoing edges.",
    }
  }

  if (source.kind === "chat" || source.kind === "telegram") {
    return {
      valid: false,
      reason:
        "Operator chat and Telegram always enter through the workspace orchestrator.",
    }
  }

  return {
    valid: false,
    reason: `${source.kind} nodes cannot initiate connections.`,
  }
}

export function computeRunTrace(
  graph: FlowGraph,
  run: HubRunDto | null,
  agents: HubAgentDto[],
): RunTraceHighlight | null {
  if (!run) return null
  const agent = agents.find((a) => a.id === run.agent_id)
  if (!agent) return null

  const nodeIds = new Set<string>()
  const edgeIds = new Set<string>()
  const targetNodeId = agentNodeId(agent.name)
  nodeIds.add(targetNodeId)

  if (run.trigger_id) {
    const tId = triggerNodeId(run.trigger_id)
    if (graph.nodes.some((n) => n.id === tId)) {
      nodeIds.add(tId)
    }
  } else if (run.origin === "manual") {
    nodeIds.add("chat")
  }

  if (agent.role === "worker") {
    const orch = agents.find(
      (a) => a.workspace === agent.workspace && a.role === "orchestrator",
    )
    if (orch) {
      nodeIds.add(agentNodeId(orch.name))
    }
  }

  for (const edge of graph.edges) {
    if (edge.target === targetNodeId && nodeIds.has(edge.source)) {
      edgeIds.add(edge.id)
    }
    if (agent.role === "worker" && edge.source === targetNodeId) {
      edgeIds.add(edge.id)
      nodeIds.add(edge.target)
    } else if (
      agent.role === "orchestrator" &&
      edge.source === targetNodeId &&
      edge.kind !== "manages"
    ) {
      edgeIds.add(edge.id)
      nodeIds.add(edge.target)
    }
  }

  return { nodeIds, edgeIds }
}
