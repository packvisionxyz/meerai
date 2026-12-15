// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { HubMemoryDto } from "@/protocol/generated"

import { WorkspaceBrainSection } from "./workspace-brain-section.tsx"

const WS = "/repo/hub-demo"

function memory(overrides: Partial<HubMemoryDto> = {}): HubMemoryDto {
  return {
    id: "mem-1",
    project_root: WS,
    kind: "notice",
    title: "Port 8080 reserved",
    body: "Do not reuse port 8080 during integration runs.",
    source_session_id: null,
    pinned: false,
    created_at_ms: 100,
    updated_at_ms: 200,
    ...overrides,
  }
}

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

describe("WorkspaceBrainSection", () => {
  it("loads memories, filters by kind, saves a notice, pins, and deletes", async () => {
    const initial = [
      memory(),
      memory({
        id: "mem-2",
        kind: "decision",
        title: "Use WAL mode",
        body: "Keep SQLite in WAL mode.",
        pinned: true,
        updated_at_ms: 150,
      }),
    ]
    const savedMemory = memory({
      id: "mem-3",
      kind: "notice",
      title: "Auth sandbox caveat",
      body: "OAuth loopback tests require outbound network.",
      pinned: true,
      updated_at_ms: 300,
    })

    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : String(input)
      if (url.includes("/api/hub/workspaces/memories/mem-1/pin")) {
        return new Response(
          JSON.stringify({ ...initial[0], pinned: true, updated_at_ms: 400 }),
          { status: 200 },
        )
      }
      if (url.includes("/api/hub/workspaces/memories/mem-1") && init?.method === "DELETE") {
        return new Response(JSON.stringify({ deleted: true }), { status: 200 })
      }
      if (url.endsWith("/api/hub/workspaces/memories") && init?.method === "POST") {
        return new Response(JSON.stringify(savedMemory), { status: 200 })
      }
      return new Response(JSON.stringify({ memories: initial }), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchMock)

    const onError = vi.fn()
    render(<WorkspaceBrainSection workspace={WS} onError={onError} />)

    expect(await screen.findByText("Port 8080 reserved")).toBeTruthy()
    expect(screen.getByText("Use WAL mode")).toBeTruthy()

    fireEvent.click(screen.getByRole("radio", { name: "Notice" }))
    expect(screen.getByText("Port 8080 reserved")).toBeTruthy()
    expect(screen.queryByText("Use WAL mode")).toBeNull()

    fireEvent.click(screen.getByRole("radio", { name: "All" }))
    expect(await screen.findByText("Use WAL mode")).toBeTruthy()

    fireEvent.change(screen.getByLabelText("Title"), {
      target: { value: "Auth sandbox caveat" },
    })
    fireEvent.change(screen.getByLabelText("Memory details"), {
      target: { value: "OAuth loopback tests require outbound network." },
    })
    fireEvent.click(screen.getByRole("button", { name: "Save memory" }))

    expect(await screen.findByText("Auth sandbox caveat")).toBeTruthy()
    const saveCall = fetchMock.mock.calls.find(
      ([url, init]) =>
        String(url).endsWith("/api/hub/workspaces/memories") &&
        init?.method === "POST",
    )
    expect(JSON.parse(String(saveCall?.[1]?.body ?? "{}"))).toMatchObject({
      workspace: WS,
      kind: "notice",
      title: "Auth sandbox caveat",
      body: "OAuth loopback tests require outbound network.",
    })

    const pinButtons = screen.getAllByRole("button", { name: "Pin" })
    fireEvent.click(pinButtons[0])
    await waitFor(() => {
      const pinCall = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/workspaces/memories/mem-1/pin"),
      )
      expect(pinCall).toBeTruthy()
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Delete memory Port 8080 reserved" }),
    )
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }))
    await waitFor(() => {
      expect(screen.queryByText("Port 8080 reserved")).toBeNull()
    })
    expect(onError).not.toHaveBeenCalled()
  })

  it("confirms and compacts workspace Brain memories", async () => {
    const compacted: HubMemoryDto[] = [
      {
        id: "mem-1",
        project_root: "/repo/demo",
        kind: "decision",
        title: "Merged DB & port rules",
        body: "Use WAL mode and reserve port 8080",
        source_session_id: null,
        pinned: false,
        created_at_ms: 1000,
        updated_at_ms: 3000,
      },
    ]
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/hub/workspaces/memories/compact")) {
        expect(init?.method).toBe("POST")
        expect(JSON.parse(String(init?.body ?? "{}"))).toEqual({
          workspace: "/repo/demo",
          include_pinned: false,
          focus: "Keep DB notes",
        })
        return new Response(
          JSON.stringify({
            before_count: 2,
            after_count: 1,
            removed_count: 2,
            merged_count: 1,
            used_model: true,
            memories: compacted,
          }),
          { status: 200 },
        )
      }
      if (url.includes("/api/hub/workspaces/memories")) {
        return new Response(
          JSON.stringify({
            memories: [
              {
                id: "mem-a",
                project_root: "/repo/demo",
                kind: "notice",
                title: "Port 8080 reserved",
                body: "Reserve port 8080",
                source_session_id: null,
                pinned: false,
                created_at_ms: 1000,
                updated_at_ms: 1000,
              },
              {
                id: "mem-b",
                project_root: "/repo/demo",
                kind: "decision",
                title: "Use WAL mode",
                body: "Enable SQLite WAL",
                source_session_id: null,
                pinned: false,
                created_at_ms: 2000,
                updated_at_ms: 2000,
              },
            ],
          }),
          { status: 200 },
        )
      }
      return new Response("not found", { status: 404 })
    })
    vi.stubGlobal("fetch", fetchMock)
    const onError = vi.fn()

    render(<WorkspaceBrainSection workspace="/repo/demo" onError={onError} />)
    expect(await screen.findByText("Port 8080 reserved")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Compact Brain" }))
    expect(await screen.findByText("Compact Brain memories?")).toBeTruthy()
    fireEvent.change(screen.getByLabelText("Focus (optional)"), {
      target: { value: "Keep DB notes" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Compact" }))

    expect(await screen.findByText("Merged DB & port rules")).toBeTruthy()
    expect(
      screen.getByText(/Compacted Brain \(model\): 2 → 1 memories/),
    ).toBeTruthy()
    expect(onError).not.toHaveBeenCalled()
  })
})
