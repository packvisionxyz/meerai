use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clients {
    Tui,
    App,
    Both,
}

impl Clients {
    pub fn has_tui(self) -> bool {
        matches!(self, Clients::Tui | Clients::Both)
    }

    pub fn has_app(self) -> bool {
        matches!(self, Clients::App | Clients::Both)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandGroup {
    Session,
    Model,
    Context,
    Memory,
    Tools,
    View,
    App,
}

impl CommandGroup {
    pub const ALL: [Self; 7] = [
        Self::Session,
        Self::Model,
        Self::Context,
        Self::Memory,
        Self::Tools,
        Self::View,
        Self::App,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Session => "Session",
            Self::Model => "Model",
            Self::Context => "Context",
            Self::Memory => "Memory",
            Self::Tools => "Tools",
            Self::View => "View",
            Self::App => "App",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    Canonical { desc: &'static str },
    Alias { target: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub group: CommandGroup,
    pub name: &'static str,
    pub args: &'static str,
    pub kind: CommandKind,
    pub takes_arg: bool,
    pub clients: Clients,
}

impl CommandSpec {
    pub fn description(&self) -> String {
        match self.kind {
            CommandKind::Alias { target } => format!("Alias for {target}"),
            CommandKind::Canonical { desc } => desc.to_owned(),
        }
    }

    pub fn desc(&self) -> &'static str {
        match self.kind {
            CommandKind::Canonical { desc } => desc,
            CommandKind::Alias { .. } => "",
        }
    }

    pub fn alias_of(&self) -> Option<&'static str> {
        match self.kind {
            CommandKind::Alias { target } => Some(target),
            CommandKind::Canonical { .. } => None,
        }
    }

    pub fn label(self) -> String {
        if self.args.is_empty() {
            self.name.to_owned()
        } else {
            format!("{} {}", self.name, self.args)
        }
    }

    pub fn insert(self) -> String {
        if !self.takes_arg {
            self.name.to_owned()
        } else {
            format!("{} ", self.name)
        }
    }

    pub fn requires_arg(self) -> bool {
        self.args.starts_with('<')
    }
}

impl fmt::Display for CommandSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.label())
    }
}

const fn both(
    group: CommandGroup,
    name: &'static str,
    args: &'static str,
    desc: &'static str,
    takes_arg: bool,
) -> CommandSpec {
    CommandSpec {
        group,
        name,
        args,
        kind: CommandKind::Canonical { desc },
        takes_arg,
        clients: Clients::Both,
    }
}

const fn both_alias(
    group: CommandGroup,
    name: &'static str,
    args: &'static str,
    of: &'static str,
    takes_arg: bool,
) -> CommandSpec {
    CommandSpec {
        group,
        name,
        args,
        kind: CommandKind::Alias { target: of },
        takes_arg,
        clients: Clients::Both,
    }
}

const fn app(
    group: CommandGroup,
    name: &'static str,
    args: &'static str,
    desc: &'static str,
    takes_arg: bool,
) -> CommandSpec {
    CommandSpec {
        group,
        name,
        args,
        kind: CommandKind::Canonical { desc },
        takes_arg,
        clients: Clients::App,
    }
}

pub const COMMANDS: &[CommandSpec] = &[
    both(
        CommandGroup::Session,
        "/sessions",
        "[id|filter]",
        "Browse or switch sessions",
        true,
    ),
    both(
        CommandGroup::Session,
        "/new",
        "",
        "Open a new session tab",
        false,
    ),
    both(
        CommandGroup::Session,
        "/cd",
        "[path]",
        "Switch this session's working directory",
        true,
    ),
    both(
        CommandGroup::Session,
        "/fork",
        "",
        "Fork the session at the latest closed turn into a new tab",
        false,
    ),
    both(
        CommandGroup::Session,
        "/btw",
        "[question]",
        "Open a read-only side session seeded from this history",
        true,
    ),
    both(
        CommandGroup::Session,
        "/acp",
        "[preset]",
        "Start an ACP session (agy, claude, codex)",
        true,
    ),
    both(
        CommandGroup::Session,
        "/close",
        "",
        "Close the current session tab",
        false,
    ),
    both(
        CommandGroup::Session,
        "/clear",
        "",
        "Clear the visible chat transcript",
        false,
    ),
    both(
        CommandGroup::Session,
        "/reset",
        "",
        "Clear the transcript and reset agent history",
        false,
    ),
    both(
        CommandGroup::Session,
        "/cancel",
        "",
        "Cancel the active agent turn",
        false,
    ),
    both(
        CommandGroup::Session,
        "/rewind",
        "[turn]",
        "Restore code and conversation for a turn",
        true,
    ),
    both(
        CommandGroup::Session,
        "/mode",
        "[plan|ask|auto]",
        "Show or set the approval mode",
        true,
    ),
    both(
        CommandGroup::Model,
        "/auth",
        "",
        "Show active credential sources and the default provider",
        false,
    ),
    both(
        CommandGroup::Model,
        "/connect",
        "[custom]",
        "Configure provider API key and model",
        true,
    ),
    both(
        CommandGroup::Model,
        "/provider",
        "[custom]",
        "Switch or configure AI provider",
        true,
    ),
    both(
        CommandGroup::Model,
        "/model",
        "[name]",
        "Choose or set the active model",
        true,
    ),
    both(
        CommandGroup::Model,
        "/hf",
        "[repo]",
        "Download and manage local Hugging Face models",
        true,
    ),
    both(
        CommandGroup::Model,
        "/servers",
        "",
        "Manage shared local model servers (llama-server, MLX)",
        false,
    ),
    both(
        CommandGroup::Model,
        "/effort",
        "[low|medium|high|xhigh|max]",
        "Set reasoning effort, or open the sampling panel with no argument",
        true,
    ),
    both(
        CommandGroup::Model,
        "/sampling",
        "",
        "Set reasoning effort and temperature together",
        false,
    ),
    both(
        CommandGroup::Model,
        "/temperature",
        "[0.0..2.0|default]",
        "Set the sampling temperature override",
        true,
    ),
    both(
        CommandGroup::Model,
        "/temp",
        "[0.0..2.0]",
        "Set the sampling temperature, or cycle it with no argument",
        true,
    ),
    both(
        CommandGroup::Model,
        "/tier",
        "[standard|flex]",
        "Show or set inference service tier (standard or flex)",
        true,
    ),
    both(
        CommandGroup::Context,
        "/context",
        "",
        "Inspect the context breakdown, watermark, and headroom",
        false,
    ),
    both_alias(CommandGroup::Context, "/ctx", "", "/context", false),
    both(
        CommandGroup::Context,
        "/compact",
        "[focus]",
        "Compact older turns to reclaim context",
        true,
    ),
    both(
        CommandGroup::Context,
        "/loop",
        "[resume]",
        "Show the active loop checklist (or use @goal / @orchestrate <instruction>)",
        true,
    ),
    both(
        CommandGroup::Memory,
        "/memory",
        "[query]",
        "List or search project memories",
        true,
    ),
    both(
        CommandGroup::Memory,
        "/remember",
        "<note>",
        "Save a project memory",
        true,
    ),
    both(
        CommandGroup::Memory,
        "/forget",
        "<id>",
        "Delete a project memory",
        true,
    ),
    both(
        CommandGroup::Memory,
        "/pin",
        "<id> [off]",
        "Pin or unpin a project memory",
        true,
    ),
    both(
        CommandGroup::Memory,
        "/compact-memory",
        "[all]",
        "Compact project memories into fewer entries",
        false,
    ),
    both(
        CommandGroup::Tools,
        "/agent",
        "<id>",
        "Apply an agent by id (or @agent/<id>)",
        true,
    ),
    both(
        CommandGroup::Tools,
        "/agents",
        "",
        "Choose an agent from the Mentions popup",
        false,
    ),
    both(
        CommandGroup::Tools,
        "/skill",
        "<id>",
        "Apply a skill by id (or @skill/<id>)",
        true,
    ),
    both(
        CommandGroup::Tools,
        "/skills",
        "",
        "Show discovered skills and token estimates",
        false,
    ),
    both(
        CommandGroup::Tools,
        "/definitions",
        "",
        "Show discovered agents and skills",
        false,
    ),
    both(
        CommandGroup::Tools,
        "/packs",
        "",
        "List installed declarative packs",
        false,
    ),
    both(
        CommandGroup::Tools,
        "/pack",
        "<add|enable|disable|trust|untrust|pin|remove> <id>",
        "Install, enable, trust, pin, or remove a pack",
        true,
    ),
    both(
        CommandGroup::Tools,
        "/mcp",
        "[list|trust|untrust|reload|auth|token|clear]",
        "Manage MCP servers, project trust, and authentication",
        true,
    ),
    both(
        CommandGroup::Tools,
        "/subagent",
        "<agent> <task>",
        "Spawn a manual subagent, or cancel one with cancel <item-id>",
        true,
    ),
    both_alias(
        CommandGroup::Tools,
        "/subagents",
        "<agent> <task>",
        "/subagent",
        true,
    ),
    both(
        CommandGroup::Tools,
        "/routing",
        "[set <task> <provider::model>]",
        "List or edit task model routes (set <task> <provider::model> [max_cost] [max_tokens] [concurrency])",
        true,
    ),
    both_alias(
        CommandGroup::Tools,
        "/routes",
        "[set <task> <provider::model>]",
        "/routing",
        true,
    ),
    both(
        CommandGroup::Tools,
        "/open",
        "<path>[:line]",
        "Open a workspace file in $EDITOR",
        true,
    ),
    both(
        CommandGroup::View,
        "/search",
        "[query]",
        "Search files by name or content",
        true,
    ),
    both_alias(CommandGroup::View, "/find", "[query]", "/search", true),
    both_alias(CommandGroup::View, "/tv", "[query]", "/search", true),
    both(
        CommandGroup::View,
        "/grep",
        "[query]",
        "Search file contents with ripgrep",
        true,
    ),
    both(
        CommandGroup::View,
        "/diff",
        "[path]",
        "View a diff of changed files",
        true,
    ),
    both(
        CommandGroup::View,
        "/sidebar",
        "",
        "Toggle the status and file changes sidebar",
        false,
    ),
    both(
        CommandGroup::View,
        "/diagnose",
        "",
        "Show or hide cache, context, and memory diagnostics",
        false,
    ),
    both(
        CommandGroup::App,
        "/help",
        "",
        "Show commands and keybindings",
        false,
    ),
    both(
        CommandGroup::App,
        "/reload",
        "",
        "Reload settings, theme, definitions, and prompt",
        false,
    ),
    both(
        CommandGroup::App,
        "/update",
        "",
        "Show version and update instructions",
        false,
    ),
    app(
        CommandGroup::App,
        "/settings",
        "",
        "Configure theme, context, sessions, and sandbox",
        false,
    ),
    both(
        CommandGroup::App,
        "/vault-reset",
        "",
        "Delete every saved credential and reinitialize the vault (type reset to confirm)",
        false,
    ),
    both_alias(CommandGroup::App, "/vault", "", "/vault-reset", false),
    both(
        CommandGroup::App,
        "/quit",
        "",
        "Exit or close the client",
        false,
    ),
    both_alias(CommandGroup::App, "/q", "", "/quit", false),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_ordered_by_group_and_every_group_is_used() {
        let mut previous = None;
        for spec in COMMANDS {
            if let Some(last) = previous {
                assert!(last <= spec.group, "{} is out of group order", spec.name);
            }
            previous = Some(spec.group);
        }
        for group in CommandGroup::ALL {
            assert!(
                COMMANDS.iter().any(|spec| spec.group == group),
                "{} has no commands",
                group.label()
            );
        }
    }

    #[test]
    fn aliases_share_the_group_of_their_target() {
        for spec in COMMANDS {
            let Some(target) = spec.alias_of() else {
                continue;
            };
            let canonical = COMMANDS
                .iter()
                .find(|item| item.name == target)
                .unwrap_or_else(|| panic!("{} names a missing target {target}", spec.name));
            assert_eq!(
                spec.group, canonical.group,
                "{} must share the group of {target}",
                spec.name
            );
        }
    }
}
