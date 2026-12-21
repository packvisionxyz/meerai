use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HighlightKind {
    Plain,
    Comment,
    String,
    Number,
    Keyword,
    Function,
    Type,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightToken {
    pub kind: HighlightKind,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    Rust,
    JsTs,
    Python,
    Go,
    Shell,
    Json,
    YamlToml,
    Sql,
    Generic,
}

impl Lang {
    fn from_hint(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        match lower.as_str() {
            "rs" | "rust" => Self::Rust,
            "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "javascript" | "typescript" => Self::JsTs,
            "py" | "python" => Self::Python,
            "go" | "golang" => Self::Go,
            "sh" | "bash" | "zsh" | "shell" => Self::Shell,
            "json" | "jsonc" => Self::Json,
            "yml" | "yaml" | "toml" => Self::YamlToml,
            "sql" => Self::Sql,
            _ => Self::Generic,
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else",
                "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match",
                "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct",
                "super", "trait", "true", "type", "unsafe", "use", "where", "while",
            ],
            Self::JsTs => &[
                "as",
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "delete",
                "do",
                "else",
                "enum",
                "export",
                "extends",
                "false",
                "finally",
                "for",
                "from",
                "function",
                "if",
                "implements",
                "import",
                "in",
                "instanceof",
                "interface",
                "let",
                "new",
                "null",
                "of",
                "private",
                "public",
                "readonly",
                "return",
                "static",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "type",
                "typeof",
                "undefined",
                "var",
                "void",
                "while",
                "yield",
            ],
            Self::Python => &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
                "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if",
                "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise",
                "return", "True", "try", "while", "with", "yield",
            ],
            Self::Go => &[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "false",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "nil",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "true",
                "type",
                "var",
            ],
            Self::Shell => &[
                "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function",
                "if", "in", "local", "readonly", "return", "set", "then", "unset", "until",
                "while",
            ],
            Self::Json | Self::YamlToml => &["true", "false", "null"],
            Self::Sql => &[
                "ALL", "AND", "AS", "ASC", "BY", "CREATE", "DELETE", "DESC", "DISTINCT", "DROP",
                "FROM", "GROUP", "HAVING", "IN", "INDEX", "INNER", "INSERT", "INTO", "IS", "JOIN",
                "LEFT", "LIMIT", "NOT", "NULL", "ON", "OR", "ORDER", "PRIMARY", "SELECT", "SET",
                "TABLE", "UNION", "UPDATE", "VALUES", "WHERE", "all", "and", "as", "by", "create",
                "delete", "from", "group", "in", "insert", "into", "is", "join", "limit", "not",
                "null", "on", "or", "order", "select", "set", "table", "update", "values", "where",
            ],
            Self::Generic => &[
                "async", "await", "break", "class", "const", "continue", "else", "enum", "false",
                "fn", "for", "func", "function", "if", "impl", "import", "in", "let", "match",
                "null", "pub", "return", "struct", "true", "type", "use", "var", "while",
            ],
        }
    }
}

struct HighlightSpan {
    start: usize,
    end: usize,
    kind: HighlightKind,
}

fn highlight_spans(lang_hint: &str, code: &str) -> Vec<HighlightSpan> {
    let lang = Lang::from_hint(lang_hint);
    let keywords = lang.keywords();
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut spans = Vec::new();
    let mut i = 0usize;
    let hash_comments = matches!(
        lang,
        Lang::Python | Lang::Shell | Lang::YamlToml | Lang::Generic
    );
    let slash_comments = matches!(
        lang,
        Lang::Rust | Lang::JsTs | Lang::Go | Lang::Json | Lang::Generic
    );

    while i < len {
        let b = bytes[i];

        if slash_comments && i + 1 < len && b == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push(HighlightSpan {
                start,
                end: i,
                kind: HighlightKind::Comment,
            });
            continue;
        }

        if slash_comments && i + 1 < len && b == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            spans.push(HighlightSpan {
                start,
                end: i,
                kind: HighlightKind::Comment,
            });
            continue;
        }

        if hash_comments && b == b'#' {
            let start = i;
            i += 1;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push(HighlightSpan {
                start,
                end: i,
                kind: HighlightKind::Comment,
            });
            continue;
        }

        if b == b'"' || b == b'\'' || (b == b'`' && lang == Lang::JsTs) {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' && lang == Lang::Json {
                    break;
                }
                i += 1;
            }
            spans.push(HighlightSpan {
                start,
                end: i,
                kind: HighlightKind::String,
            });
            continue;
        }

        if b.is_ascii_digit() && (i == 0 || !is_ident_continue(bytes[i - 1])) {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            spans.push(HighlightSpan {
                start,
                end: i,
                kind: HighlightKind::Number,
            });
            continue;
        }

        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let word = code.get(start..i).unwrap_or("");
            if keywords.contains(&word) {
                spans.push(HighlightSpan {
                    start,
                    end: i,
                    kind: HighlightKind::Keyword,
                });
            } else if i < len && bytes[i] == b'(' {
                spans.push(HighlightSpan {
                    start,
                    end: i,
                    kind: HighlightKind::Function,
                });
            } else if word.chars().next().is_some_and(char::is_uppercase) {
                spans.push(HighlightSpan {
                    start,
                    end: i,
                    kind: HighlightKind::Type,
                });
            }
            continue;
        }

        i += code
            .get(i..)
            .and_then(|rest| rest.chars().next())
            .map_or(1, char::len_utf8);
    }

    spans
}

pub fn highlight_tokens(lang_hint: &str, code: &str) -> Vec<HighlightToken> {
    if code.is_empty() {
        return Vec::new();
    }
    let spans = highlight_spans(lang_hint, code);
    let mut tokens = Vec::with_capacity(spans.len().saturating_mul(2).saturating_add(1));
    let mut cursor = 0usize;

    for span in spans {
        if span.start > cursor
            && let Some(plain) = code.get(cursor..span.start)
            && !plain.is_empty()
        {
            push_token(&mut tokens, HighlightKind::Plain, plain);
        }
        if let Some(slice) = code.get(span.start..span.end)
            && !slice.is_empty()
        {
            push_token(&mut tokens, span.kind, slice);
        }
        cursor = span.end.max(cursor);
    }

    if cursor < code.len()
        && let Some(tail) = code.get(cursor..)
        && !tail.is_empty()
    {
        push_token(&mut tokens, HighlightKind::Plain, tail);
    }

    tokens
}

fn push_token(tokens: &mut Vec<HighlightToken>, kind: HighlightKind, text: &str) {
    if kind == HighlightKind::Plain
        && let Some(last) = tokens.last_mut()
        && last.kind == HighlightKind::Plain
    {
        last.text.push_str(text);
        return;
    }
    tokens.push(HighlightToken {
        kind,
        text: text.to_owned(),
    });
}

pub fn path_command(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() || text.contains(char::is_whitespace) || text.contains("://") {
        return None;
    }
    if text.starts_with('/') || text.split('/').any(|part| part == "..") {
        return None;
    }
    let name = text.rsplit('/').next().unwrap_or(text);
    let stem_and_ext = match name.rsplit_once(':') {
        Some((head, suffix)) if suffix.chars().all(|ch| ch.is_ascii_digit()) => head,
        _ => name,
    };
    let (stem, extension) = stem_and_ext.rsplit_once('.')?;
    if stem.is_empty() || extension.is_empty() {
        return None;
    }
    let known = matches!(
        extension,
        "rs" | "toml"
            | "md"
            | "json"
            | "yml"
            | "yaml"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "py"
            | "go"
            | "c"
            | "h"
            | "cc"
            | "cpp"
            | "hpp"
            | "css"
            | "html"
            | "sh"
            | "sql"
            | "lock"
    );
    if !known {
        return None;
    }
    Some(format!("/open {text}"))
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(tokens: &[HighlightToken]) -> String {
        tokens.iter().map(|t| t.text.as_str()).collect()
    }

    #[test]
    fn highlights_rust_and_preserves_exact_text() {
        let code = "fn answer() -> MyType {\n    // hello 世界\n    let x = \"abc\";\n    42\n}";
        let tokens = highlight_tokens("rust", code);
        assert_eq!(joined(&tokens), code);
        assert!(tokens.contains(&HighlightToken {
            kind: HighlightKind::Keyword,
            text: "fn".into(),
        }));
        assert!(tokens.contains(&HighlightToken {
            kind: HighlightKind::Function,
            text: "answer".into(),
        }));
        assert!(tokens.contains(&HighlightToken {
            kind: HighlightKind::Type,
            text: "MyType".into(),
        }));
        assert!(tokens.contains(&HighlightToken {
            kind: HighlightKind::Comment,
            text: "// hello 世界".into(),
        }));
        assert!(tokens.contains(&HighlightToken {
            kind: HighlightKind::String,
            text: "\"abc\"".into(),
        }));
        assert!(tokens.contains(&HighlightToken {
            kind: HighlightKind::Number,
            text: "42".into(),
        }));
    }

    #[test]
    fn highlights_typescript_template_and_python_comments() {
        let ts = "export const msg = `hi`";
        let ts_tokens = highlight_tokens("ts", ts);
        assert_eq!(joined(&ts_tokens), ts);
        assert!(ts_tokens.contains(&HighlightToken {
            kind: HighlightKind::String,
            text: "`hi`".into(),
        }));

        let py = "# note\ndef run():\n    return True";
        let py_tokens = highlight_tokens("python", py);
        assert_eq!(joined(&py_tokens), py);
        assert!(py_tokens.contains(&HighlightToken {
            kind: HighlightKind::Comment,
            text: "# note".into(),
        }));
    }

    #[test]
    fn handles_empty_and_plain_text() {
        assert!(highlight_tokens("rust", "").is_empty());
        assert_eq!(
            highlight_tokens("text", "ready"),
            vec![HighlightToken {
                kind: HighlightKind::Plain,
                text: "ready".into(),
            }]
        );
    }

    #[test]
    fn clicks_a_workspace_path() {
        assert_eq!(
            path_command("src/main.rs"),
            Some("/open src/main.rs".to_string())
        );
        assert_eq!(
            path_command("meerai-tui/src/app/mod.rs:530"),
            Some("/open meerai-tui/src/app/mod.rs:530".to_string())
        );
    }

    #[test]
    fn ignores_words_urls_and_unknown_extensions() {
        assert_eq!(path_command("cargo"), None);
        assert_eq!(path_command("memory-search"), None);
        assert_eq!(path_command("https://example.com/a.rs"), None);
        assert_eq!(path_command("archive.unknownext"), None);
        assert_eq!(path_command(""), None);
    }

    #[test]
    fn ignores_absolute_and_escaping_paths() {
        assert_eq!(path_command("/etc/passwd"), None);
        assert_eq!(path_command("../outside.rs"), None);
        assert_eq!(path_command("src/../../main.rs"), None);
    }
}
