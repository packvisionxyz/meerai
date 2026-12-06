// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { StoredSessionDto } from "@/protocol/generated"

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
  onOpenStoredSession?: (id: string) => void | Promise<void>
  onRevealWorkspace?: () => void
}) {
  return render(
    <SessionsRail
      open
      activeSessionId={props.activeSessionId ?? null}
      history={props.history}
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

  it("reveals the row actions on hover without reserving layout space", () => {
    renderRail({ history: [stored("ses-a", "Alpha", 1000)] })

    const row = screen.getByText("Alpha").closest("div")
    expect(row?.className).toContain("relative")

    const actions = screen.getByLabelText("Fork Alpha").parentElement
    expect(actions?.className).toContain("absolute")
    expect(actions?.className).toContain("inset-y-0")
    expect(actions?.className).toContain("bg-inherit")
    expect(actions?.className).toContain("opacity-0")
    expect(actions?.className).toContain("group-hover:opacity-100")
  })

  it("lets clicks pass through the hidden action overlay to the row", () => {
    const onOpenStoredSession = vi.fn()
    renderRail({
      history: [stored("ses-a", "Alpha", 1000)],
      onOpenStoredSession,
    })

    const actions = screen.getByLabelText("Fork Alpha").parentElement
    expect(actions?.className).toContain("pointer-events-none")
    expect(actions?.className).not.toContain("pl-8")
    expect(actions?.className).not.toContain("pointer-events-auto")

    const fork = screen.getByLabelText("Fork Alpha")
    expect(fork.className).toContain("group-hover:pointer-events-auto")

    fireEvent.click(screen.getByText("Alpha"))
    expect(onOpenStoredSession).toHaveBeenCalledWith("ses-a")
  })

  it("reveals the workspace folder from the footer", () => {
    const onRevealWorkspace = vi.fn()
    renderRail({ history: [], onRevealWorkspace })

    expect(screen.getByText("/repo/demo")).toBeTruthy()
    fireEvent.click(screen.getByTitle(/Reveal \/repo\/demo/))
    expect(onRevealWorkspace).toHaveBeenCalled()
  })
})
