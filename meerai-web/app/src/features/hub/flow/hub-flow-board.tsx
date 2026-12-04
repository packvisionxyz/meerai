import {
  Alert02Icon,
  DollarSignIcon,
  FileCodeIcon,
  GitBranchIcon,
  LayoutListIcon,
  Maximize02Icon,
  RefreshIcon,
  SparklesIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  Background,
  type Connection,
  Controls,
  type Edge,
  MiniMap,
  type Node,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
} from "@xyflow/react"
import { useCallback, useEffect, useMemo, useRef, useState } from "react"

import type {
  BoardGroup,
  BoardNote,
  HubAgentCapabilities,
  HubAgentDto,
  HubDirAccess,
  HubEnvRequestDto,
  HubPermissionLevel,
  HubPermissionRequestDto,
  HubRunDto,
  HubTriggerDto,
  HubWorkspaceLinkDto,
  InboxItemDto,
  WorkspaceBoard,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { cn } from "@/lib/utils.ts"
import * as hubApi from "@/transport/hub-api.ts"

const ALL_TOPOLOGY = "__all__"

import { BlueprintExportDialog } from "./blueprint-export-dialog.tsx"
import { FlowInspector } from "./flow-inspector.tsx"
import { type FlowCardNode, FlowNodeCard } from "./flow-node-card.tsx"
import { FlowNodePalette } from "./flow-node-palette.tsx"
import { FlowOutlineView } from "./flow-outline-view.tsx"
import {
  FlowGroupFrame,
  FlowStickyNote,
  type GroupFrameFlowNode,
  nextBoardColor,
  type StickyNoteFlowNode,
} from "./flow-sticky-note.tsx"
import { computeFiveLaneLayout, LANE_LABELS, LANE_ORDER } from "./layout.ts"
import {
  computeRunTrace,
  type FlowEdgeItem,
  type FlowEdgePermission,
  type FlowResourceCategory,
  projectHubGraph,
  validateFlowConnection,
} from "./projection.ts"

type BoardCanvasNode = FlowCardNode | StickyNoteFlowNode | GroupFrameFlowNode

const NODE_TYPES = {
  flowCard: FlowNodeCard,
  stickyNote: FlowStickyNote,
  boardGroup: FlowGroupFrame,
}

const EMPTY_BOARD: WorkspaceBoard = {
  version: 1,
  nodes: {},
  collapsed_lanes: [],
  groups: [],
  notes: [],
}

function patchCapabilities(
  existing: HubAgentCapabilities | null,
  category: FlowResourceCategory,
  resourceKey: string,
  permission: FlowEdgePermission | null,
): HubAgentCapabilities {
  const base: HubAgentCapabilities = {
    mcp_servers: [...(existing?.mcp_servers ?? [])],
    working_dirs: [...(existing?.working_dirs ?? [])],
    subagents: [...(existing?.subagents ?? [])],
    tools: [...(existing?.tools ?? [])],
    env_vars: [...(existing?.env_vars ?? [])],
    network: existing?.network ?? null,
  }

  const level = (
    permission === "allow" || permission === "deny" ? permission : "ask"
  ) as HubPermissionLevel
  const dirAccess = (
    permission === "read_write"
      ? "read_write"
      : permission === "none"
        ? "none"
        : "read"
  ) as HubDirAccess

  switch (category) {
    case "subagent": {
      const next = (base.subagents ?? []).filter(
        (s) => s.agent_type !== resourceKey,
      )
      if (permission !== null)
        next.push({ agent_type: resourceKey, permission: level })
      base.subagents = next
      break
    }
    case "mcp": {
      const next = (base.mcp_servers ?? []).filter(
        (s) => s.server !== resourceKey,
      )
      if (permission !== null)
        next.push({ server: resourceKey, permission: level })
      base.mcp_servers = next
      break
    }
    case "tool": {
      const next = (base.tools ?? []).filter((t) => t.tool !== resourceKey)
      if (permission !== null)
        next.push({ tool: resourceKey, permission: level })
      base.tools = next
      break
    }
    case "dir": {
      const next = (base.working_dirs ?? []).filter(
        (d) => d.path !== resourceKey,
      )
      if (permission !== null)
        next.push({ path: resourceKey, permission: dirAccess })
      base.working_dirs = next
      break
    }
    case "env": {
      const next = (base.env_vars ?? []).filter((v) => v.name !== resourceKey)
      if (permission !== null)
        next.push({ name: resourceKey, permission: level })
      base.env_vars = next
      break
    }
  }
  return base
}

export interface HubFlowBoardProps {
  workspace: WorkspaceOverviewDto
  agents: HubAgentDto[]
  runs: HubRunDto[]
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  links: HubWorkspaceLinkDto[]
  catalog: WorkspaceCatalogDto | null
  onOpenChat: (agentId: string) => void
  onOpenAgentForm: (agent?: HubAgentDto) => void
  onOpenTriggerForm: () => void
  onOpenTrust: () => void
  onOpenWorkspaceSettings: () => void
  onRefresh: () => void
  onError: (message: string) => void
}

function HubFlowBoardInner({
  workspace,
  agents,
  runs,
  triggers,
  inbox,
  permissionRequests,
  envRequests,
  links,
  catalog,
  onOpenChat,
  onOpenAgentForm,
  onOpenTriggerForm,
  onOpenTrust,
  onOpenWorkspaceSettings,
  onRefresh,
  onError,
}: HubFlowBoardProps) {
  const wsPath = workspace.workspace
  const reactFlow = useReactFlow()

  const [board, setBoard] = useState<WorkspaceBoard>(EMPTY_BOARD)
  const [boardSha, setBoardSha] = useState<string | null>(null)
  const [conflictBoard, setConflictBoard] = useState<{
    board: WorkspaceBoard
    sha256: string | null
  } | null>(null)

  const [outlineOpen, setOutlineOpen] = useState(false)
  const [costTint, setCostTint] = useState(false)
  const [tracedRunId, setTracedRunId] = useState<string>("")
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null)
  const [selectedEdgeId, setSelectedEdgeId] = useState<string | null>(null)
  const [exportOpen, setExportOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<{
    tone: "info" | "error"
    text: string
  } | null>(null)

  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const boardShaRef = useRef<string | null>(null)
  useEffect(() => {
    boardShaRef.current = boardSha
  }, [boardSha])

  const loadBoard = useCallback(async () => {
    try {
      const resp = await hubApi.fetchWorkspaceBoard(wsPath)
      setBoard(resp.board)
      setBoardSha(resp.sha256 ?? null)
      setConflictBoard(null)
    } catch {
      setBoard(EMPTY_BOARD)
      setBoardSha(null)
    }
  }, [wsPath])

  useEffect(() => {
    setSelectedNodeId(null)
    setSelectedEdgeId(null)
    setTracedRunId("")
    setNotice(null)
    void loadBoard()
    return () => {
      if (saveTimerRef.current) clearTimeout(saveTimerRef.current)
    }
  }, [loadBoard])

  const persistBoard = useCallback(
    async (nextBoard: WorkspaceBoard, overrideSha?: string | null) => {
      try {
        const res = await hubApi.saveWorkspaceBoard({
          workspace: wsPath,
          board: nextBoard,
          base_sha256:
            overrideSha !== undefined ? overrideSha : boardShaRef.current,
        })
        if (!res.ok) {
          setConflictBoard({
            board: res.conflict.board,
            sha256: res.conflict.sha256 ?? null,
          })
          return
        }
        setBoardSha(res.data.sha256 ?? null)
        setConflictBoard(null)
      } catch (e) {
        onError(
          e instanceof Error ? e.message : "Failed to save workflow board",
        )
      }
    },
    [onError, wsPath],
  )

  const scheduleBoardSave = useCallback(
    (nextBoard: WorkspaceBoard) => {
      setBoard(nextBoard)
      if (saveTimerRef.current) clearTimeout(saveTimerRef.current)
      saveTimerRef.current = setTimeout(() => {
        void persistBoard(nextBoard)
      }, 600)
    },
    [persistBoard],
  )

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return
      if (
        !e.metaKey &&
        !e.ctrlKey &&
        !e.altKey &&
        (e.key === "o" || e.key === "O")
      ) {
        e.preventDefault()
        setOutlineOpen((prev) => !prev)
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [])

  const wsAgents = useMemo(
    () => agents.filter((a) => a.workspace === wsPath),
    [agents, wsPath],
  )
  const wsAgentIds = useMemo(
    () => new Set(wsAgents.map((a) => a.id)),
    [wsAgents],
  )
  const wsRuns = useMemo(
    () => runs.filter((r) => wsAgentIds.has(r.agent_id)).slice(0, 20),
    [runs, wsAgentIds],
  )
  const wsTriggers = useMemo(
    () => triggers.filter((t) => wsAgentIds.has(t.agent_id)),
    [triggers, wsAgentIds],
  )

  const graph = useMemo(
    () =>
      projectHubGraph({
        workspace: wsPath,
        agents,
        runs,
        triggers,
        inbox,
        permissionRequests,
        envRequests,
        catalog,
        links,
      }),
    [
      agents,
      catalog,
      envRequests,
      inbox,
      links,
      permissionRequests,
      runs,
      triggers,
      wsPath,
    ],
  )

  const tracedRun = useMemo(
    () => wsRuns.find((r) => r.id === tracedRunId) ?? null,
    [tracedRunId, wsRuns],
  )
  const runTrace = useMemo(
    () => computeRunTrace(graph, tracedRun, wsAgents),
    [graph, tracedRun, wsAgents],
  )

  const handleNoteText = useCallback(
    (id: string, text: string) => {
      scheduleBoardSave({
        ...board,
        notes: board.notes.map((n) => (n.id === id ? { ...n, text } : n)),
      })
    },
    [board, scheduleBoardSave],
  )

  const handleNoteColor = useCallback(
    (id: string) => {
      scheduleBoardSave({
        ...board,
        notes: board.notes.map((n) =>
          n.id === id ? { ...n, color: nextBoardColor(n.color) } : n,
        ),
      })
    },
    [board, scheduleBoardSave],
  )

  const handleNoteDelete = useCallback(
    (id: string) => {
      scheduleBoardSave({
        ...board,
        notes: board.notes.filter((n) => n.id !== id),
      })
    },
    [board, scheduleBoardSave],
  )

  const handleGroupRename = useCallback(
    (id: string, title: string) => {
      scheduleBoardSave({
        ...board,
        groups: board.groups.map((g) => (g.id === id ? { ...g, title } : g)),
      })
    },
    [board, scheduleBoardSave],
  )

  const handleGroupColor = useCallback(
    (id: string) => {
      scheduleBoardSave({
        ...board,
        groups: board.groups.map((g) =>
          g.id === id ? { ...g, color: nextBoardColor(g.color) } : g,
        ),
      })
    },
    [board, scheduleBoardSave],
  )

  const handleGroupDelete = useCallback(
    (id: string) => {
      scheduleBoardSave({
        ...board,
        groups: board.groups.filter((g) => g.id !== id),
      })
    },
    [board, scheduleBoardSave],
  )

  const layout = useMemo(
    () =>
      computeFiveLaneLayout(
        graph.nodes,
        graph.edges,
        board.nodes as Record<string, { x: number; y: number }>,
        board.collapsed_lanes,
      ),
    [board.collapsed_lanes, board.nodes, graph.edges, graph.nodes],
  )

  const canvasNodes = useMemo<BoardCanvasNode[]>(() => {
    const groupNodes: GroupFrameFlowNode[] = board.groups.map((g) => ({
      id: `group:${g.id}`,
      type: "boardGroup",
      position: { x: g.x, y: g.y },
      zIndex: -1,
      selected: selectedNodeId === `group:${g.id}`,
      data: {
        group: g,
        onRename: handleGroupRename,
        onCycleColor: handleGroupColor,
        onDelete: handleGroupDelete,
      },
    }))

    const itemNodes: FlowCardNode[] = layout.visibleNodes.map((item) => ({
      id: item.id,
      type: "flowCard",
      position: layout.positions[item.id] ?? { x: 0, y: 0 },
      selected: selectedNodeId === item.id,
      data: {
        item,
        costTint,
        dimmed: runTrace !== null && !runTrace.nodeIds.has(item.id),
      },
    }))

    const noteNodes: StickyNoteFlowNode[] = board.notes.map((note) => ({
      id: `note:${note.id}`,
      type: "stickyNote",
      position: { x: note.x, y: note.y },
      selected: selectedNodeId === `note:${note.id}`,
      data: {
        note,
        onChangeText: handleNoteText,
        onCycleColor: handleNoteColor,
        onDelete: handleNoteDelete,
      },
    }))

    return [...groupNodes, ...itemNodes, ...noteNodes]
  }, [
    board.groups,
    board.notes,
    costTint,
    handleGroupColor,
    handleGroupDelete,
    handleGroupRename,
    handleNoteColor,
    handleNoteDelete,
    handleNoteText,
    layout.positions,
    layout.visibleNodes,
    runTrace,
    selectedNodeId,
  ])

  const visibleIds = useMemo(
    () => new Set(layout.visibleNodes.map((n) => n.id)),
    [layout.visibleNodes],
  )

  const canvasEdges = useMemo<Edge[]>(() => {
    return graph.edges
      .filter((e) => visibleIds.has(e.source) && visibleIds.has(e.target))
      .map((edge) => {
        const dimmed = runTrace !== null && !runTrace.edgeIds.has(edge.id)
        const strokeVar =
          edge.status === "error"
            ? "var(--m-error)"
            : edge.status === "warning"
              ? "var(--m-warning)"
              : edge.status === "disabled"
                ? "var(--m-faint)"
                : edge.kind === "manages" || edge.kind === "channel"
                  ? "var(--m-accent)"
                  : "var(--m-border)"
        return {
          id: edge.id,
          source: edge.source,
          target: edge.target,
          sourceHandle: edge.sourceHandle,
          targetHandle: edge.targetHandle,
          label: edge.label,
          animated: edge.animated,
          deletable: edge.deletable,
          selected: selectedEdgeId === edge.id,
          style: {
            stroke: strokeVar,
            strokeWidth: selectedEdgeId === edge.id ? 2.5 : 1.75,
            opacity: dimmed ? 0.2 : 1,
          },
          labelStyle: {
            fill: "var(--m-muted)",
            fontSize: 10,
          },
          labelBgStyle: {
            fill: "var(--m-surface)",
          },
        }
      })
  }, [graph.edges, runTrace, selectedEdgeId, visibleIds])

  const handleGrantCapability = useCallback(
    async (
      agentId: string,
      category: FlowResourceCategory,
      resourceKey: string,
      permission: FlowEdgePermission,
    ) => {
      const target = wsAgents.find((a) => a.id === agentId)
      if (!target) return
      setBusy(true)
      setNotice(null)
      try {
        const nextCaps = patchCapabilities(
          target.capabilities,
          category,
          resourceKey,
          permission,
        )
        await hubApi.updateHubAgent(target.id, { capabilities: nextCaps })
        onRefresh()
      } catch (e) {
        onError(
          e instanceof Error ? e.message : "Failed to update capability grant",
        )
      } finally {
        setBusy(false)
      }
    },
    [onError, onRefresh, wsAgents],
  )

  const handleRemoveCapability = useCallback(
    async (
      agentId: string,
      category: FlowResourceCategory,
      resourceKey: string,
    ) => {
      const target = wsAgents.find((a) => a.id === agentId)
      if (!target) return
      setBusy(true)
      setNotice(null)
      try {
        const nextCaps = patchCapabilities(
          target.capabilities,
          category,
          resourceKey,
          null,
        )
        await hubApi.updateHubAgent(target.id, { capabilities: nextCaps })
        setSelectedEdgeId(null)
        onRefresh()
      } catch (e) {
        onError(
          e instanceof Error ? e.message : "Failed to remove capability grant",
        )
      } finally {
        setBusy(false)
      }
    },
    [onError, onRefresh, wsAgents],
  )

  const handleRewireTrigger = useCallback(
    async (triggerId: string, targetAgentId: string) => {
      setBusy(true)
      setNotice(null)
      try {
        await hubApi.updateHubTrigger(triggerId, { agent_id: targetAgentId })
        onRefresh()
      } catch (e) {
        onError(e instanceof Error ? e.message : "Failed to rewire trigger")
      } finally {
        setBusy(false)
      }
    },
    [onError, onRefresh],
  )

  const handleConnect = useCallback(
    (conn: Connection) => {
      if (!conn.source || !conn.target) return
      const plan = validateFlowConnection(graph, conn.source, conn.target)
      if (!plan.valid) {
        setNotice({ tone: "error", text: plan.reason })
        return
      }
      if (plan.action === "rewire_trigger") {
        void handleRewireTrigger(plan.triggerId, plan.targetAgentId)
        setNotice({
          tone: "info",
          text: `Rewired trigger to ${plan.targetAgentName}.`,
        })
        return
      }
      const perm: FlowEdgePermission =
        plan.resourceCategory === "dir" ? "read" : "ask"
      void handleGrantCapability(
        plan.agentId,
        plan.resourceCategory,
        plan.resourceKey,
        perm,
      )
      setNotice({
        tone: "info",
        text: `Connected ${plan.agentName} -> ${plan.resourceKey} (${perm}).`,
      })
    },
    [graph, handleGrantCapability, handleRewireTrigger],
  )

  const handleEdgesDelete = useCallback(
    (deleted: Edge[]) => {
      for (const edge of deleted) {
        const flowEdge = graph.edges.find((e) => e.id === edge.id)
        if (
          flowEdge?.deletable &&
          flowEdge.agentId &&
          flowEdge.resourceCategory &&
          flowEdge.resourceKey
        ) {
          void handleRemoveCapability(
            flowEdge.agentId,
            flowEdge.resourceCategory,
            flowEdge.resourceKey,
          )
        }
      }
    },
    [graph.edges, handleRemoveCapability],
  )

  const handleNodeDragStop = useCallback(
    (_event: unknown, node: Node) => {
      if (node.id.startsWith("note:")) {
        const noteId = node.id.slice(5)
        scheduleBoardSave({
          ...board,
          notes: board.notes.map((n) =>
            n.id === noteId
              ? { ...n, x: node.position.x, y: node.position.y }
              : n,
          ),
        })
        return
      }
      if (node.id.startsWith("group:")) {
        const groupId = node.id.slice(6)
        scheduleBoardSave({
          ...board,
          groups: board.groups.map((g) =>
            g.id === groupId
              ? { ...g, x: node.position.x, y: node.position.y }
              : g,
          ),
        })
        return
      }
      scheduleBoardSave({
        ...board,
        nodes: {
          ...board.nodes,
          [node.id]: { x: node.position.x, y: node.position.y },
        },
      })
    },
    [board, scheduleBoardSave],
  )

  function handleTidyLayout() {
    const tidied = computeFiveLaneLayout(
      graph.nodes,
      graph.edges,
      {},
      board.collapsed_lanes,
      { forceTidy: true },
    )
    scheduleBoardSave({
      ...board,
      nodes: tidied.positions,
    })
  }

  function handleToggleLane(lane: string) {
    const exists = board.collapsed_lanes.includes(lane)
    const nextLanes = exists
      ? board.collapsed_lanes.filter((l) => l !== lane)
      : [...board.collapsed_lanes, lane]
    scheduleBoardSave({
      ...board,
      collapsed_lanes: nextLanes,
    })
  }

  function handleAddNote() {
    const idx = board.notes.length + 1
    const nextNote: BoardNote = {
      id: `note-${Date.now().toString(36)}`,
      text: "",
      x: 80 + (idx % 4) * 40,
      y: 360 + (idx % 3) * 40,
      w: 220,
      h: 120,
      color: "info",
    }
    scheduleBoardSave({
      ...board,
      notes: [...board.notes, nextNote],
    })
  }

  function handleAddGroup() {
    const idx = board.groups.length + 1
    const nextGroup: BoardGroup = {
      id: `group-${Date.now().toString(36)}`,
      title: `Group ${idx}`,
      x: 340,
      y: 100 + idx * 30,
      w: 360,
      h: 220,
      color: "neutral",
    }
    scheduleBoardSave({
      ...board,
      groups: [...board.groups, nextGroup],
    })
  }

  const selectedNode = useMemo(
    () => graph.nodes.find((n) => n.id === selectedNodeId) ?? null,
    [graph.nodes, selectedNodeId],
  )
  const selectedEdge = useMemo<FlowEdgeItem | null>(
    () => graph.edges.find((e) => e.id === selectedEdgeId) ?? null,
    [graph.edges, selectedEdgeId],
  )

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div className="border-border bg-background/95 flex flex-wrap items-center gap-1.5 border-b px-3 py-2 backdrop-blur-sm">
        <FlowNodePalette
          onAddWorker={() => onOpenAgentForm(undefined)}
          onAddTrigger={onOpenTriggerForm}
          onAddNote={handleAddNote}
          onAddGroup={handleAddGroup}
          onOpenWorkspaceSettings={onOpenWorkspaceSettings}
        />

        <Button
          type="button"
          size="xs"
          variant="outline"
          onClick={handleTidyLayout}
        >
          <HugeiconsIcon
            icon={SparklesIcon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>Tidy</span>
        </Button>

        <Button
          type="button"
          size="xs"
          variant="outline"
          onClick={() => void reactFlow.fitView({ padding: 0.16 })}
        >
          <HugeiconsIcon
            icon={Maximize02Icon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>Fit</span>
        </Button>

        <div className="border-border flex items-center gap-1 border-l pl-2">
          {LANE_ORDER.filter((l) => l !== "manager").map((lane) => {
            const collapsed = board.collapsed_lanes.includes(lane)
            return (
              <Button
                key={lane}
                type="button"
                size="xs"
                variant={collapsed ? "outline" : "secondary"}
                onClick={() => handleToggleLane(lane)}
                aria-pressed={!collapsed}
                title={
                  collapsed
                    ? `Show ${LANE_LABELS[lane]} lane`
                    : `Collapse ${LANE_LABELS[lane]} lane`
                }
              >
                {LANE_LABELS[lane]}
              </Button>
            )
          })}
        </div>

        <div className="ml-auto flex flex-wrap items-center gap-1.5">
          <Button
            type="button"
            size="xs"
            variant={costTint ? "default" : "outline"}
            aria-pressed={costTint}
            onClick={() => setCostTint((v) => !v)}
          >
            <HugeiconsIcon
              icon={DollarSignIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span>Cost</span>
          </Button>

          <label className="sr-only" htmlFor="flow-run-trace-select">
            Trace run
          </label>
          <div className="flex items-center gap-1">
            <HugeiconsIcon
              icon={GitBranchIcon}
              strokeWidth={2}
              className="text-muted-foreground size-3"
              aria-hidden="true"
            />
            <Select
              value={tracedRunId || ALL_TOPOLOGY}
              onValueChange={(v) =>
                setTracedRunId(!v || v === ALL_TOPOLOGY ? "" : v)
              }
            >
              <SelectTrigger
                id="flow-run-trace-select"
                size="sm"
                className="h-6! max-w-44"
              >
                <SelectValue>
                  {(() => {
                    const matched = wsRuns.find((r) => r.id === tracedRunId)
                    return matched
                      ? `Trace: ${matched.origin} (${matched.state})`
                      : "All topology"
                  })()}
                </SelectValue>
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
                <SelectItem value={ALL_TOPOLOGY}>All topology</SelectItem>
                {wsRuns.map((r) => (
                  <SelectItem key={r.id} value={r.id}>
                    Trace: {r.origin} ({r.state})
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          <Button
            type="button"
            size="xs"
            variant={outlineOpen ? "default" : "outline"}
            aria-pressed={outlineOpen}
            onClick={() => setOutlineOpen((v) => !v)}
          >
            <HugeiconsIcon
              icon={LayoutListIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span>Outline</span>
            <Badge variant="secondary" className="text-3xs ml-0.5">
              O
            </Badge>
          </Button>

          <Button
            type="button"
            size="xs"
            variant="outline"
            onClick={() => setExportOpen(true)}
          >
            <HugeiconsIcon
              icon={FileCodeIcon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span>Export blueprint</span>
          </Button>
        </div>
      </div>

      {conflictBoard && (
        <div className="border-warning/40 bg-status-warning-bg text-foreground flex flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 text-xs">
          <span className="flex items-center gap-1.5">
            <HugeiconsIcon
              icon={Alert02Icon}
              strokeWidth={2}
              className="text-warning size-3.5"
              aria-hidden="true"
            />
            <span>.meerai/board.json changed on disk.</span>
          </span>
          <div className="flex gap-1.5">
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={() => void loadBoard()}
            >
              <HugeiconsIcon
                icon={RefreshIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Reload</span>
            </Button>
            <Button
              type="button"
              size="xs"
              variant="destructive"
              onClick={() => void persistBoard(board, conflictBoard.sha256)}
            >
              Overwrite
            </Button>
          </div>
        </div>
      )}

      {notice && (
        <div
          role={notice.tone === "error" ? "alert" : "status"}
          className={cn(
            "flex items-center justify-between border-b px-3 py-1 text-xs",
            notice.tone === "error"
              ? "border-destructive/40 bg-status-error-bg text-destructive"
              : "border-info/40 bg-status-info-bg text-foreground",
          )}
        >
          <span>{notice.text}</span>
          <Button
            type="button"
            size="xs"
            variant="ghost"
            onClick={() => setNotice(null)}
          >
            Dismiss
          </Button>
        </div>
      )}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        {outlineOpen ? (
          <FlowOutlineView
            graph={graph}
            selectedNodeId={selectedNodeId}
            selectedEdgeId={selectedEdgeId}
            tracedNodeIds={runTrace?.nodeIds ?? null}
            onSelectNode={(id) => {
              setSelectedNodeId(id)
              setSelectedEdgeId(null)
            }}
            onSelectEdge={(id) => {
              setSelectedEdgeId(id)
              setSelectedNodeId(null)
            }}
            onOpenChat={onOpenChat}
          />
        ) : (
          <div className="min-w-0 flex-1">
            <ReactFlow
              nodes={canvasNodes}
              edges={canvasEdges}
              nodeTypes={NODE_TYPES}
              fitView
              onConnect={handleConnect}
              onEdgesDelete={handleEdgesDelete}
              onNodeDragStop={handleNodeDragStop}
              onNodeClick={(_e, node) => {
                setSelectedNodeId(node.id)
                setSelectedEdgeId(null)
              }}
              onEdgeClick={(_e, edge) => {
                setSelectedEdgeId(edge.id)
                setSelectedNodeId(null)
              }}
              onPaneClick={() => {
                setSelectedNodeId(null)
                setSelectedEdgeId(null)
              }}
            >
              <Background />
              <Controls />
              <MiniMap pannable zoomable />
            </ReactFlow>
          </div>
        )}

        <FlowInspector
          graph={graph}
          selectedNode={selectedNode}
          selectedEdge={selectedEdge}
          agents={wsAgents}
          triggers={wsTriggers}
          catalog={catalog}
          busy={busy}
          onClose={() => {
            setSelectedNodeId(null)
            setSelectedEdgeId(null)
          }}
          onOpenChat={onOpenChat}
          onRunAgent={(agentId) => {
            const agent = wsAgents.find((a) => a.id === agentId)
            setBusy(true)
            void hubApi
              .runHubAgent(agentId, {
                prompt: agent
                  ? `Review open tasks for ${agent.name}`
                  : "Review workspace status",
                new_thread: false,
              })
              .then(onRefresh)
              .catch((e: unknown) =>
                onError(e instanceof Error ? e.message : "Failed to start run"),
              )
              .finally(() => setBusy(false))
          }}
          onEditAgent={(agent) => onOpenAgentForm(agent)}
          onTogglePauseAgent={(agent) => {
            setBusy(true)
            const fn =
              agent.state === "paused"
                ? hubApi.resumeHubAgent
                : hubApi.pauseHubAgent
            void fn(agent.id)
              .then(onRefresh)
              .catch((e) =>
                onError(
                  e instanceof Error
                    ? e.message
                    : "Failed to toggle agent state",
                ),
              )
              .finally(() => setBusy(false))
          }}
          onRewireTrigger={(triggerId, agentId) =>
            void handleRewireTrigger(triggerId, agentId)
          }
          onSaveTriggerDetails={(triggerId, patch) => {
            setBusy(true)
            void hubApi
              .updateHubTrigger(triggerId, patch)
              .then(() => {
                setNotice({ tone: "info", text: "Trigger updated." })
                onRefresh()
              })
              .catch((e) =>
                onError(
                  e instanceof Error ? e.message : "Failed to update trigger",
                ),
              )
              .finally(() => setBusy(false))
          }}
          onToggleTrigger={(trigger) => {
            setBusy(true)
            void hubApi
              .toggleHubTrigger(trigger.id, { enabled: !trigger.enabled })
              .then(onRefresh)
              .catch((e) =>
                onError(
                  e instanceof Error ? e.message : "Failed to toggle trigger",
                ),
              )
              .finally(() => setBusy(false))
          }}
          onDeleteTrigger={(trigger) => {
            setBusy(true)
            void hubApi
              .deleteHubTrigger(trigger.id)
              .then(() => {
                setSelectedNodeId(null)
                onRefresh()
              })
              .catch((e) =>
                onError(
                  e instanceof Error ? e.message : "Failed to delete trigger",
                ),
              )
              .finally(() => setBusy(false))
          }}
          onGrantCapability={(agentId, category, key, permission) =>
            void handleGrantCapability(agentId, category, key, permission)
          }
          onRemoveCapability={(agentId, category, key) =>
            void handleRemoveCapability(agentId, category, key)
          }
          onOpenTrust={onOpenTrust}
          onOpenWorkspaceSettings={onOpenWorkspaceSettings}
        />
      </div>

      <BlueprintExportDialog
        open={exportOpen}
        workspace={wsPath}
        onExported={() => {
          setNotice({ tone: "info", text: "Exported .meerai/hub.yml" })
          onRefresh()
        }}
        onClose={() => setExportOpen(false)}
      />
    </div>
  )
}

export function HubFlowBoard(props: HubFlowBoardProps) {
  return (
    <ReactFlowProvider>
      <HubFlowBoardInner {...props} />
    </ReactFlowProvider>
  )
}
