// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip.tsx"
import { useHubStore } from "@/state/hub-store.ts"

import { HubShell } from "./hub-shell.tsx"

const WORKSPACE = {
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
    has_agents_md: true,
    has_instructions_md: false,
    has_settings_yml: false,
    has_config_jsonc: false,
    agent_definitions: [],
    skills: [],
    mcp_trust: "trusted",
    hooks_trust: "absent",
    tools_trust: "absent",
    crons_trust: "absent",
    hub_yml_trust: "absent",
    warnings: [],
  },
}

const AGENT = {
  id: "orch-1",
  name: "orchestrator",
  workspace: "/repo/hub-demo",
  role: "orchestrator",
  state: "active",
  managed_by: null,
  agent_definition: null,
  instructions: "Manage workers",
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

const WORKER_BUILDER = {
  ...AGENT,
  id: "w-1",
  name: "builder",
  role: "worker",
}

const WORKER_REVIEWER = {
  ...AGENT,
  id: "w-2",
  name: "reviewer",
  role: "worker",
}

describe("HubFlow", () => {
  const fetchSpy = vi.fn()

  beforeEach(() => {
    useHubStore.getState().reset()
    localStorage.clear()
    fetchSpy.mockReset()
    fetchSpy.mockImplementation(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url === "/api/hub/status") {
        return new Response(
          JSON.stringify({
            enabled: true,
            workspaces: 1,
            agents: 1,
            active_sessions: 1,
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/workspaces")
        return new Response(JSON.stringify([WORKSPACE]), { status: 200 })
      if (url.includes("/api/fs/list")) {
        return Response.json({
          currentPath: "/repo/hub-demo",
          parentPath: "/repo",
          homePath: "/home/dev",
          shortcuts: [{ label: "Home", path: "/home/dev" }],
          entries: [
            { name: "src", path: "/repo/hub-demo/src", kind: "dir" },
            {
              name: "README.md",
              path: "/repo/hub-demo/README.md",
              kind: "file",
            },
          ],
        })
      }
      if (url.startsWith("/api/hub/workspaces/catalog")) {
        return new Response(
          JSON.stringify({
            workspace: "/repo/hub-demo",
            cost_window: "daily",
            mcp_servers: [],
            subagents: [],
            tools: [],
            env_vars: [],
            external_dirs: [],
            warnings: [],
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/agents/orch-1/threads")) {
        return new Response(
          JSON.stringify({
            agent_id: "orch-1",
            threads: [
              {
                session_id: "hs-1",
                agent_id: "orch-1",
                title: "Main Hub Thread",
                created_at_ms: 1,
                updated_at_ms: 2,
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/agents/w-1/threads")) {
        return new Response(
          JSON.stringify({
            agent_id: "w-1",
            threads: [
              {
                session_id: "hs-w1",
                agent_id: "w-1",
                title: "Builder Thread",
                created_at_ms: 1,
                updated_at_ms: 2,
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/agents/w-2/threads")) {
        return new Response(
          JSON.stringify({
            agent_id: "w-2",
            threads: [],
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/agents"))
        return new Response(
          JSON.stringify([AGENT, WORKER_BUILDER, WORKER_REVIEWER]),
          { status: 200 },
        )
      if (url.startsWith("/api/hub/sessions/hs-w1/events")) {
        return new Response(
          JSON.stringify({
            session_id: "hs-w1",
            live: true,
            status: "idle",
            provider: "anthropic",
            model: "claude-sonnet-4",
            entries: [
              {
                type: "assistant",
                data: {
                  id: "w-msg-1",
                  text: "worker hello",
                  reasoning: "",
                  atMs: 3,
                },
              },
            ],
            streaming_text: "",
            streaming_reasoning: "",
            total_entries: 1,
            has_more: false,
            next_before: null,
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/sessions/hs-1/events")) {
        const before20 = url.includes("before=20")
        return new Response(
          JSON.stringify({
            session_id: "hs-1",
            live: true,
            status: "idle",
            provider: "anthropic",
            model: "claude-sonnet-4",
            entries: before20
              ? [
                  {
                    type: "user",
                    data: {
                      id: "u1",
                      turnId: "t1",
                      text: "earlier hello",
                      atMs: 1,
                    },
                  },
                ]
              : [
                  {
                    type: "user",
                    data: {
                      id: "u2",
                      turnId: "t2",
                      text: "latest hello",
                      atMs: 2,
                    },
                  },
                ],
            streaming_text: "",
            streaming_reasoning: "",
            total_entries: 2,
            has_more: !before20,
            next_before: before20 ? null : 20,
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/sessions/hs-1/prompt") {
        return new Response(
          JSON.stringify({
            session_id: "hs-1",
            run: {
              id: "run-99",
              agent_id: "orch-1",
              trigger_id: null,
              task_id: null,
              parent_run_id: null,
              session_id: "hs-1",
              prompt: "check worker status",
              origin: "manual",
              state: "running",
              parked_reason: null,
              started_at_ms: 10,
              ended_at_ms: null,
              last_event_at_ms: 10,
              est_cost_usd: null,
              error: null,
            },
          }),
          { status: 202 },
        )
      }
      if (url.startsWith("/api/hub/inbox/hs-1/approvals/req-1")) {
        return new Response(JSON.stringify({ resolved: true, rerun: null }), {
          status: 200,
        })
      }
      if (url.startsWith("/api/hub/inbox")) {
        return new Response(
          JSON.stringify([
            {
              kind: "approval",
              workspace: "/repo/hub-demo",
              agent_id: "orch-1",
              agent_name: "orchestrator",
              session_id: "hs-1",
              request_id: "req-1",
              created_at_ms: 5,
              stale: false,
              interrupted: false,
              approval_kind: "tool_call",
              preview: { title: "Run git status", detail: "git status" },
              questions: null,
            },
          ]),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/permission-requests/perm-1/decide")) {
        return new Response(
          JSON.stringify({
            id: "perm-1",
            workspace: "/repo/hub-demo",
            worker_id: "w1",
            worker_name: "worker-1",
            session_id: "hs-2",
            kind: "mcp",
            target: "github",
            requested_level: "allow",
            reason: "Read PR",
            status: "approved",
            decision_note: null,
            decided_by: "operator",
            created_at_ms: 1,
            updated_at_ms: 2,
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/permission-requests")) {
        return new Response(
          JSON.stringify([
            {
              id: "perm-1",
              workspace: "/repo/hub-demo",
              worker_id: "w1",
              worker_name: "worker-1",
              session_id: "hs-2",
              kind: "mcp",
              target: "github",
              requested_level: "allow",
              reason: "Read PR",
              status: "pending_orchestrator",
              decision_note: null,
              decided_by: null,
              created_at_ms: 1,
              updated_at_ms: 1,
            },
          ]),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/workspaces/board")) {
        return new Response(
          JSON.stringify({
            board: {
              version: 1,
              nodes: {},
              collapsed_lanes: [],
              groups: [],
              notes: [],
            },
            sha256: null,
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/triggers" && input instanceof Request === false) {
        return new Response(JSON.stringify([]), { status: 200 })
      }
      if (url === "/api/hub/providers") {
        return new Response(
          JSON.stringify({
            defaultProvider: "anthropic",
            providers: [
              {
                id: "anthropic",
                displayName: "Anthropic",
                adapter: "anthropic",
                authKind: "apiKey",
                configured: true,
                statusBadge: "saved",
                envVars: [],
                isCustom: false,
              },
            ],
            models: [
              {
                id: "claude-sonnet-4",
                provider: "anthropic",
                displayName: "Claude Sonnet 4",
                supportsReasoning: true,
                supportsVision: true,
                supportsTools: true,
                isCustom: false,
              },
              {
                id: "claude-opus-4",
                provider: "anthropic",
                displayName: "Claude Opus 4",
                supportsReasoning: true,
                supportsVision: true,
                supportsTools: true,
                isCustom: false,
              },
            ],
            recentModels: {},
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/workspaces/files")) {
        return new Response(
          JSON.stringify({
            files: ["src/lib.rs", "README.md"],
            dirs: ["src"],
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/sessions/hs-1/model") {
        return new Response(JSON.stringify({ accepted: true }), { status: 200 })
      }
      if (url === "/api/hub/providers/copy-from-agent") {
        return new Response(JSON.stringify({ copied: 2, skipped: 0 }), {
          status: 200,
        })
      }
      if (url === "/api/hub/notifications") {
        return new Response(
          JSON.stringify([
            {
              id: "notif-1",
              workspace: "/repo/hub-demo",
              agent_id: "orch-1",
              agent_name: "orchestrator",
              run_id: "run-1",
              state: "done",
              est_cost_usd: 0.01,
              summary: "Completed workspace check",
              created_at_ms: 10,
              acknowledged: false,
            },
          ]),
          { status: 200 },
        )
      }
      if (url === "/api/hub/notifications/notif-1/ack") {
        return new Response(JSON.stringify({ acknowledged: true }), {
          status: 200,
        })
      }
      return new Response(JSON.stringify([]), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    )
    vi.stubGlobal(
      "DOMMatrixReadOnly",
      class {
        m22 = 1
      },
    )
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  function mountHub() {
    return render(
      <TooltipProvider>
        <HubShell />
      </TooltipProvider>,
    )
  }

  it("switches cleanly between Classic and Board displays and supports paginated Hub Chat & inline approvals", async () => {
    mountHub()

    await waitFor(() => {
      expect(screen.getByText("latest hello")).toBeTruthy()
    })

    expect(screen.queryByLabelText("Session mode")).toBeNull()
    expect(screen.queryByLabelText("Session effort")).toBeNull()
    expect(screen.queryByLabelText("Select Hub agent")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Chat with builder" }))
    await waitFor(() => {
      expect(screen.getByText("worker hello")).toBeTruthy()
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Switch chat to reviewer" }),
    )
    await waitFor(() => {
      expect(screen.getByText("Start a chat with reviewer")).toBeTruthy()
      expect(screen.queryByText("worker hello")).toBeNull()
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Chat with orchestrator" }),
    )
    await waitFor(() => {
      expect(screen.getByText("latest hello")).toBeTruthy()
    })
    expect(
      screen.getByRole("button", { name: "Model: claude-sonnet-4" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Provider: anthropic" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Temperature: auto" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Reasoning effort: auto" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Approval mode: auto (fixed)" }),
    ).toBeTruthy()

    fireEvent.click(screen.getByText("Load earlier messages"))
    await waitFor(() => {
      expect(screen.getByText("earlier hello")).toBeTruthy()
    })

    fireEvent.click(screen.getByText("Accept"))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/inbox/hs-1/approvals/req-1",
        expect.objectContaining({ method: "POST" }),
      )
    })

    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "check worker status" } })
    fireEvent.keyDown(textarea, { key: "Enter" })
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/sessions/hs-1/prompt",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({ prompt: "check worker status" }),
        }),
      )
    })

    fireEvent.click(screen.getByText("Board"))
    await waitFor(() => {
      expect(screen.getByText("Export blueprint")).toBeTruthy()
    })

    fireEvent.click(screen.getByText("Classic"))
    await waitFor(() => {
      expect(screen.getByText("latest hello")).toBeTruthy()
    })

    // Model picker in Hub matches Agent's Model & Sampling dialog
    fireEvent.click(
      screen.getByRole("button", { name: "Model: claude-sonnet-4" }),
    )
    await waitFor(() => {
      expect(screen.getByText("Model & Sampling")).toBeTruthy()
      expect(screen.getByText("claude-opus-4")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("claude-opus-4"))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/sessions/hs-1/model",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            provider: "anthropic",
            model: "claude-opus-4",
          }),
        }),
      )
    })

    // Attach file and dir in Hub composer, remove one, and submit
    fireEvent.click(
      screen.getByRole("button", { name: "Attach files or directories" }),
    )
    await waitFor(() => {
      expect(screen.getByText("src/")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("src/"))
    fireEvent.click(screen.getByText("README.md"))
    fireEvent.click(screen.getByRole("button", { name: "Done" }))

    fireEvent.click(
      screen.getByRole("button", { name: "Remove /repo/hub-demo/README.md" }),
    )
    expect(screen.queryByText("README.md")).toBeNull()

    fireEvent.change(screen.getByLabelText("Prompt composer"), {
      target: { value: "review hub files" },
    })
    fireEvent.keyDown(screen.getByLabelText("Prompt composer"), {
      key: "Enter",
    })
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/sessions/hs-1/prompt",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            prompt: "review hub files",
            attachments: [{ path: "/repo/hub-demo/src", kind: "dir" }],
          }),
        }),
      )
    })
  })

  it("renders revealed webhook secrets once without persisting to localStorage and handles Ops + Hub Vault copy", async () => {
    mountHub()

    await waitFor(() => {
      expect(screen.getByText("Ops")).toBeTruthy()
    })

    fireEvent.click(screen.getByText("Ops"))
    const main = document.getElementById("main-content") as HTMLElement
    await waitFor(() => {
      expect(within(main).getByText("Approve & resume")).toBeTruthy()
    })
    expect(screen.queryByText(/^Notifications \(/)).toBeNull()
    fireEvent.click(within(main).getByText("Approve & resume"))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/permission-requests/perm-1/decide",
        expect.objectContaining({ method: "POST" }),
      )
    })

    const notifButton = screen.getByRole("button", { name: "Notifications" })
    expect(notifButton.textContent).toBe("1")
    expect(notifButton.querySelector("svg")).toBeNull()
    fireEvent.click(notifButton)
    await waitFor(() => {
      const summary = screen.getByText("Completed workspace check")
      expect(summary).toBeTruthy()
      expect(summary.className).toContain("line-clamp-2")
      expect(summary.getAttribute("title")).toBe("Completed workspace check")
      const scrollList = summary.closest(".overflow-y-auto")
      expect(scrollList?.className).toContain("overflow-x-hidden")
    })
    fireEvent.click(
      screen.getByRole("button", { name: "Acknowledge notification" }),
    )
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/notifications/notif-1/ack",
        expect.objectContaining({ method: "POST" }),
      )
    })
    fireEvent.click(screen.getByRole("button", { name: "Done" }))

    useHubStore.getState().dispatch({
      type: "applyHubEvent",
      event: { type: "notification_acked", data: { id: "notif-1" } },
    })
    await waitFor(() => {
      const updatedNotifButton = screen.getByRole("button", {
        name: "Notifications",
      })
      expect(updatedNotifButton.textContent).toBe("")
      expect(updatedNotifButton.querySelector("svg")).not.toBeNull()
    })

    fireEvent.click(screen.getByText("Workspace"))
    await waitFor(() => {
      expect(screen.getByText("Workspace Settings")).toBeTruthy()
    })
    fireEvent.click(screen.getByRole("radio", { name: "Integrations" }))
    expect(within(main).getByText("MCP servers")).toBeTruthy()
    fireEvent.click(screen.getByRole("radio", { name: "Extensions" }))
    expect(screen.getByText("Custom tools")).toBeTruthy()
    fireEvent.click(screen.getByRole("radio", { name: "Access" }))
    expect(screen.getByText("Environment & secrets")).toBeTruthy()

    useHubStore.getState().dispatch({
      type: "setRevealedSecret",
      secret: { title: "New webhook token", token: "whsec_secret_123" },
    })
    await waitFor(() => {
      expect(screen.getByText("whsec_secret_123")).toBeTruthy()
    })
    expect(localStorage.length).toBe(0)

    fireEvent.click(screen.getByText("Hub Vault"))
    await waitFor(() => {
      expect(screen.getByText("Copy from Agent vault")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("Copy from Agent vault"))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/providers/copy-from-agent",
        expect.objectContaining({ method: "POST" }),
      )
    })
  })

  it("shows only user-submitted manual queued runs in the composer queue", async () => {
    mountHub()

    await waitFor(() => {
      expect(screen.getByText("latest hello")).toBeTruthy()
    })

    const baseRun = {
      agent_id: "orch-1",
      trigger_id: null,
      task_id: null,
      parent_run_id: null,
      session_id: "hs-1",
      state: "queued" as const,
      parked_reason: null,
      started_at_ms: 10,
      ended_at_ms: null,
      last_event_at_ms: 10,
      est_cost_usd: null,
      error: null,
    }

    for (const run of [
      {
        ...baseRun,
        id: "run-chain",
        prompt: "Worker 'builder' (w-1) run r-1 transitioned (completed): done",
        origin: "chain" as const,
      },
      {
        ...baseRun,
        id: "run-delegated",
        prompt: "Delegated task prompt",
        origin: "manual" as const,
        parent_run_id: "run-parent",
        task_id: "task-1",
      },
      {
        ...baseRun,
        id: "run-schedule",
        prompt: "Scheduled cron prompt",
        origin: "schedule" as const,
      },
      {
        ...baseRun,
        id: "run-webhook",
        prompt: "Webhook payload prompt",
        origin: "webhook" as const,
      },
      {
        ...baseRun,
        id: "run-manual-user",
        prompt: "User queued follow-up",
        origin: "manual" as const,
      },
    ]) {
      useHubStore.getState().dispatch({
        type: "applyHubEvent",
        event: { type: "run_updated", data: { run } },
      })
    }

    await waitFor(() => {
      expect(screen.getByText("User queued follow-up")).toBeTruthy()
    })
    expect(
      screen.queryByText(/Worker 'builder' \(w-1\) run r-1 transitioned/),
    ).toBeNull()
    expect(screen.queryByText("Delegated task prompt")).toBeNull()
    expect(screen.queryByText("Scheduled cron prompt")).toBeNull()
    expect(screen.queryByText("Webhook payload prompt")).toBeNull()
  })

  it("shows MCP list with Authorize CTA in Hub chat sidebar instead of a top banner", async () => {
    vi.stubGlobal("open", vi.fn())
    const catalogWithMcp = {
      workspace: "/repo/hub-demo",
      cost_window: "daily",
      mcp_servers: [
        {
          name: "packvision",
          transport: "http",
          enabled: true,
          read_only: false,
          timeout_ms: 30000,
          source: ".mcp.json",
          args: [],
          env_keys: [],
          url: "https://api.packvision.vn/mcp",
          header_keys: [],
          auth_kind: "none",
          auth_env_keys: [],
          oauth_scopes: [],
          auth_status: "needs_auth",
          auth_detail: "HTTP 401 WWW-Authenticate header noise",
          tools: [],
        },
      ],
      subagents: [],
      tools: [],
      env_vars: [],
      external_dirs: [],
      warnings: [],
    }
    const baseFetch = globalThis.fetch
    const fetchMock = vi.fn(
      async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString()
        if (url.startsWith("/api/hub/workspaces/catalog")) {
          return new Response(JSON.stringify(catalogWithMcp), { status: 200 })
        }
        if (url === "/api/hub/workspaces/mcp/auth/start") {
          return new Response(
            JSON.stringify({
              workspace: "/repo/hub-demo",
              name: "packvision",
              authorize_url: "https://api.packvision.vn/authorize?state=s1",
              state: "s1",
              callback_url: "http://127.0.0.1:54321/oauth/callback",
            }),
            { status: 200 },
          )
        }
        return baseFetch(input, init)
      },
    )
    vi.stubGlobal("fetch", fetchMock)

    mountHub()

    await waitFor(() => {
      expect(screen.getByText("packvision")).toBeTruthy()
      expect(screen.getByRole("button", { name: "Authorize" })).toBeTruthy()
    })
    expect(
      screen.queryByText("HTTP 401 WWW-Authenticate header noise"),
    ).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Authorize" }))
    await waitFor(() => {
      expect(window.open).toHaveBeenCalledWith(
        "https://api.packvision.vn/authorize?state=s1",
        "_blank",
        "noopener,noreferrer",
      )
      expect(screen.getByRole("link", { name: "Open" })).toBeTruthy()
      expect(screen.getByRole("button", { name: "Copy URL" })).toBeTruthy()
    })
  })

  it("opens a blank composer on + Thread without auto-sending a readiness prompt", async () => {
    const baseFetch = globalThis.fetch
    let threadsCreated = false
    const fetchMock = vi.fn(
      async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString()
        if (url === "/api/hub/agents/orch-1/run") {
          threadsCreated = true
          return new Response(
            JSON.stringify({
              id: "run-new-1",
              agent_id: "orch-1",
              trigger_id: null,
              task_id: null,
              parent_run_id: null,
              session_id: "hs-new-1",
              prompt: "Build the release notes",
              origin: "manual",
              state: "running",
              parked_reason: null,
              started_at_ms: 20,
              ended_at_ms: null,
              last_event_at_ms: 20,
              est_cost_usd: null,
              error: null,
            }),
            { status: 202 },
          )
        }
        if (
          url.startsWith("/api/hub/agents/orch-1/threads") &&
          threadsCreated
        ) {
          return new Response(
            JSON.stringify({
              agent_id: "orch-1",
              threads: [
                {
                  session_id: "hs-new-1",
                  agent_id: "orch-1",
                  title: "Build the release notes",
                  created_at_ms: 20,
                  updated_at_ms: 20,
                },
                {
                  session_id: "hs-1",
                  agent_id: "orch-1",
                  title: "Main Hub Thread",
                  created_at_ms: 1,
                  updated_at_ms: 2,
                },
              ],
            }),
            { status: 200 },
          )
        }
        if (url.startsWith("/api/hub/sessions/hs-new-1/events")) {
          return new Response(
            JSON.stringify({
              session_id: "hs-new-1",
              live: true,
              status: "running",
              provider: "anthropic",
              model: "claude-sonnet-4",
              entries: [],
              streaming_text: "",
              streaming_reasoning: "",
              total_entries: 0,
              has_more: false,
              next_before: null,
            }),
            { status: 200 },
          )
        }
        return baseFetch(input, init)
      },
    )
    vi.stubGlobal("fetch", fetchMock)

    mountHub()

    await waitFor(() => {
      expect(screen.getByText("latest hello")).toBeTruthy()
    })

    fireEvent.click(screen.getByRole("button", { name: "Thread" }))

    await waitFor(() => {
      expect(screen.getByText("Start a chat with orchestrator")).toBeTruthy()
    })
    expect(
      fetchMock.mock.calls.filter(
        ([input]) =>
          (typeof input === "string" ? input : input.toString()) ===
          "/api/hub/agents/orch-1/run",
      ),
    ).toHaveLength(0)

    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, {
      target: { value: "Build the release notes" },
    })
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledWith(
        "/api/hub/agents/orch-1/run",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            prompt: "Build the release notes",
            new_thread: true,
          }),
        }),
      )
      expect(useHubStore.getState().hub.activeChatSessionId).toBe("hs-new-1")
    })
  })
})
