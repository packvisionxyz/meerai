import type {
  ApprovalModeDto,
  EffortDto,
  ServiceTierDto,
} from "@/protocol/generated"

import { getWebCore } from "@/wasm/index.ts"

import type { ControlPanelTab } from "./workbench-reducer.ts"

export type SlashCommandIntent =
  | { kind: "newSession" }
  | { kind: "switchWorkspace"; path?: string }
  | { kind: "openSessions" }
  | { kind: "closeSession" }
  | { kind: "deleteSession" }
  | { kind: "forkSession"; turnId?: string }
  | { kind: "btwSession"; text?: string }
  | { kind: "cancelSession" }
  | { kind: "compactSession"; focus: string | null }
  | { kind: "resetSession" }
  | { kind: "openRewind" }
  | { kind: "setMode"; mode: ApprovalModeDto }
  | { kind: "cycleMode" }
  | { kind: "openModelPicker" }
  | { kind: "openProviders" }
  | { kind: "setEffort"; effort: EffortDto }
  | { kind: "setTemperature"; temperature: number }
  | { kind: "cycleTemperature" }
  | { kind: "showServiceTier" }
  | { kind: "setServiceTier"; tier: ServiceTierDto }
  | { kind: "applyAgent"; name: string }
  | { kind: "applySkill"; name: string }
  | { kind: "openDiff"; path?: string }
  | { kind: "openSearch"; query?: string }
  | { kind: "openMcp" }
  | { kind: "toggleDiagnose" }
  | { kind: "openSettings" }
  | { kind: "setTheme"; themeName?: string }
  | { kind: "reloadHost" }
  | { kind: "openHelp" }
  | { kind: "openTerminal" }
  | { kind: "openRuns" }
  | { kind: "openVaultReset" }
  | { kind: "openControlPanel"; tab: ControlPanelTab }
  | { kind: "runShell"; command: string }
  | { kind: "runHostAction"; command: string }
  | { kind: "showUsageError"; message: string }

const CONTROL_TAB_BY_CMD: Record<string, ControlPanelTab> = {
  context: "context",
  ctx: "context",
  loop: "loop",
  memory: "memory",
  routing: "routing",
  routes: "routing",
  packs: "packs",
  pack: "packs",
  definitions: "packs",
  subagent: "subagent",
  subagents: "subagent",
}

const VALID_EFFORTS = new Set<EffortDto>([
  "low",
  "medium",
  "high",
  "extrahigh",
  "max",
])

function parseMode(arg: string): ApprovalModeDto | null {
  const lower = arg.trim().toLowerCase()
  if (lower === "ask" || lower === "auto" || lower === "plan") return lower
  return null
}

function normalizeCommandName(raw: string): string {
  const lower = raw.trim().toLowerCase()
  return lower.startsWith("/") ? lower.slice(1) : lower
}

export function resolveSlashCommand(
  rawInput: string,
): SlashCommandIntent | null {
  const trimmed = rawInput.trim()
  if (!trimmed) return null

  if (trimmed.startsWith("!")) {
    const command = trimmed.slice(1).trim()
    if (!command) {
      return { kind: "showUsageError", message: "Usage: !<shell command>" }
    }
    return { kind: "runShell", command }
  }

  if (!trimmed.startsWith("/")) return null

  const parsed = getWebCore().parseSlashCommand(trimmed)
  if (!parsed) {
    return {
      kind: "showUsageError",
      message: `Unknown or malformed command: ${trimmed}`,
    }
  }

  const name = normalizeCommandName(parsed.canonical ?? parsed.command)
  const arg = parsed.arg.trim()

  if (name in CONTROL_TAB_BY_CMD) {
    if (
      arg.length > 0 &&
      (name === "memory" ||
        name === "loop" ||
        name === "packs" ||
        name === "pack" ||
        name === "routing" ||
        name === "routes" ||
        name === "subagent" ||
        name === "subagents")
    ) {
      return { kind: "runHostAction", command: trimmed }
    }
    return { kind: "openControlPanel", tab: CONTROL_TAB_BY_CMD[name] }
  }

  switch (name) {
    case "new":
      return { kind: "newSession" }
    case "cd":
      return { kind: "switchWorkspace", path: arg || undefined }
    case "open":
    case "sessions":
      return { kind: "openSessions" }
    case "close":
    case "quit":
    case "q":
      return { kind: "closeSession" }
    case "delete":
      return { kind: "deleteSession" }
    case "fork":
      return { kind: "forkSession", turnId: arg || undefined }
    case "btw":
      return { kind: "btwSession", text: arg || undefined }
    case "cancel":
      return { kind: "cancelSession" }
    case "compact":
      return { kind: "compactSession", focus: arg || null }
    case "reset":
    case "clear":
      return { kind: "resetSession" }
    case "rewind":
      return { kind: "openRewind" }
    case "diagnose":
      return { kind: "toggleDiagnose" }
    case "plan":
      return { kind: "setMode", mode: "plan" }
    case "auto":
      return { kind: "setMode", mode: "auto" }
    case "ask":
      return { kind: "setMode", mode: "ask" }
    case "mode": {
      if (!arg) return { kind: "cycleMode" }
      const mode = parseMode(arg)
      return mode
        ? { kind: "setMode", mode }
        : { kind: "showUsageError", message: "Usage: /mode [ask|auto|plan]" }
    }
    case "model":
    case "sampling":
      return { kind: "openModelPicker" }
    case "auth":
    case "connect":
    case "provider":
    case "providers":
      return { kind: "openProviders" }
    case "effort": {
      const level = (
        arg.toLowerCase() === "xhigh" ? "extrahigh" : arg.toLowerCase()
      ) as EffortDto
      if (!VALID_EFFORTS.has(level)) {
        return {
          kind: "showUsageError",
          message: "Usage: /effort <low|medium|high|extrahigh|max>",
        }
      }
      return { kind: "setEffort", effort: level }
    }
    case "temp":
    case "temperature": {
      if (!arg) return { kind: "cycleTemperature" }
      const value = Number(arg)
      if (Number.isNaN(value) || value < 0 || value > 2) {
        return { kind: "showUsageError", message: "Usage: /temp <0.0..2.0>" }
      }
      return { kind: "setTemperature", temperature: value }
    }
    case "tier": {
      if (!arg) return { kind: "showServiceTier" }
      const lower = arg.toLowerCase()
      if (lower === "standard" || lower === "default" || lower === "auto") {
        return { kind: "setServiceTier", tier: "standard" }
      }
      if (lower === "flex") {
        return { kind: "setServiceTier", tier: "flex" }
      }
      return {
        kind: "showUsageError",
        message: "Usage: /tier [standard|flex]",
      }
    }
    case "agent":
      if (!arg)
        return { kind: "showUsageError", message: "Usage: /agent <name>" }
      return { kind: "applyAgent", name: arg }
    case "agents":
      return { kind: "openControlPanel", tab: "packs" }
    case "skill":
      if (!arg)
        return { kind: "showUsageError", message: "Usage: /skill <name>" }
      return { kind: "applySkill", name: arg }
    case "skills":
      return { kind: "openControlPanel", tab: "packs" }
    case "diff":
      return { kind: "openDiff", path: arg || undefined }
    case "search":
    case "find":
    case "grep":
    case "tv":
    case "files":
      return { kind: "openSearch", query: arg || undefined }
    case "mcp":
      return arg
        ? { kind: "runHostAction", command: trimmed }
        : { kind: "openMcp" }
    case "settings":
      return { kind: "openSettings" }
    case "theme":
      return { kind: "setTheme", themeName: arg || undefined }
    case "reload":
      return { kind: "reloadHost" }
    case "help":
      return { kind: "openHelp" }
    case "terminal":
    case "shell":
      return { kind: "openTerminal" }
    case "runs":
    case "status":
      return { kind: "openRuns" }
    case "vault-reset":
    case "vault":
      return { kind: "openVaultReset" }
    case "remember":
    case "forget":
    case "pin":
    case "unpin":
    case "summarize-from":
      return { kind: "runHostAction", command: trimmed }
    default:
      if (parsed.known) {
        return { kind: "runHostAction", command: trimmed }
      }
      return {
        kind: "showUsageError",
        message: `Unknown or malformed command: ${trimmed}`,
      }
  }
}
