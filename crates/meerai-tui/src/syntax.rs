use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

use crate::theme;

pub use meerai_host::syntax::{
    Language, Token, TokenKind, language_for_fence, language_for_path, token_lines,
};

pub fn highlight(language: Option<Language>, code: &str, base: Style) -> Vec<Vec<Span<'static>>> {
    token_lines(language, code)
        .into_iter()
        .map(|tokens| line_spans(&tokens, base))
        .collect()
}

pub fn line_spans(tokens: &[Token], base: Style) -> Vec<Span<'static>> {
    tokens
        .iter()
        .map(|token| Span::styled(token.text.clone(), token_style(token.kind, base)))
        .collect()
}

fn token_style(kind: TokenKind, base: Style) -> Style {
    match kind {
        TokenKind::Plain => base,
        TokenKind::Keyword => base.fg(theme::p().success).add_modifier(Modifier::BOLD),
        TokenKind::String => base.fg(theme::p().warning),
        TokenKind::Number => base.fg(theme::p().warning),
        TokenKind::Comment => base.fg(theme::p().faint).add_modifier(Modifier::ITALIC),
        TokenKind::Function => base.fg(theme::p().code_function),
        TokenKind::Type => base.fg(theme::p().code_function),
    }
}
