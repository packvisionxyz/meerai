import {
  Copy01Icon,
  FileScriptIcon,
  TextWrapIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { memo, useState } from "react"

import { Button } from "@/components/ui/button.tsx"
import {
  CodeBlockActions,
  CodeBlockContent,
  CodeBlockHeader,
  CodeBlock as CodeBlockRoot,
  CodeBlockTitle,
} from "@/components/ui/code-block.tsx"
import {
  getWebCore,
  type HighlightKind,
  type HighlightToken,
} from "@/wasm/index.ts"

export interface CodeBlockProps {
  lang: string
  code: string
  tokens?: ReadonlyArray<HighlightToken>
  onCopy?: (text: string) => void
}

function tokenClass(kind: HighlightKind): string | undefined {
  switch (kind) {
    case "comment":
      return "tok-comment"
    case "string":
      return "tok-string"
    case "number":
      return "tok-number"
    case "keyword":
      return "tok-keyword"
    case "function":
      return "tok-function"
    case "type":
      return "tok-type"
    case "plain":
      return undefined
  }
}

export const CodeBlock = memo(function CodeBlock({
  lang,
  code,
  tokens,
  onCopy,
}: CodeBlockProps) {
  const [copied, setCopied] = useState(false)
  const [wrap, setWrap] = useState(false)
  const label = lang.trim() || "text"
  const resolvedTokens =
    tokens && tokens.length > 0 ? tokens : getWebCore().highlight(lang, code)

  if (code.trim().length === 0) {
    return null
  }

  const handleCopy = () => {
    onCopy?.(code)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1500)
  }

  return (
    <CodeBlockRoot
      size="sm"
      className="bg-surface border-hairline my-2.5 rounded-xl border ring-0"
    >
      <CodeBlockHeader className="border-divider bg-surface-subtle/60 border-b py-2">
        <CodeBlockTitle className="text-muted-foreground text-2xs flex items-center gap-1.5 font-mono font-normal">
          <HugeiconsIcon
            icon={FileScriptIcon}
            strokeWidth={2}
            className="text-faint size-3.5 shrink-0"
            aria-hidden="true"
          />
          <span className="truncate">{label}</span>
        </CodeBlockTitle>
        <CodeBlockActions className="static m-0 opacity-100">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label={wrap ? "Disable line wrap" : "Wrap lines"}
            aria-pressed={wrap}
            title={wrap ? "Disable line wrap" : "Wrap lines"}
            onClick={() => setWrap((w) => !w)}
            className={wrap ? "bg-surface-active text-foreground" : ""}
          >
            <HugeiconsIcon
              icon={TextWrapIcon}
              strokeWidth={2}
              aria-hidden="true"
            />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label={copied ? "Copied" : "Copy"}
            title="Copy code"
            onClick={handleCopy}
          >
            <HugeiconsIcon
              icon={copied ? Tick02Icon : Copy01Icon}
              strokeWidth={2}
              className={copied ? "text-success" : undefined}
              aria-hidden="true"
            />
          </Button>
        </CodeBlockActions>
      </CodeBlockHeader>
      <CodeBlockContent wrap={wrap} className="text-xs leading-relaxed">
        {resolvedTokens.map((tok, index) => {
          const cls = tokenClass(tok.kind)
          return cls ? (
            <span key={index} className={cls}>
              {tok.text}
            </span>
          ) : (
            tok.text
          )
        })}
      </CodeBlockContent>
    </CodeBlockRoot>
  )
})
