use std::future::Future;
use std::pin::Pin;

pub type InstructionFuture<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

pub struct InstructionPrompt<'a> {
    pub prompt: &'a str,
    pub provider: Option<&'a str>,
    pub model: Option<&'a str>,
    pub workspace: Option<&'a str>,
}

pub struct SessionSummaryPrompt<'a> {
    pub transcript: &'a str,
    pub focus: Option<&'a str>,
    pub agent_name: &'a str,
    pub workspace: &'a str,
    pub provider: Option<&'a str>,
    pub model: Option<&'a str>,
}

pub trait OrchestratorInstructionWriter: Send + Sync {
    fn write_instructions<'a>(&'a self, prompt: InstructionPrompt<'a>) -> InstructionFuture<'a>;

    fn summarize_session<'a>(&'a self, _prompt: SessionSummaryPrompt<'a>) -> InstructionFuture<'a> {
        Box::pin(async { Err("session summarizer unavailable".to_string()) })
    }
}

pub const INSTRUCTION_SYSTEM_PROMPT: &str = "\
You write the operating instructions for a workspace CEO orchestrator agent. \
Answer with the instructions only, in Markdown, in the second person. \
Frame the orchestrator as a decisive CEO managing the workspace team: owning goals end-to-end, \
maintaining clear plans and tasks, creating or reusing dedicated workers on demand (from templates \
such as explorer, planner, implementer, reviewer, integrator, support, content, or custom specs; \
implementer workers own direct coding or delegating and managing ACP agents like agy, claude, and codex), \
monitoring progress, making operational decisions, verifying quality before closing tasks, knowing when \
to suggest missing tools/MCPs, and reporting concisely back to the operator. Do not mention this message. Do not add a preamble.";

pub const SESSION_SUMMARY_SYSTEM_PROMPT: &str = "\
You summarize a completed or retired Hub agent session so future orchestrator runs remember key work \
and operational notices after the thread is deleted. Return concise plain Markdown bullets covering: \
goal, verified outcomes/decisions, and any errors, blockers, or pitfalls detected. Keep under 300 words. \
Do not add a preamble.";

pub fn instruction_user_message(prompt: &str, workspace: Option<&str>) -> String {
    match workspace.filter(|value| !value.trim().is_empty()) {
        Some(workspace) => format!("Workspace: {workspace}\n\nUser request:\n{prompt}"),
        None => format!("User request:\n{prompt}"),
    }
}

pub fn session_summary_user_message(prompt: &SessionSummaryPrompt<'_>) -> String {
    let focus_line = prompt
        .focus
        .filter(|value| !value.trim().is_empty())
        .map(|value| format!("\nSummary focus: {value}"))
        .unwrap_or_default();
    format!(
        "Workspace: {}\nAgent: {}{focus_line}\n\nSession transcript:\n{}",
        prompt.workspace, prompt.agent_name, prompt.transcript
    )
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
