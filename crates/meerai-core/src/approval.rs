use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionAction {
    Read,
    Edit,
    Shell,
    Subagent,
    #[serde(rename = "webfetch")]
    WebFetch,
    ExternalDirectory,
    Mcp,
}

impl PermissionAction {
    pub const ALL: [Self; 7] = [
        Self::Read,
        Self::Edit,
        Self::Shell,
        Self::Subagent,
        Self::WebFetch,
        Self::ExternalDirectory,
        Self::Mcp,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Shell => "shell",
            Self::Subagent => "subagent",
            Self::WebFetch => "webfetch",
            Self::ExternalDirectory => "external_directory",
            Self::Mcp => "mcp",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "read" => Some(Self::Read),
            "edit" => Some(Self::Edit),
            "shell" => Some(Self::Shell),
            "subagent" => Some(Self::Subagent),
            "webfetch" => Some(Self::WebFetch),
            "external_directory" => Some(Self::ExternalDirectory),
            "mcp" => Some(Self::Mcp),
            _ => None,
        }
    }
}

impl fmt::Display for PermissionAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PermissionAction {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| format!("unknown permission action: {s}"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalMode {
    Plan,
    #[default]
    Ask,
    Auto,
}

impl ApprovalMode {
    pub fn as_str(self) -> &'static str {
        self.label()
    }

    pub fn parse(raw: &str) -> Option<Self> {
        parse_approval_mode(raw)
    }

    pub fn label(self) -> &'static str {
        approval_mode_label(self)
    }

    pub fn badge(self) -> &'static str {
        approval_mode_badge(self)
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Plan => 0,
            Self::Ask => 1,
            Self::Auto => 2,
        }
    }

    pub fn clamp_to(self, ceiling: Self) -> Self {
        if self.rank() <= ceiling.rank() {
            self
        } else {
            ceiling
        }
    }
}

impl fmt::Display for ApprovalMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for ApprovalMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| format!("invalid approval mode: {s}"))
    }
}

pub fn parse_approval_mode(raw: &str) -> Option<ApprovalMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "plan" => Some(ApprovalMode::Plan),
        "ask" => Some(ApprovalMode::Ask),
        "auto" => Some(ApprovalMode::Auto),
        _ => None,
    }
}

pub fn approval_mode_label(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Plan => "plan",
        ApprovalMode::Ask => "ask",
        ApprovalMode::Auto => "auto",
    }
}

pub fn approval_mode_badge(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Plan => "PLAN",
        ApprovalMode::Ask => "ASK",
        ApprovalMode::Auto => "AUTO",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolPermissionSpec {
    pub action: PermissionAction,
    pub resource_arg: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApprovalPreview {
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantScope {
    Turn,
    Session,
}
