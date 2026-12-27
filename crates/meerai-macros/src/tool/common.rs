use darling::{FromDeriveInput, FromMeta};

#[derive(Default, Debug, FromMeta)]
#[darling(default)]
pub struct ToolMeta {
    pub name: String,

    pub description: String,
}

#[derive(Debug, FromDeriveInput)]
#[darling(
    attributes(toolset),
    supports(struct_any),
    forward_attrs(allow, doc, cfg)
)]
pub struct ToolsetDerive {
    pub ident: syn::Ident,

    #[darling(flatten)]
    pub toolset: ToolsetArgs,
}

#[derive(Default, Debug, FromMeta)]
#[darling(default)]
pub struct ToolsetArgs {
    pub name: String,

    #[darling(multiple, rename = "tool")]
    pub tools: Vec<ToolArgs>,
}

#[derive(Default, Debug, FromMeta)]
#[darling(default)]
pub struct ToolArgs {
    pub name: String,

    pub description: String,

    pub params: Option<syn::Path>,
}

impl ToolArgs {
    pub fn get_fn_name(&self) -> String {
        to_snake_case(&self.name)
    }
}

pub(super) fn to_snake_case(input: &str) -> String {
    split_words(input)
        .into_iter()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("_")
}

pub(super) fn to_pascal_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for word in split_words(input) {
        push_capitalized(&mut out, word);
    }
    out
}

pub(super) fn to_title_case(input: &str) -> String {
    let words = split_words(input);
    let mut out = String::with_capacity(input.len() + words.len());
    for (idx, word) in words.into_iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        push_capitalized(&mut out, word);
    }
    out
}

fn push_capitalized(out: &mut String, word: &str) {
    let mut chars = word.chars();
    if let Some(first) = chars.next() {
        out.extend(first.to_uppercase());
        out.push_str(&chars.as_str().to_lowercase());
    }
}

fn split_words(input: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut words = Vec::new();
    let mut start: Option<usize> = None;

    for i in 0..chars.len() {
        let (byte_idx, ch) = chars[i];
        if !ch.is_alphanumeric() {
            if let Some(s) = start.take() {
                words.push(&input[s..byte_idx]);
            }
            continue;
        }

        let Some(s) = start else {
            start = Some(byte_idx);
            continue;
        };

        let (_, prev) = chars[i - 1];
        let next = chars.get(i + 1).map(|&(_, c)| c);

        let lower_to_upper = prev.is_lowercase() && ch.is_uppercase();
        let acronym_to_word =
            prev.is_uppercase() && ch.is_uppercase() && next.is_some_and(char::is_lowercase);
        let letter_digit_boundary =
            (prev.is_alphabetic() && ch.is_numeric()) || (prev.is_numeric() && ch.is_alphabetic());

        if lower_to_upper || acronym_to_word || letter_digit_boundary {
            words.push(&input[s..byte_idx]);
            start = Some(byte_idx);
        }
    }

    if let Some(s) = start {
        words.push(&input[s..]);
    }

    words
}
