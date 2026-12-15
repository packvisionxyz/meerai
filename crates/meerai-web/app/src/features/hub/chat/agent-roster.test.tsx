// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type {
  HubAgentDto,
  HubRunDto,
  InboxItemDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { HubWorkspaceRail } from "../hub-workspace-rail.tsx"
import { buildAgentRoster } from "./agent-roster.ts"

afterEach(cleanup)

const WORKSPACE = "/repo/demo"

function makeAgent(overrides: Partial<HubAgentDto> = {}): HubAgentDto {
  return {
    id: "worker-1",
    name: "PackVision-support",
    workspace: WORKSPACE,
    role: "worker",
    state: "active",
    managed_by: "orch-1",
    agent_definition: null,
    instructions: null,
    provider: "openai_resp",
    model: "gpt-4o",
    approval_mode: "ask",
    tool_profile: "full",
    allowed_tools: null,
    permissions_yaml: null,
    capabilities: null,
    workspace_isolation: "shared_lock",
    notify_manager: "never",
    run_deadline_secs: 600,
    max_cost_usd: null,
    cost_window: "daily",
    max_concurrency: null,
    effort: null,
    temperature: null,
    created_at_ms: 1,
    updated_at_ms: 1,
    ...overrides,
  }
}

function makeRun(overrides: Partial<HubRunDto> = {}): HubRunDto {
  return {
    id: "run-1",
    agent_id: "worker-1",
    trigger_id: null,
    task_id: null,
    parent_run_id: null,
    session_id: "ses-1",
    prompt: "Check inbox",
    origin: "manual",
    state: "done",
    parked_reason: null,
    started_at_ms: 10,
    ended_at_ms: 20,
    last_event_at_ms: 20,
    est_cost_usd: null,
    error: null,
    dismissed_at_ms: null,
    ...overrides,
  }
}

function makeInbox(overrides: Partial<InboxItemDto> = {}): InboxItemDto {
  return {
    kind: "approval",
    workspace: WORKSPACE,
    agent_id: "worker-1",
    agent_name: "PackVision-support",
    session_id: "ses-1",
    run_id: "run-1",
    request_id: "req-1",
    created_at_ms: 10,
    stale: false,
    interrupted: false,
    approval_kind: "tool_call",
    preview: null,
    questions: null,
    ...overrides,
  }
}

function makeWorkspace(): WorkspaceOverviewDto {
  return {
    workspace: WORKSPACE,
    orchestrator: null,
    worker_count: 2,
    running_runs: 0,
    failed_runs: 0,
    discovery: {
      workspace: WORKSPACE,
      has_agents_md: false,
      has_instructions_md: false,
      has_settings_yml: false,
      has_config_jsonc: false,
      agent_definitions: [],
      skills: [],
      mcp_trust: "trusted",
      hooks_trust: "trusted",
      tools_trust: "trusted",
      crons_trust: "trusted",
      connectors_trust: "trusted",
      hub_yml_trust: "trusted",
      warnings: [],
    },
  }
}

describe("buildAgentRoster", () => {
  it("treats worker-wait parked runs as running instead of blocked", () => {
    const orch = makeAgent({ id: "orch-1", name: "PackVision-secretary", role: "orchestrator" })
    const worker = makeAgent()
    const roster = buildAgentRoster({
      workspace: WORKSPACE,
      agents: [orch, worker],
      runs: [
        makeRun({
          id: "run-orch",
          agent_id: "orch-1",
          state: "parked",
          parked_reason: "worker",
          ended_at_ms: null,
        }),
        makeRun({
          id: "run-worker",
          agent_id: "worker-1",
          state: "queued",
          ended_at_ms: null,
        }),
      ],
      activitiesByAgent: {},
      inbox: [],
      permissionRequests: [],
      envRequests: [],
    })

    expect(roster[0]).toMatchObject({
      status: "running",
      pendingCount: 0,
      failedCount: 0,
      attentionCount: 0,
      activityLine: "Waiting for worker…",
    })
    expect(roster[1]).toMatchObject({
      status: "running",
      pendingCount: 0,
      failedCount: 0,
      attentionCount: 0,
      activityLine: "Queued (waiting for lock)…",
    })
  })

  it("counts undismissed failed runs and ignores dismissed failed runs", () => {
    const worker = makeAgent()
    const roster = buildAgentRoster({
      workspace: WORKSPACE,
      agents: [worker],
      runs: [
        makeRun({ id: "r1", state: "failed", dismissed_at_ms: null }),
        makeRun({ id: "r2", state: "failed", dismissed_at_ms: 99 }),
      ],
      activitiesByAgent: {},
      inbox: [],
      permissionRequests: [],
      envRequests: [],
    })

    expect(roster[0]).toMatchObject({
      status: "error",
      pendingCount: 0,
      failedCount: 1,
      attentionCount: 1,
    })

    const cleared = buildAgentRoster({
      workspace: WORKSPACE,
      agents: [worker],
      runs: [makeRun({ id: "r2", state: "failed", dismissed_at_ms: 99 })],
      activitiesByAgent: {},
      inbox: [],
      permissionRequests: [],
      envRequests: [],
    })
    expect(cleared[0]).toMatchObject({
      status: "idle",
      failedCount: 0,
      attentionCount: 0,
    })
  })
})

describe("HubWorkspaceRail attention badges", () => {
  it("renders warning and destructive attention badges on worker rows", () => {
    const noop = vi.fn()
    const wPending = makeAgent({ id: "w-pending", name: "support" })
    const wFailed = makeAgent({ id: "w-failed", name: "ads" })
    render(
      <HubWorkspaceRail
        open
        workspaces={[makeWorkspace()]}
        selectedWorkspace={WORKSPACE}
        agents={[wPending, wFailed]}
        runs={[
          makeRun({
            id: "r-parked",
            agent_id: "w-pending",
            state: "parked",
            parked_reason: "approval",
            ended_at_ms: null,
          }),
          makeRun({
            id: "r-failed",
            agent_id: "w-failed",
            state: "failed",
            dismissed_at_ms: null,
          }),
        ]}
        activitiesByAgent={{}}
        inbox={[makeInbox({ agent_id: "w-pending", agent_name: "support" })]}
        permissionRequests={[]}
        envRequests={[]}
        activeChatAgentId={null}
        isChatActive={false}
        onSelectWorkspace={noop}
        onSelectAgent={noop}
        onCreateWorkspace={noop}
        onRegisterWorkspace={noop}
        onOpenTrust={noop}
        onRefresh={noop}
        onCloseRail={noop}
      />,
    )

    const badges = screen.getAllByLabelText("1 needing attention")
    expect(badges).toHaveLength(2)
    const failedBadge = badges.find((el) => el.className.includes("text-destructive"))
    const pendingBadge = badges.find((el) => el.className.includes("text-warning"))
    expect(failedBadge).toBeTruthy()
    expect(pendingBadge).toBeTruthy()
  })
})
