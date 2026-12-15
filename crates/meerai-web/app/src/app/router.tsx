import {
  createRootRoute,
  createRoute,
  createRouter,
  useLocation,
  useNavigate,
} from "@tanstack/react-router"
import { useEffect, useRef } from "react"

import type {
  HubDisplayMode,
  HubTab,
  HubWorkspaceSection,
  HubWorkTab,
} from "@/state/hub-reducer.ts"

import { AgentWorkbench } from "@/features/agent/agent-workbench.tsx"
import { openAndSelectSession } from "@/features/agent/use-agent-actions.ts"
import { HubShell } from "@/features/hub/hub-shell.tsx"
import { useAgentStore } from "@/state/agent-store.ts"
import { ATTENTION_KINDS, type AttentionKind } from "@/state/hub-attention.ts"
import { useHubStore } from "@/state/hub-store.ts"

import { AppShell } from "./app-shell.tsx"

const HUB_TABS: ReadonlyArray<HubTab> = [
  "chat",
  "team",
  "work",
  "triggers",
  "ops",
  "workspace",
]
const HUB_WORK_TABS: ReadonlyArray<HubWorkTab> = ["active", "history"]
const HUB_WORKSPACE_SECTIONS: ReadonlyArray<HubWorkspaceSection> = [
  "general",
  "brain",
  "integrations",
  "extensions",
  "access",
]

function parseHubAttentionKind(raw: string | undefined): AttentionKind | null {
  return ATTENTION_KINDS.find((kind) => kind === raw) ?? null
}

function parseHubTab(raw: string | undefined): HubTab | null {
  return HUB_TABS.find((tab) => tab === raw) ?? null
}

function parseHubWorkTab(raw: string | undefined): HubWorkTab | null {
  return HUB_WORK_TABS.find((tab) => tab === raw) ?? null
}

function parseHubWorkspaceSection(
  raw: string | undefined,
): HubWorkspaceSection | null {
  return HUB_WORKSPACE_SECTIONS.find((section) => section === raw) ?? null
}

function parseAgentSessionPath(pathname: string): string | undefined {
  if (!pathname.startsWith("/sessions/")) return undefined
  const raw = pathname.slice("/sessions/".length)
  if (!raw || raw.includes("/")) return undefined
  return decodeURIComponent(raw)
}

function parseHubPath(pathname: string): {
  mode: HubDisplayMode | null
  tab: HubTab | null
  sessionId?: string
  workTab?: HubWorkTab
  workspaceSection?: HubWorkspaceSection
  attention?: { kind: AttentionKind | null } | null
} {
  if (pathname === "/hub" || pathname === "/hub/") {
    return { mode: null, tab: null }
  }
  if (pathname === "/hub/board") {
    return { mode: "board", tab: null }
  }
  if (pathname === "/hub/attention") {
    return { mode: null, tab: null, attention: { kind: null } }
  }
  if (pathname.startsWith("/hub/attention/")) {
    const raw = pathname.slice("/hub/attention/".length)
    return {
      mode: null,
      tab: null,
      attention: { kind: parseHubAttentionKind(raw) },
    }
  }
  if (pathname.startsWith("/hub/chat/")) {
    const raw = pathname.slice("/hub/chat/".length)
    return {
      mode: "classic",
      tab: "chat",
      sessionId: raw ? decodeURIComponent(raw) : undefined,
    }
  }
  if (pathname.startsWith("/hub/work/")) {
    const raw = pathname.slice("/hub/work/".length)
    return {
      mode: "classic",
      tab: "work",
      workTab: parseHubWorkTab(raw) ?? undefined,
    }
  }
  if (pathname.startsWith("/hub/workspace/")) {
    const raw = pathname.slice("/hub/workspace/".length)
    return {
      mode: "classic",
      tab: "workspace",
      workspaceSection: parseHubWorkspaceSection(raw) ?? undefined,
    }
  }
  if (pathname.startsWith("/hub/")) {
    const raw = pathname.slice("/hub/".length)
    return {
      mode: "classic",
      tab: parseHubTab(raw),
    }
  }
  return { mode: null, tab: null }
}

function hubTargetForState(hub: {
  displayMode: HubDisplayMode
  activeTab: HubTab
  activeChatSessionId: string | null
  workTab: HubWorkTab
  workspaceSection: HubWorkspaceSection
  attentionOpen: boolean
  attentionFilter: AttentionKind | null
}): string {
  if (hub.attentionOpen) {
    return hub.attentionFilter
      ? `/hub/attention/${hub.attentionFilter}`
      : "/hub/attention"
  }
  if (hub.displayMode === "board") {
    return "/hub/board"
  }
  if (hub.activeTab === "chat" && hub.activeChatSessionId) {
    return `/hub/chat/${encodeURIComponent(hub.activeChatSessionId)}`
  }
  if (hub.activeTab === "work") {
    return `/hub/work/${hub.workTab}`
  }
  if (hub.activeTab === "workspace") {
    return `/hub/workspace/${hub.workspaceSection}`
  }
  return `/hub/${hub.activeTab}`
}

function AgentSessionRoute() {
  const pathname = useLocation({ select: (l) => l.pathname })
  const sessionId = parseAgentSessionPath(pathname)
  const navigate = useNavigate()
  const sessions = useAgentStore((s) => s.agent.sessions)
  const activeSessionId = useAgentStore((s) => s.agent.activeSessionId)
  const connection = useAgentStore((s) => s.agent.connection)
  const dispatch = useAgentStore((s) => s.dispatch)
  const appliedUrlSessionRef = useRef<string | null>(null)
  const pendingOpenRef = useRef<string | null>(null)

  useEffect(() => {
    if (sessionId) {
      if (connection === "connecting") return
      if (appliedUrlSessionRef.current !== sessionId) {
        appliedUrlSessionRef.current = sessionId
        if (sessions.some((s) => s.id === sessionId)) {
          if (activeSessionId !== sessionId) {
            dispatch({ type: "selectSession", sessionId })
          }
          return
        }
        pendingOpenRef.current = sessionId
        void openAndSelectSession(sessionId).finally(() => {
          if (pendingOpenRef.current === sessionId) pendingOpenRef.current = null
        })
        return
      }
      if (pendingOpenRef.current === sessionId) return
    } else {
      appliedUrlSessionRef.current = null
    }

    if (pathname.startsWith("/hub")) return

    if (activeSessionId && activeSessionId !== sessionId) {
      appliedUrlSessionRef.current = activeSessionId
      void navigate({
        to: "/sessions/$sessionId",
        params: { sessionId: activeSessionId },
        replace: true,
      })
    }
  }, [
    pathname,
    sessionId,
    sessions,
    activeSessionId,
    connection,
    dispatch,
    navigate,
  ])

  return <AgentWorkbench />
}

function HubRoute() {
  const pathname = useLocation({ select: (l) => l.pathname })
  const navigate = useNavigate()
  const displayMode = useHubStore((s) => s.hub.displayMode)
  const activeTab = useHubStore((s) => s.hub.activeTab)
  const activeChatSessionId = useHubStore((s) => s.hub.activeChatSessionId)
  const workTab = useHubStore((s) => s.hub.workTab)
  const workspaceSection = useHubStore((s) => s.hub.workspaceSection)
  const attentionOpen = useHubStore((s) => s.hub.attentionOpen)
  const attentionFilter = useHubStore((s) => s.hub.attentionFilter)
  const dispatch = useHubStore((s) => s.dispatch)
  const lastSeenPathRef = useRef<string | null>(null)
  const pendingNavPathRef = useRef<string | null>(null)

  useEffect(() => {
    if (!pathname.startsWith("/hub")) return

    const pathChanged = lastSeenPathRef.current !== pathname
    lastSeenPathRef.current = pathname

    if (pathChanged) {
      if (pendingNavPathRef.current === pathname) {
        pendingNavPathRef.current = null
      } else {
        pendingNavPathRef.current = null
        const parsed = parseHubPath(pathname)
        let dispatched = false

        if (parsed.attention) {
          if (!attentionOpen) {
            dispatch({ type: "toggleAttention", open: true })
            dispatched = true
          }
          if (parsed.attention.kind !== attentionFilter) {
            dispatch({
              type: "setAttentionFilter",
              filter: parsed.attention.kind,
            })
            dispatched = true
          }
        } else if (attentionOpen) {
          dispatch({ type: "toggleAttention", open: false })
          dispatched = true
        }

        if (parsed.mode && parsed.mode !== displayMode) {
          dispatch({ type: "setDisplayMode", mode: parsed.mode })
          dispatched = true
        }
        if (parsed.tab && parsed.tab !== activeTab) {
          dispatch({ type: "setActiveTab", tab: parsed.tab })
          dispatched = true
        }
        if (parsed.sessionId && parsed.sessionId !== activeChatSessionId) {
          dispatch({ type: "openChatSession", sessionId: parsed.sessionId })
          dispatched = true
        }
        if (parsed.workTab && parsed.workTab !== workTab) {
          dispatch({ type: "setWorkTab", tab: parsed.workTab })
          dispatched = true
        }
        if (
          parsed.workspaceSection &&
          parsed.workspaceSection !== workspaceSection
        ) {
          dispatch({
            type: "setWorkspaceSection",
            section: parsed.workspaceSection,
          })
          dispatched = true
        }

        if (dispatched) return
      }
    }

    const targetPath = hubTargetForState({
      displayMode,
      activeTab,
      activeChatSessionId,
      workTab,
      workspaceSection,
      attentionOpen,
      attentionFilter,
    })
    if (pathname !== targetPath && pendingNavPathRef.current !== targetPath) {
      pendingNavPathRef.current = targetPath
      void navigate({ to: targetPath as never, replace: true })
    }
  }, [
    pathname,
    displayMode,
    activeTab,
    activeChatSessionId,
    workTab,
    workspaceSection,
    attentionOpen,
    attentionFilter,
    dispatch,
    navigate,
  ])

  return <HubShell />
}

const rootRoute = createRootRoute({ component: AppShell })

const agentIndexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: AgentSessionRoute,
})

const agentSessionRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/sessions/$sessionId",
  component: AgentSessionRoute,
})

const hubIndexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub",
  component: HubRoute,
})

const hubBoardRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/board",
  component: HubRoute,
})

const hubAttentionRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/attention",
  component: HubRoute,
})

const hubAttentionKindRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/attention/$kind",
  component: HubRoute,
})

const hubWorkTabRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/work/$workTab",
  component: HubRoute,
})

const hubWorkspaceSectionRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/workspace/$section",
  component: HubRoute,
})

const hubTabRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/$tab",
  component: HubRoute,
})

const hubChatSessionRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/hub/chat/$sessionId",
  component: HubRoute,
})

const routeTree = rootRoute.addChildren([
  agentIndexRoute,
  agentSessionRoute,
  hubIndexRoute,
  hubBoardRoute,
  hubAttentionRoute,
  hubAttentionKindRoute,
  hubWorkTabRoute,
  hubWorkspaceSectionRoute,
  hubTabRoute,
  hubChatSessionRoute,
])

export const router = createRouter({
  routeTree,
  defaultPreload: false,
  scrollRestoration: false,
})

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router
  }
}
