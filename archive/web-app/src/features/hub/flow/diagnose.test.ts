import { describe, expect, it } from "vitest"

import type { HubAgentDto, HubRunDto, HubTaskDto } from "@/protocol/generated"

import {
  diagnoseRun,
  diagnoseWorkspace,
  formatCostUsd,
  formatDurationMs,
} from "./diagnose.ts"

const WORKSPACE = "/repo/demo"

const AGENT: HubAgentDto = {
  id: "worker-1",
  name: "builder",
  workspace: WORKSPACE,
  role: "worker",
  state: "active",
  managed_by: null,
  agent_definition: null,
  instructions: null,
  provider: "anthropic",
  model: "claude-sonnet-4",
  approval_mode: "ask",
  tool_profile: "content",
  allowed_tools: null,
  permissions_yaml: null,
  capabilities: null,
  workspace_isolation: "shared_lock",
  notify_manager: "always",
  run_deadline_secs: 600,
  max_cost_usd: 2.5,
  cost_window: "daily",
  max_concurrency: null,
  effort: null,
  temperature: null,
  created_at_ms: 1,
  updated_at_ms: 1,
}

function run(overrides: Partial<HubRunDto>): HubRunDto {
  return {
    id: "run-1",
    agent_id: "worker-1",
    trigger_id: null,
    task_id: null,
    parent_run_id: null,
    session_id: "ses-1",
    prompt: "Do work",
    origin: "manual",
    state: "done",
    parked_reason: null,
    started_at_ms: 1000,
    ended_at_ms: 61000,
    last_event_at_ms: 60000,
    est_cost_usd: 0.42,
    error: null,
    ...overrides,
  }
}

function task(overrides: Partial<HubTaskDto>): HubTaskDto {
  return {
    id: "task-1",
    workspace: WORKSPACE,
    orchestrator_id: "orch-1",
    title: "Task",
    goal: "",
    status: "open",
    assigned_agent_id: "worker-1",
    active_run_id: null,
    summary: null,
    created_at_ms: 1,
    updated_at_ms: 1,
    ...overrides,
  }
}

describe("hub diagnose", () => {
  it("formats cost and duration, dash for null", () => {
    expect(formatCostUsd(0.0042)).toBe("$0.0042")
    expect(formatCostUsd(0)).toBe("$0.0000")
    expect(formatCostUsd(null)).toBe("—")
    expect(formatCostUsd(undefined)).toBe("—")
    expect(formatDurationMs(45000)).toBe("45s")
    expect(formatDurationMs(90000)).toBe("1m 30s")
    expect(formatDurationMs(3660000)).toBe("1h 1m")
  })

  it("diagnoses a priced run with cap, duration, and last-event age", () => {
    const d = diagnoseRun(run({}), AGENT, 120000)
    expect(d.costUsd).toBeCloseTo(0.42)
    expect(d.capUsd).toBe(2.5)
    expect(d.durationMs).toBe(60000)
    expect(d.lastEventAgeMs).toBe(60000)
  })

  it("treats null cost as unpriced, not zero", () => {
    const d = diagnoseRun(
      run({ est_cost_usd: null, ended_at_ms: null, last_event_at_ms: null }),
      AGENT,
      61000,
    )
    expect(d.costUsd).toBeNull()
    expect(d.durationMs).toBe(60000)
    expect(d.lastEventAgeMs).toBeNull()
    expect(formatCostUsd(d.costUsd)).toBe("—")
  })

  it("rolls up workspace spend, budget window, states, tasks, and top spender", () => {
    const now = Date.UTC(2026, 0, 15, 12, 0, 0)
    const todayStart = Date.UTC(2026, 0, 15)
    const runs = [
      run({
        id: "run-today",
        started_at_ms: todayStart + 1000,
        ended_at_ms: todayStart + 2000,
        est_cost_usd: 0.5,
        state: "done",
      }),
      run({
        id: "run-old",
        started_at_ms: todayStart - 86400000,
        ended_at_ms: todayStart - 86300000,
        est_cost_usd: 1.5,
        state: "failed",
        error: "boom",
      }),
      run({
        id: "run-unpriced",
        started_at_ms: todayStart + 3000,
        ended_at_ms: null,
        est_cost_usd: null,
        state: "running",
      }),
      run({
        id: "run-other-ws",
        agent_id: "ghost",
        started_at_ms: todayStart + 4000,
        est_cost_usd: 99,
        state: "done",
      }),
    ]
    const tasks = [
      task({ id: "t-open", status: "open" }),
      task({ id: "t-blocked", status: "blocked" }),
      task({ id: "t-done", status: "done" }),
      task({ id: "t-other", workspace: "/other", status: "open" }),
    ]
    const d = diagnoseWorkspace({
      agents: [AGENT],
      runs,
      tasks,
      workspace: WORKSPACE,
      budgetUsd: 4,
      budgetWindow: "daily",
      nowMs: now,
    })
    expect(d.totalRuns).toBe(3)
    expect(d.spendUsd).toBeCloseTo(2.0)
    expect(d.budgetSpendUsd).toBeCloseTo(0.5)
    expect(d.budgetPercent).toBe(13)
    expect(d.unpricedRuns).toBe(1)
    expect(d.runsByState).toEqual({ done: 1, failed: 1, running: 1 })
    expect(d.openTasks).toBe(1)
    expect(d.blockedTasks).toBe(1)
    expect(d.doneTasks).toBe(1)
    expect(d.topSpender?.agentName).toBe("builder")
    expect(d.topSpender?.costUsd).toBeCloseTo(2.0)
    expect(d.priciestRun?.runId).toBe("run-old")
    expect(d.priciestRun?.costUsd).toBeCloseTo(1.5)
  })

  it("returns empty rollup with no runs", () => {
    const d = diagnoseWorkspace({
      agents: [AGENT],
      runs: [],
      tasks: [],
      workspace: WORKSPACE,
      budgetUsd: null,
      budgetWindow: "lifetime",
      nowMs: 1000,
    })
    expect(d.totalRuns).toBe(0)
    expect(d.spendUsd).toBe(0)
    expect(d.budgetSpendUsd).toBeNull()
    expect(d.topSpender).toBeNull()
    expect(d.priciestRun).toBeNull()
  })

  it("computes lifetime budget spend and filters out other workspaces", () => {
    const otherAgent: HubAgentDto = {
      ...AGENT,
      id: "other-agent",
      name: "outsider",
      workspace: "/repo/other",
    }
    const runs = [
      run({ id: "r1", agent_id: "worker-1", est_cost_usd: 1.25 }),
      run({ id: "r2", agent_id: "other-agent", est_cost_usd: 50 }),
    ]
    const tasks = [
      task({ id: "t1", status: "in_progress" }),
      task({ id: "t2", status: "open" }),
      task({ id: "t3", workspace: "/repo/other", status: "open" }),
    ]
    const d = diagnoseWorkspace({
      agents: [AGENT, otherAgent],
      runs,
      tasks,
      workspace: WORKSPACE,
      budgetUsd: 5,
      budgetWindow: "lifetime",
      nowMs: 10_000,
    })
    expect(d.totalRuns).toBe(1)
    expect(d.spendUsd).toBeCloseTo(1.25)
    expect(d.budgetSpendUsd).toBeCloseTo(1.25)
    expect(d.budgetPercent).toBe(25)
    expect(d.openTasks).toBe(2)
    expect(d.topSpender?.agentName).toBe("builder")
    expect(d.priciestRun?.runId).toBe("r1")
  })

  it("uses UTC boundaries for daily and monthly windows and sums agent window spend", () => {
    const now = Date.UTC(2026, 2, 15, 1, 0, 0)
    const utcDayStart = Date.UTC(2026, 2, 15, 0, 0, 0)
    const runs = [
      run({
        id: "r-before-utc-midnight",
        started_at_ms: utcDayStart - 1000,
        est_cost_usd: 1.0,
      }),
      run({
        id: "r-after-utc-midnight",
        started_at_ms: utcDayStart + 1000,
        est_cost_usd: 0.5,
      }),
    ]
    const d = diagnoseWorkspace({
      agents: [AGENT],
      runs,
      tasks: [],
      workspace: WORKSPACE,
      budgetUsd: 2,
      budgetWindow: "daily",
      nowMs: now,
    })
    expect(d.budgetSpendUsd).toBeCloseTo(0.5)
    expect(d.budgetPercent).toBe(25)

    const rd = diagnoseRun(runs[1]!, AGENT, now, runs)
    expect(rd.agentWindowSpendUsd).toBeCloseTo(0.5)
    expect(rd.costWindow).toBe("daily")
  })
})
