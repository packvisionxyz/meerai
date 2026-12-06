import { describe, expect, it } from "vitest"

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

import { computeFiveLaneLayout } from "./layout.ts"
import {
  computeRunTrace,
  projectHubGraph,
  validateFlowConnection,
} from "./projection.ts"

const WORKSPACE = "/repo/demo"

const ORCH: HubAgentDto = {
  id: "orch-1",
  name: "orchestrator",
  workspace: WORKSPACE,
  role: "orchestrator",
  state: "active",
  managed_by: null,
  agent_definition: null,
  instructions: "Lead team",
  provider: "anthropic",
  model: "claude-sonnet-4",
  approval_mode: "auto",
  tool_profile: "full",
  allowed_tools: null,
  permissions_yaml: null,
  capabilities: {
    subagents: [{ agent_type: "research", permission: "allow" }],
    mcp_servers: [{ server: "github", permission: "allow" }],
    env_vars: [{ name: "DEPLOY_KEY", permission: "ask" }],
  },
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
  ...ORCH,
  id: "worker-1",
  name: "builder",
  role: "worker",
  approval_mode: "ask",
  tool_profile: "content",
  capabilities: {
    subagents: [{ agent_type: "research", permission: "ask" }],
    mcp_servers: [{ server: "github", permission: "ask" }],
  },
}

const WORKER_B: HubAgentDto = {
  ...WORKER_A,
  id: "worker-2",
  name: "reviewer",
  capabilities: null,
}

const CATALOG: WorkspaceCatalogDto = {
  workspace: WORKSPACE,
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: null,
  default_temperature: null,
  max_cost_usd: null,
  cost_window: "daily",
  network_policy: null,
  telegram: {
    configured: true,
    enabled: true,
    trust_state: "trusted",
    token_stored: true,
    token_env: null,
    chat_id: -1001,
    allowed_user_ids: [],
    api_base_url: null,
    notify_approvals: true,
    notify_permissions: true,
    notify_questions: true,
    notify_failures: true,
    notify_completions: true,
    allow_chat: true,
    poll_timeout_secs: 25,
    connected: true,
    bot_username: "team_bot",
    last_error: null,
    last_poll_at_ms: 10,
  },
  mcp_servers: [
    {
      name: "github",
      transport: "stdio",
      enabled: true,
      read_only: false,
      timeout_ms: 30000,
      source: ".mcp.json",
      command: "npx",
      args: [],
      env_keys: [],
      url: null,
      header_keys: [],
      auth_kind: "none",
      auth_header: null,
      auth_env_keys: [],
      oauth_client_id: null,
      oauth_scopes: [],
      oauth_authorization_url: null,
      oauth_token_url: null,
      auth_status: "ready",
      auth_detail: null,
      tools: ["list_issues"],
    },
  ],
  subagents: [
    {
      id: "research",
      source: "builtin",
      description: "Read-only explorer",
      model: null,
      prompt: null,
      read_only: true,
      enabled: true,
      builtin: true,
      editable: false,
    },
  ],
  tools: [
    {
      id: "deploy-check",
      name: "Deploy Check",
      category: "custom",
      effect: "read",
      description: "Check deploy health",
      enabled: true,
      command: "echo",
      args: ["ok"],
      timeout_ms: 5000,
    },
  ],
  env_vars: [
    {
      key: "DEPLOY_KEY",
      description: "Secret deployment key",
      is_secret: true,
      is_set: true,
      updated_at_ms: 100,
    },
  ],
  external_dirs: [{ path: "/tmp/shared-docs", permission: "read" }],
  warnings: [],
}

const TRIGGERS: HubTriggerDto[] = [
  {
    id: "trig-1",
    agent_id: "worker-1",
    kind: "schedule",
    spec: "0 * * * *",
    timezone: "UTC",
    auth_mode: "bearer",
    prompt: "Hourly check",
    enabled: true,
    next_fire_ms: 5000,
    created_at_ms: 1,
    updated_at_ms: 1,
  },
]

const RUNS: HubRunDto[] = [
  {
    id: "run-1",
    agent_id: "worker-1",
    trigger_id: "trig-1",
    task_id: null,
    parent_run_id: null,
    session_id: "ses-1",
    prompt: "Hourly check",
    origin: "schedule",
    state: "running",
    parked_reason: null,
    started_at_ms: 100,
    ended_at_ms: null,
    last_event_at_ms: 101,
    est_cost_usd: 0.42,
    error: null,
  },
]

const LINKS: HubWorkspaceLinkDto[] = [
  {
    from_workspace: WORKSPACE,
    to_workspace: "/repo/ops",
    enabled: true,
    created_at_ms: 1,
  },
]

describe("projection & layout", () => {
  it("projects 5 lanes + links with portable IDs and never leaks env secrets", () => {
    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, WORKER_B],
      runs: RUNS,
      triggers: TRIGGERS,
      inbox: [] as InboxItemDto[],
      permissionRequests: [] as HubPermissionRequestDto[],
      envRequests: [] as HubEnvRequestDto[],
      catalog: CATALOG,
      links: LINKS,
    })

    const ids = new Set(graph.nodes.map((n) => n.id))
    expect(ids.has("chat")).toBe(true)
    expect(ids.has("telegram")).toBe(true)
    expect(ids.has("trigger:trig-1")).toBe(true)
    expect(ids.has("agent:orchestrator")).toBe(true)
    expect(ids.has("agent:builder")).toBe(true)
    expect(ids.has("subagent:research")).toBe(true)
    expect(ids.has("mcp:github")).toBe(true)
    expect(ids.has("tool:deploy-check")).toBe(true)
    expect(ids.has("dir:/tmp/shared-docs")).toBe(true)
    expect(ids.has("env:DEPLOY_KEY")).toBe(true)
    expect(ids.has("link:/repo/ops")).toBe(true)

    const workerNode = graph.nodes.find((n) => n.id === "agent:builder")
    expect(workerNode?.status).toBe("running")
    expect(workerNode?.costUsd).toBeCloseTo(0.42)
  })

  it("enforces 2-level hierarchy and typed handle rules", () => {
    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, WORKER_B],
      runs: RUNS,
      triggers: TRIGGERS,
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      links: LINKS,
    })

    expect(
      validateFlowConnection(graph, "agent:builder", "agent:reviewer"),
    ).toEqual({
      valid: false,
      reason:
        "Hub is a 2-level hierarchy: workers cannot delegate to sibling workers. Grant a subagent or route through the orchestrator.",
    })
    expect(
      validateFlowConnection(graph, "trigger:trig-1", "mcp:github").valid,
    ).toBe(false)
    expect(
      validateFlowConnection(graph, "subagent:research", "agent:reviewer")
        .valid,
    ).toBe(false)
    expect(
      validateFlowConnection(graph, "agent:builder", "agent:builder").valid,
    ).toBe(false)

    expect(
      validateFlowConnection(graph, "trigger:trig-1", "agent:reviewer"),
    ).toEqual({
      valid: true,
      action: "rewire_trigger",
      triggerId: "trig-1",
      targetAgentId: "worker-2",
      targetAgentName: "reviewer",
    })

    expect(
      validateFlowConnection(graph, "agent:reviewer", "mcp:github"),
    ).toEqual({
      valid: true,
      action: "grant_capability",
      agentId: "worker-2",
      agentName: "reviewer",
      resourceCategory: "mcp",
      resourceKey: "github",
    })

    expect(
      validateFlowConnection(graph, "agent:builder", "mcp:github"),
    ).toEqual({
      valid: false,
      reason: "builder is already connected to github.",
    })
  })

  it("computes run trace highlight and deterministic 5-lane layout with tidy reset", () => {
    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, WORKER_B],
      runs: RUNS,
      triggers: TRIGGERS,
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      links: LINKS,
    })

    const trace = computeRunTrace(graph, RUNS[0]!, [ORCH, WORKER_A, WORKER_B])
    expect(trace).not.toBeNull()
    expect(trace!.nodeIds.has("trigger:trig-1")).toBe(true)
    expect(trace!.nodeIds.has("agent:orchestrator")).toBe(true)
    expect(trace!.nodeIds.has("agent:builder")).toBe(true)
    expect(trace!.nodeIds.has("mcp:github")).toBe(true)
    expect(trace!.nodeIds.has("agent:reviewer")).toBe(false)

    const saved = { "agent:builder": { x: 999, y: 777 } }
    const kept = computeFiveLaneLayout(graph.nodes, graph.edges, saved, [])
    expect(kept.positions["agent:builder"]).toEqual({ x: 999, y: 777 })

    const tidied = computeFiveLaneLayout(
      graph.nodes,
      graph.edges,
      saved,
      ["resources"],
      {
        forceTidy: true,
      },
    )
    expect(tidied.visibleNodes.some((n) => n.lane === "resources")).toBe(false)
    expect(tidied.positions["agent:builder"]?.x).toBe(680)
  })
})
