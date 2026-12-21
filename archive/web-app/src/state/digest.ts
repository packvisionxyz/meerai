import type {
  PromptSourceKindDto,
  TranscriptEntryDto,
} from "@/protocol/generated"

export const QUESTION_TOOL = "question-ask"

export function entryIdOf(entry: TranscriptEntryDto): string {
  return entry.data.id
}

export function activityVerb(toolName: string): string {
  switch (toolName) {
    case "code-read_file":
      return "Reading"
    case "code-write_file":
    case "code-edit_file":
      return "Editing"
    case "code-list_dir":
      return "Listing"
    case "code-grep":
      return "Searching"
    case "code-glob":
      return "Matching"
    case "code-shell":
      return "Running"
    case "sac-run_script":
      return "Running script"
    case "retrieval-repo_map":
      return "Mapping"
    case "question-ask":
      return "Asking"
    case "subagent-run":
      return "Delegating subagent"
    case "acp-run":
      return "Delegating ACP agent"
    default:
      if (toolName.startsWith("lsp-")) return "Inspecting"
      return "Using"
  }
}

export type ActivityCategory =
  | "command"
  | "tool"
  | "read"
  | "edit"
  | "agent"
  | "thought"

export function activityCategory(toolName: string): ActivityCategory {
  switch (toolName) {
    case "code-shell":
    case "sac-run_script":
      return "command"
    case "code-read_file":
      return "read"
    case "code-write_file":
    case "code-edit_file":
      return "edit"
    case "subagent-run":
    case "acp-run":
      return "agent"
    default:
      return "tool"
  }
}

export function activitySummary(
  blocks: ReadonlyArray<readonly [name: string, running: boolean]>,
  thoughts: number,
): string {
  const counts: Record<ActivityCategory, number> = {
    command: 0,
    tool: 0,
    read: 0,
    edit: 0,
    agent: 0,
    thought: thoughts,
  }
  const activeCounts: Record<ActivityCategory, number> = {
    command: 0,
    tool: 0,
    read: 0,
    edit: 0,
    agent: 0,
    thought: 0,
  }

  for (const [name, running] of blocks) {
    const category = activityCategory(name)
    counts[category] += 1
    if (running) activeCounts[category] += 1
  }

  const formatPart = (
    count: number,
    activeCount: number,
    gerund: string,
    one: string,
    many: string,
  ): string | null => {
    if (count === 0) return null
    if (activeCount > 0 && activeCount < count) {
      const done = count - activeCount
      return `${gerund} ${activeCount} · ${done} ${done === 1 ? one : many}`
    }
    if (activeCount > 0) return `${gerund} ${activeCount}`
    if (count === 1) return `1 ${one}`
    return `${count} ${many}`
  }

  return [
    formatPart(
      counts.command,
      activeCounts.command,
      "Running",
      "command",
      "commands",
    ),
    formatPart(counts.tool, activeCounts.tool, "Calling", "tool", "tools"),
    formatPart(counts.read, activeCounts.read, "Reading", "read", "reads"),
    formatPart(counts.edit, activeCounts.edit, "Editing", "edit", "edits"),
    formatPart(
      counts.agent,
      activeCounts.agent,
      "Delegating",
      "agent",
      "agents",
    ),
    formatPart(
      counts.thought,
      activeCounts.thought,
      "Thinking",
      "thought",
      "thoughts",
    ),
  ]
    .filter((part): part is string => part !== null)
    .join(" · ")
}

function pickFirstString(
  map: Record<string, unknown>,
  keys: ReadonlyArray<string>,
): string | null {
  for (const key of keys) {
    const raw = map[key]
    if (typeof raw === "string") {
      const trimmed = raw.trim()
      if (trimmed.length > 0) return trimmed
    }
  }
  return null
}

function firstLine(text: string): string {
  const idx = text.search(/\r?\n/)
  return idx === -1 ? text : text.slice(0, idx)
}

export function summarizeToolArgs(name: string, rawArgs: string): string {
  const trimmed = rawArgs.trim()
  if (!trimmed) return ""
  try {
    const parsed: unknown = JSON.parse(trimmed)
    if (
      parsed !== null &&
      typeof parsed === "object" &&
      !Array.isArray(parsed)
    ) {
      const map = parsed as Record<string, unknown>
      let summary: string | null = null
      switch (name) {
        case "code-read_file":
        case "code-write_file":
        case "code-edit_file":
        case "code-list_dir":
          summary = pickFirstString(map, ["path", "Path", "file_path", "dir"])
          break
        case "code-shell":
          summary = pickFirstString(map, ["command", "CommandLine", "cmd"])
          break
        case "code-grep":
        case "code-glob":
          summary = pickFirstString(map, ["pattern", "query", "glob", "path"])
          break
        case "subagent-run":
        case "acp-run":
          summary = pickFirstString(map, [
            "agent",
            "preset",
            "role",
            "task",
            "prompt",
          ])
          break
        default:
          summary = pickFirstString(map, [
            "path",
            "Path",
            "command",
            "query",
            "pattern",
            "name",
            "url",
          ])
          break
      }
      if (summary !== null) {
        return firstLine(summary)
      }
    }
  } catch {
    // Fall back to first line of raw arguments when args are partial JSON.
  }
  return firstLine(trimmed)
}

export function isRoutineAutoModeNotice(text: string): boolean {
  return text.startsWith("auto mode allowed ")
}

export type DigestItem =
  | {
      kind: "reasoning"
      entry: Extract<TranscriptEntryDto, { type: "assistant" }>
    }
  | {
      kind: "toolCall"
      entry: Extract<TranscriptEntryDto, { type: "toolCall" }>
    }
  | {
      kind: "subagent"
      entry: Extract<TranscriptEntryDto, { type: "subagent" }>
    }
  | {
      kind: "notice"
      entry: Extract<TranscriptEntryDto, { type: "system" }>
    }

export type TranscriptBlock =
  | {
      type: "user"
      turnNum: number
      id: string
      turnId: string | null
      text: string
      atMs: number
      source: PromptSourceKindDto | null
    }
  | {
      type: "activityDigest"
      digestId: string
      items: DigestItem[]
    }
  | {
      type: "assistant"
      entry: Extract<TranscriptEntryDto, { type: "assistant" }>
    }
  | { type: "system"; entry: Extract<TranscriptEntryDto, { type: "system" }> }
  | { type: "error"; entry: Extract<TranscriptEntryDto, { type: "error" }> }
  | {
      type: "question"
      entry: Extract<TranscriptEntryDto, { type: "question" }>
    }

export function groupTranscriptBlocks(
  entries: ReadonlyArray<TranscriptEntryDto>,
): TranscriptBlock[] {
  const blocks: TranscriptBlock[] = []
  let turnNum = 0
  let folded: DigestItem[] = []

  const flush = () => {
    if (folded.length === 0) return
    const items = folded
    folded = []
    const firstId = items[0].entry.data.id
    blocks.push({
      type: "activityDigest",
      digestId: `digest-${firstId}`,
      items,
    })
  }

  for (const entry of entries) {
    switch (entry.type) {
      case "toolCall":
        if (entry.data.name === QUESTION_TOOL) break
        folded.push({ kind: "toolCall", entry })
        break
      case "subagent":
        folded.push({ kind: "subagent", entry })
        break
      case "assistant": {
        const hasText = entry.data.text.trim().length > 0
        const hasReasoning = entry.data.reasoning.trim().length > 0
        if (!hasText && !hasReasoning) break
        if (!hasText) {
          folded.push({ kind: "reasoning", entry })
          break
        }
        if (hasReasoning) {
          folded.push({ kind: "reasoning", entry })
        }
        flush()
        blocks.push({ type: "assistant", entry })
        break
      }
      case "user":
        flush()
        turnNum += 1
        blocks.push({
          type: "user",
          turnNum,
          id: entry.data.id,
          turnId: entry.data.turnId ?? null,
          text: entry.data.text,
          atMs: entry.data.atMs,
          source: entry.data.source ?? null,
        })
        break
      case "system":
        if (isRoutineAutoModeNotice(entry.data.text)) {
          folded.push({ kind: "notice", entry })
          break
        }
        flush()
        blocks.push({ type: "system", entry })
        break
      case "error":
        flush()
        blocks.push({ type: "error", entry })
        break
      case "question":
        flush()
        blocks.push({ type: "question", entry })
        break
    }
  }

  flush()
  return blocks
}
