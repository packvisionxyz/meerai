import {
  Add01Icon,
  ClockIcon,
  Copy01Icon,
  Delete02Icon,
  Key01Icon,
  RefreshIcon,
  ShieldOffIcon,
  Tick02Icon,
  WebhookIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  HubAgentDto,
  HubTriggerDto,
  WebhookTokenResponse,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyPanel } from "@/components/empty-panel.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import * as hubApi from "@/transport/hub-api.ts"

export interface HubTriggersViewProps {
  workspace: string
  agents: ReadonlyArray<HubAgentDto>
  triggers: ReadonlyArray<HubTriggerDto>
  onNewTrigger: () => void
  onTokenRotated: (res: WebhookTokenResponse) => void
  onError: (msg: string) => void
}

export function HubTriggersView({
  workspace,
  agents,
  triggers,
  onNewTrigger,
  onTokenRotated,
  onError,
}: HubTriggersViewProps) {
  const [deleteTarget, setDeleteTarget] = useState<HubTriggerDto | null>(null)
  const [copiedId, setCopiedId] = useState<string | null>(null)
  const wsAgents = agents.filter((a) => a.workspace === workspace)
  const agentMap = new Map(wsAgents.map((a) => [a.id, a]))
  const wsTriggers = triggers.filter((t) => agentMap.has(t.agent_id))

  const copyWebhookUrl = (id: string) => {
    const path = `/api/hub/hooks/${id}`
    const url =
      typeof window !== "undefined" && window.location?.origin
        ? `${window.location.origin}${path}`
        : path
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(url).catch(() => {})
    }
    setCopiedId(id)
    window.setTimeout(() => setCopiedId(null), 1500)
  }

  return (
    <>
      <HubPage
        title={`Triggers (${wsTriggers.length})`}
        description="Cron/interval schedules and signed HTTP webhook endpoints mapped to workspace agents."
        actions={
          <Button
            type="button"
            size="sm"
            onClick={onNewTrigger}
            disabled={wsAgents.length === 0}
          >
            <HugeiconsIcon
              icon={Add01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
            <span>New trigger</span>
          </Button>
        }
      >
        {wsTriggers.length === 0 ? (
          <EmptyPanel
            title="No schedule or webhook triggers configured yet"
            description="Add a cron schedule or webhook endpoint to run agents automatically."
          />
        ) : (
          <div className="divide-border/60 border-border/60 divide-y border-y">
            {wsTriggers.map((trig) => {
              const target = agentMap.get(trig.agent_id)
              const isWebhook = trig.kind === "webhook"
              return (
                <div key={trig.id} className="space-y-2 py-3.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="bg-muted flex size-6 shrink-0 items-center justify-center rounded-full">
                      {isWebhook ? (
                        <HugeiconsIcon
                          icon={WebhookIcon}
                          strokeWidth={2}
                          className="text-primary size-3.5"
                          aria-hidden="true"
                        />
                      ) : (
                        <HugeiconsIcon
                          icon={ClockIcon}
                          strokeWidth={2}
                          className="text-info size-3.5"
                          aria-hidden="true"
                        />
                      )}
                    </span>
                    <span className="text-foreground font-semibold">
                      {target?.name ?? trig.agent_id}
                    </span>
                    <StatusBadge tone={isWebhook ? "info" : "secondary"}>
                      {trig.kind}
                    </StatusBadge>
                    <Badge variant="outline" className="font-mono">
                      {isWebhook ? trig.auth_mode : trig.spec}
                    </Badge>
                    {trig.timezone && (
                      <Badge variant="secondary">{trig.timezone}</Badge>
                    )}
                    <div className="ml-auto flex flex-wrap items-center gap-1.5">
                      <Switch
                        checked={trig.enabled}
                        aria-label={`Toggle trigger ${trig.id}`}
                        onCheckedChange={(enabled) =>
                          void hubApi
                            .toggleHubTrigger(trig.id, { enabled })
                            .catch((e) =>
                              onError(
                                e instanceof Error
                                  ? e.message
                                  : "Toggle failed",
                              ),
                            )
                        }
                      />
                      {isWebhook && (
                        <>
                          <Button
                            type="button"
                            size="xs"
                            variant="outline"
                            onClick={() => copyWebhookUrl(trig.id)}
                          >
                            <HugeiconsIcon
                              icon={
                                copiedId === trig.id ? Tick02Icon : Copy01Icon
                              }
                              strokeWidth={2}
                              className={
                                copiedId === trig.id
                                  ? "text-success size-3"
                                  : "size-3"
                              }
                              aria-hidden="true"
                            />
                            <span>
                              {copiedId === trig.id ? "Copied" : "Copy URL"}
                            </span>
                          </Button>
                          <Button
                            type="button"
                            size="xs"
                            variant="outline"
                            onClick={() =>
                              void hubApi
                                .rotateWebhookToken(trig.id)
                                .then(onTokenRotated)
                                .catch((e) =>
                                  onError(
                                    e instanceof Error
                                      ? e.message
                                      : "Rotate failed",
                                  ),
                                )
                            }
                          >
                            <HugeiconsIcon
                              icon={RefreshIcon}
                              strokeWidth={2}
                              className="size-3"
                              aria-hidden="true"
                            />
                            <span>Rotate</span>
                          </Button>
                          <Button
                            type="button"
                            size="xs"
                            variant="outline"
                            onClick={() =>
                              void hubApi
                                .revokeWebhookToken(trig.id)
                                .catch((e) =>
                                  onError(
                                    e instanceof Error
                                      ? e.message
                                      : "Revoke failed",
                                  ),
                                )
                            }
                          >
                            <HugeiconsIcon
                              icon={ShieldOffIcon}
                              strokeWidth={2}
                              className="size-3"
                              aria-hidden="true"
                            />
                            <span>Revoke</span>
                          </Button>
                        </>
                      )}
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label={`Delete trigger ${trig.id}`}
                        onClick={() => setDeleteTarget(trig)}
                      >
                        <HugeiconsIcon
                          icon={Delete02Icon}
                          strokeWidth={2}
                          className="text-destructive size-3.5"
                          aria-hidden="true"
                        />
                      </Button>
                    </div>
                  </div>

                  <p className="text-muted-foreground leading-relaxed">
                    {trig.prompt}
                  </p>

                  {isWebhook && (
                    <div className="text-faint bg-surface-subtle text-2xs inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 font-mono">
                      <HugeiconsIcon
                        icon={Key01Icon}
                        strokeWidth={2}
                        className="size-3"
                        aria-hidden="true"
                      />
                      <span>/api/hub/hooks/{trig.id}</span>
                    </div>
                  )}
                </div>
              )
            })}
          </div>
        )}
      </HubPage>

      <ConfirmDialog
        open={deleteTarget !== null}
        title="Delete trigger?"
        description="Remove this scheduled or webhook trigger permanently?"
        confirmLabel="Delete trigger"
        destructive
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (!deleteTarget) return
          const target = deleteTarget
          setDeleteTarget(null)
          void hubApi
            .deleteHubTrigger(target.id)
            .catch((e) =>
              onError(e instanceof Error ? e.message : "Delete failed"),
            )
        }}
      />
    </>
  )
}
