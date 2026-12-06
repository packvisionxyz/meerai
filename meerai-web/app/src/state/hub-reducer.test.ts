import { describe, expect, it } from "vitest"

import type {
  HubAgentDto,
  HubSessionEventsResponse,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { createInitialHubState, reduceHubState } from "./hub-reducer.ts"

const WORKSPACE: WorkspaceOverviewDto = {
  workspace: "/repo/hub-demo",
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: null,
  default_temperature: null,
  orchestrator: null,
  worker_count: 1,
  running_runs: 0,
  failed_runs: 0,
  discovery: {
    workspace: "/repo/hub-demo",
    has_agents_md: false,
    has_instructions_md: false,
    has_settings_yml: false,
    has_config_jsonc: false,
    agent_definitions: [],
    skills: [],
    mcp_trust: "absent",
    hooks_trust: "absent",
    tools_trust: "absent",
    telegram_trust: "absent",
    crons_trust: "absent",
    hub_yml_trust: "absent",
    warnings: [],
  },
}

const ORCHESTRATOR: HubAgentDto = {
  id: "orch-1",
  name: "orchestrator",
  workspace: "/repo/hub-demo",
  role: "orchestrator",
  state: "active",
  managed_by: null,
  agent_definition: null,
  instructions: null,
  provider: "anthropic",
  model: "claude-sonnet-4",
  approval_mode: "auto",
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

describe("hubReducer", () => {
  it("bootstraps workspace and preserves selection when toggling display mode", () => {
    let state = createInitialHubState()
    state = reduceHubState(state, {
      type: "applyBootstrap",
      payload: {
        status: null,
        workspaces: [WORKSPACE],
        agents: [ORCHESTRATOR],
        runs: [],
        tasks: [],
        triggers: [],
        inbox: [],
        permissionRequests: [],
        envRequests: [],
        workspaceLinks: [],
        notifications: [],
        workerTemplates: [],
      },
    })
    expect(state.selectedWorkspace).toBe("/repo/hub-demo")
    expect(state.displayMode).toBe("classic")

    state = reduceHubState(state, { type: "setActiveTab", tab: "team" })
    state = reduceHubState(state, { type: "setDisplayMode", mode: "board" })
    expect(state.displayMode).toBe("board")
    expect(state.selectedWorkspace).toBe("/repo/hub-demo")
    expect(state.activeTab).toBe("team")
  })

  it("handles SSE agent, trigger, notification, and paginated chat events", () => {
    let state = createInitialHubState()
    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: { type: "agent_updated", data: { agent: ORCHESTRATOR } },
    })
    expect(state.agents).toHaveLength(1)

    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: {
        type: "notification_added",
        data: {
          notification: {
            id: "n1",
            workspace: "/repo/hub-demo",
            agent_id: "orch-1",
            agent_name: "orchestrator",
            run_id: "run-1",
            state: "done",
            est_cost_usd: null,
            summary: "Completed task",
            created_at_ms: 10,
            acknowledged: false,
          },
        },
      },
    })
    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: { type: "notification_acked", data: { id: "n1" } },
    })
    expect(state.notifications[0]?.acknowledged).toBe(true)

    const page1: HubSessionEventsResponse = {
      session_id: "hs-1",
      live: true,
      status: "idle",
      provider: "anthropic",
      model: "claude-sonnet-4",
      entries: [
        {
          type: "user",
          data: { id: "u2", turnId: "t2", text: "newer", atMs: 2 },
        },
      ],
      streaming_text: "",
      streaming_reasoning: "",
      total_entries: 2,
      has_more: true,
      next_before: 1,
    }
    state = reduceHubState(state, {
      type: "applySessionEvents",
      response: page1,
      mode: "replace",
    })

    const page0: HubSessionEventsResponse = {
      session_id: "hs-1",
      live: true,
      status: "idle",
      provider: "anthropic",
      model: "claude-sonnet-4",
      entries: [
        {
          type: "user",
          data: { id: "u1", turnId: "t1", text: "older", atMs: 1 },
        },
        {
          type: "user",
          data: { id: "u2", turnId: "t2", text: "newer", atMs: 2 },
        },
      ],
      streaming_text: "",
      streaming_reasoning: "",
      total_entries: 2,
      has_more: false,
      next_before: null,
    }
    state = reduceHubState(state, {
      type: "applySessionEvents",
      response: page0,
      mode: "prepend",
    })
    expect(state.sessionViews["hs-1"]?.entries.map((e) => e.data.id)).toEqual([
      "u1",
      "u2",
    ])
    expect(state.sessionViews["hs-1"]?.hasMore).toBe(false)
  })
})
