import type { ReactNode } from "react"

import {
  Alert02Icon,
  ArrowUpRightIcon,
  Key01Icon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  StopCircleIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type { AttentionItem, AttentionKind } from "@/state/hub-attention.ts"

import { Pending } from "@/components/pending.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { cn } from "@/lib/utils.ts"

const KIND_ICON: Record<AttentionKind, typeof Alert02Icon> = {
  approval: ShieldCheckIcon,
  question: Alert02Icon,
  permission: ShieldAlertIcon,
  env: Key01Icon,
  failed_run: StopCircleIcon,
  stale_session: ArrowUpRightIcon,
  trust: ShieldAlertIcon,
}

const KIND_TONE = {
  approval: "warning",
  question: "warning",
  permission: "warning",
  env: "info",
  failed_run: "destructive",
  stale_session: "warning",
  trust: "warning",
} as const

export interface AttentionItemActions {
  onApprove?: (item: AttentionItem) => void
  onAllowSession?: (item: AttentionItem) => void
  onDecline?: (item: AttentionItem) => void
  onInspectApproval?: (item: AttentionItem) => void
  onAnswer?: (item: AttentionItem) => void
  onRecover?: (item: AttentionItem) => void
  onProvideEnv?: (item: AttentionItem, value: string) => void
  onTrust?: (item: AttentionItem) => void
  onOpenSession?: (item: AttentionItem) => void
  onDismiss?: (item: AttentionItem) => void
}

export interface AttentionItemCardProps extends AttentionItemActions {
  item: AttentionItem
  busy?: boolean
  error?: string | null
  envDraft?: string
  onEnvDraftChange?: (value: string) => void
  showAgent?: boolean
  className?: string
}

function KindChip({ kind }: { kind: AttentionKind }) {
  const Icon = KIND_ICON[kind]
  return (
    <StatusBadge tone={KIND_TONE[kind]} className="gap-1">
      <HugeiconsIcon
        icon={Icon}
        strokeWidth={2}
        className="size-3"
        aria-hidden="true"
      />
      <span>{kind.replace("_", " ")}</span>
    </StatusBadge>
  )
}

function envInputLabel(item: AttentionItem): string {
  const key = item.title.startsWith("Needs ")
    ? item.title.slice("Needs ".length)
    : item.title
  return `Value for ${key}`
}

export function AttentionItemCard({
  item,
  busy = false,
  error = null,
  envDraft = "",
  onEnvDraftChange,
  showAgent = true,
  onApprove,
  onAllowSession,
  onDecline,
  onInspectApproval,
  onAnswer,
  onRecover,
  onProvideEnv,
  onTrust,
  onOpenSession,
  onDismiss,
  className,
}: AttentionItemCardProps) {
  const recoverable = item.kind === "stale_session"
  const canProvideEnv = item.kind === "env" && Boolean(onProvideEnv)
  const allowSession =
    Boolean(onAllowSession) &&
    item.approvalKind !== "sandbox_escape" &&
    item.approvalKind !== "spend"

  let actions: ReactNode = null
  if (recoverable) {
    actions = (
      <Button
        type="button"
        size="xs"
        variant="outline"
        disabled={busy}
        onClick={() => onRecover?.(item)}
      >
        Recover session
      </Button>
    )
  } else if (item.kind === "approval") {
    actions = (
      <div className="flex flex-wrap gap-1.5">
        <Button
          type="button"
          size="xs"
          disabled={busy}
          onClick={() => onApprove?.(item)}
        >
          Accept
        </Button>
        {allowSession && onAllowSession && (
          <Button
            type="button"
            size="xs"
            variant="secondary"
            disabled={busy}
            onClick={() => onAllowSession(item)}
          >
            Allow session
          </Button>
        )}
        <Button
          type="button"
          size="xs"
          variant="destructive"
          disabled={busy}
          onClick={() => onDecline?.(item)}
        >
          Decline
        </Button>
        {onInspectApproval && (
          <Button
            type="button"
            size="xs"
            variant="outline"
            disabled={busy}
            onClick={() => onInspectApproval(item)}
          >
            Details
          </Button>
        )}
      </div>
    )
  } else if (item.kind === "question") {
    actions = (
      <Button
        type="button"
        size="xs"
        variant="outline"
        disabled={busy}
        onClick={() => onAnswer?.(item)}
      >
        Answer question
      </Button>
    )
  } else if (item.kind === "permission") {
    actions = (
      <div className="flex flex-wrap gap-1.5">
        <Button
          type="button"
          size="xs"
          disabled={busy}
          onClick={() => onApprove?.(item)}
        >
          {item.permissionKind === "network"
            ? "Whitelist & resume"
            : "Approve & resume"}
        </Button>
        <Button
          type="button"
          size="xs"
          variant="destructive"
          disabled={busy}
          onClick={() => onDecline?.(item)}
        >
          Deny
        </Button>
      </div>
    )
  } else if (item.kind === "env") {
    actions =
      item.envKind === "request_access" ? (
        <div className="flex flex-wrap gap-1.5">
          <Button
            type="button"
            size="xs"
            disabled={busy}
            onClick={() => onApprove?.(item)}
          >
            Grant access
          </Button>
          {onDecline && (
            <Button
              type="button"
              size="xs"
              variant="destructive"
              disabled={busy}
              onClick={() => onDecline(item)}
            >
              Deny
            </Button>
          )}
        </div>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            const trimmed = envDraft.trim()
            if (canProvideEnv && trimmed && !busy) {
              onProvideEnv?.(item, trimmed)
            }
          }}
          className="flex flex-wrap items-center gap-1.5"
        >
          {canProvideEnv && (
            <>
              <Input
                type={item.isSecret === false ? "text" : "password"}
                aria-label={envInputLabel(item)}
                value={envDraft}
                onChange={(e) => onEnvDraftChange?.(e.target.value)}
                placeholder="Value…"
                className="min-w-40 flex-1"
              />
              <Button
                type="submit"
                size="xs"
                disabled={busy || !envDraft.trim()}
              >
                Provide &amp; grant
              </Button>
            </>
          )}
          {onDecline && (
            <Button
              type="button"
              size="xs"
              variant="destructive"
              disabled={busy}
              onClick={() => onDecline(item)}
            >
              Deny
            </Button>
          )}
        </form>
      )
  } else if (item.kind === "trust") {
    actions = (
      <Button
        type="button"
        size="xs"
        variant="outline"
        disabled={busy}
        onClick={() => onTrust?.(item)}
      >
        Review trust
      </Button>
    )
  } else if (
    item.kind === "failed_run" &&
    (item.sessionId || (item.runId && onDismiss))
  ) {
    actions = (
      <div className="flex flex-wrap gap-1.5">
        {item.sessionId && (
          <Button
            type="button"
            size="xs"
            variant="outline"
            disabled={busy}
            onClick={() => onOpenSession?.(item)}
          >
            Open session
          </Button>
        )}
        {item.runId && onDismiss && (
          <Button
            type="button"
            size="xs"
            variant="ghost"
            disabled={busy}
            onClick={() => onDismiss(item)}
          >
            Dismiss
          </Button>
        )}
      </div>
    )
  }

  return (
    <article
      aria-label={`${item.kind.replace("_", " ")}: ${item.title}`}
      className={cn(
        "border-hairline bg-panel space-y-2 rounded-xl border p-3 shadow-2xs",
        item.severity === "error" && "border-destructive/50",
        className,
      )}
    >
      <div className="flex flex-wrap items-center gap-1.5">
        {showAgent && item.agentName && (
          <span className="text-foreground font-medium">{item.agentName}</span>
        )}
        <KindChip kind={item.kind} />
      </div>

      <div className="space-y-0.5">
        <p className="text-foreground text-2xs leading-relaxed font-medium [overflow-wrap:anywhere]">
          {item.title}
        </p>
        {item.detail && (
          <p className="text-muted-foreground text-2xs leading-relaxed [overflow-wrap:anywhere]">
            {item.detail}
          </p>
        )}
      </div>

      {actions && <div className="pt-0.5">{actions}</div>}

      {(busy || error) && (
        <div className="flex items-center gap-1.5">
          {busy ? (
            <Pending status="pending" label="Working…" />
          ) : (
            <Pending status="error" label={error ?? undefined} />
          )}
        </div>
      )}
    </article>
  )
}
