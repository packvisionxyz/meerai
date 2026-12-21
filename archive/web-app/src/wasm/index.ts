import type {
  CommandItem,
  HighlightToken,
  MarkdownDocument,
  ParsedSlashCommand,
  WebCoreApi,
} from "./types.ts"

import { fallbackWebCore } from "./fallback.ts"

export type * from "./types.ts"

interface RawWasmModule {
  default: () => Promise<unknown>
  markdown_render_tree: (source: string) => string
  highlight: (lang: string, code: string) => string
  list_commands: () => string
  parse_slash_command: (input: string) => string
  complete_command: (prefix: string) => string
}

export interface WebCoreStatus {
  ready: boolean
  degraded: boolean
  error: string | null
}

const wasmModules = import.meta.glob("./pkg/meerai_web_core.js")

let activeApi: WebCoreApi = fallbackWebCore
let status: WebCoreStatus = { ready: false, degraded: false, error: null }
let initPromise: Promise<WebCoreStatus> | null = null

function wrapRawModule(mod: RawWasmModule): WebCoreApi {
  return {
    isWasm: true,
    renderMarkdownTree(source: string): MarkdownDocument {
      return JSON.parse(mod.markdown_render_tree(source)) as MarkdownDocument
    },
    highlight(lang: string, code: string): HighlightToken[] {
      return JSON.parse(mod.highlight(lang, code)) as HighlightToken[]
    },
    listCommands(): CommandItem[] {
      return JSON.parse(mod.list_commands()) as CommandItem[]
    },
    parseSlashCommand(input: string): ParsedSlashCommand | null {
      return JSON.parse(
        mod.parse_slash_command(input),
      ) as ParsedSlashCommand | null
    },
    completeCommand(prefix: string): CommandItem[] {
      return JSON.parse(mod.complete_command(prefix)) as CommandItem[]
    },
  }
}

export function initWebCore(): Promise<WebCoreStatus> {
  if (initPromise) return initPromise
  initPromise = (async () => {
    const loader = wasmModules["./pkg/meerai_web_core.js"]
    if (!loader) {
      status = {
        ready: true,
        degraded: true,
        error:
          "meerai-web-core Wasm bundle is not present; using plain text fallback.",
      }
      return status
    }
    try {
      const mod = (await loader()) as RawWasmModule
      await mod.default()
      activeApi = wrapRawModule(mod)
      status = { ready: true, degraded: false, error: null }
    } catch (error) {
      activeApi = fallbackWebCore
      status = {
        ready: true,
        degraded: true,
        error: error instanceof Error ? error.message : String(error),
      }
    }
    return status
  })()
  return initPromise
}

export function getWebCore(): WebCoreApi {
  return activeApi
}

export function getWebCoreStatus(): WebCoreStatus {
  return status
}

export function setWebCoreForTest(api: WebCoreApi | null): void {
  activeApi = api ?? fallbackWebCore
  status = {
    ready: api !== null,
    degraded: api !== null && !api.isWasm,
    error: null,
  }
  initPromise = null
}
