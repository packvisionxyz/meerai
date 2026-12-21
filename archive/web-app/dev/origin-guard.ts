export type OriginDecision =
  | { kind: "pass" }
  | { kind: "rewrite"; origin: string }
  | { kind: "reject" }

const LOOPBACK_HOSTS = new Set(["127.0.0.1", "localhost"])

export function devOrigins(port: number): string[] {
  return [`http://127.0.0.1:${port}`, `http://localhost:${port}`]
}

export function parseBackendUrl(raw: string): URL {
  let parsed: URL
  try {
    parsed = new URL(raw)
  } catch {
    throw new Error(`Invalid MEERAI_WEB_URL: ${raw}`)
  }
  if (parsed.protocol !== "http:") {
    throw new Error(`MEERAI_WEB_URL must use http: (${parsed.protocol})`)
  }
  if (!LOOPBACK_HOSTS.has(parsed.hostname.toLowerCase())) {
    throw new Error(
      `MEERAI_WEB_URL must target 127.0.0.1 or localhost (${parsed.hostname})`,
    )
  }
  if (!parsed.port) {
    throw new Error("MEERAI_WEB_URL must specify an explicit port")
  }
  return parsed
}

export function normalizeOriginHeader(
  raw: string | string[] | undefined,
): string | undefined {
  if (raw === undefined) return undefined
  if (Array.isArray(raw)) {
    return raw.length === 1 ? raw[0] : "__multiple_origins__"
  }
  return raw
}

export function decideOrigin(
  incoming: string | undefined,
  allowed: readonly string[],
  backendOrigin: string,
): OriginDecision {
  if (incoming === undefined || incoming === "") {
    return { kind: "pass" }
  }
  if (allowed.includes(incoming)) {
    return { kind: "rewrite", origin: backendOrigin }
  }
  return { kind: "reject" }
}
