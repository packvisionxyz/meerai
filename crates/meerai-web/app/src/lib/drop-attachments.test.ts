// @vitest-environment jsdom
import { describe, expect, it } from "vitest"

import {
  imageAttachmentPath,
  MAX_SENT_IMAGE_BYTES,
  MEERAI_ATTACHMENT_MIME,
  readImagePart,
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

  it("keeps the bare name for a dropped image outside the workspace", async () => {
    const resolved = await resolveCapturedDropAttachments(
      {
        customAttachmentJson: "",
        uriList: "",
        plainText: "",
        entries: [
          {
            name: "Screenshot 2026-12-19 at 11.40.00.png",
            kindHint: "file",
            imagePromise: Promise.resolve({
              imageBase64: "iVBORw0KGgo=",
              mimeType: "image/png",
            }),
          },
        ],
      },
      FILES,
      DIRS,
      "/repo/demo",
    )
    expect(resolved).toEqual([
      {
        path: "Screenshot 2026-12-19 at 11.40.00.png",
        kind: "file",
        imageBase64: "iVBORw0KGgo=",
        mimeType: "image/png",
      },
    ])
  })

  it("resolves a dropped workspace image to its workspace path", () => {
    expect(
      imageAttachmentPath("logo.png", ["assets/logo.png"], "/repo/demo"),
    ).toBe("/repo/demo/assets/logo.png")
    expect(imageAttachmentPath("file:///tmp/shot.png", [], "/repo/demo")).toBe(
      "/tmp/shot.png",
    )
  })

  it("falls back to the path when the image read fails", async () => {
    const resolved = await resolveCapturedDropAttachments(
      {
        customAttachmentJson: "",
        uriList: "",
        plainText: "",
        entries: [
          {
            name: "gone.png",
            kindHint: "file",
            imagePromise: Promise.reject(new Error("NotReadableError")),
          },
        ],
      },
      FILES,
      DIRS,
      "/repo/demo",
    )
    expect(resolved).toEqual([{ path: "/repo/demo/gone.png", kind: "file" }])
  })

  it("reads small images without changing their bytes", async () => {
    const bytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47])
    const part = await readImagePart(
      new File([bytes], "shot.png", { type: "image/png" }),
    )
    expect(part).toEqual({ imageBase64: "iVBORw==", mimeType: "image/png" })
  })

  it("infers the image type from the extension when the browser omits it", async () => {
    const part = await readImagePart(
      new File([new Uint8Array([1, 2, 3])], "shot.JPG", { type: "" }),
    )
    expect(part).toEqual({ imageBase64: "AQID", mimeType: "image/jpeg" })
  })

  it("returns null for non-images, unreadable files, and oversized images it cannot resize", async () => {
    expect(
      await readImagePart(
        new File(["text"], "notes.txt", { type: "text/plain" }),
      ),
    ).toBeNull()

    const unreadable = new File([new Uint8Array([1])], "gone.png", {
      type: "image/png",
    })
    Object.defineProperty(unreadable, "arrayBuffer", {
      value: () => Promise.reject(new Error("NotReadableError")),
    })
    expect(await readImagePart(unreadable)).toBeNull()

    const oversized = new File(
      [new Uint8Array(MAX_SENT_IMAGE_BYTES + 1)],
      "big.png",
      { type: "image/png" },
    )
    expect(await readImagePart(oversized)).toBeNull()
  })
})
