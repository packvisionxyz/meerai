use std::collections::HashSet;

use super::digest::TranscriptScope;
use super::types::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpandSet {
    Digest,
    Tool,
    Reasoning,
    Subagent,
}

fn bag<'a>(
    set: ExpandSet,
    digests: &'a HashSet<String>,
    tools: &'a HashSet<String>,
    reasoning: &'a HashSet<String>,
    subagents: &'a HashSet<String>,
) -> &'a HashSet<String> {
    match set {
        ExpandSet::Digest => digests,
        ExpandSet::Tool => tools,
        ExpandSet::Reasoning => reasoning,
        ExpandSet::Subagent => subagents,
    }
}

fn bag_mut<'a>(
    set: ExpandSet,
    digests: &'a mut HashSet<String>,
    tools: &'a mut HashSet<String>,
    reasoning: &'a mut HashSet<String>,
    subagents: &'a mut HashSet<String>,
) -> &'a mut HashSet<String> {
    match set {
        ExpandSet::Digest => digests,
        ExpandSet::Tool => tools,
        ExpandSet::Reasoning => reasoning,
        ExpandSet::Subagent => subagents,
    }
}

fn flip(target: &mut HashSet<String>, key: &str) {
    if !target.remove(key) {
        target.insert(key.to_owned());
    }
}

impl TranscriptScope {
    pub fn expanded(self, state: &AppState, set: ExpandSet, key: &str) -> bool {
        match self {
            TranscriptScope::Hub => {
                let s = &state.hub.session;
                bag(
                    set,
                    &s.expanded_digests,
                    &s.expanded_tools,
                    &s.expanded_reasoning,
                    &s.expanded_subagents,
                )
                .contains(key)
            }
            TranscriptScope::Agent => state.active_tab().is_some_and(|tab| {
                bag(
                    set,
                    &tab.expanded_digests,
                    &tab.expanded_tools,
                    &tab.expanded_reasoning,
                    &tab.expanded_subagents,
                )
                .contains(key)
            }),
        }
    }

    pub fn set(self, state: &mut AppState, set: ExpandSet, key: &str) {
        match self {
            TranscriptScope::Hub => {
                let s = &mut state.hub.session;
                s.version = s.version.wrapping_add(1);
                let target = bag_mut(
                    set,
                    &mut s.expanded_digests,
                    &mut s.expanded_tools,
                    &mut s.expanded_reasoning,
                    &mut s.expanded_subagents,
                );
                flip(target, key);
            }
            TranscriptScope::Agent => {
                let Some(tab) = state.active_tab_mut() else {
                    return;
                };
                tab.entries_version = tab.entries_version.wrapping_add(1);
                let target = bag_mut(
                    set,
                    &mut tab.expanded_digests,
                    &mut tab.expanded_tools,
                    &mut tab.expanded_reasoning,
                    &mut tab.expanded_subagents,
                );
                flip(target, key);
            }
        }
    }
}
