import type {
  ApprovalModeDto,
  EffortDto,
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
  PromptAttachmentDto,
  ProvidersResponse,
  SessionStatus,
  TranscriptEntryDto,
  WorkerTemplateDto,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import type { ConnectionState, ExpandTarget } from "./transcript-reducer.ts"

import { entryIdOf } from "./digest.ts"

export type HubDisplayMode = "classic" | "board"
export type HubTab = "chat" | "team" | "work" | "triggers" | "ops" | "workspace"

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
  railOpen: boolean
  requestsPanelOpen: boolean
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
  openChatSessions: string[]
  activeChatSessionId: string | null
  draftsBySession: Record<string, string>
  attachmentsBySession: Record<string, PromptAttachmentDto[]>
  activeModal: HubModal | null
  revealedSecret: RevealedSecretBanner | null
  errorBanner: string | null
}

export type HubAction =
  | { type: "setConnection"; connection: ConnectionState }
  | { type: "applyBootstrap"; payload: HubBootstrapPayload }
  | { type: "setWorkspaces"; workspaces: WorkspaceOverviewDto[] }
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
  | { type: "toggleRail"; open?: boolean }
  | { type: "toggleRequestsPanel"; open?: boolean }
  | { type: "openChatSession"; sessionId: string }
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
  | { type: "applyHubEvent"; event: HubSseEvent }

export function createInitialHubState(): HubState {
  return {
    connection: "connecting",
    status: null,
    workspaces: [],
    selectedWorkspace: null,
    displayMode: "classic",
    activeTab: "chat",
    railOpen: true,
    requestsPanelOpen: true,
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
    openChatSessions: [],
    activeChatSessionId: null,
    draftsBySession: {},
    attachmentsBySession: {},
    activeModal: null,
    revealedSecret: null,
    errorBanner: null,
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
    expandedDigests: {},
    expandedTools: {},
    expandedReasoning: {},
    expandedErrors: {},
    expandedSubagents: {},
  }
}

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

function reduceHubEvent(state: HubState, event: HubSseEvent): HubState {
  switch (event.type) {
    case "workspace_updated":
    case "workspace_removed":
    case "workspace_links_updated":
    case "inbox_updated":
    case "session_updated":
      return state
    case "agent_updated":
      return { ...state, agents: upsertById(state.agents, event.data.agent) }
    case "agent_deleted":
      return {
        ...state,
        agents: state.agents.filter((a) => a.id !== event.data.agent_id),
      }
    case "run_updated":
      return { ...state, runs: upsertById(state.runs, event.data.run) }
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
      return {
        ...state,
        status: payload.status ?? state.status,
        workspaces: payload.workspaces,
        selectedWorkspace: hasSelected
          ? state.selectedWorkspace
          : (payload.workspaces[0]?.workspace ?? null),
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
    case "setAgentThreads":
      return {
        ...state,
        threadsByAgent: {
          ...state.threadsByAgent,
          [action.agentId]: action.threads,
        },
      }
    case "applySessionEvents": {
      const { response, mode } = action
      const prev =
        state.sessionViews[response.session_id] ??
        createEmptySessionView(response.session_id)
      const entries =
        mode === "prepend"
          ? mergePrependedEntries(response.entries, prev.entries)
          : response.entries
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
            hasMore: response.has_more,
            nextBefore: response.next_before ?? null,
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
    case "selectWorkspace":
      return { ...state, selectedWorkspace: action.workspace }
    case "setDisplayMode":
      return { ...state, displayMode: action.mode }
    case "setActiveTab":
      return { ...state, activeTab: action.tab }
    case "toggleRail":
      return { ...state, railOpen: action.open ?? !state.railOpen }
    case "toggleRequestsPanel":
      return {
        ...state,
        requestsPanelOpen: action.open ?? !state.requestsPanelOpen,
      }
    case "openChatSession": {
      const exists = state.openChatSessions.includes(action.sessionId)
      return {
        ...state,
        openChatSessions: exists
          ? state.openChatSessions
          : [...state.openChatSessions, action.sessionId],
        activeChatSessionId: action.sessionId,
      }
    }
    case "closeChatSession": {
      const nextOpen = state.openChatSessions.filter(
        (id) => id !== action.sessionId,
      )
      const nextActive =
        state.activeChatSessionId === action.sessionId
          ? (nextOpen[nextOpen.length - 1] ?? null)
          : state.activeChatSessionId
      return {
        ...state,
        openChatSessions: nextOpen,
        activeChatSessionId: nextActive,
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
    case "applyHubEvent":
      return reduceHubEvent(state, action.event)
  }
}
