// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { HubAgentDto, HubRunDto, HubTaskDto } from "@/protocol/generated"

import { HubWorkView } from "./hub-work-view.tsx"

const AGENT: HubAgentDto = {
  id: "w-1",
  name: "coder",
  workspace: "/repo/demo",
  role: "worker",
  state: "active",
  managed_by: null,
  agent_definition: null,
  instructions: null,
  provider: "anthropic",
  model: "claude-sonnet-4",
  approval_mode: "ask",
  tool_profile: "full",
  allowed_tools: null,
  permissions_yaml: null,
  capabilities: null,
  workspace_isolation: "shared_lock",
  notify_manager: "on_exception",
  run_deadline_secs: 600,
  max_cost_usd: null,
  cost_window: "daily",
  max_concurrency: null,
  effort: null,
  temperature: null,
  created_at_ms: 1,
  updated_at_ms: 1,
}

const TASKS: HubTaskDto[] = [
  {
    id: "t-open",
    workspace: "/repo/demo",
    orchestrator_id: "orch-1",
    title: "Implement billing API",
    goal: "Add stripe checkout",
    status: "in_progress",
    assigned_agent_id: "w-1",
    active_run_id: null,
    summary: null,
    created_at_ms: 1,
    updated_at_ms: 1,
  },
  {
    id: "t-done",
    workspace: "/repo/demo",
    orchestrator_id: "orch-1",
    title: "Setup CI pipeline",
    goal: "Run cargo test",
    status: "done",
    assigned_agent_id: "w-1",
    active_run_id: null,
    summary: null,
    created_at_ms: 1,
    updated_at_ms: 2,
  },
]

const RUNS: HubRunDto[] = [
  {
    id: "r-active",
    agent_id: "w-1",
    trigger_id: null,
    task_id: "t-open",
    parent_run_id: null,
    session_id: "s-active",
    prompt: "Working on checkout endpoint",
    origin: "manual",
    state: "running",
    parked_reason: null,
    started_at_ms: 100,
    ended_at_ms: null,
    last_event_at_ms: 100,
    est_cost_usd: null,
    error: null,
  },
  {
    id: "r-done",
    agent_id: "w-1",
    trigger_id: null,
    task_id: "t-done",
    parent_run_id: null,
    session_id: "s-done",
    prompt: "Configure workflow yaml",
    origin: "manual",
    state: "done",
    parked_reason: null,
    started_at_ms: 50,
    ended_at_ms: 80,
    last_event_at_ms: 80,
    est_cost_usd: 0.0123,
    error: null,
  },
]

describe("HubWorkView", () => {
  afterEach(cleanup)

  it("separates active work from completed tasks and finished runs in History tab", () => {
    render(
      <HubWorkView
        workspace="/repo/demo"
        agents={[AGENT]}
        tasks={TASKS}
        runs={RUNS}
        onOpenSession={vi.fn()}
        onError={vi.fn()}
      />,
    )

    expect(screen.getByText("Implement billing API")).toBeTruthy()
    expect(screen.getByText("Working on checkout endpoint")).toBeTruthy()
    expect(screen.queryByText("Setup CI pipeline")).toBeNull()
    expect(screen.queryByText("Configure workflow yaml")).toBeNull()

    fireEvent.click(screen.getByRole("radio", { name: "History" }))

    expect(screen.getByText("Setup CI pipeline")).toBeTruthy()
    expect(screen.getByText("Configure workflow yaml")).toBeTruthy()
    expect(screen.getByRole("button", { name: "Cleanup" })).toBeTruthy()
    expect(screen.queryByText("Implement billing API")).toBeNull()
    expect(screen.queryByText("Working on checkout endpoint")).toBeNull()
  })

  it("keeps the Active and History names stable and shows counts as badges", () => {
    render(
      <HubWorkView
        workspace="/repo/demo"
        agents={[AGENT]}
        tasks={TASKS}
        runs={RUNS}
        onOpenSession={vi.fn()}
        onError={vi.fn()}
      />,
    )

    const active = screen.getByRole("radio", { name: "Active" })
    const history = screen.getByRole("radio", { name: "History" })
    expect(active.getAttribute("aria-checked")).toBe("true")
    expect(history.textContent).toContain("2")
  })

  it("names each row list and each task row", () => {
    render(
      <HubWorkView
        workspace="/repo/demo"
        agents={[AGENT]}
        tasks={TASKS}
        runs={RUNS}
        onOpenSession={vi.fn()}
        onError={vi.fn()}
      />,
    )

    expect(screen.getByRole("list", { name: "Active tasks" })).toBeTruthy()
    expect(screen.getByRole("list", { name: "Active runs" })).toBeTruthy()
    expect(
      screen.getByRole("listitem", {
        name: "Task Implement billing API, in_progress",
      }),
    ).toBeTruthy()
  })
})
