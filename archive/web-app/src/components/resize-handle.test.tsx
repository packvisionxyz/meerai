// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it } from "vitest"

import { ResizeHandle } from "@/components/resize-handle.tsx"
import {
  type ResizeEdge,
  useResizablePanel,
} from "@/lib/use-resizable-panel.ts"

function PanelHarness({
  storageKey = "test-panel",
  edge = "right",
  defaultSize = 260,
  minSize = 200,
  maxSize = 440,
}: {
  storageKey?: string
  edge?: ResizeEdge
  defaultSize?: number
  minSize?: number
  maxSize?: number
}) {
  const { size, dragging, handleProps } = useResizablePanel({
    storageKey,
    defaultSize,
    minSize,
    maxSize,
    edge,
    label: "Resize test panel",
  })

  return (
    <div>
      <div data-testid="panel" data-size={size} data-dragging={dragging ? "true" : "false"} />
      <ResizeHandle
        orientation={edge === "left" || edge === "right" ? "vertical" : "horizontal"}
        handleProps={handleProps}
      />
    </div>
  )
}

beforeEach(() => {
  window.localStorage.clear()
  Object.defineProperty(window, "innerWidth", {
    configurable: true,
    value: 1440,
  })
  Object.defineProperty(window, "innerHeight", {
    configurable: true,
    value: 900,
  })
})

afterEach(() => {
  cleanup()
})

describe("useResizablePanel and ResizeHandle", () => {
  it("resizes a right-edge panel on drag, clamps to bounds, and persists to localStorage", () => {
    render(<PanelHarness storageKey="right-panel" edge="right" />)
    const separator = screen.getByRole("separator", { name: "Resize test panel" })
    const panel = screen.getByTestId("panel")
    expect(panel.getAttribute("data-size")).toBe("260")

    fireEvent.pointerDown(separator, { button: 0, clientX: 260 })
    expect(panel.getAttribute("data-dragging")).toBe("true")

    fireEvent.pointerMove(window, { clientX: 340 })
    expect(panel.getAttribute("data-size")).toBe("340")

    fireEvent.pointerMove(window, { clientX: 700 })
    expect(panel.getAttribute("data-size")).toBe("440")

    fireEvent.pointerMove(window, { clientX: 50 })
    expect(panel.getAttribute("data-size")).toBe("200")

    fireEvent.pointerMove(window, { clientX: 310 })
    fireEvent.pointerUp(window, { clientX: 310 })

    expect(panel.getAttribute("data-dragging")).toBe("false")
    expect(panel.getAttribute("data-size")).toBe("310")
    expect(window.localStorage.getItem("meerai.panelSize.right-panel")).toBe("310")

    cleanup()
    render(<PanelHarness storageKey="right-panel" edge="right" />)
    expect(screen.getByTestId("panel").getAttribute("data-size")).toBe("310")
  })

  it("resizes a left-edge panel inversely with horizontal pointer movement", () => {
    render(<PanelHarness storageKey="left-panel" edge="left" defaultSize={300} />)
    const separator = screen.getByRole("separator", { name: "Resize test panel" })
    const panel = screen.getByTestId("panel")

    fireEvent.pointerDown(separator, { button: 0, clientX: 1000 })
    fireEvent.pointerMove(window, { clientX: 940 })
    fireEvent.pointerUp(window, { clientX: 940 })

    expect(panel.getAttribute("data-size")).toBe("360")
  })

  it("resets on double-click and supports keyboard navigation", () => {
    render(<PanelHarness storageKey="kbd-panel" edge="right" defaultSize={250} minSize={200} maxSize={400} />)
    const separator = screen.getByRole("separator", { name: "Resize test panel" })
    const panel = screen.getByTestId("panel")

    fireEvent.keyDown(separator, { key: "ArrowRight" })
    expect(panel.getAttribute("data-size")).toBe("266")

    fireEvent.keyDown(separator, { key: "ArrowRight", shiftKey: true })
    expect(panel.getAttribute("data-size")).toBe("314")

    fireEvent.keyDown(separator, { key: "End" })
    expect(panel.getAttribute("data-size")).toBe("400")

    fireEvent.keyDown(separator, { key: "Home" })
    expect(panel.getAttribute("data-size")).toBe("200")

    fireEvent.keyDown(separator, { key: "ArrowRight" })
    expect(panel.getAttribute("data-size")).toBe("216")

    fireEvent.doubleClick(separator)
    expect(panel.getAttribute("data-size")).toBe("250")
    expect(window.localStorage.getItem("meerai.panelSize.kbd-panel")).toBeNull()
  })
})
