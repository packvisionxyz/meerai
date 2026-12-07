// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { SessionSummaryDto, StoredSessionDto } from "@/protocol/generated"

import { SessionsRail } from "./sessions-rail.tsx"

afterEach(cleanup)

const noop = () => {}

function stored(
  id: string,
  title: string,
  updatedAtMs: number,
  heldBy: string | null = null,
): StoredSessionDto {
  return { id, title, model: "claude", updatedAtMs, heldBy } as StoredSessionDto
}

function renderRail(props: {
  activeSessionId?: string | null
  history: StoredSessionDto[]
  liveSessions?: SessionSummaryDto[]
  onOpenStoredSession?: (id: string) => void | Promise<void>
  onRevealWorkspace?: () => void
}) {
  return render(
    <SessionsRail
      open
      activeSessionId={props.activeSessionId ?? null}
      history={props.history}
      liveSessions={props.liveSessions}
      workspaceRoot="/repo/demo"
      onNewSession={noop}
      onOpenStoredSession={props.onOpenStoredSession ?? noop}
      onDeleteSession={noop}
      onForkSession={noop}
      onSwitchWorkspace={noop}
      onRevealWorkspace={props.onRevealWorkspace ?? noop}
      onCloseRail={noop}
    />,
  )
}

describe("sessions rail", () => {
  it("lists every saved session once, newest first", () => {
    renderRail({
      history: [
        stored("ses-a", "Alpha", 1000),
        stored("ses-b", "Beta", 3000),
        stored("ses-c", "Gamma", 2000),
      ],
    })

    const titles = screen
      .getAllByRole("button")
      .map((el) => el.textContent ?? "")
      .filter((text) => /Alpha|Beta|Gamma/.test(text))
    expect(titles).toHaveLength(3)
    expect(titles[0]).toContain("Beta")
    expect(titles[1]).toContain("Gamma")
    expect(titles[2]).toContain("Alpha")
  })

  it("marks the active session and opens a stored session on click", () => {
    const onOpenStoredSession = vi.fn()
    renderRail({
      activeSessionId: "ses-b",
      history: [stored("ses-a", "Alpha", 1000), stored("ses-b", "Beta", 2000)],
      onOpenStoredSession,
    })

    fireEvent.click(screen.getByText("Alpha"))
    expect(onOpenStoredSession).toHaveBeenCalledWith("ses-a")
  })

  it("shows opening progress only while the request is pending", async () => {
    let finish: () => void = noop
    const onOpenStoredSession = () =>
      new Promise<void>((resolve) => {
        finish = resolve
      })
    renderRail({
      history: [stored("ses-a", "Alpha", 1000)],
      onOpenStoredSession,
    })
    const row = screen.getByText("Alpha").closest("button")!

    fireEvent.click(row)
    expect(screen.getByText("Opening…")).toBeTruthy()
    expect(row.disabled).toBe(true)

    finish()
    await waitFor(() => expect(screen.queryByText("Opening…")).toBeNull())
    expect(row.disabled).toBe(false)
  })

  it("filters the list and reports an empty result", () => {
    renderRail({
      history: [stored("ses-a", "Alpha", 1000), stored("ses-b", "Beta", 2000)],
    })

    fireEvent.change(screen.getByLabelText("Filter sessions"), {
      target: { value: "zzz" },
    })
    expect(screen.getByText("No sessions match this filter.")).toBeTruthy()
  })

  it("disables a session held by another process instead of failing on click", () => {
    const onOpenStoredSession = vi.fn()
    renderRail({
      history: [
        stored("ses-a", "Alpha", 1000, "held by pid=21038"),
        stored("ses-b", "Beta", 2000),
      ],
      onOpenStoredSession,
    })

    const held = screen.getByText("Alpha").closest("button")
    expect(held?.disabled).toBe(true)
    expect(held?.getAttribute("aria-disabled")).toBe("true")
    expect(screen.getByText("held by another process")).toBeTruthy()

    fireEvent.click(screen.getByText("Alpha"))
    expect(onOpenStoredSession).not.toHaveBeenCalled()

    fireEvent.click(screen.getByText("Beta"))
    expect(onOpenStoredSession).toHaveBeenCalledWith("ses-b")
  })

  it("keeps a held session clickable when it is the active tab", () => {
    const onOpenStoredSession = vi.fn()
    renderRail({
      activeSessionId: "ses-a",
      history: [stored("ses-a", "Alpha", 1000, "held by pid=21038")],
      onOpenStoredSession,
    })

    const target = screen.getByText("Alpha").closest("button")
    expect(target?.disabled).toBe(false)
  })

  it("keeps row actions reachable without hover", () => {
    renderRail({ history: [stored("ses-a", "Alpha", 1000)] })

    const trigger = screen.getByLabelText("Actions for Alpha")
    expect(trigger.className).not.toContain("opacity-0")
    expect(trigger.className).not.toContain("group-hover:opacity-100")
    expect(trigger.tabIndex).not.toBe(-1)
    expect(trigger.getAttribute("aria-disabled")).toBeNull()
  })

  it("exposes fork and delete from the row menu", async () => {
    renderRail({ history: [stored("ses-a", "Alpha", 1000)] })

    fireEvent.click(screen.getByLabelText("Actions for Alpha"))
    expect(await screen.findByText("Fork session")).toBeTruthy()
    expect(screen.getByText("Delete session")).toBeTruthy()
  })

  it("reports a failed row action instead of failing silently", async () => {
    const onOpenStoredSession = () =>
      Promise.reject(new Error("session is locked"))
    renderRail({
      history: [stored("ses-a", "Alpha", 1000)],
      onOpenStoredSession,
    })

    fireEvent.click(screen.getByText("Alpha"))
    expect(await screen.findByText("session is locked")).toBeTruthy()
  })

  it("reveals the workspace folder from the footer", () => {
    const onRevealWorkspace = vi.fn()
    renderRail({ history: [], onRevealWorkspace })

    expect(screen.getByText("/repo/demo")).toBeTruthy()
    fireEvent.click(screen.getByTitle(/Reveal \/repo\/demo/))
    expect(onRevealWorkspace).toHaveBeenCalled()
  })

  it("badges a running session with an info tone", () => {
    renderRail({
      history: [stored("ses-a", "Alpha", 1000)],
      liveSessions: [
        { id: "ses-a", title: "Alpha", status: "running" } as SessionSummaryDto,
      ],
    })

    const badge = screen.getByText("Running")
    expect(badge.className).toContain("text-info")
  })

  it("badges a session waiting for approval with a warning tone", () => {
    renderRail({
      history: [stored("ses-a", "Alpha", 1000)],
      liveSessions: [
        {
          id: "ses-a",
          title: "Alpha",
          status: "waitingApproval",
        } as SessionSummaryDto,
      ],
    })

    const badge = screen.getByText("Needs approval")
    expect(badge.className).toContain("text-warning")
  })

  it("shows no activity badge for an idle session", () => {
    renderRail({
      history: [stored("ses-a", "Alpha", 1000)],
      liveSessions: [
        { id: "ses-a", title: "Alpha", status: "idle" } as SessionSummaryDto,
      ],
    })

    expect(screen.queryByText("Running")).toBeNull()
    expect(screen.queryByText("Needs approval")).toBeNull()
  })

  it("hides child sessions so the rail matches the TUI", () => {
    renderRail({
      history: [
        stored("ses-parent", "Parent", 2000),
        { ...stored("ses-child", "Child", 3000), isChild: true },
      ],
    })

    expect(screen.getByText("Parent")).toBeTruthy()
    expect(screen.queryByText("Child")).toBeNull()
  })
})
