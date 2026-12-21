import { useEffect, useState } from "react"

import type {
  HubAgentDto,
  HubTriggerKind,
  HubWebhookAuthMode,
  TriggerCreatedResponse,
} from "@/protocol/generated"

import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { createHubTrigger } from "@/transport/hub-api.ts"

export interface TriggerFormDialogProps {
  open: boolean
  agents: ReadonlyArray<HubAgentDto>
  defaultAgentId?: string
  onCreated: (res: TriggerCreatedResponse) => void
  onClose: () => void
}

export function TriggerFormDialog({
  open,
  agents,
  defaultAgentId,
  onCreated,
  onClose,
}: TriggerFormDialogProps) {
  const [agentId, setAgentId] = useState("")
  const [kind, setKind] = useState<HubTriggerKind>("schedule")
  const [spec, setSpec] = useState("every:1h")
  const [timezone, setTimezone] = useState("UTC")
  const [authMode, setAuthMode] = useState<HubWebhookAuthMode>("bearer")
  const [prompt, setPrompt] = useState("")
  const [enabled, setEnabled] = useState(true)
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setAgentId(defaultAgentId || agents[0]?.id || "")
    setKind("schedule")
    setSpec("every:1h")
    setTimezone("UTC")
    setAuthMode("bearer")
    setPrompt("")
    setEnabled(true)
    setError(null)
  }, [open, defaultAgentId, agents])

  if (!open) return null

  const handleSubmit = async () => {
    if (!agentId || !prompt.trim() || submitting) return
    setSubmitting(true)
    setError(null)
    try {
      const created = await createHubTrigger({
        agent_id: agentId,
        kind,
        spec: kind === "schedule" ? spec.trim() : "webhook",
        timezone:
          kind === "schedule" && timezone.trim() ? timezone.trim() : null,
        prompt: prompt.trim(),
        enabled,
        auth_mode: kind === "webhook" ? authMode : null,
      })
      onCreated(created)
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create trigger")
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <DialogTitle>Create Trigger</DialogTitle>
          <DialogDescription>
            Automate an agent run on a cron/interval schedule or an external
            signed webhook.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <div className="space-y-1">
              <label
                htmlFor="trigger-form-agent"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Target agent
              </label>
              <Select
                value={agentId}
                onValueChange={(v) => {
                  if (v) setAgentId(v)
                }}
              >
                <SelectTrigger id="trigger-form-agent" className="w-full">
                  <SelectValue>
                    {(() => {
                      const matched = agents.find((a) => a.id === agentId)
                      return matched
                        ? `${matched.name} (${matched.role})`
                        : agentId
                    })()}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  {agents.map((a) => (
                    <SelectItem key={a.id} value={a.id}>
                      {a.name} ({a.role})
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <label
                htmlFor="trigger-form-kind"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Trigger kind
              </label>
              <Select
                value={kind}
                onValueChange={(v) => {
                  if (v) setKind(v as HubTriggerKind)
                }}
              >
                <SelectTrigger id="trigger-form-kind" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value="schedule">schedule</SelectItem>
                  <SelectItem value="webhook">webhook</SelectItem>
                </SelectContent>
              </Select>
            </div>
          </div>

          {kind === "schedule" ? (
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div className="space-y-1">
                <label
                  htmlFor="trigger-form-spec"
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Cron or interval spec
                </label>
                <Input
                  id="trigger-form-spec"
                  value={spec}
                  onChange={(e) => setSpec(e.target.value)}
                  placeholder="0 9 * * * or every:30m"
                  className="font-mono"
                />
              </div>
              <div className="space-y-1">
                <label
                  htmlFor="trigger-form-timezone"
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Timezone (IANA)
                </label>
                <Input
                  id="trigger-form-timezone"
                  value={timezone}
                  onChange={(e) => setTimezone(e.target.value)}
                  placeholder="UTC or America/Los_Angeles"
                />
              </div>
            </div>
          ) : (
            <div className="space-y-1">
              <label
                htmlFor="trigger-form-auth"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Webhook auth mode
              </label>
              <Select
                value={authMode}
                items={{
                  bearer: "bearer token",
                  hmac_sha256: "hmac_sha256 signature",
                }}
                onValueChange={(v) => {
                  if (v) setAuthMode(v as HubWebhookAuthMode)
                }}
              >
                <SelectTrigger id="trigger-form-auth" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  <SelectItem value="bearer">bearer token</SelectItem>
                  <SelectItem value="hmac_sha256">
                    hmac_sha256 signature
                  </SelectItem>
                </SelectContent>
              </Select>
            </div>
          )}

          <div className="space-y-1">
            <label
              htmlFor="trigger-form-prompt"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Prompt
            </label>
            <Textarea
              id="trigger-form-prompt"
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              rows={4}
              placeholder="Instruction sent when trigger fires…"
            />
          </div>

          <label
            htmlFor="trigger-form-enabled"
            className="flex cursor-pointer items-center justify-between gap-3"
          >
            <span>Enabled immediately</span>
            <Switch
              id="trigger-form-enabled"
              checked={enabled}
              onCheckedChange={setEnabled}
            />
          </label>

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <Button type="button" size="sm" variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={submitting || !agentId || !prompt.trim()}
            onClick={() => void handleSubmit()}
          >
            {submitting ? "Creating…" : "Create trigger"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
