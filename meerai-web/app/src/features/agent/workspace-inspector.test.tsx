// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { HostInfoDto } from "@/protocol/generated"

import { WorkspaceInspector } from "./workspace-inspector.tsx"

const HOST_INFO: HostInfoDto = {
  workspaceRoot: "/repo/demo",
  acpPresets: [],
  agents: [],
  skills: [],
  mcpServers: [
    {
      name: "packvision",
      kind: "http",
      enabled: true,
      status: "needsAuth",
      tools: [],
      detail: "HTTP 401 WWW-Authenticate verbose detail",
    },
    {
      name: "browse",
      kind: "stdio",
      enabled: true,
      status: "connected",
      tools: ["mcp__browse__open"],
      detail: null,
    },
  ],
  enabledTools: [],
  hooksCount: 0,
  installHint: "",
  settings: {
    theme: {
      background: "#14171a",
      surface: "#1a1e22",
      surfaceHigh: "#22272c",
      text: "#e6e9ed",
      muted: "#98a1ab",
      faint: "#6b747e",
      accent: "#6aa9a0",
      interactive: "#7aa7d4",
      border: "#2a2f35",
      error: "#d97b83",
      warning: "#d9a05b",
      success: "#7fb88f",
      info: "#6c9fb5",
      diffAdded: "#6fae94",
      diffRemoved: "#c46a72",
      diffContext: "#7d8590",
      codeFunction: "#b08cc4",
    },
    rawTheme: {
      background: null,
      surface: null,
      surfaceHigh: null,
      text: null,
      muted: null,
      faint: null,
      accent: null,
      interactive: null,
      border: null,
      error: null,
      warning: null,
      success: null,
      info: null,
      diffAdded: null,
      diffRemoved: null,
      diffContext: null,
      codeFunction: null,
    },
    context: { effortLevels: [] },
    session: {},
    sandbox: {},
    permissionsSummary: [],
    configWritable: true,
  },
}

describe("WorkspaceInspector MCP CTA", () => {
  afterEach(() => {
    cleanup()
    vi.restoreAllMocks()
  })

  it("renders Authorize button for unauthorized MCP server in sidebar without verbose detail", async () => {
    const onAuthorizeMcp = vi.fn().mockResolvedValue(undefined)

    render(
      <WorkspaceInspector
        open
        changesOpen={false}
        diagnoseOpen={false}
        hostInfo={HOST_INFO}
        activeTab={null}
        sessionId={null}
        fileChanges={[]}
        onToggleSection={() => undefined}
        onRefreshChanges={() => undefined}
        onToggleStage={() => undefined}
        onOpenDiff={() => undefined}
        onOpenMcp={() => undefined}
        onAuthorizeMcp={onAuthorizeMcp}
        onOpenControlPanel={() => undefined}
        onCloseInspector={() => undefined}
      />,
    )

    expect(screen.getByText("packvision")).toBeTruthy()
    expect(screen.getByText("browse")).toBeTruthy()
    expect(
      screen.queryByText("HTTP 401 WWW-Authenticate verbose detail"),
    ).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Authorize" }))
    await waitFor(() => {
      expect(onAuthorizeMcp).toHaveBeenCalledWith("packvision")
    })
  })
})
