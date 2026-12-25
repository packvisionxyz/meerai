use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioGraphNode {
    pub id: String,
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub terminal: bool,
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioGraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioGraph {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_node_id: Option<String>,
    #[serde(default)]
    pub nodes: Vec<StudioGraphNode>,
    #[serde(default)]
    pub edges: Vec<StudioGraphEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphValidationReport {
    pub valid: bool,
    pub has_cycle: bool,
    pub duplicate_nodes: Vec<String>,
    pub dangling_edges: Vec<String>,
    pub unreachable_nodes: Vec<String>,
    pub dead_end_nodes: Vec<String>,
    pub topological_order: Vec<String>,
}

pub fn parse_graph(raw: &str) -> Result<StudioGraph, KernelError> {
    let graph: StudioGraph = parse_jsonc(raw)?;
    if graph.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "graph id must not be empty".to_string(),
        ));
    }
    Ok(graph)
}

pub fn validate_graph(graph: &StudioGraph) -> GraphValidationReport {
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    let mut node_map = BTreeMap::new();
    for node in &graph.nodes {
        if !seen.insert(node.id.clone()) {
            duplicates.insert(node.id.clone());
        } else {
            node_map.insert(node.id.clone(), node);
        }
    }

    let mut dangling_edges = Vec::new();
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
    for id in node_map.keys() {
        adj.entry(id.clone()).or_default();
        indegree.entry(id.clone()).or_insert(0);
    }

    for edge in &graph.edges {
        if !node_map.contains_key(&edge.from) || !node_map.contains_key(&edge.to) {
            dangling_edges.push(edge.id.clone());
            continue;
        }
        adj.entry(edge.from.clone())
            .or_default()
            .push(edge.to.clone());
        *indegree.entry(edge.to.clone()).or_insert(0) += 1;
    }

    let mut unreachable_nodes = Vec::new();
    if let Some(entry) = graph.entry_node_id.as_deref() {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        if node_map.contains_key(entry) {
            visited.insert(entry.to_string());
            queue.push_back(entry.to_string());
        }
        while let Some(curr) = queue.pop_front() {
            if let Some(nexts) = adj.get(&curr) {
                for next in nexts {
                    if visited.insert(next.clone()) {
                        queue.push_back(next.clone());
                    }
                }
            }
        }
        for id in node_map.keys() {
            if !visited.contains(id) {
                unreachable_nodes.push(id.clone());
            }
        }
    }

    let mut dead_end_nodes = Vec::new();
    for (id, node) in &node_map {
        let has_outgoing = adj.get(id).is_some_and(|list| !list.is_empty());
        if !has_outgoing && !node.terminal {
            dead_end_nodes.push(id.clone());
        }
    }

    let mut zero_queue: BTreeSet<String> = indegree
        .iter()
        .filter(|(_, deg)| **deg == 0)
        .map(|(id, _)| id.clone())
        .collect();
    let mut topological_order = Vec::with_capacity(node_map.len());
    while let Some(curr) = zero_queue.pop_first() {
        topological_order.push(curr.clone());
        if let Some(nexts) = adj.get(&curr) {
            for next in nexts {
                if let Some(deg) = indegree.get_mut(next) {
                    *deg -= 1;
                    if *deg == 0 {
                        zero_queue.insert(next.clone());
                    }
                }
            }
        }
    }
    let has_cycle = topological_order.len() != node_map.len();
    if has_cycle {
        topological_order.clear();
    }

    let duplicate_nodes: Vec<String> = duplicates.into_iter().collect();
    let valid =
        duplicate_nodes.is_empty() && dangling_edges.is_empty() && unreachable_nodes.is_empty();

    GraphValidationReport {
        valid,
        has_cycle,
        duplicate_nodes,
        dangling_edges,
        unreachable_nodes,
        dead_end_nodes,
        topological_order,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dag_order_cycles_and_diagnostics() {
        let raw = r#"{
            "id": "rag-flow",
            "kind": "agent_flow",
            "entry_node_id": "start",
            "nodes": [
                { "id": "start", "kind": "input", "label": "Start" },
                { "id": "retrieve", "kind": "tool", "label": "Retrieve" },
                { "id": "answer", "kind": "output", "label": "Answer", "terminal": true }
            ],
            "edges": [
                { "id": "e1", "from": "start", "to": "retrieve" },
                { "id": "e2", "from": "retrieve", "to": "answer" }
            ]
        }"#;
        let graph = parse_graph(raw).unwrap();
        let report = validate_graph(&graph);
        assert!(report.valid);
        assert!(!report.has_cycle);
        assert_eq!(
            report.topological_order,
            vec!["start", "retrieve", "answer"]
        );

        let cyclic = StudioGraph {
            id: "cycle".to_string(),
            kind: "anim_sm".to_string(),
            entry_node_id: Some("a".to_string()),
            nodes: vec![
                StudioGraphNode {
                    id: "a".to_string(),
                    kind: "state".to_string(),
                    label: "A".to_string(),
                    terminal: false,
                    position: [0.0, 0.0],
                    asset_ref: None,
                },
                StudioGraphNode {
                    id: "b".to_string(),
                    kind: "state".to_string(),
                    label: "B".to_string(),
                    terminal: false,
                    position: [1.0, 0.0],
                    asset_ref: None,
                },
                StudioGraphNode {
                    id: "orphan".to_string(),
                    kind: "state".to_string(),
                    label: "Orphan".to_string(),
                    terminal: false,
                    position: [2.0, 0.0],
                    asset_ref: None,
                },
            ],
            edges: vec![
                StudioGraphEdge {
                    id: "e1".to_string(),
                    from: "a".to_string(),
                    to: "b".to_string(),
                    condition: None,
                },
                StudioGraphEdge {
                    id: "e2".to_string(),
                    from: "b".to_string(),
                    to: "a".to_string(),
                    condition: None,
                },
                StudioGraphEdge {
                    id: "bad".to_string(),
                    from: "a".to_string(),
                    to: "missing".to_string(),
                    condition: None,
                },
            ],
        };
        let creport = validate_graph(&cyclic);
        assert!(!creport.valid);
        assert!(creport.has_cycle);
        assert_eq!(creport.dangling_edges, vec!["bad"]);
        assert_eq!(creport.unreachable_nodes, vec!["orphan"]);
    }
}
