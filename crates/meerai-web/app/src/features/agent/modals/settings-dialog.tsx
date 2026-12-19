import { RefreshIcon, ShieldAlertIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useId, useState } from "react"

import type { AppMode } from "@/app/app-mode.ts"
import type { HostInfoDto } from "@/protocol/generated"

import { SectionCard } from "@/components/section-card.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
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
import { Input } from "@/components/ui/input.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { contextWindowHint, parseContextWindow } from "@/lib/context-window.ts"
import { BROWSER_THEME_OPTIONS, type BrowserTheme } from "@/lib/theme.ts"
import { reloadHost, updateSettings } from "@/transport/agent-api.ts"

export interface SettingsDialogProps {
  open: boolean
  mode?: AppMode
  hostInfo: HostInfoDto | null
  browserTheme: BrowserTheme
  onSelectTheme: (theme: BrowserTheme) => void
  onOpenVaultReset: () => void
  onOpenHubVault?: () => void
  onClose: () => void
}

export function SettingsDialog({
  open,
  mode = "agent",
  hostInfo,
  browserTheme,
  onSelectTheme,
  onOpenVaultReset,
  onOpenHubVault,
  onClose,
}: SettingsDialogProps) {
  const settings = hostInfo?.settings
  const [contextWindow, setContextWindow] = useState("")
  const [verbatimTurns, setVerbatimTurns] = useState("")
  const [keepSessions, setKeepSessions] = useState("")
  const [pruneDays, setPruneDays] = useState("")
  const [requireShellSandbox, setRequireShellSandbox] = useState(true)
  const [requireScriptSandbox, setRequireScriptSandbox] = useState(true)
  const [reasoningPruning, setReasoningPruning] = useState(true)
  const [promptCaching, setPromptCaching] = useState(true)
  const [flexInference, setFlexInference] = useState(false)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const baseId = useId()

  useEffect(() => {
    if (!open || !settings) return
    setContextWindow(
      settings.context.contextWindowTokens != null
        ? String(settings.context.contextWindowTokens)
        : "",
    )
    setVerbatimTurns(
      settings.context.verbatimWindowTurns != null
        ? String(settings.context.verbatimWindowTurns)
        : "",
    )
    setKeepSessions(
      settings.session.keep != null ? String(settings.session.keep) : "",
    )
    setPruneDays(
      settings.session.autoPruneDays != null
        ? String(settings.session.autoPruneDays)
        : "",
    )
    setRequireShellSandbox(settings.sandbox.requireForShell ?? true)
    setRequireScriptSandbox(settings.sandbox.requireForScripts ?? true)
    setReasoningPruning(settings.context.reasoningPruning ?? true)
    setPromptCaching(settings.context.promptCaching ?? true)
    setFlexInference((settings.context.serviceTier ?? "standard") === "flex")
    setNotice(null)
    setError(null)
  }, [open, settings])

  if (!open) return null

  const parseOptionalInt = (raw: string, label: string): number | null => {
    const trimmed = raw.trim()
    if (!trimmed) return null
    if (!/^\d+$/.test(trimmed)) {
      throw new Error(`${label} must be a non-negative whole number`)
    }
    const parsed = Number(trimmed)
    if (!Number.isSafeInteger(parsed)) {
      throw new Error(`${label} is out of range`)
    }
    return parsed
  }

  const saveSettings = async (resetTheme = false) => {
    setBusy(true)
    setNotice(null)
    setError(null)
    try {
      const parsedContextWindow = parseContextWindow(contextWindow)
      if (!parsedContextWindow.ok) {
        throw new Error(
          parsedContextWindow.reason === "outOfRange"
            ? "Context window tokens is out of range"
            : "Context window tokens must be a non-negative whole number",
        )
      }
      const contextWindowTokens = parsedContextWindow.value
      const verbatimWindowTurns = parseOptionalInt(
        verbatimTurns,
        "Verbatim window turns",
      )
      const keep = parseOptionalInt(keepSessions, "Keep sessions count")
      const autoPruneDays = parseOptionalInt(pruneDays, "Auto-prune days")
      await updateSettings({
        resetTheme,
        context: {
          ...(settings?.context ?? {}),
          contextWindowTokens,
          verbatimWindowTurns,
          reasoningPruning,
          promptCaching,
          serviceTier: flexInference ? "flex" : "standard",
          effortLevels: settings?.context.effortLevels ?? [],
        },
        session: {
          keep,
          autoPruneDays,
        },
        sandbox: {
          requireForShell: requireShellSandbox,
          requireForScripts: requireScriptSandbox,
        },
      })
      if (resetTheme) {
        setNotice("Host theme reset.")
      } else {
        onClose()
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update settings")
    } finally {
      setBusy(false)
    }
  }

  const handleReloadHost = async () => {
    setBusy(true)
    setNotice(null)
    setError(null)
    try {
      const res = await reloadHost()
      setNotice(
        res.warnings.length > 0
          ? `Reloaded (${res.warnings.join("; ")})`
          : "Host configuration reloaded.",
      )
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to reload host")
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl!">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <DialogTitle>Settings</DialogTitle>
            {settings && !settings.configWritable && (
              <StatusBadge tone="warning">Config read-only</StatusBadge>
            )}
          </div>
          <DialogDescription>
            Adjust browser appearance, context retention, session pruning, and
            sandbox rules.
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[65svh] space-y-4 overflow-y-auto pr-1 text-xs">
          <SectionCard
            title="Browser Theme"
            actions={
              <Button
                type="button"
                variant="ghost"
                size="xs"
                disabled={busy}
                onClick={() => void saveSettings(true)}
              >
                Reset host theme
              </Button>
            }
          >
            <SegmentedControl
              ariaLabel="Browser theme"
              value={browserTheme}
              onChange={onSelectTheme}
              size="sm"
              className="grid w-full grid-cols-2 sm:grid-cols-4"
              options={BROWSER_THEME_OPTIONS.map(([key, label]) => ({
                value: key,
                label,
              }))}
            />
          </SectionCard>

          <SectionCard title="Context & Limits">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="space-y-1">
                <label
                  htmlFor={`${baseId}-ctx`}
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Context window tokens
                </label>
                <Input
                  id={`${baseId}-ctx`}
                  inputMode="numeric"
                  value={contextWindow}
                  onChange={(e) => setContextWindow(e.target.value)}
                  placeholder="Model default"
                />
                {contextWindowHint(contextWindow) && (
                  <p className="text-faint text-2xs">
                    {contextWindowHint(contextWindow)}
                  </p>
                )}
              </div>
              <div className="space-y-1">
                <label
                  htmlFor={`${baseId}-verbatim`}
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Verbatim window turns
                </label>
                <Input
                  id={`${baseId}-verbatim`}
                  inputMode="numeric"
                  value={verbatimTurns}
                  onChange={(e) => setVerbatimTurns(e.target.value)}
                  placeholder="4"
                />
              </div>
              <div className="space-y-1">
                <label
                  htmlFor={`${baseId}-keep`}
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Keep sessions count
                </label>
                <Input
                  id={`${baseId}-keep`}
                  inputMode="numeric"
                  value={keepSessions}
                  onChange={(e) => setKeepSessions(e.target.value)}
                  placeholder="Unlimited"
                />
              </div>
              <div className="space-y-1">
                <label
                  htmlFor={`${baseId}-prune`}
                  className="text-muted-foreground text-2xs block font-medium"
                >
                  Auto-prune days
                </label>
                <Input
                  id={`${baseId}-prune`}
                  inputMode="numeric"
                  value={pruneDays}
                  onChange={(e) => setPruneDays(e.target.value)}
                  placeholder="30"
                />
              </div>
            </div>
          </SectionCard>

          <SectionCard contentClassName="divide-border/60 divide-y px-4 py-1">
            <label
              htmlFor={`${baseId}-caching`}
              className="flex cursor-pointer items-center justify-between gap-3 py-2.5"
            >
              <span>Prompt caching</span>
              <Switch
                id={`${baseId}-caching`}
                checked={promptCaching}
                onCheckedChange={setPromptCaching}
              />
            </label>
            <label
              htmlFor={`${baseId}-flex`}
              className="flex cursor-pointer items-center justify-between gap-3 py-2.5"
            >
              <span>Flex inference (OpenAI, Gemini, OpenRouter)</span>
              <Switch
                id={`${baseId}-flex`}
                checked={flexInference}
                onCheckedChange={setFlexInference}
              />
            </label>
            <label
              htmlFor={`${baseId}-pruning`}
              className="flex cursor-pointer items-center justify-between gap-3 py-2.5"
            >
              <span>Reasoning pruning outside verbatim window</span>
              <Switch
                id={`${baseId}-pruning`}
                checked={reasoningPruning}
                onCheckedChange={setReasoningPruning}
              />
            </label>
            <label
              htmlFor={`${baseId}-shell-sandbox`}
              className="flex cursor-pointer items-center justify-between gap-3 py-2.5"
            >
              <span>Require sandbox for shell calls</span>
              <Switch
                id={`${baseId}-shell-sandbox`}
                checked={requireShellSandbox}
                onCheckedChange={setRequireShellSandbox}
              />
            </label>
            <label
              htmlFor={`${baseId}-script-sandbox`}
              className="flex cursor-pointer items-center justify-between gap-3 py-2.5"
            >
              <span>Require sandbox for skill scripts</span>
              <Switch
                id={`${baseId}-script-sandbox`}
                checked={requireScriptSandbox}
                onCheckedChange={setRequireScriptSandbox}
              />
            </label>
          </SectionCard>

          {settings && settings.permissionsSummary.length > 0 && (
            <div className="space-y-1.5">
              <span className="text-muted-foreground text-2xs block font-medium">
                Active Permission Rules
              </span>
              <ul className="border-hairline bg-surface text-faint text-2xs max-h-24 space-y-0.5 overflow-y-auto rounded-2xl border p-3 font-mono">
                {settings.permissionsSummary.map((rule, i) => (
                  <li key={i}>{rule}</li>
                ))}
              </ul>
            </div>
          )}

          {notice && <p className="text-success">{notice}</p>}
          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter className="flex-wrap justify-between gap-2">
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={busy}
              onClick={() => void handleReloadHost()}
            >
              <HugeiconsIcon
                icon={RefreshIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Reload host</span>
            </Button>
            {mode === "hub" && onOpenHubVault ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={busy}
                onClick={onOpenHubVault}
              >
                Open Hub Vault
              </Button>
            ) : (
              <Button
                type="button"
                variant="destructive"
                size="sm"
                disabled={busy}
                onClick={() => {
                  onClose()
                  onOpenVaultReset()
                }}
              >
                <HugeiconsIcon
                  icon={ShieldAlertIcon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
                <span>Reset vault</span>
              </Button>
            )}
          </div>
          <div className="flex items-center gap-2">
            <Button type="button" variant="outline" size="sm" onClick={onClose}>
              Cancel
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={busy || settings?.configWritable === false}
              onClick={() => void saveSettings(false)}
            >
              Save settings
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
