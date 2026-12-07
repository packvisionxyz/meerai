import { Fragment, memo, type ReactNode } from "react"

import {
  getWebCore,
  type MarkdownBlock,
  type MarkdownInline,
  type TableAlign,
} from "@/wasm/index.ts"

import { CodeBlock } from "./ai-elements/code-block.tsx"

export interface MarkdownProps {
  source: string
  onCopy?: (text: string) => void
  onPathClick?: (command: string) => void
}

function renderInlines(
  inlines: ReadonlyArray<MarkdownInline>,
  onPathClick?: (command: string) => void,
): ReactNode {
  return inlines.map((inline, idx) => renderInline(inline, idx, onPathClick))
}

function renderInline(
  inline: MarkdownInline,
  key: number,
  onPathClick?: (command: string) => void,
): ReactNode {
  switch (inline.type) {
    case "text":
      return <Fragment key={key}>{inline.data.text}</Fragment>
    case "lineBreak":
      return <br key={key} />
    case "code": {
      const cmd = inline.data.pathCommand
      if (cmd && onPathClick) {
        return (
          <code
            key={key}
            className="md-code md-code-path"
            title="Open in editor"
            role="button"
            tabIndex={0}
            onClick={() => onPathClick(cmd)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault()
                onPathClick(cmd)
              }
            }}
          >
            {inline.data.text}
          </code>
        )
      }
      if (cmd) {
        return (
          <code key={key} className="md-code md-code-path" title={cmd}>
            {inline.data.text}
          </code>
        )
      }
      return (
        <code key={key} className="md-code">
          {inline.data.text}
        </code>
      )
    }
    case "strong":
      return (
        <strong key={key}>
          {renderInlines(inline.data.inlines, onPathClick)}
        </strong>
      )
    case "emph":
      return (
        <em key={key}>{renderInlines(inline.data.inlines, onPathClick)}</em>
      )
    case "strikethrough":
      return (
        <del key={key}>{renderInlines(inline.data.inlines, onPathClick)}</del>
      )
    case "superscript":
      return (
        <sup key={key}>{renderInlines(inline.data.inlines, onPathClick)}</sup>
      )
    case "subscript":
      return (
        <sub key={key}>{renderInlines(inline.data.inlines, onPathClick)}</sub>
      )
    case "link": {
      const children = renderInlines(inline.data.inlines, onPathClick)
      if (inline.data.url) {
        return (
          <a
            key={key}
            className="md-link"
            href={inline.data.url}
            target="_blank"
            rel="noopener noreferrer"
            referrerPolicy="no-referrer"
          >
            {children}
          </a>
        )
      }
      return (
        <span key={key} className="md-link-blocked">
          {children}
        </span>
      )
    }
    case "image": {
      const altContent =
        inline.data.alt.length > 0
          ? renderInlines(inline.data.alt, onPathClick)
          : inline.data.rawUrl
      if (inline.data.url) {
        return (
          <a
            key={key}
            className="md-image"
            href={inline.data.url}
            target="_blank"
            rel="noopener noreferrer"
            referrerPolicy="no-referrer"
          >
            {altContent}
          </a>
        )
      }
      return (
        <span key={key} className="md-link-blocked">
          {altContent}
        </span>
      )
    }
    case "footnoteReference":
      return (
        <sup key={key} className="md-footnote-ref">
          [{inline.data.label}]
        </sup>
      )
    case "math":
      return (
        <code key={key} className="md-math">
          {inline.data.text}
        </code>
      )
  }
}

function alignStyle(alignment: TableAlign | undefined): {
  textAlign: "left" | "center" | "right"
} {
  return { textAlign: alignment ?? "left" }
}

function renderBlocks(
  blocks: ReadonlyArray<MarkdownBlock>,
  onCopy?: (text: string) => void,
  onPathClick?: (command: string) => void,
): ReactNode {
  return blocks.map((block, idx) =>
    renderBlock(block, idx, onCopy, onPathClick),
  )
}

function renderBlock(
  block: MarkdownBlock,
  key: number,
  onCopy?: (text: string) => void,
  onPathClick?: (command: string) => void,
): ReactNode {
  switch (block.type) {
    case "paragraph":
      return (
        <p key={key} className="md-p">
          {renderInlines(block.data.inlines, onPathClick)}
        </p>
      )
    case "heading": {
      const inner = renderInlines(block.data.inlines, onPathClick)
      switch (block.data.level) {
        case 1:
          return (
            <h1 key={key} className="md-h">
              {inner}
            </h1>
          )
        case 2:
          return (
            <h2 key={key} className="md-h">
              {inner}
            </h2>
          )
        case 3:
          return (
            <h3 key={key} className="md-h">
              {inner}
            </h3>
          )
        case 4:
          return (
            <h4 key={key} className="md-h">
              {inner}
            </h4>
          )
        case 5:
          return (
            <h5 key={key} className="md-h">
              {inner}
            </h5>
          )
        default:
          return (
            <h6 key={key} className="md-h">
              {inner}
            </h6>
          )
      }
    }
    case "codeBlock":
      return (
        <CodeBlock
          key={key}
          lang={block.data.lang}
          code={block.data.code}
          tokens={block.data.tokens}
          onCopy={onCopy}
        />
      )
    case "blockQuote":
      return (
        <blockquote key={key} className="md-quote">
          {renderBlocks(block.data.blocks, onCopy, onPathClick)}
        </blockquote>
      )
    case "list": {
      const items = block.data.items.map((item, itemIdx) => {
        const inner = renderBlocks(item.blocks, onCopy, onPathClick)
        if (item.task === "done") {
          return (
            <li
              key={itemIdx}
              className="md-task md-task-done"
              role="checkbox"
              aria-checked="true"
            >
              {inner}
            </li>
          )
        }
        if (item.task === "open") {
          return (
            <li
              key={itemIdx}
              className="md-task md-task-open"
              role="checkbox"
              aria-checked="false"
            >
              {inner}
            </li>
          )
        }
        return <li key={itemIdx}>{inner}</li>
      })
      if (block.data.ordered) {
        return (
          <ol
            key={key}
            className="md-list"
            start={block.data.start !== 1 ? block.data.start : undefined}
          >
            {items}
          </ol>
        )
      }
      return (
        <ul key={key} className="md-list">
          {items}
        </ul>
      )
    }
    case "table":
      return (
        <div key={key} className="md-table-wrap">
          <table className="md-table">
            <thead>
              {block.data.head.map((row, rowIdx) => (
                <tr key={rowIdx}>
                  {row.map((cell, colIdx) => (
                    <th
                      key={colIdx}
                      style={alignStyle(block.data.alignments[colIdx])}
                    >
                      {renderInlines(cell, onPathClick)}
                    </th>
                  ))}
                </tr>
              ))}
            </thead>
            <tbody>
              {block.data.body.map((row, rowIdx) => (
                <tr key={rowIdx}>
                  {row.map((cell, colIdx) => (
                    <td
                      key={colIdx}
                      style={alignStyle(block.data.alignments[colIdx])}
                    >
                      {renderInlines(cell, onPathClick)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )
    case "thematicBreak":
      return <hr key={key} className="md-rule" />
    case "htmlBlock":
      return (
        <pre key={key} className="md-html">
          {block.data.text}
        </pre>
      )
    case "frontMatter":
      return (
        <pre key={key} className="md-frontmatter">
          {block.data.text}
        </pre>
      )
    case "footnoteDefinition":
      return (
        <div key={key} className="md-footnote" id={block.data.id}>
          <span className="md-footnote-label">[{block.data.label}]</span>
          <div className="md-footnote-body">
            {renderBlocks(block.data.blocks, onCopy, onPathClick)}
          </div>
        </div>
      )
    case "mathBlock":
      return (
        <pre key={key} className="md-math-block">
          {block.data.text}
        </pre>
      )
    case "alert":
      return (
        <div key={key} className={`md-alert md-alert-${block.data.kind}`}>
          <div className="md-alert-title">{block.data.title}</div>
          {renderBlocks(block.data.blocks, onCopy, onPathClick)}
        </div>
      )
    case "descriptionList":
      return (
        <dl key={key} className="md-dl">
          {renderBlocks(block.data.items, onCopy, onPathClick)}
        </dl>
      )
    case "descriptionTerm":
      return (
        <dt key={key} className="md-dt">
          {renderInlines(block.data.inlines, onPathClick)}
        </dt>
      )
    case "descriptionDetails":
      return (
        <dd key={key} className="md-dd">
          {renderBlocks(block.data.blocks, onCopy, onPathClick)}
        </dd>
      )
  }
}

export const Markdown = memo(function Markdown({
  source,
  onCopy,
  onPathClick,
}: MarkdownProps) {
  const doc = getWebCore().renderMarkdownTree(source)
  return (
    <div className="markdown">
      {renderBlocks(doc.blocks, onCopy, onPathClick)}
    </div>
  )
})
