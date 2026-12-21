import { describe, expect, it } from "vitest"

import type {
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionRequestDto,
  HubRunDto,
  InboxItemDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import {
  ATTENTION_KINDS,
  buildAttention,
  countAttention,
  countPendingRequests,
  filterAttention,
  isEnvOpen,
  isPermissionOpen,
  workspaceNeedsTrust,
} from "./hub-attention.ts"

const WS = "/repo/hub-demo"
const OTHER = "/repo/other"

const DISCOVERY_CLEAN = {
  workspace: WS,
  has_agents_md: true,
  has_instructions_md: false,
  has_settings_yml: false,
  has_config_jsonc: false,
  agent_definitions: [] as string[],
  skills: [] as string[],
  mcp_trust: "trusted",
  hooks_trust: "absent",
  tools_trust: "absent",
  crons_trust: "absent",
  connectors_trust: "absent",
  hub_yml_trust: "absent",
  warnings: [] as string[],
} satisfies WorkspaceOverviewDto["discovery"]

const WORKSPACE: WorkspaceOverviewDto = {
  workspace: WS,
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: null,
  default_temperature: null,
  orchestrator: null,
  worker_count: 1,
  running_runs: 0,
  failed_runs: 0,
  discovery: { ...DISCOVERY_CLEAN },
}

const UNTRUSTED: WorkspaceOverviewDto = {
  ...WORKSPACE,
  discovery: {
    ...DISCOVERY_CLEAN,
    mcp_trust: "needs_trust",
    crons_trust: "needs_trust",
    connectors_trust: "absent",
  },
}

const AGENT: HubAgentDto = {
  id: "w-1",
  name: "builder",
  workspace: WS,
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

const OTHER_AGENT: HubAgentDto = { ...AGENT, id: "w-2", workspace: OTHER }

function inbox(overrides: Partial<InboxItemDto> = {}): InboxItemDto {
  return {
    kind: "approval",
    workspace: WS,
    agent_id: "w-1",
    agent_name: "builder",
    session_id: "ses-1",
    request_id: "req-1",
    created_at_ms: 100,
    stale: false,
    interrupted: false,
    approval_kind: "tool_call",
    preview: { title: "Run git status", detail: "git status" },
    questions: null,
    ...overrides,
  }
}

function permission(
  overrides: Partial<HubPermissionRequestDto> = {},
): HubPermissionRequestDto {
  return {
    id: "perm-1",
    workspace: WS,
    worker_id: "w-1",
    worker_name: "builder",
    session_id: "ses-1",
    kind: "mcp",
    target: "github",
    requested_level: "allow",
    reason: "Read PR",
    status: "pending_orchestrator",
    decision_note: null,
    decided_by: null,
    created_at_ms: 200,
    updated_at_ms: 200,
    ...overrides,
  }
}

function envRequest(
  overrides: Partial<HubEnvRequestDto> = {},
): HubEnvRequestDto {
  return {
    id: "env-1",
    workspace: WS,
    worker_id: "w-1",
    worker_name: "builder",
    session_id: "ses-1",
    key: "API_TOKEN",
    description: "",
    kind: "provide_and_grant",
    reason: "Needs the API token",
    is_secret: true,
    status: "pending_user",
    target_agent_id: null,
    decision_note: null,
    decided_by: null,
    created_at_ms: 300,
    updated_at_ms: 300,
    ...overrides,
  }
}

function run(overrides: Partial<HubRunDto> = {}): HubRunDto {
  return {
    id: "run-1",
    agent_id: "w-1",
    trigger_id: null,
    task_id: null,
    parent_run_id: null,
    session_id: "ses-1",
    prompt: "Build the dashboard",
    origin: "manual",
    state: "failed",
    parked_reason: null,
    started_at_ms: 10,
    ended_at_ms: 20,
    last_event_at_ms: 20,
    est_cost_usd: null,
    error: "Tests failed",
    ...overrides,
  }
}

describe("buildAttention", () => {
  it("returns nothing without a workspace", () => {
    expect(buildAttention({ inbox: [inbox()] }, null)).toEqual([])
    expect(countAttention({ inbox: [inbox()] }, null).total).toBe(0)
  })

  it("classifies approvals, questions, permissions, env requests, failed runs, and trust", () => {
    const items = buildAttention(
      {
        inbox: [
          inbox({ request_id: "req-approval" }),
          inbox({
            request_id: "req-question",
            kind: "question",
            preview: null,
            questions: [
              { header: "Auth", question: "JWT or cookie?", options: [], multiple: false },
            ],
          }),
        ],
        permissionRequests: [permission()],
        envRequests: [envRequest()],
        runs: [run()],
        agents: [AGENT],
        workspaces: [UNTRUSTED],
      },
      WS,
    )

    const kinds = items.map((item) => item.kind).sort()
    expect(kinds).toEqual(
      ["approval", "env", "failed_run", "permission", "question", "trust"].sort(),
    )
  })

  it("sorts errors before warnings before info, then newest first", () => {
    const items = buildAttention(
      {
        inbox: [inbox({ request_id: "req-1", created_at_ms: 500 })],
        permissionRequests: [permission({ created_at_ms: 900 })],
        runs: [run({ ended_at_ms: 100 })],
        agents: [AGENT],
      },
      WS,
    )

    expect(items.map((item) => item.severity)).toEqual([
      "error",
      "warning",
      "info",
    ])
    expect(items[0]?.kind).toBe("failed_run")
  })

  it("excludes dismissed failed runs", () => {
    const items = buildAttention(
      {
        runs: [run({ id: "r-dismissed", dismissed_at_ms: 500 })],
        agents: [AGENT],
      },
      WS,
    )
    expect(items).toEqual([])
  })

  it("marks stale and interrupted sessions as recoverable", () => {
    const items = buildAttention(
      {
        inbox: [
          inbox({ request_id: "a", stale: true }),
          inbox({ request_id: "b", interrupted: true }),
        ],
      },
      WS,
    )
    expect(items.every((item) => item.kind === "stale_session")).toBe(true)
    expect(items[0]?.detail).toContain("Recover")
  })

  it("isolates workspaces", () => {
    const items = buildAttention(
      {
        inbox: [
          inbox({ request_id: "mine" }),
          inbox({ request_id: "theirs", workspace: OTHER }),
        ],
        permissionRequests: [
          permission({ id: "mine" }),
          permission({ id: "theirs", workspace: OTHER }),
        ],
        envRequests: [
          envRequest({ id: "mine" }),
          envRequest({ id: "theirs", workspace: OTHER }),
        ],
        runs: [
          run({ id: "mine" }),
          run({ id: "theirs", agent_id: "w-2" }),
        ],
        agents: [AGENT, OTHER_AGENT],
        workspaces: [WORKSPACE, { ...UNTRUSTED, workspace: OTHER }],
      },
      WS,
    )

    expect(items.every((item) => item.workspace === WS)).toBe(true)
    expect(items).toHaveLength(4)
  })

  it("ignores resolved permission and env requests", () => {
    const items = buildAttention(
      {
        permissionRequests: [
          permission({ id: "p1", status: "approved" }),
          permission({ id: "p2", status: "denied" }),
        ],
        envRequests: [
          envRequest({ id: "e1", status: "approved" }),
          envRequest({ id: "e2", status: "denied" }),
        ],
      },
      WS,
    )
    expect(items).toEqual([])
  })

  it("ignores runs that did not fail and runs whose owner is unknown", () => {
    const items = buildAttention(
      {
        runs: [
          run({ id: "r1", state: "running" }),
          run({ id: "r2", agent_id: "missing" }),
        ],
        agents: [AGENT],
      },
      WS,
    )
    expect(items).toEqual([])
  })

  it("reports trust only for the selected workspace", () => {
    const items = buildAttention(
      { workspaces: [WORKSPACE, UNTRUSTED] },
      OTHER,
    )
    expect(items).toEqual([])
    const mine = buildAttention({ workspaces: [WORKSPACE, UNTRUSTED] }, WS)
    expect(mine).toHaveLength(1)
    expect(mine[0]?.detail).toContain("MCP")
    expect(mine[0]?.detail).toContain("crons")
  })
})

describe("countAttention", () => {
  it("counts each kind and the total", () => {
    const counts = countAttention(
      {
        inbox: [inbox({ request_id: "a" }), inbox({ request_id: "b", stale: true })],
        permissionRequests: [permission()],
        envRequests: [envRequest()],
        runs: [run()],
        agents: [AGENT],
        workspaces: [UNTRUSTED],
      },
      WS,
    )

    expect(counts.total).toBe(6)
    expect(counts.byKind.approval).toBe(1)
    expect(counts.byKind.stale_session).toBe(1)
    expect(counts.byKind.permission).toBe(1)
    expect(counts.byKind.env).toBe(1)
    expect(counts.byKind.failed_run).toBe(1)
    expect(counts.byKind.trust).toBe(1)
    expect(counts.byKind.question).toBe(0)
    expect(Object.keys(counts.byKind).sort()).toEqual([...ATTENTION_KINDS].sort())
  })
})

describe("countPendingRequests", () => {
  it("matches the reducer contract for a partial state", () => {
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

  it("tolerates a state that omits collections", () => {
    expect(countPendingRequests({}, "/a")).toBe(0)
  })
})

describe("filterAttention", () => {
  it("returns everything when no kind is set", () => {
    const items = buildAttention({ inbox: [inbox()] }, WS)
    expect(filterAttention(items, null)).toHaveLength(1)
  })

  it("keeps only the requested kind", () => {
    const items = buildAttention(
      {
        inbox: [inbox()],
        permissionRequests: [permission()],
      },
      WS,
    )
    expect(filterAttention(items, "permission")).toHaveLength(1)
    expect(filterAttention(items, "trust")).toHaveLength(0)
  })
})

describe("predicates", () => {
  it("treats only pending and escalated permissions as open", () => {
    expect(isPermissionOpen("pending_orchestrator")).toBe(true)
    expect(isPermissionOpen("escalated")).toBe(true)
    expect(isPermissionOpen("approved")).toBe(false)
  })

  it("treats pending_user as an open env request", () => {
    expect(isEnvOpen("pending_user")).toBe(true)
    expect(isEnvOpen("pending_orchestrator")).toBe(true)
    expect(isEnvOpen("escalated")).toBe(true)
    expect(isEnvOpen("approved")).toBe(false)
  })

  it("flags a workspace with any untrusted project file", () => {
    expect(workspaceNeedsTrust(WORKSPACE)).toBe(false)
    expect(workspaceNeedsTrust(UNTRUSTED)).toBe(true)
  })
})
