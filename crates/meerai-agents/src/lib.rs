mod acp_subagent;
mod checkpoint;
pub mod events;
mod harness;
pub mod history;
pub mod hooks;
pub mod intercept;
mod loop_interceptor;
pub mod memory;
mod multi_turn_agent;
pub mod prompt;
pub mod question;
mod redact;
pub mod routing;
pub mod screen;
pub mod shell_safety;
pub mod subagent;
mod tool_args;
pub mod workspace;

pub use acp_subagent::{AcpChild, AcpRunToolset, AcpSpawner};
pub use events::{
    AbortCause, AgentCommand, AgentEvent, ApprovalRequest, BreakerAction, BreakerKind, CallId,
    ErrorCode, ItemDelta, ItemId, ItemStatus, PlanStep, PlanStepStatus, PromptImage,
    QuestionAnswer, QuestionOption, QuestionPrompt, QuestionRequest, RewindScope, SessionItem,
    StreamProbe, SubagentSpec, TurnActivity, TurnEndReason, TurnId, TurnPhase, Usage,
};
pub use harness::{AgentHarness, HarnessConfig, ReadOnlyDriftPolicy, TokenPricing};
pub use history::{HISTORY_GET, HISTORY_SEARCH, HISTORY_TOOLSET, HistoryToolset};
pub use hooks::{HookContext, HookDecision, HookEngine, HookFiring, HookReport};
pub use intercept::{
    Interceptor, SharedInterceptor, StepAction, StepPlan, ToolContext, ToolOutcome, ToolPlan,
    TurnStopAction,
};
pub use loop_interceptor::LoopInterceptor;
pub use memory::{
    DEFAULT_MEMORY_PROMPT_BYTES, MEMORY_DELETE, MEMORY_GET, MEMORY_SAVE, MEMORY_SEARCH,
    MemoryCapture, MemoryToolset, load_memory_prompt, load_memory_prompt_in_scope,
};
pub use multi_turn_agent::{
    BoxedChatStream, ChatStreamer, MultiTurnAgent, MultiTurnAgentConfig, VisionSupportResolver,
    spawn_worker,
};
pub use prompt::{BASE_SYSTEM_PROMPT, compose_system_prompt};
pub use question::{QUESTION_TOOL, QuestionToolset, format_answers, parse_questions};
pub use redact::{SecretValuesProvider, redact_text, redact_text_with_secrets};
pub use routing::{
    DEFAULT_GLOBAL_CONCURRENCY, RoutingCoordinator, RoutingPermit, resolve_route, route_model,
};
pub use screen::screen_untrusted_text;
pub use subagent::{
    BuiltinAgent, ModelPricingResolver, READ_ONLY_SUBAGENT_TOOLS, SubagentCostReporter,
    SubagentToolFactory, SubagentToolset, builtin_agents, find_builtin_agent,
};
pub use tool_args::{tool_target_detail, tool_target_preview};
pub use workspace::{
    WORKSPACE_CD_TOOL, WorkspaceAction, WorkspaceCd, WorkspaceToolset, action_from_answer,
    decision_question, format_decision, parse_workspace_cd,
};

pub mod agents {
    pub use crate::harness::{AgentHarness, HarnessConfig, ReadOnlyDriftPolicy};
    pub use crate::multi_turn_agent::{MultiTurnAgent, MultiTurnAgentConfig};
}
