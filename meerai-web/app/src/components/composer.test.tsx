// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { CommandItem } from "@/wasm/types.ts"

import { setWebCoreForTest } from "@/wasm/index.ts"

import { Composer } from "./composer.tsx"

const COMMANDS: CommandItem[] = [
  {
    name: "/auth",
    args: "",
    label: "/auth",
    insert: "/auth",
    description: "Manage provider credentials",
    takesArg: false,
    aliasOf: null,
  },
  {
    name: "/context",
    args: "",
    label: "/context",
    insert: "/context",
    description: "Show the context breakdown",
    takesArg: false,
    aliasOf: null,
  },
]

function mountComposer(
  overrides: Partial<Parameters<typeof Composer>[0]> = {},
) {
  const onSubmit = vi.fn()
  const onDraftChange = vi.fn()
  render(
    <Composer
      draft="/"
      onDraftChange={onDraftChange}
      onSubmit={onSubmit}
      isBusy={false}
      canSubmit
      placeholder="Prompt"
      enableCommands
      {...overrides}
    />,
  )
  return { onSubmit, onDraftChange }
}

describe("Composer", () => {
  beforeEach(() => {
    setWebCoreForTest({
      isWasm: false,
      renderMarkdownTree: () => ({ blocks: [] }),
      highlight: () => [],
      listCommands: () => COMMANDS,
      parseSlashCommand: () => null,
      completeCommand: (prefix) =>
        COMMANDS.filter((c) => c.name.startsWith(prefix)),
    })
  })

  afterEach(() => {
    cleanup()
    setWebCoreForTest(null)
  })

  it("renders each slash command once without a duplicate slash glyph", () => {
    mountComposer()
    const options = screen.getAllByRole("option")
    expect(options.map((o) => o.textContent)).toEqual([
      "/authManage provider credentials",
      "/contextShow the context breakdown",
    ])
    expect(screen.queryByText("/ /auth")).toBeNull()
  })

  it("labels the popup by kind and inserts the command on Tab", () => {
    const { onDraftChange } = mountComposer()
    expect(screen.getByText("Commands")).toBeTruthy()
    fireEvent.keyDown(screen.getByLabelText("Prompt composer"), { key: "Tab" })
    expect(onDraftChange).toHaveBeenCalledWith("/auth")
  })

  it("dismisses the popup on Escape until the draft changes", () => {
    mountComposer()
    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.keyDown(textarea, { key: "Escape" })
    expect(screen.queryByRole("listbox")).toBeNull()
  })

  it("submits the draft on Enter when no suggestion is open", () => {
    const { onSubmit } = mountComposer({
      draft: "hello",
      enableCommands: false,
    })
    fireEvent.keyDown(screen.getByLabelText("Prompt composer"), {
      key: "Enter",
    })
    expect(onSubmit).toHaveBeenCalledWith("hello")
  })

  it("renders workspace file attachments and removes them cleanly", () => {
    const { onDraftChange } = mountComposer({
      draft: "check @meerai-web/app/src/app/status-bar.tsx",
      enableCommands: false,
      mentions: {
        agents: [],
        skills: [],
        files: ["meerai-web/app/src/app/status-bar.tsx"],
      },
    })
    expect(screen.getByText("status-bar.tsx")).toBeTruthy()
    expect(screen.getByText("meerai-web/app/src/app")).toBeTruthy()
    fireEvent.click(
      screen.getByRole("button", {
        name: "Remove @meerai-web/app/src/app/status-bar.tsx",
      }),
    )
    expect(onDraftChange).toHaveBeenCalledWith("check ")
  })

  it("opens the attach picker to add and remove files and directories", () => {
    const onAddAttachment = vi.fn()
    const onRemoveAttachment = vi.fn()
    mountComposer({
      draft: "review",
      enableCommands: false,
      attachments: [{ path: "src/components", kind: "dir" }],
      onAddAttachment,
      onRemoveAttachment,
      mentions: {
        agents: [],
        skills: [],
        files: ["README.md"],
        dirs: ["src/components"],
      },
    })

    expect(screen.getByText("components/")).toBeTruthy()
    fireEvent.click(
      screen.getByRole("button", { name: "Remove src/components" }),
    )
    expect(onRemoveAttachment).toHaveBeenCalledWith({
      path: "src/components",
      kind: "dir",
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Attach files or directories" }),
    )
    expect(screen.getByText("Attach files & directories")).toBeTruthy()
    fireEvent.click(screen.getByText("README.md"))
    expect(onAddAttachment).toHaveBeenCalledWith({
      path: "README.md",
      kind: "file",
    })
  })

  it("renders circular submit states for idle, queueing, and submitting", () => {
    const { rerender } = render(
      <Composer
        draft="hello"
        onDraftChange={vi.fn()}
        onSubmit={vi.fn()}
        isBusy={false}
        canSubmit
        placeholder="Prompt"
      />,
    )
    const idleBtn = screen.getByRole("button", { name: "Send prompt" })
    expect(idleBtn.getAttribute("data-state")).toBe("idle")
    expect(idleBtn.className).toContain("size-7")
    expect(idleBtn.className).toContain("aspect-square")
    expect(idleBtn.className).toContain("rounded-full")

    rerender(
      <Composer
        draft="follow-up"
        onDraftChange={vi.fn()}
        onSubmit={vi.fn()}
        isBusy
        canSubmit
        placeholder="Prompt"
      />,
    )
    const queueBtn = screen.getByRole("button", { name: "Queue prompt" })
    expect(queueBtn.getAttribute("data-state")).toBe("queue")

    rerender(
      <Composer
        draft="follow-up"
        onDraftChange={vi.fn()}
        onSubmit={vi.fn()}
        isBusy={false}
        isSubmitting
        canSubmit={false}
        placeholder="Prompt"
      />,
    )
    const sendingBtn = screen.getByRole("button", { name: "Sending prompt" })
    expect(sendingBtn.getAttribute("data-state")).toBe("submitting")
    expect((sendingBtn as HTMLButtonElement).disabled).toBe(true)
  })

  it("keeps the attach dialog footer on one row with count on left and Done on right", () => {
    mountComposer({
      draft: "",
      enableCommands: false,
      attachments: [{ path: "README.md", kind: "file" }],
      onAddAttachment: vi.fn(),
      onRemoveAttachment: vi.fn(),
      mentions: {
        agents: [],
        skills: [],
        files: ["README.md"],
        dirs: ["src"],
      },
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Attach files or directories" }),
    )
    const count = screen.getByText("1 attached")
    const done = screen.getByRole("button", { name: "Done" })
    const footer = count.parentElement!
    expect(footer).toBe(done.parentElement)
    expect(footer.className).toContain("flex-row")
    expect(footer.className).toContain("justify-between")
    expect(footer.className).toContain("sm:justify-between")
  })

  it("attaches dropped files and directories onto the composer", async () => {
    const onAddAttachment = vi.fn()
    mountComposer({
      draft: "",
      enableCommands: false,
      attachments: [],
      onAddAttachment,
      onRemoveAttachment: vi.fn(),
      mentions: {
        agents: [],
        skills: [],
        files: ["src/main.rs"],
        dirs: ["src/components"],
      },
    })

    const textarea = screen.getByLabelText("Prompt composer")
    const dropTarget = textarea.closest("form")!.parentElement!

    const dirEntry = {
      isDirectory: true,
      isFile: false,
      name: "components",
      fullPath: "/components",
      createReader: () => ({
        readEntries: (cb: (entries: unknown[]) => void) => cb([]),
      }),
    }
    const fileEntry = {
      isDirectory: false,
      isFile: true,
      name: "main.rs",
      fullPath: "/main.rs",
    }

    const dataTransfer = {
      types: ["Files"],
      items: [
        {
          kind: "file",
          webkitGetAsEntry: () => dirEntry,
          getAsFile: () => null,
        },
        {
          kind: "file",
          webkitGetAsEntry: () => fileEntry,
          getAsFile: () => new File(["fn main() {}"], "main.rs"),
        },
      ],
      files: [],
      getData: () => "",
      dropEffect: "none",
    }

    fireEvent.dragEnter(dropTarget, { dataTransfer })
    expect(screen.getByTestId("composer-drop-indicator")).toBeTruthy()

    fireEvent.drop(dropTarget, { dataTransfer })
    expect(screen.queryByTestId("composer-drop-indicator")).toBeNull()

    await waitFor(() => {
      expect(onAddAttachment).toHaveBeenCalledWith({
        path: "src/components",
        kind: "dir",
      })
      expect(onAddAttachment).toHaveBeenCalledWith({
        path: "src/main.rs",
        kind: "file",
      })
    })
  })
})
