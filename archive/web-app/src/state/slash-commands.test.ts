import { describe, expect, it } from "vitest"

import { resolveSlashCommand } from "./slash-commands.ts"

describe("slashCommands", () => {
  it("resolves session lifecycle and mode commands", () => {
    expect(resolveSlashCommand("/new")).toEqual({ kind: "newSession" })
    expect(resolveSlashCommand("/cd")).toEqual({
      kind: "switchWorkspace",
      path: undefined,
    })
    expect(resolveSlashCommand("/cd /repo/other")).toEqual({
      kind: "switchWorkspace",
      path: "/repo/other",
    })
    expect(resolveSlashCommand("/plan")).toEqual({
      kind: "setMode",
      mode: "plan",
    })
    expect(resolveSlashCommand("/mode auto")).toEqual({
      kind: "setMode",
      mode: "auto",
    })
    expect(resolveSlashCommand("/mode")).toEqual({ kind: "cycleMode" })
    expect(resolveSlashCommand("/compact keep api notes")).toEqual({
      kind: "compactSession",
      focus: "keep api notes",
    })
  })

  it("resolves aliases and control panel tabs consistently", () => {
    expect(resolveSlashCommand("/ctx")).toEqual({
      kind: "openControlPanel",
      tab: "context",
    })
    expect(resolveSlashCommand("/routes")).toEqual({
      kind: "openControlPanel",
      tab: "routing",
    })
    expect(resolveSlashCommand("/subagents")).toEqual({
      kind: "openControlPanel",
      tab: "subagent",
    })
    expect(resolveSlashCommand("/find foo")).toEqual({
      kind: "openSearch",
      query: "foo",
    })
    expect(resolveSlashCommand("/tv foo")).toEqual({
      kind: "openSearch",
      query: "foo",
    })
    expect(resolveSlashCommand("/theme dark")).toEqual({
      kind: "setTheme",
      themeName: "dark",
    })
    expect(resolveSlashCommand("/q")).toEqual({ kind: "closeSession" })
    expect(resolveSlashCommand("/vault")).toEqual({ kind: "openVaultReset" })
  })

  it("resolves host shell commands and rejects malformed args", () => {
    expect(resolveSlashCommand("!cargo test -p meerai-web")).toEqual({
      kind: "runShell",
      command: "cargo test -p meerai-web",
    })
    expect(resolveSlashCommand("!")?.kind).toBe("showUsageError")
    expect(resolveSlashCommand("/temp 5")?.kind).toBe("showUsageError")
    expect(resolveSlashCommand("/temp")).toEqual({ kind: "cycleTemperature" })
    expect(resolveSlashCommand("/temp 0.7")).toEqual({
      kind: "setTemperature",
      temperature: 0.7,
    })
    expect(resolveSlashCommand("/effort bogus")?.kind).toBe("showUsageError")
    expect(resolveSlashCommand("/tier")).toEqual({ kind: "showServiceTier" })
    expect(resolveSlashCommand("/tier flex")).toEqual({
      kind: "setServiceTier",
      tier: "flex",
    })
    expect(resolveSlashCommand("/tier standard")).toEqual({
      kind: "setServiceTier",
      tier: "standard",
    })
    expect(resolveSlashCommand("/tier bogus")?.kind).toBe("showUsageError")
    expect(resolveSlashCommand("/nonexistent-xyz")?.kind).toBe("showUsageError")
  })
})
