pub fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

pub fn ceil_char_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index < text.len() && !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

pub fn truncate_middle(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }

    let head_budget = max_bytes / 2;
    let tail_budget = max_bytes - head_budget;
    let head_end = floor_char_boundary(text, head_budget);
    let tail_start = ceil_char_boundary(text, text.len() - tail_budget);
    let omitted = tail_start.saturating_sub(head_end);

    format!(
        "{}\n... [{omitted} bytes omitted] ...\n{}",
        &text[..head_end],
        &text[tail_start..]
    )
}

pub fn truncate_single_line(text: &str, max_chars: usize) -> String {
    let single: String = text
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .take(max_chars + 1)
        .collect();
    if single.chars().count() > max_chars {
        let prefix: String = single.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{prefix}...")
    } else {
        single
    }
}

fn percent_decode_bytes(input: &str, plus_as_space: bool, strict: bool) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' if plus_as_space => {
                out.push(b' ');
                index += 1;
            }
            b'%' => {
                let high = bytes.get(index + 1).and_then(|b| (*b as char).to_digit(16));
                let low = bytes.get(index + 2).and_then(|b| (*b as char).to_digit(16));
                match (high, low) {
                    (Some(h), Some(l)) => {
                        out.push(((h << 4) | l) as u8);
                        index += 3;
                    }
                    _ if strict => return None,
                    _ => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    Some(out)
}

pub fn percent_decode_strict(input: &str) -> Option<String> {
    let bytes = percent_decode_bytes(input, false, true)?;
    String::from_utf8(bytes).ok()
}

pub fn percent_decode_form(input: &str) -> String {
    let bytes = percent_decode_bytes(input, true, false).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decode_handles_strict_and_form_inputs() {
        assert_eq!(
            percent_decode_strict("https%3A%2F%2Fexample.com%2Fa%3Fb%3D1"),
            Some("https://example.com/a?b=1".to_string())
        );
        assert_eq!(percent_decode_strict("100%"), None);
        assert_eq!(percent_decode_strict("%zz"), None);
        assert_eq!(percent_decode_form("a%2Bb+c%zz"), "a+b c%zz");
    }
}
