use std::future::Future;
use std::pin::Pin;

pub type InstructionFuture<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

pub struct InstructionPrompt<'a> {
    pub prompt: &'a str,
    pub provider: Option<&'a str>,
    pub model: Option<&'a str>,
    pub workspace: Option<&'a str>,
}

pub trait OrchestratorInstructionWriter: Send + Sync {
    fn write_instructions<'a>(&'a self, prompt: InstructionPrompt<'a>) -> InstructionFuture<'a>;
}

pub const INSTRUCTION_SYSTEM_PROMPT: &str = "\
You write the operating instructions for an orchestrator agent. \
Answer with the instructions only, in Markdown, in the second person. \
State the mission, how the orchestrator creates dedicated workers only when needed \
(from templates such as explorer, planner, implementer, reviewer, integrator, support, content, \
or custom specs, reusing existing workers when appropriate; implementer workers own direct coding \
or delegating and managing ACP agents like agy, claude, and codex), when to suggest missing \
tools/MCPs, the quality bar, and when to report back. Do not mention this message. Do not add a preamble.";

pub fn instruction_user_message(prompt: &str, workspace: Option<&str>) -> String {
    match workspace.filter(|value| !value.trim().is_empty()) {
        Some(workspace) => format!("Workspace: {workspace}\n\nUser request:\n{prompt}"),
        None => format!("User request:\n{prompt}"),
    }
}

pub struct StaticInstructionWriter;

impl OrchestratorInstructionWriter for StaticInstructionWriter {
    fn write_instructions<'a>(&'a self, prompt: InstructionPrompt<'a>) -> InstructionFuture<'a> {
        let text = format!(
            "# Mission\n\n{prompt}",
            prompt = instruction_user_message(prompt.prompt, prompt.workspace)
        );
        Box::pin(async move { Ok(text) })
    }
}
