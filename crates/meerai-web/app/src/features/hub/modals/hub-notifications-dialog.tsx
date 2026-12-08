import {
  BellIcon,
  CheckCheckIcon,
  Delete02Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type { HubNotificationDto } from "@/protocol/generated"

import { EmptyState } from "@/components/empty-state.tsx"
import { Pending } from "@/components/pending.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import {
  HoverCard,
  HoverCardContent,
  HoverCardTrigger,
} from "@/components/ui/hover-card.tsx"
import { useHubActionMap } from "@/features/hub/use-hub-action.ts"
import * as hubApi from "@/transport/hub-api.ts"

export interface HubNotificationsDialogProps {
  open: boolean
  workspace: string
  notifications: ReadonlyArray<HubNotificationDto>
  onClose: () => void
}

export function HubNotificationsDialog({
  open,
  workspace,
  notifications,
  onClose,
}: HubNotificationsDialogProps) {
  const actions = useHubActionMap()

  if (!open) return null

  const wsNotifs = notifications.filter((n) => n.workspace === workspace)
  const unreadCount = wsNotifs.filter((n) => !n.acknowledged).length
  const bulkKey = `notifications:bulk:${workspace}`
  const bulkBusy = actions.statusOf(bulkKey) === "pending"
  const bulkError = actions.errorOf(bulkKey)

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <HugeiconsIcon
              icon={BellIcon}
              strokeWidth={2}
              className="text-primary size-4"
              aria-hidden="true"
            />
            <DialogTitle>Notifications ({wsNotifs.length})</DialogTitle>
            {unreadCount > 0 && (
              <StatusBadge tone="warning">{unreadCount} unread</StatusBadge>
            )}
          </div>
          <DialogDescription>
            Worker completion and run alert activity for this workspace.
          </DialogDescription>
        </DialogHeader>

        {wsNotifs.length > 0 && (
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={bulkBusy}
              onClick={() =>
                void actions.run(
                  bulkKey,
                  () => hubApi.ackAllNotifications({ workspace }),
                  "Acknowledge all failed",
                )
              }
            >
              <HugeiconsIcon
                icon={CheckCheckIcon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
              <span>Ack all</span>
            </Button>
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={bulkBusy}
              onClick={() =>
                void actions.run(
                  bulkKey,
                  () =>
                    hubApi.clearNotifications({
                      workspace,
                      only_acknowledged: true,
                    }),
                  "Clear acknowledged failed",
                )
              }
            >
              Clear acked
            </Button>
            {bulkBusy && <Pending status="pending" label="Working…" />}
            {bulkError && <Pending status="error" label={bulkError} />}
          </div>
        )}

        {wsNotifs.length === 0 ? (
          <EmptyState
            variant="inline"
            title="No notifications for this workspace."
          />
        ) : (
          <div className="divide-border/60 border-border/60 max-h-[55svh] min-w-0 divide-y overflow-x-hidden overflow-y-auto border-y">
            {wsNotifs.map((n) => {
              const ackKey = `ack:${workspace}:${n.id}`
              const dismissKey = `dismiss:${workspace}:${n.id}`
              const rowBusy =
                bulkBusy ||
                actions.statusOf(ackKey) === "pending" ||
                actions.statusOf(dismissKey) === "pending"
              const rowError =
                actions.errorOf(ackKey) ?? actions.errorOf(dismissKey)
              return (
                <div key={n.id} className="space-y-1.5 py-3 text-xs">
                  <div className="flex min-w-0 items-start justify-between gap-3">
                    <div className="min-w-0 flex-1 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-foreground truncate font-semibold">
                          {n.agent_name}
                        </span>
                        <StatusBadge
                          tone={n.state === "done" ? "success" : "secondary"}
                        >
                          {n.state}
                        </StatusBadge>
                        {n.acknowledged && (
                          <Badge variant="outline">acked</Badge>
                        )}
                      </div>
                      {n.summary.length > 90 ? (
                        <HoverCard>
                          <HoverCardTrigger
                            render={
                              <p
                                title={n.summary}
                                className="text-muted-foreground line-clamp-2 cursor-help leading-relaxed [overflow-wrap:anywhere] break-words"
                              >
                                {n.summary}
                              </p>
                            }
                          />
                          <HoverCardContent
                            side="top"
                            align="start"
                            className="w-80 max-w-[90vw] [overflow-wrap:anywhere] break-words"
                          >
                            {n.summary}
                          </HoverCardContent>
                        </HoverCard>
                      ) : (
                        <p
                          title={n.summary}
                          className="text-muted-foreground line-clamp-2 leading-relaxed [overflow-wrap:anywhere] break-words"
                        >
                          {n.summary}
                        </p>
                      )}
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      {!n.acknowledged && (
                        <Button
                          type="button"
                          size="icon-xs"
                          variant="ghost"
                          aria-label="Acknowledge notification"
                          disabled={rowBusy}
                          onClick={() =>
                            void actions.run(
                              ackKey,
                              () => hubApi.ackNotification(n.id),
                              "Acknowledge failed",
                            )
                          }
                        >
                          <HugeiconsIcon
                            icon={Tick02Icon}
                            strokeWidth={2}
                            className="text-success size-3.5"
                            aria-hidden="true"
                          />
                        </Button>
                      )}
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label="Dismiss notification"
                        disabled={rowBusy}
                        onClick={() =>
                          void actions.run(
                            dismissKey,
                            () => hubApi.dismissNotification(n.id),
                            "Dismiss failed",
                          )
                        }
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
                  {rowError && <Pending status="error" label={rowError} />}
                </div>
              )
            })}
          </div>
        )}

        <DialogFooter>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
