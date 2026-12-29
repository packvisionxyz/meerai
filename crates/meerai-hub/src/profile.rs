use meerai_store::HubToolProfile;

pub const ORCHESTRATOR_DELEGATE_ONLY_TOOLS: &[&str] = &[
    "hub-*",
    "code-read_file",
    "code-inspect_video",
    "code-list_dir",
    "code-grep",
    "code-glob",
    "retrieval-*",
    "lsp-*",
    "memory-*",
    "history-*",
    "question-*",
    "skill-*",
];

pub fn is_non_writing_tool_pattern(pattern: &str) -> bool {
    let trimmed = pattern.trim();
    matches!(
        trimmed,
        "code-read_file"
            | "code-inspect_video"
            | "code-list_dir"
            | "code-grep"
            | "code-glob"
            | "hub-*"
            | "retrieval-*"
            | "lsp-*"
            | "memory-*"
            | "history-*"
            | "question-*"
            | "skill-*"
            | "web-*"
            | "web-fetch"
            | "web-search"
            | "skill-load"
            | "question-ask"
            | "retrieval-repo_map"
    ) || trimmed.starts_with("hub-")
        || trimmed.starts_with("retrieval-")
        || trimmed.starts_with("lsp-")
        || trimmed.starts_with("memory-")
        || trimmed.starts_with("history-")
        || trimmed.starts_with("question-")
        || trimmed.starts_with("skill-")
        || trimmed.starts_with("web-")
}

pub fn allowed_tools_can_write_workspace(allowed_tools: Option<&[String]>) -> bool {
    let Some(list) = allowed_tools else {
        return true;
    };
    let mut non_empty = false;
    for raw in list {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        non_empty = true;
        if !is_non_writing_tool_pattern(trimmed) {
            return true;
        }
    }
    !non_empty
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolProfileSpec {
    pub allow_workspace_read: bool,
    pub allow_workspace_write: bool,
    pub allow_shell: bool,
    pub allow_web: bool,
    pub allow_mcp: bool,
}

impl ToolProfileSpec {
    pub fn for_profile(profile: HubToolProfile) -> Self {
        match profile {
            HubToolProfile::Full => Self {
                allow_workspace_read: true,
                allow_workspace_write: true,
                allow_shell: true,
                allow_web: true,
                allow_mcp: true,
            },
            HubToolProfile::Content => Self {
                allow_workspace_read: true,
                allow_workspace_write: true,
                allow_shell: false,
                allow_web: true,
                allow_mcp: true,
            },
            HubToolProfile::Support => Self {
                allow_workspace_read: true,
                allow_workspace_write: false,
                allow_shell: false,
                allow_web: false,
                allow_mcp: true,
            },
            HubToolProfile::Readonly => Self {
                allow_workspace_read: true,
                allow_workspace_write: false,
                allow_shell: false,
                allow_web: false,
                allow_mcp: false,
            },
        }
    }
}

pub fn allowed_code_tools(profile: HubToolProfile) -> Option<&'static [&'static str]> {
    match profile {
        HubToolProfile::Full => None,
        HubToolProfile::Content => Some(&[
            "read_file",
            "inspect_video",
            "list_dir",
            "grep",
            "glob",
            "write_file",
            "edit_file",
        ]),
        HubToolProfile::Support | HubToolProfile::Readonly => {
            Some(&["read_file", "inspect_video", "list_dir", "grep", "glob"])
        }
    }
}
