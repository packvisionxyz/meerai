use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct A2aSkill {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct A2aAgentCard {
    pub name: String,
    pub url: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub skills: Vec<A2aSkill>,
    #[serde(default)]
    pub streaming: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct A2aValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn parse_a2a_card(raw: &str) -> Result<A2aAgentCard, KernelError> {
    parse_jsonc(raw)
}

pub fn validate_a2a_card(card: &A2aAgentCard) -> A2aValidationReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if card.name.trim().is_empty() {
        errors.push("name is required".to_string());
    }
    if !(card.url.starts_with("https://") || card.url.starts_with("http://")) {
        errors.push("url must start with http:// or https://".to_string());
    }
    if card.version.trim().is_empty() {
        errors.push("version is required".to_string());
    }
    if card.skills.is_empty() {
        warnings.push("skills list is empty".to_string());
    }
    for skill in &card.skills {
        if skill.id.trim().is_empty() || skill.name.trim().is_empty() {
            errors.push("each skill requires non-empty id and name".to_string());
        }
    }
    A2aValidationReport {
        valid: errors.is_empty(),
        errors,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_a2a_agent_card() {
        let valid_raw = r#"{
            "name": "Research Agent",
            "url": "https://example.com/a2a",
            "version": "1.0.0",
            "skills": [{ "id": "search", "name": "Web Search" }]
        }"#;
        let card = parse_a2a_card(valid_raw).unwrap();
        let report = validate_a2a_card(&card);
        assert!(report.valid);
        assert!(report.errors.is_empty());

        let invalid = A2aAgentCard {
            name: String::new(),
            url: "ftp://bad".to_string(),
            version: String::new(),
            description: String::new(),
            skills: Vec::new(),
            streaming: false,
        };
        let bad = validate_a2a_card(&invalid);
        assert!(!bad.valid);
        assert!(bad.errors.len() >= 3);
    }
}
