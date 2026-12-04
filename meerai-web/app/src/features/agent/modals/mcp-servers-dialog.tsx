import {
  Plug01Icon,
  RefreshIcon,
  ShieldCheckIcon,
  ShieldOffIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type { McpServerInfoDto } from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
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
import { executeHostCommand } from "@/features/agent/use-agent-actions.ts"

export interface McpServersDialogProps {
  open: boolean
  servers: ReadonlyArray<McpServerInfoDto>
  onClose: () => void
}

function serverStatusInfo(srv: McpServerInfoDto): {
  label: string
  variant: "success" | "warning" | "destructive" | "secondary"
  needsTrust: boolean
  isFailed: boolean
} {
  const s = srv.status.toLowerCase()
  if (!srv.enabled || s === "disabled") {
    return {
      label: "disabled",
      variant: "secondary",
      needsTrust: false,
      isFailed: false,
    }
  }
  if (s === "needstrust" || s === "needs trust" || s === "untrusted") {
    return {
      label: "needs trust",
      variant: "warning",
      needsTrust: true,
      isFailed: false,
    }
  }
  if (s === "failed" || s === "error") {
    return {
      label: "failed",
      variant: "destructive",
      needsTrust: false,
      isFailed: true,
    }
  }
  return {
    label: srv.status || "connected",
    variant: "success",
    needsTrust: false,
    isFailed: false,
  }
}

export function McpServersDialog({
  open,
  servers,
  onClose,
}: McpServersDialogProps) {
  const [busyServer, setBusyServer] = useState<string | null>(null)
  const [message, setMessage] = useState<string | null>(null)

  if (!open) return null

  const runMcpAction = async (command: string, target: string) => {
    setBusyServer(target)
    try {
      const text = await executeHostCommand(command)
      if (text) setMessage(text)
    } finally {
      setBusyServer(null)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={Plug01Icon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>MCP Servers</DialogTitle>
          </div>
          <DialogDescription>
            Project .mcp.json servers require explicit SHA-256 trust before
            connecting.
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[60svh] space-y-2.5 overflow-y-auto pr-1 text-xs">
          {servers.length === 0 ? (
            <EmptyPanel
              title="No MCP servers discovered."
              description="Add servers in .mcp.json at the project root or user config."
              className="py-6"
            />
          ) : (
            servers.map((srv) => {
              const info = serverStatusInfo(srv)
              const busy = busyServer === srv.name
              return (
                <div
                  key={srv.name}
                  className="border-border bg-surface-subtle/60 space-y-2.5 rounded-2xl border p-3.5"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-foreground font-semibold">
                      {srv.name}
                    </span>
                    <Badge variant="outline">{srv.kind}</Badge>
                    <StatusBadge tone={info.variant}>{info.label}</StatusBadge>
                    <div className="ml-auto flex items-center gap-1.5">
                      {info.needsTrust && (
                        <Button
                          type="button"
                          size="xs"
                          disabled={busy}
                          onClick={() =>
                            void runMcpAction(
                              `/mcp trust ${srv.name}`,
                              srv.name,
                            )
                          }
                        >
                          <HugeiconsIcon
                            icon={ShieldCheckIcon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>Trust</span>
                        </Button>
                      )}
                      {srv.enabled ? (
                        <Button
                          type="button"
                          size="xs"
                          variant="outline"
                          disabled={busy}
                          onClick={() =>
                            void runMcpAction(
                              `/mcp disable ${srv.name}`,
                              srv.name,
                            )
                          }
                        >
                          <HugeiconsIcon
                            icon={ShieldOffIcon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>Disable</span>
                        </Button>
                      ) : (
                        <Button
                          type="button"
                          size="xs"
                          variant="outline"
                          disabled={busy}
                          onClick={() =>
                            void runMcpAction(
                              `/mcp enable ${srv.name}`,
                              srv.name,
                            )
                          }
                        >
                          <span>Enable</span>
                        </Button>
                      )}
                      <Button
                        type="button"
                        size="xs"
                        variant="ghost"
                        disabled={busy}
                        onClick={() =>
                          void runMcpAction(
                            `/mcp reconnect ${srv.name}`,
                            srv.name,
                          )
                        }
                      >
                        <HugeiconsIcon
                          icon={RefreshIcon}
                          strokeWidth={2}
                          className="size-3"
                          aria-hidden="true"
                        />
                        <span>Reconnect</span>
                      </Button>
                    </div>
                  </div>

                  {srv.detail && (
                    <div
                      className={
                        info.isFailed
                          ? "border-destructive/40 bg-status-error-bg text-destructive text-2xs rounded-xl border px-3 py-2 font-mono"
                          : "text-muted-foreground text-2xs"
                      }
                    >
                      {srv.detail}
                    </div>
                  )}

                  {srv.tools.length > 0 && (
                    <div className="flex flex-wrap gap-1">
                      {srv.tools.map((tool) => (
                        <Badge
                          key={tool}
                          variant="secondary"
                          className="text-3xs font-mono"
                        >
                          {tool}
                        </Badge>
                      ))}
                    </div>
                  )}
                </div>
              )
            })
          )}
          {message && (
            <pre className="border-border/60 bg-surface text-muted-foreground text-2xs max-h-28 overflow-auto rounded-xl border p-2.5 font-mono">
              {message}
            </pre>
          )}
        </div>

        <DialogFooter className="justify-between">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={busyServer !== null}
            onClick={() => void runMcpAction("/mcp trust", "__all__")}
          >
            Trust project .mcp.json
          </Button>
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
