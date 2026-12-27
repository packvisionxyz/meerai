use std::path::Path;

use meerai_core::prompt::{
    MODEL_IDENTITY_PREFIX, MODEL_IDENTITY_SUFFIX, SKILL_INDEX_HEADER, WORKSPACE_ANCHOR_RULE,
    base_system_prompt, script_guidance,
};
use meerai_core::text::floor_char_boundary;

pub const BASE_SYSTEM_PROMPT: &str = meerai_core::prompt::BASE_SYSTEM_PROMPT_PREFIX;

const INSTRUCTION_FILES: [&str; 2] = ["AGENTS.md", ".meerai/instructions.md"];
const MAX_FILE_BYTES: usize = 32 * 1024;
const MAX_BLOCK_BYTES: usize = 64 * 1024;
pub const MAX_SKILL_INDEX_BYTES: usize = 8 * 1024;

pub fn skill_index(skills: &[meerai_common::definitions::SkillDefinition]) -> Option<String> {
    let entries: Vec<String> = skills
        .iter()
        .filter(|skill| skill.model_invocable)
        .filter_map(|skill| {
            skill
                .description
                .as_deref()
                .map(|description| format!("- {}: {description}\n", skill.id))
        })
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut block = String::from(SKILL_INDEX_HEADER);
    let mut omitted = 0usize;
    for entry in entries {
        if block.len() + entry.len() > MAX_SKILL_INDEX_BYTES {
            omitted += 1;
            continue;
        }
        block.push_str(&entry);
    }
    if omitted > 0 {
        block.push_str(&format!(
            "\n[{omitted} skills omitted: index byte cap reached]\n"
        ));
    }
    Some(crate::screen::screen_untrusted_text("skill index", &block))
}

fn workspace_anchor(workspace_root: &Path) -> String {
    format!(
        "Workspace root: {}\n{WORKSPACE_ANCHOR_RULE}",
        workspace_root.display()
    )
}

pub async fn compose_system_prompt(user_system: &str, workspace_root: &Path) -> String {
    compose_system_prompt_with_memory(user_system, workspace_root, None).await
}

pub async fn compose_system_prompt_with_memory(
    user_system: &str,
    workspace_root: &Path,
    memory_block: Option<&str>,
) -> String {
    let mut prompt = base_system_prompt();
    prompt.push_str("\n\n");
    prompt.push_str(&workspace_anchor(workspace_root));

    let user_system = user_system.trim();
    if !user_system.is_empty() {
        prompt.push_str("\n\n## Additional instructions\n\n");
        prompt.push_str(user_system);
    }

    let mut block = String::new();
    for relative in INSTRUCTION_FILES {
        let Some(content) = read_capped(&workspace_root.join(relative), MAX_FILE_BYTES).await
        else {
            continue;
        };
        let content = crate::screen::screen_untrusted_text(relative, &content);
        block.push_str("\n\n## Repository instructions (");
        block.push_str(relative);
        block.push_str(")\n\n");
        block.push_str(&content);
    }

    let (block, omitted) = cut(&block, MAX_BLOCK_BYTES);
    prompt.push_str(&block);
    if omitted > 0 {
        prompt.push_str("\n\n[truncated: ");
        prompt.push_str(&omitted.to_string());
        prompt.push_str(" bytes omitted]");
    }

    if let Some(memory) = memory_block
        .map(str::trim)
        .filter(|block| !block.is_empty())
    {
        let screened = crate::screen::screen_untrusted_text("project memory", memory);
        prompt.push_str("\n\n## Project memory\n\n");
        prompt.push_str(&screened);
    }

    prompt
}

pub fn append_script_guidance(mut prompt: String, runtime: Option<&str>) -> String {
    let Some(runtime) = runtime else {
        return prompt;
    };
    prompt.push_str("\n\n");
    prompt.push_str(&script_guidance(runtime));
    prompt
}

pub fn append_session_artifact_dir(mut prompt: String, session_id: &str) -> String {
    let trimmed = session_id.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || prompt.is_empty()
        || prompt.contains("Session artifact directory:")
    {
        return prompt;
    }
    prompt.push_str("\n\nSession artifact directory: .meerai/artifacts/");
    prompt.push_str(trimmed);
    prompt.push('/');
    prompt
}

pub fn model_identity(model: &str) -> &str {
    model
        .trim()
        .rsplit_once("::")
        .map_or_else(|| model.trim(), |(_, bare)| bare.trim())
}

pub fn append_model_identity(mut prompt: String, model: &str) -> String {
    let model = model_identity(model);
    if model.is_empty() {
        return prompt;
    }
    if !prompt.is_empty() {
        prompt.push_str("\n\n");
    }
    prompt.push_str(MODEL_IDENTITY_PREFIX);
    prompt.push_str(model);
    prompt.push_str(MODEL_IDENTITY_SUFFIX);
    prompt
}

pub fn strip_model_identity(prompt: &str) -> &str {
    let Some(before_suffix) = prompt.strip_suffix(MODEL_IDENTITY_SUFFIX) else {
        return prompt;
    };
    match before_suffix.rsplit_once("\n\n") {
        Some((prefix, tail)) if tail.starts_with(MODEL_IDENTITY_PREFIX) => prefix,
        None if before_suffix.starts_with(MODEL_IDENTITY_PREFIX) => "",
        _ => prompt,
    }
}

fn cut(text: &str, limit: usize) -> (String, usize) {
    if text.len() <= limit {
        return (text.to_string(), 0);
    }
    let end = floor_char_boundary(text, limit);
    (text[..end].to_string(), text.len() - end)
}

async fn read_capped(path: &Path, limit: usize) -> Option<String> {
    let text = tokio::fs::read_to_string(path).await.ok()?;
    if text.trim().is_empty() {
        return None;
    }
    let (capped, omitted) = cut(&text, limit);
    if omitted == 0 {
        return Some(capped);
    }
    let mut content = capped;
    content.push_str("\n\n[truncated: ");
    content.push_str(&omitted.to_string());
    content.push_str(" bytes omitted]");
    Some(content)
}
