// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { SessionSummaryDto } from "@/protocol/generated"
import type { CommandItem } from "@/wasm/types.ts"

import { setWebCoreForTest } from "@/wasm/index.ts"

import { CommandPalette } from "./command-palette.tsx"

const COMMANDS: CommandItem[] = [
  {
    group: "View",
    name: "/diff",
    args: "",
    label: "/diff",
    insert: "/diff",
    description: "Inspect uncommitted changes",
    takesArg: false,
    aliasOf: null,
  },
  {
    group: "View",
    name: "/search",
    args: "<query>",
    label: "/search",
    insert: "/search",
    description: "Search files in workspace",
    takesArg: true,
    aliasOf: null,
  },
  {
    group: "App",
    name: "/help",
    args: "",
    label: "/help",
    insert: "/help",
    description: "Show commands and keybindings",
    takesArg: false,
    aliasOf: null,
  },
]

const SESSIONS: SessionSummaryDto[] = [
  {
    id: "sess-1",
    title: "Refactor composer",
    backend: { type: "native" },
    provider: "anthropic",
    model: "claude-sonnet-4",
    approvalMode: "ask",
    status: "idle",
    activeTurnId: null,
    activeTool: null,
    turnStartedAtMs: null,
    userShellRunning: false,
    effort: "medium",
    temperature: null,
    transient: false,
    shellRuns: [],
  },
]

describe("CommandPalette", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    )
    Element.prototype.scrollIntoView = vi.fn()
    setWebCoreForTest({
      isWasm: false,
      renderMarkdownTree: () => ({ blocks: [] }),
      highlight: () => [],
      listCommands: () => COMMANDS,
      parseSlashCommand: () => null,
      completeCommand: () => [],
    })
  })

  afterEach(() => {
    cleanup()
    setWebCoreForTest(null)
    vi.unstubAllGlobals()
  })

  it("renders sessions and commands inside cmdk root without crashing and triggers handlers", () => {
    const onClose = vi.fn()
    const onPrefillComposer = vi.fn()

    render(
      <CommandPalette
        open
        sessionId="sess-1"
        sessions={SESSIONS}
        onClose={onClose}
        onPrefillComposer={onPrefillComposer}
      />,
    )

    expect(
      screen.getByPlaceholderText("Type a command or session name…"),
    ).toBeTruthy()
    expect(screen.getByText("Refactor composer")).toBeTruthy()
    expect(screen.getByText("/search")).toBeTruthy()
    expect(screen.getByText("View")).toBeTruthy()
    expect(screen.getByText("App")).toBeTruthy()

    fireEvent.click(screen.getByText("/search"))
    expect(onClose).toHaveBeenCalledTimes(1)
    expect(onPrefillComposer).toHaveBeenCalledWith("/search ")
  })
})
