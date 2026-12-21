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
  imagePromise?: Promise<ImagePart | null>
}

export interface ImagePart {
  imageBase64: string
  mimeType: string
}

const SENDABLE_IMAGE_TYPES = new Set([
  "image/png",
  "image/jpeg",
  "image/gif",
  "image/webp",
])
const IMAGE_EXTENSION_TYPES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  heic: "image/heic",
  heif: "image/heif",
  avif: "image/avif",
  bmp: "image/bmp",
  tif: "image/tiff",
  tiff: "image/tiff",
}
const MAX_SOURCE_IMAGE_BYTES = 50 * 1024 * 1024
export const MAX_SENT_IMAGE_BYTES = 3_750_000
export const MAX_IMAGE_EDGE = 1568
const JPEG_QUALITIES = [0.9, 0.8, 0.7, 0.6]

function imageTypeOf(file: File): string | null {
  const declared = file.type.toLowerCase()
  if (declared.startsWith("image/")) return declared
  const ext = file.name.split(".").pop()?.toLowerCase() ?? ""
  return IMAGE_EXTENSION_TYPES[ext] ?? null
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = ""
  const chunk = 0x8000
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk))
  }
  return btoa(binary)
}

async function blobToPart(blob: Blob, mimeType: string): Promise<ImagePart> {
  const bytes = new Uint8Array(await blob.arrayBuffer())
  return { imageBase64: bytesToBase64(bytes), mimeType }
}

function canvasToBlob(
  canvas: HTMLCanvasElement,
  type: string,
  quality?: number,
): Promise<Blob | null> {
  return new Promise((resolve) => {
    try {
      canvas.toBlob((blob) => resolve(blob), type, quality)
    } catch {
      resolve(null)
    }
  })
}

async function reencodeImage(
  source: Blob,
  sourceType: string,
): Promise<ImagePart | null> {
  if (typeof createImageBitmap !== "function") return null
  if (typeof document === "undefined") return null
  let bitmap: ImageBitmap
  try {
    bitmap = await createImageBitmap(source)
  } catch {
    return null
  }
  try {
    const scale = Math.min(
      1,
      MAX_IMAGE_EDGE / Math.max(bitmap.width, bitmap.height, 1),
    )
    const width = Math.max(1, Math.round(bitmap.width * scale))
    const height = Math.max(1, Math.round(bitmap.height * scale))
    const canvas = document.createElement("canvas")
    canvas.width = width
    canvas.height = height
    const ctx = canvas.getContext("2d")
    if (!ctx) return null
    ctx.drawImage(bitmap, 0, 0, width, height)
    if (sourceType !== "image/jpeg") {
      const png = await canvasToBlob(canvas, "image/png")
      if (png && png.size <= MAX_SENT_IMAGE_BYTES) {
        return blobToPart(png, "image/png")
      }
    }
    ctx.globalCompositeOperation = "destination-over"
    ctx.fillStyle = "#ffffff"
    ctx.fillRect(0, 0, width, height)
    for (const quality of JPEG_QUALITIES) {
      const jpeg = await canvasToBlob(canvas, "image/jpeg", quality)
      if (jpeg && jpeg.size <= MAX_SENT_IMAGE_BYTES) {
        return blobToPart(jpeg, "image/jpeg")
      }
    }
    return null
  } finally {
    bitmap.close()
  }
}

async function fitsWithoutResize(
  source: Blob,
  sourceType: string,
): Promise<boolean> {
  if (!SENDABLE_IMAGE_TYPES.has(sourceType)) return false
  if (source.size > MAX_SENT_IMAGE_BYTES) return false
  if (typeof createImageBitmap !== "function") return true
  try {
    const bitmap = await createImageBitmap(source)
    const fits = Math.max(bitmap.width, bitmap.height) <= MAX_IMAGE_EDGE
    bitmap.close()
    return fits
  } catch {
    return true
  }
}

export async function readImagePart(file: File): Promise<ImagePart | null> {
  try {
    const sourceType = imageTypeOf(file)
    if (!sourceType || file.size > MAX_SOURCE_IMAGE_BYTES) return null
    const source = new Blob([await file.arrayBuffer()], { type: sourceType })
    if (await fitsWithoutResize(source, sourceType)) {
      return blobToPart(source, sourceType)
    }
    return await reencodeImage(source, sourceType)
  } catch {
    return null
  }
}

function safeImagePromise(
  promise: Promise<ImagePart | null>,
): Promise<ImagePart | null> {
  return promise.catch(() => null)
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

export function imageAttachmentPath(
  rawName: string,
  files: ReadonlyArray<string>,
  workspaceRoot?: string,
): string {
  const clean = normalizeSlash(parseFileUri(rawName))
  if (isAbsolutePath(clean)) return clean
  const matched = bestWorkspaceMatch(clean, files, false)
  return matched ? joinWorkspaceRoot(workspaceRoot, matched) : clean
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
    const directFile = fsEntry?.isDirectory ? null : item.getAsFile()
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
          imagePromise: directFile
            ? safeImagePromise(readImagePart(directFile))
            : readEntryImage(fsEntry as FileSystemFileEntry),
        })
      }
      continue
    }
    const file = directFile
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
        imagePromise: safeImagePromise(readImagePart(file)),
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
        imagePromise: safeImagePromise(readImagePart(file)),
      })
    }
  }

  return { customAttachmentJson, uriList, plainText, entries }
}

function entryImage(entry: DroppedEntrySnapshot): Promise<ImagePart | null> {
  return entry.imagePromise
    ? safeImagePromise(entry.imagePromise)
    : Promise.resolve(null)
}

function readEntryImage(
  fileEntry: FileSystemFileEntry,
): Promise<ImagePart | null> {
  return new Promise((resolve) => {
    if (typeof fileEntry.file !== "function") {
      resolve(null)
      return
    }
    try {
      fileEntry.file(
        (file) => void safeImagePromise(readImagePart(file)).then(resolve),
        () => resolve(null),
      )
    } catch {
      resolve(null)
    }
  })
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
      const image = await entryImage(entry)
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
      const image = await entryImage(entry)
      if (image) {
        push({
          path: imageAttachmentPath(entry.name, files, workspaceRoot),
          kind: "file",
          imageBase64: image.imageBase64,
          mimeType: image.mimeType,
        })
        continue
      }
      const resolvedFile = resolveDroppedPath(
        entry.name,
        "file",
        files,
        dirs,
        workspaceRoot,
      )
      push(
        resolvedFile ?? {
          path: normalizeSlash(entry.name),
          kind: "file",
        },
      )
    } else {
      const image = await entryImage(entry)
      if (image) {
        push({
          path: imageAttachmentPath(entry.name, files, workspaceRoot),
          kind: "file",
          imageBase64: image.imageBase64,
          mimeType: image.mimeType,
        })
        continue
      }
      const guessed = resolveDroppedPath(
        entry.name,
        undefined,
        files,
        dirs,
        workspaceRoot,
      )
      push(guessed ?? { path: absolute(entry.name), kind: "file" })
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
