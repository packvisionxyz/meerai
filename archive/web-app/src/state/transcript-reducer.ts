import type {
  ApprovalRequestDto,
  ContextBreakdownDto,
  FileChangeDto,
  HostInfoDto,
  LoopDto,
  McpServerInfoDto,
  QuestionRequestDto,
  SessionDetailDto,
  SessionSummaryDto,
  SnapshotResponse,
  TranscriptEntryDto,
  TurnActivityDto,
  TurnMetricsDto,
  UsageDto,
  ViewEvent,
} from "@/protocol/generated"

import type { UiEffect } from "./effects.ts"

import { entryIdOf } from "./digest.ts"

export type ConnectionState =
  | "connecting"
  | "connected"
  | "reconnecting"
  | "disconnected"
  | "resyncing"

export interface SessionTabState {
  entries: TranscriptEntryDto[]
  entriesVersion: number
  hydrated: boolean
  streamingItemId: string | null
  streamingText: string
  streamingReasoning: string
  pendingApprovals: ApprovalRequestDto[]
  pendingQuestions: QuestionRequestDto[]
  usage: UsageDto
  metrics: TurnMetricsDto
  context: ContextBreakdownDto | null
  loopState: LoopDto | null
  turnActivity: TurnActivityDto | null
  expandedDigests: Record<string, true>
  expandedTools: Record<string, true>
  expandedReasoning: Record<string, true>
  expandedErrors: Record<string, true>
  expandedSubagents: Record<string, true>
  unread: boolean
}

export interface AgentState {
  activeSessionId: string | null
  sessions: SessionSummaryDto[]
  tabOrder: string[]
  hiddenSessionIds: Record<string, true>
  sessionTabs: Record<string, SessionTabState>
  hostInfo: HostInfoDto | null
  fileChanges: FileChangeDto[]
  lastEventId: number
  connection: ConnectionState
  errorBanner: string | null
  statusNotice: string | null
}

export type ExpandTarget =
  | "digest"
  | "tool"
  | "reasoning"
  | "error"
  | "subagent"

export type AgentAction =
  | { type: "applySnapshot"; snapshot: SnapshotResponse }
  | { type: "applySessionDetail"; detail: SessionDetailDto }
  | { type: "applyViewEvent"; event: ViewEvent; eventId?: number }
  | {
      type: "setConnection"
      connection: ConnectionState
      errorBanner?: string | null
    }
  | { type: "setError"; message: string | null }
  | { type: "selectSession"; sessionId: string }
  | {
      type: "toggleExpand"
      sessionId: string
      target: ExpandTarget
      id: string
    }
  | { type: "updateMcpServers"; servers: McpServerInfoDto[] }
  | { type: "updateFileChanges"; changes: FileChangeDto[] }
  | { type: "setStatusNotice"; message: string | null }
  | { type: "hideSessionTab"; sessionId: string }
  | { type: "unhideSessionTab"; sessionId: string }
  | { type: "reorderTabs"; fromId: string; toId: string }

export interface ReduceResult {
  state: AgentState
  effects: UiEffect[]
}

const EMPTY_USAGE: UsageDto = {}

const EMPTY_METRICS: TurnMetricsDto = {
  turnCount: 0,
  toolCalls: 0,
  sessionPromptTokens: 0,
  sessionCompletionTokens: 0,
  sessionTotalTokens: 0,
  sessionCachedTokens: 0,
  sessionCacheCreationTokens: 0,
}

export function createEmptyTab(): SessionTabState {
  return {
    entries: [],
    entriesVersion: 0,
    hydrated: false,
    streamingItemId: null,
    streamingText: "",
    streamingReasoning: "",
    pendingApprovals: [],
    pendingQuestions: [],
    usage: EMPTY_USAGE,
    metrics: EMPTY_METRICS,
    context: null,
    loopState: null,
    turnActivity: null,
    expandedDigests: {},
    expandedTools: {},
    expandedReasoning: {},
    expandedErrors: {},
    expandedSubagents: {},
    unread: false,
  }
}

export function createInitialAgentState(): AgentState {
  return {
    activeSessionId: null,
    sessions: [],
    tabOrder: [],
    hiddenSessionIds: {},
    sessionTabs: {},
    hostInfo: null,
    fileChanges: [],
    lastEventId: 0,
    connection: "connecting",
    errorBanner: null,
    statusNotice: null,
  }
}

export function activeSessionOf(state: AgentState): SessionSummaryDto | null {
  if (!state.activeSessionId) return null
  return state.sessions.find((s) => s.id === state.activeSessionId) ?? null
}

export function activeTabOf(state: AgentState): SessionTabState | null {
  if (!state.activeSessionId) return null
  return state.sessionTabs[state.activeSessionId] ?? null
}

export function visibleSessionsOf(state: AgentState): SessionSummaryDto[] {
  const byId = new Map(state.sessions.map((s) => [s.id, s]))
  const out: SessionSummaryDto[] = []
  const seen = new Set<string>()
  for (const id of state.tabOrder) {
    if (state.hiddenSessionIds[id]) continue
    const session = byId.get(id)
    if (session) {
      out.push(session)
      seen.add(id)
    }
  }
  for (const session of state.sessions) {
    if (!state.hiddenSessionIds[session.id] && !seen.has(session.id)) {
      out.push(session)
    }
  }
  return out
}

export function windowTitle(state: AgentState): string {
  let conn = ""
  if (state.connection === "disconnected") conn = " [Disconnected]"
  else if (
    state.connection === "reconnecting" ||
    state.connection === "resyncing"
  ) {
    conn = " [Reconnecting]"
  }
  const session = activeSessionOf(state)
  if (!session) return `meerai${conn}`
  const title =
    session.title && session.title.trim().length > 0
      ? session.title
      : session.id
  let status = ""
  if (session.status === "waitingApproval") status = " [Approval]"
  else if (session.status === "waitingQuestion") status = " [Question]"
  else if (session.status === "running") status = " [Running]"
  return `M | ${title}${status}${conn}`
}

function getTab(state: AgentState, sessionId: string): SessionTabState {
  return state.sessionTabs[sessionId] ?? createEmptyTab()
}

function clearStreaming(tab: SessionTabState): SessionTabState {
  if (
    tab.streamingItemId === null &&
    tab.streamingText === "" &&
    tab.streamingReasoning === ""
  ) {
    return tab
  }
  return {
    ...tab,
    streamingItemId: null,
    streamingText: "",
    streamingReasoning: "",
  }
}

function upsertEntry(
  entries: ReadonlyArray<TranscriptEntryDto>,
  entry: TranscriptEntryDto,
): TranscriptEntryDto[] {
  const id = entryIdOf(entry)
  const idx = entries.findIndex((item) => entryIdOf(item) === id)
  if (idx === -1) return [...entries, entry]
  const copy = entries.slice()
  copy[idx] = entry
  return copy
}

function upsertSession(
  sessions: ReadonlyArray<SessionSummaryDto>,
  tabOrder: ReadonlyArray<string>,
  summary: SessionSummaryDto,
): { sessions: SessionSummaryDto[]; tabOrder: string[] } {
  const idx = sessions.findIndex((s) => s.id === summary.id)
  const nextSessions =
    idx === -1
      ? [...sessions, summary]
      : sessions.map((s, i) => (i === idx ? summary : s))
  const nextOrder = tabOrder.includes(summary.id)
    ? [...tabOrder]
    : [...tabOrder, summary.id]
  return { sessions: nextSessions, tabOrder: nextOrder }
}

function syncTabOrder(
  sessions: ReadonlyArray<SessionSummaryDto>,
  tabOrder: ReadonlyArray<string>,
): string[] {
  const liveIds = new Set(sessions.map((s) => s.id))
  const next = tabOrder.filter((id) => liveIds.has(id))
  for (const s of sessions) {
    if (!next.includes(s.id)) next.push(s.id)
  }
  return next
}

function removeKey(
  record: Record<string, true>,
  key: string,
): Record<string, true> {
  if (!(key in record)) return record
  const next = { ...record }
  delete next[key]
  return next
}

function toggleKey(
  record: Record<string, true>,
  key: string,
): Record<string, true> {
  if (record[key]) {
    const next = { ...record }
    delete next[key]
    return next
  }
  return { ...record, [key]: true }
}

function applyDetailToState(
  state: AgentState,
  detail: SessionDetailDto,
): AgentState {
  const id = detail.summary.id
  const { sessions, tabOrder } = upsertSession(
    state.sessions,
    state.tabOrder,
    detail.summary,
  )
  const prevTab = getTab(state, id)
  const isActive = state.activeSessionId === id
  const nextTab: SessionTabState = {
    ...prevTab,
    entries: detail.entries,
    entriesVersion: prevTab.entriesVersion + 1,
    hydrated: true,
    streamingItemId: detail.streamingItemId ?? null,
    streamingText: detail.streamingText,
    streamingReasoning: detail.streamingReasoning,
    pendingApprovals: detail.pendingApprovals,
    pendingQuestions: detail.pendingQuestions,
    usage: detail.usage,
    metrics: detail.metrics,
    context: detail.context ?? null,
    loopState: detail.loopState ?? null,
    turnActivity: detail.turnActivity ?? null,
    unread: isActive ? false : prevTab.unread,
  }
  return {
    ...state,
    sessions,
    tabOrder,
    sessionTabs: {
      ...state.sessionTabs,
      [id]: nextTab,
    },
  }
}

function applySnapshotAction(
  state: AgentState,
  snapshot: SnapshotResponse,
): ReduceResult {
  const sessions = snapshot.sessions
  const tabOrder = syncTabOrder(sessions, state.tabOrder)
  const visibleIds = tabOrder.filter((id) => !state.hiddenSessionIds[id])
  const activeId =
    [snapshot.activeSessionId, state.activeSessionId].find(
      (id) => id && visibleIds.includes(id),
    ) ??
    visibleIds[0] ??
    null

  let nextState: AgentState = {
    ...state,
    connection: "connected",
    lastEventId: snapshot.eventId,
    errorBanner: null,
    fileChanges: snapshot.fileChanges,
    hostInfo: snapshot.hostInfo ?? state.hostInfo,
    sessions,
    tabOrder,
    activeSessionId: activeId,
  }

  if (snapshot.activeSession) {
    nextState = applyDetailToState(nextState, snapshot.activeSession)
  }
  if (activeId !== null && !nextState.sessionTabs[activeId]) {
    nextState = {
      ...nextState,
      sessionTabs: {
        ...nextState.sessionTabs,
        [activeId]: createEmptyTab(),
      },
    }
  }

  return {
    state: nextState,
    effects: [
      { type: "setDocumentTitle", title: windowTitle(nextState) },
      { type: "scrollTranscriptToBottom" },
    ],
  }
}

function reduceViewEvent(
  state: AgentState,
  event: ViewEvent,
  eventId: number | undefined,
  nowMs: number,
): ReduceResult {
  const isDisconnect = event.type === "hostDisconnected"
  const isResync = event.type === "resyncRequired"
  const baseConnection: ConnectionState = isDisconnect
    ? "disconnected"
    : isResync
      ? "resyncing"
      : "connected"
  let nextState: AgentState = {
    ...state,
    lastEventId: eventId ?? state.lastEventId,
    connection: baseConnection,
  }
  const effects: UiEffect[] = []

  switch (event.type) {
    case "sessionOpened": {
      const { session } = event.data
      const { sessions, tabOrder } = upsertSession(
        nextState.sessions,
        nextState.tabOrder,
        session,
      )
      nextState = {
        ...nextState,
        hiddenSessionIds: removeKey(nextState.hiddenSessionIds, session.id),
        sessions,
        tabOrder,
        activeSessionId: nextState.activeSessionId ?? session.id,
      }
      break
    }
    case "sessionUpdated": {
      const { session } = event.data
      const { sessions, tabOrder } = upsertSession(
        nextState.sessions,
        nextState.tabOrder,
        session,
      )
      nextState = { ...nextState, sessions, tabOrder }
      break
    }
    case "sessionActivated": {
      const { sessionId } = event.data
      if (
        !nextState.hiddenSessionIds[sessionId] &&
        nextState.sessions.some((s) => s.id === sessionId)
      ) {
        const tab = getTab(nextState, sessionId)
        nextState = {
          ...nextState,
          activeSessionId: sessionId,
          sessionTabs: {
            ...nextState.sessionTabs,
            [sessionId]: { ...tab, unread: false },
          },
        }
        if (!tab.hydrated) {
          effects.push({ type: "fetchSessionDetail", sessionId })
        }
      }
      break
    }
    case "sessionClosed": {
      const { sessionId, nextActiveSessionId } = event.data
      const sessions = nextState.sessions.filter((s) => s.id !== sessionId)
      const tabOrder = nextState.tabOrder.filter((id) => id !== sessionId)
      const sessionTabs = { ...nextState.sessionTabs }
      delete sessionTabs[sessionId]
      const hiddenSessionIds = removeKey(nextState.hiddenSessionIds, sessionId)
      let activeSessionId = nextState.activeSessionId
      if (activeSessionId === sessionId) {
        const candidate =
          nextActiveSessionId &&
          !hiddenSessionIds[nextActiveSessionId] &&
          sessions.some((s) => s.id === nextActiveSessionId)
            ? nextActiveSessionId
            : (visibleSessionsOf({
                ...nextState,
                sessions,
                tabOrder,
                hiddenSessionIds,
              })[0]?.id ?? null)
        activeSessionId = candidate
      }
      nextState = {
        ...nextState,
        sessions,
        tabOrder,
        sessionTabs,
        hiddenSessionIds,
        activeSessionId,
      }
      break
    }
    case "sessionReset": {
      const { sessionId } = event.data
      const prevTab = getTab(nextState, sessionId)
      const nextTab: SessionTabState = {
        ...clearStreaming(prevTab),
        entries: [],
        entriesVersion: prevTab.entriesVersion + 1,
        pendingApprovals: [],
        pendingQuestions: [],
        usage: EMPTY_USAGE,
        metrics: EMPTY_METRICS,
        turnActivity: null,
      }
      nextState = {
        ...nextState,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "sessionRewound": {
      const { sessionId, turnId, scope, restored, error, entries } = event.data
      const prevTab = getTab(nextState, sessionId)
      const baseEntries = entries ?? prevTab.entries
      const msg = error
        ? `Rewind error: ${error}`
        : `Rewound (${scope}) to ${turnId}; restored ${restored.length} file(s).`
      const sysEntry: TranscriptEntryDto = {
        type: "system",
        data: { id: `local-sys-${baseEntries.length}`, text: msg },
      }
      const nextTab: SessionTabState = {
        ...clearStreaming(prevTab),
        entries: [...baseEntries, sysEntry],
        entriesVersion: prevTab.entriesVersion + 1,
      }
      nextState = {
        ...nextState,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "turnStarted": {
      const { sessionId, turnId, model } = event.data
      const sessions = nextState.sessions.map((s) =>
        s.id === sessionId
          ? {
              ...s,
              status: "running" as const,
              activeTurnId: turnId,
              model: model.length > 0 ? model : s.model,
            }
          : s,
      )
      const prevTab = getTab(nextState, sessionId)
      const nextTab: SessionTabState = {
        ...clearStreaming(prevTab),
        turnActivity: null,
        unread: nextState.activeSessionId !== sessionId ? true : prevTab.unread,
      }
      nextState = {
        ...nextState,
        sessions,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "workspaceChanged": {
      const { path } = event.data
      if (nextState.hostInfo) {
        nextState = {
          ...nextState,
          hostInfo: { ...nextState.hostInfo, workspaceRoot: path },
        }
      }
      break
    }
    case "userPromptSubmitted": {
      const { sessionId, entryId, text, source } = event.data
      const prevTab = getTab(nextState, sessionId)
      if (!prevTab.entries.some((e) => entryIdOf(e) === entryId)) {
        const entry: TranscriptEntryDto = {
          type: "user",
          data: {
            id: entryId,
            turnId: null,
            text,
            atMs: nowMs,
            source: source ?? null,
          },
        }
        nextState = {
          ...nextState,
          sessionTabs: {
            ...nextState.sessionTabs,
            [sessionId]: {
              ...prevTab,
              entries: [...prevTab.entries, entry],
              entriesVersion: prevTab.entriesVersion + 1,
            },
          },
        }
      }
      break
    }
    case "textDelta": {
      const { sessionId, itemId, delta } = event.data
      const prevTab = getTab(nextState, sessionId)
      const sameItem = prevTab.streamingItemId === itemId
      const nextTab: SessionTabState = {
        ...prevTab,
        streamingItemId: itemId,
        streamingText: (sameItem ? prevTab.streamingText : "") + delta,
        streamingReasoning: sameItem ? prevTab.streamingReasoning : "",
        unread: nextState.activeSessionId !== sessionId ? true : prevTab.unread,
      }
      nextState = {
        ...nextState,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "reasoningDelta": {
      const { sessionId, itemId, delta } = event.data
      const prevTab = getTab(nextState, sessionId)
      const sameItem = prevTab.streamingItemId === itemId
      const nextTab: SessionTabState = {
        ...prevTab,
        streamingItemId: itemId,
        streamingText: sameItem ? prevTab.streamingText : "",
        streamingReasoning:
          (sameItem ? prevTab.streamingReasoning : "") + delta,
        unread: nextState.activeSessionId !== sessionId ? true : prevTab.unread,
      }
      nextState = {
        ...nextState,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "streamDiscarded": {
      const { sessionId } = event.data
      const prevTab = nextState.sessionTabs[sessionId]
      if (prevTab) {
        nextState = {
          ...nextState,
          sessionTabs: {
            ...nextState.sessionTabs,
            [sessionId]: clearStreaming(prevTab),
          },
        }
      }
      break
    }
    case "entryCompleted": {
      const { sessionId, entry } = event.data
      const prevTab = getTab(nextState, sessionId)
      const baseTab =
        entry.type === "assistant" ? clearStreaming(prevTab) : prevTab
      const nextTab: SessionTabState = {
        ...baseTab,
        entries: upsertEntry(baseTab.entries, entry),
        entriesVersion: baseTab.entriesVersion + 1,
        unread: nextState.activeSessionId !== sessionId ? true : baseTab.unread,
      }
      nextState = {
        ...nextState,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "entryUpdated": {
      const { sessionId, entry } = event.data
      const prevTab = getTab(nextState, sessionId)
      const nextTab: SessionTabState = {
        ...prevTab,
        entries: upsertEntry(prevTab.entries, entry),
        entriesVersion: prevTab.entriesVersion + 1,
      }
      nextState = {
        ...nextState,
        sessionTabs: { ...nextState.sessionTabs, [sessionId]: nextTab },
      }
      break
    }
    case "approvalRequested": {
      const { sessionId, request } = event.data
      const sessions = nextState.sessions.map((s) =>
        s.id === sessionId ? { ...s, status: "waitingApproval" as const } : s,
      )
      const prevTab = getTab(nextState, sessionId)
      const pendingApprovals = prevTab.pendingApprovals.some(
        (a) => a.requestId === request.requestId,
      )
        ? prevTab.pendingApprovals
        : [...prevTab.pendingApprovals, request]
      nextState = {
        ...nextState,
        sessions,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: {
            ...prevTab,
            pendingApprovals,
            unread:
              nextState.activeSessionId !== sessionId ? true : prevTab.unread,
          },
        },
      }
      break
    }
    case "approvalResolved": {
      const { sessionId, requestId } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: {
            ...prevTab,
            pendingApprovals: prevTab.pendingApprovals.filter(
              (a) => a.requestId !== requestId,
            ),
          },
        },
      }
      break
    }
    case "questionAsked": {
      const { sessionId, request } = event.data
      const sessions = nextState.sessions.map((s) =>
        s.id === sessionId ? { ...s, status: "waitingQuestion" as const } : s,
      )
      const prevTab = getTab(nextState, sessionId)
      const pendingQuestions = prevTab.pendingQuestions.some(
        (q) => q.requestId === request.requestId,
      )
        ? prevTab.pendingQuestions
        : [...prevTab.pendingQuestions, request]
      nextState = {
        ...nextState,
        sessions,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: {
            ...prevTab,
            pendingQuestions,
            unread:
              nextState.activeSessionId !== sessionId ? true : prevTab.unread,
          },
        },
      }
      break
    }
    case "questionResolved": {
      const { sessionId, requestId } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: {
            ...prevTab,
            pendingQuestions: prevTab.pendingQuestions.filter(
              (q) => q.requestId !== requestId,
            ),
          },
        },
      }
      break
    }
    case "usageUpdated": {
      const { sessionId, usage, metrics } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: { ...prevTab, usage, metrics },
        },
      }
      break
    }
    case "contextUpdated": {
      const { sessionId, breakdown } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: { ...prevTab, context: breakdown },
        },
      }
      break
    }
    case "loopUpdated": {
      const { sessionId, state: loopState } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: { ...prevTab, loopState },
        },
      }
      break
    }
    case "turnActivityUpdated": {
      const { sessionId, activity } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: { ...prevTab, turnActivity: activity },
        },
      }
      break
    }
    case "turnCompleted": {
      const { sessionId } = event.data
      const sessions = nextState.sessions.map((s) =>
        s.id === sessionId
          ? {
              ...s,
              status: "idle" as const,
              activeTurnId: null,
              activeTool: null,
            }
          : s,
      )
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        sessions,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: {
            ...clearStreaming(prevTab),
            unread:
              nextState.activeSessionId !== sessionId ? true : prevTab.unread,
          },
        },
      }
      effects.push({ type: "drainSessionQueue", sessionId })
      break
    }
    case "error": {
      const { sessionId, code, message } = event.data
      const prevTab = getTab(nextState, sessionId)
      nextState = {
        ...nextState,
        errorBanner:
          nextState.activeSessionId === sessionId
            ? `${code}: ${message}`
            : nextState.errorBanner,
        sessionTabs: {
          ...nextState.sessionTabs,
          [sessionId]: clearStreaming(prevTab),
        },
      }
      break
    }
    case "fileChangesUpdated":
      nextState = { ...nextState, fileChanges: event.data.changes }
      break
    case "reloaded": {
      const { hostInfo, warnings } = event.data
      const notice =
        warnings.length > 0
          ? `Reload warnings: ${warnings.join("; ")}`
          : "Reloaded configuration"
      nextState = {
        ...nextState,
        hostInfo,
        statusNotice: notice,
      }
      effects.push({ type: "applyHostTheme" })
      break
    }
    case "providersUpdated":
      effects.push({ type: "refreshProviders" })
      break
    case "chatGptLoginUpdated":
      effects.push({
        type: "chatGptLoginState",
        providerId: event.data.providerId,
        state: event.data.state,
      })
      break
    case "mcpAuthUpdated":
      if (nextState.hostInfo && event.data.mcpServers.length > 0) {
        nextState = {
          ...nextState,
          hostInfo: {
            ...nextState.hostInfo,
            mcpServers: event.data.mcpServers,
          },
        }
      }
      effects.push({
        type: "mcpAuthState",
        server: event.data.server,
        state: event.data.state,
        authorizeUrl: event.data.authorizeUrl,
        callbackUrl: event.data.callbackUrl,
        message: event.data.message,
      })
      break
    case "resyncRequired":
      effects.push({ type: "resyncSnapshot" })
      break
    case "hostDisconnected":
      break
  }

  effects.push({ type: "setDocumentTitle", title: windowTitle(nextState) })
  return { state: nextState, effects }
}

export function reduceAgentState(
  state: AgentState,
  action: AgentAction,
  nowMs = 0,
): ReduceResult {
  switch (action.type) {
    case "applySnapshot":
      return applySnapshotAction(state, action.snapshot)
    case "applySessionDetail": {
      const nextState = applyDetailToState(state, action.detail)
      return {
        state: nextState,
        effects: [{ type: "setDocumentTitle", title: windowTitle(nextState) }],
      }
    }
    case "applyViewEvent":
      return reduceViewEvent(state, action.event, action.eventId, nowMs)
    case "setConnection": {
      const nextState: AgentState = {
        ...state,
        connection: action.connection,
        errorBanner:
          action.errorBanner !== undefined
            ? action.errorBanner
            : state.errorBanner,
      }
      return {
        state: nextState,
        effects: [{ type: "setDocumentTitle", title: windowTitle(nextState) }],
      }
    }
    case "setError":
      return {
        state: { ...state, errorBanner: action.message },
        effects: [],
      }
    case "selectSession": {
      const { sessionId } = action
      if (!state.sessions.some((s) => s.id === sessionId)) {
        return { state, effects: [] }
      }
      const tab = getTab(state, sessionId)
      const nextState: AgentState = {
        ...state,
        activeSessionId: sessionId,
        hiddenSessionIds: removeKey(state.hiddenSessionIds, sessionId),
        errorBanner: null,
        sessionTabs: {
          ...state.sessionTabs,
          [sessionId]: { ...tab, unread: false },
        },
      }
      const effects: UiEffect[] = [
        { type: "setDocumentTitle", title: windowTitle(nextState) },
      ]
      if (!tab.hydrated) {
        effects.push({ type: "fetchSessionDetail", sessionId })
      }
      return { state: nextState, effects }
    }
    case "toggleExpand": {
      const { sessionId, target, id } = action
      const prevTab = getTab(state, sessionId)
      let nextTab = prevTab
      switch (target) {
        case "digest":
          nextTab = {
            ...prevTab,
            expandedDigests: toggleKey(prevTab.expandedDigests, id),
          }
          break
        case "tool":
          nextTab = {
            ...prevTab,
            expandedTools: toggleKey(prevTab.expandedTools, id),
          }
          break
        case "reasoning":
          nextTab = {
            ...prevTab,
            expandedReasoning: toggleKey(prevTab.expandedReasoning, id),
          }
          break
        case "error":
          nextTab = {
            ...prevTab,
            expandedErrors: toggleKey(prevTab.expandedErrors, id),
          }
          break
        case "subagent":
          nextTab = {
            ...prevTab,
            expandedSubagents: toggleKey(prevTab.expandedSubagents, id),
          }
          break
      }
      return {
        state: {
          ...state,
          sessionTabs: {
            ...state.sessionTabs,
            [sessionId]: nextTab,
          },
        },
        effects: [],
      }
    }
    case "updateMcpServers": {
      if (!state.hostInfo) return { state, effects: [] }
      return {
        state: {
          ...state,
          hostInfo: { ...state.hostInfo, mcpServers: action.servers },
        },
        effects: [],
      }
    }
    case "updateFileChanges":
      return {
        state: { ...state, fileChanges: action.changes },
        effects: [],
      }
    case "setStatusNotice":
      return {
        state: { ...state, statusNotice: action.message },
        effects: [],
      }
    case "hideSessionTab": {
      const hidden = {
        ...state.hiddenSessionIds,
        [action.sessionId]: true as const,
      }
      const nextVisible = state.tabOrder.find((id) => !hidden[id]) ?? null
      const activeSessionId =
        state.activeSessionId === action.sessionId
          ? nextVisible
          : state.activeSessionId
      const nextState: AgentState = {
        ...state,
        hiddenSessionIds: hidden,
        activeSessionId,
      }
      return {
        state: nextState,
        effects: [{ type: "setDocumentTitle", title: windowTitle(nextState) }],
      }
    }
    case "unhideSessionTab": {
      const nextState: AgentState = {
        ...state,
        hiddenSessionIds: removeKey(state.hiddenSessionIds, action.sessionId),
      }
      return { state: nextState, effects: [] }
    }
    case "reorderTabs": {
      const { fromId, toId } = action
      if (fromId === toId) return { state, effects: [] }
      const nextOrder = state.tabOrder.filter((id) => id !== fromId)
      const targetIdx = nextOrder.indexOf(toId)
      if (targetIdx === -1) return { state, effects: [] }
      nextOrder.splice(targetIdx, 0, fromId)
      return {
        state: { ...state, tabOrder: nextOrder },
        effects: [],
      }
    }
  }
}
