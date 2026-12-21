use std::sync::Arc;

use meerai_common::secrets::SecretStore;
use meerai_core::genai::Client;
use meerai_core::genai::chat::{ChatMessage, ChatRequest};
use meerai_daemon::server::hub_instructions::{
    BrainCompactPrompt, INSTRUCTION_SYSTEM_PROMPT, InstructionFuture, InstructionPrompt,
    MEMORY_COMPACT_SYSTEM_PROMPT, OrchestratorInstructionWriter, SESSION_SUMMARY_SYSTEM_PROMPT,
    SessionSummaryPrompt, brain_compact_user_message, instruction_user_message,
    session_summary_user_message,
};
use meerai_providers::providers::{build_genai_client_for, inference_error};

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
                .map_err(|err| inference_error(&self.runtime, &provider, err).to_string())?;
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
                .map_err(|err| inference_error(&self.runtime, &provider, err).to_string())?;
            let text = response
                .first_text()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| "the model returned no summary".to_string())?;
            Ok(text.to_string())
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
            if model.trim().is_empty() {
                return Err("no model is configured for brain compaction".to_string());
            }
            let client = self.client(&provider)?;
            let request = ChatRequest::new(vec![
                ChatMessage::system(MEMORY_COMPACT_SYSTEM_PROMPT),
                ChatMessage::user(user),
            ]);
            let response = client
                .exec_chat(&model, request, None)
                .await
                .map_err(|err| inference_error(&self.runtime, &provider, err).to_string())?;
            let text = response
                .first_text()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| "the model returned no compacted memories".to_string())?;
            Ok(text.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_common::profile::{RuntimePaths, RuntimeProfile};
    use meerai_common::providers::{ProviderCatalog, RuntimeProviderState};
    use meerai_common::secrets::MemorySecretStore;
    use meerai_common::settings::AppSettings;
    use std::sync::RwLock;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn hub_instructions_and_summaries_keep_the_required_proxy_across_model_changes() {
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dir =
            std::env::temp_dir().join(format!("meerai-hub-{}", meerai_session::SessionId::new()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("config.yml"),
            format!(
                "llm_network:\n  mode: require_proxy\n  proxy: {}",
                proxy.local_addr().unwrap()
            ),
        )
        .unwrap();
        let paths = RuntimePaths::for_dirs(RuntimeProfile::Hub, Some(dir.clone()), None, None);
        let (catalog, warnings) = ProviderCatalog::load_for_profile_checked(&paths);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(warnings.is_empty());
        let mut settings = AppSettings::default();
        settings.set_provider_base_url("openai", Some("https://hub.invalid/v1/".into()));
        let rt = RuntimeProviderState::from_settings(&settings, catalog);
        let secrets = Arc::new(MemorySecretStore::new());
        secrets.set_key("openai", "fixture-key").unwrap();
        let writer =
            ProviderInstructionWriter::new(Arc::new(RwLock::new(rt)), secrets, "openai", "gpt-4o");
        let serve = async {
            for _ in 0..2 {
                let mut io = BufReader::new(proxy.accept().await.unwrap().0);
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    assert!(io.read_line(&mut request).await.unwrap() > 0);
                }
                assert!(request.starts_with("CONNECT hub.invalid:443 "));
                assert!(!request.contains("fixture-key"));
                io.get_mut()
                    .write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n")
                    .await
                    .unwrap();
            }
        };
        let calls = async {
            let instructions = writer
                .write_instructions(InstructionPrompt {
                    prompt: "fixture",
                    provider: None,
                    model: None,
                    workspace: None,
                })
                .await;
            let summary = writer
                .summarize_session(SessionSummaryPrompt {
                    transcript: "fixture",
                    focus: None,
                    agent_name: "test",
                    workspace: "test",
                    provider: None,
                    model: Some("gpt-4o-mini"),
                })
                .await;
            for result in [instructions, summary] {
                let message = result.unwrap_err();
                assert!(
                    message.contains("hub provider 'openai' via required proxy"),
                    "{message}"
                );
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(serve, calls)
        })
        .await
        .unwrap();
    }
}
