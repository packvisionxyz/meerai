import type {
  PromptAttachmentDto,
  PromptAttachmentKindDto,
} from "@/protocol/generated"

import { isAbsolutePath, joinPath } from "@/lib/path.ts"

export const MEERAI_ATTACHMENT_MIME = "application/x-meerai-attachment"

export interface DroppedEntrySnapshot {
  name: string
  fullPath?: string
  kindHint?: PromptAttachmentKindDto
  childNamesPromise?: Promise<string[]>
  imagePromise?: Promise<{ imageBase64: string; mimeType: string } | null>
}

const IMAGE_MIME_TYPES = new Set([
  "image/png",
  "image/jpeg",
  "image/gif",
  "image/webp",
])
const MAX_IMAGE_BYTES = 20 * 1024 * 1024

async function readImagePart(
  file: File,
): Promise<{ imageBase64: string; mimeType: string } | null> {
  if (!IMAGE_MIME_TYPES.has(file.type.toLowerCase())) return null
  if (file.size > MAX_IMAGE_BYTES) return null
  const buffer = new Uint8Array(await file.arrayBuffer())
  let binary = ""
  const chunk = 0x8000
  for (let i = 0; i < buffer.length; i += chunk) {
    binary += String.fromCharCode(...buffer.subarray(i, i + chunk))
  }
  return {
    imageBase64: btoa(binary),
    mimeType: file.type.toLowerCase(),
  }
}

function normalizeSlash(raw: string): string {
  return raw.trim().replace(/\\/g, "/")
}

function cleanDirPath(raw: string): string {
  const norm = normalizeSlash(raw)
  return norm.length > 1 ? norm.replace(/\/+$/, "") : norm
}

function joinWorkspaceRoot(
  workspaceRoot: string | undefined,
  path: string,
): string {
  const clean = normalizeSlash(path)
  if (!clean || isAbsolutePath(clean)) return clean
  return joinPath(normalizeSlash(workspaceRoot ?? ""), clean)
}

function parseFileUri(uri: string): string {
  const trimmed = uri.trim()
  if (!trimmed.toLowerCase().startsWith("file://")) return trimmed
  try {
    const parsed = new URL(trimmed)
    return decodeURIComponent(parsed.pathname)
  } catch {
    return trimmed.replace(/^file:\/\//i, "")
  }
}

function bestWorkspaceMatch(
  rawPath: string,
  candidates: ReadonlyArray<string>,
  isDir: boolean,
): string | null {
  const clean = isDir ? cleanDirPath(rawPath) : normalizeSlash(rawPath)
  if (!clean) return null

  const exact = candidates.find((c) => {
    const norm = isDir ? cleanDirPath(c) : normalizeSlash(c)
    return norm === clean
  })
  if (exact) return isDir ? cleanDirPath(exact) : exact

  // If rawPath is an absolute path (e.g. from file:// URI), find longest workspace suffix match.
  if (isAbsolutePath(clean)) {
    let best: string | null = null
    for (const candidate of candidates) {
      const norm = isDir ? cleanDirPath(candidate) : normalizeSlash(candidate)
      if (!norm) continue
      if (clean === norm || clean.endsWith(`/${norm}`)) {
        if (!best || norm.length > best.length) {
          best = norm
        }
      }
    }
    if (best) return best
  }

  // Otherwise match by basename / relative suffix against workspace entries.
  const suffixMatches = candidates
    .map((c) => (isDir ? cleanDirPath(c) : normalizeSlash(c)))
    .filter((norm) => norm === clean || norm.endsWith(`/${clean}`))

  if (suffixMatches.length === 0) return null
  suffixMatches.sort((a, b) => a.length - b.length || a.localeCompare(b))
  return suffixMatches[0]
}

function disambiguateDir(
  dirPath: string,
  childNames: ReadonlyArray<string>,
  files: ReadonlyArray<string>,
  dirs: ReadonlyArray<string>,
): string | null {
  const clean = cleanDirPath(dirPath)
  if (!clean) return null

  const normDirs = dirs.map(cleanDirPath).filter(Boolean)
  if (normDirs.includes(clean)) return clean

  const suffixMatches = normDirs.filter(
    (d) => d === clean || d.endsWith(`/${clean}`),
  )
  if (suffixMatches.length === 0) return null
  if (suffixMatches.length === 1 || childNames.length === 0) {
    suffixMatches.sort((a, b) => a.length - b.length || a.localeCompare(b))
    return suffixMatches[0]
  }

  const fileSet = new Set(files.map(normalizeSlash))
  const dirSet = new Set(normDirs)
  let bestDir = suffixMatches[0]
  let bestScore = -1
  for (const candidate of suffixMatches) {
    let score = 0
    for (const child of childNames) {
      const childPath = `${candidate}/${normalizeSlash(child)}`
      if (fileSet.has(childPath) || dirSet.has(cleanDirPath(childPath))) {
        score += 1
      }
    }
    if (
      score > bestScore ||
      (score === bestScore && candidate.length < bestDir.length)
    ) {
      bestScore = score
      bestDir = candidate
    }
  }
  return bestDir
}

export function resolveDroppedPath(
  rawPath: string,
  kindHint: PromptAttachmentKindDto | undefined,
  files: ReadonlyArray<string>,
  dirs: ReadonlyArray<string>,
  workspaceRoot?: string,
): PromptAttachmentDto | null {
  const clean = normalizeSlash(parseFileUri(rawPath))
  if (!clean || clean === "/") return null

  const absolute = (path: string) => joinWorkspaceRoot(workspaceRoot, path)

  if (kindHint === "dir") {
    const matched = bestWorkspaceMatch(clean, dirs, true)
    return { path: absolute(matched ?? cleanDirPath(clean)), kind: "dir" }
  }
  if (kindHint === "file") {
    const matched = bestWorkspaceMatch(clean, files, false)
    return { path: absolute(matched ?? clean), kind: "file" }
  }

  const matchedFile = bestWorkspaceMatch(clean, files, false)
  if (matchedFile) return { path: absolute(matchedFile), kind: "file" }

  const matchedDir = bestWorkspaceMatch(clean, dirs, true)
  if (matchedDir) return { path: absolute(matchedDir), kind: "dir" }

  if (isAbsolutePath(clean)) {
    const isDir = clean.endsWith("/")
    return {
      path: isDir ? cleanDirPath(clean) : clean,
      kind: isDir ? "dir" : "file",
    }
  }

  return null
}

function readDirectoryChildNames(entry: FileSystemEntry): Promise<string[]> {
  const dirEntry = entry as Partial<FileSystemDirectoryEntry>
  const createReader = dirEntry.createReader
  if (typeof createReader !== "function") {
    return Promise.resolve([])
  }
  return new Promise((resolve) => {
    try {
      const reader = createReader.call(dirEntry)
      reader.readEntries(
        (entries) => resolve(entries.map((child) => child.name)),
        () => resolve([]),
      )
    } catch {
      resolve([])
    }
  })
}

export interface CapturedDropData {
  customAttachmentJson: string
  uriList: string
  plainText: string
  entries: DroppedEntrySnapshot[]
}

export function captureDropData(dataTransfer: DataTransfer): CapturedDropData {
  const customAttachmentJson = dataTransfer.getData(MEERAI_ATTACHMENT_MIME)
  const uriList = dataTransfer.getData("text/uri-list")
  const plainText = dataTransfer.getData("text/plain")
  const entries: DroppedEntrySnapshot[] = []

  const items = Array.from(dataTransfer.items ?? [])
  for (const item of items) {
    if (item.kind !== "file") continue
    const fsEntry =
      typeof item.webkitGetAsEntry === "function"
        ? item.webkitGetAsEntry()
        : null
    if (fsEntry) {
      const rawFullPath = fsEntry.fullPath?.replace(/^\/+/, "")
      const name = rawFullPath || fsEntry.name
      if (fsEntry.isDirectory) {
        entries.push({
          name,
          fullPath: rawFullPath,
          kindHint: "dir",
          childNamesPromise: readDirectoryChildNames(fsEntry),
        })
      } else {
        entries.push({
          name,
          fullPath: rawFullPath,
          kindHint: "file",
          imagePromise: new Promise((resolve) => {
            const fileEntry = fsEntry as FileSystemFileEntry
            if (typeof fileEntry.file !== "function") {
              resolve(null)
              return
            }
            fileEntry.file(
              (file) => void readImagePart(file).then(resolve),
              () => resolve(null),
            )
          }),
        })
      }
      continue
    }
    const file = item.getAsFile()
    if (file) {
      const rel =
        "webkitRelativePath" in file &&
        typeof file.webkitRelativePath === "string" &&
        file.webkitRelativePath.length > 0
          ? file.webkitRelativePath
          : file.name
      entries.push({
        name: rel,
        kindHint: file.type === "" && file.size === 0 ? undefined : "file",
        imagePromise: readImagePart(file),
      })
    }
  }

  if (entries.length === 0 && dataTransfer.files?.length) {
    for (const file of Array.from(dataTransfer.files)) {
      const rel =
        "webkitRelativePath" in file &&
        typeof file.webkitRelativePath === "string" &&
        file.webkitRelativePath.length > 0
          ? file.webkitRelativePath
          : file.name
      entries.push({
        name: rel,
        kindHint: file.type === "" && file.size === 0 ? undefined : "file",
        imagePromise: readImagePart(file),
      })
    }
  }

  return { customAttachmentJson, uriList, plainText, entries }
}

export async function resolveCapturedDropAttachments(
  captured: CapturedDropData,
  files: ReadonlyArray<string>,
  dirs: ReadonlyArray<string>,
  workspaceRoot?: string,
): Promise<PromptAttachmentDto[]> {
  const resolved: PromptAttachmentDto[] = []
  const seen = new Set<string>()
  const absolute = (path: string) => joinWorkspaceRoot(workspaceRoot, path)
  const push = (att: PromptAttachmentDto | null) => {
    if (!att || !att.path) return
    const key = `${att.kind}:${att.path}`
    if (!seen.has(key)) {
      seen.add(key)
      resolved.push(att)
    }
  }

  if (captured.customAttachmentJson) {
    try {
      const parsed = JSON.parse(captured.customAttachmentJson) as
        | PromptAttachmentDto
        | PromptAttachmentDto[]
      const list = Array.isArray(parsed) ? parsed : [parsed]
      for (const item of list) {
        if (
          item &&
          typeof item.path === "string" &&
          (item.kind === "file" || item.kind === "dir")
        ) {
          push(
            resolveDroppedPath(
              item.path,
              item.kind,
              files,
              dirs,
              workspaceRoot,
            ),
          )
        }
      }
    } catch {
      // Ignore malformed custom drag payload
    }
  }

  if (captured.uriList) {
    for (const line of captured.uriList.split(/\r?\n/)) {
      const trimmed = line.trim()
      if (!trimmed || trimmed.startsWith("#")) continue
      push(resolveDroppedPath(trimmed, undefined, files, dirs, workspaceRoot))
    }
  }

  for (const entry of captured.entries) {
    const entryName = normalizeSlash(entry.name)
    const coveredIdx = resolved.findIndex(
      (att) => att.path === entryName || att.path.endsWith(`/${entryName}`),
    )
    if (coveredIdx !== -1) {
      const image = entry.imagePromise ? await entry.imagePromise : null
      if (image) {
        resolved[coveredIdx] = {
          ...resolved[coveredIdx],
          imageBase64: image.imageBase64,
          mimeType: image.mimeType,
        }
      }
      continue
    }
    if (entry.kindHint === "dir") {
      const childNames = entry.childNamesPromise
        ? await entry.childNamesPromise
        : []
      const matched = disambiguateDir(entry.name, childNames, files, dirs)
      push({ path: absolute(matched ?? cleanDirPath(entry.name)), kind: "dir" })
    } else if (entry.kindHint === "file") {
      const resolvedFile = resolveDroppedPath(
        entry.name,
        "file",
        files,
        dirs,
        workspaceRoot,
      )
      const image = entry.imagePromise ? await entry.imagePromise : null
      const base = resolvedFile ?? {
        path: normalizeSlash(entry.name),
        kind: "file" as const,
      }
      push(
        image
          ? {
              ...base,
              imageBase64: image.imageBase64,
              mimeType: image.mimeType,
            }
          : base,
      )
    } else {
      const guessed = resolveDroppedPath(
        entry.name,
        undefined,
        files,
        dirs,
        workspaceRoot,
      )
      const image = entry.imagePromise ? await entry.imagePromise : null
      push(
        image
          ? {
              ...(guessed ?? {
                path: absolute(entry.name),
                kind: "file" as const,
              }),
              imageBase64: image.imageBase64,
              mimeType: image.mimeType,
            }
          : (guessed ?? { path: absolute(entry.name), kind: "file" }),
      )
    }
  }

  if (
    resolved.length === 0 &&
    captured.plainText &&
    !captured.plainText.includes("\n") &&
    !captured.plainText.includes(" ")
  ) {
    push(
      resolveDroppedPath(
        captured.plainText,
        undefined,
        files,
        dirs,
        workspaceRoot,
      ),
    )
  }

  return resolved
}

export function canAcceptDrop(dataTransfer: DataTransfer | null): boolean {
  if (!dataTransfer) return false
  const types = Array.from(dataTransfer.types ?? [])
  return (
    types.includes("Files") ||
    types.includes(MEERAI_ATTACHMENT_MIME) ||
    types.includes("text/uri-list")
  )
}
