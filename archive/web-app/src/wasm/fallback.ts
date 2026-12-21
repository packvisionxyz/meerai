import type {
  CommandItem,
  HighlightToken,
  MarkdownBlock,
  MarkdownDocument,
  ParsedSlashCommand,
  WebCoreApi,
} from "./types.ts"

export const fallbackWebCore: WebCoreApi = {
  isWasm: false,
  renderMarkdownTree(source: string): MarkdownDocument {
    if (!source) return { blocks: [] }
    const paragraphs = source.split(/\n{2,}/)
    const blocks: MarkdownBlock[] = paragraphs
      .filter((chunk) => chunk.length > 0)
      .map((chunk) => ({
        type: "paragraph",
        data: { inlines: [{ type: "text", data: { text: chunk } }] },
      }))
    return { blocks }
  },
  highlight(_lang: string, code: string): HighlightToken[] {
    if (!code) return []
    return [{ kind: "plain", text: code }]
  },
  listCommands(): CommandItem[] {
    return []
  },
  parseSlashCommand(input: string): ParsedSlashCommand | null {
    const trimmed = input.trim()
    if (!trimmed.startsWith("/")) return null
    const spaceIdx = trimmed.search(/\s/)
    const command = spaceIdx === -1 ? trimmed : trimmed.slice(0, spaceIdx)
    const arg = spaceIdx === -1 ? "" : trimmed.slice(spaceIdx).trim()
    return {
      command,
      canonical: null,
      arg,
      known: false,
    }
  },
  completeCommand(): CommandItem[] {
    return []
  },
}
