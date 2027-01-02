//! meerai's ACP client bridge. It spawns an external agent and adapts it to
//! `AgentCommand`/`AgentEvent`. meerai's permission rules, path guards,
//! redaction, and sandbox do not apply to the external process.

mod client;
mod events;
mod worker;

pub use client::{AcpHandshake, AcpSession, AcpStart, connect, connect_with};
pub use events::{
    AcpEvent, AcpPermissionKind, AcpPermissionOption, AcpPermissionRequest, AcpPlanPriority,
    AcpPlanStatus, AcpPlanStep, AcpStopReason, AcpToolCall, AcpToolCallUpdate, AcpToolKind,
    AcpToolStatus,
};
pub use worker::{AcpWorkerConfig, spawn_acp_worker};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpPreset {
    pub id: &'static str,
    pub command: &'static str,
    pub fallback_commands: &'static [&'static str],
    pub args: &'static [&'static str],
    pub npx_package: Option<&'static str>,
}

pub const AGY: AcpPreset = AcpPreset {
    id: "agy",
    command: "agy",
    fallback_commands: &[],
    args: &["acp"],
    npx_package: None,
};

pub const CLAUDE: AcpPreset = AcpPreset {
    id: "claude",
    command: "claude-agent-acp",
    fallback_commands: &["claude-code-acp"],
    args: &[],
    npx_package: Some("@agentclientprotocol/claude-agent-acp"),
};

pub const CODEX: AcpPreset = AcpPreset {
    id: "codex",
    command: "codex-acp",
    fallback_commands: &[],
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
