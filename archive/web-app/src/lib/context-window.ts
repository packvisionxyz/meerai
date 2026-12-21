export type ContextWindowParseResult =
  | { ok: true; value: number | null }
  | { ok: false; reason: "notWholeNumber" | "zero" | "outOfRange" }

export function parseContextWindow(raw: string): ContextWindowParseResult {
  const trimmed = raw.trim()
  if (!trimmed) return { ok: true, value: null }
  const lower = trimmed.toLowerCase()
  let digits = lower
  let multiplier = 1
  if (lower.endsWith("k")) {
    digits = lower.slice(0, -1)
    multiplier = 1024
  } else if (lower.endsWith("m")) {
    digits = lower.slice(0, -1)
    multiplier = 1024 * 1024
  }
  digits = digits.trim()
  if (!digits || !/^\d+$/.test(digits)) {
    return { ok: false, reason: "notWholeNumber" }
  }
  const value = Number(digits) * multiplier
  if (!Number.isSafeInteger(value)) {
    return { ok: false, reason: "outOfRange" }
  }
  if (value === 0) return { ok: false, reason: "zero" }
  return { ok: true, value }
}

export function contextWindowHint(raw: string): string | null {
  const trimmed = raw.trim()
  const parsed = parseContextWindow(trimmed)
  if (!parsed.ok || parsed.value == null) return null
  if (trimmed === String(parsed.value)) return null
  return `${trimmed} = ${parsed.value} tokens`
}
