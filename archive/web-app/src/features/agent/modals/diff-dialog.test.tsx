// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { FileChangeDto } from "@/protocol/generated"

import { DiffDialog } from "./diff-dialog.tsx"

const CHANGES: FileChangeDto[] = [
  { path: "src/a.ts", status: "M", staged: false, unstaged: true },
  { path: "src/b.ts", status: "A", staged: false, unstaged: true },
  { path: "src/c.ts", status: "M", staged: true, unstaged: false },
]

describe("DiffDialog file navigation", () => {
  let fetchSpy: ReturnType<typeof vi.spyOn>

  beforeEach(() => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString()
      const parsed = new URL(url, "http://localhost")
      const path = parsed.searchParams.get("path") ?? "unknown"
      return Promise.resolve(
        new Response(
          JSON.stringify({
            path,
            additions: 1,
            deletions: 0,
            rows: [
              {
                kind: { type: "added" },
                left: null,
                right: { lineNo: 1, text: `line from ${path}` },
              },
            ],
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        ),
      )
    })
  })

  afterEach(() => {
    cleanup()
    vi.restoreAllMocks()
  })

  it("allows clicking and stepping between files even when initialPath is provided", async () => {
    render(
      <DiffDialog
        open
        initialPath="src/a.ts"
        initialStatus="M"
        fileChanges={CHANGES}
        onCopy={() => {}}
        onClose={() => {}}
      />,
    )

    await waitFor(() => {
      expect(screen.getByText("line from src/a.ts")).toBeTruthy()
    })

    // Click second file in sidebar
    fireEvent.click(screen.getByRole("button", { name: /src\/b\.ts/ }))

    await waitFor(() => {
      expect(screen.getByText("line from src/b.ts")).toBeTruthy()
    })
    expect(fetchSpy).toHaveBeenCalledWith(
      "/api/workspace/diff?path=src%2Fb.ts&status=A",
      expect.anything(),
    )

    // Use Next file button to move to third file
    fireEvent.click(screen.getByRole("button", { name: "Next file" }))

    await waitFor(() => {
      expect(screen.getByText("line from src/c.ts")).toBeTruthy()
    })

    // Use Previous file button to go back to second file
    fireEvent.click(screen.getByRole("button", { name: "Previous file" }))

    await waitFor(() => {
      expect(screen.getByText("line from src/b.ts")).toBeTruthy()
    })
  })
})
