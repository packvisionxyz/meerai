use std::path::PathBuf;
use std::sync::Arc;

use meerai_common::secrets::SecretStore;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_store::Store;
use tokio::sync::{broadcast, watch};

use crate::dto::{HubRuntimeConfig, HubSseEvent, RunStartedResponse};
use crate::error::HubError;
use crate::runner::HubRunner;

pub const WEBHOOK_INGEST_PREFIX: &str = "/api/hub/hooks/";

pub fn is_webhook_ingest_path(path: &str) -> bool {
    path.starts_with(WEBHOOK_INGEST_PREFIX)
}

#[derive(Clone, Debug, Default)]
pub struct HubEngineConfig {
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub runtime: HubRuntimeConfig,
}

#[derive(Clone)]
pub struct HubEngine {
    runner: Arc<HubRunner>,
    opener: Arc<dyn SessionOpener>,
    stop_tx: watch::Sender<bool>,
    stop_rx: watch::Receiver<bool>,
}

impl HubEngine {
    pub fn new(
        config: HubEngineConfig,
        store: Store,
        opener: Arc<dyn SessionOpener>,
        registry: Arc<SessionRegistry>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, HubError> {
        let runner = HubRunner::with_secrets_and_data_dir(
            store,
            registry,
            Arc::clone(&opener),
            secrets,
            config.config_dir,
            config.data_dir,
            config.runtime,
        )?;
        Ok(Self::from_runner(runner, opener))
    }

    pub fn from_runner(runner: Arc<HubRunner>, opener: Arc<dyn SessionOpener>) -> Self {
        let (stop_tx, stop_rx) = watch::channel(false);
        Self {
            runner,
            opener,
            stop_tx,
            stop_rx,
        }
    }

    pub fn runner(&self) -> &Arc<HubRunner> {
        &self.runner
    }

    pub fn opener(&self) -> &Arc<dyn SessionOpener> {
        &self.opener
    }

    pub fn registry(&self) -> &Arc<SessionRegistry> {
        self.runner.registry()
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<HubSseEvent> {
        self.runner.subscribe_sse()
    }

    pub fn stop_receiver(&self) -> watch::Receiver<bool> {
        self.stop_rx.clone()
    }

    pub async fn ingest_webhook(
        &self,
        trigger_id: &str,
        authorization: Option<&str>,
        signature: Option<&str>,
        raw_body: &[u8],
    ) -> Result<RunStartedResponse, HubError> {
        let (run, session_id) = self
            .runner
            .ingest_webhook(trigger_id, authorization, signature, raw_body)
            .await?;
        Ok(RunStartedResponse { run, session_id })
    }

    pub fn shutdown(&self) -> bool {
        let sent = self.stop_tx.send(true).is_ok();
        self.runner.shutdown();
        sent
    }

    pub async fn shutdown_wait(&self) -> bool {
        let sent = self.stop_tx.send(true).is_ok();
        self.runner.shutdown_wait().await;
        sent
    }
}
