import { describe, expect, it } from "vitest"

import type {
  HubAgentDto,
  HubSessionEventsResponse,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import {
  countPendingRequests,
  createInitialHubState,
  reduceHubState,
} from "./hub-reducer.ts"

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
    crons_trust: "absent",
    connectors_trust: "absent",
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

const WORKER_A: HubAgentDto = {
  ...ORCHESTRATOR,
  id: "w-1",
  name: "builder",
  role: "worker",
}

const WORKER_B: HubAgentDto = {
  ...ORCHESTRATOR,
  id: "w-2",
  name: "reviewer",
  role: "worker",
}

const WORKSPACE_B: WorkspaceOverviewDto = {
  ...WORKSPACE,
  workspace: "/repo/other",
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
    expect(state.activeChatAgentId).toBe("orch-1")

    state = reduceHubState(state, { type: "setActiveTab", tab: "team" })
    state = reduceHubState(state, { type: "setDisplayMode", mode: "board" })
    expect(state.displayMode).toBe("board")
    expect(state.selectedWorkspace).toBe("/repo/hub-demo")
    expect(state.activeTab).toBe("team")
  })

  it("switches active chat agent and session cleanly without leaking stale sessions", () => {
    let state = createInitialHubState()
    state = reduceHubState(state, {
      type: "applyBootstrap",
      payload: {
        status: null,
        workspaces: [WORKSPACE, WORKSPACE_B],
        agents: [ORCHESTRATOR, WORKER_A, WORKER_B],
        runs: [
          {
            id: "run-w1",
            agent_id: "w-1",
            trigger_id: null,
            task_id: null,
            parent_run_id: null,
            session_id: "hs-w1",
            prompt: "Build feature",
            origin: "manual",
            state: "done",
            parked_reason: null,
            started_at_ms: 10,
            ended_at_ms: 20,
            last_event_at_ms: 20,
            est_cost_usd: null,
            error: null,
          },
        ],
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

    state = reduceHubState(state, {
      type: "openChatSession",
      sessionId: "hs-orch",
      agentId: "orch-1",
    })
    expect(state.activeChatAgentId).toBe("orch-1")
    expect(state.activeChatSessionId).toBe("hs-orch")

    state = reduceHubState(state, { type: "selectChatAgent", agentId: "w-1" })
    expect(state.activeChatAgentId).toBe("w-1")
    expect(state.activeChatSessionId).toBe("hs-w1")

    state = reduceHubState(state, { type: "selectChatAgent", agentId: "w-2" })
    expect(state.activeChatAgentId).toBe("w-2")
    expect(state.activeChatSessionId).toBeNull()

    state = reduceHubState(state, {
      type: "setAgentThreads",
      agentId: "w-1",
      threads: [
        {
          session_id: "hs-w1-extra",
          agent_id: "w-1",
          title: "Extra",
          created_at_ms: 1,
          updated_at_ms: 2,
        },
      ],
    })
    expect(state.activeChatAgentId).toBe("w-2")
    expect(state.activeChatSessionId).toBeNull()

    state = reduceHubState(state, {
      type: "setAgentThreads",
      agentId: "w-2",
      threads: [
        {
          session_id: "hs-w2-1",
          agent_id: "w-2",
          title: "Review 1",
          created_at_ms: 1,
          updated_at_ms: 3,
        },
        {
          session_id: "hs-w2-2",
          agent_id: "w-2",
          title: "Review 2",
          created_at_ms: 1,
          updated_at_ms: 2,
        },
      ],
    })
    expect(state.activeChatSessionId).toBe("hs-w2-1")

    state = reduceHubState(state, {
      type: "closeChatSession",
      sessionId: "hs-w2-1",
    })
    expect(state.activeChatSessionId).toBe("hs-w2-2")

    state = reduceHubState(state, {
      type: "selectWorkspace",
      workspace: "/repo/other",
    })
    expect(state.selectedWorkspace).toBe("/repo/other")
    expect(state.activeChatAgentId).toBeNull()
    expect(state.activeChatSessionId).toBeNull()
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
      active_tool: "code-read_file",
      usage: {
        promptTokens: 200,
        completionTokens: 50,
        totalTokens: 250,
        cachedTokens: 150,
        cacheCreationTokens: 20,
        estCostUsd: 0.0042,
      },
      metrics: {
        turnCount: 1,
        toolCalls: 3,
        sessionPromptTokens: 200,
        sessionCompletionTokens: 50,
        sessionTotalTokens: 250,
        sessionCachedTokens: 150,
        sessionCacheCreationTokens: 20,
      },
      context: {
        contextWindowTokens: 1048576,
        highWatermarkTokens: 786432,
        estimatedTotalTokens: 21050,
        systemPromptTokens: 2000,
        toolSchemasTokens: 1500,
        memoryTokens: 500,
        userMessagesTokens: 5000,
        assistantTokens: 6000,
        toolResultsTokens: 6050,
        reasoningTokens: 0,
        compactionSummaryTokens: 0,
        spilledBlobCount: 0,
        clearedToolResultsCount: 0,
        pinnedTurnIds: [],
        turnIds: [],
        turnsInVerbatimWindow: 1,
        verbatimWindowTurns: 4,
        reasoningPruning: true,
        clearOldToolResults: true,
        spilledBlobs: [],
        lastPromptCachedTokens: null,
      },
      loop_state: {
        objective: "Ship Hub board",
        doneWhen: ["Board green"],
        constraints: [],
        items: [
          {
            id: 1,
            text: "Add inspector",
            status: "open",
          },
        ],
        phase: "act",
        rounds: 1,
        turns: 1,
      },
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
      usage: {},
      metrics: {
        turnCount: 0,
        toolCalls: 0,
        sessionPromptTokens: 0,
        sessionCompletionTokens: 0,
        sessionTotalTokens: 0,
        sessionCachedTokens: 0,
        sessionCacheCreationTokens: 0,
      },
      context: null,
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
    expect(state.sessionViews["hs-1"]?.activeTool).toBe("code-read_file")
    expect(state.sessionViews["hs-1"]?.loopState?.objective).toBe(
      "Ship Hub board",
    )
    expect(state.sessionViews["hs-1"]?.usage.estCostUsd).toBe(0.0042)
    expect(state.sessionViews["hs-1"]?.metrics.sessionPromptTokens).toBe(200)
    expect(state.sessionViews["hs-1"]?.context?.estimatedTotalTokens).toBe(
      21050,
    )

    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: {
        type: "agent_activity",
        data: {
          activity: {
            agent_id: "orch-1",
            workspace: "/repo/hub-demo",
            session_id: "hs-1",
            kind: "thinking",
            summary: "Planning next delegation",
            updated_at_ms: 99,
          },
        },
      },
    })
    expect(state.activitiesByAgent["orch-1"]?.summary).toBe(
      "Planning next delegation",
    )

    state = reduceHubState(state, {
      type: "setInspectedSessionId",
      sessionId: "hs-1",
    })
    expect(state.inspectedSessionId).toBe("hs-1")
  })

  it("preserves prepended Hub entries across subsequent replace refreshes", () => {
    let state = createInitialHubState()
    const entry = (id: string, text: string) => ({
      type: "user" as const,
      data: { id, turnId: `t-${id}`, text, atMs: 1 },
    })

    state = reduceHubState(state, {
      type: "applySessionEvents",
      mode: "replace",
      response: {
        session_id: "hs-page",
        live: true,
        status: "running",
        provider: "anthropic",
        model: "claude-sonnet-4",
        entries: [entry("e3", "third"), entry("e4", "fourth")],
        streaming_text: "",
        streaming_reasoning: "",
        usage: {},
        metrics: {
          turnCount: 0,
          toolCalls: 0,
          sessionPromptTokens: 0,
          sessionCompletionTokens: 0,
          sessionTotalTokens: 0,
          sessionCachedTokens: 0,
          sessionCacheCreationTokens: 0,
        },
        total_entries: 4,
        has_more: true,
        next_before: 2,
      },
    })

    state = reduceHubState(state, {
      type: "applySessionEvents",
      mode: "prepend",
      response: {
        session_id: "hs-page",
        live: true,
        status: "running",
        provider: "anthropic",
        model: "claude-sonnet-4",
        entries: [entry("e2", "second")],
        streaming_text: "",
        streaming_reasoning: "",
        usage: {},
        metrics: {
          turnCount: 0,
          toolCalls: 0,
          sessionPromptTokens: 0,
          sessionCompletionTokens: 0,
          sessionTotalTokens: 0,
          sessionCachedTokens: 0,
          sessionCacheCreationTokens: 0,
        },
        total_entries: 4,
        has_more: true,
        next_before: 1,
      },
    })
    expect(
      state.sessionViews["hs-page"]?.entries.map((e) => e.data.id),
    ).toEqual(["e2", "e3", "e4"])

    state = reduceHubState(state, {
      type: "applySessionEvents",
      mode: "replace",
      response: {
        session_id: "hs-page",
        live: true,
        status: "running",
        provider: "anthropic",
        model: "claude-sonnet-4",
        entries: [entry("e4", "fourth"), entry("e5", "fifth")],
        streaming_text: "",
        streaming_reasoning: "",
        usage: {},
        metrics: {
          turnCount: 0,
          toolCalls: 0,
          sessionPromptTokens: 0,
          sessionCompletionTokens: 0,
          sessionTotalTokens: 0,
          sessionCachedTokens: 0,
          sessionCacheCreationTokens: 0,
        },
        total_entries: 5,
        has_more: true,
        next_before: 3,
      },
    })
    expect(
      state.sessionViews["hs-page"]?.entries.map((e) => e.data.id),
    ).toEqual(["e2", "e3", "e4", "e5"])
    expect(state.sessionViews["hs-page"]?.hasMore).toBe(true)
    expect(state.sessionViews["hs-page"]?.nextBefore).toBe(1)

    state = reduceHubState(state, {
      type: "applySessionEvents",
      mode: "prepend",
      response: {
        session_id: "hs-page",
        live: true,
        status: "running",
        provider: "anthropic",
        model: "claude-sonnet-4",
        entries: [entry("e1", "first")],
        streaming_text: "",
        streaming_reasoning: "",
        usage: {},
        metrics: {
          turnCount: 0,
          toolCalls: 0,
          sessionPromptTokens: 0,
          sessionCompletionTokens: 0,
          sessionTotalTokens: 0,
          sessionCachedTokens: 0,
          sessionCacheCreationTokens: 0,
        },
        total_entries: 5,
        has_more: false,
        next_before: null,
      },
    })
    expect(state.sessionViews["hs-page"]?.hasMore).toBe(false)

    state = reduceHubState(state, {
      type: "applySessionEvents",
      mode: "replace",
      response: {
        session_id: "hs-page",
        live: true,
        status: "idle",
        provider: "anthropic",
        model: "claude-sonnet-4",
        entries: [entry("e5", "fifth"), entry("e6", "sixth")],
        streaming_text: "",
        streaming_reasoning: "",
        usage: {},
        metrics: {
          turnCount: 0,
          toolCalls: 0,
          sessionPromptTokens: 0,
          sessionCompletionTokens: 0,
          sessionTotalTokens: 0,
          sessionCachedTokens: 0,
          sessionCacheCreationTokens: 0,
        },
        total_entries: 6,
        has_more: true,
        next_before: 4,
      },
    })
    expect(
      state.sessionViews["hs-page"]?.entries.map((e) => e.data.id),
    ).toEqual(["e1", "e2", "e3", "e4", "e5", "e6"])
    expect(state.sessionViews["hs-page"]?.hasMore).toBe(false)
    expect(state.sessionViews["hs-page"]?.nextBefore).toBeNull()

    state = reduceHubState(state, {
      type: "applySessionEvents",
      mode: "replace",
      response: {
        session_id: "hs-page",
        live: false,
        status: "idle",
        provider: "anthropic",
        model: "claude-sonnet-4",
        entries: [entry("replay-0", "fresh")],
        streaming_text: "",
        streaming_reasoning: "",
        usage: {},
        metrics: {
          turnCount: 0,
          toolCalls: 0,
          sessionPromptTokens: 0,
          sessionCompletionTokens: 0,
          sessionTotalTokens: 0,
          sessionCachedTokens: 0,
          sessionCacheCreationTokens: 0,
        },
        total_entries: 1,
        has_more: false,
        next_before: null,
      },
    })
    expect(
      state.sessionViews["hs-page"]?.entries.map((e) => e.data.id),
    ).toEqual(["replay-0"])
    expect(state.sessionViews["hs-page"]?.hasMore).toBe(false)
  })

  it("counts only actionable requests for the selected workspace", () => {
    const state = {
      inbox: [{ workspace: "/a" }, { workspace: "/a" }, { workspace: "/b" }],
      permissionRequests: [
        { workspace: "/a", status: "pending_orchestrator" },
        { workspace: "/a", status: "escalated" },
        { workspace: "/a", status: "resolved" },
        { workspace: "/b", status: "pending_orchestrator" },
      ],
      envRequests: [
        { workspace: "/a", status: "pending_user" },
        { workspace: "/a", status: "provided" },
      ],
    } as unknown as Parameters<typeof countPendingRequests>[0]

    expect(countPendingRequests(state, "/a")).toBe(5)
    expect(countPendingRequests(state, "/b")).toBe(2)
    expect(countPendingRequests(state, "/missing")).toBe(0)
    expect(countPendingRequests(state, null)).toBe(0)
  })

  it("keeps explicit new thread blank across thread list refreshes until a session is opened", () => {
    let state = createInitialHubState()
    state = reduceHubState(state, {
      type: "openChatSession",
      sessionId: "hs-1",
      agentId: "orch-1",
    })
    expect(state.chatThreadSelection).toBe("auto")

    state = reduceHubState(state, {
      type: "startNewChatThread",
      agentId: "orch-1",
    })
    expect(state.activeChatAgentId).toBe("orch-1")
    expect(state.activeChatSessionId).toBeNull()
    expect(state.chatThreadSelection).toBe("new")

    state = reduceHubState(state, {
      type: "setAgentThreads",
      agentId: "orch-1",
      threads: [
        {
          session_id: "hs-1",
          agent_id: "orch-1",
          title: "Main Hub Thread",
          created_at_ms: 1,
          updated_at_ms: 2,
        },
      ],
    })
    expect(state.activeChatSessionId).toBeNull()
    expect(state.chatThreadSelection).toBe("new")

    state = reduceHubState(state, {
      type: "closeChatSession",
      sessionId: "hs-other",
    })
    expect(state.activeChatSessionId).toBeNull()
    expect(state.chatThreadSelection).toBe("new")

    state = reduceHubState(state, {
      type: "openChatSession",
      sessionId: "hs-2",
      agentId: "orch-1",
    })
    expect(state.activeChatSessionId).toBe("hs-2")
    expect(state.chatThreadSelection).toBe("auto")

    state = reduceHubState(state, {
      type: "startNewChatThread",
      agentId: "orch-1",
    })
    expect(state.chatThreadSelection).toBe("new")

    state = reduceHubState(state, {
      type: "selectChatAgent",
      agentId: "orch-1",
    })
    expect(state.activeChatSessionId).toBe("hs-1")
    expect(state.chatThreadSelection).toBe("auto")
  })

  it("upserts an updated or new workspace without dropping others", () => {
    const first: WorkspaceOverviewDto = {
      ...WORKSPACE,
      workspace: "/repo/one",
      worker_count: 1,
    }
    const second: WorkspaceOverviewDto = {
      ...WORKSPACE,
      workspace: "/repo/two",
      worker_count: 2,
    }
    let state = reduceHubState(createInitialHubState(), {
      type: "setWorkspaces",
      workspaces: [first],
    })
    state = reduceHubState(state, {
      type: "upsertWorkspace",
      workspace: second,
    })
    expect(state.workspaces.map((w) => w.workspace)).toEqual([
      "/repo/one",
      "/repo/two",
    ])

    const firstUpdated: WorkspaceOverviewDto = { ...first, worker_count: 5 }
    state = reduceHubState(state, {
      type: "upsertWorkspace",
      workspace: firstUpdated,
    })
    expect(state.workspaces).toEqual([firstUpdated, second])
  })

  it("ignores stale run_updated regressions from running or terminal back to queued", () => {
    const baseRun = {
      id: "run-1",
      agent_id: ORCHESTRATOR.id,
      trigger_id: null,
      task_id: null,
      parent_run_id: null,
      session_id: "ses-1",
      prompt: "restart telegram",
      origin: "manual" as const,
      parked_reason: null,
      started_at_ms: 100,
      ended_at_ms: null,
      last_event_at_ms: 100,
      est_cost_usd: null,
      error: null,
      dismissed_at_ms: null,
    }
    let state = createInitialHubState()
    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: { type: "run_updated", data: { run: { ...baseRun, state: "running" } } },
    })
    expect(state.runs[0]?.state).toBe("running")

    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: { type: "run_updated", data: { run: { ...baseRun, state: "queued" } } },
    })
    expect(state.runs[0]?.state).toBe("running")

    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: {
        type: "run_updated",
        data: { run: { ...baseRun, state: "done", ended_at_ms: 200 } },
      },
    })
    expect(state.runs[0]?.state).toBe("done")

    state = reduceHubState(state, {
      type: "applyHubEvent",
      event: { type: "run_updated", data: { run: { ...baseRun, state: "running" } } },
    })
    expect(state.runs[0]?.state).toBe("done")
  })
})
