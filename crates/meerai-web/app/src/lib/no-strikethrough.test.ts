import { readFileSync } from "node:fs"
import { describe, expect, it } from "vitest"

const ALLOWED = new Set([
  "src/components/markdown.tsx",
  "src/index.css",
])

const SOURCE_FILES = [
  "src/app",
  "src/components",
  "src/features",
]

function readAll(dir: string): Array<[string, string]> {
  const { readdirSync, statSync } = require("node:fs") as typeof import("node:fs")
  const out: Array<[string, string]> = []
  for (const name of readdirSync(dir)) {
    const path = `${dir}/${name}`
    if (statSync(path).isDirectory()) {
      if (name === "ui" || name === "pkg") continue
      out.push(...readAll(path))
      continue
    }
    if (!/\.(tsx|ts)$/.test(name) || /\.test\.tsx?$/.test(name)) continue
    out.push([path, readFileSync(path, "utf8")])
  }
  return out
}

describe("display text", () => {
  it("is never struck through outside the markdown renderer", () => {
    const offenders: string[] = []
    for (const root of SOURCE_FILES) {
      for (const [path, text] of readAll(root)) {
        const rel = path.replace(/^src\//, "src/")
        if (ALLOWED.has(rel)) continue
        if (/line-through|text-decoration:\s*line-through/.test(text)) {
          offenders.push(rel)
        }
      }
    }
    expect(offenders).toEqual([])
  })

  it("keeps the blocked-link class from striking text out", () => {
    const css = readFileSync("src/index.css", "utf8")
    const block = css.slice(css.indexOf(".md-link-blocked"))
    const body = block.slice(0, block.indexOf("}"))
    expect(body).not.toContain("line-through")
  })
})
