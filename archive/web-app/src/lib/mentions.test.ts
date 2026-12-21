import { describe, expect, it } from "vitest"

import type { AgentInfoDto, SkillInfoDto } from "@/protocol/generated"

import {
  buildMentionCandidates,
  collectPromptAttachments,
  extractFileMentions,
  extractMentionChips,
  findMentionTrigger,
  preparePromptSubmission,
  removeMentionToken,
} from "./mentions.ts"

const AGENTS: AgentInfoDto[] = [
  {
    id: "researcher",
    source: "workspace",
    description: "Codebase scout",
    model: null,
  },
  { id: "reviewer", source: "user", description: "PR reviewer", model: null },
]

const SKILLS: SkillInfoDto[] = [
  { id: "goal", source: "builtin", description: "Goal loop" },
  {
    id: "orchestrate",
    source: "builtin",
    description: "Multi-area orchestrator",
  },
  { id: "implement", source: "workspace", description: "Feature builder" },
]

const FILES = [
  "src/main.rs",
  "meerai-web/app/src/app/app-shell.tsx",
  "README.md",
]

describe("mentions", () => {
  it("detects active @ trigger at word boundary only", () => {
    expect(findMentionTrigger("@go", 3)).toEqual({
      start: 0,
      end: 3,
      query: "go",
    })
    expect(findMentionTrigger("run @agent/res", 14)).toEqual({
      start: 4,
      end: 14,
      query: "agent/res",
    })
    expect(findMentionTrigger("email@example.com", 10)).toBeNull()
    expect(findMentionTrigger("@goal done", 10)).toBeNull()
  })

  it("builds ranked candidates across @goal, agents, skills, and workspace files", () => {
    const goalMatches = buildMentionCandidates("go", AGENTS, SKILLS, FILES)
    expect(goalMatches[0]?.insertToken).toBe("@goal")

    const agentMatches = buildMentionCandidates(
      "agent/res",
      AGENTS,
      SKILLS,
      FILES,
    )
    expect(agentMatches.map((c) => c.insertToken)).toEqual([
      "@agent/researcher",
    ])

    const fileMatches = buildMentionCandidates("main", AGENTS, SKILLS, FILES)
    expect(
      fileMatches.some((c) => c.kind === "file" && c.id === "src/main.rs"),
    ).toBe(true)
  })

  it("extracts resolved definition chips and removes tokens cleanly", () => {
    const raw = "@goal @agent/reviewer check @unknown/x and @implement"
    const chips = extractMentionChips(raw, AGENTS, SKILLS)
    expect(chips.map((c) => `${c.kind}:${c.name}:${c.rawToken}`)).toEqual([
      "skill:goal:@goal",
      "agent:reviewer:@agent/reviewer",
    ])

    const afterRemove = removeMentionToken("@goal check tests", "@goal")
    expect(afterRemove).toBe("check tests")
  })

  it("strips known definition tokens on submit while keeping display text", () => {
    const prepared = preparePromptSubmission(
      "@goal @agent/researcher verify meerai-web build",
      AGENTS,
      SKILLS,
    )
    expect(prepared.display).toBe(
      "@goal @agent/researcher verify meerai-web build",
    )
    expect(prepared.prompt).toBe("verify meerai-web build")
    expect(prepared.agentsToApply).toEqual(["researcher"])
    expect(prepared.skillsToApply).toEqual(["goal"])
  })

  it("extracts workspace file mentions without matching agent or skill mentions", () => {
    const chips = extractFileMentions(
      "inspect @meerai-web/app/src/app/app-shell.tsx and @README.md with @goal @agent/researcher @unknown/file.ts",
      FILES,
      ["meerai-web/app/src"],
    )
    expect(chips).toEqual([
      {
        kind: "file",
        path: "meerai-web/app/src/app/app-shell.tsx",
        name: "app-shell.tsx",
        dir: "meerai-web/app/src/app",
        rawToken: "@meerai-web/app/src/app/app-shell.tsx",
      },
      {
        kind: "file",
        path: "README.md",
        name: "README.md",
        dir: "",
        rawToken: "@README.md",
      },
    ])
  })

  it("supports directory mentions and merges explicit attachments without duplicates", () => {
    const dirCandidates = buildMentionCandidates(
      "src",
      AGENTS,
      SKILLS,
      FILES,
      12,
      ["meerai-web/app/src"],
    )
    expect(
      dirCandidates.some(
        (c) => c.kind === "dir" && c.insertToken === "@meerai-web/app/src/",
      ),
    ).toBe(true)

    const merged = collectPromptAttachments(
      "review @README.md and @meerai-web/app/src/",
      FILES,
      ["meerai-web/app/src"],
      [
        { path: "README.md", kind: "file" },
        { path: "docs", kind: "dir" },
      ],
    )
    expect(merged).toEqual([
      { path: "README.md", kind: "file" },
      { path: "docs", kind: "dir" },
      { path: "meerai-web/app/src", kind: "dir" },
    ])
  })

  it("keeps image bytes on explicit attachments", () => {
    const merged = collectPromptAttachments(
      "what is this?",
      FILES,
      [],
      [
        {
          path: "shot.png",
          kind: "file",
          imageBase64: "AAAA",
          mimeType: "image/png",
        },
      ],
    )
    expect(merged).toEqual([
      {
        path: "shot.png",
        kind: "file",
        imageBase64: "AAAA",
        mimeType: "image/png",
      },
    ])
  })
})
