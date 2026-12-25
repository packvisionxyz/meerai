use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::kernel::limits::MAX_JSON_DEPTH;
use crate::kernel::manifest::KernelError;

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn strip_jsonc(input: &str) -> String {
    let without_comments = strip_comments(input);
    strip_trailing_commas(&without_comments)
}

pub fn check_json_depth(input: &str, max_depth: usize) -> Result<(), KernelError> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match ch {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > max_depth {
                    return Err(KernelError::DepthLimitExceeded { max_depth });
                }
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

pub fn parse_jsonc<T: DeserializeOwned>(input: &str) -> Result<T, KernelError> {
    let clean = strip_jsonc(input);
    check_json_depth(&clean, MAX_JSON_DEPTH)?;
    serde_json::from_str(&clean).map_err(|err| KernelError::Parse(err.to_string()))
}

fn strip_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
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
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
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
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && (bytes[j] == b'}' || bytes[j] == b']') {
                i += ch_len;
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

    #[test]
    fn strips_comments_and_trailing_commas_while_preserving_strings() {
        let input = r#"{
            // line comment
            "url": "https://example.com//keep/*ok*/",
            /* block
               comment */
            "items": [1, 2, 3,],
        }"#;
        let value: serde_json::Value = parse_jsonc(input).unwrap();
        assert_eq!(value["url"], "https://example.com//keep/*ok*/");
        assert_eq!(value["items"], serde_json::json!([1, 2, 3]));
    }

    #[test]
    fn rejects_excessive_json_nesting() {
        let deep = format!(
            "{}{}",
            "[".repeat(MAX_JSON_DEPTH + 1),
            "]".repeat(MAX_JSON_DEPTH + 1)
        );
        assert!(matches!(
            parse_jsonc::<serde_json::Value>(&deep),
            Err(KernelError::DepthLimitExceeded { .. })
        ));
    }
}
