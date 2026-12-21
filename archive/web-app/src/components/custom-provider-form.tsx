import { useEffect, useId, useState } from "react"

import type {
  EffortDto,
  ProviderItemDto,
  SaveCustomProviderRequest,
} from "@/protocol/generated"

import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { contextWindowHint, parseContextWindow } from "@/lib/context-window.ts"

export const CUSTOM_PROVIDER_ADAPTERS: ReadonlyArray<{
  id: string
  label: string
}> = [
  { id: "openai", label: "OpenAI Compatible" },
  { id: "openai_resp", label: "OpenAI Responses" },
  { id: "anthropic", label: "Anthropic" },
  { id: "gemini", label: "Google Gemini" },
  { id: "open_router", label: "OpenRouter" },
  { id: "deepseek", label: "DeepSeek" },
  { id: "xai", label: "xAI" },
  { id: "mistral", label: "Mistral" },
  { id: "moonshot", label: "Moonshot" },
  { id: "zai", label: "Z.AI" },
  { id: "qwen_cloud", label: "Qwen Cloud" },
  { id: "ollama", label: "Ollama" },
]

const EFFORT_OPTIONS: ReadonlyArray<EffortDto> = [
  "low",
  "medium",
  "high",
  "extrahigh",
  "max",
]

export interface CustomProviderFormProps {
  initialProvider?: ProviderItemDto | null
  initialModel?: string | null
  initialContextWindow?: number | null
  initialEffort?: EffortDto | null
  initialTemperature?: number | null
  showSampling?: boolean
  busy: boolean
  error: string | null
  onCancel: () => void
  onDelete?: () => void
  onSubmit: (request: SaveCustomProviderRequest) => Promise<void>
}

export function CustomProviderForm({
  initialProvider,
  initialModel,
  initialContextWindow,
  initialEffort,
  initialTemperature,
  showSampling = true,
  busy,
  error,
  onCancel,
  onDelete,
  onSubmit,
}: CustomProviderFormProps) {
  const baseId = useId()
  const [name, setName] = useState(initialProvider?.displayName ?? "")
  const [providerId, setProviderId] = useState(initialProvider?.id ?? "")
  const [baseUrl, setBaseUrl] = useState(initialProvider?.baseUrl ?? "")
  const [adapter, setAdapter] = useState(initialProvider?.adapter ?? "openai")
  const [apiKey, setApiKey] = useState("")
  const [model, setModel] = useState(
    initialModel ?? initialProvider?.defaultModel ?? "",
  )
  const [contextWindow, setContextWindow] = useState(
    initialContextWindow != null ? String(initialContextWindow) : "",
  )
  const [effort, setEffort] = useState<EffortDto>(initialEffort ?? "medium")
  const [temperature, setTemperature] = useState(
    initialTemperature != null ? String(initialTemperature) : "",
  )
  const [localError, setLocalError] = useState<string | null>(null)

  useEffect(() => {
    setName(initialProvider?.displayName ?? "")
    setProviderId(initialProvider?.id ?? "")
    setBaseUrl(initialProvider?.baseUrl ?? "")
    setAdapter(initialProvider?.adapter ?? "openai")
    setApiKey("")
    setModel(initialModel ?? initialProvider?.defaultModel ?? "")
    setContextWindow(
      initialContextWindow != null ? String(initialContextWindow) : "",
    )
    setEffort(initialEffort ?? "medium")
    setTemperature(initialTemperature != null ? String(initialTemperature) : "")
    setLocalError(null)
  }, [
    initialProvider?.id,
    initialProvider?.displayName,
    initialProvider?.baseUrl,
    initialProvider?.adapter,
    initialProvider?.defaultModel,
    initialModel,
    initialContextWindow,
    initialEffort,
    initialTemperature,
  ])

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    setLocalError(null)
    if (!name.trim()) {
      setLocalError("Provider name is required")
      return
    }
    if (!baseUrl.trim()) {
      setLocalError("Base URL is required")
      return
    }
    let parsedTemp: number | null = null
    if (showSampling && temperature.trim() !== "") {
      const n = Number(temperature.trim())
      if (Number.isNaN(n) || n < 0 || n > 2) {
        setLocalError("Temperature must be between 0.0 and 2.0")
        return
      }
      parsedTemp = n
    }
    let parsedContextWindow: number | null = null
    if (contextWindow.trim() !== "") {
      const parsed = parseContextWindow(contextWindow)
      if (!parsed.ok) {
        setLocalError(
          parsed.reason === "outOfRange"
            ? "Max context is out of range"
            : "Max context must be a whole number of tokens",
        )
        return
      }
      parsedContextWindow = parsed.value
    }

    await onSubmit({
      id: providerId.trim() || null,
      displayName: name.trim(),
      adapter,
      baseUrl: baseUrl.trim(),
      apiKey: apiKey.trim() || null,
      requiresApiKey:
        apiKey.trim().length > 0
          ? true
          : initialProvider
            ? initialProvider.authKind !== "none"
            : false,
      model: model.trim() || null,
      contextWindowTokens: parsedContextWindow,
      effort: showSampling ? effort : null,
      temperature: showSampling ? parsedTemp : null,
    })
  }

  const adapterLabel =
    CUSTOM_PROVIDER_ADAPTERS.find((a) => a.id === adapter)?.label ?? adapter
  const shownError = localError ?? error

  return (
    <form onSubmit={(e) => void handleSubmit(e)} className="space-y-3">
      <div className="flex items-center justify-between gap-2">
        <div>
          <div className="text-foreground text-md font-semibold">
            {initialProvider ? "Edit custom provider" : "Add custom provider"}
          </div>
          <div className="text-faint text-2xs">
            Saved to host settings history so you can switch back anytime.
          </div>
        </div>
        <Button type="button" variant="ghost" size="xs" onClick={onCancel}>
          Back
        </Button>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <label
            htmlFor={`${baseId}-name`}
            className="text-muted-foreground text-2xs block font-medium"
          >
            Provider name
          </label>
          <Input
            id={`${baseId}-name`}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="My Provider"
            autoFocus
          />
        </div>

        <div className="space-y-1">
          <label
            htmlFor={`${baseId}-adapter`}
            className="text-muted-foreground text-2xs block font-medium"
          >
            Adapter
          </label>
          <Select value={adapter} onValueChange={(v) => v && setAdapter(v)}>
            <SelectTrigger id={`${baseId}-adapter`} className="w-full">
              <SelectValue>{adapterLabel}</SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              {CUSTOM_PROVIDER_ADAPTERS.map((opt) => (
                <SelectItem key={opt.id} value={opt.id}>
                  {opt.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      </div>

      <div className="space-y-1">
        <label
          htmlFor={`${baseId}-url`}
          className="text-muted-foreground text-2xs block font-medium"
        >
          Base URL
        </label>
        <Input
          id={`${baseId}-url`}
          value={baseUrl}
          onChange={(e) => setBaseUrl(e.target.value)}
          placeholder="https://api.example.com/v1/"
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <label
            htmlFor={`${baseId}-key`}
            className="text-muted-foreground text-2xs block font-medium"
          >
            API key (optional)
          </label>
          <Input
            id={`${baseId}-key`}
            type="password"
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            placeholder={
              initialProvider?.configured
                ? "Leave blank to keep saved key"
                : "sk-... (blank = keyless)"
            }
          />
        </div>

        <div className="space-y-1">
          <label
            htmlFor={`${baseId}-model`}
            className="text-muted-foreground text-2xs block font-medium"
          >
            Model
          </label>
          <Input
            id={`${baseId}-model`}
            value={model}
            onChange={(e) => setModel(e.target.value)}
            placeholder="model-id"
            className="font-mono"
          />
        </div>
      </div>

      <div className="space-y-1">
        <label
          htmlFor={`${baseId}-context-window`}
          className="text-muted-foreground text-2xs block font-medium"
        >
          Max context (tokens)
        </label>
        <Input
          id={`${baseId}-context-window`}
          value={contextWindow}
          onChange={(e) => setContextWindow(e.target.value)}
          placeholder="e.g. 128000 or 256K (blank = catalog default)"
          className="font-mono"
        />
        {contextWindowHint(contextWindow) && (
          <p className="text-faint text-2xs">
            {contextWindowHint(contextWindow)}
          </p>
        )}
      </div>

      {showSampling && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor={`${baseId}-effort`}
              className="text-muted-foreground text-2xs block font-medium"
            >
              Effort
            </label>
            <Select
              value={effort}
              onValueChange={(v) => v && setEffort(v as EffortDto)}
            >
              <SelectTrigger id={`${baseId}-effort`} className="w-full">
                <SelectValue>{effort}</SelectValue>
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
                {EFFORT_OPTIONS.map((opt) => (
                  <SelectItem key={opt} value={opt}>
                    {opt}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          <div className="space-y-1">
            <label
              htmlFor={`${baseId}-temp`}
              className="text-muted-foreground text-2xs block font-medium"
            >
              Temperature
            </label>
            <Input
              id={`${baseId}-temp`}
              value={temperature}
              onChange={(e) => setTemperature(e.target.value)}
              placeholder="0.0..2.0 (blank = tier default)"
              className="font-mono"
            />
          </div>
        </div>
      )}

      {shownError && <p className="text-destructive text-2xs">{shownError}</p>}

      <div className="flex items-center justify-between gap-2 pt-1">
        <div>
          {initialProvider?.isCustom && onDelete && (
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={busy}
              className="text-destructive"
              onClick={onDelete}
            >
              Delete provider
            </Button>
          )}
        </div>
        <div className="flex gap-2">
          <Button type="button" variant="outline" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button type="submit" size="sm" disabled={busy}>
            Save provider
          </Button>
        </div>
      </div>
    </form>
  )
}
