use std::path::Path;

use anyhow::{Result, bail};

pub(crate) fn load_path(path: &Path) -> Result<()> {
    let contents = std::fs::read_to_string(path)?;
    for (key, value) in parse_dotenv(&contents)? {
        if std::env::var_os(&key).is_none() {
            // SAFETY: called during single-threaded CLI startup before worker tasks spawn.
            unsafe {
                std::env::set_var(&key, &value);
            }
        }
    }
    Ok(())
}

pub(crate) fn load_default() -> Result<()> {
    let cwd = std::env::current_dir()?;
    for dir in cwd.ancestors() {
        let candidate = dir.join(".env");
        if candidate.is_file() {
            return load_path(&candidate);
        }
    }
    Ok(())
}

fn parse_dotenv(input: &str) -> Result<Vec<(String, String)>> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut entries = Vec::new();
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    let mut line = 1usize;

    while pos < bytes.len() {
        skip_hspace(bytes, &mut pos);
        if pos >= bytes.len() {
            break;
        }
        if bytes[pos] == b'\r' {
            pos += 1;
            continue;
        }
        if bytes[pos] == b'\n' {
            pos += 1;
            line += 1;
            continue;
        }
        if bytes[pos] == b'#' {
            skip_to_eol(bytes, &mut pos);
            continue;
        }

        let start_line = line;
        if let Some(rest) = input[pos..].strip_prefix("export")
            && rest.starts_with([' ', '\t'])
        {
            pos += "export".len();
            skip_hspace(bytes, &mut pos);
        }

        let key_start = pos;
        while pos < bytes.len() && bytes[pos] != b'=' && bytes[pos] != b'\n' && bytes[pos] != b'\r'
        {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            bail!("invalid dotenv entry at line {start_line}: missing '='");
        }
        let key = input[key_start..pos].trim_end_matches([' ', '\t']);
        if !is_valid_key(key) {
            bail!("invalid dotenv key '{key}' at line {start_line}");
        }
        pos += 1;
        skip_hspace(bytes, &mut pos);

        let value = if pos < bytes.len() && bytes[pos] == b'\'' {
            parse_single_quoted(input, &mut pos, &mut line, start_line)?
        } else if pos < bytes.len() && bytes[pos] == b'"' {
            parse_double_quoted(input, &mut pos, &mut line, start_line)?
        } else {
            parse_unquoted(input, &mut pos)
        };

        entries.push((key.to_string(), value));
    }

    Ok(entries)
}

fn parse_single_quoted(
    input: &str,
    pos: &mut usize,
    line: &mut usize,
    start_line: usize,
) -> Result<String> {
    let bytes = input.as_bytes();
    *pos += 1;
    let value_start = *pos;
    while *pos < bytes.len() && bytes[*pos] != b'\'' {
        if bytes[*pos] == b'\n' {
            *line += 1;
        }
        *pos += 1;
    }
    if *pos >= bytes.len() {
        bail!("unterminated single-quoted value at line {start_line}");
    }
    let value = input[value_start..*pos].to_string();
    *pos += 1;
    consume_trailing(input, pos, start_line)?;
    Ok(value)
}

fn parse_double_quoted(
    input: &str,
    pos: &mut usize,
    line: &mut usize,
    start_line: usize,
) -> Result<String> {
    *pos += 1;
    let mut out = String::new();
    let mut chars = input[*pos..].char_indices();

    while let Some((rel, ch)) = chars.next() {
        match ch {
            '"' => {
                *pos += rel + 1;
                consume_trailing(input, pos, start_line)?;
                return Ok(out);
            }
            '\\' => {
                let Some((_, escaped)) = chars.next() else {
                    bail!("unterminated escape sequence at line {start_line}");
                };
                match escaped {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '$' => out.push('$'),
                    '\n' => *line += 1,
                    other => out.push(other),
                }
            }
            '\n' => {
                *line += 1;
                out.push('\n');
            }
            other => out.push(other),
        }
    }

    bail!("unterminated double-quoted value at line {start_line}")
}

fn parse_unquoted(input: &str, pos: &mut usize) -> String {
    let bytes = input.as_bytes();
    let start = *pos;
    let mut end = start;

    while *pos < bytes.len() && bytes[*pos] != b'\n' && bytes[*pos] != b'\r' {
        if bytes[*pos] == b'#' && *pos > start && matches!(bytes[*pos - 1], b' ' | b'\t') {
            end = *pos;
            skip_to_eol(bytes, pos);
            return input[start..end].trim_end_matches([' ', '\t']).to_string();
        }
        *pos += 1;
        end = *pos;
    }

    input[start..end].trim_end_matches([' ', '\t']).to_string()
}

fn consume_trailing(input: &str, pos: &mut usize, start_line: usize) -> Result<()> {
    let bytes = input.as_bytes();
    skip_hspace(bytes, pos);
    if *pos >= bytes.len() || bytes[*pos] == b'\n' || bytes[*pos] == b'\r' {
        return Ok(());
    }
    if bytes[*pos] == b'#' {
        skip_to_eol(bytes, pos);
        return Ok(());
    }
    bail!("unexpected trailing characters after quoted value at line {start_line}")
}

fn skip_hspace(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && matches!(bytes[*pos], b' ' | b'\t') {
        *pos += 1;
    }
}

fn skip_to_eol(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos] != b'\n' {
        *pos += 1;
    }
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quotes_escapes_comments_and_respects_existing_env() {
        let sample = "\u{feff}# full comment\n\
            \n\
            export PLAIN=hello world  # inline comment\n\
            HASH_NO_SPACE=a#b\n\
            SINGLE='raw\\nline1\nline2' # tail\n\
            DOUBLE=\"a\\nb\\t\\\"c\\\"\\\\d\\$e\"\n\
            EMPTY=\n";

        let parsed = parse_dotenv(sample).unwrap();
        assert_eq!(
            parsed,
            vec![
                ("PLAIN".into(), "hello world".into()),
                ("HASH_NO_SPACE".into(), "a#b".into()),
                ("SINGLE".into(), "raw\\nline1\nline2".into()),
                ("DOUBLE".into(), "a\nb\t\"c\"\\d$e".into()),
                ("EMPTY".into(), String::new()),
            ]
        );
        assert!(parse_dotenv("INVALID_LINE").is_err());

        let key = "MEERAI_DOTENV_TEST_PRESERVE_EXISTING";
        let dir = std::env::temp_dir().join(format!("meerai-dotenv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".env");
        std::fs::write(&file, format!("{key}=from_file\n")).unwrap();
        unsafe {
            std::env::set_var(key, "already_set");
        }
        load_path(&file).unwrap();
        assert_eq!(std::env::var(key).as_deref(), Ok("already_set"));
        unsafe {
            std::env::remove_var(key);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
