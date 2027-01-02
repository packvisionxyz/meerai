use meerai_commands::{COMMANDS, CommandSpec};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandItem {
    pub group: &'static str,
    pub name: &'static str,
    pub args: &'static str,
    pub label: String,
    pub insert: String,
    pub description: String,
    pub takes_arg: bool,
    pub alias_of: Option<&'static str>,
}

impl From<&CommandSpec> for CommandItem {
    fn from(spec: &CommandSpec) -> Self {
        Self {
            group: spec.group.label(),
            name: spec.name,
            args: spec.args,
            label: spec.label(),
            insert: spec.insert(),
            description: spec.description(),
            takes_arg: spec.takes_arg,
            alias_of: spec.alias_of(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedSlashCommand {
    pub command: String,
    pub canonical: Option<String>,
    pub arg: String,
    pub known: bool,
}

pub fn list_commands() -> Vec<CommandItem> {
    COMMANDS
        .iter()
        .filter(|spec| spec.clients.has_app())
        .map(CommandItem::from)
        .collect()
}

pub fn parse_slash_command(input: &str) -> Option<ParsedSlashCommand> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let command = parts.next()?.to_owned();
    let arg = parts.next().map(str::trim).unwrap_or("").to_owned();
    let lower = command.to_ascii_lowercase();
    let spec = COMMANDS
        .iter()
        .find(|item| item.clients.has_app() && item.name.eq_ignore_ascii_case(&lower));

    let (known, canonical) = match spec {
        Some(item) => (true, Some(item.alias_of().unwrap_or(item.name).to_owned())),
        None => (false, None),
    };

    Some(ParsedSlashCommand {
        command,
        canonical,
        arg,
        known,
    })
}

pub fn complete_command(prefix: &str) -> Vec<CommandItem> {
    let trimmed = prefix.trim();
    let lower = trimmed.to_ascii_lowercase();
    let query = lower.strip_prefix('/').unwrap_or(lower.as_str());

    let mut prefix_matches = Vec::new();
    let mut substring_matches = Vec::new();

    for spec in COMMANDS
        .iter()
        .filter(|item| item.clients.has_app() && item.alias_of().is_none())
    {
        if query.is_empty() {
            prefix_matches.push(spec);
            continue;
        }
        let name_body = spec.name.strip_prefix('/').unwrap_or(spec.name);
        if name_body.starts_with(query) {
            prefix_matches.push(spec);
        } else if name_body.contains(query) || spec.desc().to_ascii_lowercase().contains(query) {
            substring_matches.push(spec);
        }
    }

    prefix_matches.sort_by_key(|spec| (spec.group, spec.name));
    substring_matches.sort_by_key(|spec| (spec.group, spec.name));
    prefix_matches
        .into_iter()
        .chain(substring_matches)
        .map(CommandItem::from)
        .collect()
}
