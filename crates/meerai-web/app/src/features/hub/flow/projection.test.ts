import { describe, expect, it } from "vitest"

import type {
  HubAgentActivityDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  HubTaskDto,
  InboxItemDto,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

import {
  computeOrgBoardLayout,
  DEFAULT_ENV_NOTE_POSITION,
  WORKSPACE_ENV_NOTE_NODE_ID,
} from "./layout.ts"
import { projectHubGraph, validateFlowConnection } from "./projection.ts"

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
  },
  workspace_isolation: "shared_lock",
  notify_manager: "always",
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
  dispatch_held: false,
  network_policy: null,  connectors: [],
  connector_packs: [],
  mcp_servers: [],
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
  tools: [],
  env_vars: [
    {
      key: "DEPLOY_KEY",
      description: "Secret deployment key",
      is_secret: true,
      is_set: true,
      updated_at_ms: 100,
    },
  ],
  external_dirs: [],
  warnings: [],
}

const TASKS: HubTaskDto[] = [
  {
    id: "task-1",
    workspace: WORKSPACE,
    orchestrator_id: "orch-1",
    title: "Implement auth guard",
    goal: "Add token check",
    status: "in_progress",
    assigned_agent_id: "worker-1",
    active_run_id: "run-1",
    summary: null,
    created_at_ms: 1,
    updated_at_ms: 2,
  },
  {
    id: "task-2",
    workspace: WORKSPACE,
    orchestrator_id: "orch-1",
    title: "Review API",
    goal: "Check types",
    status: "done",
    assigned_agent_id: "worker-2",
    active_run_id: null,
    summary: "Approved",
    created_at_ms: 1,
    updated_at_ms: 2,
  },
]

const RUNS: HubRunDto[] = [
  {
    id: "run-1",
    agent_id: "worker-1",
    trigger_id: null,
    task_id: "task-1",
    parent_run_id: "run-orch",
    session_id: "ses-1",
    prompt: "Implement auth guard",
    origin: "manual",
    state: "running",
    parked_reason: null,
    started_at_ms: 100,
    ended_at_ms: null,
    last_event_at_ms: 101,
    est_cost_usd: 0.42,
    error: null,
  },
]

describe("projection & org layout", () => {
  it("projects manager and workers by default and reveals per-worker subagents on demand", () => {
    const activities: Record<string, HubAgentActivityDto> = {
      "worker-1": {
        agent_id: "worker-1",
        workspace: WORKSPACE,
        session_id: "ses-1",
        kind: "working",
        summary: "Editing src/auth.ts",
        active_tool: "code-edit_file",
        active_subagent: "research",
        peer_agent_id: "orch-1",
        direction: "to_worker",
        updated_at_ms: 200,
      },
      "worker-2": {
        agent_id: "worker-2",
        workspace: WORKSPACE,
        session_id: "ses-2",
        kind: "inform",
        summary: "All tests passed",
        peer_agent_id: "orch-1",
        direction: "to_manager",
        updated_at_ms: 210,
      },
    }

    const defaultWorker = {
      ...WORKER_B,
      provider: null,
      model: null,
    }

    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, defaultWorker],
      runs: RUNS,
      tasks: TASKS,
      inbox: [] as InboxItemDto[],
      permissionRequests: [] as HubPermissionRequestDto[],
      envRequests: [] as HubEnvRequestDto[],
      catalog: CATALOG,
      activitiesByAgent: activities,
    })

    const ids = new Set(graph.nodes.map((n) => n.id))
    expect(ids.has("agent:orchestrator")).toBe(true)
    expect(ids.has("agent:builder")).toBe(true)
    expect(ids.has("agent:reviewer")).toBe(true)
    expect(ids.has("subagent:orchestrator:research")).toBe(false)
    expect(ids.has("subagent:builder:research")).toBe(false)
    expect(ids.has("env:DEPLOY_KEY")).toBe(false)

    const managerNode = graph.nodes.find((n) => n.id === "agent:orchestrator")
    expect(managerNode?.badge).toBe("Manager")

    const builderNode = graph.nodes.find((n) => n.id === "agent:builder")
    expect(builderNode?.status).toBe("running")
    expect(builderNode?.badge).toBeNull()
    expect(builderNode?.costUsd).toBeCloseTo(0.42)
    expect(builderNode?.ongoingTaskCount).toBe(1)
    expect(builderNode?.subagentCount).toBe(1)
    expect(builderNode?.subagentsExpanded).toBe(false)
    expect(builderNode?.activeTool).toBe("code-edit_file")

    const reviewerNode = graph.nodes.find((n) => n.id === "agent:reviewer")
    expect(reviewerNode?.subtitle).toBe("")
    expect(reviewerNode?.badge).toBeNull()

    const managesBuilder = graph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:builder",
    )
    expect(managesBuilder?.direction).toBe("forward")
    expect(managesBuilder?.fromLabel).toBe("orchestrator")
    expect(managesBuilder?.toLabel).toBe("builder")
    expect(managesBuilder?.bubbleKind).toBe("working")
    expect(managesBuilder?.bubbleText).toBe("Editing src/auth.ts")

    const managesReviewer = graph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:reviewer",
    )
    expect(managesReviewer?.direction).toBe("reverse")
    expect(managesReviewer?.fromLabel).toBe("reviewer")
    expect(managesReviewer?.toLabel).toBe("orchestrator")
    expect(managesReviewer?.bubbleKind).toBe("inform")
    expect(managesReviewer?.bubbleText).toBe("All tests passed")

    const expandedGraph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, defaultWorker],
      runs: RUNS,
      tasks: TASKS,
      inbox: [] as InboxItemDto[],
      permissionRequests: [] as HubPermissionRequestDto[],
      envRequests: [] as HubEnvRequestDto[],
      catalog: CATALOG,
      activitiesByAgent: activities,
      expandedSubagentOwners: new Set(["worker-1"]),
    })

    const expandedIds = new Set(expandedGraph.nodes.map((n) => n.id))
    expect(expandedIds.has("subagent:builder:research")).toBe(true)
    expect(expandedIds.has("subagent:orchestrator:research")).toBe(false)

    const subNode = expandedGraph.nodes.find(
      (n) => n.id === "subagent:builder:research",
    )
    expect(subNode?.subtitle).toBe("")
    expect(subNode?.badge).toBeNull()

    const subEdge = expandedGraph.edges.find(
      (e) => e.id === "edge:agent:builder->subagent:builder:research",
    )
    expect(subEdge?.bubbleKind).toBe("working")
    expect(subEdge?.bubbleText).toBe("Editing src/auth.ts")
  })

  it("annotates reverse question and error bubbles, hides idle edge noise, and enforces 2-level hierarchy", () => {
    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, WORKER_B],
      runs: [
        {
          ...RUNS[0]!,
          id: "run-err",
          agent_id: "worker-2",
          state: "failed",
          error: "Tests failed",
        },
      ],
      inbox: [
        {
          kind: "question",
          workspace: WORKSPACE,
          agent_id: "worker-1",
          agent_name: "builder",
          session_id: "ses-1",
          request_id: "q-1",
          created_at_ms: 1,
          stale: false,
          interrupted: false,
          questions: [
            {
              header: "Auth",
              question: "Use JWT or cookie?",
              options: [],
              multiple: false,
            },
          ],
        },
      ],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
    })

    const builderEdge = graph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:builder",
    )
    expect(builderEdge?.direction).toBe("reverse")
    expect(builderEdge?.bubbleKind).toBe("question")
    expect(builderEdge?.bubbleText).toContain("Use JWT or cookie?")

    const reviewerEdge = graph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:reviewer",
    )
    expect(reviewerEdge?.direction).toBe("reverse")
    expect(reviewerEdge?.bubbleKind).toBe("error")
    expect(reviewerEdge?.bubbleText).toBe("Tests failed")

    const idleGraph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A],
      runs: [],
      tasks: [],
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      expandedSubagentOwners: new Set(["worker-1"]),
    })
    const idleManages = idleGraph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:builder",
    )
    expect(idleManages?.bubbleKind).toBe("idle")
    expect(idleManages?.bubbleText).toBe("")
    const idleSubEdge = idleGraph.edges.find(
      (e) => e.id === "edge:agent:builder->subagent:builder:research",
    )
    expect(idleSubEdge?.bubbleKind).toBe("idle")
    expect(idleSubEdge?.bubbleText).toBe("")

    expect(
      validateFlowConnection(graph, "agent:builder", "agent:reviewer"),
    ).toEqual({
      valid: false,
      reason:
        "Hub is a 2-level org: workers report to the manager and manage their own subagents.",
    })
  })

  it("ignores dismissed failed runs and stale failures superseded by a newer done run", () => {
    const dismissedGraph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_B],
      runs: [
        {
          ...RUNS[0]!,
          id: "run-err-dismissed",
          agent_id: "worker-2",
          state: "failed",
          error: "Old failure",
          dismissed_at_ms: 500,
        },
      ],
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      activitiesByAgent: {
        "worker-2": {
          agent_id: "worker-2",
          workspace: WORKSPACE,
          session_id: "ses-2",
          kind: "inform",
          summary: "All stale values replaced. Triage complete.",
          peer_agent_id: ORCH.id,
          direction: "to_manager",
          updated_at_ms: 600,
        },
      },
    })
    const dismissedNode = dismissedGraph.nodes.find(
      (n) => n.id === "agent:reviewer",
    )
    const dismissedEdge = dismissedGraph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:reviewer",
    )
    expect(dismissedNode?.status).toBe("idle")
    expect(dismissedNode?.liveSummary).toBe(
      "All stale values replaced. Triage complete.",
    )
    expect(dismissedEdge?.bubbleKind).toBe("inform")
    expect(dismissedEdge?.status).toBe("normal")

    const recoveredGraph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_B],
      runs: [
        {
          ...RUNS[0]!,
          id: "run-err-old",
          agent_id: "worker-2",
          state: "failed",
          error: "Old failure",
          started_at_ms: 100,
          ended_at_ms: 150,
          dismissed_at_ms: null,
        },
        {
          ...RUNS[0]!,
          id: "run-done-new",
          agent_id: "worker-2",
          state: "done",
          error: null,
          started_at_ms: 200,
          ended_at_ms: 250,
          dismissed_at_ms: null,
        },
      ],
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      activitiesByAgent: {
        "worker-2": {
          agent_id: "worker-2",
          workspace: WORKSPACE,
          session_id: "ses-2",
          kind: "inform",
          summary: "Triage complete.",
          peer_agent_id: ORCH.id,
          direction: "to_manager",
          updated_at_ms: 250,
        },
      },
    })
    expect(
      recoveredGraph.nodes.find((n) => n.id === "agent:reviewer")?.status,
    ).toBe("idle")
    expect(
      recoveredGraph.edges.find(
        (e) => e.id === "edge:agent:orchestrator->agent:reviewer",
      )?.bubbleKind,
    ).toBe("inform")

    const activeErrWithInformGraph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_B],
      runs: [
        {
          ...RUNS[0]!,
          id: "run-err-active",
          agent_id: "worker-2",
          state: "failed",
          error: "Boom",
          started_at_ms: 300,
          ended_at_ms: 310,
          dismissed_at_ms: null,
        },
      ],
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      activitiesByAgent: {
        "worker-2": {
          agent_id: "worker-2",
          workspace: WORKSPACE,
          session_id: "ses-2",
          kind: "inform",
          summary: "Normal report text",
          peer_agent_id: ORCH.id,
          direction: "to_manager",
          updated_at_ms: 320,
        },
      },
    })
    const activeErrNode = activeErrWithInformGraph.nodes.find(
      (n) => n.id === "agent:reviewer",
    )
    const activeErrEdge = activeErrWithInformGraph.edges.find(
      (e) => e.id === "edge:agent:orchestrator->agent:reviewer",
    )
    expect(activeErrNode?.status).toBe("error")
    expect(activeErrNode?.liveSummary).toBe("Boom")
    expect(activeErrEdge?.bubbleKind).toBe("error")
    expect(activeErrEdge?.bubbleText).toBe("Boom")
  })

  it("lays out manager above workers and expanded subagents without horizontal overlap while preserving saved positions", () => {
    const multiSubWorker: HubAgentDto = {
      ...WORKER_A,
      capabilities: {
        subagents: [
          { agent_type: "research", permission: "allow" },
          { agent_type: "explore", permission: "allow" },
          { agent_type: "build", permission: "allow" },
        ],
      },
    }
    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, multiSubWorker, WORKER_B],
      runs: RUNS,
      tasks: TASKS,
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      expandedSubagentOwners: new Set(["worker-1"]),
    })

    const saved = { "agent:builder": { x: 999, y: 777 } }
    const kept = computeOrgBoardLayout(graph.nodes, graph.edges, saved)
    expect(kept.positions["agent:builder"]).toEqual({ x: 999, y: 777 })

    const tidied = computeOrgBoardLayout(graph.nodes, graph.edges, saved, {
      forceTidy: true,
    })
    const ceoPos = tidied.positions["agent:orchestrator"]!
    const builderPos = tidied.positions["agent:builder"]!
    const reviewerPos = tidied.positions["agent:reviewer"]!
    const subPos = tidied.positions["subagent:builder:research"]!
    const subRight = Math.max(
      tidied.positions["subagent:builder:build"]!.x + 144,
      tidied.positions["subagent:builder:explore"]!.x + 144,
      subPos.x + 144,
    )
    expect(ceoPos.y).toBeLessThan(builderPos.y)
    expect(builderPos.y).toBeLessThan(subPos.y)
    expect(reviewerPos.x).toBeGreaterThan(subRight)
    expect(WORKSPACE_ENV_NOTE_NODE_ID).toBe("note:workspace-env")
    expect(DEFAULT_ENV_NOTE_POSITION.x).toBeGreaterThan(0)
  })

  it("omits nodes from a collapsed lane and keeps the rest positioned", () => {
    const graph = projectHubGraph({
      workspace: WORKSPACE,
      agents: [ORCH, WORKER_A, WORKER_B],
      runs: RUNS,
      tasks: TASKS,
      inbox: [],
      permissionRequests: [],
      envRequests: [],
      catalog: CATALOG,
      expandedSubagentOwners: new Set(["worker-1"]),
    })

    const all = computeOrgBoardLayout(graph.nodes, graph.edges, {}, {
      forceTidy: true,
    })
    expect(all.visibleNodes.length).toBe(graph.nodes.length)

    const noSubs = computeOrgBoardLayout(graph.nodes, graph.edges, {}, {
      forceTidy: true,
      collapsedLanes: new Set(["subagents"]),
    })
    expect(noSubs.visibleNodes.every((n) => n.lane !== "subagents")).toBe(true)
    expect(noSubs.positions["subagent:builder:research"]).toBeUndefined()
    expect(noSubs.positions["agent:builder"]).toBeDefined()

    const noWorkers = computeOrgBoardLayout(graph.nodes, graph.edges, {}, {
      forceTidy: true,
      collapsedLanes: new Set(["workers"]),
    })
    expect(noWorkers.visibleNodes.every((n) => n.lane !== "workers")).toBe(true)
    expect(noWorkers.positions["agent:builder"]).toBeUndefined()
    expect(noWorkers.positions["subagent:builder:research"]).toBeUndefined()
    expect(
      noWorkers.visibleNodes.some((n) => n.id === "subagent:builder:research"),
    ).toBe(false)
    expect(noWorkers.positions["agent:orchestrator"]).toBeDefined()

    const empty = computeOrgBoardLayout(graph.nodes, graph.edges, {}, {
      forceTidy: true,
      collapsedLanes: new Set(["manager", "workers", "subagents"]),
    })
    expect(empty.visibleNodes).toEqual([])
  })
})
