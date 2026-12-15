import {
  type ReactNode,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react"

import type {
  ProvidersResponse,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { Pending } from "@/components/pending.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import * as hubApi from "@/transport/hub-api.ts"

const EMPTY_VALUE = "__default__"
const EFFORT_OPTIONS = ["low", "medium", "high", "xhigh", "max"] as const

export interface WorkspaceModelsSectionProps {
  workspace: string
  catalog: WorkspaceCatalogDto | null
  providers: ProvidersResponse | null
  onProvidersLoaded: (providers: ProvidersResponse) => void
  onCatalogUpdated: (catalog: WorkspaceCatalogDto) => void
  onOpenProviders: () => void
  onError: (msg: string) => void
}

interface ModelDraft {
  provider: string
  model: string
  effort: string
  temperature: string
}

function parseTemperature(raw: string): number | null | "invalid" {
  const trimmed = raw.trim()
  if (!trimmed) return null
  const value = Number(trimmed)
  if (!Number.isFinite(value) || value < 0 || value > 2) return "invalid"
  return value
}

function draftFromCatalog(catalog: WorkspaceCatalogDto | null): ModelDraft {
  return {
    provider: catalog?.default_provider ?? "",
    model: catalog?.default_model ?? "",
    effort: catalog?.default_effort ?? "",
    temperature:
      catalog?.default_temperature != null
        ? String(catalog.default_temperature)
        : "",
  }
}

function Field({
  label,
  htmlFor,
  hint,
  children,
}: {
  label: string
  htmlFor: string
  hint?: string
  children: ReactNode
}) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between gap-2">
        <label
          htmlFor={htmlFor}
          className="text-muted-foreground text-2xs block font-medium"
        >
          {label}
        </label>
        {hint && <span className="text-faint text-3xs">{hint}</span>}
      </div>
      {children}
    </div>
  )
}

export function WorkspaceModelsSection({
  workspace,
  catalog,
  providers,
  onProvidersLoaded,
  onCatalogUpdated,
  onOpenProviders,
  onError,
}: WorkspaceModelsSectionProps) {
  return (
    <WorkspaceModelsContent
      key={workspace}
      workspace={workspace}
      catalog={catalog}
      providers={providers}
      onProvidersLoaded={onProvidersLoaded}
      onCatalogUpdated={onCatalogUpdated}
      onOpenProviders={onOpenProviders}
      onError={onError}
    />
  )
}

function WorkspaceModelsContent({
  workspace,
  catalog,
  providers,
  onProvidersLoaded,
  onCatalogUpdated,
  onOpenProviders,
  onError,
}: WorkspaceModelsSectionProps) {
  const [draft, setDraft] = useState<ModelDraft | null>(null)
  const [saving, setSaving] = useState(false)
  const [savedNote, setSavedNote] = useState<string | null>(null)
  const [confirmApply, setConfirmApply] = useState(false)

  const providerSelectId = useId()
  const modelSelectId = useId()
  const effortSelectId = useId()
  const temperatureInputId = useId()

  const onProvidersLoadedRef = useRef(onProvidersLoaded)
  useEffect(() => {
    onProvidersLoadedRef.current = onProvidersLoaded
  }, [onProvidersLoaded])

  useEffect(() => {
    if (providers) return
    let cancelled = false
    void hubApi
      .fetchHubProviders()
      .then((res) => {
        if (!cancelled) onProvidersLoadedRef.current(res)
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [providers])

  const baseline = draftFromCatalog(catalog)
  const values = draft ?? baseline
  const { provider, model, effort, temperature } = values
  const dirty =
    draft !== null &&
    (provider !== baseline.provider ||
      model !== baseline.model ||
      effort !== baseline.effort ||
      temperature.trim() !== baseline.temperature.trim())

  const patch = (next: Partial<ModelDraft>) => {
    setSavedNote(null)
    setDraft({ ...values, ...next })
  }

  const availableModels = useMemo(() => {
    const list = (providers?.models ?? []).filter(
      (m) => !provider || m.provider === provider,
    )
    return [...list].sort(
      (a, b) =>
        a.provider.localeCompare(b.provider) || a.id.localeCompare(b.id),
    )
  }, [providers?.models, provider])

  const modelValue = useMemo(() => {
    if (!model) return EMPTY_VALUE
    const match = (providers?.models ?? []).find(
      (m) => m.id === model && (!provider || m.provider === provider),
    )
    return match ? `${match.provider}/${match.id}` : model
  }, [model, provider, providers?.models])

  const matchedProvider = (providers?.providers ?? []).find(
    (p) => p.id === provider,
  )
  const providerLabel = matchedProvider
    ? `${matchedProvider.displayName} (${matchedProvider.statusBadge})`
    : provider || "Host default"
  const unknownProvider = Boolean(provider) && !matchedProvider
  const unknownModel =
    Boolean(model) && !availableModels.some((m) => m.id === model)

  const effortChoices = useMemo(() => {
    if (!effort || (EFFORT_OPTIONS as readonly string[]).includes(effort)) {
      return [...EFFORT_OPTIONS]
    }
    return [effort, ...EFFORT_OPTIONS]
  }, [effort])

  const save = async (apply: boolean) => {
    if (saving) return
    const parsedTemp = parseTemperature(temperature)
    if (parsedTemp === "invalid") {
      onError("Temperature must be between 0.0 and 2.0")
      return
    }
    setSaving(true)
    try {
      const next = await hubApi.updateWorkspaceModels({
        workspace,
        default_provider: provider || null,
        default_model: model || null,
        default_effort: effort || null,
        default_temperature: parsedTemp,
        apply_to_agents: apply,
      })
      onCatalogUpdated(next)
      setDraft(null)
      setSavedNote(apply ? "Applied to all agents" : "Defaults saved")
    } catch (err) {
      onError(err instanceof Error ? err.message : "Model update failed")
    } finally {
      setSaving(false)
    }
  }

  const handleSave = () => {
    if (!dirty) return
    void save(false)
  }

  const handleApplyAll = () => {
    if (parseTemperature(temperature) === "invalid") {
      onError("Temperature must be between 0.0 and 2.0")
      return
    }
    setConfirmApply(true)
  }

  return (
    <>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="Provider" htmlFor={providerSelectId}>
          <Select
            value={provider || EMPTY_VALUE}
            onValueChange={(v) =>
              patch({
                provider: !v || v === EMPTY_VALUE ? "" : v,
                model: "",
              })
            }
          >
            <SelectTrigger
              id={providerSelectId}
              aria-label="Default provider"
              className="w-full"
            >
              <SelectValue>{providerLabel}</SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              <SelectItem value={EMPTY_VALUE}>Host default</SelectItem>
              {unknownProvider && (
                <SelectItem value={provider}>{provider}</SelectItem>
              )}
              {(providers?.providers ?? []).map((p) => (
                <SelectItem key={p.id} value={p.id}>
                  {p.displayName} ({p.statusBadge})
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>

        <Field label="Model" htmlFor={modelSelectId}>
          <Select
            value={modelValue}
            onValueChange={(v) => {
              if (!v || v === EMPTY_VALUE) {
                patch({ model: "" })
                return
              }
              const picked = availableModels.find(
                (m) => `${m.provider}/${m.id}` === v,
              )
              if (picked) {
                patch({ provider: picked.provider, model: picked.id })
                return
              }
              patch({ model: v })
            }}
          >
            <SelectTrigger
              id={modelSelectId}
              aria-label="Default model"
              className="w-full"
            >
              <SelectValue>{model || "Provider default"}</SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              <SelectItem value={EMPTY_VALUE}>Provider default</SelectItem>
              {unknownModel && (
                <SelectItem value={modelValue}>{model}</SelectItem>
              )}
              {availableModels.map((m) => (
                <SelectItem
                  key={`${m.provider}/${m.id}`}
                  value={`${m.provider}/${m.id}`}
                >
                  {provider ? m.id : `${m.provider} · ${m.id}`}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>

        <Field label="Reasoning effort" htmlFor={effortSelectId}>
          <Select
            value={effort || EMPTY_VALUE}
            onValueChange={(v) =>
              patch({ effort: !v || v === EMPTY_VALUE ? "" : v })
            }
          >
            <SelectTrigger
              id={effortSelectId}
              aria-label="Default reasoning effort"
              className="w-full"
            >
              <SelectValue>{effort || "Auto (default)"}</SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              <SelectItem value={EMPTY_VALUE}>Auto (default)</SelectItem>
              {effortChoices.map((eff) => (
                <SelectItem key={eff} value={eff}>
                  {eff}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>

        <Field
          label="Temperature"
          htmlFor={temperatureInputId}
          hint="0.0 – 2.0"
        >
          <Input
            id={temperatureInputId}
            aria-label="Default temperature"
            inputMode="decimal"
            value={temperature}
            onChange={(e) => patch({ temperature: e.target.value })}
            placeholder="Auto (default)"
          />
        </Field>
      </div>

      <div className="flex flex-wrap items-center gap-2 pt-1">
        <Button
          type="button"
          size="sm"
          disabled={!dirty || saving || !catalog}
          onClick={handleSave}
        >
          {saving ? "Saving…" : "Save defaults"}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={saving || !catalog}
          onClick={handleApplyAll}
        >
          {dirty ? "Save & apply to all agents" : "Apply to all agents"}
        </Button>
        {dirty && (
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={saving}
            onClick={() => {
              setDraft(null)
              setSavedNote(null)
            }}
          >
            Reset
          </Button>
        )}
        <Button
          type="button"
          size="sm"
          variant="outline"
          className="sm:ml-auto"
          onClick={onOpenProviders}
        >
          Configure providers
        </Button>
      </div>

      {(saving || dirty || savedNote) && (
        <div className="min-h-4 text-xs">
          {saving ? (
            <Pending status="pending" label="Saving defaults…" />
          ) : dirty ? (
            <span className="text-muted-foreground">Unsaved changes</span>
          ) : savedNote ? (
            <Pending status="ok" label={savedNote} />
          ) : null}
        </div>
      )}

      <ConfirmDialog
        open={confirmApply}
        title="Apply defaults to all agents?"
        description="This saves these defaults and clears per-agent provider, model, effort, and temperature overrides so every agent inherits them."
        confirmLabel="Clear overrides & apply"
        destructive
        onCancel={() => setConfirmApply(false)}
        onConfirm={() => {
          setConfirmApply(false)
          void save(true)
        }}
      />
    </>
  )
}
