import type { HubAgentDto, HubRunDto, HubTaskDto } from "@/protocol/generated"

export interface RunDiagnose {
  run: HubRunDto
  costUsd: number | null
  capUsd: number | null
  agentWindowSpendUsd: number | null
  costWindow: string
  durationMs: number
  lastEventAgeMs: number | null
}

export interface WorkspaceDiagnose {
  spendUsd: number
  pricedSpendUsd: number
  unpricedRuns: number
  budgetUsd: number | null
  budgetWindow: string
  budgetSpendUsd: number | null
  budgetPercent: number | null
  runsByState: Record<string, number>
  openTasks: number
  blockedTasks: number
  doneTasks: number
  topSpender: { agentId: string; agentName: string; costUsd: number } | null
  priciestRun: { runId: string; agentName: string; costUsd: number } | null
  totalRuns: number
}

export function formatCostUsd(value: number | null | undefined): string {
  return value != null && Number.isFinite(value) && value >= 0
    ? `$${value.toFixed(4)}`
    : "—"
}

export function formatDurationMs(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "—"
  const totalSecs = Math.floor(ms / 1000)
  if (totalSecs < 60) return `${totalSecs}s`
  const mins = Math.floor(totalSecs / 60)
  const secs = totalSecs % 60
  if (mins < 60) return secs > 0 ? `${mins}m ${secs}s` : `${mins}m`
  const hours = Math.floor(mins / 60)
  const remMins = mins % 60
  return remMins > 0 ? `${hours}h ${remMins}m` : `${hours}h`
}

export function diagnoseRun(
  run: HubRunDto,
  agent: HubAgentDto | null | undefined,
  nowMs: number,
  agentRuns?: ReadonlyArray<HubRunDto>,
): RunDiagnose {
  const end = run.ended_at_ms ?? nowMs
  const durationMs = Math.max(0, end - run.started_at_ms)
  const lastEventAgeMs =
    run.last_event_at_ms != null
      ? Math.max(0, nowMs - run.last_event_at_ms)
      : null
  const costUsd =
    run.est_cost_usd != null &&
    Number.isFinite(run.est_cost_usd) &&
    run.est_cost_usd >= 0
      ? run.est_cost_usd
      : null
  const costWindow = agent?.cost_window ?? "lifetime"
  let agentWindowSpendUsd: number | null = costUsd
  if (agent && agentRuns) {
    const start = windowStartMs(costWindow, nowMs)
    let sum = 0
    let hasPriced = false
    for (const candidate of agentRuns) {
      if (candidate.agent_id !== agent.id) continue
      if (start != null && candidate.started_at_ms < start) continue
      const c = candidate.est_cost_usd
      if (c != null && Number.isFinite(c) && c >= 0) {
        sum += c
        hasPriced = true
      }
    }
    agentWindowSpendUsd = hasPriced ? sum : null
  }
  return {
    run,
    costUsd,
    capUsd: agent?.max_cost_usd ?? null,
    agentWindowSpendUsd,
    costWindow,
    durationMs,
    lastEventAgeMs,
  }
}

function windowStartMs(window: string, nowMs: number): number | null {
  if (window === "daily") {
    const d = new Date(nowMs)
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
  }
  if (window === "monthly") {
    const d = new Date(nowMs)
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1)
  }
  return null
}

export function diagnoseWorkspace(input: {
  agents: HubAgentDto[]
  runs: HubRunDto[]
  tasks: HubTaskDto[]
  workspace: string
  budgetUsd: number | null
  budgetWindow: string
  nowMs: number
}): WorkspaceDiagnose {
  const wsAgents = input.agents.filter((a) => a.workspace === input.workspace)
  const agentById = new Map(wsAgents.map((a) => [a.id, a]))
  const wsRuns = input.runs.filter((r) => agentById.has(r.agent_id))
  const wsTasks = input.tasks.filter((t) => t.workspace === input.workspace)

  const runsByState: Record<string, number> = {}
  let pricedSpendUsd = 0
  let unpricedRuns = 0
  const spendByAgent = new Map<string, number>()
  let priciestRun: WorkspaceDiagnose["priciestRun"] = null

  for (const run of wsRuns) {
    runsByState[run.state] = (runsByState[run.state] ?? 0) + 1
    const cost = run.est_cost_usd
    if (cost == null || !Number.isFinite(cost) || cost < 0) {
      unpricedRuns += 1
      continue
    }
    pricedSpendUsd += cost
    spendByAgent.set(run.agent_id, (spendByAgent.get(run.agent_id) ?? 0) + cost)
    if (!priciestRun || cost > priciestRun.costUsd) {
      priciestRun = {
        runId: run.id,
        agentName: agentById.get(run.agent_id)?.name ?? run.agent_id,
        costUsd: cost,
      }
    }
  }

  let topSpender: WorkspaceDiagnose["topSpender"] = null
  for (const [agentId, costUsd] of spendByAgent) {
    if (!topSpender || costUsd > topSpender.costUsd) {
      topSpender = {
        agentId,
        agentName: agentById.get(agentId)?.name ?? agentId,
        costUsd,
      }
    }
  }

  let budgetSpendUsd: number | null = null
  if (input.budgetUsd != null) {
    if (input.budgetWindow === "lifetime") {
      budgetSpendUsd = pricedSpendUsd
    } else {
      const start = windowStartMs(input.budgetWindow, input.nowMs)
      if (start != null) {
        budgetSpendUsd = 0
        for (const run of wsRuns) {
          if (run.started_at_ms < start) continue
          const cost = run.est_cost_usd
          if (cost != null && Number.isFinite(cost) && cost >= 0) {
            budgetSpendUsd += cost
          }
        }
      }
    }
  }

  const budgetPercent =
    input.budgetUsd != null && input.budgetUsd > 0 && budgetSpendUsd != null
      ? Math.round((budgetSpendUsd / input.budgetUsd) * 100)
      : null

  return {
    spendUsd: pricedSpendUsd,
    pricedSpendUsd,
    unpricedRuns,
    budgetUsd: input.budgetUsd,
    budgetWindow: input.budgetWindow,
    budgetSpendUsd,
    budgetPercent,
    runsByState,
    openTasks: wsTasks.filter(
      (t) => t.status === "open" || t.status === "in_progress",
    ).length,
    blockedTasks: wsTasks.filter((t) => t.status === "blocked").length,
    doneTasks: wsTasks.filter((t) => t.status === "done").length,
    topSpender,
    priciestRun,
    totalRuns: wsRuns.length,
  }
}
