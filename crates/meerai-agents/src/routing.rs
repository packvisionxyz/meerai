use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use meerai_common::settings::{ModelRoute, RoutingSettings, TaskType};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub const DEFAULT_GLOBAL_CONCURRENCY: usize = 4;

const GLOBAL_PROVIDER: &str = "provider";

#[derive(Debug)]
pub struct RoutingPermit {
    _global: OwnedSemaphorePermit,
    _provider: Option<OwnedSemaphorePermit>,
}

#[derive(Debug, Default)]
struct ProviderPool {
    permits: Mutex<HashMap<String, Arc<Semaphore>>>,
}

#[derive(Debug)]
pub struct RoutingCoordinator {
    global: Arc<Semaphore>,
    global_limit: usize,
    providers: ProviderPool,
    spend: Mutex<SpendState>,
}

#[derive(Debug, Default)]
struct SpendState {
    spent_usd: f64,
    cap_usd: Option<f64>,
}

impl RoutingCoordinator {
    pub fn new(global_limit: usize) -> Self {
        let global_limit = global_limit.max(1);
        Self {
            global: Arc::new(Semaphore::new(global_limit)),
            global_limit,
            providers: ProviderPool::default(),
            spend: Mutex::new(SpendState::default()),
        }
    }

    pub fn from_settings(settings: &RoutingSettings, global_limit: usize) -> Self {
        let coordinator = Self::new(global_limit);
        coordinator.set_provider_limits(settings);
        if let Some(route) = settings.route(&TaskType::Default) {
            coordinator.set_cap(route.max_cost_usd);
        }
        coordinator
    }

    pub fn from_settings_without_cap(settings: &RoutingSettings, global_limit: usize) -> Self {
        let coordinator = Self::new(global_limit);
        coordinator.set_provider_limits(settings);
        coordinator
    }

    pub fn set_provider_limits(&self, settings: &RoutingSettings) {
        let mut permits = self
            .providers
            .permits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for route in &settings.routes {
            let Some(limit) = route.max_concurrency else {
                continue;
            };
            permits
                .entry(route.provider.clone())
                .or_insert_with(|| Arc::new(Semaphore::new(limit.max(1))));
        }
    }

    pub fn global_limit(&self) -> usize {
        self.global_limit
    }

    pub fn provider_limit(&self, provider: &str) -> Option<usize> {
        self.providers
            .permits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(provider)
            .map(|semaphore| semaphore.available_permits())
    }

    pub async fn acquire(&self, provider: &str) -> Option<RoutingPermit> {
        let provider_semaphore = self
            .providers
            .permits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(provider)
            .cloned();
        let provider_permit = match provider_semaphore {
            Some(semaphore) => {
                let permit = semaphore.acquire_owned().await.ok();
                permit.as_ref()?;
                permit
            }
            None => None,
        };
        let global = self.global.clone().acquire_owned().await.ok()?;
        Some(RoutingPermit {
            _global: global,
            _provider: provider_permit,
        })
    }

    pub fn available(&self) -> usize {
        self.global.available_permits()
    }

    pub fn note_cost(&self, cost: f64) -> f64 {
        if !cost.is_finite() || cost <= 0.0 {
            return self.spent_usd();
        }
        let mut spend = self
            .spend
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        spend.spent_usd += cost;
        spend.spent_usd
    }

    pub fn spent_usd(&self) -> f64 {
        self.spend
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .spent_usd
    }

    pub fn set_cap(&self, cap: Option<f64>) {
        let mut spend = self
            .spend
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        spend.cap_usd = cap.filter(|cap| cap.is_finite() && *cap > 0.0);
    }

    pub fn cap(&self) -> Option<f64> {
        self.spend
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .cap_usd
    }

    pub fn over_cap(&self) -> bool {
        let spend = self
            .spend
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        spend.cap_usd.is_some_and(|cap| spend.spent_usd >= cap)
    }
}

pub fn resolve_route<'a>(settings: &'a RoutingSettings, task: &TaskType) -> Option<&'a ModelRoute> {
    settings.route(task)
}

pub fn route_model(settings: &RoutingSettings, task: &TaskType, fallback: &str) -> String {
    resolve_route(settings, task).map_or_else(|| fallback.to_string(), ModelRoute::model_spec)
}

pub fn parse_effort(raw: &str) -> Option<meerai_common::settings::EffortLevel> {
    meerai_common::settings::EffortLevel::parse(raw)
}

pub fn provider_of(model: &str) -> String {
    let trimmed = model.trim();
    let split = trimmed.split_once("::").or_else(|| trimmed.split_once(':'));
    match split {
        Some((provider, rest)) if !provider.is_empty() && !rest.is_empty() => provider.to_string(),
        _ => GLOBAL_PROVIDER.to_string(),
    }
}
