use meerai_store::HubToolProfile;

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
            "list_dir",
            "grep",
            "glob",
            "write_file",
            "edit_file",
        ]),
        HubToolProfile::Support | HubToolProfile::Readonly => {
            Some(&["read_file", "list_dir", "grep", "glob"])
        }
    }
}
