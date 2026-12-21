export type HighlightKind =
  | "plain"
  | "comment"
  | "string"
  | "number"
  | "keyword"
  | "function"
  | "type"

export interface HighlightToken {
  kind: HighlightKind
  text: string
}

export type TaskState = "open" | "done"
export type TableAlign = "left" | "center" | "right"
export type AlertKind = "note" | "tip" | "important" | "warning" | "caution"

export interface MarkdownListItem {
  task: TaskState | null
  blocks: MarkdownBlock[]
}

export type MarkdownInline =
  | { type: "text"; data: { text: string } }
  | { type: "lineBreak" }
  | { type: "code"; data: { text: string; pathCommand: string | null } }
  | { type: "strong"; data: { inlines: MarkdownInline[] } }
  | { type: "emph"; data: { inlines: MarkdownInline[] } }
  | { type: "strikethrough"; data: { inlines: MarkdownInline[] } }
  | { type: "superscript"; data: { inlines: MarkdownInline[] } }
  | { type: "subscript"; data: { inlines: MarkdownInline[] } }
  | { type: "link"; data: { url: string | null; inlines: MarkdownInline[] } }
  | {
      type: "image"
      data: { url: string | null; alt: MarkdownInline[]; rawUrl: string }
    }
  | { type: "footnoteReference"; data: { label: string } }
  | { type: "math"; data: { text: string } }

export type MarkdownBlock =
  | { type: "paragraph"; data: { inlines: MarkdownInline[] } }
  | { type: "heading"; data: { level: number; inlines: MarkdownInline[] } }
  | {
      type: "codeBlock"
      data: { lang: string; code: string; tokens: HighlightToken[] }
    }
  | { type: "blockQuote"; data: { blocks: MarkdownBlock[] } }
  | {
      type: "list"
      data: { ordered: boolean; start: number; items: MarkdownListItem[] }
    }
  | {
      type: "table"
      data: {
        alignments: TableAlign[]
        head: MarkdownInline[][][]
        body: MarkdownInline[][][]
      }
    }
  | { type: "thematicBreak" }
  | { type: "htmlBlock"; data: { text: string } }
  | { type: "frontMatter"; data: { text: string } }
  | {
      type: "footnoteDefinition"
      data: { id: string; label: string; blocks: MarkdownBlock[] }
    }
  | { type: "mathBlock"; data: { text: string } }
  | {
      type: "alert"
      data: { kind: AlertKind; title: string; blocks: MarkdownBlock[] }
    }
  | { type: "descriptionList"; data: { items: MarkdownBlock[] } }
  | { type: "descriptionTerm"; data: { inlines: MarkdownInline[] } }
  | { type: "descriptionDetails"; data: { blocks: MarkdownBlock[] } }

export interface MarkdownDocument {
  blocks: MarkdownBlock[]
}

export interface CommandItem {
  group: string
  name: string
  args: string
  label: string
  insert: string
  description: string
  takesArg: boolean
  aliasOf: string | null
}

export interface ParsedSlashCommand {
  command: string
  canonical: string | null
  arg: string
  known: boolean
}

export interface WebCoreApi {
  readonly isWasm: boolean
  renderMarkdownTree(source: string): MarkdownDocument
  highlight(lang: string, code: string): HighlightToken[]
  listCommands(): CommandItem[]
  parseSlashCommand(input: string): ParsedSlashCommand | null
  completeCommand(prefix: string): CommandItem[]
}
