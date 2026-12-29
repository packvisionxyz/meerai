use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct ActivityCounter {
    count: usize,
    active: bool,
}

impl ActivityCounter {
    fn record(&mut self, active: bool) {
        self.count += 1;
        self.active |= active;
    }

    fn count(self) -> usize {
        self.count
    }

    fn format(self, gerund: &str, singular: &str, plural: &str) -> Option<String> {
        match self.count {
            0 => None,
            n if self.active => Some(format!("{gerund} {n}")),
            1 => Some(format!("1 {singular}")),
            n => Some(format!("{n} {plural}")),
        }
    }
}

#[derive(Default)]
pub(super) struct TurnDigest {
    pub(super) commands: ActivityCounter,
    pub(super) tools: ActivityCounter,
    pub(super) reads: ActivityCounter,
    pub(super) edits: ActivityCounter,
    pub(super) agents: ActivityCounter,
    pub(super) thoughts: ActivityCounter,
}

impl TurnDigest {
    fn record_tool(&mut self, name: &str, status: &ToolCallStatus) {
        if name == meerai_agents::QUESTION_TOOL {
            return;
        }
        let active = matches!(status, ToolCallStatus::Proposed | ToolCallStatus::Running);
        match name {
            "code-shell" | "sac-run_script" => self.commands.record(active),
            "code-read_file" | "code-inspect_video" => self.reads.record(active),
            "code-write_file" | "code-edit_file" => self.edits.record(active),
            "subagent-run" | "acp-run" => self.agents.record(active),
            _ => self.tools.record(active),
        }
    }

    fn is_empty(&self) -> bool {
        self.commands.count()
            + self.tools.count()
            + self.reads.count()
            + self.edits.count()
            + self.agents.count()
            + self.thoughts.count()
            == 0
    }

    fn summary(&self) -> String {
        [
            self.commands.format("Running", "command", "commands"),
            self.tools.format("Calling", "tool", "tools"),
            self.reads.format("Reading", "read", "reads"),
            self.edits.format("Editing", "edit", "edits"),
            self.agents.format("Delegating", "agent", "agents"),
            self.thoughts.format("Thinking", "thought", "thoughts"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

#[derive(Clone, Copy)]
pub(super) enum DigestItem {
    Reasoning(usize),
    ToolCall(usize),
    Subagent(usize),
}

pub(super) struct ActivityGroup {
    pub(super) start_idx: usize,
    pub(super) digest: TurnDigest,
    pub(super) items: Vec<DigestItem>,
}

pub(super) enum TranscriptSegment {
    Digest(ActivityGroup),
    Entry(usize),
}

pub(super) fn segment_transcript(transcript: &[TranscriptEntry]) -> Vec<TranscriptSegment> {
    let mut segments = Vec::new();
    let mut current: Option<ActivityGroup> = None;

    let flush = |segments: &mut Vec<TranscriptSegment>, current: &mut Option<ActivityGroup>| {
        if let Some(group) = current.take()
            && !group.digest.is_empty()
        {
            segments.push(TranscriptSegment::Digest(group));
        }
    };

    for (idx, entry) in transcript.iter().enumerate() {
        match entry {
            TranscriptEntry::ToolCall(tc) if tc.name == meerai_agents::QUESTION_TOOL => continue,
            TranscriptEntry::Assistant {
                text, reasoning, ..
            } if text.is_empty() && reasoning.is_empty() => continue,
            TranscriptEntry::Assistant {
                text,
                reasoning: _,
                streaming,
                ..
            } if text.is_empty() => {
                let group = current.get_or_insert_with(|| ActivityGroup {
                    start_idx: idx,
                    digest: TurnDigest::default(),
                    items: Vec::new(),
                });
                group.digest.thoughts.record(*streaming);
                group.items.push(DigestItem::Reasoning(idx));
            }
            TranscriptEntry::ToolCall(tc) => {
                let group = current.get_or_insert_with(|| ActivityGroup {
                    start_idx: idx,
                    digest: TurnDigest::default(),
                    items: Vec::new(),
                });
                group.digest.record_tool(&tc.name, &tc.status);
                group.items.push(DigestItem::ToolCall(idx));
            }
            TranscriptEntry::Subagent(sub) => {
                let group = current.get_or_insert_with(|| ActivityGroup {
                    start_idx: idx,
                    digest: TurnDigest::default(),
                    items: Vec::new(),
                });
                group.digest.agents.record(matches!(
                    sub.status,
                    ToolCallStatus::Proposed | ToolCallStatus::Running
                ));
                group.items.push(DigestItem::Subagent(idx));
            }
            TranscriptEntry::Assistant { reasoning, .. } => {
                if !reasoning.is_empty() {
                    let group = current.get_or_insert_with(|| ActivityGroup {
                        start_idx: idx,
                        digest: TurnDigest::default(),
                        items: Vec::new(),
                    });
                    group.digest.thoughts.record(false);
                    group.items.push(DigestItem::Reasoning(idx));
                }
                flush(&mut segments, &mut current);
                segments.push(TranscriptSegment::Entry(idx));
            }
            TranscriptEntry::User { .. }
            | TranscriptEntry::Question { .. }
            | TranscriptEntry::System { .. }
            | TranscriptEntry::Error { .. } => {
                flush(&mut segments, &mut current);
                segments.push(TranscriptSegment::Entry(idx));
            }
        }
    }

    flush(&mut segments, &mut current);
    segments
}

pub(crate) fn is_activity_group_start(transcript: &[TranscriptEntry], idx: usize) -> bool {
    segment_transcript(transcript)
        .iter()
        .any(|seg| matches!(seg, TranscriptSegment::Digest(group) if group.start_idx == idx))
}

pub(super) fn digest_line(digest: &TurnDigest, expanded: bool) -> Option<Line<'static>> {
    if digest.is_empty() {
        return None;
    }
    Some(Line::from(vec![
        Span::styled(
            if expanded { "- " } else { "+ " },
            Style::default().fg(theme::p().faint),
        ),
        Span::styled(digest.summary(), Style::default().fg(theme::p().faint)),
    ]))
}

pub(super) fn activity_verbs(name: &str) -> (&'static str, &'static str) {
    match name {
        "code-read_file" => ("Reading", "Read"),
        "code-inspect_video" => ("Inspecting", "Inspected"),
        "code-write_file" | "code-edit_file" => ("Editing", "Edited"),
        "code-shell" => ("Running", "Ran"),
        "sac-run_script" => ("Running script", "Ran script"),
        "code-grep" => ("Searching", "Searched"),
        "code-glob" => ("Matching", "Matched"),
        "code-list_dir" => ("Listing", "Listed"),
        "retrieval-repo_map" => ("Mapping", "Mapped"),
        "question-ask" => ("Asking", "Asked"),
        name if name.starts_with("lsp-") => ("Inspecting", "Inspected"),
        _ => ("Using", "Used"),
    }
}
