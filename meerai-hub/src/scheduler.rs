use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meerai_core::env::now_millis;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_session::SessionId;
use meerai_store::{ClaimedScheduleTrigger, HubAgentState, HubRun, HubTrigger, Store};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::dto::HubSseEvent;
use crate::error::HubError;
use crate::schedule::ScheduleSpec;
use crate::supervisor::HubSupervisor;
use crate::threads::open_or_create_thread;

const SCHEDULER_TICK_SECS: u64 = 1;
const SCHEDULE_RUN_MAX_TURN_SECS: u64 = 0;

pub struct HubScheduler {
    store: Store,
    registry: Arc<SessionRegistry>,
    opener: Arc<dyn SessionOpener>,
    supervisor: Arc<HubSupervisor>,
    sse_tx: broadcast::Sender<HubSseEvent>,
    data_dir: Option<PathBuf>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl HubScheduler {
    pub fn new(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        supervisor: Arc<HubSupervisor>,
        sse_tx: broadcast::Sender<HubSseEvent>,
        data_dir: Option<PathBuf>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            registry,
            opener,
            supervisor,
            sse_tx,
            data_dir,
            task: Mutex::new(None),
        })
    }

    pub fn start_background(self: &Arc<Self>, enabled: bool) {
        if !enabled {
            return;
        }
        let Ok(mut slot) = self.task.lock() else {
            return;
        };
        if slot.is_some() {
            return;
        }
        let sched = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let _ = sched.tick_at(now_millis()).await;
            let mut interval = tokio::time::interval(Duration::from_secs(SCHEDULER_TICK_SECS));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                let _ = sched.tick_at(now_millis()).await;
            }
        });
        *slot = Some(handle);
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.task.lock()
            && let Some(handle) = slot.take()
        {
            handle.abort();
        }
    }

    pub async fn tick_at(&self, now_ms: u64) -> Result<Vec<HubRun>, HubError> {
        let hub = self.store.hub();
        let due = hub.list_due_schedule_triggers(now_ms)?;
        let mut dispatched = Vec::new();
        let mut first_error: Option<HubError> = None;

        for trigger in due {
            let Some(expected_due_ms) = trigger.next_fire_ms else {
                continue;
            };
            let Ok(spec) = ScheduleSpec::parse(&trigger.spec) else {
                continue;
            };
            let Some(new_next_ms) = spec.next_after_in_tz(now_ms, trigger.timezone.as_deref())
            else {
                continue;
            };
            let Some(agent) = hub.get_agent(&trigger.agent_id)? else {
                self.claim(&trigger, expected_due_ms, new_next_ms, None)?;
                continue;
            };
            if !trigger.enabled || agent.state != HubAgentState::Active {
                self.claim(&trigger, expected_due_ms, new_next_ms, None)?;
                continue;
            }

            let session_id = match self.open_thread(&agent).await {
                Ok(session_id) => session_id,
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                    continue;
                }
            };
            let Some(claimed) = self.claim(
                &trigger,
                expected_due_ms,
                new_next_ms,
                Some(session_id.as_str()),
            )?
            else {
                continue;
            };
            if let Some(run) = claimed.run {
                dispatched.push(self.supervisor.adopt_persisted_run(run)?);
            }
        }

        match first_error {
            Some(err) => Err(err),
            None => Ok(dispatched),
        }
    }

    fn claim(
        &self,
        trigger: &HubTrigger,
        expected_due_ms: u64,
        new_next_ms: u64,
        session_id: Option<&str>,
    ) -> Result<Option<ClaimedScheduleTrigger>, HubError> {
        let claimed = self.store.hub().claim_schedule_trigger(
            &trigger.id,
            expected_due_ms,
            new_next_ms,
            session_id,
        )?;
        if let Some(claimed) = &claimed {
            let _ = self.sse_tx.send(HubSseEvent::TriggerUpdated {
                trigger: claimed.trigger.clone(),
            });
        }
        Ok(claimed)
    }

    async fn open_thread(&self, agent: &meerai_store::HubAgent) -> Result<SessionId, HubError> {
        open_or_create_thread(
            &self.store,
            &self.registry,
            &self.opener,
            self.data_dir.as_deref(),
            agent,
            None,
            SCHEDULE_RUN_MAX_TURN_SECS,
        )
        .await
    }
}
