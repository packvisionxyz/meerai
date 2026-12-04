use serde::de::DeserializeOwned;

pub fn strip_jsonc(input: &str) -> String {
    let without_comments = strip_comments(input);
    strip_trailing_commas(&without_comments)
}

pub fn parse_jsonc<T: DeserializeOwned>(input: &str) -> Result<T, serde_json::Error> {
    let clean = strip_jsonc(input);
    serde_json::from_str(&clean)
}

fn strip_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap_or('\0');
        let ch_len = ch.len_utf8();

        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch_len;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += ch_len;
            continue;
        }

        if ch == '/' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if next == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if next == b'*' {
                i += 2;
                while i < bytes.len() {
                    if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
                continue;
            }
        }

        out.push(ch);
        i += ch_len;
    }

    out
}

fn strip_trailing_commas(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap_or('\0');
        let ch_len = ch.len_utf8();

        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch_len;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += ch_len;
            continue;
        }

        if ch == ',' {
            let mut lookahead = i + 1;
            while lookahead < bytes.len() && bytes[lookahead].is_ascii_whitespace() {
                lookahead += 1;
            }
            if lookahead < bytes.len() && (bytes[lookahead] == b'}' || bytes[lookahead] == b']') {
                i += 1;
                continue;
            }
        }

        out.push(ch);
        i += ch_len;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize, PartialEq)]
    struct Sample {
        schema: String,
        items: Vec<i32>,
    }

    #[test]
    fn strips_comments_and_trailing_commas_while_preserving_urls_in_strings() {
        let raw = r#"{
            // top comment
            "schema": "https://meerai.packvision.xyz/schemas/workspace-config.schema.json",
            /* multi-line
               comment with // inside */
            "items": [
                1,
                2, // inline comment
            ],
        }"#;
        let parsed: Sample = parse_jsonc(raw).expect("valid jsonc");
        assert_eq!(
            parsed,
            Sample {
                schema: "https://meerai.packvision.xyz/schemas/workspace-config.schema.json"
                    .to_string(),
                items: vec![1, 2],
            }
        );
    }

    #[test]
    fn preserves_escaped_quotes_and_comment_markers_inside_strings() {
        let raw = r#"{
            "schema": "quote \" /* not a comment */ // still string",
            "items": [42,],
        }"#;
        let parsed: Sample = parse_jsonc(raw).expect("valid jsonc");
        assert_eq!(
            parsed.schema,
            r#"quote " /* not a comment */ // still string"#
        );
        assert_eq!(parsed.items, vec![42]);
    }
}
