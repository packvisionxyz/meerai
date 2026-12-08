use std::sync::Arc;

use meerai_common::secrets::SecretStore;
use meerai_core::genai::Client;
use meerai_core::genai::chat::{ChatMessage, ChatRequest};
use meerai_providers::providers::build_genai_client_for;
use meerai_web::server::hub_instructions::{
    INSTRUCTION_SYSTEM_PROMPT, InstructionFuture, InstructionPrompt, OrchestratorInstructionWriter,
    SESSION_SUMMARY_SYSTEM_PROMPT, SessionSummaryPrompt, instruction_user_message,
    session_summary_user_message,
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

impl OrchestratorInstructionWriter for ProviderInstructionWriter {
    fn write_instructions<'a>(&'a self, prompt: InstructionPrompt<'a>) -> InstructionFuture<'a> {
        let provider = prompt
            .provider
            .unwrap_or(&self.default_provider)
            .to_string();
        let model = prompt.model.unwrap_or(&self.default_model).to_string();
        let user = instruction_user_message(prompt.prompt, prompt.workspace);
        Box::pin(async move {
            if model.trim().is_empty() {
                return Err(
                    "no model is configured; choose a provider and model for the orchestrator"
                        .to_string(),
                );
            }
            let client = match self.client(&provider) {
                Ok(client) => client,
                Err(err) => return Err(err),
            };
            let request = ChatRequest::new(vec![
                ChatMessage::system(INSTRUCTION_SYSTEM_PROMPT),
                ChatMessage::user(user),
            ]);
            let response = client
                .exec_chat(&model, request, None)
                .await
                .map_err(|err| err.to_string())?;
            let text = response
                .first_text()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| "the model returned no instructions".to_string())?;
            Ok(text.to_string())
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
            if model.trim().is_empty() {
                return Err("no model is configured for session summarization".to_string());
            }
            let client = self.client(&provider)?;
            let request = ChatRequest::new(vec![
                ChatMessage::system(SESSION_SUMMARY_SYSTEM_PROMPT),
                ChatMessage::user(user),
            ]);
            let response = client
                .exec_chat(&model, request, None)
                .await
                .map_err(|err| err.to_string())?;
            let text = response
                .first_text()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| "the model returned no summary".to_string())?;
            Ok(text.to_string())
        })
    }
}
