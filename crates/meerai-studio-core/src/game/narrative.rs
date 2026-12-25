use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueChoice {
    pub id: String,
    pub label_key: String,
    pub next_node_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueNode {
    pub id: String,
    pub speaker: String,
    pub text_key: String,
    #[serde(default)]
    pub terminal: bool,
    #[serde(default)]
    pub choices: Vec<DialogueChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrativeGraph {
    pub id: String,
    pub entry_node_id: String,
    #[serde(default)]
    pub nodes: Vec<DialogueNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrativeAuditReport {
    pub valid: bool,
    pub dead_end_nodes: Vec<String>,
    pub broken_links: Vec<String>,
    pub missing_locale_keys: Vec<String>,
}

pub fn parse_narrative_graph(raw: &str) -> Result<NarrativeGraph, KernelError> {
    let graph: NarrativeGraph = parse_jsonc(raw)?;
    if graph.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "narrative id must not be empty".to_string(),
        ));
    }
    Ok(graph)
}

pub fn simulate_dialogue_choice(
    graph: &NarrativeGraph,
    node_id: &str,
    choice_id: &str,
) -> Option<String> {
    graph
        .nodes
        .iter()
        .find(|n| n.id == node_id)?
        .choices
        .iter()
        .find(|c| c.id == choice_id)
        .map(|c| c.next_node_id.clone())
}

pub fn audit_narrative_locales(
    graph: &NarrativeGraph,
    locales: &BTreeMap<String, BTreeMap<String, String>>,
) -> NarrativeAuditReport {
    let node_ids: BTreeSet<&str> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut dead_end_nodes = Vec::new();
    let mut broken_links = Vec::new();
    let mut missing_locale_keys = Vec::new();

    for node in &graph.nodes {
        if node.choices.is_empty() && !node.terminal {
            dead_end_nodes.push(node.id.clone());
        }
        for (locale_name, table) in locales {
            if !table.contains_key(&node.text_key) {
                missing_locale_keys.push(format!("{locale_name}:{}", node.text_key));
            }
        }
        for choice in &node.choices {
            if !node_ids.contains(choice.next_node_id.as_str()) {
                broken_links.push(format!(
                    "{}:{} -> {}",
                    node.id, choice.id, choice.next_node_id
                ));
            }
            for (locale_name, table) in locales {
                if !table.contains_key(&choice.label_key) {
                    missing_locale_keys.push(format!("{locale_name}:{}", choice.label_key));
                }
            }
        }
    }

    NarrativeAuditReport {
        valid: dead_end_nodes.is_empty()
            && broken_links.is_empty()
            && missing_locale_keys.is_empty(),
        dead_end_nodes,
        broken_links,
        missing_locale_keys,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audits_narrative_dead_ends_and_missing_locales() {
        let g = parse_narrative_graph(
            r#"{
                "id": "intro",
                "entry_node_id": "start",
                "nodes": [
                    { "id": "start", "speaker": "Guide", "text_key": "hi", "choices": [{ "id": "go", "label_key": "btn_go", "next_node_id": "end" }] },
                    { "id": "end", "speaker": "Guide", "text_key": "bye", "terminal": false, "choices": [] }
                ]
            }"#,
        )
        .unwrap();
        let mut en = BTreeMap::new();
        en.insert("hi".to_string(), "Hello".to_string());
        let mut locales = BTreeMap::new();
        locales.insert("en".to_string(), en);
        let report = audit_narrative_locales(&g, &locales);
        assert!(!report.valid);
        assert_eq!(report.dead_end_nodes, vec!["end"]);
        assert!(
            report
                .missing_locale_keys
                .contains(&"en:btn_go".to_string())
        );
        assert_eq!(
            simulate_dialogue_choice(&g, "start", "go").as_deref(),
            Some("end")
        );
    }
}
