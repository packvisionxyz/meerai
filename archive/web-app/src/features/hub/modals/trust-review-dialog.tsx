import { ShieldCheckIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  TrustState,
  TrustTargetKind,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { trustWorkspace } from "@/transport/hub-api.ts"

export interface TrustReviewDialogProps {
  open: boolean
  workspace: WorkspaceOverviewDto | null
  onTrusted: (updated: WorkspaceOverviewDto) => void
  onClose: () => void
}

function trustBadgeVariant(state: TrustState) {
  if (state === "trusted") return "success" as const
  if (state === "needs_trust") return "warning" as const
  return "secondary" as const
}

const TARGETS: ReadonlyArray<{
  kind: TrustTargetKind
  label: string
  field: keyof Pick<
    WorkspaceOverviewDto["discovery"],
    | "mcp_trust"
    | "hooks_trust"
    | "tools_trust"
    | "crons_trust"
    | "connectors_trust"
  >
}> = [
  {
    kind: "mcp",
    label: "Workspace MCP (.mcp.json / .meerai/mcp.json)",
    field: "mcp_trust",
  },
  { kind: "hooks", label: "Project Hooks", field: "hooks_trust" },
  {
    kind: "tools",
    label: "Custom Tools (.meerai/tools/*.yml)",
    field: "tools_trust",
  },
  { kind: "crons", label: "Cron Definitions", field: "crons_trust" },
  {
    kind: "connectors",
    label: "Connectors (.meerai/connectors/*.yml)",
    field: "connectors_trust",
  },
]

export function TrustReviewDialog({
  open,
  workspace,
  onTrusted,
  onClose,
}: TrustReviewDialogProps) {
  const [busyKind, setBusyKind] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  if (!open || !workspace) return null

  const { discovery } = workspace

  const handleTrust = async (kind: TrustTargetKind) => {
    setBusyKind(kind)
    setError(null)
    try {
      const updated = await trustWorkspace({
        workspace: workspace.workspace,
        kind,
      })
      onTrusted(updated)
    } catch (err) {
      setError(err instanceof Error ? err.message : "Trust approval failed")
    } finally {
      setBusyKind(null)
    }
  }

  const handleClose = () => {
    setError(null)
    onClose()
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && handleClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <HugeiconsIcon
              icon={ShieldCheckIcon}
              strokeWidth={2}
              className="text-primary size-4"
              aria-hidden="true"
            />
            <DialogTitle>Workspace Trust Review</DialogTitle>
          </div>
          <DialogDescription>
            Approve SHA-256 hashes of workspace files before workers or bridges
            execute them.
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[60svh] space-y-2.5 overflow-y-auto pr-1 text-xs">
          {TARGETS.map((item) => {
            const state = discovery[item.field]
            return (
              <div
                key={item.kind}
                className="border-hairline bg-surface-subtle/60 flex items-center justify-between gap-2 rounded-2xl border p-3"
              >
                <div className="min-w-0 flex-1">
                  <div className="text-foreground font-medium">
                    {item.label}
                  </div>
                </div>
                <StatusBadge tone={trustBadgeVariant(state)}>
                  {state === "needs_trust" ? "needs trust" : state}
                </StatusBadge>
                {state === "needs_trust" && (
                  <Button
                    type="button"
                    size="xs"
                    disabled={busyKind !== null}
                    onClick={() => void handleTrust(item.kind)}
                  >
                    {busyKind === item.kind ? "Trusting…" : "Trust"}
                  </Button>
                )}
              </div>
            )
          })}

          {discovery.hub_yml_trust !== "absent" && (
            <div className="border-hairline bg-surface-subtle/60 flex items-center justify-between gap-2 rounded-2xl border p-3">
              <div className="min-w-0 flex-1">
                <div className="text-foreground font-medium">
                  Blueprint (.meerai/hub.yml)
                </div>
                {discovery.hub_yml_trust === "needs_trust" && (
                  <p className="text-muted-foreground text-2xs mt-0.5">
                    Import in Workspace Settings → General → Blueprint
                  </p>
                )}
              </div>
              <StatusBadge tone={trustBadgeVariant(discovery.hub_yml_trust)}>
                {discovery.hub_yml_trust === "needs_trust"
                  ? "needs trust"
                  : discovery.hub_yml_trust}
              </StatusBadge>
            </div>
          )}

          {discovery.warnings.length > 0 && (
            <div className="border-warning/40 bg-status-warning-bg text-warning space-y-1 rounded-xl border p-3">
              {discovery.warnings.map((w, i) => (
                <p key={i}>{w}</p>
              ))}
            </div>
          )}

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <Button
            type="button"
            size="sm"
            variant="secondary"
            onClick={handleClose}
          >
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
