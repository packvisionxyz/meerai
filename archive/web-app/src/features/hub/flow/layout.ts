import type { BoardNodePosition } from "@/protocol/generated"

import type { FlowEdgeItem, FlowNodeItem } from "./projection.ts"

export const WORKSPACE_ENV_NOTE_NODE_ID = "note:workspace-env"

export const DEFAULT_ENV_NOTE_POSITION: BoardNodePosition = {
  x: 24,
  y: 36,
}

const MANAGER_Y = 36
const WORKER_Y = 210
const WORKER_X_STEP = 280
const WORKER_ROW_GAP = 200
const WORKER_ROW_GAP_WITH_SUBAGENTS = 310
const SUBAGENT_Y_OFFSET = 148
const SUBAGENT_X_STEP = 160
const MAX_WORKERS_PER_ROW = 4
const WORKER_START_X = 330
const CARD_WIDTH = 224
const SUBAGENT_CARD_WIDTH = 144

export interface LayoutResult {
  visibleNodes: FlowNodeItem[]
  positions: Record<string, BoardNodePosition>
}

export interface LayoutOptions {
  forceTidy?: boolean
  collapsedLanes?: ReadonlySet<string>
}

export function computeOrgBoardLayout(
  nodes: FlowNodeItem[],
  _edges: FlowEdgeItem[],
  savedPositions: Record<string, BoardNodePosition>,
  options: LayoutOptions = {},
): LayoutResult {
  const forceTidy = options.forceTidy ?? false
  const collapsed = options.collapsedLanes ?? new Set<string>()
  const positions: Record<string, BoardNodePosition> = {}

  const rawShown = nodes.filter((node) => !collapsed.has(node.lane))
  const visibleOwnerNames = new Set(
    rawShown
      .filter((n) => n.kind === "orchestrator" || n.kind === "worker")
      .map((n) => n.title),
  )
  const shown = rawShown.filter(
    (node) =>
      node.kind !== "subagent" ||
      (node.parentAgentName ? visibleOwnerNames.has(node.parentAgentName) : true),
  )
  const managers = shown.filter((n) => n.kind === "orchestrator")
  const workers = shown
    .filter((n) => n.kind === "worker")
    .sort((a, b) => a.title.localeCompare(b.title))
  const subagents = shown.filter((n) => n.kind === "subagent")

  const subsByOwner = new Map<string, FlowNodeItem[]>()
  for (const sub of subagents) {
    const owner = sub.parentAgentName ?? ""
    const list = subsByOwner.get(owner) ?? []
    list.push(sub)
    subsByOwner.set(owner, list)
  }

  const rows: Array<{
    items: Array<{ node: FlowNodeItem; slotWidth: number }>
    totalWidth: number
    hasExpandedSubs: boolean
  }> = []

  for (let i = 0; i < workers.length; i += MAX_WORKERS_PER_ROW) {
    const slice = workers.slice(i, i + MAX_WORKERS_PER_ROW)
    let totalWidth = 0
    let hasExpandedSubs = false
    const items = slice.map((worker) => {
      const subCount = subsByOwner.get(worker.title)?.length ?? 0
      if (subCount > 0) hasExpandedSubs = true
      const slotWidth = Math.max(WORKER_X_STEP, subCount * SUBAGENT_X_STEP + 24)
      totalWidth += slotWidth
      return { node: worker, slotWidth }
    })
    rows.push({ items, totalWidth, hasExpandedSubs })
  }

  const widestRowSpan = Math.max(
    WORKER_X_STEP,
    ...rows.map((r) => r.totalWidth),
  )
  const centerX = WORKER_START_X + widestRowSpan / 2

  const managerTotalWidth = Math.max(1, managers.length) * WORKER_X_STEP
  const managerStartX = centerX - managerTotalWidth / 2
  managers.forEach((node, idx) => {
    const saved = !forceTidy ? savedPositions[node.id] : undefined
    positions[node.id] = saved ?? {
      x: managerStartX + idx * WORKER_X_STEP + (WORKER_X_STEP - CARD_WIDTH) / 2,
      y: MANAGER_Y,
    }
  })

  let currentY = WORKER_Y
  for (const row of rows) {
    let cursorX = centerX - row.totalWidth / 2
    for (const { node, slotWidth } of row.items) {
      const saved = !forceTidy ? savedPositions[node.id] : undefined
      positions[node.id] = saved ?? {
        x: cursorX + (slotWidth - CARD_WIDTH) / 2,
        y: currentY,
      }
      cursorX += slotWidth
    }
    currentY += row.hasExpandedSubs
      ? WORKER_ROW_GAP_WITH_SUBAGENTS
      : WORKER_ROW_GAP
  }

  const managerNames = new Set(managers.map((m) => m.title))
  for (const [ownerName, ownerSubs] of subsByOwner.entries()) {
    const ownerPos = positions[`agent:${ownerName}`] ?? {
      x: centerX - CARD_WIDTH / 2,
      y: WORKER_Y,
    }
    const sorted = [...ownerSubs].sort((a, b) => a.title.localeCompare(b.title))
    if (managerNames.has(ownerName)) {
      sorted.forEach((sub, idx) => {
        const saved = !forceTidy ? savedPositions[sub.id] : undefined
        positions[sub.id] = saved ?? {
          x: ownerPos.x + WORKER_X_STEP + idx * SUBAGENT_X_STEP,
          y: ownerPos.y + 8,
        }
      })
      continue
    }
    const fanTotalWidth =
      (sorted.length - 1) * SUBAGENT_X_STEP + SUBAGENT_CARD_WIDTH
    const startX = ownerPos.x + CARD_WIDTH / 2 - fanTotalWidth / 2
    sorted.forEach((sub, idx) => {
      const saved = !forceTidy ? savedPositions[sub.id] : undefined
      positions[sub.id] = saved ?? {
        x: startX + idx * SUBAGENT_X_STEP,
        y: ownerPos.y + SUBAGENT_Y_OFFSET,
      }
    })
  }

  return {
    visibleNodes: shown,
    positions,
  }
}
