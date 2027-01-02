use std::sync::Arc;

use meerai_common::secrets::SecretStore;
use meerai_core::genai::Client;
use meerai_core::genai::chat::{ChatMessage, ChatOptions, ChatRequest};
use meerai_daemon::server::hub_instructions::{
    BrainCompactPrompt, InstructionFuture, InstructionPrompt, MEMORY_COMPACT_SYSTEM_PROMPT,
    OrchestratorInstructionWriter, SESSION_SUMMARY_SYSTEM_PROMPT, SessionSummaryPrompt,
    brain_compact_user_message, instruction_system_prompt, instruction_user_message_for,
    session_summary_user_message,
};
use meerai_providers::providers::{
    apply_provider_chat_options, build_genai_client_for, inference_error,
};

pub(crate) struct ProviderInstructionWriter {
    runtime: Arc<std::sync::RwLock<meerai_common::providers::RuntimeProviderState>>,
    secrets: Arc<dyn SecretStore>,
    default_provider: String,
    default_model: String,
    clients: std::sync::Mutex<std::collections::HashMap<String, Client>>,
}

impl ProviderInstructionWriter {
    pub(crate) fn new(
        runtime: Arc<std::sync::RwLock<meerai_common::providers::RuntimeProviderState>>,
        secrets: Arc<dyn SecretStore>,
        default_provider: impl Into<String>,
        default_model: impl Into<String>,
    ) -> Self {
        Self {
            runtime,
            secrets,
            default_provider: default_provider.into(),
            default_model: default_model.into(),
            clients: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    fn client(&self, provider: &str) -> Result<Client, String> {
        if let Ok(cache) = self.clients.lock()
            && let Some(client) = cache.get(provider)
        {
            return Ok(client.clone());
        }
        let client = build_genai_client_for(
            Arc::clone(&self.runtime),
            Arc::clone(&self.secrets),
            provider.to_string(),
        )
        .map_err(|err| err.to_string())?;
        if let Ok(mut cache) = self.clients.lock() {
            cache.insert(provider.to_string(), client.clone());
        }
        Ok(client)
    }
}

impl ProviderInstructionWriter {
    async fn complete_text(
        &self,
        provider: String,
        model: String,
        system: String,
        user: String,
        empty_model_err: &str,
        empty_reply_err: &str,
    ) -> Result<String, String> {
        if model.trim().is_empty() {
            return Err(empty_model_err.to_string());
        }
        let client = self.client(&provider)?;
        let request = ChatRequest::new(vec![ChatMessage::system(system), ChatMessage::user(user)]);
        let options =
            apply_provider_chat_options(&self.runtime, &provider, &ChatOptions::default());
        let response = client
            .exec_chat(&model, request, Some(&options))
            .await
            .map_err(|err| inference_error(&self.runtime, &provider, err).to_string())?;
        response
            .first_text()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .ok_or_else(|| empty_reply_err.to_string())
    }
}

impl OrchestratorInstructionWriter for ProviderInstructionWriter {
    fn write_instructions<'a>(&'a self, prompt: InstructionPrompt<'a>) -> InstructionFuture<'a> {
        let provider = prompt
            .provider
            .unwrap_or(&self.default_provider)
            .to_string();
        let model = prompt.model.unwrap_or(&self.default_model).to_string();
        let system = instruction_system_prompt(prompt.worker_role).to_string();
        let user = instruction_user_message_for(&prompt);
        Box::pin(async move {
            self.complete_text(
                provider,
                model,
                system,
                user,
                "no model is configured; choose a provider and model for the orchestrator",
                "the model returned no instructions",
            )
            .await
        })
    }

    fn summarize_session<'a>(&'a self, prompt: SessionSummaryPrompt<'a>) -> InstructionFuture<'a> {
        let provider = prompt
            .provider
            .unwrap_or(&self.default_provider)
            .to_string();
        let model = prompt.model.unwrap_or(&self.default_model).to_string();
        let user = session_summary_user_message(&prompt);
        Box::pin(async move {
            self.complete_text(
                provider,
                model,
                SESSION_SUMMARY_SYSTEM_PROMPT.to_string(),
                user,
                "no model is configured for session summarization",
                "the model returned no summary",
            )
            .await
        })
    }

    fn compact_brain<'a>(&'a self, prompt: BrainCompactPrompt<'a>) -> InstructionFuture<'a> {
        let provider = prompt
            .provider
            .unwrap_or(&self.default_provider)
            .to_string();
        let model = prompt.model.unwrap_or(&self.default_model).to_string();
        let user = brain_compact_user_message(&prompt);
        Box::pin(async move {
            self.complete_text(
                provider,
                model,
                MEMORY_COMPACT_SYSTEM_PROMPT.to_string(),
                user,
                "no model is configured for brain compaction",
                "the model returned no compacted memories",
            )
            .await
        })
    }
}
