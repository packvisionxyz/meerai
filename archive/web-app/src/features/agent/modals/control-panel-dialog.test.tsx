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
  ContextBreakdownDto,
  MemoryDto,
  PackDto,
} from "@/protocol/generated"

import { ControlPanelDialog } from "./control-panel-dialog.tsx"
import { VaultResetDialog } from "./session-ops-dialogs.tsx"

describe("control panel dialog host commands", () => {
  let memories: MemoryDto[]
  let packs: PackDto[]
  let fetchSpy: ReturnType<typeof vi.fn>

  beforeEach(() => {
    memories = [
      {
        id: "mem-1",
        projectRoot: "/repo/demo",
        kind: "fact",
        title: "Use bun",
        body: "Prefer pnpm here",
        sourceSessionId: null,
        pinned: false,
        createdAtMs: 1,
        updatedAtMs: 1,
      },
    ]
    packs = [
      {
        id: "pack-1",
        sourceKind: "git",
        sourceUri: "https://example.com/pack.git",
        pinnedRev: "abc123",
        trusted: false,
        enabled: true,
      },
    ]
    fetchSpy = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url.startsWith("/api/memories")) {
        return new Response(JSON.stringify({ memories }), { status: 200 })
      }
      if (url === "/api/packs") {
        return new Response(JSON.stringify({ packs }), { status: 200 })
      }
      if (url === "/api/definitions/diagnostics") {
        return new Response(
          JSON.stringify({ agents: [], skills: [], warnings: [] }),
          { status: 200 },
        )
      }
      if (url === "/api/actions") {
        const body = JSON.parse(String(init?.body ?? "{}")) as {
          command: string
        }
        if (body.command === "/forget mem-1") {
          memories = memories.filter((m) => m.id !== "mem-1")
          return new Response(
            JSON.stringify({ text: "Removed memory mem-1", mcpServers: null }),
            { status: 200 },
          )
        }
        if (body.command.startsWith("/remember ")) {
          const note = body.command.slice("/remember ".length)
          const [title = "memory"] = note.split("\n")
          memories = [
            ...memories,
            {
              id: "mem-2",
              projectRoot: "/repo/demo",
              kind: "fact",
              title,
              body: note,
              sourceSessionId: null,
              pinned: false,
              createdAtMs: 2,
              updatedAtMs: 2,
            },
          ]
          return new Response(
            JSON.stringify({
              text: `Saved memory mem-2 (${title})`,
              mcpServers: null,
            }),
            { status: 200 },
          )
        }
        if (body.command === "/compact-memory" || body.command === "/compact-memory all") {
          memories = [memories[0]].filter(Boolean)
          return new Response(
            JSON.stringify({
              text: "Compacted memories (dedup): 2 -> 1 (2 removed, 1 merged)",
              mcpServers: null,
            }),
            { status: 200 },
          )
        }
        return new Response(
          JSON.stringify({
            text: `Executed: ${body.command}`,
            mcpServers: null,
          }),
          { status: 200 },
        )
      }
      if (url.includes("/context")) {
        return new Response(JSON.stringify(null), { status: 200 })
      }
      return new Response(JSON.stringify({}), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  function postedCommands(): string[] {
    return fetchSpy.mock.calls
      .filter(([url]) => url === "/api/actions")
      .map(([, init]) => {
        const parsed = JSON.parse(String((init as RequestInit).body)) as {
          command: string
        }
        return parsed.command
      })
  }

  it("deletes and adds memories using /forget and /remember", async () => {
    render(
      <ControlPanelDialog
        open
        sessionId="sess-1"
        initialTab="memory"
        context={null}
        loopState={null}
        onClose={vi.fn()}
      />,
    )

    expect(await screen.findByText("Use bun")).toBeTruthy()
    fireEvent.click(
      screen.getByRole("button", { name: "Delete memory Use bun" }),
    )

    await waitFor(() => {
      expect(postedCommands()).toContain("/forget mem-1")
    })
    await waitFor(() => {
      expect(screen.queryByText("Use bun")).toBeNull()
    })
    expect(screen.getByText("Removed memory mem-1")).toBeTruthy()

    fireEvent.change(screen.getByLabelText("Memory title"), {
      target: { value: "Repo rule" },
    })
    fireEvent.change(screen.getByLabelText("Memory note"), {
      target: { value: "Run tests before pushing" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Add" }))

    await waitFor(() => {
      expect(postedCommands()).toContain(
        "/remember Repo rule\nRun tests before pushing",
      )
    })
    expect(await screen.findByText("Repo rule")).toBeTruthy()
  })

  it("confirms and compacts project memories via /compact-memory", async () => {
    render(
      <ControlPanelDialog
        open
        sessionId="sess-1"
        initialTab="memory"
        context={null}
        loopState={null}
        onClose={vi.fn()}
      />,
    )

    expect(await screen.findByText("Use bun")).toBeTruthy()
    fireEvent.change(screen.getByLabelText("Memory title"), {
      target: { value: "Repo rule" },
    })
    fireEvent.change(screen.getByLabelText("Memory note"), {
      target: { value: "Run tests before pushing" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Add" }))
    expect(await screen.findByText("Repo rule")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Compact" }))
    expect(
      await screen.findByText("Compact project memories?"),
    ).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Compact" }))

    await waitFor(() => {
      expect(postedCommands()).toContain("/compact-memory")
    })
    expect(
      await screen.findByText(
        "Compacted memories (dedup): 2 -> 1 (2 removed, 1 merged)",
      ),
    ).toBeTruthy()
  })

  it("uses /pin-turn and /summarize --from on context turns", async () => {
    const context: ContextBreakdownDto = {
      contextWindowTokens: 100000,
      highWatermarkTokens: 80000,
      estimatedTotalTokens: 1000,
      systemPromptTokens: 500,
      toolSchemasTokens: 200,
      memoryTokens: 100,
      userMessagesTokens: 100,
      assistantTokens: 100,
      toolResultsTokens: 0,
      reasoningTokens: 0,
      compactionSummaryTokens: 0,
      spilledBlobCount: 0,
      clearedToolResultsCount: 0,
      pinnedTurnIds: ["turn-2"],
      turnIds: ["turn-1", "turn-2"],
      turnsInVerbatimWindow: 2,
      verbatimWindowTurns: 4,
      reasoningPruning: true,
      clearOldToolResults: true,
      spilledBlobs: [],
      lastPromptCachedTokens: null,
    }

    render(
      <ControlPanelDialog
        open
        sessionId="sess-1"
        initialTab="context"
        context={context}
        loopState={null}
        onClose={vi.fn()}
      />,
    )

    fireEvent.click(screen.getAllByRole("button", { name: "Pin" })[0])
    fireEvent.click(screen.getByRole("button", { name: "Unpin" }))
    fireEvent.click(
      screen.getAllByRole("button", { name: "Summarize from here" })[0],
    )

    await waitFor(() => {
      expect(postedCommands()).toEqual([
        "/pin-turn turn-1",
        "/pin-turn turn-2 off",
        "/summarize --from turn-1",
      ])
    })
  })

  it("uses /pack subcommands", async () => {
    render(
      <ControlPanelDialog
        open
        sessionId="sess-1"
        initialTab="packs"
        context={null}
        loopState={null}
        onClose={vi.fn()}
      />,
    )

    expect(await screen.findByText("pack-1")).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Trust" }))
    fireEvent.click(screen.getByRole("button", { name: "Disable" }))
    fireEvent.click(screen.getByRole("button", { name: "Remove pack pack-1" }))

    fireEvent.change(screen.getByLabelText("Pack git URL or path"), {
      target: { value: "./packs/demo" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Install pack" }))

    await waitFor(() => {
      expect(postedCommands()).toEqual([
        "/pack trust pack-1",
        "/pack disable pack-1",
        "/pack remove pack-1",
        "/pack install ./packs/demo",
      ])
    })
  })

  it("formats /subagent with positional agent and space-separated flags", async () => {
    render(
      <ControlPanelDialog
        open
        sessionId="sess-1"
        initialTab="subagent"
        context={null}
        loopState={null}
        onClose={vi.fn()}
      />,
    )

    fireEvent.change(screen.getByLabelText("Subagent name"), {
      target: { value: "worker" },
    })
    fireEvent.change(screen.getByLabelText("Agent definition"), {
      target: { value: "build" },
    })
    fireEvent.change(screen.getByLabelText("Model override"), {
      target: { value: "openai/o3" },
    })
    fireEvent.change(screen.getByLabelText("Subagent task prompt"), {
      target: { value: "fix the build" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Spawn subagent" }))

    await waitFor(() => {
      expect(postedCommands()).toContain(
        "/subagent build --name worker --model openai/o3 fix the build",
      )
    })
  })

  it("sends /vault-reset reset when confirming vault reset", async () => {
    render(<VaultResetDialog open onClose={vi.fn()} />)

    fireEvent.change(screen.getByLabelText("Type RESET to confirm"), {
      target: { value: "RESET" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Reset vault" }))

    await waitFor(() => {
      expect(postedCommands()).toContain("/vault-reset reset")
    })
  })
})
