export function basename(path: string): string {
  const cleaned = path.replace(/\/+$/, "")
  const idx = cleaned.lastIndexOf("/")
  return idx === -1 ? cleaned : cleaned.slice(idx + 1)
}
