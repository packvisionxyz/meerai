import type {
  ApprovalModeDto,
  ContextBreakdownDto,
  EffortDto,
  HubAgentActivityDto,
  HubAgentDto,
  HubEnvRequestDto,
  HubNotificationDto,
  HubPermissionRequestDto,
  HubRunDto,
  HubSessionEventsResponse,
  HubSseEvent,
  HubStatusDto,
  HubTaskDto,
  HubThreadSummaryDto,
  HubTriggerDto,
  HubWorkspaceLinkDto,
  InboxItemDto,
  LoopDto,
  PromptAttachmentDto,
  ProvidersResponse,
  SessionStatus,
  TranscriptEntryDto,
  TurnMetricsDto,
  UsageDto,
  WorkerTemplateDto,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import type { ConnectionState, ExpandTarget } from "./transcript-reducer.ts"

import { entryIdOf } from "./digest.ts"
import {
  type AttentionKind,
  countPendingRequests as countAttentionPending,
} from "./hub-attention.ts"

export type HubDisplayMode = "classic" | "board"
export type HubTab = "chat" | "team" | "work" | "triggers" | "ops" | "workspace"
export type HubWorkTab = "active" | "history"
export type HubChatThreadSelection = "auto" | "new"
export type HubWorkspaceSection =
  | "general"
  | "brain"
  | "integrations"
  | "extensions"
  | "access"

export type HubModal =
  | { kind: "createWorkspace" }
  | { kind: "registerWorkspace" }
  | { kind: "providers"; providerId?: string }
  | {
      kind: "agentForm"
      workspace: string
      agent?: HubAgentDto
      template?: WorkerTemplateDto
    }
  | { kind: "triggerForm"; workspace: string; defaultAgentId?: string }
  | { kind: "trustReview"; workspace: WorkspaceOverviewDto }
  | { kind: "approval"; item: InboxItemDto }
  | { kind: "question"; item: InboxItemDto }
  | { kind: "sessionRecovery"; item: InboxItemDto }
  | { kind: "notifications" }

export interface HubSessionViewState {
  sessionId: string
  live: boolean
  status: SessionStatus
  provider: string | null
  model: string | null
  approvalMode: ApprovalModeDto | null
  effort: EffortDto | null
  temperature: number | null
  entries: TranscriptEntryDto[]
  entriesVersion: number
  streamingText: string
  streamingReasoning: string
  totalEntries: number
  hasMore: boolean
  nextBefore: number | null
  activeTool: string | null
  loopState: LoopDto | null
  usage: UsageDto
  metrics: TurnMetricsDto
  context: ContextBreakdownDto | null
  expandedDigests: Record<string, true>
  expandedTools: Record<string, true>
  expandedReasoning: Record<string, true>
  expandedErrors: Record<string, true>
  expandedSubagents: Record<string, true>
}

export interface RevealedSecretBanner {
  title: string
  url?: string
  token: string
}

export interface HubBootstrapPayload {
  status: HubStatusDto | null
  workspaces: WorkspaceOverviewDto[]
  agents: HubAgentDto[]
  runs: HubRunDto[]
  tasks: HubTaskDto[]
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  workspaceLinks: HubWorkspaceLinkDto[]
  notifications: HubNotificationDto[]
  workerTemplates: WorkerTemplateDto[]
}

export interface HubState {
  connection: ConnectionState
  status: HubStatusDto | null
  workspaces: WorkspaceOverviewDto[]
  selectedWorkspace: string | null
  displayMode: HubDisplayMode
  activeTab: HubTab
  workTab: HubWorkTab
  workspaceSection: HubWorkspaceSection
  railOpen: boolean
  inspectorOpen: boolean
  agents: HubAgentDto[]
  runs: HubRunDto[]
  tasks: HubTaskDto[]
  triggers: HubTriggerDto[]
  inbox: InboxItemDto[]
  permissionRequests: HubPermissionRequestDto[]
  envRequests: HubEnvRequestDto[]
  notifications: HubNotificationDto[]
  workspaceLinks: HubWorkspaceLinkDto[]
  catalogByWorkspace: Record<string, WorkspaceCatalogDto>
  workspaceFilesByWorkspace: Record<string, { files: string[]; dirs: string[] }>
  workerTemplates: WorkerTemplateDto[]
  hubProviders: ProvidersResponse | null
  threadsByAgent: Record<string, HubThreadSummaryDto[]>
  sessionViews: Record<string, HubSessionViewState>
  activitiesByAgent: Record<string, HubAgentActivityDto>
  inspectedSessionId: string | null
  openChatSessions: string[]
  activeChatAgentId: string | null
  activeChatSessionId: string | null
  chatThreadSelection: HubChatThreadSelection
  draftsBySession: Record<string, string>
  attachmentsBySession: Record<string, PromptAttachmentDto[]>
  activeModal: HubModal | null
  revealedSecret: RevealedSecretBanner | null
  errorBanner: string | null
  attentionOpen: boolean
  attentionExpanded: boolean
  diagnoseOpen: boolean
  attentionFilter: AttentionKind | null
  mcpOAuthPending: Record<
    string,
    {
      workspace: string
      server: string
      authorize_url: string
      callback_url: string
      state: string
    }
  >
}

export type HubAction =
  | { type: "setConnection"; connection: ConnectionState }
  | { type: "applyBootstrap"; payload: HubBootstrapPayload }
  | { type: "setWorkspaces"; workspaces: WorkspaceOverviewDto[] }
  | { type: "upsertWorkspace"; workspace: WorkspaceOverviewDto }
  | {
      type: "setWorkspaceCatalog"
      workspace: string
      catalog: WorkspaceCatalogDto
    }
  | {
      type: "setWorkspaceFiles"
      workspace: string
      files: string[]
      dirs: string[]
    }
  | { type: "setWorkspaceLinks"; links: HubWorkspaceLinkDto[] }
  | {
      type: "setInboxBundle"
      inbox: InboxItemDto[]
      permissionRequests: HubPermissionRequestDto[]
      envRequests: HubEnvRequestDto[]
    }
  | { type: "setHubProviders"; providers: ProvidersResponse }
  | { type: "setAgentThreads"; agentId: string; threads: HubThreadSummaryDto[] }
  | { type: "setActivities"; activities: HubAgentActivityDto[] }
  | { type: "setInspectedSessionId"; sessionId: string | null }
  | {
      type: "applySessionEvents"
      response: HubSessionEventsResponse
      mode: "replace" | "prepend"
    }
  | {
      type: "patchSessionConfig"
      sessionId: string
      patch: Partial<{
        provider: string | null
        model: string | null
        approvalMode: ApprovalModeDto | null
        effort: EffortDto | null
        temperature: number | null
      }>
    }
  | {
      type: "toggleSessionExpand"
      sessionId: string
      target: ExpandTarget
      id: string
    }
  | { type: "selectWorkspace"; workspace: string | null }
  | { type: "setDisplayMode"; mode: HubDisplayMode }
  | { type: "setActiveTab"; tab: HubTab }
  | { type: "setWorkTab"; tab: HubWorkTab }
  | { type: "setWorkspaceSection"; section: HubWorkspaceSection }
  | { type: "toggleRail"; open?: boolean }
  | { type: "toggleInspector"; open?: boolean }
  | { type: "selectChatAgent"; agentId: string; sessionId?: string | null }
  | { type: "startNewChatThread"; agentId: string }
  | { type: "openChatSession"; sessionId: string; agentId?: string }
  | { type: "closeChatSession"; sessionId: string }
  | { type: "setDraft"; sessionId: string; text: string }
  | {
      type: "addAttachment"
      sessionId: string
      attachment: PromptAttachmentDto
    }
  | {
      type: "removeAttachment"
      sessionId: string
      attachment: PromptAttachmentDto
    }
  | {
      type: "setAttachments"
      sessionId: string
      attachments: PromptAttachmentDto[]
    }
  | { type: "clearAttachments"; sessionId: string }
  | { type: "openModal"; modal: HubModal }
  | { type: "closeModal" }
  | { type: "setRevealedSecret"; secret: RevealedSecretBanner | null }
  | { type: "setError"; message: string | null }
  | { type: "toggleAttention"; open?: boolean }
  | { type: "toggleAttentionExpanded"; open?: boolean }
  | { type: "toggleDiagnose"; open?: boolean }
  | { type: "setAttentionFilter"; filter: AttentionKind | null }
  | { type: "clearMcpOAuthPending"; workspace: string; server: string }
  | { type: "applyHubEvent"; event: HubSseEvent }

export function countPendingRequests(
  state: Pick<HubState, "inbox" | "permissionRequests" | "envRequests">,
  workspace: string | null,
): number {
  return countAttentionPending(state, workspace)
}

export function createInitialHubState(): HubState {
  return {
    connection: "connecting",
    status: null,
    workspaces: [],
    selectedWorkspace: null,
    displayMode: "classic",
    activeTab: "chat",
    workTab: "active",
    workspaceSection: "general",
    railOpen: true,
    inspectorOpen: true,
    agents: [],
    runs: [],
    tasks: [],
    triggers: [],
    inbox: [],
    permissionRequests: [],
    envRequests: [],
    notifications: [],
    workspaceLinks: [],
    catalogByWorkspace: {},
    workspaceFilesByWorkspace: {},
    workerTemplates: [],
    hubProviders: null,
    threadsByAgent: {},
    sessionViews: {},
    activitiesByAgent: {},
    inspectedSessionId: null,
    openChatSessions: [],
    activeChatAgentId: null,
    activeChatSessionId: null,
    chatThreadSelection: "auto",
    draftsBySession: {},
    attachmentsBySession: {},
    activeModal: null,
    revealedSecret: null,
    errorBanner: null,
    attentionOpen: false,
    attentionExpanded: true,
    diagnoseOpen: false,
    attentionFilter: null,
    mcpOAuthPending: {},
  }
}

function upsertById<T extends { id: string }>(
  items: ReadonlyArray<T>,
  next: T,
): T[] {
  const idx = items.findIndex((item) => item.id === next.id)
  if (idx === -1) return [next, ...items]
  const copy = items.slice()
  copy[idx] = next
  return copy
}

const RUN_STATE_RANK: Record<HubRunDto["state"], number> = {
  queued: 0,
  running: 1,
  parked: 1,
  done: 2,
  failed: 2,
  cancelled: 2,
  interrupted: 2,
}

function upsertRun(
  runs: ReadonlyArray<HubRunDto>,
  next: HubRunDto,
): ReadonlyArray<HubRunDto> {
  const idx = runs.findIndex((item) => item.id === next.id)
  if (idx === -1) return [next, ...runs]
  const existing = runs[idx]!
  if (RUN_STATE_RANK[next.state] < RUN_STATE_RANK[existing.state]) {
    return runs
  }
  const copy = runs.slice()
  copy[idx] = next
  return copy
}

function toggleKey(
  map: Record<string, true>,
  key: string,
): Record<string, true> {
  if (map[key]) {
    const copy = { ...map }
    delete copy[key]
    return copy
  }
  return { ...map, [key]: true }
}

function createEmptySessionView(sessionId: string): HubSessionViewState {
  return {
    sessionId,
    live: false,
    status: "idle",
    provider: null,
    model: null,
    approvalMode: null,
    effort: null,
    temperature: null,
    entries: [],
    entriesVersion: 0,
    streamingText: "",
    streamingReasoning: "",
    totalEntries: 0,
    hasMore: false,
    nextBefore: null,
    activeTool: null,
    loopState: null,
    usage: {},
    metrics: {
      turnCount: 0,
      toolCalls: 0,
      sessionPromptTokens: 0,
      sessionCompletionTokens: 0,
      sessionTotalTokens: 0,
      sessionCachedTokens: 0,
      sessionCacheCreationTokens: 0,
    },
    context: null,
    expandedDigests: {},
    expandedTools: {},
    expandedReasoning: {},
    expandedErrors: {},
    expandedSubagents: {},
  }
}

function appendUnique(list: ReadonlyArray<string>, item: string): string[] {
  return list.includes(item) ? [...list] : [...list, item]
}

function pickDefaultAgentId(
  agents: ReadonlyArray<HubAgentDto>,
  workspace: string | null,
): string | null {
  if (!workspace) return null
  const wsAgents = agents.filter((a) => a.workspace === workspace)
  const orchestrator = wsAgents.find((a) => a.role === "orchestrator")
  if (orchestrator) return orchestrator.id
  const sorted = [...wsAgents].sort((a, b) => a.name.localeCompare(b.name))
  return sorted[0]?.id ?? null
}

function resolveAgentIdForSession(
  threadsByAgent: Record<string, HubThreadSummaryDto[]>,
  runs: ReadonlyArray<HubRunDto>,
  sessionId: string,
): string | null {
  for (const [agentId, threads] of Object.entries(threadsByAgent)) {
    if (threads.some((t) => t.session_id === sessionId)) {
      return agentId
    }
  }
  return runs.find((r) => r.session_id === sessionId)?.agent_id ?? null
}

function resolveLatestSessionIdForAgent(
  threadsByAgent: Record<string, HubThreadSummaryDto[]>,
  runs: ReadonlyArray<HubRunDto>,
  agentId: string,
): string | null {
  const firstThread = threadsByAgent[agentId]?.[0]?.session_id
  if (firstThread) return firstThread
  const agentRuns = runs
    .filter((r) => r.agent_id === agentId)
    .sort((a, b) => b.started_at_ms - a.started_at_ms)
  return agentRuns[0]?.session_id ?? null
}

const MAX_HUB_SESSION_ENTRIES = 500

function mergePrependedEntries(
  older: ReadonlyArray<TranscriptEntryDto>,
  current: ReadonlyArray<TranscriptEntryDto>,
): TranscriptEntryDto[] {
  const seen = new Set(older.map(entryIdOf))
  const out = [...older]
  for (const item of current) {
    if (!seen.has(entryIdOf(item))) {
      out.push(item)
    }
  }
  return out
}

function mergeReplacedEntries(
  prevEntries: ReadonlyArray<TranscriptEntryDto>,
  incomingEntries: ReadonlyArray<TranscriptEntryDto>,
  hasMore: boolean,
  nextBefore: number | null | undefined,
): {
  entries: TranscriptEntryDto[]
  hasMore: boolean
  nextBefore: number | null
} {
  if (!hasMore || prevEntries.length === 0 || incomingEntries.length === 0) {
    return {
      entries: [...incomingEntries],
      hasMore,
      nextBefore: nextBefore ?? null,
    }
  }
  const firstIncomingId = entryIdOf(incomingEntries[0])
  const overlapIdx = prevEntries.findIndex(
    (item) => entryIdOf(item) === firstIncomingId,
  )
  if (overlapIdx <= 0) {
    return {
      entries: [...incomingEntries],
      hasMore,
      nextBefore: nextBefore ?? null,
    }
  }
  const combined = [...prevEntries.slice(0, overlapIdx), ...incomingEntries]
  const trimmedCount = Math.max(0, combined.length - MAX_HUB_SESSION_ENTRIES)
  const entries = trimmedCount > 0 ? combined.slice(trimmedCount) : combined
  const keptPrefix = Math.max(0, overlapIdx - trimmedCount)
  const remainingBefore =
    nextBefore != null ? Math.max(0, nextBefore - keptPrefix) : null
  const mergedHasMore = remainingBefore !== null && remainingBefore > 0
  return {
    entries,
    hasMore: mergedHasMore,
    nextBefore: mergedHasMore ? remainingBefore : null,
  }
}

function reduceHubEvent(state: HubState, event: HubSseEvent): HubState {
  switch (event.type) {
    case "workspace_updated":
    case "workspace_removed":
    case "workspace_links_updated":
    case "inbox_updated":
    case "session_updated":
      return state
    case "agent_activity":
      return {
        ...state,
        activitiesByAgent: {
          ...state.activitiesByAgent,
          [event.data.activity.agent_id]: event.data.activity,
        },
      }
    case "agent_updated":
      return { ...state, agents: upsertById(state.agents, event.data.agent) }
    case "agent_deleted": {
      const remaining = state.agents.filter((a) => a.id !== event.data.agent_id)
      if (state.activeChatAgentId !== event.data.agent_id) {
        return { ...state, agents: remaining }
      }
      const nextAgentId = pickDefaultAgentId(remaining, state.selectedWorkspace)
      const nextSessionId = nextAgentId
        ? resolveLatestSessionIdForAgent(
            state.threadsByAgent,
            state.runs,
            nextAgentId,
          )
        : null
      return {
        ...state,
        agents: remaining,
        activeChatAgentId: nextAgentId,
        activeChatSessionId: nextSessionId,
        chatThreadSelection: "auto",
      }
    }
    case "run_updated": {
      const nextRuns = upsertRun(state.runs, event.data.run)
      return nextRuns === state.runs
        ? state
        : { ...state, runs: nextRuns as HubRunDto[] }
    }
    case "task_updated":
      return { ...state, tasks: upsertById(state.tasks, event.data.task) }
    case "trigger_updated":
      return {
        ...state,
        triggers: upsertById(state.triggers, event.data.trigger),
      }
    case "trigger_deleted":
      return {
        ...state,
        triggers: state.triggers.filter((t) => t.id !== event.data.trigger_id),
      }
    case "notification_added":
      return {
        ...state,
        notifications: upsertById(state.notifications, event.data.notification),
      }
    case "notification_acked":
      return {
        ...state,
        notifications: state.notifications.map((n) =>
          n.id === event.data.id ? { ...n, acknowledged: true } : n,
        ),
      }
    case "notifications_acked":
      return {
        ...state,
        notifications: state.notifications.map((n) =>
          event.data.workspace == null || n.workspace === event.data.workspace
            ? { ...n, acknowledged: true }
            : n,
        ),
      }
    case "notification_dismissed":
      return {
        ...state,
        notifications: state.notifications.filter(
          (n) => n.id !== event.data.id,
        ),
      }
    case "notifications_cleared":
      return {
        ...state,
        notifications: state.notifications.filter((n) => {
          const scopeMatches =
            event.data.workspace == null || n.workspace === event.data.workspace
          if (!scopeMatches) return true
          return event.data.only_acknowledged ? !n.acknowledged : false
        }),
      }
    case "mcp_oauth_pending": {
      const key = `${event.data.workspace}::${event.data.server}`
      return {
        ...state,
        mcpOAuthPending: {
          ...state.mcpOAuthPending,
          [key]: event.data,
        },
      }
    }
    case "mcp_oauth_resolved": {
      const key = `${event.data.workspace}::${event.data.server}`
      if (!(key in state.mcpOAuthPending)) return state
      const next = { ...state.mcpOAuthPending }
      delete next[key]
      return { ...state, mcpOAuthPending: next }
    }
  }
}

export function reduceHubState(state: HubState, action: HubAction): HubState {
  switch (action.type) {
    case "setConnection":
      return { ...state, connection: action.connection }
    case "applyBootstrap": {
      const { payload } = action
      const hasSelected =
        state.selectedWorkspace &&
        payload.workspaces.some((w) => w.workspace === state.selectedWorkspace)
      const selectedWorkspace = hasSelected
        ? state.selectedWorkspace
        : (payload.workspaces[0]?.workspace ?? null)
      const workspaceChanged =
        state.selectedWorkspace !== null &&
        selectedWorkspace !== state.selectedWorkspace
      const wsAgents = selectedWorkspace
        ? payload.agents.filter((a) => a.workspace === selectedWorkspace)
        : []
      const sessionOwner =
        !workspaceChanged && state.activeChatSessionId
          ? resolveAgentIdForSession(
              state.threadsByAgent,
              payload.runs,
              state.activeChatSessionId,
            )
          : null
      const ownerInWs =
        sessionOwner && wsAgents.some((a) => a.id === sessionOwner)
          ? sessionOwner
          : null
      const currentInWs =
        state.activeChatAgentId &&
        wsAgents.some((a) => a.id === state.activeChatAgentId)
          ? state.activeChatAgentId
          : null
      const nextAgentId =
        ownerInWs ??
        currentInWs ??
        pickDefaultAgentId(payload.agents, selectedWorkspace)
      const nextSessionId = workspaceChanged
        ? nextAgentId
          ? resolveLatestSessionIdForAgent(
              state.threadsByAgent,
              payload.runs,
              nextAgentId,
            )
          : null
        : state.activeChatSessionId
      return {
        ...state,
        status: payload.status ?? state.status,
        workspaces: payload.workspaces,
        selectedWorkspace,
        activeChatAgentId: nextAgentId,
        activeChatSessionId: nextSessionId,
        chatThreadSelection: workspaceChanged
          ? "auto"
          : state.chatThreadSelection,
        agents: payload.agents,
        runs: payload.runs,
        tasks: payload.tasks,
        triggers: payload.triggers,
        inbox: payload.inbox,
        permissionRequests: payload.permissionRequests,
        envRequests: payload.envRequests,
        workspaceLinks: payload.workspaceLinks,
        notifications: payload.notifications,
        workerTemplates: payload.workerTemplates,
        errorBanner: null,
      }
    }
    case "setWorkspaces": {
      const hasSelected =
        state.selectedWorkspace &&
        action.workspaces.some((w) => w.workspace === state.selectedWorkspace)
      return {
        ...state,
        workspaces: action.workspaces,
        selectedWorkspace: hasSelected
          ? state.selectedWorkspace
          : (action.workspaces[0]?.workspace ?? null),
      }
    }
    case "upsertWorkspace": {
      const exists = state.workspaces.some(
        (w) => w.workspace === action.workspace.workspace,
      )
      return {
        ...state,
        workspaces: exists
          ? state.workspaces.map((w) =>
              w.workspace === action.workspace.workspace ? action.workspace : w,
            )
          : [...state.workspaces, action.workspace],
      }
    }
    case "setWorkspaceCatalog":
      return {
        ...state,
        catalogByWorkspace: {
          ...state.catalogByWorkspace,
          [action.workspace]: action.catalog,
        },
      }
    case "setWorkspaceFiles":
      return {
        ...state,
        workspaceFilesByWorkspace: {
          ...state.workspaceFilesByWorkspace,
          [action.workspace]: { files: action.files, dirs: action.dirs },
        },
      }
    case "setWorkspaceLinks":
      return { ...state, workspaceLinks: action.links }
    case "setInboxBundle":
      return {
        ...state,
        inbox: action.inbox,
        permissionRequests: action.permissionRequests,
        envRequests: action.envRequests,
      }
    case "setHubProviders":
      return { ...state, hubProviders: action.providers }
    case "setAgentThreads": {
      const threadsByAgent = {
        ...state.threadsByAgent,
        [action.agentId]: action.threads,
      }
      if (
        state.chatThreadSelection !== "new" &&
        state.activeChatAgentId === action.agentId &&
        !state.activeChatSessionId &&
        action.threads[0]
      ) {
        const sid = action.threads[0].session_id
        return {
          ...state,
          threadsByAgent,
          activeChatSessionId: sid,
          openChatSessions: appendUnique(state.openChatSessions, sid),
        }
      }
      if (
        !state.activeChatAgentId &&
        state.activeChatSessionId &&
        action.threads.some((t) => t.session_id === state.activeChatSessionId)
      ) {
        return {
          ...state,
          threadsByAgent,
          activeChatAgentId: action.agentId,
        }
      }
      return {
        ...state,
        threadsByAgent,
      }
    }
    case "setActivities": {
      const next = { ...state.activitiesByAgent }
      for (const act of action.activities) {
        next[act.agent_id] = act
      }
      return { ...state, activitiesByAgent: next }
    }
    case "setInspectedSessionId":
      return state.inspectedSessionId === action.sessionId
        ? state
        : { ...state, inspectedSessionId: action.sessionId }
    case "applySessionEvents": {
      const { response, mode } = action
      const prev =
        state.sessionViews[response.session_id] ??
        createEmptySessionView(response.session_id)
      const replaced =
        mode === "replace"
          ? mergeReplacedEntries(
              prev.entries,
              response.entries,
              response.has_more,
              response.next_before,
            )
          : null
      const entries = replaced
        ? replaced.entries
        : mergePrependedEntries(response.entries, prev.entries)
      const hasMore = replaced ? replaced.hasMore : response.has_more
      const nextBefore = replaced
        ? replaced.nextBefore
        : (response.next_before ?? null)
      return {
        ...state,
        sessionViews: {
          ...state.sessionViews,
          [response.session_id]: {
            ...prev,
            live: response.live,
            status: response.status,
            provider: response.provider ?? prev.provider,
            model: response.model ?? prev.model,
            entries,
            entriesVersion: prev.entriesVersion + 1,
            streamingText: response.streaming_text,
            streamingReasoning: response.streaming_reasoning,
            totalEntries: response.total_entries,
            hasMore,
            nextBefore,
            activeTool:
              mode === "prepend"
                ? response.active_tool !== undefined
                  ? response.active_tool
                  : prev.activeTool
                : (response.active_tool ?? null),
            loopState:
              response.loop_state !== undefined
                ? response.loop_state
                : prev.loopState,
            usage:
              response.usage &&
              (response.usage.estCostUsd != null ||
                response.usage.promptTokens != null ||
                response.usage.completionTokens != null ||
                response.usage.totalTokens != null ||
                response.usage.cachedTokens != null ||
                response.usage.cacheCreationTokens != null)
                ? response.usage
                : prev.usage,
            metrics:
              response.metrics &&
              (response.metrics.sessionTotalTokens > 0 ||
                response.metrics.turnCount > 0)
                ? response.metrics
                : prev.metrics,
            context: response.context != null ? response.context : prev.context,
          },
        },
      }
    }
    case "patchSessionConfig": {
      const prev =
        state.sessionViews[action.sessionId] ??
        createEmptySessionView(action.sessionId)
      return {
        ...state,
        sessionViews: {
          ...state.sessionViews,
          [action.sessionId]: {
            ...prev,
            ...action.patch,
          },
        },
      }
    }
    case "toggleSessionExpand": {
      const prev =
        state.sessionViews[action.sessionId] ??
        createEmptySessionView(action.sessionId)
      let next = prev
      switch (action.target) {
        case "digest":
          next = {
            ...prev,
            expandedDigests: toggleKey(prev.expandedDigests, action.id),
          }
          break
        case "tool":
          next = {
            ...prev,
            expandedTools: toggleKey(prev.expandedTools, action.id),
          }
          break
        case "reasoning":
          next = {
            ...prev,
            expandedReasoning: toggleKey(prev.expandedReasoning, action.id),
          }
          break
        case "error":
          next = {
            ...prev,
            expandedErrors: toggleKey(prev.expandedErrors, action.id),
          }
          break
        case "subagent":
          next = {
            ...prev,
            expandedSubagents: toggleKey(prev.expandedSubagents, action.id),
          }
          break
      }
      return {
        ...state,
        sessionViews: { ...state.sessionViews, [action.sessionId]: next },
      }
    }
    case "selectWorkspace": {
      if (action.workspace === state.selectedWorkspace) {
        return state
      }
      const nextAgentId = pickDefaultAgentId(state.agents, action.workspace)
      const nextSessionId = nextAgentId
        ? resolveLatestSessionIdForAgent(
            state.threadsByAgent,
            state.runs,
            nextAgentId,
          )
        : null
      return {
        ...state,
        selectedWorkspace: action.workspace,
        attentionFilter: null,
        activeChatAgentId: nextAgentId,
        activeChatSessionId: nextSessionId,
        chatThreadSelection: "auto",
        inspectedSessionId: null,
        openChatSessions: nextSessionId
          ? appendUnique(state.openChatSessions, nextSessionId)
          : state.openChatSessions,
      }
    }
    case "setDisplayMode":
      return { ...state, displayMode: action.mode }
    case "setActiveTab":
      return { ...state, activeTab: action.tab }
    case "setWorkTab":
      return { ...state, workTab: action.tab }
    case "setWorkspaceSection":
      return { ...state, workspaceSection: action.section }
    case "toggleRail":
      return { ...state, railOpen: action.open ?? !state.railOpen }
    case "toggleInspector": {
      const open = action.open ?? !state.inspectorOpen
      return {
        ...state,
        inspectorOpen: open,
        attentionOpen: open ? state.attentionOpen : false,
      }
    }
    case "selectChatAgent": {
      const nextSessionId =
        action.sessionId !== undefined
          ? action.sessionId
          : resolveLatestSessionIdForAgent(
              state.threadsByAgent,
              state.runs,
              action.agentId,
            )
      return {
        ...state,
        activeChatAgentId: action.agentId,
        activeChatSessionId: nextSessionId,
        chatThreadSelection: action.sessionId === null ? "new" : "auto",
        openChatSessions: nextSessionId
          ? appendUnique(state.openChatSessions, nextSessionId)
          : state.openChatSessions,
      }
    }
    case "startNewChatThread":
      return {
        ...state,
        activeChatAgentId: action.agentId,
        activeChatSessionId: null,
        chatThreadSelection: "new",
      }
    case "openChatSession": {
      const inferredAgentId =
        action.agentId ??
        resolveAgentIdForSession(
          state.threadsByAgent,
          state.runs,
          action.sessionId,
        )
      return {
        ...state,
        openChatSessions: appendUnique(
          state.openChatSessions,
          action.sessionId,
        ),
        activeChatSessionId: action.sessionId,
        activeChatAgentId: inferredAgentId ?? state.activeChatAgentId,
        chatThreadSelection: "auto",
      }
    }
    case "closeChatSession": {
      const nextOpen = state.openChatSessions.filter(
        (id) => id !== action.sessionId,
      )
      const closedActive = state.activeChatSessionId === action.sessionId
      const nextActive = closedActive
        ? ((state.activeChatAgentId
            ? state.threadsByAgent[state.activeChatAgentId]?.find(
                (t) => t.session_id !== action.sessionId,
              )?.session_id
            : undefined) ?? null)
        : state.activeChatSessionId
      return {
        ...state,
        openChatSessions: nextOpen,
        activeChatSessionId: nextActive,
        chatThreadSelection: closedActive ? "auto" : state.chatThreadSelection,
      }
    }
    case "setDraft":
      return {
        ...state,
        draftsBySession: {
          ...state.draftsBySession,
          [action.sessionId]: action.text,
        },
      }
    case "addAttachment": {
      const prev = state.attachmentsBySession[action.sessionId] ?? []
      if (
        prev.some(
          (item) =>
            item.kind === action.attachment.kind &&
            item.path === action.attachment.path,
        )
      ) {
        return state
      }
      return {
        ...state,
        attachmentsBySession: {
          ...state.attachmentsBySession,
          [action.sessionId]: [...prev, action.attachment],
        },
      }
    }
    case "removeAttachment": {
      const prev = state.attachmentsBySession[action.sessionId] ?? []
      const next = prev.filter(
        (item) =>
          !(
            item.kind === action.attachment.kind &&
            item.path === action.attachment.path
          ),
      )
      if (next.length === prev.length) return state
      return {
        ...state,
        attachmentsBySession: {
          ...state.attachmentsBySession,
          [action.sessionId]: next,
        },
      }
    }
    case "setAttachments":
      return {
        ...state,
        attachmentsBySession: {
          ...state.attachmentsBySession,
          [action.sessionId]: action.attachments,
        },
      }
    case "clearAttachments": {
      if (!(action.sessionId in state.attachmentsBySession)) return state
      const attachmentsBySession = { ...state.attachmentsBySession }
      delete attachmentsBySession[action.sessionId]
      return { ...state, attachmentsBySession }
    }
    case "openModal":
      return { ...state, activeModal: action.modal }
    case "closeModal":
      return { ...state, activeModal: null }
    case "setRevealedSecret":
      return { ...state, revealedSecret: action.secret }
    case "setError":
      return { ...state, errorBanner: action.message }
    case "toggleAttention": {
      const open = action.open ?? !state.attentionOpen
      return {
        ...state,
        attentionOpen: open,
        attentionExpanded: open,
        inspectorOpen: open ? true : state.inspectorOpen,
      }
    }
    case "toggleAttentionExpanded":
      return {
        ...state,
        attentionExpanded: action.open ?? !state.attentionExpanded,
      }
    case "toggleDiagnose":
      return {
        ...state,
        diagnoseOpen: action.open ?? !state.diagnoseOpen,
      }
    case "setAttentionFilter":
      return { ...state, attentionFilter: action.filter }
    case "clearMcpOAuthPending": {
      const key = `${action.workspace}::${action.server}`
      if (!(key in state.mcpOAuthPending)) return state
      const next = { ...state.mcpOAuthPending }
      delete next[key]
      return { ...state, mcpOAuthPending: next }
    }
    case "applyHubEvent":
      return reduceHubEvent(state, action.event)
  }
}
