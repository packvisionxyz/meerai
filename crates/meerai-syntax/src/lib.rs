//! Syntax highlighting for meerai: tree-sitter grammars plus a lexical fallback.

mod language;
mod lex;
mod paths;
mod tree;

pub use language::Language;
pub use paths::{PathRef, detect_path_reference, format_path_reference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    String,
    Number,
    Comment,
    Function,
    Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub kind: TokenKind,
}

pub fn language_for_path(path: &str) -> Option<Language> {
    Language::from_path(path)
}

pub fn language_for_fence(info: &str) -> Option<Language> {
    Language::from_fence(info)
}

pub fn highlight_block(language: Option<Language>, code: &str) -> Vec<Vec<Token>> {
    let Some(language) = language else {
        return code.split('\n').map(plain_line).collect();
    };
    match language.grammar() {
        Some(grammar) => tree::highlight(grammar, language, code),
        None => lex::highlight(language, code),
    }
}

fn plain_line(line: &str) -> Vec<Token> {
    vec![Token {
        text: line.to_string(),
        kind: TokenKind::Plain,
    }]
}
