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
    group: "Model",
    name: "/auth",
    args: "",
    label: "/auth",
    insert: "/auth",
    description: "Manage provider credentials",
    takesArg: false,
    aliasOf: null,
  },
  {
    group: "Context",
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
  const fetchSpy = vi.fn()

  beforeEach(() => {
    fetchSpy.mockReset()
    fetchSpy.mockImplementation(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url.includes("/api/fs/list")) {
        const path = new URL(url, "http://localhost").searchParams.get("path")
        if (path === "/repo/demo/src") {
          return Response.json({
            currentPath: "/repo/demo/src",
            parentPath: "/repo/demo",
            homePath: "/home/dev",
            shortcuts: [{ label: "Home", path: "/home/dev" }],
            entries: [
              { name: "main.rs", path: "/repo/demo/src/main.rs", kind: "file" },
            ],
          })
        }
        if (path === "/home/dev") {
          return Response.json({
            currentPath: "/home/dev",
            parentPath: "/home",
            homePath: "/home/dev",
            shortcuts: [{ label: "Home", path: "/home/dev" }],
            entries: [
              { name: "notes.txt", path: "/home/dev/notes.txt", kind: "file" },
            ],
          })
        }
        return Response.json({
          currentPath: "/repo/demo",
          parentPath: "/repo",
          homePath: "/home/dev",
          shortcuts: [{ label: "Home", path: "/home/dev" }],
          entries: [
            { name: "src", path: "/repo/demo/src", kind: "dir" },
            { name: "README.md", path: "/repo/demo/README.md", kind: "file" },
          ],
        })
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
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
    vi.unstubAllGlobals()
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

  it("points the textarea at the active option while suggestions are open", () => {
    mountComposer()
    const textarea = screen.getByLabelText("Prompt composer")
    const listbox = screen.getByRole("listbox")

    expect(textarea.getAttribute("aria-expanded")).toBe("true")
    expect(textarea.getAttribute("aria-controls")).toBe(listbox.id)
    expect(textarea.getAttribute("aria-autocomplete")).toBe("list")

    const first = document.getElementById(
      textarea.getAttribute("aria-activedescendant") ?? "",
    )
    expect(first?.getAttribute("role")).toBe("option")
    expect(first?.getAttribute("aria-selected")).toBe("true")
  })

  it("moves the active option with the arrow keys", () => {
    mountComposer()
    const textarea = screen.getByLabelText("Prompt composer")
    const before = textarea.getAttribute("aria-activedescendant")

    fireEvent.keyDown(textarea, { key: "ArrowDown" })
    const after = textarea.getAttribute("aria-activedescendant")

    expect(after).not.toBe(before)
    expect(document.getElementById(after ?? "")?.getAttribute("aria-selected")).toBe(
      "true",
    )
  })

  it("clears aria-expanded when the popup closes", () => {
    mountComposer()
    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.keyDown(textarea, { key: "Escape" })

    expect(textarea.getAttribute("aria-expanded")).toBe("false")
    expect(textarea.getAttribute("aria-activedescendant")).toBeNull()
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

  it("opens the attach picker to add and remove files and directories", async () => {
    const onAddAttachment = vi.fn()
    const onRemoveAttachment = vi.fn()
    mountComposer({
      draft: "review",
      enableCommands: false,
      attachments: [{ path: "/repo/demo/src/components", kind: "dir" }],
      onAddAttachment,
      onRemoveAttachment,
      workspaceRoot: "/repo/demo",
    })

    expect(screen.getByText("components/")).toBeTruthy()
    fireEvent.click(
      screen.getByRole("button", { name: "Remove /repo/demo/src/components" }),
    )
    expect(onRemoveAttachment).toHaveBeenCalledWith({
      path: "/repo/demo/src/components",
      kind: "dir",
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Attach files or directories" }),
    )
    expect(screen.getByText("Attach files & directories")).toBeTruthy()
    await waitFor(() => {
      expect(screen.getByText("README.md")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("README.md"))
    expect(onAddAttachment).toHaveBeenCalledWith({
      path: "/repo/demo/README.md",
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

  it("navigates into a directory and back to the workspace root in the attach picker", async () => {
    mountComposer({
      draft: "",
      enableCommands: false,
      attachments: [],
      onAddAttachment: vi.fn(),
      onRemoveAttachment: vi.fn(),
      workspaceRoot: "/repo/demo",
    })

    fireEvent.click(
      screen.getByRole("button", { name: "Attach files or directories" }),
    )
    await waitFor(() => {
      expect(screen.getByText("README.md")).toBeTruthy()
    })
    expect(
      (screen.getByLabelText("Directory path") as HTMLInputElement).value,
    ).toBe("/repo/demo")

    fireEvent.click(screen.getByRole("button", { name: "Open /repo/demo/src" }))
    await waitFor(() => {
      expect(screen.getByText("main.rs")).toBeTruthy()
    })
    expect(screen.queryByText("README.md")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Parent directory" }))
    await waitFor(() => {
      expect(screen.getByText("README.md")).toBeTruthy()
    })

    fireEvent.click(screen.getByRole("button", { name: "Home directory" }))
    await waitFor(() => {
      expect(
        (screen.getByLabelText("Directory path") as HTMLInputElement).value,
      ).toBe("/home/dev")
    })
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
      workspaceRoot: "/repo/demo",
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
        path: "/repo/demo/src/components",
        kind: "dir",
      })
      expect(onAddAttachment).toHaveBeenCalledWith({
        path: "/repo/demo/src/main.rs",
        kind: "file",
      })
    })
  })

  it("omits queued steer controls when onSteerQueued is omitted and keeps edit/remove", () => {
    const onEditQueued = vi.fn()
    const onRemoveQueued = vi.fn()
    mountComposer({
      draft: "",
      enableCommands: false,
      queue: [{ id: "q-1", label: "follow up" }],
      onEditQueued,
      onRemoveQueued,
    })

    expect(screen.getByText("follow up")).toBeTruthy()
    expect(screen.queryByLabelText("Steer queued prompt 1")).toBeNull()
    expect(screen.queryByTitle("Click to steer this prompt now")).toBeNull()

    fireEvent.click(screen.getByLabelText("Edit queued prompt 1"))
    expect(onEditQueued).toHaveBeenCalledWith(0)

    fireEvent.click(screen.getByLabelText("Remove queued prompt 1"))
    expect(onRemoveQueued).toHaveBeenCalledWith(0)
  })

  it("renders queued steer controls when onSteerQueued is provided", () => {
    const onSteerQueued = vi.fn()
    mountComposer({
      draft: "",
      enableCommands: false,
      queue: [{ id: "q-1", label: "follow up" }],
      onSteerQueued,
    })

    fireEvent.click(screen.getByLabelText("Steer queued prompt 1"))
    expect(onSteerQueued).toHaveBeenCalledWith(0)
  })
})
