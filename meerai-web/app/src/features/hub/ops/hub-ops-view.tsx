import { Key01Icon, ShieldAlertIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  HubEnvRequestDto,
  HubPermissionRequestDto,
  InboxItemDto,
} from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import * as hubApi from "@/transport/hub-api.ts"

export interface HubOpsViewProps {
  workspace: string
  inbox: ReadonlyArray<InboxItemDto>
  permissionRequests: ReadonlyArray<HubPermissionRequestDto>
  envRequests: ReadonlyArray<HubEnvRequestDto>
  onOpenRecovery: (item: InboxItemDto) => void
  onRefresh: () => void
  onError: (msg: string) => void
}

export function HubOpsView({
  workspace,
  inbox,
  permissionRequests,
  envRequests,
  onOpenRecovery,
  onRefresh,
  onError,
}: HubOpsViewProps) {
  const [envValues, setEnvValues] = useState<Record<string, string>>({})
  const [permNotes, setPermNotes] = useState<Record<string, string>>({})

  const wsInbox = inbox.filter((i) => i.workspace === workspace)
  const recoveryItems = wsInbox.filter((i) => i.stale || i.interrupted)
  const liveInbox = wsInbox.filter((i) => !i.stale && !i.interrupted)
  const wsPerms = permissionRequests.filter((p) => p.workspace === workspace)
  const wsEnvs = envRequests.filter((e) => e.workspace === workspace)

  const totalItems =
    recoveryItems.length + liveInbox.length + wsPerms.length + wsEnvs.length

  return (
    <HubPage
      title="Operations"
      description="Live approvals, worker permission escalations, and environment secret requests."
    >
      {totalItems === 0 && (
        <EmptyPanel
          title="All clear"
          description="No approvals, permission requests, or environment requests are pending."
        />
      )}

      {recoveryItems.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-warning flex items-center gap-1.5 text-xs font-semibold">
            <HugeiconsIcon
              icon={ShieldAlertIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
            <span>Session Recovery ({recoveryItems.length})</span>
          </h3>
          <div className="divide-border/60 border-border/60 divide-y border-y">
            {recoveryItems.map((item) => (
              <div
                key={`${item.session_id}:${item.request_id}`}
                className="flex flex-wrap items-center justify-between gap-3 py-3"
              >
                <div className="min-w-0 flex-1">
                  <div className="text-foreground font-semibold">
                    {item.agent_name}
                  </div>
                  <div className="text-muted-foreground text-2xs">
                    {item.preview?.title || item.kind} ·{" "}
                    {item.stale ? "stale" : "interrupted"}
                  </div>
                </div>
                <Button
                  type="button"
                  size="xs"
                  onClick={() => onOpenRecovery(item)}
                >
                  Recover session
                </Button>
              </div>
            ))}
          </div>
        </section>
      )}

      {liveInbox.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-foreground text-xs font-semibold">
            Live Approvals & Questions ({liveInbox.length})
          </h3>
          <div className="divide-border/60 border-border/60 divide-y border-y">
            {liveInbox.map((item) => (
              <div
                key={`${item.session_id}:${item.request_id}`}
                className="space-y-2.5 py-3.5"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-foreground font-semibold">
                    {item.agent_name}
                  </span>
                  <StatusBadge tone="warning">{item.kind}</StatusBadge>
                  {item.approval_kind && (
                    <Badge variant="outline">{item.approval_kind}</Badge>
                  )}
                </div>
                {item.preview && (
                  <pre className="bg-surface text-2xs border-border/60 max-h-32 overflow-auto rounded-xl border p-2.5 font-mono whitespace-pre-wrap">
                    {item.preview.title} — {item.preview.detail}
                  </pre>
                )}
                {item.kind === "approval" ? (
                  <div className="flex flex-wrap gap-2">
                    <Button
                      type="button"
                      size="xs"
                      onClick={() =>
                        void hubApi
                          .decideHubApproval(item.session_id, item.request_id, {
                            decision: { type: "accept" },
                            scope: "turn",
                            rerun: false,
                            prompt: null,
                          })
                          .then(onRefresh)
                          .catch((e) =>
                            onError(
                              e instanceof Error
                                ? e.message
                                : "Approval failed",
                            ),
                          )
                      }
                    >
                      Allow turn
                    </Button>
                    <Button
                      type="button"
                      size="xs"
                      variant="secondary"
                      onClick={() =>
                        void hubApi
                          .decideHubApproval(item.session_id, item.request_id, {
                            decision: { type: "accept_for_session" },
                            scope: "session",
                            rerun: false,
                            prompt: null,
                          })
                          .then(onRefresh)
                      }
                    >
                      Allow session
                    </Button>
                    <Button
                      type="button"
                      size="xs"
                      variant="destructive"
                      onClick={() =>
                        void hubApi
                          .decideHubApproval(item.session_id, item.request_id, {
                            decision: { type: "decline" },
                            scope: null,
                            rerun: false,
                            prompt: null,
                          })
                          .then(onRefresh)
                      }
                    >
                      Decline
                    </Button>
                  </div>
                ) : (
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={() => onOpenRecovery(item)}
                  >
                    Answer question
                  </Button>
                )}
              </div>
            ))}
          </div>
        </section>
      )}

      {wsPerms.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-foreground text-xs font-semibold">
            Permission Requests ({wsPerms.length})
          </h3>
          <div className="divide-border/60 border-border/60 divide-y border-y">
            {wsPerms.map((req) => (
              <div key={req.id} className="space-y-2.5 py-3.5">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-foreground font-semibold">
                    {req.worker_name}
                  </span>
                  <Badge variant="outline">{req.kind}</Badge>
                  <StatusBadge
                    tone={
                      req.status === "pending_orchestrator" ||
                      req.status === "escalated"
                        ? "warning"
                        : "secondary"
                    }
                  >
                    {req.status}
                  </StatusBadge>
                  <span className="text-faint text-2xs font-mono">
                    {req.target} ({req.requested_level})
                  </span>
                </div>
                <p className="text-muted-foreground">{req.reason}</p>
                {(req.status === "pending_orchestrator" ||
                  req.status === "escalated") && (
                  <div className="flex flex-wrap items-center gap-2">
                    <Input
                      aria-label={`Notes for permission request ${req.id}`}
                      value={permNotes[req.id] ?? ""}
                      onChange={(e) =>
                        setPermNotes((prev) => ({
                          ...prev,
                          [req.id]: e.target.value,
                        }))
                      }
                      placeholder="Optional decision note…"
                      className="min-w-45 flex-1"
                    />
                    <Button
                      type="button"
                      size="sm"
                      onClick={() =>
                        void hubApi
                          .decidePermissionRequest(req.id, {
                            approve: true,
                            note: permNotes[req.id]?.trim() || null,
                            resume_worker: true,
                          })
                          .then(onRefresh)
                          .catch((e) =>
                            onError(
                              e instanceof Error
                                ? e.message
                                : "Decision failed",
                            ),
                          )
                      }
                    >
                      Approve & resume
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="destructive"
                      onClick={() =>
                        void hubApi
                          .decidePermissionRequest(req.id, {
                            approve: false,
                            note: permNotes[req.id]?.trim() || null,
                            resume_worker: false,
                          })
                          .then(onRefresh)
                      }
                    >
                      Deny
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      )}

      {wsEnvs.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-foreground flex items-center gap-1.5 text-xs font-semibold">
            <HugeiconsIcon
              icon={Key01Icon}
              strokeWidth={2}
              className="text-primary size-3.5"
              aria-hidden="true"
            />
            <span>Environment Requests ({wsEnvs.length})</span>
          </h3>
          <div className="divide-border/60 border-border/60 divide-y border-y">
            {wsEnvs.map((req) => (
              <div key={req.id} className="space-y-2.5 py-3.5">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-foreground font-semibold">
                    {req.worker_name}
                  </span>
                  <StatusBadge tone="info" className="font-mono">
                    {req.key}
                  </StatusBadge>
                  <StatusBadge
                    tone={
                      req.status === "pending_orchestrator" ||
                      req.status === "pending_user" ||
                      req.status === "escalated"
                        ? "warning"
                        : "secondary"
                    }
                  >
                    {req.status}
                  </StatusBadge>
                </div>
                <p className="text-muted-foreground">{req.reason}</p>
                {(req.status === "pending_orchestrator" ||
                  req.status === "pending_user" ||
                  req.status === "escalated") && (
                  <div className="flex flex-wrap items-center gap-2">
                    <Input
                      aria-label={`Value for ${req.key}`}
                      type={req.is_secret ? "password" : "text"}
                      value={envValues[req.id] ?? ""}
                      onChange={(e) =>
                        setEnvValues((prev) => ({
                          ...prev,
                          [req.id]: e.target.value,
                        }))
                      }
                      placeholder="Provide value…"
                      className="min-w-45 flex-1"
                    />
                    <Button
                      type="button"
                      size="sm"
                      disabled={!(envValues[req.id] ?? "").trim()}
                      onClick={() => {
                        const val = (envValues[req.id] ?? "").trim()
                        if (!val) return
                        setEnvValues((prev) => {
                          const copy = { ...prev }
                          delete copy[req.id]
                          return copy
                        })
                        void hubApi
                          .provideEnvRequest(req.id, {
                            value: val,
                            is_secret: req.is_secret,
                            grant_to_worker: true,
                          })
                          .then(onRefresh)
                          .catch((e) =>
                            onError(
                              e instanceof Error
                                ? e.message
                                : "Failed to provide env",
                            ),
                          )
                      }}
                    >
                      Provide & grant
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="destructive"
                      onClick={() =>
                        void hubApi
                          .decideEnvRequest(req.id, { approve: false })
                          .then(onRefresh)
                      }
                    >
                      Deny
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      )}
    </HubPage>
  )
}
