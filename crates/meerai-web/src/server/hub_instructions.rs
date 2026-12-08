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
Write Markdown second-person instructions for a workspace orchestrator agent. \
Frame it as a decisive workspace manager that delegates to starter workers (`explorer`, `planner`, `implementer` [direct coding or ACP `agy`/`claude`/`codex`], `reviewer`, `integrator`, `support`, `content`), maintains plans/tasks, verifies quality, suggests missing tools/MCPs, and reports via BLUF and SBAR. Return instructions only, no preamble.";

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
