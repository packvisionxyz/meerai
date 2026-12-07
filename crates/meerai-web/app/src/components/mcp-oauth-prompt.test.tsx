// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { McpOAuthPrompt } from "./mcp-oauth-prompt.tsx"

describe("McpOAuthPrompt", () => {
  afterEach(() => {
    cleanup()
    vi.restoreAllMocks()
  })

  it("shows browser link, copy URL button, and expandable callback completion without noisy raw URL dump", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    })
    const onComplete = vi.fn().mockResolvedValue(undefined)

    render(
      <McpOAuthPrompt
        server="packvision"
        authorizeUrl="https://api.packvision.vn/oauth/authorize?client_id=c1&state=s1"
        onComplete={onComplete}
      />,
    )

    const link = screen.getByRole("link", { name: "Open browser" })
    expect(link.getAttribute("href")).toBe(
      "https://api.packvision.vn/oauth/authorize?client_id=c1&state=s1",
    )
    expect(link.getAttribute("target")).toBe("_blank")
    expect(
      screen.queryByText(
        "https://api.packvision.vn/oauth/authorize?client_id=c1&state=s1",
      ),
    ).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Copy URL" }))
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(
        "https://api.packvision.vn/oauth/authorize?client_id=c1&state=s1",
      )
    })

    fireEvent.click(screen.getByRole("button", { name: "Paste code" }))
    fireEvent.change(
      screen.getByLabelText("OAuth callback URL or code for packvision"),
      { target: { value: "http://127.0.0.1:45123/oauth/callback?code=ok" } },
    )
    fireEvent.click(screen.getByRole("button", { name: "Complete" }))

    await waitFor(() => {
      expect(onComplete).toHaveBeenCalledWith(
        "http://127.0.0.1:45123/oauth/callback?code=ok",
      )
    })
  })
})
