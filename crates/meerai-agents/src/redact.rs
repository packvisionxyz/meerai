use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use meerai_core::{ToolObservation, ToolOutput, ToolRun};
use regex::{Captures, Regex};

pub type SecretValuesProvider = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

const MIN_LITERAL_SECRET_LEN: usize = 8;

const KEY_STEM: &str = concat!(
    r"(?:api[_-]?key|access[_-]?key|secret[_-]?key|private[_-]?key|signing[_-]?key|",
    r"client[_-]?secret|api[_-]?token|access[_-]?token|auth[_-]?token|session[_-]?token|",
    r"refresh[_-]?token|bearer[_-]?token|bot[_-]?token|webhook[_-]?(?:secret|token)|",
    r"secret|token|password|passwd|passphrase|credential|credentials)"
);

struct SecretPattern {
    replacement: String,
    regex: Regex,
}

struct AssignmentPatterns {
    double_quoted: Regex,
    single_quoted: Regex,
    unquoted: Regex,
}

#[allow(clippy::expect_used)]
fn patterns() -> &'static [SecretPattern] {
    static PATTERNS: OnceLock<Vec<SecretPattern>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            ("anthropic_key", r"sk-ant-[A-Za-z0-9_-]{20,}", None),
            ("stripe_key", r"(?:sk|rk)_live_[A-Za-z0-9]{16,}", None),
            ("openai_key", r"sk-[A-Za-z0-9_-]{20,}", None),
            ("google_api_key", r"AIza[0-9A-Za-z_-]{35}", None),
            ("github_token", r"gh[pousr]_[A-Za-z0-9]{36}", None),
            ("github_token", r"github_pat_[A-Za-z0-9_]{20,}", None),
            ("aws_access_key_id", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b", None),
            ("slack_token", r"xox[baprs]-[A-Za-z0-9-]{10,}", None),
            (
                "jwt",
                r"eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
                None,
            ),
            (
                "bearer_token",
                r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{20,}",
                None,
            ),
            (
                "auth_header",
                r"(?i)\b((?:Proxy-)?Authorization\s*:\s*(?:Basic|Token|ApiKey|Api-Key|Bot)\s+)[A-Za-z0-9._~+/=:-]{8,}",
                Some("${1}[REDACTED:auth_header]"),
            ),
            (
                "api_key_header",
                r"(?i)\b((?:X-Api-Key|X-Auth-Token|X-Access-Token|Private-Token|Api-Key)\s*:\s*)[A-Za-z0-9._~+/=:-]{8,}",
                Some("${1}[REDACTED:secret]"),
            ),
            (
                "url_credentials",
                r"([a-zA-Z][a-zA-Z0-9+.-]*://)[^/\s:@]*:[^/\s@]+@",
                Some("${1}[REDACTED:url_credentials]@"),
            ),
            (
                "url_secret",
                r#"(?i)([?&](?:api[_-]?key|access[_-]?token|auth[_-]?token|refresh[_-]?token|client[_-]?secret|bot[_-]?token|token|secret|password|passwd|key)=)[^&\s#"'<>]{6,}"#,
                Some("${1}[REDACTED:secret]"),
            ),
            (
                "private_key",
                r"-----BEGIN [A-Z0-9 -]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 -]*PRIVATE KEY-----",
                None,
            ),
        ]
        .into_iter()
        .map(|(kind, pattern, custom)| SecretPattern {
            replacement: custom
                .map(str::to_string)
                .unwrap_or_else(|| format!("[REDACTED:{kind}]")),
            regex: Regex::new(pattern).expect("static redaction pattern compiles"),
        })
        .collect()
    })
}

#[allow(clippy::expect_used)]
fn assignment_patterns() -> &'static AssignmentPatterns {
    static PATTERNS: OnceLock<AssignmentPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let double_quoted =
            format!(r#"(?i)\b([A-Za-z0-9_.-]*{KEY_STEM}["']?\s*[:=]\s*")([^"\r\n]{{8,}})""#);
        let single_quoted =
            format!(r"(?i)\b([A-Za-z0-9_.-]*{KEY_STEM}['\x22]?\s*[:=]\s*')([^'\r\n]{{8,}})'");
        let unquoted = format!(
            r"(?i)\b([A-Za-z0-9_.-]*{KEY_STEM}\s*[:=]\s*)([A-Za-z0-9._~+/=:-]{{8,}})($|[\s,;)}}\]])"
        );
        AssignmentPatterns {
            double_quoted: Regex::new(&double_quoted).expect("double quoted assignment regex"),
            single_quoted: Regex::new(&single_quoted).expect("single quoted assignment regex"),
            unquoted: Regex::new(&unquoted).expect("unquoted assignment regex"),
        }
    })
}

fn is_placeholder_or_redacted(value: &str) -> bool {
    value.starts_with(['$', '{', '[', '<'])
}

fn looks_like_quoted_secret(prefix: &str, value: &str) -> bool {
    if is_placeholder_or_redacted(value) {
        return false;
    }
    if !value.bytes().any(|b| b.is_ascii_whitespace()) {
        return true;
    }
    let prefix_lower = prefix.to_ascii_lowercase();
    if prefix_lower.contains("passphrase") {
        return true;
    }
    let trimmed = value.trim_start();
    ["bearer ", "basic ", "token ", "apikey ", "api-key ", "bot "]
        .iter()
        .any(|scheme| {
            trimmed
                .get(..scheme.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
        })
}

fn looks_like_unquoted_secret(value: &str) -> bool {
    if value.len() < MIN_LITERAL_SECRET_LEN || is_placeholder_or_redacted(value) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "undefined"
            | "null"
            | "true"
            | "false"
            | "none"
            | "absent"
            | "trusted"
            | "needs_trust"
            | "required"
            | "optional"
            | "localhost"
    ) {
        return false;
    }
    if [
        "self.",
        "this.",
        "process.env.",
        "config.",
        "state.",
        "props.",
        "req.",
        "res.",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
    {
        return false;
    }
    let has_digit = value.bytes().any(|b| b.is_ascii_digit());
    let has_token_punct = value
        .bytes()
        .any(|b| matches!(b, b':' | b'/' | b'+' | b'='));
    let long_mixed_case = value.len() >= 20
        && value.bytes().any(|b| b.is_ascii_uppercase())
        && value.bytes().any(|b| b.is_ascii_lowercase());
    has_digit || has_token_punct || long_mixed_case
}

fn redact_known_literals<'a>(mut text: Cow<'a, str>, secrets: &[String]) -> Cow<'a, str> {
    if secrets.is_empty() {
        return text;
    }
    let mut seen = HashSet::new();
    let mut literals: Vec<&str> = secrets
        .iter()
        .map(String::as_str)
        .filter(|s| s.len() >= MIN_LITERAL_SECRET_LEN && seen.insert(*s))
        .collect();
    literals.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    for literal in literals {
        if text.contains(literal) {
            text = Cow::Owned(text.replace(literal, "[REDACTED:secret]"));
        }
    }
    text
}

fn redact_assignments<'a>(mut text: Cow<'a, str>) -> Cow<'a, str> {
    let assign = assignment_patterns();
    if assign.double_quoted.is_match(&text) {
        text = Cow::Owned(
            assign
                .double_quoted
                .replace_all(&text, |caps: &Captures<'_>| {
                    let prefix = &caps[1];
                    let value = &caps[2];
                    if looks_like_quoted_secret(prefix, value) {
                        format!("{prefix}[REDACTED:secret]\"")
                    } else {
                        caps[0].to_string()
                    }
                })
                .into_owned(),
        );
    }
    if assign.single_quoted.is_match(&text) {
        text = Cow::Owned(
            assign
                .single_quoted
                .replace_all(&text, |caps: &Captures<'_>| {
                    let prefix = &caps[1];
                    let value = &caps[2];
                    if looks_like_quoted_secret(prefix, value) {
                        format!("{prefix}[REDACTED:secret]'")
                    } else {
                        caps[0].to_string()
                    }
                })
                .into_owned(),
        );
    }
    if assign.unquoted.is_match(&text) {
        text = Cow::Owned(
            assign
                .unquoted
                .replace_all(&text, |caps: &Captures<'_>| {
                    let prefix = &caps[1];
                    let value = &caps[2];
                    let suffix = &caps[3];
                    if looks_like_unquoted_secret(value) {
                        format!("{prefix}[REDACTED:secret]{suffix}")
                    } else {
                        caps[0].to_string()
                    }
                })
                .into_owned(),
        );
    }
    text
}

pub fn redact_text(input: &str) -> String {
    redact_text_with_secrets(input, &[])
}

pub fn redact_text_with_secrets(input: &str, secrets: &[String]) -> String {
    if input.is_empty() {
        return String::new();
    }

    let mut text = redact_known_literals(Cow::Borrowed(input), secrets);
    for pattern in patterns() {
        if !pattern.regex.is_match(&text) {
            continue;
        }
        text = Cow::Owned(
            pattern
                .regex
                .replace_all(&text, pattern.replacement.as_str())
                .into_owned(),
        );
    }
    redact_assignments(text).into_owned()
}

#[cfg(test)]
pub(crate) fn redact_run(run: &mut ToolRun) {
    redact_run_with_secrets(run, &[]);
}

pub(crate) fn redact_run_with_secrets(run: &mut ToolRun, secrets: &[String]) {
    redact_observation(&mut run.observation, secrets);
    match &mut run.output {
        ToolOutput::Text(text) | ToolOutput::Fail(text) | ToolOutput::Stop(text) => {
            *text = redact_text_with_secrets(text, secrets);
        }
    }
    for change in &mut run.file_changes {
        change.unified_diff = redact_text_with_secrets(&change.unified_diff, secrets);
    }
}

fn redact_observation(observation: &mut ToolObservation, secrets: &[String]) {
    observation.stdout = redact_text_with_secrets(&observation.stdout, secrets);
    observation.stderr = redact_text_with_secrets(&observation.stderr, secrets);
    if let Some(hint) = &observation.hint {
        observation.hint = Some(redact_text_with_secrets(hint, secrets));
    }
}
