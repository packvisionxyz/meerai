use comrak::nodes::{AlertType, AstNode, ListType, NodeValue, TableAlignment};
use comrak::{Arena, Options, parse_document};
use serde::Serialize;

use crate::code::{HighlightToken, highlight_tokens, path_command};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownDocument {
    pub blocks: Vec<MarkdownBlock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskState {
    Open,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownListItem {
    pub task: Option<TaskState>,
    pub blocks: Vec<MarkdownBlock>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MarkdownBlock {
    Paragraph {
        inlines: Vec<MarkdownInline>,
    },
    Heading {
        level: u8,
        inlines: Vec<MarkdownInline>,
    },
    CodeBlock {
        lang: String,
        code: String,
        tokens: Vec<HighlightToken>,
    },
    BlockQuote {
        blocks: Vec<MarkdownBlock>,
    },
    List {
        ordered: bool,
        start: usize,
        items: Vec<MarkdownListItem>,
    },
    Table {
        alignments: Vec<TableAlign>,
        head: Vec<Vec<Vec<MarkdownInline>>>,
        body: Vec<Vec<Vec<MarkdownInline>>>,
    },
    ThematicBreak,
    HtmlBlock {
        text: String,
    },
    FrontMatter {
        text: String,
    },
    FootnoteDefinition {
        id: String,
        label: String,
        blocks: Vec<MarkdownBlock>,
    },
    MathBlock {
        text: String,
    },
    Alert {
        kind: AlertKind,
        title: String,
        blocks: Vec<MarkdownBlock>,
    },
    DescriptionList {
        items: Vec<MarkdownBlock>,
    },
    DescriptionTerm {
        inlines: Vec<MarkdownInline>,
    },
    DescriptionDetails {
        blocks: Vec<MarkdownBlock>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MarkdownInline {
    Text {
        text: String,
    },
    LineBreak,
    Code {
        text: String,
        path_command: Option<String>,
    },
    Strong {
        inlines: Vec<MarkdownInline>,
    },
    Emph {
        inlines: Vec<MarkdownInline>,
    },
    Strikethrough {
        inlines: Vec<MarkdownInline>,
    },
    Superscript {
        inlines: Vec<MarkdownInline>,
    },
    Subscript {
        inlines: Vec<MarkdownInline>,
    },
    Link {
        url: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        local_path: Option<String>,
        inlines: Vec<MarkdownInline>,
    },
    Image {
        url: Option<String>,
        alt: Vec<MarkdownInline>,
        raw_url: String,
    },
    FootnoteReference {
        label: String,
    },
    Math {
        text: String,
    },
}

pub fn render_markdown_tree(source: &str) -> MarkdownDocument {
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.autolink = true;
    options.extension.tasklist = true;
    options.extension.footnotes = true;
    options.extension.inline_footnotes = true;
    options.extension.description_lists = true;
    options.extension.front_matter_delimiter = Some("---".to_owned());
    options.extension.multiline_block_quotes = true;
    options.extension.alerts = true;
    options.extension.superscript = true;
    options.extension.subscript = true;
    options.extension.math_dollars = true;
    options.extension.math_dollars_block = true;

    let root = parse_document(&arena, source, &options);
    let mut blocks = Vec::new();
    for child in root.children() {
        collect_block(child, &mut blocks);
    }
    MarkdownDocument { blocks }
}

fn collect_blocks<'a>(node: &'a AstNode<'a>) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    for child in node.children() {
        collect_block(child, &mut blocks);
    }
    blocks
}

fn collect_block<'a>(node: &'a AstNode<'a>, out: &mut Vec<MarkdownBlock>) {
    let value = &node.data.borrow().value;
    match value {
        NodeValue::Paragraph => {
            out.push(MarkdownBlock::Paragraph {
                inlines: collect_inlines(node),
            });
        }
        NodeValue::Heading(heading) => {
            out.push(MarkdownBlock::Heading {
                level: heading.level.clamp(1, 6),
                inlines: collect_inlines(node),
            });
        }
        NodeValue::CodeBlock(block) => {
            let lang = block.info.trim().to_owned();
            let code = block.literal.trim_end_matches('\n').to_owned();
            let tokens = highlight_tokens(&lang, &code);
            out.push(MarkdownBlock::CodeBlock { lang, code, tokens });
        }
        NodeValue::BlockQuote | NodeValue::MultilineBlockQuote(..) => {
            out.push(MarkdownBlock::BlockQuote {
                blocks: collect_blocks(node),
            });
        }
        NodeValue::List(list) => {
            let items = node
                .children()
                .map(|item| {
                    let task = match &item.data.borrow().value {
                        NodeValue::TaskItem(task) if task.symbol.is_some() => Some(TaskState::Done),
                        NodeValue::TaskItem(_) => Some(TaskState::Open),
                        _ => None,
                    };
                    MarkdownListItem {
                        task,
                        blocks: collect_blocks(item),
                    }
                })
                .collect();
            out.push(MarkdownBlock::List {
                ordered: matches!(list.list_type, ListType::Ordered),
                start: list.start,
                items,
            });
        }
        NodeValue::Table(table) => {
            let alignments = table.alignments.iter().map(map_alignment).collect();
            let mut head = Vec::new();
            let mut body = Vec::new();
            for row in node.children() {
                let is_header = matches!(
                    &row.data.borrow().value,
                    NodeValue::TableRow(r) if r.header
                );
                let cells = row.children().map(collect_inlines).collect();
                if is_header {
                    head.push(cells);
                } else {
                    body.push(cells);
                }
            }
            out.push(MarkdownBlock::Table {
                alignments,
                head,
                body,
            });
        }
        NodeValue::ThematicBreak(_) => out.push(MarkdownBlock::ThematicBreak),
        NodeValue::HtmlBlock(html) => {
            let text = html.literal.trim().to_owned();
            if !text.is_empty() {
                out.push(MarkdownBlock::HtmlBlock { text });
            }
        }
        NodeValue::FrontMatter(text) => {
            let text = text.trim().to_owned();
            if !text.is_empty() {
                out.push(MarkdownBlock::FrontMatter { text });
            }
        }
        NodeValue::FootnoteDefinition(definition) => {
            out.push(MarkdownBlock::FootnoteDefinition {
                id: format!("fn-{}", definition.name),
                label: footnote_label(&definition.name).to_owned(),
                blocks: collect_blocks(node),
            });
        }
        NodeValue::MathBlock(math) => {
            out.push(MarkdownBlock::MathBlock {
                text: math.literal.trim_end_matches('\n').to_owned(),
            });
        }
        NodeValue::Alert(alert) => {
            let title = alert
                .title
                .clone()
                .unwrap_or_else(|| alert.alert_type.default_title().to_owned());
            out.push(MarkdownBlock::Alert {
                kind: alert_kind(&alert.alert_type),
                title,
                blocks: collect_blocks(node),
            });
        }
        NodeValue::DescriptionList => {
            out.push(MarkdownBlock::DescriptionList {
                items: collect_blocks(node),
            });
        }
        NodeValue::DescriptionTerm => {
            out.push(MarkdownBlock::DescriptionTerm {
                inlines: collect_inlines(node),
            });
        }
        NodeValue::DescriptionDetails => {
            out.push(MarkdownBlock::DescriptionDetails {
                blocks: collect_blocks(node),
            });
        }
        _ => {
            for child in node.children() {
                collect_block(child, out);
            }
        }
    }
}

fn collect_inlines<'a>(node: &'a AstNode<'a>) -> Vec<MarkdownInline> {
    let mut out = Vec::new();
    for child in node.children() {
        collect_inline(child, &mut out);
    }
    out
}

fn collect_inline<'a>(node: &'a AstNode<'a>, out: &mut Vec<MarkdownInline>) {
    let value = &node.data.borrow().value;
    match value {
        NodeValue::Text(text) => push_text(out, text),
        NodeValue::SoftBreak | NodeValue::LineBreak => out.push(MarkdownInline::LineBreak),
        NodeValue::Code(code) => {
            let text = code.literal.to_owned();
            let command = path_command(&text);
            out.push(MarkdownInline::Code {
                text,
                path_command: command,
            });
        }
        NodeValue::HtmlInline(raw) => push_text(out, raw),
        NodeValue::EscapedTag(tag) => push_text(out, tag),
        NodeValue::Strong(_) => out.push(MarkdownInline::Strong {
            inlines: collect_inlines(node),
        }),
        NodeValue::Emph(_) => out.push(MarkdownInline::Emph {
            inlines: collect_inlines(node),
        }),
        NodeValue::Strikethrough(_) => out.push(MarkdownInline::Strikethrough {
            inlines: collect_inlines(node),
        }),
        NodeValue::Superscript => out.push(MarkdownInline::Superscript {
            inlines: collect_inlines(node),
        }),
        NodeValue::Subscript => out.push(MarkdownInline::Subscript {
            inlines: collect_inlines(node),
        }),
        NodeValue::Link(link) => out.push(MarkdownInline::Link {
            url: safe_url(&link.url),
            local_path: safe_local_link_path(&link.url),
            inlines: collect_inlines(node),
        }),
        NodeValue::Image(link) => out.push(MarkdownInline::Image {
            url: safe_url(&link.url),
            alt: collect_inlines(node),
            raw_url: link.url.to_owned(),
        }),
        NodeValue::FootnoteReference(reference) => out.push(MarkdownInline::FootnoteReference {
            label: footnote_label(&reference.name).to_owned(),
        }),
        NodeValue::Math(math) => out.push(MarkdownInline::Math {
            text: math.literal.trim().replace('\n', " "),
        }),
        _ => {
            for child in node.children() {
                collect_inline(child, out);
            }
        }
    }
}

fn push_text(out: &mut Vec<MarkdownInline>, text: &str) {
    if let Some(MarkdownInline::Text { text: existing }) = out.last_mut() {
        existing.push_str(text);
        return;
    }
    out.push(MarkdownInline::Text {
        text: text.to_owned(),
    });
}

fn safe_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:"))
        .then(|| url.to_owned())
}

fn safe_local_link_path(raw: &str) -> Option<String> {
    let url = raw.trim();
    if url.is_empty()
        || url.starts_with('#')
        || url.contains('\0')
        || url.chars().any(|c| c.is_ascii_whitespace())
        || safe_url(url).is_some()
    {
        return None;
    }
    if url.to_ascii_lowercase().starts_with("file://") {
        return Some(url.to_owned());
    }
    let head = url.split(['/', '#']).next().unwrap_or("");
    if let Some((before, after)) = head.split_once(':') {
        let is_line_spec = !after.is_empty()
            && after.split_once('-').is_none_or(|(a, b)| {
                !a.is_empty()
                    && !b.is_empty()
                    && a.bytes().all(|c| c.is_ascii_digit())
                    && b.bytes().all(|c| c.is_ascii_digit())
            })
            && (after.contains('-') || after.bytes().all(|c| c.is_ascii_digit()));
        if before.is_empty() || !is_line_spec {
            return None;
        }
    }
    Some(url.to_owned())
}

fn map_alignment(alignment: &TableAlignment) -> TableAlign {
    match alignment {
        TableAlignment::Center => TableAlign::Center,
        TableAlignment::Right => TableAlign::Right,
        _ => TableAlign::Left,
    }
}

fn alert_kind(alert: &AlertType) -> AlertKind {
    match alert {
        AlertType::Note => AlertKind::Note,
        AlertType::Tip => AlertKind::Tip,
        AlertType::Important => AlertKind::Important,
        AlertType::Warning => AlertKind::Warning,
        AlertType::Caution => AlertKind::Caution,
        _ => AlertKind::Note,
    }
}

fn footnote_label(name: &str) -> &str {
    name.strip_prefix("__inline_").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_headings_lists_code_and_path_links() {
        let doc = render_markdown_tree(
            "## Progress\n\n- [x] Done\n- [ ] `src/lib.rs`\n\n```rust\nlet x = 1;\n```\n",
        );
        assert_eq!(doc.blocks.len(), 3);
        assert!(matches!(
            &doc.blocks[0],
            MarkdownBlock::Heading { level: 2, .. }
        ));
        let MarkdownBlock::List { ordered, items, .. } = &doc.blocks[1] else {
            panic!("expected list block");
        };
        assert!(!ordered);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].task, Some(TaskState::Done));
        assert_eq!(items[1].task, Some(TaskState::Open));
        assert!(matches!(
            &items[1].blocks[0],
            MarkdownBlock::Paragraph { inlines }
                if matches!(
                    inlines.first(),
                    Some(MarkdownInline::Code { path_command: Some(cmd), .. })
                        if cmd == "/open src/lib.rs"
                )
        ));
        let MarkdownBlock::CodeBlock { lang, code, tokens } = &doc.blocks[2] else {
            panic!("expected code block");
        };
        assert_eq!(lang, "rust");
        assert_eq!(code, "let x = 1;");
        assert!(!tokens.is_empty());
    }

    #[test]
    fn keeps_raw_html_as_text_and_blocks_unsafe_links() {
        let doc = render_markdown_tree(
            "<div>raw</div>\n\nHi <b>bold</b> [bad](javascript:alert(1)) [ok](https://example.com) ![pic](https://example.com/a.png)\n",
        );
        assert!(matches!(
            &doc.blocks[0],
            MarkdownBlock::HtmlBlock { text } if text == "<div>raw</div>"
        ));
        let MarkdownBlock::Paragraph { inlines } = &doc.blocks[1] else {
            panic!("expected paragraph");
        };
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Text { text } if text.contains("<b>") && text.contains("</b>")
        )));
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Link {
                url: None,
                local_path: None,
                ..
            }
        )));
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Link { url: Some(u), .. } if u == "https://example.com"
        )));

        let local_doc = render_markdown_tree(
            "Open [notes](src/foo.rs#L12) or [abs](file:///tmp/a.rs#L4) or [line](foo.rs:42-50).",
        );
        let MarkdownBlock::Paragraph {
            inlines: local_inlines,
        } = &local_doc.blocks[0]
        else {
            panic!("expected paragraph");
        };
        assert!(local_inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Link {
                url: None,
                local_path: Some(p),
                ..
            } if p == "src/foo.rs#L12"
        )));
        assert!(local_inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Link {
                url: None,
                local_path: Some(p),
                ..
            } if p == "file:///tmp/a.rs#L4"
        )));
        assert!(local_inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Link {
                url: None,
                local_path: Some(p),
                ..
            } if p == "foo.rs:42-50"
        )));
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            MarkdownInline::Image { url: Some(u), .. } if u == "https://example.com/a.png"
        )));
    }

    #[test]
    fn renders_tables_alerts_footnotes_math_frontmatter_and_descriptions() {
        let src = "\
---
title: test
---

| L | C | R |
| :--- | :---: | ---: |
| a | b | c |

> [!WARNING]
> Watch out

Term
: Detail

Inline $x+1$ and footnote[^1].

[^1]: Footnote body
";
        let doc = render_markdown_tree(src);
        assert!(matches!(&doc.blocks[0], MarkdownBlock::FrontMatter { .. }));
        assert!(matches!(
            &doc.blocks[1],
            MarkdownBlock::Table { alignments, .. }
                if alignments == &[TableAlign::Left, TableAlign::Center, TableAlign::Right]
        ));
        assert!(matches!(
            &doc.blocks[2],
            MarkdownBlock::Alert {
                kind: AlertKind::Warning,
                ..
            }
        ));
        assert!(matches!(
            &doc.blocks[3],
            MarkdownBlock::DescriptionList { .. }
        ));
        assert!(matches!(
            &doc.blocks[5],
            MarkdownBlock::FootnoteDefinition { id, label, .. }
                if id == "fn-1" && label == "1"
        ));
    }

    #[test]
    fn serializes_nested_struct_fields_in_camel_case() {
        let json =
            crate::markdown_render_tree_json("`src/lib.rs` ![img](https://example.com/x.png)")
                .expect("serializes markdown tree");
        assert!(json.contains("\"pathCommand\":\"/open src/lib.rs\""));
        assert!(json.contains("\"rawUrl\":\"https://example.com/x.png\""));
    }
}
