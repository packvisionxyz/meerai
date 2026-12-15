export type AllowlistNormalizationResult =
  | { pattern: string; display: string }
  | { error: string }

function splitTargetPort(raw: string): { host: string; port: string | null } | { error: string } {
  const idx = raw.lastIndexOf(":")
  if (idx !== -1 && !raw.slice(0, idx).includes(":")) {
    const host = raw.slice(0, idx)
    const portRaw = raw.slice(idx + 1)
    if (!/^\d+$/.test(portRaw)) {
      return { error: `Invalid network port: ${portRaw}` }
    }
    const port = Number(portRaw)
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      return { error: `Invalid network port: ${portRaw}` }
    }
    return { host, port: String(port) }
  }
  if (raw.includes(":")) {
    return { error: "Invalid network target host" }
  }
  return { host: raw, port: null }
}

function isValidHostLabels(host: string): boolean {
  if (!host || host.includes("..")) return false
  const labels = host.split(".")
  if (labels.length < 2) return false
  return labels.every(
    (label) =>
      label.length > 0 &&
      !label.startsWith("-") &&
      !label.endsWith("-") &&
      /^[a-z0-9-]+$/.test(label),
  )
}

function isLocalHostname(host: string): boolean {
  const norm = host.trim().toLowerCase().replace(/\.+$/, "")
  return norm === "localhost" || norm.endsWith(".localhost") || norm.endsWith(".local")
}

function isIpLiteral(host: string): boolean {
  if (/^\d{1,3}(\.\d{1,3}){3}$/.test(host)) {
    return host.split(".").every((part) => Number(part) <= 255)
  }
  return host.includes(":")
}

export function normalizeHostAllowlistEntry(raw: string): AllowlistNormalizationResult {
  const trimmed = raw.trim()
  if (!trimmed) {
    return { error: "Network target host cannot be empty" }
  }
  if (/\s/.test(trimmed)) {
    return { error: "Network target host cannot contain whitespace" }
  }
  const withoutScheme = trimmed
    .replace(/^https:\/\//i, "")
    .replace(/^http:\/\//i, "")
  const authority = withoutScheme.split(/[/?#]/, 1)[0] ?? ""
  if (authority.includes("@")) {
    return { error: "Network target cannot contain credentials" }
  }
  const split = splitTargetPort(authority)
  if ("error" in split) {
    return split
  }
  const lower = split.host.toLowerCase().replace(/\.+$/, "")
  if (!lower) {
    return { error: "Network target host cannot be empty" }
  }
  if (lower === "*" || lower === "*.*") {
    return { error: "Wildcard '*' is too broad; specify a domain like *.example.com" }
  }

  let displayHost: string
  let pattern: string
  const portSuffix = split.port ? `:${split.port}` : ""

  if (lower.startsWith("*.")) {
    const suffix = lower.slice(2)
    if (
      suffix.includes("*") ||
      !isValidHostLabels(suffix) ||
      isLocalHostname(suffix) ||
      isIpLiteral(suffix)
    ) {
      return { error: `Invalid wildcard network target: ${raw}` }
    }
    displayHost = `*.${suffix}`
    const escaped = suffix.replace(/\./g, "\\.")
    pattern = `^(?:[^.]+\\.)+${escaped}${portSuffix}$`
  } else {
    if (lower.includes("*")) {
      return { error: `Invalid wildcard placement in network target: ${raw}` }
    }
    const unbracketed =
      lower.startsWith("[") && lower.endsWith("]") ? lower.slice(1, -1) : lower
    if (isIpLiteral(unbracketed)) {
      return { error: "IP literals cannot be used as network targets" }
    }
    if (!isValidHostLabels(unbracketed) || isLocalHostname(unbracketed)) {
      return { error: `Invalid or local network target: ${raw}` }
    }
    displayHost = unbracketed
    const escaped = unbracketed.replace(/\./g, "\\.")
    pattern = `^${escaped}${portSuffix}$`
  }

  return {
    display: `${displayHost}${portSuffix}`,
    pattern,
  }
}

export function formatAllowlistEntry(pattern: string): string {
  const wildcardPrefix = "^(?:[^.]+\\.)+"
  if (pattern.startsWith(wildcardPrefix) && pattern.endsWith("$")) {
    const inner = pattern.slice(wildcardPrefix.length, -1)
    if (/^[a-z0-9-]+(\\\.[a-z0-9-]+)+(?::\d+)?$/.test(inner)) {
      return `*.${inner.replace(/\\\./g, ".")}`
    }
  }
  if (pattern.startsWith("^") && pattern.endsWith("$")) {
    const inner = pattern.slice(1, -1)
    if (/^[a-z0-9-]+(\\\.[a-z0-9-]+)+(?::\d+)?$/.test(inner)) {
      return inner.replace(/\\\./g, ".")
    }
  }
  return pattern
}
