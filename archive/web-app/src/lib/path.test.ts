// @vitest-environment jsdom
import { describe, expect, it } from "vitest"

import { basename, expandHomePath, isAbsolutePath, joinPath } from "./path.ts"

describe("path helpers", () => {
  it("takes the basename of POSIX and Windows paths", () => {
    expect(basename("/repo/demo/src/main.rs")).toBe("main.rs")
    expect(basename("C:\\repo\\demo\\src\\main.rs")).toBe("main.rs")
    expect(basename("/repo/demo/src/")).toBe("src")
    expect(basename("C:\\repo\\demo\\src\\")).toBe("src")
    expect(basename("README.md")).toBe("README.md")
  })

  it("detects absolute POSIX, drive, and UNC paths", () => {
    expect(isAbsolutePath("/repo/demo")).toBe(true)
    expect(isAbsolutePath("C:/repo/demo")).toBe(true)
    expect(isAbsolutePath("C:\\repo\\demo")).toBe(true)
    expect(isAbsolutePath("\\\\server\\share")).toBe(true)
    expect(isAbsolutePath("src/main.rs")).toBe(false)
    expect(isAbsolutePath("C:repo")).toBe(false)
  })

  it("joins relative paths onto a root and keeps absolute paths", () => {
    expect(joinPath("/repo/demo", "src/main.rs")).toBe("/repo/demo/src/main.rs")
    expect(joinPath("/repo/demo/", "src/main.rs")).toBe(
      "/repo/demo/src/main.rs",
    )
    expect(joinPath("C:/repo/demo", "src/main.rs")).toBe(
      "C:/repo/demo/src/main.rs",
    )
    expect(joinPath("C:\\repo\\demo", "src/main.rs")).toBe(
      "C:\\repo\\demo/src/main.rs",
    )
    expect(joinPath("/repo/demo", "/etc/hosts")).toBe("/etc/hosts")
    expect(joinPath("/repo/demo", "C:/Windows")).toBe("C:/Windows")
    expect(joinPath("", "src/main.rs")).toBe("src/main.rs")
  })

  it("expands tilde paths against the home directory", () => {
    expect(expandHomePath("~", "/home/dev")).toBe("/home/dev")
    expect(expandHomePath("~/Documents", "/home/dev")).toBe(
      "/home/dev/Documents",
    )
    expect(expandHomePath("~\\Documents", "C:/Users/dev")).toBe(
      "C:/Users/dev/Documents",
    )
    expect(expandHomePath("~/Documents", null)).toBe("~/Documents")
    expect(expandHomePath("src/main.rs", "/home/dev")).toBe("src/main.rs")
    expect(expandHomePath("  ", "/home/dev")).toBe("")
  })
})
