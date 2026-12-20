// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { DirectoryPickerDialog } from "./directory-picker-dialog.tsx"

const listFsEntries = vi.fn()

vi.mock("@/transport/agent-api.ts", () => ({
  listFsEntries: (...args: unknown[]) => listFsEntries(...args),
}))

beforeEach(() => {
  listFsEntries.mockReset()
  listFsEntries.mockResolvedValue({
    currentPath: "/repo/demo",
    parentPath: "/repo",
    homePath: "/home/dev",
    shortcuts: [{ label: "Home", path: "/home/dev" }],
    entries: [
      { name: "src", path: "/repo/demo/src", kind: "dir" },
      { name: "main.rs", path: "/repo/demo/main.rs", kind: "file" },
    ],
  })
})

afterEach(cleanup)

function renderDialog(
  overrides: Partial<Parameters<typeof DirectoryPickerDialog>[0]> = {},
) {
  const onSelect = vi.fn()
  const onClose = vi.fn()
  render(
    <DirectoryPickerDialog
      open
      title="Choose a working directory"
      description="Pick the folder."
      confirmLabel="Start session"
      onSelect={onSelect}
      onClose={onClose}
      {...overrides}
    />,
  )
  return { onSelect, onClose }
}

describe("DirectoryPickerDialog", () => {
  it("lists only directories and confirms the current path", async () => {
    const { onSelect, onClose } = renderDialog()

    await waitFor(() => expect(screen.getByText("src/")).toBeTruthy())
    expect(screen.queryByText("main.rs")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Start session" }))
    await waitFor(() => expect(onSelect).toHaveBeenCalledWith("/repo/demo"))
    expect(onClose).toHaveBeenCalled()
  })

  it("navigates into a directory before confirming", async () => {
    const { onSelect } = renderDialog()
    await waitFor(() => expect(screen.getByText("src/")).toBeTruthy())

    listFsEntries.mockResolvedValueOnce({
      currentPath: "/repo/demo/src",
      parentPath: "/repo/demo",
      homePath: "/home/dev",
      shortcuts: [],
      entries: [],
    })
    fireEvent.click(screen.getByText("src/"))
    await waitFor(() =>
      expect(listFsEntries).toHaveBeenCalledWith("/repo/demo/src"),
    )

    fireEvent.click(screen.getByRole("button", { name: "Start session" }))
    await waitFor(() => expect(onSelect).toHaveBeenCalledWith("/repo/demo/src"))
  })

  it("reports a failed selection and keeps the dialog open", async () => {
    const onSelect = vi.fn().mockRejectedValue(new Error("not a directory"))
    const onClose = vi.fn()
    renderDialog({ onSelect, onClose })
    await waitFor(() => expect(screen.getByText("src/")).toBeTruthy())

    fireEvent.click(screen.getByRole("button", { name: "Start session" }))
    expect(await screen.findByText("not a directory")).toBeTruthy()
    expect(onClose).not.toHaveBeenCalled()
  })
})
