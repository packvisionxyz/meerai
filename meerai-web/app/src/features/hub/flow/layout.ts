import type { BoardNodePosition } from "@/protocol/generated"

import type { FlowEdgeItem, FlowLane, FlowNodeItem } from "./projection"

export const LANE_ORDER: FlowLane[] = [
  "inputs",
  "manager",
  "workers",
  "subagents",
  "resources",
]

export const LANE_LABELS: Record<FlowLane, string> = {
  links: "Linked Workspaces",
  inputs: "Inputs",
  manager: "Manager",
  workers: "Workers",
  subagents: "Subagents",
  resources: "Resources",
}

export const LANE_X: Record<FlowLane, number> = {
  links: 360,
  inputs: 40,
  manager: 360,
  workers: 680,
  subagents: 1000,
  resources: 1320,
}

const NODE_VERTICAL_STEP = 124
const TOP_ROW_Y = 24
const MAIN_TOP_WITH_LINKS = 124
const MAIN_TOP_WITHOUT_LINKS = 32

export interface LayoutResult {
  visibleNodes: FlowNodeItem[]
  positions: Record<string, BoardNodePosition>
}

function barycenterOrder(
  laneNodes: FlowNodeItem[],
  neighborPositions: Map<string, number>,
  edges: FlowEdgeItem[],
): FlowNodeItem[] {
  const indexMap = new Map<string, number>()
  laneNodes.forEach((n, idx) => indexMap.set(n.id, idx))

  return [...laneNodes].sort((a, b) => {
    const score = (node: FlowNodeItem): number => {
      const linked = edges.filter(
        (e) => e.target === node.id || e.source === node.id,
      )
      let sum = 0
      let count = 0
      for (const edge of linked) {
        const peerId = edge.source === node.id ? edge.target : edge.source
        const y = neighborPositions.get(peerId)
        if (typeof y === "number") {
          sum += y
          count += 1
        }
      }
      if (count > 0) return sum / count
      return (indexMap.get(node.id) ?? 0) * NODE_VERTICAL_STEP
    }
    const diff = score(a) - score(b)
    if (Math.abs(diff) > 0.01) return diff
    return a.title.localeCompare(b.title)
  })
}

export function computeFiveLaneLayout(
  nodes: FlowNodeItem[],
  edges: FlowEdgeItem[],
  savedPositions: Record<string, BoardNodePosition>,
  collapsedLanes: string[],
  options: { forceTidy?: boolean } = {},
): LayoutResult {
  const collapsed = new Set(collapsedLanes)
  const visibleNodes = nodes.filter((n) => !collapsed.has(n.lane))
  const hasLinks = visibleNodes.some((n) => n.lane === "links")
  const startY = hasLinks ? MAIN_TOP_WITH_LINKS : MAIN_TOP_WITHOUT_LINKS
  const forceTidy = options.forceTidy ?? false

  const computedY = new Map<string, number>()
  const positions: Record<string, BoardNodePosition> = {}

  const linkNodes = visibleNodes
    .filter((n) => n.lane === "links")
    .sort((a, b) => a.title.localeCompare(b.title))
  linkNodes.forEach((node, idx) => {
    const saved = !forceTidy ? savedPositions[node.id] : undefined
    const pos = saved ?? { x: LANE_X.links + idx * 260, y: TOP_ROW_Y }
    positions[node.id] = pos
    computedY.set(node.id, pos.y)
  })

  for (const lane of LANE_ORDER) {
    const rawLaneNodes = visibleNodes.filter((n) => n.lane === lane)
    const ordered = barycenterOrder(rawLaneNodes, computedY, edges)
    ordered.forEach((node, idx) => {
      const saved = !forceTidy ? savedPositions[node.id] : undefined
      const defaultPos = {
        x: LANE_X[lane],
        y: startY + idx * NODE_VERTICAL_STEP,
      }
      const pos = saved ?? defaultPos
      positions[node.id] = pos
      computedY.set(node.id, pos.y)
    })
  }

  return { visibleNodes, positions }
}
