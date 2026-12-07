import { cleanup, fireEvent, render, screen } from "@testing-library/react"
// @vitest-environment jsdom
import { existsSync, readFileSync } from "node:fs"
import { resolve } from "node:path"
import { afterEach, describe, expect, it, vi } from "vitest"

import { type MarkdownDocument, setWebCoreForTest } from "@/wasm/index.ts"

import { Markdown } from "./markdown.tsx"

afterEach(() => {
  cleanup()
  setWebCoreForTest(null)
})

const wasmPath = resolve(process.cwd(), "src/wasm/pkg/meerai_web_core_bg.wasm")

describe("Markdown component", () => {
  it("renders rich blocks, aligned tables, safe links, blocked links, images-as-links, and inert HTML", () => {
    const doc: MarkdownDocument = {
      blocks: [
        { type: "frontMatter", data: { text: "title: sample" } },
        {
          type: "heading",
          data: {
            level: 2,
            inlines: [{ type: "text", data: { text: "Heading" } }],
          },
        },
        {
          type: "paragraph",
          data: {
            inlines: [
              { type: "text", data: { text: "<b>raw</b> " } },
              {
                type: "link",
                data: {
                  url: "https://example.com",
                  inlines: [{ type: "text", data: { text: "good" } }],
                },
              },
              {
                type: "link",
                data: {
                  url: null,
                  inlines: [{ type: "text", data: { text: "bad" } }],
                },
              },
              {
                type: "image",
                data: {
                  url: "https://example.com/img.png",
                  alt: [{ type: "text", data: { text: "alt-img" } }],
                  rawUrl: "https://example.com/img.png",
                },
              },
            ],
          },
        },
        {
          type: "table",
          data: {
            alignments: ["left", "center", "right"],
            head: [
              [
                [{ type: "text", data: { text: "L" } }],
                [{ type: "text", data: { text: "C" } }],
                [{ type: "text", data: { text: "R" } }],
              ],
            ],
            body: [
              [
                [{ type: "text", data: { text: "a" } }],
                [{ type: "text", data: { text: "b" } }],
                [{ type: "text", data: { text: "c" } }],
              ],
            ],
          },
        },
        {
          type: "list",
          data: {
            ordered: false,
            start: 1,
            items: [
              {
                task: "done",
                blocks: [
                  {
                    type: "paragraph",
                    data: {
                      inlines: [{ type: "text", data: { text: "done item" } }],
                    },
                  },
                ],
              },
            ],
          },
        },
        {
          type: "alert",
          data: {
            kind: "warning",
            title: "Warning",
            blocks: [
              {
                type: "paragraph",
                data: {
                  inlines: [{ type: "text", data: { text: "alert body" } }],
                },
              },
            ],
          },
        },
        {
          type: "codeBlock",
          data: {
            lang: "rust",
            code: "let x = 1;",
            tokens: [
              { kind: "keyword", text: "let" },
              { kind: "plain", text: " x = " },
              { kind: "number", text: "1" },
              { kind: "plain", text: ";" },
            ],
          },
        },
      ],
    }

    setWebCoreForTest({
      isWasm: true,
      renderMarkdownTree: () => doc,
      highlight: () => [],
      listCommands: () => [],
      parseSlashCommand: () => null,
      completeCommand: () => [],
    })

    const onCopy = vi.fn()
    const { container } = render(<Markdown source="ignored" onCopy={onCopy} />)

    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe(
      "Heading",
    )
    expect(container.querySelectorAll("img")).toHaveLength(0)
    expect(container.querySelectorAll("b")).toHaveLength(0)
    expect(container.textContent).toContain("<b>raw</b>")

    const links = container.querySelectorAll("a.md-link")
    expect(links).toHaveLength(1)
    expect(links[0].getAttribute("href")).toBe("https://example.com")
    expect(links[0].getAttribute("rel")).toBe("noopener noreferrer")
    expect(container.querySelector("span.md-link-blocked")?.textContent).toBe(
      "bad",
    )

    const imgLink = container.querySelector("a.md-image")
    expect(imgLink?.getAttribute("href")).toBe("https://example.com/img.png")
    expect(imgLink?.textContent).toBe("alt-img")

    const headers = container.querySelectorAll("th")
    expect(headers[1].style.textAlign).toBe("center")
    expect(headers[2].style.textAlign).toBe("right")

    expect(screen.getByRole("checkbox").getAttribute("aria-checked")).toBe(
      "true",
    )
    expect(
      container.querySelector(".md-alert-warning .md-alert-title")?.textContent,
    ).toBe("Warning")

    fireEvent.click(screen.getByRole("button", { name: /Copy/i }))
    expect(onCopy).toHaveBeenCalledWith("let x = 1;")
  })

  it("integrates cleanly with compiled meerai_web_core Wasm when present", async () => {
    const loaders = import.meta.glob("../wasm/pkg/meerai_web_core.js")
    const loader = loaders["../wasm/pkg/meerai_web_core.js"]
    if (!existsSync(wasmPath) || !loader) return
    const wasmMod = (await loader()) as {
      initSync: (arg: { module: BufferSource }) => void
      markdown_render_tree: (src: string) => string
      highlight: (lang: string, code: string) => string
      list_commands: () => string
      parse_slash_command: (input: string) => string
      complete_command: (prefix: string) => string
    }
    wasmMod.initSync({ module: readFileSync(wasmPath) })
    setWebCoreForTest({
      isWasm: true,
      renderMarkdownTree: (src) =>
        JSON.parse(wasmMod.markdown_render_tree(src)) as MarkdownDocument,
      highlight: (lang, code) => JSON.parse(wasmMod.highlight(lang, code)),
      listCommands: () => JSON.parse(wasmMod.list_commands()),
      parseSlashCommand: (input) =>
        JSON.parse(wasmMod.parse_slash_command(input)),
      completeCommand: (prefix) => JSON.parse(wasmMod.complete_command(prefix)),
    })

    const src =
      "See `src/main.rs` and [bad](javascript:alert(1))\n\n```rust\nlet n = 7;\n```"
    const onPathClick = vi.fn()
    const { container } = render(
      <Markdown source={src} onPathClick={onPathClick} />,
    )

    const codePath = container.querySelector("code.md-code-path")!
    expect(codePath.textContent).toBe("src/main.rs")
    fireEvent.click(codePath)
    expect(onPathClick).toHaveBeenCalledWith("/open src/main.rs")
    expect(container.querySelector("span.md-link-blocked")?.textContent).toBe(
      "bad",
    )
    expect(container.querySelector(".tok-keyword")?.textContent).toBe("let")
    expect(container.querySelector(".tok-number")?.textContent).toBe("7")
  })

  it("never strikes through display text", () => {
    setWebCoreForTest({
      isWasm: true,
      renderMarkdownTree: () => ({
        blocks: [
          {
            type: "paragraph",
            data: {
              inlines: [
                { type: "text", data: { text: "Plain words stay readable. " } },
                {
                  type: "link",
                  data: {
                    url: null,
                    inlines: [{ type: "text", data: { text: "bad" } }],
                  },
                },
              ],
            },
          },
        ],
      }),
      highlight: () => [],
      listCommands: () => [],
      parseSlashCommand: () => null,
      completeCommand: () => [],
    })

    const { container } = render(<Markdown source="ignored" />)
    const blocked = container.querySelector("span.md-link-blocked")!
    const style = getComputedStyle(blocked)
    expect(style.textDecorationLine).not.toContain("line-through")
  })
})
