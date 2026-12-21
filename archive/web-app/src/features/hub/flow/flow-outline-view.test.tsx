// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { useState } from "react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { FlowGraph } from "./projection.ts"

import { FlowOutlineView } from "./flow-outline-view.tsx"

const GRAPH: FlowGraph = {
  workspace: "/repo/demo",
  warnings: [],
  edges: [],
  nodes: [
    {
      id: "agent:orchestrator",
      kind: "orchestrator",
      lane: "manager",
      title: "orchestrator",
      subtitle: "anthropic/claude-sonnet-4",
      badge: "Manager",
      status: "idle",
      costUsd: 0,
      pendingCount: 0,
      ongoingTaskCount: 1,
      doneTaskCount: 2,
      runningRunCount: 0,
      subagentCount: 0,
      subagentsExpanded: false,
      agentId: "orch-1",
    },
    {
      id: "agent:builder",
      kind: "worker",
      lane: "workers",
      title: "builder",
      subtitle: "anthropic/claude-sonnet-4",
      badge: null,
      status: "running",
      costUsd: 0.5,
      pendingCount: 0,
      ongoingTaskCount: 1,
      doneTaskCount: 0,
      runningRunCount: 1,
      subagentCount: 1,
      subagentsExpanded: true,
      agentId: "w-1",
    },
    {
      id: "subagent:builder:research",
      kind: "subagent",
      lane: "subagents",
      title: "research",
      subtitle: "",
      badge: null,
      status: "idle",
      costUsd: 0,
      pendingCount: 0,
      ongoingTaskCount: 0,
      doneTaskCount: 0,
      runningRunCount: 0,
      subagentCount: 0,
      subagentsExpanded: false,
      parentAgentId: "w-1",
      parentAgentName: "builder",
      resourceKey: "research",
      resourceCategory: "subagent",
    },
  ],
}

function mount(overrides: Partial<Parameters<typeof FlowOutlineView>[0]> = {}) {
  const onSelectNode = vi.fn()
  const onOpenChat = vi.fn()
  render(
    <FlowOutlineView
      graph={GRAPH}
      envVars={[]}
      selectedNodeId={null}
      selectedEdgeId={null}
      onSelectNode={onSelectNode}
      onSelectEdge={vi.fn()}
      onOpenChat={onOpenChat}
      onOpenWorkspaceSettings={vi.fn()}
      {...overrides}
    />,
  )
  return { onSelectNode, onOpenChat }
}

function Harness({ initial }: { initial: string | null }) {
  const [selected, setSelected] = useState<string | null>(initial)
  return (
    <FlowOutlineView
      graph={GRAPH}
      envVars={[]}
      selectedNodeId={selected}
      selectedEdgeId={null}
      onSelectNode={setSelected}
      onSelectEdge={vi.fn()}
      onOpenChat={vi.fn()}
      onOpenWorkspaceSettings={vi.fn()}
    />
  )
}

afterEach(cleanup)

describe("FlowOutlineView", () => {
  it("exposes a named tree with grouped lanes", () => {
    mount()
    expect(screen.getByRole("tree", { name: "Workflow outline" })).toBeTruthy()
    expect(screen.getByRole("group", { name: "Manager" })).toBeTruthy()
    expect(screen.getByRole("group", { name: "Workers" })).toBeTruthy()
    expect(screen.getByRole("group", { name: "Managed Subagents" })).toBeTruthy()
    expect(screen.getAllByRole("treeitem")).toHaveLength(3)
  })

  it("collapses a lane and hides its items", () => {
    mount()
    const toggle = screen.getByRole("button", { name: "Workers" })
    expect(toggle.getAttribute("aria-expanded")).toBe("true")
    fireEvent.click(toggle)
    expect(toggle.getAttribute("aria-expanded")).toBe("false")
    expect(screen.getAllByRole("treeitem")).toHaveLength(2)
  })

  it("moves selection with ArrowDown and ArrowUp", () => {
    render(<Harness initial="agent:orchestrator" />)
    const tree = screen.getByRole("tree", { name: "Workflow outline" })
    fireEvent.keyDown(tree, { key: "ArrowDown" })
    expect(
      screen.getByRole("treeitem", { selected: true }).textContent,
    ).toContain("builder")
    fireEvent.keyDown(tree, { key: "ArrowUp" })
    expect(
      screen.getByRole("treeitem", { selected: true }).textContent,
    ).toContain("orchestrator")
  })

  it("jumps to the first and last item with Home and End", () => {
    render(<Harness initial="agent:builder" />)
    const tree = screen.getByRole("tree", { name: "Workflow outline" })
    fireEvent.keyDown(tree, { key: "Home" })
    expect(
      screen.getByRole("treeitem", { selected: true }).textContent,
    ).toContain("orchestrator")
    fireEvent.keyDown(tree, { key: "End" })
    expect(
      screen.getByRole("treeitem", { selected: true }).textContent,
    ).toContain("research")
  })

  it("keeps only the selected item in the tab order", () => {
    mount({ selectedNodeId: "agent:builder" })
    const buttons = screen
      .getAllByRole("treeitem")
      .map((item) => item.querySelector("button"))
    expect(buttons[0]?.tabIndex).toBe(-1)
    expect(buttons[1]?.tabIndex).toBe(0)
  })

  it("opens chat from a node row", () => {
    const { onOpenChat } = mount()
    fireEvent.click(screen.getByRole("button", { name: "Open chat for builder" }))
    expect(onOpenChat).toHaveBeenCalledWith("w-1")
  })

  it("sets tabIndex 0 on the first item when nothing is selected and selects it on ArrowDown", () => {
    render(<Harness initial={null} />)
    const buttons = screen
      .getAllByRole("treeitem")
      .map((item) => item.querySelector("button"))
    expect(buttons[0]?.tabIndex).toBe(0)
    expect(buttons[1]?.tabIndex).toBe(-1)

    const tree = screen.getByRole("tree", { name: "Workflow outline" })
    fireEvent.keyDown(tree, { key: "ArrowDown" })
    expect(
      screen.getByRole("treeitem", { selected: true }).textContent,
    ).toContain("orchestrator")
  })

  it("collapses the lane on ArrowLeft and focuses its lane toggle button", () => {
    render(<Harness initial="agent:builder" />)
    const tree = screen.getByRole("tree", { name: "Workflow outline" })
    fireEvent.keyDown(tree, { key: "ArrowLeft" })
    const toggle = screen.getByRole("button", { name: "Workers" })
    expect(toggle.getAttribute("aria-expanded")).toBe("false")
    expect(document.activeElement).toBe(toggle)
  })
})
