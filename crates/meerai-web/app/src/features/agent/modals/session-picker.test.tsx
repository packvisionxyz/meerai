// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { StoredSessionDto } from "@/protocol/generated"

import { SessionPickerDialog } from "./session-ops-dialogs.tsx"

afterEach(cleanup)

function stored(id: string, title: string): StoredSessionDto {
  return { id, title, model: "claude", updatedAtMs: 1 } as StoredSessionDto
}

describe("session picker", () => {
  it("hides sessions that are already open", () => {
    render(
      <SessionPickerDialog
        open
        history={[
          stored("ses-open", "Open one"),
          stored("ses-closed", "Closed one"),
        ]}
        openSessionIds={["ses-open"]}
        onClose={vi.fn()}
      />,
    )

    expect(screen.queryByText("Open one")).toBeNull()
    expect(screen.getByText("Closed one")).toBeTruthy()
  })

  it("lists every stored session when none are open", () => {
    render(
      <SessionPickerDialog
        open
        history={[stored("ses-a", "Alpha"), stored("ses-b", "Beta")]}
        openSessionIds={[]}
        onClose={vi.fn()}
      />,
    )

    expect(screen.getByText("Alpha")).toBeTruthy()
    expect(screen.getByText("Beta")).toBeTruthy()
  })
})
