use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::oneshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RequestWaitDecision {
    Approved,
    Denied(Option<String>),
}

type WaiterEntry = (u64, oneshot::Sender<RequestWaitDecision>);
type WaiterMap = HashMap<String, Vec<WaiterEntry>>;

pub(crate) struct RequestWaiters {
    next_id: AtomicU64,
    inner: Mutex<WaiterMap>,
}

impl Default for RequestWaiters {
    fn default() -> Self {
        Self::new()
    }
}

impl RequestWaiters {
    pub(crate) fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            inner: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn register(
        &self,
        request_id: &str,
    ) -> (u64, oneshot::Receiver<RequestWaitDecision>) {
        let token = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.inner.lock() {
            map.entry(request_id.to_owned())
                .or_default()
                .push((token, tx));
        }
        (token, rx)
    }

    pub(crate) fn remove(&self, request_id: &str, token: u64) {
        if let Ok(mut map) = self.inner.lock()
            && let Some(entries) = map.get_mut(request_id)
        {
            entries.retain(|(id, _)| *id != token);
            if entries.is_empty() {
                map.remove(request_id);
            }
        }
    }

    pub(crate) fn wake(&self, request_id: &str, decision: RequestWaitDecision) -> bool {
        let entries = match self.inner.lock() {
            Ok(mut map) => map.remove(request_id),
            Err(_) => None,
        };
        let Some(entries) = entries else {
            return false;
        };
        let mut woke = false;
        for (_, tx) in entries {
            if tx.send(decision.clone()).is_ok() {
                woke = true;
            }
        }
        woke
    }
}
