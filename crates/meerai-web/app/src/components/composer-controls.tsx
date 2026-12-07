import type { ReactNode } from "react"

import {
  AiBrain01Icon,
  ArrowDown01Icon,
  CloudIcon,
  CpuIcon,
  LockIcon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  SparklesIcon,
  ThermometerIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type {
  ApprovalModeDto,
  EffortDto,
  ModelItemDto,
} from "@/protocol/generated"

import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"
import { Separator } from "@/components/ui/separator.tsx"
import { cn } from "@/lib/utils.ts"

const DEFAULT_EFFORT_LEVELS: ReadonlyArray<EffortDto> = [
  "low",
  "medium",
  "high",
  "extrahigh",
  "max",
]

const TEMPERATURE_OPTIONS: ReadonlyArray<{
  value: number | null
  label: string
}> = [
  { value: null, label: "Auto (default)" },
  { value: 0, label: "0.0 · Deterministic" },
  { value: 0.2, label: "0.2 · Focused" },
  { value: 0.5, label: "0.5 · Balanced" },
  { value: 0.7, label: "0.7 · Creative" },
  { value: 1, label: "1.0 · Exploratory" },
]

function approvalToneClass(mode: ApprovalModeDto): string {
  if (mode === "plan") {
    return "bg-status-info-bg text-info hover:brightness-105"
  }
  if (mode === "auto") {
    return "bg-status-warning-bg text-warning hover:brightness-105"
  }
  return "text-muted-foreground hover:text-foreground"
}

function sameTemperature(a: number | null, b: number | null): boolean {
  if (a == null && b == null) return true
  if (a == null || b == null) return false
  return Math.abs(a - b) < 0.01
}

export interface ComposerControlsProps {
  model: string | null
  provider: string | null
  temperature: number | null
  effort: EffortDto | null
  effortLevels?: ReadonlyArray<EffortDto>
  approvalMode: ApprovalModeDto
  acpPreset?: string | null
  onOpenModelPicker?: () => void
  modelOptions?: ReadonlyArray<ModelItemDto>
  onModelMenuOpen?: () => void
  onSelectModel?: (provider: string, model: string) => void
  modelDisabled?: boolean
  modelTitle?: string
  onOpenProvider: () => void
  onChangeTemperature: (temperature: number | null) => void
  onChangeEffort: (effort: EffortDto | null) => void
  samplingDisabled?: boolean
  onCycleMode: () => void
  modeLocked?: boolean
  modeDisabled?: boolean
  modeTitle?: string
  extra?: ReactNode
}

export function ComposerControls({
  model,
  provider,
  temperature,
  effort,
  effortLevels = DEFAULT_EFFORT_LEVELS,
  approvalMode,
  acpPreset,
  onOpenModelPicker,
  modelOptions = [],
  onModelMenuOpen,
  onSelectModel,
  modelDisabled = false,
  modelTitle,
  onOpenProvider,
  onChangeTemperature,
  onChangeEffort,
  samplingDisabled = false,
  onCycleMode,
  modeLocked = false,
  modeDisabled = false,
  modeTitle,
  extra,
}: ComposerControlsProps) {
  const modelAriaLabel = `Model: ${model || "Not set"}${effort ? `, effort: ${effort}` : ""}`
  const tempLabel =
    temperature == null ? "temp auto" : `temp ${temperature.toFixed(1)}`
  const sortedModels = [...modelOptions].sort((a, b) => {
    const aMatch = provider && a.provider === provider ? 0 : 1
    const bMatch = provider && b.provider === provider ? 0 : 1
    if (aMatch !== bMatch) return aMatch - bMatch
    return a.provider.localeCompare(b.provider) || a.id.localeCompare(b.id)
  })

  return (
    <div className="flex flex-wrap items-center gap-1">
      {acpPreset ? (
        <StatusBadge tone="info" className="max-w-full">
          <span className="truncate">ACP · {acpPreset}</span>
        </StatusBadge>
      ) : (
        <>
          {onOpenModelPicker ? (
            <Button
              type="button"
              size="xs"
              variant="ghost"
              disabled={modelDisabled}
              className="max-w-full min-w-0 gap-1.5 rounded-full"
              aria-haspopup="dialog"
              aria-label={modelAriaLabel}
              title={modelTitle ?? `Switch model: ${model || "Not set"}`}
              onClick={onOpenModelPicker}
            >
              <HugeiconsIcon
                icon={CpuIcon}
                strokeWidth={2}
                className="text-muted-foreground size-3 shrink-0"
                aria-hidden="true"
              />
              <span className="text-2xs max-w-40 truncate font-mono">
                {model || "Select model"}
              </span>
            </Button>
          ) : (
            <DropdownMenu
              onOpenChange={(open) => {
                if (open) onModelMenuOpen?.()
              }}
            >
              <DropdownMenuTrigger
                render={
                  <Button
                    type="button"
                    size="xs"
                    variant="ghost"
                    disabled={modelDisabled}
                    className="max-w-full min-w-0 gap-1.5 rounded-full"
                    aria-label={modelAriaLabel}
                    title={modelTitle ?? `Select model: ${model || "Not set"}`}
                  >
                    <HugeiconsIcon
                      icon={CpuIcon}
                      strokeWidth={2}
                      className="text-muted-foreground size-3 shrink-0"
                      aria-hidden="true"
                    />
                    <span className="text-2xs max-w-40 truncate font-mono">
                      {model || "Select model"}
                    </span>
                    <HugeiconsIcon
                      icon={ArrowDown01Icon}
                      strokeWidth={2}
                      className="text-faint size-2.5 shrink-0"
                      aria-hidden="true"
                    />
                  </Button>
                }
              />
              <DropdownMenuContent
                side="top"
                align="start"
                className="max-h-72 w-64 overflow-y-auto"
              >
                {sortedModels.length === 0 ? (
                  <>
                    <DropdownMenuItem disabled className="text-xs">
                      No models available
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      className="text-xs"
                      onClick={onOpenProvider}
                    >
                      Open Hub Vault…
                    </DropdownMenuItem>
                  </>
                ) : (
                  sortedModels.map((item) => {
                    const active =
                      item.id === model &&
                      (!provider || item.provider === provider)
                    return (
                      <DropdownMenuItem
                        key={`${item.provider}:${item.id}`}
                        className="gap-2 text-xs"
                        onClick={() => onSelectModel?.(item.provider, item.id)}
                      >
                        <div className="min-w-0 flex-1">
                          <div className="truncate font-mono font-medium">
                            {item.displayName || item.id}
                          </div>
                          <div className="text-faint text-3xs truncate">
                            {item.provider}
                          </div>
                        </div>
                        {active && (
                          <HugeiconsIcon
                            icon={Tick02Icon}
                            strokeWidth={2}
                            className="text-primary ml-auto size-3.5 shrink-0"
                            aria-hidden="true"
                          />
                        )}
                      </DropdownMenuItem>
                    )
                  })
                )}
              </DropdownMenuContent>
            </DropdownMenu>
          )}

          <Button
            type="button"
            size="xs"
            variant="ghost"
            className="text-muted-foreground hover:text-foreground max-w-full min-w-0 gap-1 rounded-full"
            aria-haspopup="dialog"
            aria-label={`Provider: ${provider || "Not set"}`}
            title={`Manage provider: ${provider || "Not set"}`}
            onClick={onOpenProvider}
          >
            <HugeiconsIcon
              icon={CloudIcon}
              strokeWidth={2}
              className="size-3 shrink-0"
              aria-hidden="true"
            />
            <span className="text-2xs max-w-28 truncate">
              {provider || "Provider"}
            </span>
          </Button>

          <Separator
            orientation="vertical"
            className="mx-0.5 hidden h-3.5 sm:block"
          />

          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  disabled={samplingDisabled}
                  className="text-muted-foreground hover:text-foreground gap-1 rounded-full"
                  aria-label={`Temperature: ${temperature == null ? "auto" : temperature.toFixed(1)}`}
                  title="Set temperature"
                >
                  <HugeiconsIcon
                    icon={ThermometerIcon}
                    strokeWidth={2}
                    className="size-3 shrink-0"
                    aria-hidden="true"
                  />
                  <span className="text-2xs font-mono tabular-nums">
                    {tempLabel}
                  </span>
                </Button>
              }
            />
            <DropdownMenuContent side="top" align="start" className="w-52">
              {TEMPERATURE_OPTIONS.map((opt) => {
                const active = sameTemperature(temperature, opt.value)
                return (
                  <DropdownMenuItem
                    key={opt.value == null ? "auto" : String(opt.value)}
                    className="text-xs"
                    onClick={() => onChangeTemperature(opt.value)}
                  >
                    <span>{opt.label}</span>
                    {active && (
                      <HugeiconsIcon
                        icon={Tick02Icon}
                        strokeWidth={2}
                        className="text-primary ml-auto size-3.5"
                        aria-hidden="true"
                      />
                    )}
                  </DropdownMenuItem>
                )
              })}
            </DropdownMenuContent>
          </DropdownMenu>

          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  disabled={samplingDisabled}
                  className="text-muted-foreground hover:text-foreground gap-1 rounded-full"
                  aria-label={`Reasoning effort: ${effort ?? "auto"}`}
                  title="Set reasoning effort"
                >
                  <HugeiconsIcon
                    icon={AiBrain01Icon}
                    strokeWidth={2}
                    className="size-3 shrink-0"
                    aria-hidden="true"
                  />
                  <span className="text-2xs capitalize">
                    {effort ?? "effort auto"}
                  </span>
                </Button>
              }
            />
            <DropdownMenuContent side="top" align="start" className="w-44">
              <DropdownMenuItem
                className="text-xs"
                onClick={() => onChangeEffort(null)}
              >
                <span>Auto (default)</span>
                {effort == null && (
                  <HugeiconsIcon
                    icon={Tick02Icon}
                    strokeWidth={2}
                    className="text-primary ml-auto size-3.5"
                    aria-hidden="true"
                  />
                )}
              </DropdownMenuItem>
              {effortLevels.map((lvl) => {
                const active = effort === lvl
                return (
                  <DropdownMenuItem
                    key={lvl}
                    className="text-xs capitalize"
                    onClick={() => onChangeEffort(lvl)}
                  >
                    <span>{lvl}</span>
                    {active && (
                      <HugeiconsIcon
                        icon={Tick02Icon}
                        strokeWidth={2}
                        className="text-primary ml-auto size-3.5"
                        aria-hidden="true"
                      />
                    )}
                  </DropdownMenuItem>
                )
              })}
            </DropdownMenuContent>
          </DropdownMenu>

          <Separator
            orientation="vertical"
            className="mx-0.5 hidden h-3.5 sm:block"
          />
        </>
      )}

      <Button
        type="button"
        size="xs"
        variant="ghost"
        disabled={modeDisabled || modeLocked}
        className={cn(
          "gap-1 rounded-full capitalize",
          approvalToneClass(approvalMode),
        )}
        aria-label={
          modeLocked
            ? `Approval mode: ${approvalMode} (fixed)`
            : `Approval mode: ${approvalMode}. Cycle mode`
        }
        title={
          modeTitle ??
          (modeLocked
            ? "Orchestrator runs in fixed Auto mode"
            : "Cycle approval mode")
        }
        onClick={onCycleMode}
      >
        <HugeiconsIcon
          icon={
            approvalMode === "auto"
              ? ShieldAlertIcon
              : approvalMode === "plan"
                ? SparklesIcon
                : ShieldCheckIcon
          }
          strokeWidth={2}
          className="size-3 shrink-0"
          aria-hidden="true"
        />
        <span>{approvalMode}</span>
        {modeLocked && (
          <HugeiconsIcon
            icon={LockIcon}
            strokeWidth={2}
            className="size-2.5 opacity-75"
            aria-hidden="true"
          />
        )}
      </Button>

      {extra}
    </div>
  )
}
