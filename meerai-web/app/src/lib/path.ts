export function basename(path: string): string {
  const cleaned = path.replace(/[\\/]+$/, "")
  const idx = Math.max(cleaned.lastIndexOf("/"), cleaned.lastIndexOf("\\"))
  return idx === -1 ? cleaned : cleaned.slice(idx + 1)
}

export function isAbsolutePath(path: string): boolean {
  return (
    path.startsWith("/") ||
    path.startsWith("\\\\") ||
    /^[A-Za-z]:[\\/]/.test(path)
  )
}

export function joinPath(root: string, path: string): string {
  if (!path) return root
  if (isAbsolutePath(path)) return path
  const trimmedRoot = root.replace(/[\\/]+$/, "")
  if (!trimmedRoot) return path
  return `${trimmedRoot}/${path.replace(/^[\\/]+/, "")}`
}

export function expandHomePath(
  raw: string,
  homePath: string | null | undefined,
): string {
  const trimmed = raw.trim()
  if (!trimmed) return ""
  if (trimmed === "~") return homePath ?? trimmed
  if (trimmed.startsWith("~/") || trimmed.startsWith("~\\")) {
    if (!homePath) return trimmed
    return joinPath(homePath, trimmed.slice(2))
  }
  return trimmed
}
