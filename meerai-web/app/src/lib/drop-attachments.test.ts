// @vitest-environment jsdom
import { describe, expect, it } from "vitest"

import {
  MEERAI_ATTACHMENT_MIME,
  resolveCapturedDropAttachments,
  resolveDroppedPath,
} from "./drop-attachments.ts"

const FILES = [
  "README.md",
  "meerai-host/src/lib.rs",
  "meerai-web/app/src/App.tsx",
]
const DIRS = ["meerai-host", "meerai-host/src", "meerai-web/app/src"]

describe("drop-attachments", () => {
  it("resolves workspace relative paths and file:// URIs", () => {
    expect(resolveDroppedPath("README.md", "file", FILES, DIRS)).toEqual({
      path: "README.md",
      kind: "file",
    })
    expect(
      resolveDroppedPath(
        "file:///Users/dev/repo/meerai-web/app/src/App.tsx",
        undefined,
        FILES,
        DIRS,
      ),
    ).toEqual({
      path: "meerai-web/app/src/App.tsx",
      kind: "file",
    })
    expect(
      resolveDroppedPath(
        "file:///Users/dev/repo/meerai-host/src/",
        undefined,
        FILES,
        DIRS,
      ),
    ).toEqual({
      path: "meerai-host/src",
      kind: "dir",
    })
  })

  it("resolves dropped paths against the workspace root when provided", () => {
    expect(
      resolveDroppedPath("README.md", "file", FILES, DIRS, "/repo/demo"),
    ).toEqual({ path: "/repo/demo/README.md", kind: "file" })
    expect(
      resolveDroppedPath(
        "file:///Users/dev/repo/meerai-host/src/",
        undefined,
        FILES,
        DIRS,
        "/repo/demo",
      ),
    ).toEqual({ path: "/repo/demo/meerai-host/src", kind: "dir" })
    expect(
      resolveDroppedPath("README.md", "file", FILES, DIRS, "/repo/demo/"),
    ).toEqual({ path: "/repo/demo/README.md", kind: "file" })
  })

  it("keeps absolute dropped paths unchanged", async () => {
    const resolved = await resolveCapturedDropAttachments(
      {
        customAttachmentJson: "",
        uriList: "",
        plainText: "",
        entries: [{ name: "notes.txt", kindHint: "file" }],
      },
      FILES,
      DIRS,
      "/repo/demo",
    )
    expect(resolved).toEqual([{ path: "/repo/demo/notes.txt", kind: "file" }])
  })

  it("resolves Windows drive and UNC paths", () => {
    expect(
      resolveDroppedPath(
        "C:\\repo\\demo\\src\\main.rs",
        "file",
        FILES,
        DIRS,
        "C:/repo/demo",
      ),
    ).toEqual({ path: "C:/repo/demo/src/main.rs", kind: "file" })
    expect(
      resolveDroppedPath(
        "file:///C:/repo/demo/README.md",
        undefined,
        FILES,
        DIRS,
        "C:/repo/demo",
      ),
    ).toEqual({ path: "C:/repo/demo/README.md", kind: "file" })
    expect(
      resolveDroppedPath(
        "\\\\server\\share\\notes.txt",
        "file",
        FILES,
        DIRS,
        "C:/repo/demo",
      ),
    ).toEqual({ path: "//server/share/notes.txt", kind: "file" })
  })

  it("joins relative drops onto a Windows workspace root", () => {
    expect(
      resolveDroppedPath("README.md", "file", FILES, DIRS, "C:\\repo\\demo"),
    ).toEqual({ path: "C:/repo/demo/README.md", kind: "file" })
  })

  it("prefers the absolute uri-list path over the basename-only entry", async () => {
    const resolved = await resolveCapturedDropAttachments(
      {
        customAttachmentJson: "",
        uriList: "file:///repo/demo/src/main.rs",
        plainText: "",
        entries: [{ name: "main.rs", kindHint: "file" }],
      },
      FILES,
      DIRS,
      "/repo/demo",
    )
    expect(resolved).toEqual([{ path: "/repo/demo/src/main.rs", kind: "file" }])
  })

  it("disambiguates dropped directories using child entries", async () => {
    const resolved = await resolveCapturedDropAttachments(
      {
        customAttachmentJson: "",
        uriList: "",
        plainText: "",
        entries: [
          {
            name: "src",
            kindHint: "dir",
            childNamesPromise: Promise.resolve(["App.tsx"]),
          },
        ],
      },
      FILES,
      DIRS,
    )
    expect(resolved).toEqual([{ path: "meerai-web/app/src", kind: "dir" }])
  })

  it("reads custom attachment drag payloads without duplicating entries", async () => {
    const resolved = await resolveCapturedDropAttachments(
      {
        customAttachmentJson: JSON.stringify({
          path: "meerai-host/src/lib.rs",
          kind: "file",
        }),
        uriList: "",
        plainText: "meerai-host/src/lib.rs",
        entries: [],
      },
      FILES,
      DIRS,
    )
    expect(resolved).toEqual([{ path: "meerai-host/src/lib.rs", kind: "file" }])
    expect(MEERAI_ATTACHMENT_MIME).toBe("application/x-meerai-attachment")
  })
})
