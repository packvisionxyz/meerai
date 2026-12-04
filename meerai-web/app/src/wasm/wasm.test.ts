import { describe, expect, it } from "vitest"

import { fallbackWebCore } from "./fallback.ts"
import { getWebCore, setWebCoreForTest } from "./index.ts"

describe("wasm fallback and test injection", () => {
  it("renders plain text paragraphs without HTML parsing in fallback mode", () => {
    const doc = fallbackWebCore.renderMarkdownTree(
      "Hello <script>alert(1)</script>\n\nSecond paragraph",
    )
    expect(doc.blocks).toEqual([
      {
        type: "paragraph",
        data: {
          inlines: [
            { type: "text", data: { text: "Hello <script>alert(1)</script>" } },
          ],
        },
      },
      {
        type: "paragraph",
        data: {
          inlines: [{ type: "text", data: { text: "Second paragraph" } }],
        },
      },
    ])
  })

  it("returns plain highlight token and parses slash command shape", () => {
    expect(fallbackWebCore.highlight("rust", "let x = 1;")).toEqual([
      { kind: "plain", text: "let x = 1;" },
    ])
    expect(fallbackWebCore.parseSlashCommand("/model gpt-5")).toEqual({
      command: "/model",
      canonical: null,
      arg: "gpt-5",
      known: false,
    })
    expect(fallbackWebCore.parseSlashCommand("plain text")).toBeNull()
  })

  it("allows injecting a custom implementation in tests and restoring fallback", () => {
    setWebCoreForTest({
      ...fallbackWebCore,
      isWasm: true,
    })
    expect(getWebCore().isWasm).toBe(true)
    setWebCoreForTest(null)
    expect(getWebCore().isWasm).toBe(false)
  })
})
