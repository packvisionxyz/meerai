use meerai_commands::{COMMANDS, CommandSpec};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandItem {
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
            name: spec.name,
            args: spec.args,
            label: spec.label(),
            insert: spec.insert(),
            description: spec.description(),
            takes_arg: spec.takes_arg,
            alias_of: spec.alias_of,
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
        .filter(|spec| spec.clients.has_web())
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
        .find(|item| item.clients.has_web() && item.name.eq_ignore_ascii_case(&lower));

    let (known, canonical) = match spec {
        Some(item) => (true, Some(item.alias_of.unwrap_or(item.name).to_owned())),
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
        .filter(|item| item.clients.has_web() && item.alias_of.is_none())
    {
        if query.is_empty() {
            prefix_matches.push(CommandItem::from(spec));
            continue;
        }
        let name_body = spec.name.strip_prefix('/').unwrap_or(spec.name);
        if name_body.starts_with(query) {
            prefix_matches.push(CommandItem::from(spec));
        } else if name_body.contains(query) || spec.desc.to_ascii_lowercase().contains(query) {
            substring_matches.push(CommandItem::from(spec));
        }
    }

    prefix_matches.extend(substring_matches);
    prefix_matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_web_commands_and_parses_aliases() {
        let items = list_commands();
        assert!(items.iter().any(|c| c.name == "/settings"));
        assert!(!items.iter().any(|c| c.name == "/tui-only"));

        let ctx = parse_slash_command("/ctx").expect("slash command parses");
        assert!(ctx.known);
        assert_eq!(ctx.canonical.as_deref(), Some("/context"));
        assert_eq!(ctx.arg, "");

        let model = parse_slash_command(" /model openai::gpt-5 ").expect("model parses");
        assert!(model.known);
        assert_eq!(model.canonical.as_deref(), Some("/model"));
        assert_eq!(model.arg, "openai::gpt-5");

        let unknown = parse_slash_command("/does-not-exist arg").expect("unknown parses");
        assert!(!unknown.known);
        assert!(unknown.canonical.is_none());

        assert!(parse_slash_command("hello world").is_none());
    }

    #[test]
    fn ranks_prefix_matches_first_and_excludes_aliases_in_completion() {
        let items = complete_command("/se");
        assert!(!items.is_empty());
        assert!(items[0].name.starts_with("/se"));
        assert!(items.iter().all(|c| c.alias_of.is_none()));
    }
}
