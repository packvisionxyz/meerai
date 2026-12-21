import {
  Alert02Icon,
  Cancel01Icon,
  Plug01Icon,
  RefreshIcon,
  SparklesIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  InboxItemDto,
  WorkspaceCatalogDto,
  WorkspaceMcpAuthStatus,
} from "@/protocol/generated"
import type { AttentionItem, AttentionKind } from "@/state/hub-attention.ts"

import { McpOAuthPrompt } from "@/components/mcp-oauth-prompt.tsx"
import { ResizeHandle } from "@/components/resize-handle.tsx"
import {
  InspectorEmpty,
  InspectorLink,
  InspectorRail,
  InspectorSection,
  InspectorStatRow,
} from "@/components/shell/inspector.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { useResizablePanel } from "@/lib/use-resizable-panel.ts"
import * as hubApi from "@/transport/hub-api.ts"

import { AttentionSection } from "./attention-section.tsx"

function mcpAuthTone(status: WorkspaceMcpAuthStatus) {
  if (status === "authenticated" || status === "ready")
    return "success" as const
  if (status === "needs_auth") return "warning" as const
  if (status === "failed") return "destructive" as const
  return "secondary" as const
}

function mcpAuthLabel(status: WorkspaceMcpAuthStatus): string {
  if (status === "needs_auth") return "needs auth"
  if (status === "authenticated") return "authed"
  return status
}

export interface HubInspectorProps {
  open: boolean
  workspace: string
  catalog: WorkspaceCatalogDto | null
  attentionItems: ReadonlyArray<AttentionItem>
  attentionFilter: AttentionKind | null
  attentionExpanded: boolean
  onAttentionExpandedChange: (open: boolean) => void
  onAttentionFilterChange: (filter: AttentionKind | null) => void
  recoveryItems: ReadonlyArray<InboxItemDto>
  busyKeys: ReadonlySet<string>
  errorByKey: Readonly<Record<string, string>>
  envDraftByKey: Readonly<Record<string, string>>
  onEnvDraftChange: (key: string, value: string) => void
  onOpenRecovery: (item: InboxItemDto) => void
  onApprove: (item: AttentionItem) => void
  onAllowSession: (item: AttentionItem) => void
  onDecline: (item: AttentionItem) => void
  onInspectApproval: (item: AttentionItem) => void
  onProvideEnv: (item: AttentionItem, value: string) => void
  onAnswer: (item: AttentionItem) => void
  onTrust: (item: AttentionItem) => void
  onOpenSession: (item: AttentionItem) => void
  onDismiss: (item: AttentionItem) => void
  mcpOAuthPending: Readonly<
    Record<
      string,
      {
        workspace: string
        server: string
        authorize_url: string
        callback_url: string
        state: string
      }
    >
  >
  onMcpOAuthPending: (entry: {
    workspace: string
    server: string
    authorize_url: string
    callback_url: string
    state: string
  }) => void
  onMcpOAuthCleared: (workspace: string, server: string) => void
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onOpenWorkspaceMcp: () => void
  onOpenWorkspaceBrain: () => void
  onRefresh: () => void
  onClose: () => void
}

export function HubInspector({
  open,
  workspace,
  catalog,
  attentionItems,
  attentionFilter,
  attentionExpanded,
  onAttentionExpandedChange,
  onAttentionFilterChange,
  recoveryItems,
  busyKeys,
  errorByKey,
  envDraftByKey,
  onEnvDraftChange,
  onOpenRecovery,
  onApprove,
  onAllowSession,
  onDecline,
  onInspectApproval,
  onProvideEnv,
  onAnswer,
  onTrust,
  onOpenSession,
  onDismiss,
  mcpOAuthPending,
  onMcpOAuthPending,
  onMcpOAuthCleared,
  onCatalogUpdated,
  onOpenWorkspaceMcp,
  onOpenWorkspaceBrain,
  onRefresh,
  onClose,
}: HubInspectorProps) {
  const [mcpOpen, setMcpOpen] = useState(false)
  const [workspaceOpen, setWorkspaceOpen] = useState(false)
  const [mcpBusyServer, setMcpBusyServer] = useState<string | null>(null)

  const { size: inspectorWidth, handleProps: inspectorHandleProps } =
    useResizablePanel({
      storageKey: "hub-inspector",
      defaultSize: 320,
      minSize: 260,
      maxSize: 520,
      edge: "left",
      label: "Resize Hub inspector",
    })

  if (!open) return null

  const mcpServers = catalog?.mcp_servers ?? []
  const mcpNeedsAttention = mcpServers.some(
    (s) =>
      (s.enabled && s.auth_status === "needs_auth") ||
      Boolean(mcpOAuthPending[`${workspace}::${s.name}`]),
  )
  const effectiveMcpOpen = mcpOpen || mcpNeedsAttention

  return (
    <InspectorRail
      label="Hub inspector"
      width={inspectorWidth}
      onClose={onClose}
      resizeHandle={
        <ResizeHandle
          orientation="vertical"
          handleProps={inspectorHandleProps}
          className="hidden lg:flex"
        />
      }
      actions={
        <>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            title="Refresh Hub"
            aria-label="Refresh Hub"
            onClick={onRefresh}
          >
            <HugeiconsIcon
              icon={RefreshIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Close inspector"
            title="Close inspector"
            onClick={onClose}
          >
            <HugeiconsIcon
              icon={Cancel01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
          </Button>
        </>
      }
    >
      <InspectorSection
        id="hub-inspector-attention"
        icon={Alert02Icon}
        label="Needs attention"
        count={attentionItems.length}
        open={attentionExpanded}
        onOpenChange={onAttentionExpandedChange}
      >
        {attentionExpanded && (
          <AttentionSection
            items={attentionItems}
            filter={attentionFilter}
            workspace={workspace}
            onFilterChange={onAttentionFilterChange}
            onOpenRecovery={onOpenRecovery}
            recoveryItems={recoveryItems}
            busyKeys={busyKeys}
            errorByKey={errorByKey}
            envDraftByKey={envDraftByKey}
            onEnvDraftChange={onEnvDraftChange}
            onApprove={onApprove}
            onAllowSession={onAllowSession}
            onDecline={onDecline}
            onInspectApproval={onInspectApproval}
            onProvideEnv={onProvideEnv}
            onAnswer={onAnswer}
            onTrust={onTrust}
            onOpenSession={onOpenSession}
            onDismiss={onDismiss}
          />
        )}
      </InspectorSection>

      <InspectorSection
        icon={Plug01Icon}
        label="MCP servers"
        count={mcpServers.length}
        open={effectiveMcpOpen}
        onOpenChange={setMcpOpen}
      >
        {mcpServers.length === 0 ? (
          <InspectorEmpty>No MCP servers configured.</InspectorEmpty>
        ) : (
          <div className="space-y-1">
            {mcpServers.map((srv) => {
              const pendingKey = `${workspace}::${srv.name}`
              const pending = mcpOAuthPending[pendingKey]
              const needsAuth = srv.enabled && srv.auth_status === "needs_auth"
              const busy = mcpBusyServer === srv.name
              return (
                <div
                  key={srv.name}
                  className="hover:bg-surface-hover space-y-1.5 rounded-xl px-2 py-1.5 transition-colors"
                >
                  <div className="flex items-center justify-between gap-2">
                    <button
                      type="button"
                      onClick={onOpenWorkspaceMcp}
                      className="text-foreground text-2xs min-w-0 flex-1 truncate text-left font-medium"
                    >
                      {srv.name}
                    </button>
                    {needsAuth && !pending ? (
                      <Button
                        type="button"
                        size="xs"
                        disabled={busy}
                        onClick={() => {
                          setMcpBusyServer(srv.name)
                          void hubApi
                            .startWorkspaceMcpAuth({
                              workspace,
                              name: srv.name,
                            })
                            .then((started) => {
                              onMcpOAuthPending({
                                workspace: started.workspace,
                                server: started.name,
                                authorize_url: started.authorize_url,
                                callback_url: started.callback_url,
                                state: started.state,
                              })
                              if (typeof window !== "undefined") {
                                window.open(
                                  started.authorize_url,
                                  "_blank",
                                  "noopener,noreferrer",
                                )
                              }
                            })
                            .catch(() => {})
                            .finally(() => setMcpBusyServer(null))
                        }}
                      >
                        {busy ? "Starting…" : "Authorize"}
                      </Button>
                    ) : (
                      <StatusBadge tone={mcpAuthTone(srv.auth_status)}>
                        {mcpAuthLabel(srv.auth_status)}
                      </StatusBadge>
                    )}
                  </div>
                  {pending && (
                    <McpOAuthPrompt
                      compact
                      server={srv.name}
                      authorizeUrl={pending.authorize_url}
                      busy={busy}
                      onComplete={async (callbackInput) => {
                        setMcpBusyServer(srv.name)
                        try {
                          const nextCatalog =
                            await hubApi.completeWorkspaceMcpAuth({
                              workspace,
                              name: srv.name,
                              callback_input: callbackInput,
                            })
                          onCatalogUpdated(nextCatalog)
                          onMcpOAuthCleared(workspace, srv.name)
                        } finally {
                          setMcpBusyServer(null)
                        }
                      }}
                      onDismiss={() => onMcpOAuthCleared(workspace, srv.name)}
                    />
                  )}
                </div>
              )
            })}
          </div>
        )}
        <InspectorLink onClick={onOpenWorkspaceMcp}>
          Manage MCP servers
        </InspectorLink>
      </InspectorSection>

      <InspectorSection
        icon={SparklesIcon}
        label="Brain"
        open={workspaceOpen}
        onOpenChange={setWorkspaceOpen}
      >
        <InspectorStatRow label="Path" value={workspace} />
        <InspectorLink onClick={onOpenWorkspaceBrain}>Open Brain</InspectorLink>
      </InspectorSection>
    </InspectorRail>
  )
}
