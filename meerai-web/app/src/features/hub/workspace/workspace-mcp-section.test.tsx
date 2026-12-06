// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type {
  WorkspaceCatalogDto,
  WorkspaceMcpItemDto,
} from "@/protocol/generated"

import { WorkspaceMcpSection } from "./workspace-mcp-section.tsx"

const BASE_CATALOG: WorkspaceCatalogDto = {
  workspace: "/repo/hub-demo",
  cost_window: "daily",
  telegram: {
    configured: false,
    enabled: false,
    trust_state: "absent",
    token_stored: false,
    chat_id: 0,
    allowed_user_ids: [],
    notify_approvals: true,
    notify_permissions: true,
    notify_questions: true,
    notify_failures: true,
    notify_completions: true,
    allow_chat: true,
    poll_timeout_secs: 25,
    connected: false,
  },
  mcp_servers: [],
  subagents: [],
  tools: [],
  env_vars: [],
  external_dirs: [],
  warnings: [],
}

const PACKVISION_NEEDS_AUTH: WorkspaceMcpItemDto = {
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
  auth_detail:
    'HTTP 401: Bearer resource_metadata="https://api.packvision.vn/.well-known/oauth-protected-resource"',
  tools: [],
}

describe("WorkspaceMcpSection", () => {
  let fetchSpy: ReturnType<typeof vi.fn>

  beforeEach(() => {
    vi.stubGlobal("open", vi.fn())
    fetchSpy = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url === "/api/hub/workspaces/mcp/auth/start") {
        return new Response(
          JSON.stringify({
            workspace: "/repo/hub-demo",
            name: "packvision",
            authorize_url: "https://api.packvision.vn/authorize?state=st-1",
            state: "st-1",
            callback_url: "http://127.0.0.1:54321/oauth/callback",
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/workspaces/mcp/auth/complete") {
        return new Response(
          JSON.stringify({
            ...BASE_CATALOG,
            mcp_servers: [
              {
                ...PACKVISION_NEEDS_AUTH,
                auth_kind: "oauth",
                auth_status: "authenticated",
                auth_detail: null,
                tools: ["packvision-search"],
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/workspaces/mcp/auth/clear") {
        return new Response(
          JSON.stringify({
            ...BASE_CATALOG,
            mcp_servers: [PACKVISION_NEEDS_AUTH],
          }),
          { status: 200 },
        )
      }
      return new Response(JSON.stringify(BASE_CATALOG), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it("starts and completes generic OAuth flow for HTTP MCP servers", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()

    const { rerender } = render(
      <WorkspaceMcpSection
        workspace="/repo/hub-demo"
        servers={[PACKVISION_NEEDS_AUTH]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Authorize" }))
    await waitFor(() => {
      expect(screen.getByRole("link", { name: "Open browser" })).toBeTruthy()
      expect(window.open).toHaveBeenCalledWith(
        "https://api.packvision.vn/authorize?state=st-1",
        "_blank",
        "noopener,noreferrer",
      )
    })

    fireEvent.click(screen.getByRole("button", { name: "Paste code" }))
    fireEvent.change(
      screen.getByLabelText("OAuth callback URL or code for packvision"),
      {
        target: {
          value: "http://127.0.0.1:54321/oauth/callback?code=c1&state=st-1",
        },
      },
    )
    fireEvent.click(screen.getByRole("button", { name: "Complete" }))

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/mcp/auth/complete",
        expect.objectContaining({ method: "POST" }),
      )
      expect(onCatalogUpdated).toHaveBeenCalledTimes(1)
    })

    rerender(
      <WorkspaceMcpSection
        workspace="/repo/hub-demo"
        servers={[
          {
            ...PACKVISION_NEEDS_AUTH,
            auth_kind: "oauth",
            auth_status: "authenticated",
            auth_detail: null,
            tools: ["packvision-search"],
          },
        ]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Clear auth" }))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/mcp/auth/clear",
        expect.objectContaining({ method: "POST" }),
      )
    })
    expect(onError).not.toHaveBeenCalled()
  })
})
