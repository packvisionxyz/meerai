// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { McpServerInfoDto } from "@/protocol/generated"

import { McpServersDialog } from "./mcp-servers-dialog.tsx"

const SERVER: McpServerInfoDto = {
  name: "packvision",
  kind: "http",
  enabled: true,
  status: "needs auth",
  tools: [],
  detail: "HTTP 401 unauthorized",
}

describe("McpServersDialog", () => {
  let fetchSpy: ReturnType<typeof vi.fn>

  beforeEach(() => {
    vi.stubGlobal("open", vi.fn())
    fetchSpy = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url.startsWith("/api/mcp/auth/status")) {
        return new Response(
          JSON.stringify({
            servers: [
              {
                server: "packvision",
                kind: "http",
                enabled: true,
                status: "needs auth",
                configuredAuth: "none",
                storedAuth: "none",
                hasToken: false,
                hasRefreshToken: false,
                expired: false,
                refreshed: false,
                scopes: [],
                envKeys: [],
                tools: [],
                detail: "HTTP 401 unauthorized",
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url === "/api/mcp/auth/start") {
        return new Response(
          JSON.stringify({
            server: "packvision",
            authorizeUrl: "https://api.packvision.vn/authorize?state=s1",
            callbackUrl: "http://127.0.0.1:41000/oauth/callback",
            state: "s1",
          }),
          { status: 200 },
        )
      }
      if (url === "/api/mcp/auth/complete") {
        return new Response(
          JSON.stringify({
            server: {
              server: "packvision",
              kind: "http",
              enabled: true,
              status: "connected",
              configuredAuth: "oauth",
              storedAuth: "oauth",
              hasToken: true,
              hasRefreshToken: true,
              expired: false,
              refreshed: false,
              scopes: ["mcp:read"],
              envKeys: [],
              tools: ["mcp__packvision__search"],
              detail: null,
            },
            mcpServers: [
              {
                name: "packvision",
                kind: "http",
                enabled: true,
                status: "connected",
                tools: ["mcp__packvision__search"],
              },
            ],
          }),
          { status: 200 },
        )
      }
      return new Response(JSON.stringify({ servers: [] }), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it("shows Authorize link + copyable URL and completes Agent mode OAuth", async () => {
    render(
      <McpServersDialog open servers={[SERVER]} onClose={() => undefined} />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Authorize" }))
    await waitFor(() => {
      expect(screen.getByRole("link", { name: "Open browser" })).toBeTruthy()
      expect(window.open).toHaveBeenCalledWith(
        "https://api.packvision.vn/authorize?state=s1",
        "_blank",
        "noopener,noreferrer",
      )
    })

    fireEvent.click(screen.getByRole("button", { name: "Paste code" }))
    fireEvent.change(
      screen.getByLabelText("OAuth callback URL or code for packvision"),
      { target: { value: "http://127.0.0.1:41000/oauth/callback?code=c1" } },
    )
    fireEvent.click(screen.getByRole("button", { name: "Complete" }))

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/mcp/auth/complete",
        expect.objectContaining({ method: "POST" }),
      )
    })
  })
})
