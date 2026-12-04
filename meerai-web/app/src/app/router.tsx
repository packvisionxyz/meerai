import {
  createRootRoute,
  createRoute,
  createRouter,
  useNavigate,
  useParams,
} from "@tanstack/react-router"
import { useEffect, useRef } from "react"

import type { HubTab } from "@/state/hub-reducer.ts"

import { AgentWorkbench } from "@/features/agent/agent-workbench.tsx"
import { HubShell } from "@/features/hub/hub-shell.tsx"
import { useAgentStore } from "@/state/agent-store.ts"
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

function parseHubTab(raw: string | undefined): HubTab | null {
  return HUB_TABS.find((tab) => tab === raw) ?? null
}

function AgentSessionRoute() {
  const { sessionId } = useParams({ strict: false }) as { sessionId?: string }
  const navigate = useNavigate()
  const activeSessionId = useAgentStore((s) => s.agent.activeSessionId)
  const dispatch = useAgentStore((s) => s.dispatch)
  const appliedRef = useRef(false)

  useEffect(() => {
    if (appliedRef.current) return
    appliedRef.current = true
    if (sessionId && sessionId !== activeSessionId) {
      dispatch({ type: "selectSession", sessionId })
    }
  }, [sessionId, activeSessionId, dispatch])

  useEffect(() => {
    if (!appliedRef.current) return
    if (activeSessionId && activeSessionId !== sessionId) {
      void navigate({
        to: "/sessions/$sessionId",
        params: { sessionId: activeSessionId },
        replace: true,
      })
    }
  }, [activeSessionId, sessionId, navigate])

  return <AgentWorkbench />
}

function HubRoute() {
  const params = useParams({ strict: false }) as {
    tab?: string
    sessionId?: string
  }
  const navigate = useNavigate()
  const activeTab = useHubStore((s) => s.hub.activeTab)
  const activeChatSessionId = useHubStore((s) => s.hub.activeChatSessionId)
  const dispatch = useHubStore((s) => s.dispatch)
  const appliedRef = useRef(false)

  useEffect(() => {
    if (appliedRef.current) return
    appliedRef.current = true
    const tab = params.sessionId ? "chat" : parseHubTab(params.tab)
    if (tab && tab !== activeTab) {
      dispatch({ type: "setActiveTab", tab })
    }
    if (params.sessionId && params.sessionId !== activeChatSessionId) {
      dispatch({ type: "openChatSession", sessionId: params.sessionId })
    }
  }, [params.tab, params.sessionId, activeTab, activeChatSessionId, dispatch])

  useEffect(() => {
    if (!appliedRef.current) return
    if (activeTab === "chat" && activeChatSessionId) {
      if (params.sessionId !== activeChatSessionId) {
        void navigate({
          to: "/hub/chat/$sessionId",
          params: { sessionId: activeChatSessionId },
          replace: true,
        })
      }
      return
    }
    if (params.sessionId || params.tab !== activeTab) {
      void navigate({
        to: "/hub/$tab",
        params: { tab: activeTab },
        replace: true,
      })
    }
  }, [activeTab, activeChatSessionId, params.tab, params.sessionId, navigate])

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
