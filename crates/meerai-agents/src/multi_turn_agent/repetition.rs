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
                let alpha = line.chars().filter(|c| c.is_alphabetic()).count();
                let digits = line.chars().filter(|c| c.is_ascii_digit()).count();
                if alpha < 4 || digits > alpha {
                    return None;
                }
                let norm = normalize_digits_and_ws(line);
                (norm.chars().count() >= 8).then_some((line, norm))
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
            if !clauses[i].is_prose {
                continue;
            }
            let start = i.saturating_sub(CLAUSE_LOOKBACK);
            matched[i] = (start..i).any(|j| {
                clauses[j].is_prose
                    && clauses_similar(&clauses[i].word_token_set, &clauses[j].word_token_set)
            });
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
            total_tokens += clause.word_tokens.len();
            for token in &clause.word_tokens {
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
        let alpha = window.iter().filter(|c| c.is_alphabetic()).count();
        let digits = window.iter().filter(|c| c.is_ascii_digit()).count();
        if alpha < 60 || digits > alpha {
            return None;
        }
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

struct TokenizedClause {
    tokens: Vec<String>,
    word_tokens: Vec<String>,
    code_tokens: HashSet<String>,
}

struct ClauseInfo {
    raw: String,
    word_tokens: Vec<String>,
    word_token_set: HashSet<String>,
    code_tokens: HashSet<String>,
    is_prose: bool,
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
        let tokenized = tokenize_clause(trimmed);
        let substantive = tokenized.tokens.len() >= 3 || trimmed.chars().count() >= 8;
        if !substantive {
            self.reset();
            return None;
        }
        let token_set: HashSet<String> = tokenized.tokens.into_iter().collect();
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

fn tokenize_clause(raw: &str) -> TokenizedClause {
    let mut tokens = Vec::new();
    let mut word_tokens = Vec::new();
    let mut code_tokens = HashSet::new();
    let mut in_backtick = false;
    let mut current = String::new();
    let mut current_in_backtick = false;

    let flush = |current: &mut String,
                 current_in_backtick: &mut bool,
                 tokens: &mut Vec<String>,
                 word_tokens: &mut Vec<String>,
                 code_tokens: &mut HashSet<String>| {
        if current.is_empty() {
            return;
        }
        let trimmed = current.trim_matches(|c: char| {
            !c.is_alphanumeric() && c != '_' && c != '.' && c != '/' && c != '-'
        });
        let trimmed = trimmed.trim_matches('.');
        if !trimmed.is_empty() && trimmed.chars().any(|c| c.is_alphanumeric()) {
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
            if norm != "<n>" {
                word_tokens.push(norm.clone());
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
                &mut word_tokens,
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
                &mut word_tokens,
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
        &mut word_tokens,
        &mut code_tokens,
    );

    if tokens.len() < 3 {
        let non_space: Vec<char> = raw
            .chars()
            .filter(|c| !c.is_whitespace() && c.is_alphanumeric())
            .collect();
        if non_space.len() >= 8 && non_space.iter().any(|c| !c.is_ascii()) {
            tokens.clear();
            word_tokens.clear();
            for win in non_space.windows(3) {
                let s: String = win.iter().collect::<String>().to_lowercase();
                if !s.chars().all(|c| c.is_ascii_digit()) {
                    word_tokens.push(s.clone());
                }
                tokens.push(s);
            }
        }
    }
    TokenizedClause {
        tokens,
        word_tokens,
        code_tokens,
    }
}

fn extract_clause_infos(slice: &str) -> Vec<ClauseInfo> {
    extract_clauses(slice)
        .into_iter()
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.chars().count() < 8 {
                return None;
            }
            let tokenized = tokenize_clause(trimmed);
            if tokenized.tokens.len() < 3 {
                return None;
            }
            let is_prose = tokenized.word_tokens.len() >= 3
                && tokenized.word_tokens.len() * 2 >= tokenized.tokens.len();
            let word_token_set: HashSet<String> = tokenized.word_tokens.iter().cloned().collect();
            Some(ClauseInfo {
                raw: trimmed.to_string(),
                word_tokens: tokenized.word_tokens,
                word_token_set,
                code_tokens: tokenized.code_tokens,
                is_prose,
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

    fn feed_chunks(detector: &mut StreamRepetitionDetector, text: &str) -> Option<RepetitionHit> {
        let mut idx = 0;
        while idx < text.len() {
            let mut end = (idx + 40).min(text.len());
            while end < text.len() && !text.is_char_boundary(end) {
                end += 1;
            }
            if let Some(hit) = detector.push(&text[idx..end]) {
                return Some(hit);
            }
            idx = end;
        }
        detector.finish()
    }

    #[test]
    fn coordinate_enumeration_does_not_false_positive_while_real_loops_still_trigger() {
        let coords = "\
33 !: (2.5,0.5)-(2.5,4.2), (2.5,5.9)-(2.5,6.1)\n\
34 \": (1.5,0.5)-(1.5,2.2), (3.5,0.5)-(3.5,2.2)\n\
35 #: (1.6,0.5)-(1.2,6.5), (3.8,0.5)-(3.4,6.5), (0.6,2.3)-(4.4,2.3), (0.6,4.7)-(4.4,4.7)\n\
36 $: (3.8,1.5)-(1.2,1.5), (1.2,1.5)-(1.2,3.5), (1.2,3.5)-(3.8,3.5), (3.8,3.5)-(3.8,5.5)\n\
37 %: (1.0,6.0)-(4.0,1.0), (1.2,1.2)-(1.2,1.4), (3.8,5.6)-(3.8,5.8)\n\
40 (: (3.2,0.5)-(2.0,2.0), (2.0,2.0)-(2.0,5.0), (2.0,5.0)-(3.2,6.5)\n\
41 ): (1.8,0.5)-(3.0,2.0), (3.0,2.0)-(3.0,5.0), (3.0,5.0)-(1.8,6.5)\n\
43 +: (2.5,1.5)-(2.5,5.5), (0.5,3.5)-(4.5,3.5)\n\
44 ,: (2.6,5.4)-(2.2,6.6)\n\
45 -: (1.2,3.5)-(3.8,3.5)\n\
46 .: (2.5,5.8)-(2.5,6.1)\n\
47 /: (4.0,0.5)-(1.0,6.5)\n\
48 0: (1.5,0.5)-(3.5,0.5), (3.5,0.5)-(4.2,1.8), (4.2,1.8)-(4.2,5.2), (4.2,5.2)-(3.5,6.5)\n\
49 1: (1.5,1.6)-(2.6,0.5), (2.6,0.5)-(2.6,6.5), (1.4,6.5)-(3.8,6.5)\n\
50 2: (1.0,1.8)-(1.8,0.5), (1.8,0.5)-(3.4,0.5), (3.4,0.5)-(4.2,1.8), (4.2,1.8)-(1.0,6.5)\n\
51 3: (1.0,1.5)-(2.0,0.5), (2.0,0.5)-(3.5,0.5), (3.5,0.5)-(4.0,2.0), (2.2,3.4)-(3.5,3.4)\n\
52 4: (3.4,6.5)-(3.4,0.5), (3.4,0.5)-(0.8,4.6), (0.8,4.6)-(4.4,4.6)\n\
53 5: (4.0,0.5)-(1.2,0.5), (1.2,0.5)-(1.2,3.2), (1.2,3.2)-(3.6,3.2), (3.6,3.2)-(4.2,4.8)\n\
54 6: (3.6,0.8)-(2.2,0.5), (2.2,0.5)-(1.0,2.2), (1.0,2.2)-(1.0,5.2), (1.0,5.2)-(2.2,6.5)\n\
55 7: (0.8,0.5)-(4.2,0.5), (4.2,0.5)-(1.8,6.5)\n\
56 8: (1.8,0.5)-(3.2,0.5), (3.2,0.5)-(4.0,1.8), (1.8,3.4)-(3.2,3.4), (4.0,5.2)-(3.2,6.5)\n\
(63): (0.8,1.5)-(1.8,0.5), (1.8,0.5)-(3.2,0.5), (3.2,0.5)-(4.2,1.8), (4.2,1.8)-(2.5,3.5)\n\
(64): (1.2,1.2)-(3.8,1.2), (3.8,1.2)-(4.2,4.8), (4.2,4.8)-(1.2,5.8), (1.2,5.8)-(0.8,2.2)\n\
(65): (2.5,0.5)-(0.8,6.5), (2.5,0.5)-(4.2,6.5), (1.5,4.2)-(3.5,4.2)\n\
(66): (1.0,0.5)-(1.0,6.5), (1.0,0.5)-(3.4,0.5), (1.0,3.4)-(3.6,3.4), (1.0,6.5)-(3.4,6.5)\n";
        let mut detector = StreamRepetitionDetector::new(StreamChannel::Reasoning);
        assert!(feed_chunks(&mut detector, coords).is_none());

        let prose_loop: String = (1..=10)
            .map(|i| format!("Wait, let me verify step {i} again to be sure the layout matches.\n"))
            .collect();
        let mut prose_detector = StreamRepetitionDetector::new(StreamChannel::Reasoning);
        let prose_hit = feed_chunks(&mut prose_detector, &prose_loop).expect("expected prose hit");
        assert!(matches!(
            prose_hit.reason,
            RepetitionReason::ClauseSimilarity { .. }
        ));

        let exact_loop = "(0.8,1.5)-(1.8,0.5), ".repeat(25);
        let mut exact_detector = StreamRepetitionDetector::new(StreamChannel::Reasoning);
        let exact_hit = feed_chunks(&mut exact_detector, &exact_loop).expect("expected exact hit");
        assert!(matches!(
            exact_hit.reason,
            RepetitionReason::ExactSuffix { .. }
        ));
    }
}
