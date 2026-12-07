// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { SegmentedControl } from "./segmented-control.tsx"

afterEach(cleanup)

const OPTIONS = [
  { value: "agent", label: "Agent" },
  { value: "hub", label: "Hub" },
  { value: "board", label: "Board" },
] as const

describe("SegmentedControl", () => {
  it("exposes radiogroup semantics with a single checked option", () => {
    render(
      <SegmentedControl
        ariaLabel="Application mode"
        value="agent"
        onChange={vi.fn()}
        options={OPTIONS}
      />,
    )

    expect(screen.getByRole("radiogroup", { name: "Application mode" })).toBeTruthy()
    const radios = screen.getAllByRole("radio")
    expect(radios).toHaveLength(3)
    expect(radios[0]!.getAttribute("aria-checked")).toBe("true")
    expect(radios[1]!.getAttribute("aria-checked")).toBe("false")
  })

  it("keeps only the checked option in the tab order", () => {
    render(
      <SegmentedControl
        ariaLabel="Application mode"
        value="hub"
        onChange={vi.fn()}
        options={OPTIONS}
      />,
    )

    const radios = screen.getAllByRole("radio")
    expect(radios[0]!.tabIndex).toBe(-1)
    expect(radios[1]!.tabIndex).toBe(0)
    expect(radios[2]!.tabIndex).toBe(-1)
  })

  it("moves selection with arrow keys and wraps around", () => {
    const onChange = vi.fn()
    render(
      <SegmentedControl
        ariaLabel="Application mode"
        value="agent"
        onChange={onChange}
        options={OPTIONS}
      />,
    )

    const group = screen.getByRole("radiogroup")
    group.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
    )
    expect(onChange).toHaveBeenLastCalledWith("hub")

    onChange.mockClear()
    group.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }),
    )
    expect(onChange).toHaveBeenLastCalledWith("board")
  })

  it("jumps to the first and last option with Home and End", () => {
    const onChange = vi.fn()
    render(
      <SegmentedControl
        ariaLabel="Application mode"
        value="hub"
        onChange={onChange}
        options={OPTIONS}
      />,
    )

    const group = screen.getByRole("radiogroup")
    group.dispatchEvent(
      new KeyboardEvent("keydown", { key: "End", bubbles: true }),
    )
    expect(onChange).toHaveBeenLastCalledWith("board")

    onChange.mockClear()
    group.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Home", bubbles: true }),
    )
    expect(onChange).toHaveBeenLastCalledWith("agent")
  })
})
