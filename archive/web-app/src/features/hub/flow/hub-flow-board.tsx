import {
  Alert02Icon,
  ArrowDown01Icon,
  FileCodeIcon,
  LayoutListIcon,
  RefreshIcon,
  SlidersHorizontalIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  Background,
  type Connection,
  Controls,
  type Edge,
  MarkerType,
  MiniMap,
  type Node,
  type OnNodesChange,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
} from "@xyflow/react"
import { useCallback, useEffect, useMemo, useRef, useState } from "react"

import type {
  BoardGroup,
  BoardNodePosition,
  BoardNote,
  HubAgentActivityDto,
  HubAgentCapabilities,
  HubAgentDto,
  HubEnvRequestDto,
  HubPermissionLevel,
  HubPermissionRequestDto,
  HubRunDto,
  HubSessionEventsResponse,
  HubTaskDto,
  HubThreadSummaryDto,
  HubTriggerDto,
  InboxItemDto,
  UpsertTaskRequest,
  WorkerTemplateDto,
  WorkspaceBoard,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"
import type { AttentionActionsController } from "@/features/hub/use-attention-actions.ts"
import type { AttentionItem } from "@/state/hub-attention.ts"
import type { HubSessionViewState } from "@/state/hub-reducer.ts"

import { Pending } from "@/components/pending.tsx"
import { StatStrip } from "@/components/stat-strip.tsx"
import { ToolbarBar } from "@/components/toolbar-bar.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { cn } from "@/lib/utils.ts"
import * as hubApi from "@/transport/hub-api.ts"

import { BlueprintExportDialog } from "./blueprint-export-dialog.tsx"
import { diagnoseWorkspace, formatCostUsd } from "./diagnose.ts"
import {
  type AnnotatedFlowEdge,
  FlowAnnotatedEdge,
} from "./flow-annotated-edge.tsx"
import { type EnvNoteFlowNode, FlowEnvNote } from "./flow-env-note.tsx"
import { FlowInspector, type InspectorTab } from "./flow-inspector.tsx"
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
import {
  computeOrgBoardLayout,
  DEFAULT_ENV_NOTE_POSITION,
  WORKSPACE_ENV_NOTE_NODE_ID,
} from "./layout.ts"
import {
  agentNodeId,
  type FlowLane,
  projectHubGraph,
  validateFlowConnection,
} from "./projection.ts"

type BoardCanvasNode =
  | FlowCardNode
  | StickyNoteFlowNode
  | GroupFrameFlowNode
  | EnvNoteFlowNode

const NODE_TYPES = {
  flowCard: FlowNodeCard,
  stickyNote: FlowStickyNote,
  boardGroup: FlowGroupFrame,
  envNote: FlowEnvNote,
}

const EDGE_TYPES = {
  annotated: FlowAnnotatedEdge,
}

const EMPTY_BOARD: WorkspaceBoard = {
  version: 1,
  nodes: {},
  collapsed_lanes: [],
  groups: [],
  notes: [],
}

function patchSubagentCapability(
  existing: HubAgentCapabilities | null,
  agentType: string,
  permission: HubPermissionLevel | null,
): HubAgentCapabilities {
  const base: HubAgentCapabilities = {
    mcp_servers: [...(existing?.mcp_servers ?? [])],
    working_dirs: [...(existing?.working_dirs ?? [])],
    subagents: [...(existing?.subagents ?? [])],
    tools: [...(existing?.tools ?? [])],
    env_vars: [...(existing?.env_vars ?? [])],
    network: existing?.network ?? null,
  }
  const next = (base.subagents ?? []).filter((s) => s.agent_type !== agentType)
  if (permission !== null) {
    next.push({ agent_type: agentType, permission })
  }
  base.subagents = next
  return base
}

export interface HubFlowBoardProps {
  workspace: WorkspaceOverviewDto
  agents: HubAgentDto[]
  runs: HubRunDto[]
  tasks: HubTaskDto[]
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  catalog: WorkspaceCatalogDto | null
  templates: WorkerTemplateDto[]
  activitiesByAgent: Record<string, HubAgentActivityDto>
  sessionViews: Record<string, HubSessionViewState>
  threadsByAgent: Record<string, HubThreadSummaryDto[]>
  attention?: AttentionActionsController
  onInspectApproval?: (item: AttentionItem) => void
  onAnswerQuestion?: (item: AttentionItem) => void
  onOpenChat: (agentId: string) => void
  onOpenSession: (sessionId: string) => void
  onOpenAgentForm: (agent?: HubAgentDto, template?: WorkerTemplateDto) => void
  onOpenOps: () => void
  onOpenWorkspaceSettings: () => void
  onInspectSession: (sessionId: string | null) => void
  onSessionEventsLoaded: (resp: HubSessionEventsResponse) => void
  onThreadsLoaded: (agentId: string, threads: HubThreadSummaryDto[]) => void
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onRefresh: () => void
  onError: (message: string) => void
}

function HubFlowBoardInner({
  workspace,
  agents,
  runs,
  tasks,
  triggers,
  inbox,
  permissionRequests,
  envRequests,
  catalog,
  templates,
  activitiesByAgent,
  sessionViews,
  threadsByAgent,
  attention,
  onInspectApproval,
  onAnswerQuestion,
  onOpenChat,
  onOpenSession,
  onOpenAgentForm,
  onOpenOps,
  onOpenWorkspaceSettings,
  onInspectSession,
  onSessionEventsLoaded,
  onThreadsLoaded,
  onCatalogUpdated,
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

  const [livePositions, setLivePositions] = useState<
    Record<string, BoardNodePosition>
  >({})
  const [liveSizes, setLiveSizes] = useState<
    Record<string, { w: number; h: number }>
  >({})
  const [outlineOpen, setOutlineOpen] = useState(false)
  const [diagnoseOpen, setDiagnoseOpen] = useState(false)
  const [diagnoseNow, setDiagnoseNow] = useState(() => Date.now())
  const [costTint, setCostTint] = useState(false)
  const [showAllSubagents, setShowAllSubagents] = useState(false)
  const [showEnvNote, setShowEnvNote] = useState(true)
  const [expandedSubagentOwners, setExpandedSubagentOwners] = useState<
    Set<string>
  >(() => new Set())
  const [inspectorTabRequest, setInspectorTabRequest] = useState<{
    tab: InspectorTab
    seq: number
  }>({ tab: "live", seq: 0 })
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null)
  const [selectedEdgeId, setSelectedEdgeId] = useState<string | null>(null)
  const [exportOpen, setExportOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const [saveState, setSaveState] = useState<
    "idle" | "pending" | "saved" | "error"
  >("idle")
  const [saveError, setSaveError] = useState<string | null>(null)
  const [notice, setNotice] = useState<{
    tone: "info" | "error"
    text: string
  } | null>(null)

  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const pendingSaveRef = useRef<{
    workspace: string
    board: WorkspaceBoard
    baseSha: string | null
  } | null>(null)
  const boardRef = useRef(board)
  boardRef.current = board
  const activeWorkspaceRef = useRef(wsPath)
  activeWorkspaceRef.current = wsPath
  const loadSeqRef = useRef(0)
  const boardShaRef = useRef<string | null>(null)
  const onInspectSessionRef = useRef(onInspectSession)
  useEffect(() => {
    boardShaRef.current = boardSha
  }, [boardSha])
  useEffect(() => {
    onInspectSessionRef.current = onInspectSession
  }, [onInspectSession])

  const clearPendingSave = useCallback(() => {
    if (saveTimerRef.current) {
      clearTimeout(saveTimerRef.current)
      saveTimerRef.current = null
    }
    pendingSaveRef.current = null
  }, [])

  const loadBoard = useCallback(async () => {
    clearPendingSave()
    const targetWs = wsPath
    const reqSeq = ++loadSeqRef.current
    try {
      const resp = await hubApi.fetchWorkspaceBoard(targetWs)
      if (
        activeWorkspaceRef.current !== targetWs ||
        loadSeqRef.current !== reqSeq
      ) {
        return
      }
      setBoard(resp.board)
      setBoardSha(resp.sha256 ?? null)
      setConflictBoard(null)
      setSaveState("idle")
      setSaveError(null)
    } catch {
      if (
        activeWorkspaceRef.current !== targetWs ||
        loadSeqRef.current !== reqSeq
      ) {
        return
      }
      setBoard(EMPTY_BOARD)
      setBoardSha(null)
    }
  }, [clearPendingSave, wsPath])

  useEffect(() => {
    setSelectedNodeId(null)
    setSelectedEdgeId(null)
    setLivePositions({})
    setLiveSizes({})
    setNotice(null)
    setSaveState("idle")
    setSaveError(null)
    pendingSaveRef.current = null
    onInspectSessionRef.current(null)
    void loadBoard()
    return () => {
      if (saveTimerRef.current) {
        clearTimeout(saveTimerRef.current)
        saveTimerRef.current = null
      }
      const pending = pendingSaveRef.current
      if (pending) {
        pendingSaveRef.current = null
        void hubApi
          .saveWorkspaceBoard({
            workspace: pending.workspace,
            board: pending.board,
            base_sha256: pending.baseSha,
          })
          .catch(() => {})
      }
    }
  }, [loadBoard])

  const persistBoard = useCallback(
    async (
      nextBoard: WorkspaceBoard,
      overrideSha?: string | null,
      targetWs = wsPath,
    ) => {
      clearPendingSave()
      setSaveState("pending")
      setSaveError(null)
      try {
        const res = await hubApi.saveWorkspaceBoard({
          workspace: targetWs,
          board: nextBoard,
          base_sha256:
            overrideSha !== undefined ? overrideSha : boardShaRef.current,
        })
        if (activeWorkspaceRef.current !== targetWs) return
        if (!res.ok) {
          setConflictBoard({
            board: res.conflict.board,
            sha256: res.conflict.sha256 ?? null,
          })
          setSaveState("error")
          setSaveError("Board changed on disk. Reload or overwrite.")
          return
        }
        setBoardSha(res.data.sha256 ?? null)
        setConflictBoard(null)
        setSaveState("saved")
        setSaveError(null)
      } catch (e) {
        if (activeWorkspaceRef.current !== targetWs) return
        const message =
          e instanceof Error ? e.message : "Failed to save workflow board"
        setSaveState("error")
        setSaveError(message)
        onError(message)
      }
    },
    [clearPendingSave, onError, wsPath],
  )

  const scheduleBoardSave = useCallback(
    (updater: WorkspaceBoard | ((prev: WorkspaceBoard) => WorkspaceBoard)) => {
      const nextBoard =
        typeof updater === "function" ? updater(boardRef.current) : updater
      boardRef.current = nextBoard
      setBoard(nextBoard)
      const targetWs = wsPath
      pendingSaveRef.current = {
        workspace: targetWs,
        board: nextBoard,
        baseSha: boardShaRef.current,
      }
      setSaveState("pending")
      if (saveTimerRef.current) clearTimeout(saveTimerRef.current)
      saveTimerRef.current = setTimeout(() => {
        saveTimerRef.current = null
        const pending = pendingSaveRef.current
        if (!pending) return
        pendingSaveRef.current = null
        void persistBoard(pending.board, pending.baseSha, pending.workspace)
      }, 600)
    },
    [persistBoard, wsPath],
  )

  useEffect(() => {
    if (saveState !== "pending") return
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault()
    }
    window.addEventListener("beforeunload", onBeforeUnload)
    return () => window.removeEventListener("beforeunload", onBeforeUnload)
  }, [saveState])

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
        tasks,
        inbox,
        permissionRequests,
        envRequests,
        catalog,
        activitiesByAgent,
        expandedSubagentOwners,
        showAllSubagents,
      }),
    [
      activitiesByAgent,
      agents,
      catalog,
      envRequests,
      expandedSubagentOwners,
      inbox,
      permissionRequests,
      runs,
      showAllSubagents,
      tasks,
      wsPath,
    ],
  )

  const handleToggleWorkerSubagents = useCallback(
    (agentId: string) => {
      if (showAllSubagents) {
        setShowAllSubagents(false)
        setExpandedSubagentOwners(
          new Set(
            graph.nodes
              .filter(
                (n) =>
                  (n.kind === "orchestrator" || n.kind === "worker") &&
                  n.subagentCount > 0 &&
                  n.agentId &&
                  n.agentId !== agentId,
              )
              .map((n) => n.agentId as string),
          ),
        )
        return
      }
      const willExpand = !expandedSubagentOwners.has(agentId)
      if (
        willExpand &&
        boardRef.current.collapsed_lanes.includes("subagents")
      ) {
        scheduleBoardSave((prev) => ({
          ...prev,
          collapsed_lanes: prev.collapsed_lanes.filter(
            (id) => id !== "subagents",
          ),
        }))
      }
      setExpandedSubagentOwners((prev) => {
        const next = new Set(prev)
        if (next.has(agentId)) {
          next.delete(agentId)
        } else {
          next.add(agentId)
        }
        return next
      })
    },
    [expandedSubagentOwners, graph.nodes, scheduleBoardSave, showAllSubagents],
  )

  const handleOpenWorkerSetup = useCallback(
    (agentId: string) => {
      const target = wsAgents.find((a) => a.id === agentId)
      if (!target) return
      setSelectedNodeId(agentNodeId(target.name))
      setSelectedEdgeId(null)
      setInspectorTabRequest((prev) => ({ tab: "setup", seq: prev.seq + 1 }))
    },
    [wsAgents],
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

  const handleNoteResize = useCallback(
    (id: string, w: number, h: number) => {
      scheduleBoardSave({
        ...board,
        notes: board.notes.map((n) => (n.id === id ? { ...n, w, h } : n)),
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

  const handleGroupResize = useCallback(
    (id: string, w: number, h: number) => {
      scheduleBoardSave({
        ...board,
        groups: board.groups.map((g) => (g.id === id ? { ...g, w, h } : g)),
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

  const handleSetEnv = useCallback(
    async (req: {
      key: string
      value: string
      description: string
      is_secret: boolean
    }) => {
      try {
        await hubApi.setWorkspaceEnv({
          workspace: wsPath,
          key: req.key,
          value: req.value,
          description: req.description,
          is_secret: req.is_secret,
        })
        const nextCatalog = await hubApi.fetchWorkspaceCatalog(wsPath)
        onCatalogUpdated(nextCatalog)
        onRefresh()
      } catch (e) {
        onError(e instanceof Error ? e.message : "Failed to save env variable")
        throw e
      }
    },
    [onCatalogUpdated, onError, onRefresh, wsPath],
  )

  const layout = useMemo(() => {
    const collapsed = new Set(board.collapsed_lanes)
    return computeOrgBoardLayout(
      graph.nodes,
      graph.edges,
      board.nodes as Record<string, BoardNodePosition>,
      { collapsedLanes: collapsed },
    )
  }, [board.collapsed_lanes, board.nodes, graph.edges, graph.nodes])

  const toggleLane = useCallback(
    (lane: string) => {
      const current = boardRef.current
      const collapsing = !current.collapsed_lanes.includes(lane)
      const nextCollapsed = collapsing
        ? [...current.collapsed_lanes, lane]
        : current.collapsed_lanes.filter((id) => id !== lane)
      if (collapsing) {
        const nextSet = new Set(nextCollapsed)
        const nextLayout = computeOrgBoardLayout(
          graph.nodes,
          graph.edges,
          current.nodes as Record<string, BoardNodePosition>,
          { collapsedLanes: nextSet },
        )
        const nextIds = new Set(nextLayout.visibleNodes.map((n) => n.id))
        if (
          selectedNodeId &&
          !selectedNodeId.startsWith("note:") &&
          !selectedNodeId.startsWith("group:") &&
          selectedNodeId !== WORKSPACE_ENV_NOTE_NODE_ID &&
          !nextIds.has(selectedNodeId)
        ) {
          setSelectedNodeId(null)
          onInspectSession(null)
        }
        if (selectedEdgeId) {
          const edge = graph.edges.find((e) => e.id === selectedEdgeId)
          if (!edge || !nextIds.has(edge.source) || !nextIds.has(edge.target)) {
            setSelectedEdgeId(null)
          }
        }
      }
      scheduleBoardSave((prev) => ({
        ...prev,
        collapsed_lanes: prev.collapsed_lanes.includes(lane)
          ? prev.collapsed_lanes.filter((id) => id !== lane)
          : [...prev.collapsed_lanes, lane],
      }))
    },
    [
      graph.edges,
      graph.nodes,
      onInspectSession,
      scheduleBoardSave,
      selectedEdgeId,
      selectedNodeId,
    ],
  )

  const canvasNodes = useMemo<BoardCanvasNode[]>(() => {
    const groupNodes: GroupFrameFlowNode[] = board.groups.map((g) => {
      const id = `group:${g.id}`
      const size = liveSizes[id]
      return {
        id,
        type: "boardGroup",
        position: livePositions[id] ?? { x: g.x, y: g.y },
        zIndex: -1,
        selected: selectedNodeId === id,
        data: {
          group: size ? { ...g, w: size.w, h: size.h } : g,
          onRename: handleGroupRename,
          onCycleColor: handleGroupColor,
          onResize: handleGroupResize,
          onDelete: handleGroupDelete,
        },
      }
    })

    const itemNodes: FlowCardNode[] = layout.visibleNodes.map((item) => ({
      id: item.id,
      type: "flowCard",
      position: livePositions[item.id] ??
        layout.positions[item.id] ?? { x: 0, y: 0 },
      selected: selectedNodeId === item.id,
      data: {
        item,
        costTint,
        onToggleSubagents: handleToggleWorkerSubagents,
        onOpenSetup: handleOpenWorkerSetup,
      },
    }))

    const noteNodes: StickyNoteFlowNode[] = board.notes.map((note) => {
      const id = `note:${note.id}`
      const size = liveSizes[id]
      return {
        id,
        type: "stickyNote",
        position: livePositions[id] ?? { x: note.x, y: note.y },
        selected: selectedNodeId === id,
        data: {
          note: size ? { ...note, w: size.w, h: size.h } : note,
          onChangeText: handleNoteText,
          onCycleColor: handleNoteColor,
          onResize: handleNoteResize,
          onDelete: handleNoteDelete,
        },
      }
    })

    const envNotes: EnvNoteFlowNode[] = showEnvNote
      ? [
          {
            id: WORKSPACE_ENV_NOTE_NODE_ID,
            type: "envNote",
            position:
              livePositions[WORKSPACE_ENV_NOTE_NODE_ID] ??
              board.nodes[WORKSPACE_ENV_NOTE_NODE_ID] ??
              DEFAULT_ENV_NOTE_POSITION,
            selected: selectedNodeId === WORKSPACE_ENV_NOTE_NODE_ID,
            data: {
              workspace: wsPath,
              envVars: catalog?.env_vars ?? [],
              envRequests: envRequests.filter((e) => e.workspace === wsPath),
              width: liveSizes[WORKSPACE_ENV_NOTE_NODE_ID]?.w ?? 260,
              height: liveSizes[WORKSPACE_ENV_NOTE_NODE_ID]?.h ?? 170,
              onSetEnv: handleSetEnv,
              onOpenSettings: onOpenWorkspaceSettings,
              onResizeEnd: (w, h) =>
                setLiveSizes((prev) => ({
                  ...prev,
                  [WORKSPACE_ENV_NOTE_NODE_ID]: { w, h },
                })),
            },
          },
        ]
      : []

    return [...groupNodes, ...envNotes, ...itemNodes, ...noteNodes]
  }, [
    board.groups,
    board.nodes,
    board.notes,
    catalog?.env_vars,
    costTint,
    envRequests,
    handleGroupColor,
    handleGroupDelete,
    handleGroupRename,
    handleGroupResize,
    handleNoteColor,
    handleNoteDelete,
    handleNoteResize,
    handleNoteText,
    handleOpenWorkerSetup,
    handleSetEnv,
    handleToggleWorkerSubagents,
    layout.positions,
    layout.visibleNodes,
    livePositions,
    liveSizes,
    onOpenWorkspaceSettings,
    selectedNodeId,
    showEnvNote,
    wsPath,
  ])

  const visibleIds = useMemo(
    () => new Set(layout.visibleNodes.map((n) => n.id)),
    [layout.visibleNodes],
  )

  const handleSelectEdge = useCallback(
    (edgeId: string) => {
      setSelectedEdgeId(edgeId)
      setSelectedNodeId(null)
      onInspectSession(null)
    },
    [onInspectSession],
  )

  const canvasEdges = useMemo<AnnotatedFlowEdge[]>(() => {
    return graph.edges
      .filter((e) => visibleIds.has(e.source) && visibleIds.has(e.target))
      .map((edge) => {
        const strokeVar =
          edge.status === "error"
            ? "var(--m-error)"
            : edge.status === "warning"
              ? "var(--m-warning)"
              : edge.status === "disabled"
                ? "var(--m-faint)"
                : edge.bubbleKind !== "idle"
                  ? "var(--m-accent)"
                  : "var(--m-border)"
        const marker = {
          type: MarkerType.ArrowClosed,
          color: strokeVar,
          width: 16,
          height: 16,
        }
        return {
          id: edge.id,
          type: "annotated",
          source: edge.source,
          target: edge.target,
          sourceHandle: edge.sourceHandle,
          targetHandle: edge.targetHandle,
          animated: edge.animated,
          deletable: edge.deletable,
          selected: selectedEdgeId === edge.id,
          markerEnd: edge.direction === "forward" ? marker : undefined,
          markerStart: edge.direction === "reverse" ? marker : undefined,
          style: {
            stroke: strokeVar,
            strokeWidth: selectedEdgeId === edge.id ? 2.5 : 1.75,
          },
          data: {
            fromLabel: edge.fromLabel,
            toLabel: edge.toLabel,
            direction: edge.direction,
            bubbleKind: edge.bubbleKind,
            bubbleText: edge.bubbleText,
            onSelectEdge: handleSelectEdge,
          },
        }
      })
  }, [graph.edges, handleSelectEdge, selectedEdgeId, visibleIds])

  const handleSetSubagentPermission = useCallback(
    async (
      agentId: string,
      agentType: string,
      permission: HubPermissionLevel | null,
    ) => {
      const target = wsAgents.find((a) => a.id === agentId)
      if (!target) return
      setBusy(true)
      setNotice(null)
      try {
        const nextCaps = patchSubagentCapability(
          target.capabilities,
          agentType,
          permission,
        )
        await hubApi.updateHubAgent(target.id, { capabilities: nextCaps })
        onRefresh()
      } catch (e) {
        onError(
          e instanceof Error ? e.message : "Failed to update subagent grant",
        )
      } finally {
        setBusy(false)
      }
    },
    [onError, onRefresh, wsAgents],
  )

  const handleConnect = useCallback(
    (conn: Connection) => {
      if (!conn.source || !conn.target) return
      const plan = validateFlowConnection(graph, conn.source, conn.target)
      if (!plan.valid) {
        setNotice({ tone: "error", text: plan.reason })
        return
      }
      void handleSetSubagentPermission(plan.agentId, plan.agentType, "allow")
      setNotice({
        tone: "info",
        text: `Connected ${plan.agentName} → ${plan.agentType} (allow).`,
      })
    },
    [graph, handleSetSubagentPermission],
  )

  const handleEdgesDelete = useCallback(
    (deleted: Edge[]) => {
      for (const edge of deleted) {
        const flowEdge = graph.edges.find((e) => e.id === edge.id)
        if (flowEdge?.deletable && flowEdge.agentId && flowEdge.resourceKey) {
          void handleSetSubagentPermission(
            flowEdge.agentId,
            flowEdge.resourceKey,
            null,
          )
          setSelectedEdgeId(null)
        }
      }
    },
    [graph.edges, handleSetSubagentPermission],
  )

  const handleNodesChange = useCallback<OnNodesChange<BoardCanvasNode>>(
    (changes) => {
      const posUpdates: Record<string, BoardNodePosition> = {}
      let hasPos = false
      for (const change of changes.getByType("position")) {
        if (change.position) {
          posUpdates[change.id] = change.position
          hasPos = true
        }
      }
      if (hasPos) {
        setLivePositions((prev) => ({ ...prev, ...posUpdates }))
      }
    },
    [],
  )

  const handleNodeDragStop = useCallback(
    (_event: unknown, node: Node) => {
      setLivePositions((prev) => {
        if (!(node.id in prev)) return prev
        const next = { ...prev }
        delete next[node.id]
        return next
      })
      if (node.id === WORKSPACE_ENV_NOTE_NODE_ID) {
        scheduleBoardSave({
          ...board,
          nodes: {
            ...board.nodes,
            [WORKSPACE_ENV_NOTE_NODE_ID]: {
              x: node.position.x,
              y: node.position.y,
            },
          },
        })
        return
      }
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
    setLivePositions({})
    const tidied = computeOrgBoardLayout(
      graph.nodes,
      graph.edges,
      {},
      {
        forceTidy: true,
      },
    )
    scheduleBoardSave({
      ...board,
      nodes: {
        ...tidied.positions,
        [WORKSPACE_ENV_NOTE_NODE_ID]: DEFAULT_ENV_NOTE_POSITION,
      },
    })
  }

  function handleAddNote() {
    const idx = board.notes.length + 1
    const nextNote: BoardNote = {
      id: `note-${Date.now().toString(36)}`,
      text: "",
      x: 40 + (idx % 4) * 32,
      y: 260 + (idx % 3) * 32,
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
      title: `Team ${idx}`,
      x: 300,
      y: 180 + idx * 24,
      w: 440,
      h: 240,
      color: "neutral",
    }
    scheduleBoardSave({
      ...board,
      groups: [...board.groups, nextGroup],
    })
  }

  const selectedNode = useMemo(
    () => layout.visibleNodes.find((n) => n.id === selectedNodeId) ?? null,
    [layout.visibleNodes, selectedNodeId],
  )
  const selectedEdge = useMemo(
    () =>
      graph.edges.find(
        (e) =>
          e.id === selectedEdgeId &&
          visibleIds.has(e.source) &&
          visibleIds.has(e.target),
      ) ?? null,
    [graph.edges, selectedEdgeId, visibleIds],
  )

  const laneStats = useMemo(() => {
    const build = (lane: FlowLane) => {
      const nodes = graph.nodes.filter((node) => node.lane === lane)
      return {
        lane,
        count: nodes.length,
        running: nodes.filter((node) => node.status === "running").length,
        blocked: nodes.filter((node) => node.status === "blocked").length,
      }
    }
    return [build("manager"), build("workers"), build("subagents")]
  }, [graph.nodes])

  const boardStats = useMemo(() => {
    const workers = graph.nodes.filter((node) => node.kind === "worker")
    const running = graph.nodes.filter((node) => node.status === "running")
    const blocked = graph.nodes.filter((node) => node.status === "blocked")
    const openTasks = workers.reduce((sum, n) => sum + n.ongoingTaskCount, 0)
    const doneTasks = workers.reduce((sum, n) => sum + n.doneTaskCount, 0)
    const spend = graph.nodes.reduce((sum, n) => sum + n.costUsd, 0)
    return { running, blocked, openTasks, doneTasks, spend }
  }, [graph.nodes])

  useEffect(() => {
    if (!diagnoseOpen) return
    const timer = window.setInterval(() => setDiagnoseNow(Date.now()), 15_000)
    return () => window.clearInterval(timer)
  }, [diagnoseOpen])

  const workspaceDiagnose = useMemo(
    () =>
      diagnoseWorkspace({
        agents,
        runs,
        tasks,
        workspace: wsPath,
        budgetUsd: catalog?.max_cost_usd ?? null,
        budgetWindow: catalog?.cost_window ?? "lifetime",
        nowMs: diagnoseNow,
      }),
    [
      agents,
      runs,
      tasks,
      wsPath,
      catalog?.max_cost_usd,
      catalog?.cost_window,
      diagnoseNow,
    ],
  )

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <ToolbarBar
        ariaLabel="Board toolbar"
        left={
          <>
            <FlowNodePalette
              templates={templates}
              onAddWorker={(tpl) => onOpenAgentForm(undefined, tpl)}
              onAddNote={handleAddNote}
              onAddGroup={handleAddGroup}
              onOpenWorkspaceSettings={onOpenWorkspaceSettings}
            />
            <StatStrip
              ariaLabel="Board status"
              items={[
                {
                  id: "running",
                  label: "running",
                  value: boardStats.running.length,
                  tone: boardStats.running.length > 0 ? "info" : "neutral",
                },
                {
                  id: "blocked",
                  label: "blocked",
                  value: boardStats.blocked.length,
                  tone: boardStats.blocked.length > 0 ? "warning" : "neutral",
                },
                {
                  id: "open",
                  label: "open tasks",
                  value: boardStats.openTasks,
                },
                {
                  id: "done",
                  label: "done tasks",
                  value: boardStats.doneTasks,
                  tone: boardStats.doneTasks > 0 ? "success" : "neutral",
                },
                {
                  id: "spend",
                  label: "spend",
                  value: `$${boardStats.spend.toFixed(2)}`,
                  tone: boardStats.spend >= 1 ? "warning" : "neutral",
                },
              ]}
            />
            {saveState !== "idle" && (
              <Pending
                status={
                  saveState === "pending"
                    ? "pending"
                    : saveState === "saved"
                      ? "ok"
                      : "error"
                }
                label={
                  saveState === "pending"
                    ? "Saving…"
                    : saveState === "saved"
                      ? "Saved"
                      : (saveError ?? "Save failed")
                }
              />
            )}
          </>
        }
        right={
          <>
            <div
              role="group"
              aria-label="Board lanes"
              className="flex flex-wrap items-center gap-1"
            >
              {laneStats.map((lane) => {
                const collapsed = board.collapsed_lanes.includes(lane.lane)
                return (
                  <Button
                    key={lane.lane}
                    type="button"
                    size="xs"
                    variant={collapsed ? "outline" : "secondary"}
                    aria-pressed={!collapsed}
                    aria-label={`${lane.lane} lane: ${lane.count} nodes. ${collapsed ? "Show" : "Hide"} lane`}
                    disabled={lane.count === 0}
                    onClick={() => toggleLane(lane.lane)}
                  >
                    <span className="capitalize">{lane.lane}</span>
                    <span className="font-mono tabular-nums">{lane.count}</span>
                    {lane.running > 0 && (
                      <span className="text-info font-mono tabular-nums">
                        {lane.running}▶
                      </span>
                    )}
                  </Button>
                )
              })}
            </div>

            <Button
              type="button"
              size="xs"
              variant={diagnoseOpen ? "default" : "outline"}
              aria-expanded={diagnoseOpen}
              onClick={() => {
                setDiagnoseNow(Date.now())
                setDiagnoseOpen((v) => !v)
              }}
            >
              <span>Diagnose</span>
            </Button>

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

            <DropdownMenu>
              <DropdownMenuTrigger
                render={
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    className="gap-1"
                  >
                    <HugeiconsIcon
                      icon={SlidersHorizontalIcon}
                      strokeWidth={2}
                      className="size-3"
                      aria-hidden="true"
                    />
                    <span>View</span>
                    <HugeiconsIcon
                      icon={ArrowDown01Icon}
                      strokeWidth={2}
                      className="size-3"
                      aria-hidden="true"
                    />
                  </Button>
                }
              />
              <DropdownMenuContent align="end" className="w-48">
                <DropdownMenuItem onClick={() => void reactFlow.fitView({ padding: 0.16 })}>
                  Fit canvas
                </DropdownMenuItem>
                <DropdownMenuItem onClick={handleTidyLayout}>
                  Tidy layout
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem
                  onClick={() => {
                    const next = !showAllSubagents
                    setShowAllSubagents(next)
                    if (next && board.collapsed_lanes.includes("subagents")) {
                      scheduleBoardSave((prev) => ({
                        ...prev,
                        collapsed_lanes: prev.collapsed_lanes.filter(
                          (id) => id !== "subagents",
                        ),
                      }))
                    } else if (!next) {
                      setExpandedSubagentOwners(new Set())
                    }
                  }}
                >
                  <span>Show subagents</span>
                  {showAllSubagents && (
                    <HugeiconsIcon
                      icon={Tick02Icon}
                      strokeWidth={2}
                      className="text-primary ml-auto size-3.5"
                      aria-hidden="true"
                    />
                  )}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => setShowEnvNote((v) => !v)}>
                  <span>Env note</span>
                  {showEnvNote && (
                    <HugeiconsIcon
                      icon={Tick02Icon}
                      strokeWidth={2}
                      className="text-primary ml-auto size-3.5"
                      aria-hidden="true"
                    />
                  )}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => setCostTint((v) => !v)}>
                  <span>Cost badges</span>
                  {costTint && (
                    <HugeiconsIcon
                      icon={Tick02Icon}
                      strokeWidth={2}
                      className="text-primary ml-auto size-3.5"
                      aria-hidden="true"
                    />
                  )}
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>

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
          </>
        }
      />

      {diagnoseOpen && (
        <div
          role="region"
          aria-label="Workspace diagnose"
          className="border-hairline grid grid-cols-2 gap-x-6 gap-y-1 border-b px-3 py-2 text-xs md:grid-cols-3"
        >
          {workspaceDiagnose.totalRuns === 0 ? (
            <p className="text-muted-foreground text-2xs col-span-full">
              No runs yet.
            </p>
          ) : (
            <>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Spend</span>
                <span className="font-mono tabular-nums">
                  ${workspaceDiagnose.spendUsd.toFixed(2)}
                </span>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Budget</span>
                <span className="font-mono tabular-nums">
                  {workspaceDiagnose.budgetUsd != null
                    ? workspaceDiagnose.budgetSpendUsd != null
                      ? `$${workspaceDiagnose.budgetSpendUsd.toFixed(2)} / $${workspaceDiagnose.budgetUsd.toFixed(2)} (${workspaceDiagnose.budgetWindow})${workspaceDiagnose.budgetPercent != null ? ` · ${workspaceDiagnose.budgetPercent}%` : ""}`
                      : `$${workspaceDiagnose.budgetUsd.toFixed(2)} (${workspaceDiagnose.budgetWindow})`
                    : "—"}
                </span>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Runs</span>
                <span className="font-mono tabular-nums">
                  {Object.entries(workspaceDiagnose.runsByState)
                    .sort(([a], [b]) => a.localeCompare(b))
                    .map(([state, count]) => `${state} ${count}`)
                    .join(" · ") || "—"}
                </span>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Tasks</span>
                <span className="font-mono tabular-nums">
                  {workspaceDiagnose.openTasks} open ·{" "}
                  {workspaceDiagnose.blockedTasks} blocked ·{" "}
                  {workspaceDiagnose.doneTasks} done
                </span>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Top spender</span>
                <span className="font-mono tabular-nums">
                  {workspaceDiagnose.topSpender
                    ? `${workspaceDiagnose.topSpender.agentName} ${formatCostUsd(workspaceDiagnose.topSpender.costUsd)}`
                    : "—"}
                </span>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Priciest run</span>
                <span className="font-mono tabular-nums">
                  {workspaceDiagnose.priciestRun
                    ? `${workspaceDiagnose.priciestRun.agentName} ${formatCostUsd(workspaceDiagnose.priciestRun.costUsd)}`
                    : "—"}
                </span>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-muted-foreground">Unpriced runs</span>
                <span className="font-mono tabular-nums">
                  {workspaceDiagnose.unpricedRuns}
                </span>
              </div>
            </>
          )}
        </div>
      )}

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
            envVars={catalog?.env_vars ?? []}
            selectedNodeId={selectedNodeId}
            selectedEdgeId={selectedEdgeId}
            collapsedLanes={new Set(board.collapsed_lanes as FlowLane[])}
            onToggleLane={(lane) => toggleLane(lane)}
            onSelectNode={(id) => {
              setSelectedNodeId(id)
              setSelectedEdgeId(null)
              setInspectorTabRequest((prev) => ({
                tab: "live",
                seq: prev.seq + 1,
              }))
            }}
            onSelectEdge={(id) => {
              setSelectedEdgeId(id)
              setSelectedNodeId(null)
            }}
            onOpenChat={onOpenChat}
            onOpenWorkspaceSettings={onOpenWorkspaceSettings}
          />
        ) : (
          <div className="min-w-0 flex-1">
            <ReactFlow
              nodes={canvasNodes}
              edges={canvasEdges}
              nodeTypes={NODE_TYPES}
              edgeTypes={EDGE_TYPES}
              fitView
              aria-label="Workflow board"
              onNodesChange={handleNodesChange}
              onConnect={handleConnect}
              onEdgesDelete={handleEdgesDelete}
              onNodeDragStop={handleNodeDragStop}
              onNodeClick={(_e, node) => {
                setSelectedNodeId(node.id)
                setSelectedEdgeId(null)
                setInspectorTabRequest((prev) => ({
                  tab: "live",
                  seq: prev.seq + 1,
                }))
              }}
              onEdgeClick={(_e, edge) => {
                setSelectedEdgeId(edge.id)
                setSelectedNodeId(null)
              }}
              onPaneClick={() => {
                setSelectedNodeId(null)
                setSelectedEdgeId(null)
                onInspectSession(null)
              }}
            >
              <Background gap={22} size={1} />
              <Controls />
              <MiniMap pannable zoomable />
            </ReactFlow>
          </div>
        )}

        <FlowInspector
          workspace={wsPath}
          workspaceSkills={workspace.discovery.skills}
          tabRequest={inspectorTabRequest}
          graph={graph}
          selectedNode={selectedNode}
          selectedEdge={selectedEdge}
          agents={wsAgents}
          runs={runs}
          tasks={tasks}
          triggers={wsTriggers}
          inbox={inbox}
          permissionRequests={permissionRequests}
          envRequests={envRequests}
          catalog={catalog}
          activitiesByAgent={activitiesByAgent}
          sessionViews={sessionViews}
          threadsByAgent={threadsByAgent}
          busy={busy}
          attention={attention}
          onInspectApproval={onInspectApproval}
          onAnswerQuestion={onAnswerQuestion}
          onClose={() => {
            setSelectedNodeId(null)
            setSelectedEdgeId(null)
            onInspectSession(null)
          }}
          onOpenChat={onOpenChat}
          onOpenSession={onOpenSession}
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
          onRunPrompt={async (agentId, prompt, newThread = false) => {
            setBusy(true)
            try {
              await hubApi.runHubAgent(agentId, { prompt, new_thread: newThread })
              onRefresh()
            } catch (e) {
              onError(
                e instanceof Error ? e.message : "Failed to run agent prompt",
              )
            } finally {
              setBusy(false)
            }
          }}
          onSendSessionPrompt={async (sessionId, prompt) => {
            setBusy(true)
            try {
              await hubApi.submitHubSessionPrompt(sessionId, prompt)
              const ev = await hubApi.fetchHubSessionEvents(sessionId, null, 80)
              onSessionEventsLoaded(ev)
              onRefresh()
            } catch (e) {
              onError(
                e instanceof Error ? e.message : "Failed to send prompt",
              )
            } finally {
              setBusy(false)
            }
          }}
          onSteerRun={async (runId, steer) => {
            setBusy(true)
            try {
              const updated = await hubApi.amendHubRun(runId, {
                steer,
                approval_mode: null,
                max_session_tokens: null,
                max_cost_usd: null,
              })
              const sid =
                updated?.session_id ??
                runs.find((r) => r.id === runId)?.session_id
              if (sid) {
                const resp = await hubApi.fetchHubSessionEvents(sid, null, 100)
                if (resp && Array.isArray(resp.entries)) {
                  onSessionEventsLoaded(resp)
                }
              }
            } catch (e) {
              onError(
                e instanceof Error ? e.message : "Failed to steer active run",
              )
            } finally {
              setBusy(false)
            }
          }}
          onStopRun={async (runId) => {
            setBusy(true)
            try {
              await hubApi.stopHubRun(runId)
              onRefresh()
            } catch (e) {
              onError(e instanceof Error ? e.message : "Failed to stop run")
            } finally {
              setBusy(false)
            }
          }}
          onContinueRun={async (runId) => {
            setBusy(true)
            try {
              await hubApi.continueHubRun(runId, {
                prompt: "Continue from where you left off.",
                inspected: false,
                inspection_note: null,
              })
              onRefresh()
            } catch (e) {
              onError(e instanceof Error ? e.message : "Failed to continue run")
            } finally {
              setBusy(false)
            }
          }}
          onUpsertTask={async (req: UpsertTaskRequest) => {
            setBusy(true)
            try {
              await hubApi.upsertHubTask(req)
              onRefresh()
            } catch (e) {
              onError(e instanceof Error ? e.message : "Failed to save task")
            } finally {
              setBusy(false)
            }
          }}
          onSetSubagentPermission={handleSetSubagentPermission}
          onInspectSession={onInspectSession}
          onSessionEventsLoaded={onSessionEventsLoaded}
          onThreadsLoaded={onThreadsLoaded}
          onOpenOps={onOpenOps}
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
