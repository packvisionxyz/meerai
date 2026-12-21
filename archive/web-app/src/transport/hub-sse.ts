import type { HubSseEvent } from "@/protocol/generated"
import type { HubAction } from "@/state/hub-reducer.ts"

import type { EventSourceFactory, EventSourceLike } from "./sse.ts"

import * as hubApi from "./hub-api.ts"

export interface HubStreamHooks {
  dispatch: (action: HubAction) => void
  getSelectedWorkspace: () => string | null
  getActiveChatSessionId: () => string | null
  getInspectedSessionId?: () => string | null
  fetchImpl?: typeof fetch
  createEventSource?: EventSourceFactory
}

const MIN_BACKOFF_MS = 100
const MAX_BACKOFF_MS = 5000
const SESSION_REFRESH_THROTTLE_MS = 150

function isHubSseEvent(value: unknown): value is HubSseEvent {
  return (
    value !== null &&
    typeof value === "object" &&
    "type" in value &&
    typeof (value as { type: unknown }).type === "string"
  )
}

export class HubStreamManager {
  private readonly hooks: HubStreamHooks
  private es: EventSourceLike | null = null
  private stopped = false
  private backoffMs = MIN_BACKOFF_MS
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null
  private sessionRefreshTimers = new Map<
    string,
    ReturnType<typeof setTimeout>
  >()

  constructor(hooks: HubStreamHooks) {
    this.hooks = hooks
  }

  async start(): Promise<void> {
    this.stopped = false
    await this.bootstrap()
    if (!this.stopped) {
      this.connect()
    }
  }

  stop(): void {
    this.stopped = true
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer)
      this.reconnectTimer = null
    }
    for (const timer of this.sessionRefreshTimers.values()) {
      clearTimeout(timer)
    }
    this.sessionRefreshTimers.clear()
    if (this.es) {
      this.es.close()
      this.es = null
    }
  }

  async bootstrap(): Promise<void> {
    const f = this.hooks.fetchImpl
    this.hooks.dispatch({ type: "setConnection", connection: "connecting" })
    try {
      const [
        status,
        workspaces,
        agents,
        runs,
        tasks,
        triggers,
        inbox,
        permissionRequests,
        envRequests,
        workspaceLinks,
        notifications,
        workerTemplates,
      ] = await Promise.all([
        hubApi.fetchHubStatus(f).catch(() => null),
        hubApi.fetchWorkspaces(f),
        hubApi.fetchHubAgents(undefined, f),
        hubApi.fetchHubRuns(undefined, 200, f),
        hubApi.fetchHubTasks(undefined, f),
        hubApi.fetchHubTriggers(undefined, f),
        hubApi.fetchHubInbox(undefined, f),
        hubApi.fetchPermissionRequests(undefined, f),
        hubApi.fetchEnvRequests(undefined, f),
        hubApi.fetchWorkspaceLinks(f),
        hubApi.fetchNotifications(f),
        hubApi.fetchWorkerTemplates(f).catch(() => []),
      ])
      if (this.stopped) return
      this.hooks.dispatch({
        type: "applyBootstrap",
        payload: {
          status,
          workspaces,
          agents,
          runs,
          tasks,
          triggers,
          inbox,
          permissionRequests,
          envRequests,
          workspaceLinks,
          notifications,
          workerTemplates,
        },
      })
      const activeWs =
        this.hooks.getSelectedWorkspace() ?? workspaces[0]?.workspace ?? null
      if (activeWs) {
        const [, activities] = await Promise.all([
          this.refreshWorkspaceCatalog(activeWs),
          hubApi.fetchHubActivity(activeWs, f).catch(() => []),
        ])
        if (!this.stopped && activities.length > 0) {
          this.hooks.dispatch({ type: "setActivities", activities })
        }
      }
      this.hooks.dispatch({ type: "setConnection", connection: "connected" })
    } catch (err) {
      if (this.stopped) return
      this.hooks.dispatch({
        type: "setError",
        message:
          err instanceof Error ? err.message : "Failed to load Hub state",
      })
      this.hooks.dispatch({ type: "setConnection", connection: "disconnected" })
    }
  }

  async refreshWorkspaceCatalog(workspace: string): Promise<void> {
    try {
      const catalog = await hubApi.fetchWorkspaceCatalog(
        workspace,
        this.hooks.fetchImpl,
      )
      if (!this.stopped) {
        this.hooks.dispatch({ type: "setWorkspaceCatalog", workspace, catalog })
      }
    } catch {
      // Transient catalog read errors surface when opening workspace settings.
    }
  }

  async refreshInbox(): Promise<void> {
    const f = this.hooks.fetchImpl
    try {
      const [inbox, permissionRequests, envRequests] = await Promise.all([
        hubApi.fetchHubInbox(undefined, f),
        hubApi.fetchPermissionRequests(undefined, f),
        hubApi.fetchEnvRequests(undefined, f),
      ])
      if (!this.stopped) {
        this.hooks.dispatch({
          type: "setInboxBundle",
          inbox,
          permissionRequests,
          envRequests,
        })
      }
    } catch {
      // Ignore transient poll errors during SSE catchup.
    }
  }

  private connect(): void {
    if (this.stopped || typeof EventSource === "undefined") return
    if (this.es) {
      this.es.close()
      this.es = null
    }
    const factory: EventSourceFactory =
      this.hooks.createEventSource ?? ((url) => new EventSource(url))
    const es = factory("/api/hub/events")
    this.es = es
    es.onmessage = (msg) => {
      this.backoffMs = MIN_BACKOFF_MS
      this.hooks.dispatch({ type: "setConnection", connection: "connected" })
      try {
        const parsed: unknown = JSON.parse(msg.data)
        if (!isHubSseEvent(parsed)) return
        this.hooks.dispatch({ type: "applyHubEvent", event: parsed })
        void this.handleSideEffects(parsed)
      } catch {
        // Ignore malformed frames.
      }
    }
    es.onerror = () => {
      if (this.stopped) return
      es.close()
      this.es = null
      this.hooks.dispatch({ type: "setConnection", connection: "reconnecting" })
      const wait = this.backoffMs
      this.backoffMs = Math.min(MAX_BACKOFF_MS, this.backoffMs * 2)
      this.reconnectTimer = setTimeout(() => {
        this.reconnectTimer = null
        if (!this.stopped) {
          void this.bootstrap().then(() => this.connect())
        }
      }, wait)
    }
  }

  private async handleSideEffects(event: HubSseEvent): Promise<void> {
    const f = this.hooks.fetchImpl
    if (
      event.type === "workspace_updated" ||
      event.type === "workspace_removed"
    ) {
      const workspaces = await hubApi.fetchWorkspaces(f).catch(() => null)
      if (workspaces && !this.stopped) {
        this.hooks.dispatch({ type: "setWorkspaces", workspaces })
      }
      if (event.type === "workspace_updated") {
        await this.refreshWorkspaceCatalog(event.data.workspace)
      }
      return
    }
    if (event.type === "workspace_links_updated") {
      const links = await hubApi.fetchWorkspaceLinks(f).catch(() => null)
      if (links && !this.stopped) {
        this.hooks.dispatch({ type: "setWorkspaceLinks", links })
      }
      return
    }
    if (event.type === "inbox_updated") {
      await this.refreshInbox()
      return
    }
    if (event.type === "run_updated") {
      if (
        event.data.run.state === "parked" ||
        event.data.run.state === "running" ||
        event.data.run.state === "done" ||
        event.data.run.state === "failed" ||
        event.data.run.state === "cancelled"
      ) {
        await this.refreshInbox()
      }
      return
    }
    if (event.type === "session_updated") {
      const sid = event.data.session_id
      const activeSid = this.hooks.getActiveChatSessionId()
      const inspectedSid = this.hooks.getInspectedSessionId?.() ?? null
      if (
        (activeSid && activeSid === sid) ||
        (inspectedSid && inspectedSid === sid)
      ) {
        this.scheduleSessionRefresh(sid)
      }
    }
  }

  private scheduleSessionRefresh(sessionId: string): void {
    if (this.sessionRefreshTimers.has(sessionId)) return
    const timer = setTimeout(() => {
      this.sessionRefreshTimers.delete(sessionId)
      if (this.stopped) return
      void hubApi
        .fetchHubSessionEvents(sessionId, null, 100, this.hooks.fetchImpl)
        .then((resp) => {
          if (resp && !this.stopped) {
            this.hooks.dispatch({
              type: "applySessionEvents",
              response: resp,
              mode: "replace",
            })
          }
        })
        .catch(() => {})
    }, SESSION_REFRESH_THROTTLE_MS)
    this.sessionRefreshTimers.set(sessionId, timer)
  }
}
