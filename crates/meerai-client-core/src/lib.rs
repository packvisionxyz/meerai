pub mod code;
pub mod commands;
pub mod markdown;

pub use code::highlight_tokens;
pub use commands::{
    CommandItem, ParsedSlashCommand, complete_command, list_commands, parse_slash_command,
};
pub use markdown::{MarkdownDocument, render_markdown_tree};

pub fn markdown_render_tree_json(source: &str) -> Result<String, serde_json::Error> {
    serde_json::to_string(&markdown::render_markdown_tree(source))
}

pub fn highlight_json(lang: &str, code: &str) -> Result<String, serde_json::Error> {
    serde_json::to_string(&code::highlight_tokens(lang, code))
}

pub fn list_commands_json() -> Result<String, serde_json::Error> {
    serde_json::to_string(&commands::list_commands())
}

pub fn parse_slash_command_json(input: &str) -> Result<String, serde_json::Error> {
    serde_json::to_string(&commands::parse_slash_command(input))
}

pub fn complete_command_json(prefix: &str) -> Result<String, serde_json::Error> {
    serde_json::to_string(&commands::complete_command(prefix))
}
