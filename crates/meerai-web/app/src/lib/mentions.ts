import type {
  AgentInfoDto,
  PromptAttachmentDto,
  SkillInfoDto,
} from "@/protocol/generated"

import { isAbsolutePath } from "@/lib/path.ts"

export interface MentionTrigger {
  start: number
  end: number
  query: string
}

export type MentionCandidateKind = "agent" | "skill" | "file" | "dir"

export interface MentionCandidate {
  kind: MentionCandidateKind
  id: string
  insertToken: string
  label: string
  description: string
}

export interface MentionChip {
  kind: "agent" | "skill"
  name: string
  rawToken: string
}

export interface FileMentionChip {
  kind: "file" | "dir"
  path: string
  name: string
  dir: string
  rawToken: string
}

export interface PreparedSubmission {
  prompt: string
  display: string
  agentsToApply: string[]
  skillsToApply: string[]
}

const BUILTIN_ALIAS_TO_SKILL: Record<string, string> = {
  goal: "goal",
  orchestrate: "orchestrate",
}

export function findMentionTrigger(
  text: string,
  cursor: number,
): MentionTrigger | null {
  const bounded = Math.max(0, Math.min(cursor, text.length))
  let i = bounded
  while (i > 0) {
    const ch = text[i - 1]
    if (ch === "@") {
      const prev = i >= 2 ? text[i - 2] : " "
      if (i === 1 || /\s|[([{"']/.test(prev)) {
        const query = text.slice(i, bounded)
        return { start: i - 1, end: bounded, query }
      }
      return null
    }
    if (/\s/.test(ch)) {
      return null
    }
    i -= 1
  }
  return null
}

function matchScore(candidate: string, query: string): number {
  if (!query) return 100
  const lowerCand = candidate.toLowerCase()
  const lowerQuery = query.toLowerCase()
  if (lowerCand === lowerQuery) return 1000
  if (lowerCand.startsWith(lowerQuery)) return 500 - lowerCand.length
  const idx = lowerCand.indexOf(lowerQuery)
  if (idx !== -1) return 200 - idx - lowerCand.length * 0.1
  return -1
}

export function buildMentionCandidates(
  query: string,
  agents: ReadonlyArray<AgentInfoDto>,
  skills: ReadonlyArray<SkillInfoDto>,
  files: ReadonlyArray<string>,
  limit = 12,
  dirs: ReadonlyArray<string> = [],
): MentionCandidate[] {
  const scored: Array<{ candidate: MentionCandidate; score: number }> = []
  const seenKeys = new Set<string>()

  const pushScored = (
    candidate: MentionCandidate,
    matchKey: string,
    bonus = 0,
  ) => {
    const key = `${candidate.kind}:${candidate.insertToken}`
    if (seenKeys.has(key)) return
    const base = matchScore(matchKey, query)
    if (base < 0) return
    seenKeys.add(key)
    scored.push({ candidate, score: base + bonus })
  }

  for (const [alias, targetSkill] of Object.entries(BUILTIN_ALIAS_TO_SKILL)) {
    const hasSkill = skills.some((s) => s.id === targetSkill)
    if (hasSkill || !query || alias.startsWith(query.toLowerCase())) {
      pushScored(
        {
          kind: "skill",
          id: targetSkill,
          insertToken: `@${alias}`,
          label: `@${alias}`,
          description: `Built-in ${alias} loop skill (@skill/${targetSkill})`,
        },
        alias,
        40,
      )
    }
  }

  for (const agent of agents) {
    const token = `@agent/${agent.id}`
    const matchText = query.startsWith("agent/")
      ? `agent/${agent.id}`
      : agent.id
    pushScored(
      {
        kind: "agent",
        id: agent.id,
        insertToken: token,
        label: token,
        description: agent.description ?? `Agent (${agent.source})`,
      },
      matchText,
      30,
    )
  }

  for (const skill of skills) {
    const token = `@skill/${skill.id}`
    const matchText = query.startsWith("skill/")
      ? `skill/${skill.id}`
      : skill.id
    pushScored(
      {
        kind: "skill",
        id: skill.id,
        insertToken: token,
        label: token,
        description: skill.description ?? `Skill (${skill.source})`,
      },
      matchText,
      20,
    )
  }

  for (const dir of dirs) {
    const clean = dir.replace(/[\\/]+$/, "")
    if (!clean) continue
    pushScored(
      {
        kind: "dir",
        id: clean,
        insertToken: `@${clean}/`,
        label: `${clean}/`,
        description: "Workspace directory",
      },
      clean,
      5,
    )
  }

  for (const file of files) {
    pushScored(
      {
        kind: "file",
        id: file,
        insertToken: `@${file}`,
        label: file,
        description: "Workspace file",
      },
      file,
      0,
    )
  }

  scored.sort(
    (a, b) =>
      b.score - a.score || a.candidate.label.localeCompare(b.candidate.label),
  )
  return scored.slice(0, limit).map((item) => item.candidate)
}

const MENTION_TOKEN_RE =
  /(^|\s)(@(?:agent\/[^\s]+|skill\/[^\s]+|goal|orchestrate))(?=\s|$)/g

export function extractMentionChips(
  text: string,
  agents: ReadonlyArray<AgentInfoDto>,
  skills: ReadonlyArray<SkillInfoDto>,
): MentionChip[] {
  const knownAgents = new Set(agents.map((a) => a.id))
  const knownSkills = new Set(skills.map((s) => s.id))
  const chips: MentionChip[] = []
  const seen = new Set<string>()

  for (const match of text.matchAll(MENTION_TOKEN_RE)) {
    const rawToken = match[2]
    if (!rawToken || seen.has(rawToken)) continue
    if (rawToken.startsWith("@agent/")) {
      const name = rawToken.slice("@agent/".length)
      if (knownAgents.has(name)) {
        seen.add(rawToken)
        chips.push({ kind: "agent", name, rawToken })
      }
      continue
    }
    if (rawToken.startsWith("@skill/")) {
      const name = rawToken.slice("@skill/".length)
      if (knownSkills.has(name)) {
        seen.add(rawToken)
        chips.push({ kind: "skill", name, rawToken })
      }
      continue
    }
    const aliasTarget = BUILTIN_ALIAS_TO_SKILL[rawToken.slice(1)]
    if (
      aliasTarget &&
      (knownSkills.has(aliasTarget) ||
        aliasTarget === "goal" ||
        aliasTarget === "orchestrate")
    ) {
      seen.add(rawToken)
      chips.push({ kind: "skill", name: aliasTarget, rawToken })
    }
  }

  return chips
}

const FILE_MENTION_TOKEN_RE = /(^|\s)(@([^\s]+))(?=\s|$)/g

export function extractFileMentions(
  text: string,
  files: ReadonlyArray<string>,
  dirs: ReadonlyArray<string> = [],
): FileMentionChip[] {
  const knownFiles = new Set(files)
  const knownDirs = new Set(dirs.map((d) => d.replace(/[\\/]+$/, "")))
  const chips: FileMentionChip[] = []
  const seen = new Set<string>()

  for (const match of text.matchAll(FILE_MENTION_TOKEN_RE)) {
    const rawToken = match[2]
    const rawPath = match[3]
    if (!rawToken || !rawPath) continue
    if (
      rawPath.startsWith("agent/") ||
      rawPath.startsWith("skill/") ||
      rawPath === "goal" ||
      rawPath === "orchestrate"
    ) {
      continue
    }
    const cleanDir = rawPath.replace(/[\\/]+$/, "")
    const isDir = cleanDir.length > 0 && knownDirs.has(cleanDir)
    const isFile = knownFiles.has(rawPath)
    if (!isFile && !isDir) continue
    const kind: "file" | "dir" = isDir && !isFile ? "dir" : "file"
    const path = kind === "dir" ? cleanDir : rawPath
    const dedupeKey = `${kind}:${path}`
    if (seen.has(dedupeKey)) continue
    seen.add(dedupeKey)
    const slashIdx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"))
    const name = slashIdx === -1 ? path : path.slice(slashIdx + 1)
    const dir = slashIdx === -1 ? "" : path.slice(0, slashIdx)
    chips.push({ kind, path, name, dir, rawToken })
  }

  return chips
}

export function collectPromptAttachments(
  text: string,
  files: ReadonlyArray<string>,
  dirs: ReadonlyArray<string>,
  explicit: ReadonlyArray<PromptAttachmentDto> = [],
): PromptAttachmentDto[] {
  const out: PromptAttachmentDto[] = []
  const seen = new Set<string>()
  const push = (att: PromptAttachmentDto) => {
    const trimmed = att.path.trim()
    if (!trimmed) return
    const normalized =
      att.kind === "dir" && trimmed.length > 1
        ? trimmed.replace(/[\\/]+$/, "")
        : trimmed
    const key = `${att.kind}:${normalized}`
    if (seen.has(key)) return
    const covered = out.some((existing) => {
      if (existing.kind !== att.kind) return false
      if (existing.path === normalized) return true
      const existingAbsolute = isAbsolutePath(existing.path)
      const nextAbsolute = isAbsolutePath(normalized)
      if (existingAbsolute === nextAbsolute) return false
      const [absolutePath, relativePath] = existingAbsolute
        ? [existing.path, normalized]
        : [normalized, existing.path]
      return absolutePath.endsWith(`/${relativePath}`)
    })
    if (covered) return
    seen.add(key)
    out.push({
      path: normalized,
      kind: att.kind,
      ...(att.imageBase64 ? { imageBase64: att.imageBase64 } : {}),
      ...(att.mimeType ? { mimeType: att.mimeType } : {}),
    })
  }
  for (const att of explicit) {
    push(att)
  }
  for (const chip of extractFileMentions(text, files, dirs)) {
    push({ path: chip.path, kind: chip.kind })
  }
  return out
}

export function removeMentionToken(text: string, rawToken: string): string {
  const escaped = rawToken.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
  const re = new RegExp(`(^|\\s)${escaped}(?=\\s|$)`, "g")
  return text
    .replace(re, "$1")
    .replace(/\s{2,}/g, " ")
    .trimStart()
}

export function preparePromptSubmission(
  raw: string,
  agents: ReadonlyArray<AgentInfoDto>,
  skills: ReadonlyArray<SkillInfoDto>,
): PreparedSubmission {
  const display = raw.trim()
  const chips = extractMentionChips(display, agents, skills)
  let stripped = display
  const agentsToApply: string[] = []
  const skillsToApply: string[] = []

  for (const chip of chips) {
    if (chip.kind === "agent") {
      if (!agentsToApply.includes(chip.name)) agentsToApply.push(chip.name)
    } else if (!skillsToApply.includes(chip.name)) {
      skillsToApply.push(chip.name)
    }
    stripped = removeMentionToken(stripped, chip.rawToken)
  }

  return {
    prompt: stripped.trim(),
    display,
    agentsToApply,
    skillsToApply,
  }
}
