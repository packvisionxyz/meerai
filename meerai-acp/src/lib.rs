//! meerai's ACP client bridge. It spawns an external agent and adapts it to
//! `AgentCommand`/`AgentEvent`. meerai's permission rules, path guards,
//! redaction, and sandbox do not apply to the external process.

mod client;
mod events;
mod worker;

pub use client::{AcpHandshake, AcpSession, AcpStart, connect, connect_with};
pub use events::{
    AcpEvent, AcpPermissionKind, AcpPermissionOption, AcpPermissionRequest, AcpPlanStep,
    AcpToolCall, AcpToolCallUpdate,
};
pub use worker::{AcpWorkerConfig, spawn_acp_worker};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpPreset {
    pub id: &'static str,
    pub command: &'static str,
    pub args: &'static [&'static str],
    pub npx_package: Option<&'static str>,
}

pub const AGY: AcpPreset = AcpPreset {
    id: "agy",
    command: "agy",
    args: &["acp"],
    npx_package: None,
};

pub const CLAUDE: AcpPreset = AcpPreset {
    id: "claude",
    command: "claude-agent-acp",
    args: &[],
    npx_package: Some("@agentclientprotocol/claude-agent-acp"),
};

pub const CODEX: AcpPreset = AcpPreset {
    id: "codex",
    command: "codex-acp",
    args: &[],
    npx_package: Some("@agentclientprotocol/codex-acp"),
};

pub const PRESETS: &[AcpPreset] = &[AGY, CLAUDE, CODEX];

pub fn presets() -> &'static [AcpPreset] {
    PRESETS
}

pub fn find_preset(id: &str) -> Option<AcpPreset> {
    let target = id.trim();
    PRESETS
        .iter()
        .copied()
        .find(|preset| preset.id.eq_ignore_ascii_case(target))
}

pub fn preset_for_harness(harness: &str) -> Option<AcpPreset> {
    let rest = harness.trim().strip_prefix("acp:")?;
    find_preset(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn presets_have_unique_ids_and_non_empty_commands() {
        let mut ids = HashSet::new();
        for preset in presets() {
            assert!(!preset.id.is_empty());
            assert!(!preset.command.is_empty());
            assert!(ids.insert(preset.id), "duplicate preset id: {}", preset.id);
        }
    }

    #[test]
    fn catalog_includes_agy_claude_and_codex() {
        assert_eq!(presets(), &[AGY, CLAUDE, CODEX]);
        assert_eq!(find_preset("agy"), Some(AGY));
        assert_eq!(find_preset("Claude"), Some(CLAUDE));
        assert_eq!(find_preset("codex"), Some(CODEX));
        assert_eq!(preset_for_harness("acp:claude"), Some(CLAUDE));
        assert_eq!(preset_for_harness("acp:codex"), Some(CODEX));
        assert_eq!(preset_for_harness("native"), None);
    }

    #[test]
    fn agy_runs_the_acp_subcommand() {
        assert_eq!(AGY.id, "agy");
        assert_eq!(AGY.command, "agy");
        assert_eq!(AGY.args, &["acp"]);
    }
}
