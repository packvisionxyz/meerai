// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { RemoveSessionDialog } from "./remove-session-dialog.tsx"

beforeEach(() => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(JSON.stringify({}), { status: 200 })),
  )
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

describe("RemoveSessionDialog", () => {
  it("summarizes and removes a session with optional focus", async () => {
    const onClose = vi.fn()
    const onRemoved = vi.fn()
    const onError = vi.fn()

    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        new Response(
          JSON.stringify({
            deleted: true,
            memory: {
              id: "mem-1",
              project_root: "/repo/hub-demo",
              kind: "notice",
              title: "Session summary",
              body: "Preserved notice",
              source_session_id: "ses-1",
              pinned: false,
              created_at_ms: 100,
              updated_at_ms: 100,
            },
            summary: "Preserved notice",
            used_model: true,
          }),
          { status: 200 },
        ),
      ),
    )

    render(
      <RemoveSessionDialog
        open
        sessionId="ses-1"
        sessionLabel="ses-1"
        onClose={onClose}
        onRemoved={onRemoved}
        onError={onError}
      />,
    )

    fireEvent.change(screen.getByLabelText("Summary focus (optional)"), {
      target: { value: "Keep notice" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Summarize & remove" }))

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const call = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/sessions/ses-1/summarize-delete"),
      )
      expect(call).toBeTruthy()
      const init = call?.[1] as RequestInit | undefined
      expect(init?.method).toBe("POST")
      expect(JSON.parse(String(init?.body ?? "{}"))).toEqual({
        focus: "Keep notice",
      })
      expect(onRemoved).toHaveBeenCalledWith({
        sessionId: "ses-1",
        summarized: true,
        summary: "Preserved notice",
        memoryId: "mem-1",
        usedFallback: false,
      })
      expect(onClose).toHaveBeenCalledTimes(1)
    })
    expect(onError).not.toHaveBeenCalled()
  })

  it("removes a session without summary via DELETE", async () => {
    const onClose = vi.fn()
    const onRemoved = vi.fn()
    const onError = vi.fn()

    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        new Response(JSON.stringify({ deleted: true }), { status: 200 }),
      ),
    )

    render(
      <RemoveSessionDialog
        open
        sessionId="ses-2"
        onClose={onClose}
        onRemoved={onRemoved}
        onError={onError}
      />,
    )

    fireEvent.click(
      screen.getByRole("button", { name: "Remove without summary" }),
    )

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const call = fetchMock.mock.calls.find(
        ([url, init]) =>
          String(url).includes("/api/hub/sessions/ses-2") &&
          (init as RequestInit | undefined)?.method === "DELETE",
      )
      expect(call).toBeTruthy()
      expect(onRemoved).toHaveBeenCalledWith({
        sessionId: "ses-2",
        summarized: false,
        summary: null,
        memoryId: null,
        usedFallback: false,
      })
      expect(onClose).toHaveBeenCalledTimes(1)
    })
  })

  it("shows an error banner on 409 conflict without closing", async () => {
    const onClose = vi.fn()
    const onRemoved = vi.fn()
    const onError = vi.fn()

    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        new Response(
          JSON.stringify({
            code: "conflict",
            message: "active run in progress",
          }),
          { status: 409 },
        ),
      ),
    )

    render(
      <RemoveSessionDialog
        open
        sessionId="ses-3"
        onClose={onClose}
        onRemoved={onRemoved}
        onError={onError}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Summarize & remove" }))

    await waitFor(() => {
      expect(onError).toHaveBeenCalled()
      expect(screen.getByText(/active run in progress/i)).toBeTruthy()
    })
    expect(onRemoved).not.toHaveBeenCalled()
    expect(onClose).not.toHaveBeenCalled()
  })
})
