import type {
  HubAgentActivityDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  InboxItemDto,
} from "@/protocol/generated"

export type AgentChatStatus =
  | "running"
  | "blocked"
  | "paused"
  | "error"
  | "idle"

export interface AgentRosterEntry {
  agent: HubAgentDto
  status: AgentChatStatus
  pendingCount: number
  activityLine: string | null
}

export function sortWorkspaceAgents(
  agents: ReadonlyArray<HubAgentDto>,
  workspace: string | null,
): HubAgentDto[] {
  if (!workspace) return []
  return agents
    .filter((a) => a.workspace === workspace)
    .sort((a, b) =>
      a.role === b.role
        ? a.name.localeCompare(b.name)
        : a.role === "orchestrator"
          ? -1
          : 1,
    )
}

function clipLine(raw: string | null | undefined, max = 44): string | null {
  const text = (raw ?? "").replace(/\s+/g, " ").trim()
  if (!text) return null
  return text.length <= max ? text : `${text.slice(0, max - 1)}…`
}

export function buildAgentRoster(input: {
  workspace: string | null
  agents: ReadonlyArray<HubAgentDto>
  runs: ReadonlyArray<HubRunDto>
  activitiesByAgent: Record<string, HubAgentActivityDto>
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
}): AgentRosterEntry[] {
  const sorted = sortWorkspaceAgents(input.agents, input.workspace)
  if (!input.workspace || sorted.length === 0) return []

  const pendingByAgent = new Map<string, number>()
  const bump = (id: string) =>
    pendingByAgent.set(id, (pendingByAgent.get(id) ?? 0) + 1)

  for (const item of input.inbox) {
    if (item.workspace === input.workspace) bump(item.agent_id)
  }
  for (const perm of input.permissionRequests) {
    if (
      perm.workspace === input.workspace &&
      (perm.status === "pending_orchestrator" || perm.status === "escalated")
    ) {
      bump(perm.worker_id)
    }
  }
  for (const env of input.envRequests) {
    if (
      env.workspace === input.workspace &&
      (env.status === "pending_orchestrator" ||
        env.status === "pending_user" ||
        env.status === "escalated")
    ) {
      bump(env.worker_id)
    }
  }

  return sorted.map((agent) => {
    const agentRuns = input.runs.filter((r) => r.agent_id === agent.id)
    const activity = input.activitiesByAgent[agent.id]
    const pendingCount = pendingByAgent.get(agent.id) ?? 0
    const isActiveRun = agentRuns.some(
      (r) => r.state === "running" || r.state === "queued",
    )
    const isParkedRun = agentRuns.some((r) => r.state === "parked")
    const isFailedRun = agentRuns.some((r) => r.state === "failed")

    let status: AgentChatStatus = "idle"
    if (
      isActiveRun ||
      activity?.kind === "working" ||
      activity?.kind === "thinking"
    ) {
      status = "running"
    } else if (isParkedRun || pendingCount > 0 || activity?.kind === "waiting") {
      status = "blocked"
    } else if (agent.state === "paused") {
      status = "paused"
    } else if (activity?.kind === "error" || isFailedRun) {
      status = "error"
    }

    let activityLine: string | null = null
    if (status === "running") {
      activityLine = clipLine(activity?.summary) ?? "Running…"
    } else if (status === "blocked") {
      activityLine = clipLine(activity?.summary) ?? "Needs input"
    } else if (status === "paused") {
      activityLine = "Paused"
    } else if (status === "error") {
      activityLine = clipLine(activity?.summary) ?? "Run failed"
    }

    return {
      agent,
      status,
      pendingCount,
      activityLine,
    }
  })
}
