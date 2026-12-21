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
import { useEffect, useRef, useState } from "react"

import type {
  HubAgentDto,
  HubTriggerDto,
  WebhookTokenResponse,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { IconBadge } from "@/components/icon-badge.tsx"
import { Pending } from "@/components/pending.tsx"
import { SectionCard } from "@/components/section-card.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { HubPage } from "@/features/hub/hub-page.tsx"
import { useHubActionMap } from "@/features/hub/use-hub-action.ts"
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
  const [tokenAction, setTokenAction] = useState<{
    kind: "rotate" | "revoke"
    trigger: HubTriggerDto
  } | null>(null)
  const [copiedId, setCopiedId] = useState<string | null>(null)
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const actions = useHubActionMap()
  const wsAgents = agents.filter((a) => a.workspace === workspace)
  const agentMap = new Map(wsAgents.map((a) => [a.id, a]))
  const wsTriggers = triggers.filter((t) => agentMap.has(t.agent_id))

  useEffect(() => {
    return () => {
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current)
    }
  }, [])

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
    if (copyTimerRef.current) clearTimeout(copyTimerRef.current)
    copyTimerRef.current = setTimeout(() => {
      copyTimerRef.current = null
      setCopiedId(null)
    }, 1500)
  }

  return (
    <>
      <HubPage
        icon={
          <HugeiconsIcon
            icon={WebhookIcon}
            strokeWidth={2}
            className="size-4"
            aria-hidden="true"
          />
        }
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
          <EmptyState
            title="No schedule or webhook triggers configured yet"
            description="Add a cron schedule or webhook endpoint to run agents automatically."
          />
        ) : (
          <SectionCard contentClassName="p-0">
            <div className="divide-border divide-y px-4">
              {wsTriggers.map((trig) => {
                const target = agentMap.get(trig.agent_id)
                const isWebhook = trig.kind === "webhook"
                const toggleKey = `toggle:${trig.id}`
                const rotateKey = `rotate:${trig.id}`
                const revokeKey = `revoke:${trig.id}`
                const busy =
                  actions.statusOf(toggleKey) === "pending" ||
                  actions.statusOf(rotateKey) === "pending" ||
                  actions.statusOf(revokeKey) === "pending"
                const error =
                  actions.errorOf(toggleKey) ??
                  actions.errorOf(rotateKey) ??
                  actions.errorOf(revokeKey)
                return (
                  <div key={trig.id} className="space-y-2 py-3.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <IconBadge
                        tone={isWebhook ? "primary" : "info"}
                        size="sm"
                      >
                        {isWebhook ? (
                          <HugeiconsIcon
                            icon={WebhookIcon}
                            strokeWidth={2}
                            className="size-3.5"
                            aria-hidden="true"
                          />
                        ) : (
                          <HugeiconsIcon
                            icon={ClockIcon}
                            strokeWidth={2}
                            className="size-3.5"
                            aria-hidden="true"
                          />
                        )}
                      </IconBadge>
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
                      {busy && <Pending status="pending" />}
                      <Switch
                        checked={trig.enabled}
                        disabled={busy}
                        aria-label={`Toggle trigger ${trig.id}`}
                        onCheckedChange={(enabled) =>
                          void actions.run(
                            toggleKey,
                            () => hubApi.toggleHubTrigger(trig.id, { enabled }),
                            "Toggle failed",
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
                            disabled={busy}
                            onClick={() =>
                              setTokenAction({ kind: "rotate", trigger: trig })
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
                            disabled={busy}
                            onClick={() =>
                              setTokenAction({ kind: "revoke", trigger: trig })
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
                    <div className="text-muted-foreground border-border bg-muted/30 text-2xs inline-flex items-center gap-1.5 rounded-md border px-2 py-0.5 font-mono">
                      <HugeiconsIcon
                        icon={Key01Icon}
                        strokeWidth={2}
                        className="size-3"
                        aria-hidden="true"
                      />
                      <span>/api/hub/hooks/{trig.id}</span>
                    </div>
                  )}
                  {error && <Pending status="error" label={error} />}
                </div>
              )
            })}
            </div>
          </SectionCard>
        )}
      </HubPage>

      <div role="status" aria-live="polite" className="sr-only">
        {copiedId ? `Webhook URL copied for ${copiedId}` : ""}
      </div>

      <ConfirmDialog
        open={tokenAction !== null}
        title={
          tokenAction?.kind === "rotate"
            ? "Rotate webhook token?"
            : "Revoke webhook token?"
        }
        description={
          tokenAction?.kind === "rotate"
            ? "Generate a new webhook secret and invalidate the current token immediately."
            : "Invalidate the current webhook token so future calls are rejected."
        }
        confirmLabel={
          tokenAction?.kind === "rotate" ? "Rotate token" : "Revoke token"
        }
        destructive
        onCancel={() => setTokenAction(null)}
        onConfirm={() => {
          if (!tokenAction) return
          const { kind, trigger } = tokenAction
          setTokenAction(null)
          if (kind === "rotate") {
            void actions
              .run(
                `rotate:${trigger.id}`,
                () => hubApi.rotateWebhookToken(trigger.id),
                "Rotate failed",
                onError,
              )
              .then((res) => {
                if (res) onTokenRotated(res)
              })
          } else {
            void actions.run(
              `revoke:${trigger.id}`,
              () => hubApi.revokeWebhookToken(trigger.id),
              "Revoke failed",
              onError,
            )
          }
        }}
      />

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
          void actions.run(
            `delete:${target.id}`,
            () => hubApi.deleteHubTrigger(target.id),
            "Delete failed",
            onError,
          )
        }}
      />
    </>
  )
}
