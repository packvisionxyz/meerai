import {
  CpuIcon,
  Delete02Icon,
  EyeIcon,
  Key01Icon,
  Search01Icon,
  Tick02Icon,
  Wrench01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useMemo, useState } from "react"

import type {
  EffortDto,
  ModelItemDto,
  ProvidersResponse,
} from "@/protocol/generated"

import { EmptyPanel } from "@/components/empty-panel.tsx"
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
import { Separator } from "@/components/ui/separator.tsx"
import { contextWindowHint, parseContextWindow } from "@/lib/context-window.ts"
import { localServerHint } from "@/lib/local-server.ts"
import { cn } from "@/lib/utils.ts"

export interface ModelPickerTarget {
  provider: string | null
  model: string | null
  effort: EffortDto | null
  temperature: number | null
}

export interface ModelPickerDialogProps {
  open: boolean
  target: ModelPickerTarget | null
  providersData: ProvidersResponse | null
  availableEfforts?: ReadonlyArray<EffortDto>
  providersButtonLabel?: string
  onLoadProviders: () => Promise<ProvidersResponse>
  onSelectModel: (provider: string, model: string) => Promise<void>
  onChangeEffort: (effort: EffortDto) => Promise<void>
  onChangeTemperature: (temperature: number | null) => Promise<void>
  onChangeContextWindow?: (
    provider: string,
    model: string,
    contextWindowTokens: number | null,
  ) => Promise<void>
  onForgetModel?: (provider: string, model: string) => Promise<void>
  onOpenProviders: (providerId?: string) => void
  onClose: () => void
}

const DEFAULT_EFFORTS: ReadonlyArray<EffortDto> = [
  "low",
  "medium",
  "high",
  "extrahigh",
  "max",
]

export function SharedModelPickerDialog({
  open,
  target,
  providersData,
  availableEfforts = DEFAULT_EFFORTS,
  providersButtonLabel = "Configure providers",
  onLoadProviders,
  onSelectModel,
  onChangeEffort,
  onChangeTemperature,
  onChangeContextWindow,
  onForgetModel,
  onOpenProviders,
  onClose,
}: ModelPickerDialogProps) {
  const [query, setQuery] = useState("")
  const [tempDraft, setTempDraft] = useState("")
  const [contextDraft, setContextDraft] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setTempDraft(target?.temperature != null ? String(target.temperature) : "")
    setError(null)
    void onLoadProviders().catch((err) =>
      setError(err instanceof Error ? err.message : "Failed to load models"),
    )
  }, [open, target?.temperature, onLoadProviders])

  const activeContextWindow = useMemo(() => {
    if (!target?.provider || !target?.model) return null
    return (
      (providersData?.models ?? []).find(
        (m) => m.provider === target.provider && m.id === target.model,
      )?.contextWindowTokens ?? null
    )
  }, [providersData?.models, target?.provider, target?.model])

  useEffect(() => {
    if (!open) return
    setContextDraft(
      activeContextWindow != null ? String(activeContextWindow) : "",
    )
  }, [open, activeContextWindow, target?.provider, target?.model])

  const providerMap = useMemo(() => {
    const map = new Map<string, { displayName: string; configured: boolean }>()
    for (const p of providersData?.providers ?? []) {
      map.set(p.id, { displayName: p.displayName, configured: p.configured })
    }
    return map
  }, [providersData])

  const filteredModels = useMemo(() => {
    const list = providersData?.models ?? []
    const q = query.trim().toLowerCase()
    const matching = q
      ? list.filter(
          (m) =>
            m.id.toLowerCase().includes(q) ||
            m.displayName.toLowerCase().includes(q) ||
            m.provider.toLowerCase().includes(q),
        )
      : list
    return [...matching].sort((a, b) => {
      const aConf = providerMap.get(a.provider)?.configured ? 0 : 1
      const bConf = providerMap.get(b.provider)?.configured ? 0 : 1
      if (aConf !== bConf) return aConf - bConf
      return a.provider.localeCompare(b.provider) || a.id.localeCompare(b.id)
    })
  }, [providersData, query, providerMap])

  const recentPairs = useMemo(() => {
    const out: Array<{ provider: string; model: string }> = []
    const rec = providersData?.recentModels ?? {}
    for (const [provider, models] of Object.entries(rec)) {
      for (const model of models) {
        out.push({ provider, model })
      }
    }
    return out
  }, [providersData])

  const activeProvider = useMemo(
    () =>
      providersData?.providers.find((p) => p.id === target?.provider) ?? null,
    [providersData, target?.provider],
  )

  const customModelChoice = useMemo(() => {
    const trimmed = query.trim()
    if (!trimmed) return null
    const slash = trimmed.indexOf("/")
    let provider = target?.provider ?? null
    let model = trimmed
    if (slash > 0) {
      const prefix = trimmed.slice(0, slash).trim()
      const rest = trimmed.slice(slash + 1).trim()
      if (providerMap.has(prefix) && rest) {
        provider = prefix
        model = rest
      }
    }
    if (!provider || !model) return null
    const exactMatch = (providersData?.models ?? []).some(
      (item) => item.provider === provider && item.id === model,
    )
    return exactMatch ? null : { provider, model }
  }, [query, target?.provider, providerMap, providersData?.models])

  const [localModelDraft, setLocalModelDraft] = useState("")

  const parsedContextDraft = useMemo(() => {
    const parsed = parseContextWindow(contextDraft)
    return parsed.ok ? parsed.value : null
  }, [contextDraft])

  const localHint = useMemo(
    () => localServerHint(activeProvider, localModelDraft, parsedContextDraft),
    [activeProvider, localModelDraft, parsedContextDraft],
  )
  useEffect(() => {
    if (!open) return
    setLocalModelDraft("")
  }, [open, target?.provider])

  if (!open) return null

  const applyModelChoice = async (provider: string, model: string) => {
    if (!target || busy) return
    setBusy(true)
    setError(null)
    try {
      await onSelectModel(provider, model)
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to switch model")
    } finally {
      setBusy(false)
    }
  }

  const handleForgetModel = async (provider: string, model: string) => {
    if (!onForgetModel) return
    try {
      await onForgetModel(provider, model)
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to forget model")
    }
  }

  const handleEffort = async (effort: EffortDto) => {
    if (!target || busy) return
    setBusy(true)
    setError(null)
    try {
      await onChangeEffort(effort)
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update effort")
    } finally {
      setBusy(false)
    }
  }

  const handleApplyTemp = async () => {
    if (!target || busy) return
    const val = tempDraft.trim() === "" ? null : Number(tempDraft.trim())
    if (val !== null && (Number.isNaN(val) || val < 0 || val > 2)) {
      setError("Temperature must be between 0.0 and 2.0")
      return
    }
    setBusy(true)
    setError(null)
    try {
      await onChangeTemperature(val)
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to update temperature",
      )
    } finally {
      setBusy(false)
    }
  }

  const handleApplyContext = async () => {
    if (!target?.provider || !target?.model || !onChangeContextWindow || busy) {
      return
    }
    const raw = contextDraft.trim()
    let value: number | null = null
    if (raw !== "") {
      const parsed = parseContextWindow(raw)
      if (!parsed.ok) {
        setError(
          parsed.reason === "outOfRange"
            ? "Max context is out of range"
            : "Max context must be a whole number of tokens",
        )
        return
      }
      value = parsed.value
    }
    setBusy(true)
    setError(null)
    try {
      await onChangeContextWindow(target.provider, target.model, value)
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to update max context",
      )
    } finally {
      setBusy(false)
    }
  }

  const renderModelRow = (m: ModelItemDto) => {
    const active = target?.provider === m.provider && target?.model === m.id
    const provInfo = providerMap.get(m.provider)
    return (
      <button
        key={`${m.provider}/${m.id}`}
        type="button"
        disabled={busy}
        onClick={() => void applyModelChoice(m.provider, m.id)}
        className={cn(
          "flex w-full items-center gap-2.5 rounded-xl border px-3 py-2 text-left text-xs transition-colors",
          active
            ? "border-hairline bg-surface-active text-foreground"
            : "hover:bg-surface-hover border-transparent",
        )}
      >
        <span className="flex w-4 shrink-0 justify-center">
          {active && (
            <HugeiconsIcon
              icon={Tick02Icon}
              strokeWidth={2}
              className="text-primary size-3.5"
              aria-hidden="true"
            />
          )}
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="text-foreground truncate font-mono font-medium">
              {m.id}
            </span>
            <StatusBadge tone={provInfo?.configured ? "success" : "secondary"}>
              {m.provider}
            </StatusBadge>
          </div>
          {m.displayName !== m.id && (
            <div className="text-faint text-2xs truncate">{m.displayName}</div>
          )}
        </div>
        <div className="text-faint text-2xs flex shrink-0 items-center gap-2 tabular-nums">
          {m.supportsReasoning && (
            <HugeiconsIcon
              icon={CpuIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-label="Reasoning"
            />
          )}
          {m.supportsVision && (
            <HugeiconsIcon
              icon={EyeIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-label="Vision"
            />
          )}
          {m.supportsTools && (
            <HugeiconsIcon
              icon={Wrench01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-label="Tools"
            />
          )}
          {m.contextWindowTokens && (
            <span className="font-mono">
              {Math.round(m.contextWindowTokens / 1000)}k
            </span>
          )}
        </div>
      </button>
    )
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <DialogTitle>Model & Sampling</DialogTitle>
          <DialogDescription>
            Choose a model for this session or configure reasoning effort and
            temperature.
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[65svh] space-y-3.5 overflow-y-auto text-xs">
          {target && (
            <div className="border-hairline bg-surface-subtle/70 flex flex-wrap items-center gap-3 rounded-2xl border p-3">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-muted-foreground mr-1 font-medium">
                  Effort
                </span>
                {availableEfforts.map((eff) => (
                  <Button
                    key={eff}
                    type="button"
                    size="xs"
                    variant={target.effort === eff ? "default" : "outline"}
                    onClick={() => void handleEffort(eff)}
                  >
                    {eff}
                  </Button>
                ))}
              </div>
              <div className="ml-auto flex items-center gap-1.5">
                <label
                  htmlFor="model-picker-temp"
                  className="text-muted-foreground font-medium"
                >
                  Temp
                </label>
                <Input
                  id="model-picker-temp"
                  value={tempDraft}
                  onChange={(e) => setTempDraft(e.target.value)}
                  placeholder="default"
                  className="w-20 font-mono"
                />
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() => void handleApplyTemp()}
                >
                  Apply
                </Button>
              </div>
            </div>
          )}

          {target?.provider && target?.model && onChangeContextWindow && (
            <div className="border-hairline bg-surface-subtle/70 flex flex-wrap items-center gap-3 rounded-2xl border p-3">
              <label
                htmlFor="model-picker-context"
                className="text-muted-foreground font-medium"
              >
                Max context (tokens)
              </label>
              <Input
                id="model-picker-context"
                value={contextDraft}
                onChange={(e) => setContextDraft(e.target.value)}
                placeholder="catalog default"
                className="w-40 font-mono"
              />
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => void handleApplyContext()}
              >
                Apply
              </Button>
              {contextWindowHint(contextDraft) && (
                <span className="text-faint text-2xs">
                  {contextWindowHint(contextDraft)}
                </span>
              )}
            </div>
          )}

          {localHint && (
            <div className="border-hairline bg-surface-subtle/70 space-y-2 rounded-2xl border p-3">
              <div className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
                Local model
              </div>
              <div className="flex gap-2">
                <Input
                  aria-label="Hugging Face repository"
                  value={localModelDraft}
                  onChange={(e) => setLocalModelDraft(e.target.value)}
                  placeholder={`Hugging Face repo, e.g. ${localHint.placeholder}`}
                  className="font-mono"
                  onKeyDown={(e) => {
                    if (e.key !== "Enter") return
                    const typed = localModelDraft.trim()
                    if (!typed) return
                    void applyModelChoice(target?.provider ?? "", typed)
                  }}
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={busy || !localModelDraft.trim()}
                  onClick={() =>
                    void applyModelChoice(
                      target?.provider ?? "",
                      localModelDraft.trim(),
                    )
                  }
                >
                  Use
                </Button>
              </div>
              <div className="space-y-1">
                <div className="text-muted-foreground text-2xs font-medium">
                  {localHint.label}
                </div>
                <code className="text-2xs text-foreground block font-mono break-all">
                  {localHint.command ?? "Type a model to see the command."}
                </code>
              </div>
            </div>
          )}

          <div className="relative">
            <HugeiconsIcon
              icon={Search01Icon}
              strokeWidth={2}
              className="text-faint pointer-events-none absolute top-1/2 left-3.5 size-3.5 -translate-y-1/2"
              aria-hidden="true"
            />
            <Input
              aria-label="Filter models or providers"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter models or providers…"
              className="pl-9"
              autoFocus
            />
          </div>

          {customModelChoice && (
            <div className="border-hairline bg-surface-subtle/70 flex items-center justify-between gap-2 rounded-xl border px-3 py-2">
              <span className="text-muted-foreground truncate font-mono">
                Use{" "}
                <strong className="text-foreground">
                  {customModelChoice.provider}/{customModelChoice.model}
                </strong>
              </span>
              <Button
                type="button"
                size="xs"
                disabled={busy}
                onClick={() =>
                  void applyModelChoice(
                    customModelChoice.provider,
                    customModelChoice.model,
                  )
                }
              >
                Use model
              </Button>
            </div>
          )}

          {recentPairs.length > 0 && !query && (
            <div className="space-y-1.5">
              <div className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
                Recent
              </div>
              <div className="flex flex-wrap gap-1.5">
                {recentPairs.map((pair) => (
                  <div
                    key={`${pair.provider}/${pair.model}`}
                    className="border-hairline bg-surface-subtle inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1"
                  >
                    <button
                      type="button"
                      onClick={() =>
                        void applyModelChoice(pair.provider, pair.model)
                      }
                      className="text-foreground hover:text-primary text-2xs font-mono"
                    >
                      {pair.provider}/{pair.model}
                    </button>
                    {onForgetModel && (
                      <button
                        type="button"
                        aria-label={`Forget ${pair.provider}/${pair.model}`}
                        onClick={() =>
                          void handleForgetModel(pair.provider, pair.model)
                        }
                        className="text-faint hover:text-destructive rounded-full p-0.5 transition-colors"
                      >
                        <HugeiconsIcon
                          icon={Delete02Icon}
                          strokeWidth={2}
                          className="size-3"
                          aria-hidden="true"
                        />
                      </button>
                    )}
                  </div>
                ))}
              </div>
              <Separator className="my-2" />
            </div>
          )}

          <div className="max-h-72 space-y-1 overflow-y-auto pr-1">
            {filteredModels.map(renderModelRow)}
            {filteredModels.length === 0 && (
              <EmptyPanel title="No matching models." className="py-6" />
            )}
          </div>

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter className="justify-between">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => {
              onClose()
              onOpenProviders(target?.provider ?? undefined)
            }}
          >
            <HugeiconsIcon
              icon={Key01Icon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
            <span>{providersButtonLabel}</span>
          </Button>
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
