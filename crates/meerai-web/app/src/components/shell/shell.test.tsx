// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it } from "vitest"

import { Composer } from "@/components/composer.tsx"
import { SessionsRail } from "@/features/agent/sessions-rail.tsx"
import { HubWorkspaceRail } from "@/features/hub/hub-workspace-rail.tsx"

import {
  RailBody,
  RailFooter,
  RailHeader,
  RailRow,
  RailSectionLabel,
} from "./rail.tsx"
import { PageHeader, WorkbenchHeader } from "./workbench-header.tsx"

afterEach(cleanup)

const noop = () => {}

function renderAgentRail() {
  return render(
    <SessionsRail
      open
      activeSessionId={null}
      history={[]}
      workspaceRoot="/repo"
      onNewSession={noop}
      onOpenStoredSession={noop}
      onDeleteSession={noop}
      onForkSession={noop}
      onSwitchWorkspace={noop}
      onRevealWorkspace={noop}
      onCloseRail={noop}
    />,
  )
}

function renderHubRail() {
  return render(
    <HubWorkspaceRail
      open
      workspaces={[]}
      selectedWorkspace={null}
      agents={[]}
      runs={[]}
      activitiesByAgent={{}}
      inbox={[]}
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
}

describe("shared shell primitives", () => {
  it("renders a rail header with a label, count, and actions", () => {
    render(
      <RailHeader
        label="History"
        count={3}
        actions={<button type="button">New</button>}
      />,
    )

    expect(screen.getByText("History")).toBeTruthy()
    expect(screen.getByText("3")).toBeTruthy()
    expect(screen.getByRole("button", { name: "New" })).toBeTruthy()
  })

  it("marks the active rail row and keeps the row body clickable", () => {
    render(
      <RailRow active>
        <button type="button">Alpha</button>
      </RailRow>,
    )

    const row = screen.getByText("Alpha").parentElement!
    expect(row.className).toContain("bg-surface-active")
    expect(row.querySelector("[aria-hidden=true]")).toBeTruthy()
  })

  it("renders rail body, section label, and footer as one column", () => {
    render(
      <div>
        <RailSectionLabel label="Team" count={2} />
        <RailBody>
          <span>row</span>
        </RailBody>
        <RailFooter>
          <span>footer</span>
        </RailFooter>
      </div>,
    )

    expect(screen.getByText("Team")).toBeTruthy()
    expect(screen.getByText("2")).toBeTruthy()
    expect(screen.getByText("row")).toBeTruthy()
    expect(screen.getByText("footer")).toBeTruthy()
  })

  it("renders the workbench header with a title, badges, and meta", () => {
    render(
      <WorkbenchHeader
        title="Main session"
        badges={<span>ACP</span>}
        meta={<span>meerai</span>}
        actions={<button type="button">Action</button>}
      />,
    )

    expect(screen.getByRole("heading", { name: "Main session" })).toBeTruthy()
    expect(screen.getByText("ACP")).toBeTruthy()
    expect(screen.getByText("meerai")).toBeTruthy()
    expect(screen.getByRole("button", { name: "Action" })).toBeTruthy()
  })

  it("shows a busy indicator only while a turn runs", () => {
    const { container, rerender } = render(
      <WorkbenchHeader title="Main session" busy />,
    )
    expect(container.querySelector(".sheen")).toBeTruthy()

    rerender(<WorkbenchHeader title="Main session" busy={false} />)
    expect(container.querySelector(".sheen")).toBeNull()
  })

  it("renders a page header with an icon and actions", () => {
    render(
      <PageHeader
        title="Workspace Team"
        description="One orchestrator coordinates workers."
        icon={<span data-testid="page-icon" />}
        actions={<button type="button">New worker</button>}
      />,
    )

    expect(screen.getByRole("heading", { name: "Workspace Team" })).toBeTruthy()
    expect(screen.getByTestId("page-icon")).toBeTruthy()
    expect(screen.getByRole("button", { name: "New worker" })).toBeTruthy()
  })
})

describe("rail parity between Agent and Hub", () => {
  it("gives both rails the same header band and surface", () => {
    renderAgentRail()
    const agentHeader = screen
      .getByText("History")
      .closest<HTMLElement>("div.h-11")
    expect(agentHeader).toBeTruthy()

    cleanup()
    renderHubRail()
    const hubHeader = screen
      .getByText("Workspaces")
      .closest<HTMLElement>("div.h-11")
    expect(hubHeader).toBeTruthy()
  })

  it("uses the same sidebar surface and border for both rails", () => {
    renderAgentRail()
    const agentAside = screen.getByLabelText("Sessions sidebar")
    expect(agentAside.className).toContain("bg-sidebar")
    expect(agentAside.className).toContain("border-sidebar-border")

    cleanup()
    renderHubRail()
    const hubAside = screen.getByLabelText("Hub workspaces sidebar")
    expect(hubAside.className).toContain("bg-sidebar")
    expect(hubAside.className).toContain("border-sidebar-border")
  })

  it("keeps the shared rail width variable on both rails", () => {
    renderAgentRail()
    expect(screen.getByLabelText("Sessions sidebar").className).toContain(
      "lg:w-[var(--rail-w)]",
    )

    cleanup()
    renderHubRail()
    expect(screen.getByLabelText("Hub workspaces sidebar").className).toContain(
      "lg:w-[var(--rail-w)]",
    )
  })
})

describe("chat column parity between Agent and Hub", () => {
  it("uses the shared thread column width and gutter in both modes", () => {
    const { container } = render(<WorkbenchHeader title="Main session" />)
    const headerRow = container.querySelector("header > div")
    expect(headerRow?.className).toContain("max-w-[var(--thread-max)]")
    expect(headerRow?.className).toContain("px-3")
    expect(headerRow?.className).toContain("sm:px-5")
  })

  it("keeps the composer on the same column width and gutter", () => {
    const { container } = render(
      <Composer
        draft=""
        onDraftChange={noop}
        onSubmit={noop}
        isBusy={false}
        canSubmit={false}
        placeholder="Prompt"
      />,
    )
    const column = container.firstElementChild as HTMLElement
    expect(column.className).toContain("max-w-[var(--thread-max)]")
    expect(column.className).toContain("px-3")
    expect(column.className).toContain("sm:px-5")
  })
})
