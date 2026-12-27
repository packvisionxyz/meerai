use std::collections::HashSet;

use meerai_core::text::floor_char_boundary;

const TAIL_BUFFER_MAX_BYTES: usize = 8 * 1024;
const CHECK_INTERVAL_BYTES: usize = 64;
const EXACT_MAX_CHARS: usize = 2_400;
const EXACT_MIN_CHARS: usize = 120;
const CLAUSE_MAX_CHARS: usize = 2_400;
const CLAUSE_WINDOW: usize = 10;
const CLAUSE_LOOKBACK: usize = 6;
const CLAUSE_JACCARD_NUM: usize = 3;
const CLAUSE_JACCARD_DEN: usize = 5;
const NGRAM_WINDOW_CHARS: usize = 800;
const NGRAM_LEN: usize = 5;
const NGRAM_UNIQUE_MAX_PCT: usize = 22;
const NGRAM_SECOND_HALF_NOVEL_MAX_PCT: usize = 15;
const NORMALIZED_LINE_MIN_REPEATS: usize = 10;
const SAMPLE_MAX_CHARS: usize = 60;
const TOOLLESS_SAMPLE_MAX_CHARS: usize = 80;
const TOOLLESS_REPEAT_LIMIT: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamChannel {
    Text,
    Reasoning,
}

impl StreamChannel {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Reasoning => "reasoning",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepetitionReason {
    ExactSuffix {
        period_chars: usize,
        repeats: usize,
    },
    NormalizedLineSuffix {
        repeats: usize,
    },
    ClauseSimilarity {
        matching_clauses: usize,
        window_clauses: usize,
    },
    NgramCollapse {
        unique_ratio_pct: u8,
        window_chars: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RepetitionHit {
    pub(super) channel: StreamChannel,
    pub(super) reason: RepetitionReason,
    pub(super) sample: String,
}

impl RepetitionHit {
    pub(super) fn summary(&self) -> String {
        let ch = self.channel.label();
        match self.reason {
            RepetitionReason::ExactSuffix {
                period_chars,
                repeats,
            } => format!(
                "{ch} stream repeated a {period_chars}-char phrase {repeats} times (\"{}\")",
                self.sample
            ),
            RepetitionReason::NormalizedLineSuffix { repeats } => format!(
                "{ch} stream repeated the same normalized line {repeats} times (\"{}\")",
                self.sample
            ),
            RepetitionReason::ClauseSimilarity {
                matching_clauses,
                window_clauses,
            } => format!(
                "{ch} stream repeated similar clauses ({matching_clauses}/{window_clauses} recent clauses; \"{}\")",
                self.sample
            ),
            RepetitionReason::NgramCollapse {
                unique_ratio_pct,
                window_chars,
            } => format!(
                "{ch} stream n-gram diversity collapsed to {unique_ratio_pct}% over {window_chars} chars (\"{}\")",
                self.sample
            ),
        }
    }
}

pub(super) struct StreamRepetitionDetector {
    channel: StreamChannel,
    raw_tail: String,
    prose_tail: String,
    in_code_fence: bool,
    line_prefix: String,
    line_toggled: bool,
    bytes_since_check: usize,
}

impl StreamRepetitionDetector {
    pub(super) fn new(channel: StreamChannel) -> Self {
        Self {
            channel,
            raw_tail: String::new(),
            prose_tail: String::new(),
            in_code_fence: false,
            line_prefix: String::new(),
            line_toggled: false,
            bytes_since_check: 0,
        }
    }

    pub(super) fn push(&mut self, chunk: &str) -> Option<RepetitionHit> {
        if chunk.is_empty() {
            return None;
        }
        self.raw_tail.push_str(chunk);
        self.ingest_prose(chunk);
        trim_tail_utf8(&mut self.raw_tail, TAIL_BUFFER_MAX_BYTES);
        trim_tail_utf8(&mut self.prose_tail, TAIL_BUFFER_MAX_BYTES);
        self.bytes_since_check += chunk.len();
        if self.bytes_since_check < CHECK_INTERVAL_BYTES {
            return None;
        }
        self.bytes_since_check = 0;

        self.check_exact_suffix()
            .or_else(|| self.check_normalized_line_suffix())
            .or_else(|| self.check_clause_similarity())
            .or_else(|| self.check_ngram_collapse())
    }

    pub(super) fn finish(&mut self) -> Option<RepetitionHit> {
        if self.bytes_since_check == 0 {
            return None;
        }
        self.bytes_since_check = 0;
        self.check_exact_suffix()
            .or_else(|| self.check_normalized_line_suffix())
            .or_else(|| self.check_clause_similarity())
            .or_else(|| self.check_ngram_collapse())
    }

    fn ingest_prose(&mut self, chunk: &str) {
        for ch in chunk.chars() {
            if ch == '\n' {
                if !self.in_code_fence {
                    self.prose_tail.push('\n');
                }
                self.line_prefix.clear();
                self.line_toggled = false;
                continue;
            }
            if !self.line_toggled && self.line_prefix.len() < 8 {
                self.line_prefix.push(ch);
                if self.line_prefix.trim_start().starts_with("```") {
                    let was_in_fence = self.in_code_fence;
                    self.in_code_fence = !self.in_code_fence;
                    self.line_toggled = true;
                    if was_in_fence {
                        self.prose_tail.push('\n');
                    } else if let Some(pos) = self.prose_tail.rfind('\n') {
                        self.prose_tail.truncate(pos + 1);
                    } else {
                        self.prose_tail.clear();
                    }
                    continue;
                }
            }
            if !self.in_code_fence {
                self.prose_tail.push(ch);
            }
        }
    }

    fn check_exact_suffix(&self) -> Option<RepetitionHit> {
        let chars: Vec<char> = self
            .raw_tail
            .chars()
            .rev()
            .take(EXACT_MAX_CHARS)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let n = chars.len();
        if n < EXACT_MIN_CHARS {
            return None;
        }
        let scale = if self.in_code_fence { 2 } else { 1 };
        let max_p = 600.min(n / 4);
        for p in 3..=max_p {
            let (min_repeats, min_span) = if p <= 7 {
                (20 * scale, 120 * scale)
            } else if p <= 80 {
                (8 * scale, 160 * scale)
            } else {
                (4 * scale, 400 * scale)
            };
            if n < p * min_repeats || n < min_span {
                continue;
            }
            if chars[n - 1] != chars[n - 1 - p] || chars[n - p] != chars[n - 2 * p] {
                continue;
            }
            let pattern = &chars[n - p..n];
            let mut repeats = 1usize;
            while n >= (repeats + 1) * p {
                let start = n - (repeats + 1) * p;
                if &chars[start..start + p] == pattern {
                    repeats += 1;
                } else {
                    break;
                }
            }
            if repeats >= min_repeats && repeats * p >= min_span && is_substantive_pattern(pattern)
            {
                let sample: String = pattern.iter().collect();
                return Some(RepetitionHit {
                    channel: self.channel,
                    reason: RepetitionReason::ExactSuffix {
                        period_chars: p,
                        repeats,
                    },
                    sample: truncate_sample(&sample, SAMPLE_MAX_CHARS),
                });
            }
        }
        None
    }

    fn check_normalized_line_suffix(&self) -> Option<RepetitionHit> {
        let lines: Vec<(&str, String)> = self
            .prose_tail
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('|'))
            .filter_map(|line| {
                let norm = normalize_digits_and_ws(line);
                let alnum = norm.chars().filter(|c| c.is_alphanumeric()).count();
                (norm.chars().count() >= 8 && alnum >= 2).then_some((line, norm))
            })
            .collect();
        let (last_raw, last_norm) = lines.last()?;
        let mut repeats = 0usize;
        for (_, norm) in lines.iter().rev() {
            if norm == last_norm {
                repeats += 1;
            } else {
                break;
            }
        }
        if repeats >= NORMALIZED_LINE_MIN_REPEATS {
            return Some(RepetitionHit {
                channel: self.channel,
                reason: RepetitionReason::NormalizedLineSuffix { repeats },
                sample: truncate_sample(last_raw, SAMPLE_MAX_CHARS),
            });
        }
        None
    }

    fn check_clause_similarity(&self) -> Option<RepetitionHit> {
        let slice = tail_chars_slice(&self.prose_tail, CLAUSE_MAX_CHARS);
        let mut clauses = extract_clause_infos(slice);
        if clauses.len() < 6 {
            return None;
        }
        if clauses.len() > CLAUSE_WINDOW {
            let drop_count = clauses.len() - CLAUSE_WINDOW;
            clauses.drain(0..drop_count);
        }
        let window_len = clauses.len();
        let mut matched = vec![false; window_len];
        for i in 1..window_len {
            let start = i.saturating_sub(CLAUSE_LOOKBACK);
            matched[i] =
                (start..i).any(|j| clauses_similar(&clauses[i].token_set, &clauses[j].token_set));
        }
        let consec_matches = matched.iter().rev().take_while(|&&m| m).count();
        let total_matches = matched.iter().filter(|&&m| m).count();
        let triggered = consec_matches >= 6 || (window_len >= CLAUSE_WINDOW && total_matches >= 8);
        if !triggered {
            return None;
        }

        let tail_count = consec_matches.max(6).min(window_len);
        let tail = &clauses[window_len - tail_count..];
        let mut total_tokens = 0usize;
        let mut unique_tokens = HashSet::new();
        for clause in tail {
            total_tokens += clause.tokens.len();
            for token in &clause.tokens {
                unique_tokens.insert(token.as_str());
            }
        }
        if total_tokens < 24 || unique_tokens.len() * 100 / total_tokens > 40 {
            return None;
        }

        if has_many_new_code_tokens(&clauses) {
            return None;
        }

        let matching_clauses = if consec_matches >= 6 {
            consec_matches
        } else {
            total_matches
        };
        let sample = clauses
            .last()
            .map(|c| truncate_sample(&c.raw, SAMPLE_MAX_CHARS))
            .unwrap_or_default();
        Some(RepetitionHit {
            channel: self.channel,
            reason: RepetitionReason::ClauseSimilarity {
                matching_clauses,
                window_clauses: window_len,
            },
            sample,
        })
    }

    fn check_ngram_collapse(&self) -> Option<RepetitionHit> {
        let recent_raw = tail_bytes_slice(&self.prose_tail, NGRAM_WINDOW_CHARS);
        let table_lines = recent_raw
            .lines()
            .filter(|line| line.trim_start().starts_with('|'))
            .count();
        if table_lines >= 4 {
            return None;
        }
        let clauses = extract_clause_infos(tail_chars_slice(&self.prose_tail, CLAUSE_MAX_CHARS));
        if has_many_new_code_tokens(&clauses) {
            return None;
        }
        let normalized = collapse_lowercase_ws(&self.prose_tail);
        let char_count = normalized.chars().count();
        if char_count < NGRAM_WINDOW_CHARS {
            return None;
        }
        let window: Vec<char> = normalized
            .chars()
            .skip(char_count - NGRAM_WINDOW_CHARS)
            .collect();
        let total_shingles = window.len() - NGRAM_LEN + 1;
        let mut all_shingles: HashSet<[char; NGRAM_LEN]> = HashSet::new();
        for start in 0..total_shingles {
            let shingle = [
                window[start],
                window[start + 1],
                window[start + 2],
                window[start + 3],
                window[start + 4],
            ];
            all_shingles.insert(shingle);
        }
        let unique_ratio_pct = all_shingles.len() * 100 / total_shingles;
        if unique_ratio_pct > NGRAM_UNIQUE_MAX_PCT {
            return None;
        }

        let mid = NGRAM_WINDOW_CHARS / 2;
        let first_end = mid - NGRAM_LEN + 1;
        let mut first_half: HashSet<[char; NGRAM_LEN]> = HashSet::new();
        for start in 0..first_end {
            first_half.insert([
                window[start],
                window[start + 1],
                window[start + 2],
                window[start + 3],
                window[start + 4],
            ]);
        }
        let second_total = window.len() - mid - NGRAM_LEN + 1;
        let mut second_novel = 0usize;
        for start in mid..=window.len() - NGRAM_LEN {
            let shingle = [
                window[start],
                window[start + 1],
                window[start + 2],
                window[start + 3],
                window[start + 4],
            ];
            if !first_half.contains(&shingle) {
                second_novel += 1;
            }
        }
        let second_half_novel_pct = second_novel * 100 / second_total;
        if second_half_novel_pct > NGRAM_SECOND_HALF_NOVEL_MAX_PCT {
            return None;
        }

        let sample_start = window.len().saturating_sub(SAMPLE_MAX_CHARS);
        let sample_raw: String = window[sample_start..].iter().collect();
        Some(RepetitionHit {
            channel: self.channel,
            reason: RepetitionReason::NgramCollapse {
                unique_ratio_pct: unique_ratio_pct as u8,
                window_chars: NGRAM_WINDOW_CHARS,
            },
            sample: truncate_sample(&sample_raw, SAMPLE_MAX_CHARS),
        })
    }
}

struct ClauseInfo {
    raw: String,
    tokens: Vec<String>,
    token_set: HashSet<String>,
    code_tokens: HashSet<String>,
}

#[derive(Default)]
pub(super) struct ToollessStepRepetitionTracker {
    last_norm: Option<String>,
    last_tokens: HashSet<String>,
    streak: usize,
}

impl ToollessStepRepetitionTracker {
    pub(super) fn reset(&mut self) {
        self.last_norm = None;
        self.last_tokens.clear();
        self.streak = 0;
    }

    pub(super) fn record(&mut self, text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.reset();
            return None;
        }
        let norm = normalize_digits_and_ws(trimmed);
        let (tokens, _) = tokenize_clause(trimmed);
        let substantive = tokens.len() >= 3 || trimmed.chars().count() >= 8;
        if !substantive {
            self.reset();
            return None;
        }
        let token_set: HashSet<String> = tokens.into_iter().collect();
        let similar = match &self.last_norm {
            Some(prev) => prev == &norm || jaccard_at_least(&token_set, &self.last_tokens, 65, 100),
            None => false,
        };
        if similar {
            self.streak += 1;
        } else {
            self.last_norm = Some(norm);
            self.last_tokens = token_set;
            self.streak = 1;
        }
        (self.streak >= TOOLLESS_REPEAT_LIMIT)
            .then(|| truncate_sample(trimmed, TOOLLESS_SAMPLE_MAX_CHARS))
    }
}

fn trim_tail_utf8(buf: &mut String, max_bytes: usize) {
    if buf.len() <= max_bytes {
        return;
    }
    let mut start = buf.len() - max_bytes;
    while start < buf.len() && !buf.is_char_boundary(start) {
        start += 1;
    }
    buf.drain(0..start);
}

fn tail_chars_slice(text: &str, max_chars: usize) -> &str {
    let mut count = 0usize;
    for (idx, _) in text.char_indices().rev() {
        count += 1;
        if count == max_chars {
            return &text[idx..];
        }
    }
    text
}

fn tail_bytes_slice(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut start = text.len() - max_bytes;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn is_substantive_pattern(pattern: &[char]) -> bool {
    let alnum = pattern.iter().filter(|c| c.is_alphanumeric()).count();
    if alnum < 2 {
        return false;
    }
    let mut distinct = HashSet::new();
    for &c in pattern {
        if !c.is_whitespace() {
            distinct.insert(c);
            if distinct.len() >= 2 {
                return true;
            }
        }
    }
    false
}

fn is_ident_boundary_char(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_' || ch == '/'
}

fn normalize_digits_and_ws(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            if !in_ws && !out.is_empty() {
                out.push(' ');
            }
            in_ws = true;
            i += 1;
            continue;
        }
        in_ws = false;
        if ch.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let prev_is_ident = start > 0 && is_ident_boundary_char(chars[start - 1]);
            let next_is_ident = i < chars.len() && is_ident_boundary_char(chars[i]);
            if !prev_is_ident && !next_is_ident {
                out.push_str("<n>");
            } else {
                for &d in &chars[start..i] {
                    out.push(d);
                }
            }
            continue;
        }
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
        i += 1;
    }
    out.trim_end().to_string()
}

fn collapse_lowercase_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !in_ws && !out.is_empty() {
                out.push(' ');
            }
            in_ws = true;
            continue;
        }
        in_ws = false;
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
    }
    out.trim_end().to_string()
}

fn extract_clauses(text: &str) -> Vec<&str> {
    let mut clauses = Vec::new();
    let mut start = 0usize;
    let mut iter = text.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        let is_split = matches!(ch, '\n' | '!' | '?' | ';' | '。' | '！' | '？' | '；')
            || (ch == '.' && iter.peek().is_none_or(|(_, next)| next.is_whitespace()));
        if is_split {
            let segment = text[start..idx].trim();
            if !segment.is_empty() && !segment.starts_with('|') {
                clauses.push(segment);
            }
            start = idx + ch.len_utf8();
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() && !tail.starts_with('|') {
        clauses.push(tail);
    }
    clauses
}

fn tokenize_clause(raw: &str) -> (Vec<String>, HashSet<String>) {
    let mut tokens = Vec::new();
    let mut code_tokens = HashSet::new();
    let mut in_backtick = false;
    let mut current = String::new();
    let mut current_in_backtick = false;

    let flush = |current: &mut String,
                 current_in_backtick: &mut bool,
                 tokens: &mut Vec<String>,
                 code_tokens: &mut HashSet<String>| {
        if current.is_empty() {
            return;
        }
        let trimmed = current.trim_matches(|c: char| {
            !c.is_alphanumeric() && c != '_' && c != '.' && c != '/' && c != '-'
        });
        let trimmed = trimmed.trim_matches('.');
        if !trimmed.is_empty() {
            let lower = trimmed.to_lowercase();
            let norm = if lower.chars().all(|c| c.is_ascii_digit() || c == '.')
                && lower.chars().any(|c| c.is_ascii_digit())
            {
                "<n>".to_string()
            } else {
                lower
            };
            if *current_in_backtick
                || (norm != "<n>"
                    && (norm.contains('/') || norm.contains('.') || norm.contains('_')))
            {
                code_tokens.insert(norm.clone());
            }
            tokens.push(norm);
        }
        current.clear();
        *current_in_backtick = false;
    };

    for ch in raw.chars() {
        if ch == '`' {
            flush(
                &mut current,
                &mut current_in_backtick,
                &mut tokens,
                &mut code_tokens,
            );
            in_backtick = !in_backtick;
            continue;
        }
        if ch.is_whitespace()
            || matches!(
                ch,
                ',' | ':' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | '“' | '”'
            )
        {
            flush(
                &mut current,
                &mut current_in_backtick,
                &mut tokens,
                &mut code_tokens,
            );
            continue;
        }
        if current.is_empty() && in_backtick {
            current_in_backtick = true;
        }
        current.push(ch);
    }
    flush(
        &mut current,
        &mut current_in_backtick,
        &mut tokens,
        &mut code_tokens,
    );

    if tokens.len() < 3 {
        let non_space: Vec<char> = raw
            .chars()
            .filter(|c| !c.is_whitespace() && c.is_alphanumeric())
            .collect();
        if non_space.len() >= 8 && non_space.iter().any(|c| !c.is_ascii()) {
            tokens.clear();
            for win in non_space.windows(3) {
                let s: String = win.iter().collect();
                tokens.push(s.to_lowercase());
            }
        }
    }
    (tokens, code_tokens)
}

fn extract_clause_infos(slice: &str) -> Vec<ClauseInfo> {
    extract_clauses(slice)
        .into_iter()
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.chars().count() < 8 {
                return None;
            }
            let (tokens, code_tokens) = tokenize_clause(trimmed);
            if tokens.len() < 3 {
                return None;
            }
            let token_set: HashSet<String> = tokens.iter().cloned().collect();
            Some(ClauseInfo {
                raw: trimmed.to_string(),
                tokens,
                token_set,
                code_tokens,
            })
        })
        .collect()
}

fn has_many_new_code_tokens(clauses: &[ClauseInfo]) -> bool {
    let recent_start = clauses.len().saturating_sub(6);
    let mut seen_code_tokens = HashSet::new();
    for clause in &clauses[..recent_start] {
        for token in &clause.code_tokens {
            seen_code_tokens.insert(token.as_str());
        }
    }
    let mut new_code_token_clauses = 0usize;
    for clause in &clauses[recent_start..] {
        let mut introduces_new = false;
        for token in &clause.code_tokens {
            if seen_code_tokens.insert(token.as_str()) {
                introduces_new = true;
            }
        }
        if introduces_new {
            new_code_token_clauses += 1;
        }
    }
    new_code_token_clauses > 2
}

fn jaccard_at_least(a: &HashSet<String>, b: &HashSet<String>, num: usize, den: usize) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let inter = small.iter().filter(|token| large.contains(*token)).count();
    let union = a.len() + b.len() - inter;
    union > 0 && inter * den >= union * num
}

fn overlap_at_least(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let min_len = small.len();
    let max_len = large.len();
    if max_len > min_len * 2 {
        return false;
    }
    let inter = small.iter().filter(|token| large.contains(*token)).count();
    inter >= 4 && inter * 5 >= min_len * 4
}

fn clauses_similar(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    jaccard_at_least(a, b, CLAUSE_JACCARD_NUM, CLAUSE_JACCARD_DEN) || overlap_at_least(a, b)
}

fn truncate_sample(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let keep = max_chars.saturating_sub(3);
    let byte_end = collapsed
        .char_indices()
        .nth(keep)
        .map_or(collapsed.len(), |(idx, _)| idx);
    let safe_end = floor_char_boundary(&collapsed, byte_end);
    format!("{}...", &collapsed[..safe_end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(
        detector: &mut StreamRepetitionDetector,
        text: &str,
        chunk_size: usize,
    ) -> Option<RepetitionHit> {
        let chars: Vec<char> = text.chars().collect();
        for chunk in chars.chunks(chunk_size) {
            let s: String = chunk.iter().collect();
            if let Some(hit) = detector.push(&s) {
                return Some(hit);
            }
        }
        detector.finish()
    }

    #[test]
    fn exact_phrase_stutter_triggers() {
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Text);
        let text = "I will do it ".repeat(20);
        let hit = feed(&mut detector, &text, 13).expect("exact phrase stutter must trigger");
        assert!(matches!(hit.reason, RepetitionReason::ExactSuffix { .. }));
        assert!(hit.summary().contains("text stream repeated"));
    }

    #[test]
    fn non_exact_filler_word_stutter_triggers() {
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Text);
        let text = [
            "I will do it.",
            "Now I will do it!",
            "Okay, I will do it now.",
            "Really, I will do it now.",
            "Yes, I will do it right now.",
            "Sure, I will do it right now.",
            "Okay, I will do it right now!",
            "Alright, I will do it right now.",
        ]
        .join(" ");
        let hit = feed(&mut detector, &text, 24).expect("filler-word stutter must trigger");
        assert!(
            matches!(hit.reason, RepetitionReason::ClauseSimilarity { .. }),
            "unexpected reason: {:?}",
            hit.reason
        );
    }

    #[test]
    fn run_on_fuzzy_stutter_without_punctuation_triggers() {
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Text);
        let text = "I will do it now I will really do it ok I will do it next I will do it now "
            .repeat(14);
        let hit = feed(&mut detector, &text, 32).expect("run-on fuzzy stutter must trigger");
        assert!(
            matches!(
                hit.reason,
                RepetitionReason::ExactSuffix { .. } | RepetitionReason::NgramCollapse { .. }
            ),
            "unexpected reason: {:?}",
            hit.reason
        );
    }

    #[test]
    fn numbered_list_degeneration_triggers() {
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Text);
        let text: String = (1..=12)
            .map(|i| format!("{i}. I will do it now\n"))
            .collect();
        let hit = feed(&mut detector, &text, 20).expect("numbered loop must trigger");
        assert!(
            matches!(
                hit.reason,
                RepetitionReason::NormalizedLineSuffix { .. }
                    | RepetitionReason::ClauseSimilarity { .. }
            ),
            "unexpected reason: {:?}",
            hit.reason
        );
    }

    #[test]
    fn reasoning_stream_spiral_triggers() {
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Reasoning);
        let text = [
            "Wait, let me check this again.",
            "Actually, wait, let me check this again.",
            "Hmm, wait, let me check this again.",
            "Wait, let me check this one more time.",
            "Actually, wait, let me check this one more time.",
            "Wait, let me check this again now.",
            "Okay, wait, let me check this again now.",
        ]
        .join(" ");
        let hit = feed(&mut detector, &text, 25).expect("reasoning spiral must trigger");
        assert_eq!(hit.channel, StreamChannel::Reasoning);
    }

    #[test]
    fn chunk_split_code_fence_guards_code_and_still_catches_extreme_stutter() {
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Text);
        assert!(detector.push("Here is code:\n``").is_none());
        assert!(detector.push("`rust\n").is_none());
        let code = "    assert_eq!(x, 1);\n".repeat(10);
        assert!(feed(&mut detector, &code, 18).is_none());

        let extreme = "I will do it ".repeat(35);
        let hit =
            feed(&mut detector, &extreme, 13).expect("extreme stutter inside fence must trigger");
        assert!(matches!(hit.reason, RepetitionReason::ExactSuffix { .. }));
    }

    #[test]
    fn negative_corpus_code_json_csv_tables_changelogs_and_prose_do_not_trigger() {
        let rust_code = format!(
            "```rust\n{}```\n",
            (0..20)
                .map(|i| format!("    let item_{i} = process_entry(ctx, {i})?;\n"))
                .collect::<String>()
        );
        let mut d = StreamRepetitionDetector::new(StreamChannel::Text);
        assert!(feed(&mut d, &rust_code, 30).is_none());

        let json_csv = format!(
            "```json\n[\n{}]\n```\n```csv\n{}```\n",
            (0..15)
                .map(|i| format!("  {{\"id\": {i}, \"status\": \"ok\"}},\n"))
                .collect::<String>(),
            (0..15)
                .map(|i| format!("{i},row_{i},true\n"))
                .collect::<String>()
        );
        let mut d = StreamRepetitionDetector::new(StreamChannel::Text);
        assert!(feed(&mut d, &json_csv, 28).is_none());

        let table: String = (0..20)
            .map(|i| format!("| field_{i} | value_{i} | ok |\n"))
            .collect();
        let mut d = StreamRepetitionDetector::new(StreamChannel::Text);
        assert!(feed(&mut d, &table, 24).is_none());

        let changelog: String = (1..=12)
            .map(|i| format!("- Updated crates/meerai-agents/src/multi_turn_agent/file_{i:02}.rs to handle the event.\n"))
            .collect();
        let mut d = StreamRepetitionDetector::new(StreamChannel::Text);
        assert!(feed(&mut d, &changelog, 32).is_none());

        let prose = "The runtime splits orchestration from persistence so every client replays the same durable session log. \
            Each turn builds a fresh request projection using the configured verbatim window and clears older tool outputs only at epoch boundaries. \
            When a tool fails repeatedly, the failure tracker normalizes hex identifiers and numeric values before incrementing the sliding window. \
            Read-only exploration tracks normalized paths and query targets independently from repeated identical edits, giving operators actionable warnings before aborting. \
            Streaming providers occasionally degenerate into repetitive output; buffering a rolling tail outside fenced code blocks stops runaway tokens without damaging valid code snippets or tables. \
            Cross-step continuations compare normalized token sets between consecutive tool-less replies so hook-driven loops terminate safely when no forward progress occurs. \
            Operators can tighten read-only drift thresholds per repository while keeping user-level defaults intact across TUI, headless CLI, browser, Hub, and Studio runtimes. \
            External ACP processes keep their own loop policy and are explicitly annotated whenever launched so trust boundaries remain clear and auditable.";
        let mut d = StreamRepetitionDetector::new(StreamChannel::Text);
        assert!(feed(&mut d, prose, 40).is_none());
    }

    #[test]
    fn toolless_step_tracker_catches_three_similar_replies_and_resets() {
        let mut tracker = ToollessStepRepetitionTracker::default();
        assert!(tracker.record("I will now run the build check.").is_none());
        assert!(
            tracker
                .record("Okay, I will now run the build check.")
                .is_none()
        );
        let sample = tracker
            .record("Yes, I will now run the build check.")
            .expect("third similar tool-less reply must trip");
        assert!(sample.contains("run the build check"), "{sample}");

        tracker.reset();
        assert!(tracker.record("I will now run the build check.").is_none());
        assert!(
            tracker
                .record("Summary of the three files that changed in this patch.")
                .is_none()
        );
        assert!(tracker.record("I will now run the build check.").is_none());
    }
}
