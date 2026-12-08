import {
  Add01Icon,
  Key01Icon,
  Settings02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type Node, type NodeProps, NodeResizer } from "@xyflow/react"
import { memo, useState } from "react"

import type {
  HubEnvRequestDto,
  WorkspaceEnvEntryDto,
} from "@/protocol/generated"

import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { IconButton } from "@/components/icon-button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { Pending } from "@/components/pending.tsx"
import { cn } from "@/lib/utils.ts"

export interface EnvNoteNodeData extends Record<string, unknown> {
  workspace: string
  envVars: WorkspaceEnvEntryDto[]
  envRequests: HubEnvRequestDto[]
  width: number
  height: number
  onSetEnv: (req: {
    key: string
    value: string
    description: string
    is_secret: boolean
  }) => Promise<void>
  onOpenSettings: () => void
  onResizeEnd: (w: number, h: number) => void
}

export type EnvNoteFlowNode = Node<EnvNoteNodeData, "envNote">

export const FlowEnvNote = memo(function FlowEnvNote({
  data,
  selected,
}: NodeProps<EnvNoteFlowNode>) {
  const {
    envVars,
    envRequests,
    width,
    height,
    onSetEnv,
    onOpenSettings,
    onResizeEnd,
  } = data

  const [adding, setAdding] = useState(false)
  const [keyInput, setKeyInput] = useState("")
  const [valueInput, setValueInput] = useState("")
  const [isSecret, setIsSecret] = useState(true)
  const [saving, setSaving] = useState(false)
  const [saveError, setSaveError] = useState<string | null>(null)

  const pendingCount = envRequests.filter(
    (r) =>
      r.status === "pending_user" ||
      r.status === "pending_orchestrator" ||
      r.status === "escalated",
  ).length

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault()
    const key = keyInput.trim().toUpperCase()
    if (!key || !valueInput || saving) return
    setSaving(true)
    setSaveError(null)
    try {
      await onSetEnv({
        key,
        value: valueInput,
        description: "",
        is_secret: isSecret,
      })
      setKeyInput("")
      setValueInput("")
      setAdding(false)
    } catch (err) {
      setSaveError(
        err instanceof Error ? err.message : "Failed to save env variable",
      )
    } finally {
      setSaving(false)
    }
  }

  return (
    <div
      data-testid="flow-env-note"
      style={{
        width: Math.max(240, width),
        minHeight: Math.max(150, height),
      }}
      className={cn(
        "border-warning/40 bg-status-warning-bg text-foreground flex flex-col rounded-xl border p-2.5 shadow-sm",
        selected && "ring-ring ring-2",
      )}
    >
      <NodeResizer
        minWidth={240}
        minHeight={150}
        isVisible={Boolean(selected)}
        onResizeEnd={(_e, params) => onResizeEnd(params.width, params.height)}
      />

      <div className="mb-1.5 flex items-center justify-between gap-1.5">
        <div className="flex items-center gap-1.5 text-xs font-semibold">
          <HugeiconsIcon
            icon={Key01Icon}
            strokeWidth={2}
            className="text-warning size-3.5"
            aria-hidden="true"
          />
          <span>Workspace Env</span>
          {pendingCount > 0 && (
            <Badge
              variant="outline"
              className="border-warning/50 text-warning text-3xs"
            >
              {pendingCount} pending
            </Badge>
          )}
        </div>
        <div className="nodrag flex items-center gap-0.5">
          <IconButton
            label="Add workspace env"
            onClick={() => setAdding((v) => !v)}
            icon={
              <HugeiconsIcon
                icon={Add01Icon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
            }
          />
          <IconButton
            label="Open env settings"
            onClick={onOpenSettings}
            icon={
              <HugeiconsIcon
                icon={Settings02Icon}
                strokeWidth={2}
                className="size-3"
                aria-hidden="true"
              />
            }
          />
        </div>
      </div>

      {envVars.length === 0 ? (
        <p className="text-muted-foreground text-2xs py-1">
          No workspace environment variables yet.
        </p>
      ) : (
        <div className="nodrag max-h-40 space-y-1 overflow-y-auto pr-0.5">
          {envVars.map((env) => (
            <div
              key={env.key}
              className="border-border/60 bg-background/70 text-2xs flex items-center justify-between gap-1.5 rounded-md border px-2 py-1"
            >
              <span className="truncate font-mono font-medium">{env.key}</span>
              <div className="flex shrink-0 items-center gap-1">
                <Badge variant="secondary" className="text-3xs">
                  {env.is_secret ? "secret" : "env"}
                </Badge>
                <Badge
                  variant="outline"
                  className={cn(
                    "text-3xs",
                    env.is_set
                      ? "border-success/40 text-success"
                      : "border-warning/40 text-warning",
                  )}
                >
                  {env.is_set ? "set" : "unset"}
                </Badge>
              </div>
            </div>
          ))}
        </div>
      )}

      {adding && (
        <form onSubmit={(e) => void handleSave(e)} className="nodrag mt-2 space-y-1.5">
          <Input
            aria-label="Env key"
            value={keyInput}
            onChange={(e) => setKeyInput(e.target.value)}
            placeholder="KEY_NAME"
            className="bg-background/90 h-6 font-mono text-xs"
          />
          <Input
            aria-label="Env value"
            type={isSecret ? "password" : "text"}
            value={valueInput}
            onChange={(e) => setValueInput(e.target.value)}
            placeholder={isSecret ? "Secret value" : "Value"}
            className="bg-background/90 h-6 text-xs"
          />
          <div className="flex items-center justify-between gap-1">
            <label className="text-muted-foreground text-3xs flex items-center gap-1">
              <input
                type="checkbox"
                checked={isSecret}
                onChange={(e) => setIsSecret(e.target.checked)}
              />
              <span>Secret</span>
            </label>
            <Button
              type="submit"
              size="xs"
              disabled={saving || !keyInput.trim() || !valueInput}
            >
              {saving ? "Saving…" : "Save"}
            </Button>
          </div>
          {saveError && <Pending status="error" label={saveError} />}
        </form>
      )}
    </div>
  )
})
